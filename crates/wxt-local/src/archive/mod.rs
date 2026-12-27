//! One-student, explicit transfer. This format contains private text and is
//! neither encrypted nor authenticated. Identifiers support merging only.
//! The archive never grants permission to save, resume or send a conversation.
mod db;
mod wire;

use crate::{Priority, SqliteStore};
use std::{fmt, sync::Arc};
use wire::{Packet, Snapshot};
use wxt_domain::StudentId;
use wxt_engine::ledger::StoreError;

pub const MAX_ARCHIVE_BYTES: usize = 32 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImportTarget {
    Existing(StudentId),
    New,
    NewAs(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveError {
    Invalid,
    Unsupported,
    TooLarge,
    WrongStudent,
    DuplicateIdentity,
    NameConflict,
    Conflict,
    Stale,
    Storage(StoreError),
}
impl fmt::Display for ArchiveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Invalid => "知识包的内容、引用或结构校验失败。",
            Self::Unsupported => "知识包版本不兼容。",
            Self::TooLarge => "知识包超过支持的大小或条数。",
            Self::WrongStudent => "知识包不属于当前档案，不能合并。",
            Self::DuplicateIdentity => "本机已有这个档案，请先选中原档案再合并。",
            Self::NameConflict => "昵称无效或与已有档案重名，请选择其他昵称。",
            Self::Conflict => "本机和知识包的修改存在冲突，已保留原数据。",
            Self::Stale => "本机数据或目标已变化，请重新预览。",
            Self::Storage(_) => "本机存储不可用或内容异常，操作未确认。",
        })
    }
}
impl std::error::Error for ArchiveError {}
impl From<StoreError> for ArchiveError {
    fn from(value: StoreError) -> Self {
        Self::Storage(value)
    }
}

type Result<T> = std::result::Result<T, ArchiveError>;

pub struct ImportPreview {
    pub nickname: String,
    pub student_uid: String,
    pub incoming: usize,
    pub added: usize,
    pub updated: usize,
    pub deleted: usize,
    pub unchanged: usize,
    pub skipped: usize,
    pub fresh: bool,
    pub replay: bool,
    /// UTC seconds since the Unix epoch, supplied by the exporting device.
    pub exported_at: i64,
    pub preferences_changed: bool,
    // The public preview fields are informational only. Writes consult the
    // original immutable package and re-check local data inside the transaction.
    store: Arc<()>,
    target: ImportTarget,
    previous: Option<Snapshot>,
    packet: Packet,
    plan: db::Plan,
}

pub struct ImportResult {
    pub student: StudentId,
    pub nickname: String,
    pub added: usize,
    pub updated: usize,
    pub deleted: usize,
}

impl SqliteStore {
    pub async fn export_archive(&self, student: StudentId) -> Result<Vec<u8>> {
        self.export_archive_for(student, false).await
    }

    pub async fn export_archive_for(&self, student: StudentId, replay: bool) -> Result<Vec<u8>> {
        let exported_at = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|_| ArchiveError::Invalid)?
            .as_secs() as i64;
        self.export_archive_at(student, replay, exported_at).await
    }

    /// Freeze the UTC export time across preview and confirmation. The caller
    /// can compare both byte streams to detect any intervening local changes.
    pub async fn export_archive_at(
        &self,
        student: StudentId,
        replay: bool,
        exported_at: i64,
    ) -> Result<Vec<u8>> {
        let snapshot = self
            .submit(Priority::Normal, move |db| Ok(db::snapshot(db, &student)))
            .await??;
        tokio::task::spawn_blocking(move || wire::encode(snapshot, replay, exported_at))
            .await
            .map_err(|_| ArchiveError::Invalid)?
    }

    pub async fn preview_import(
        &self,
        target: ImportTarget,
        bytes: Vec<u8>,
    ) -> Result<ImportPreview> {
        if bytes.len() > MAX_ARCHIVE_BYTES {
            return Err(ArchiveError::TooLarge);
        }
        let packet = tokio::task::spawn_blocking(move || wire::decode(&bytes))
            .await
            .map_err(|_| ArchiveError::Invalid)??;
        let store = self.identity.clone();
        let preview = self
            .submit(Priority::Normal, move |db| {
                Ok(db::preview(db, store, target, packet))
            })
            .await??;
        // The target snapshot is rechecked at commit. Do expensive projection
        // and serialization outside both SQLite and the async executor.
        tokio::task::spawn_blocking(move || db::prepare_import(preview, MAX_ARCHIVE_BYTES))
            .await
            .map_err(|_| ArchiveError::Invalid)?
    }

    pub async fn apply_import(&self, preview: ImportPreview) -> Result<ImportResult> {
        if !Arc::ptr_eq(&self.identity, &preview.store) {
            return Err(ArchiveError::Stale);
        }
        self.submit(Priority::Finalize, move |db| Ok(db::apply(db, preview)))
            .await?
    }
}
