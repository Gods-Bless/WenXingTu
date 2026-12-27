//! Single-writer SQLite adapter. File operations and transactions run on an
//! owned worker, never inside the session actor. Operations already enqueued
//! can commit even if the caller drops the response future.
//!
//! Use an application-owned local directory with working advisory locks and
//! SQLite WAL support. Do not share it with unrelated writers or sync services.
//! New Unix files are mode 0600, new directories 0700. Existing SQLite data
//! files with group/other permissions are rejected. The host must protect
//! the directory and ACLs. The database and upgrade copies are plaintext.
pub mod archive;
pub mod credentials;
pub mod discovery;
mod ledger;
pub mod memory;
mod profiles;
mod schema;

use std::{path::Path, sync::Arc, thread};

use rusqlite::{Connection, ErrorCode};
use tokio::sync::{Semaphore, mpsc, oneshot};
use wxt_engine::ledger::{StoreError, StoreFuture};

pub use ledger::UsageReport;
pub use schema::DATABASE_FILE;

type Job = Box<dyn FnOnce(&mut Connection) + Send>;
type DbResult<T> = Result<T, DbError>;

#[derive(Debug)]
struct DbError(StoreError);

impl From<StoreError> for DbError {
    fn from(error: StoreError) -> Self {
        Self(error)
    }
}

impl From<std::io::Error> for DbError {
    fn from(_: std::io::Error) -> Self {
        Self(StoreError::Unavailable)
    }
}

impl From<rusqlite::Error> for DbError {
    fn from(error: rusqlite::Error) -> Self {
        // The public error deliberately excludes SQL and bound values.
        Self(match error.sqlite_error_code() {
            Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked) => StoreError::Busy,
            Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase) => StoreError::Corrupt,
            Some(ErrorCode::ConstraintViolation) => StoreError::Conflict,
            _ => StoreError::Unavailable,
        })
    }
}

#[derive(PartialEq)]
enum Priority {
    Normal,
    Finalize,
}

const QUEUE_SIZE: usize = 32;
const FINALIZE_HEADROOM: usize = 4;

/// A reader may pin frames without blocking writes. A later non-blocking
/// PASSIVE checkpoint can then catch up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Checkpoint {
    pub busy: bool,
    pub frames: u64,
    pub checkpointed: u64,
}

/// Share a store through Arc. Acquire on startup and close after draining the
/// engine. All reads use the same FIFO in M0 for read-your-writes consistency.
pub struct SqliteStore {
    identity: Arc<()>,
    learning_worker: tokio::sync::Mutex<()>,
    reviewed: tokio::sync::Mutex<memory::ReviewCache>,
    sender: Option<mpsc::Sender<Job>>,
    normal_slots: Arc<Semaphore>,
    worker: Option<thread::JoinHandle<()>>,
}

impl SqliteStore {
    /// Synchronous startup. No work is admitted until migration and recovery
    /// succeed. Call from the host or a blocking thread.
    pub fn open(directory: impl AsRef<Path>) -> Result<Self, StoreError> {
        let (conn, lock) = schema::open(directory.as_ref()).map_err(|e| e.0)?;
        let (sender, mut receiver) = mpsc::channel::<Job>(QUEUE_SIZE);
        let worker = thread::Builder::new()
            .name("wxt-sqlite".into())
            .spawn(move || {
                let _lock = lock;
                // Reverse local drop order closes SQLite before unlocking,
                // including when a worker job unwinds.
                let mut conn = conn;
                while let Some(job) = receiver.blocking_recv() {
                    job(&mut conn);
                }
                drop(conn);
            })
            .map_err(|_| StoreError::Unavailable)?;
        Ok(Self {
            identity: Arc::new(()),
            learning_worker: tokio::sync::Mutex::new(()),
            reviewed: tokio::sync::Mutex::default(),
            sender: Some(sender),
            normal_slots: Arc::new(Semaphore::new(QUEUE_SIZE - FINALIZE_HEADROOM)),
            worker: Some(worker),
        })
    }

    fn submit<T, F>(&self, priority: Priority, run: F) -> StoreFuture<'_, T>
    where
        T: Send + 'static,
        F: FnOnce(&mut Connection) -> DbResult<T> + Send + 'static,
    {
        Box::pin(async move {
            // Reserve room for settlements and cancellations even when
            // ordinary producers are backpressured. Keep FIFO ordering.
            let permit = if priority == Priority::Normal {
                Some(
                    self.normal_slots
                        .clone()
                        .acquire_owned()
                        .await
                        .map_err(|_| StoreError::Closed)?,
                )
            } else {
                None
            };
            let (reply, result) = oneshot::channel();
            self.sender
                .as_ref()
                .ok_or(StoreError::Closed)?
                .send(Box::new(move |conn| {
                    drop(permit);
                    let _ = reply.send(run(conn).map_err(|e| e.0));
                }))
                .await
                .map_err(|_| StoreError::Closed)?;
            result.await.map_err(|_| StoreError::Closed)?
        })
    }

    pub fn checkpoint(&self) -> StoreFuture<'_, Checkpoint> {
        self.submit(Priority::Normal, |db| {
            Ok(db.query_row("PRAGMA wal_checkpoint(PASSIVE)", [], |row| {
                Ok(Checkpoint {
                    busy: row.get(0)?,
                    frames: row.get(1)?,
                    checkpointed: row.get(2)?,
                })
            })?)
        })
    }

    /// Drains queued commits before releasing exclusive directory ownership.
    pub async fn shutdown(mut self) -> Result<(), StoreError> {
        tokio::task::spawn_blocking(move || self.join())
            .await
            .map_err(|_| StoreError::Closed)?
    }

    fn join(&mut self) -> Result<(), StoreError> {
        self.sender.take();
        if let Some(worker) = self.worker.take() {
            worker.join().map_err(|_| StoreError::Closed)?;
        }
        Ok(())
    }
}

impl Drop for SqliteStore {
    fn drop(&mut self) {
        // Synchronous fallback, principally for setup errors and test hosts.
        let _ = self.join();
    }
}
