//! The native caller performs HTTPS. Rust still owns request construction,
//! provider consent, accounting, validation and delivery. No key or URL crosses
//! this mailbox. Every request has one recipient and at most one reply.
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicU64, Ordering},
};
use std::time::Duration;
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;
use wxt_engine::provider::ModelError;

const MAX_WIRE: usize = 2 * 1024 * 1024;
static NEXT: AtomicU64 = AtomicU64::new(1);

struct Pending {
    id: u64,
    request: Option<String>,
    cancel: CancellationToken,
    response: oneshot::Sender<Result<Vec<u8>, ModelError>>,
}

#[derive(Default)]
struct Queue {
    permit: tokio::sync::Mutex<()>,
    pending: Mutex<Option<Pending>>,
}

/// One channel per runtime. Only one HTTPS transfer is active at a time,
/// including when the engine consults more than one adviser.
#[derive(Clone, Default)]
pub struct MobileTransport(Arc<Queue>);

// Clear the payload on timeout, task abortion or unwind, not just on reply.
struct Lease<'a>(&'a Queue);
impl Drop for Lease<'_> {
    fn drop(&mut self) {
        if let Ok(mut slot) = self.0.pending.lock() {
            *slot = None;
        }
    }
}

impl MobileTransport {
    /// Return the currently valid id, with its request body only once.
    pub fn poll(&self) -> Option<(u64, Option<String>)> {
        let mut slot = self.0.pending.lock().ok()?;
        let p = slot.as_mut()?;
        if p.cancel.is_cancelled() || p.response.is_closed() {
            return None;
        }
        Some((p.id, p.request.take()))
    }

    /// Complete a previously claimed transfer. Error pages are never passed
    /// to the model response parser or retained for diagnostics.
    pub fn reply(&self, id: u64, status: u16, body: String) -> bool {
        let Ok(mut slot) = self.0.pending.lock() else {
            return false;
        };
        let Some(p) = slot.as_ref() else { return false };
        if p.id != id || p.request.is_some() || p.cancel.is_cancelled() {
            return false;
        }
        let response = match status {
            200 if body.len() <= MAX_WIRE => Ok(body.into_bytes()),
            200 | 413 => Err(ModelError::TooLarge),
            401 | 403 => Err(ModelError::Authentication),
            402 => Err(ModelError::InsufficientBalance),
            404 => Err(ModelError::ModelNotFound),
            429 => Err(ModelError::RateLimited),
            408 | 504 => Err(ModelError::Timeout),
            500..=599 => Err(ModelError::Unavailable),
            400 | 422 => Err(ModelError::InvalidRequest),
            0 => Err(ModelError::Network),
            _ => Err(ModelError::Protocol),
        };
        slot.take()
            .is_some_and(|p| p.response.send(response).is_ok())
    }

    pub(crate) async fn post(
        &self,
        body: Vec<u8>,
        cancel: CancellationToken,
    ) -> Result<(Vec<u8>, Option<ModelError>), ModelError> {
        let _permit = tokio::select! {
            biased;
            _ = cancel.cancelled() => return Err(ModelError::Cancelled),
            guard = self.0.permit.lock() => guard,
        };
        let request = String::from_utf8(body).map_err(|_| ModelError::InvalidRequest)?;
        let (response, receive) = oneshot::channel();
        let _lease = Lease(&self.0);
        *self.0.pending.lock().map_err(|_| ModelError::Unavailable)? = Some(Pending {
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            request: Some(request),
            cancel: cancel.clone(),
            response,
        });
        let bytes = tokio::select! {
            biased;
            result = receive => result.map_err(|_|ModelError::Interrupted)??,
            _ = cancel.cancelled() => return Err(ModelError::Cancelled),
            _ = tokio::time::sleep(Duration::from_secs(60)) => return Err(ModelError::Timeout),
        };
        Ok((bytes, None))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    async fn request(
        queue: &MobileTransport,
        cancel: CancellationToken,
    ) -> (u64, tokio::task::JoinHandle<Result<(), ModelError>>) {
        let q = queue.clone();
        let task = tokio::spawn(async move { q.post(vec![b'{', b'}'], cancel).await.map(|_| ()) });
        let (id, data) = loop {
            if let Some(value) = queue.poll() {
                break value;
            }
            assert!(!task.is_finished());
            tokio::task::yield_now().await;
        };
        assert_eq!(data.as_deref(), Some("{}"));
        assert_eq!(queue.poll(), Some((id, None)));
        (id, task)
    }
    #[tokio::test(start_paused = true)]
    async fn timed_out_or_cancelled_requests_cannot_complete_a_newer_job() {
        let q = MobileTransport::default();
        let t = CancellationToken::new();
        let (old, job) = request(&q, t.clone()).await;
        t.cancel();
        assert_eq!(q.poll(), None);
        assert!(!q.reply(old, 200, String::new()));
        assert_eq!(job.await.unwrap(), Err(ModelError::Cancelled));
        let (late, job) = request(&q, CancellationToken::new()).await;
        tokio::time::advance(Duration::from_secs(61)).await;
        assert_eq!(job.await.unwrap(), Err(ModelError::Timeout));
        assert_eq!(q.poll(), None);
        let (id, job) = request(&q, CancellationToken::new()).await;
        assert!(!q.reply(late, 200, String::new()));
        assert!(q.reply(id, 401, "provider error".into()));
        assert!(!q.reply(id, 200, String::new()));
        assert_eq!(job.await.unwrap(), Err(ModelError::Authentication));
    }
    #[tokio::test]
    async fn a_dropped_transfer_releases_both_the_slot_and_permit() {
        let q = MobileTransport::default();
        let (id, job) = request(&q, CancellationToken::new()).await;
        job.abort();
        assert!(job.await.unwrap_err().is_cancelled());
        assert_eq!(q.poll(), None);
        let (next, job) = request(&q, CancellationToken::new()).await;
        assert_ne!(id, next);
        assert!(q.reply(next, 200, "x".repeat(MAX_WIRE + 1)));
        assert_eq!(job.await.unwrap(), Err(ModelError::TooLarge));
    }
}
