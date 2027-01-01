//! The host owns the executor. Only the session loop owns teaching state.
mod actor;
pub mod exploration;
use exploration::{Navigate, Position};
pub mod credentials;
pub mod ledger;
pub mod memory;
pub mod provider;
mod supervisor;
pub use supervisor::panel::Panel;
pub mod teachers;
pub mod teaching;
pub mod visual;

use crate::{
    ledger::{Limit, StoreError, UsageLedger},
    provider::{ModelError, ModelProvider},
    teaching::{TeachingError, TeachingPolicy},
};
use std::{
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use thiserror::Error;
use tokio::{
    sync::{mpsc, oneshot, watch},
    task::JoinHandle,
};
use tokio_util::sync::CancellationToken;
use wxt_domain::{
    AnswerKey, AttemptId, BranchId, Consent, DisplayReceipt, Message, Phase, Preferences, Role,
    SessionKey, StudentId, StudentProfile, TaskId,
};

#[derive(Clone, Debug)]
pub struct Config {
    /// Explicit, per-process host consent. Never restored from profile storage.
    pub remote_student: Option<StudentId>,
    /// Initial profile only. Reapply the next profile's own preferences after
    /// switching students or reopening a closed session on an offline engine.
    pub preferences: Preferences,
    pub mailbox: usize,
    pub max_workers: usize,
    pub turn_timeout: Duration,
    pub call_timeout: Duration,
    pub receipt_timeout: Duration,
    pub shutdown_grace: Duration,
    pub output_tokens: u64,
    pub account: String,
    pub model: String,
    pub account_limit: Limit,
    pub student_limit: Limit,
    /// Conservative per-attempt upper bound in the configured account's units.
    pub reserved_micros: u64,
    /// Explicit host authorization for deployments without a built-in unit price
    /// (custom OpenAI-compatible models billed by provider, or zero-cost local models).
    /// Requires finite max_requests and max_tokens limits.
    pub allow_unpriced: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            remote_student: None,
            preferences: Preferences::default(),
            mailbox: 16,
            max_workers: 4,
            turn_timeout: Duration::from_secs(120),
            call_timeout: Duration::from_secs(90),
            receipt_timeout: Duration::from_secs(10),
            shutdown_grace: Duration::from_secs(10),
            output_tokens: 1536,
            account: "offline".into(),
            model: "fixture".into(),
            account_limit: Limit::default(),
            student_limit: Limit::default(),
            reserved_micros: 10,
            allow_unpriced: false,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Error)]
pub enum EngineError {
    #[error("model or student not authorized")]
    Unauthorized,
    #[error("invalid configuration or input")]
    Invalid,
    #[error("busy, no work queued")]
    Busy,
    #[error("engine closed")]
    Closed,
    #[error("session or version no longer current")]
    Stale,
    #[error("answer unavailable or already claimed")]
    NotReady,
    #[error("request deadline elapsed")]
    Timeout,
    #[error("task terminated unexpectedly")]
    Task,
    #[error("model: {0:?}")]
    Model(ModelError),
    #[error(transparent)]
    Teaching(#[from] TeachingError),
    #[error(transparent)]
    Storage(#[from] StoreError),
}

pub type Result<T> = std::result::Result<T, EngineError>;

impl EngineError {
    /// A new paid attempt always requires an explicit request from the user.
    pub fn allows_manual_retry(self) -> bool {
        matches!(
            self,
            Self::Timeout
                | Self::Model(
                    ModelError::Interrupted
                        | ModelError::Failed
                        | ModelError::Network
                        | ModelError::Timeout
                        | ModelError::Unavailable
                        | ModelError::RateLimited
                )
        )
    }
}

fn deployment(provider: &dyn ModelProvider) -> Result<Option<String>> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        provider.model_id().map(str::to_owned)
    }))
    .map_err(|_| EngineError::Task)
}

pub(crate) fn pricing_authorized(provider: &dyn ModelProvider, config: &Config) -> bool {
    match provider.pricing_mode() {
        provider::PricingMode::Estimated => config.account_limit.max_cost_micros < i64::MAX as u64,
        provider::PricingMode::ProviderBilled | provider::PricingMode::LocalFree => {
            config.allow_unpriced
                && config.account_limit.max_requests < i64::MAX as u64
                && config.account_limit.max_tokens < i64::MAX as u64
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Status {
    pub phase: Phase,
    pub error: Option<EngineError>,
    pub written: Option<usize>,
}

impl Status {
    fn new(phase: Phase) -> Self {
        Self {
            phase,
            error: None,
            written: None,
        }
    }
}

// The phase graph is acyclic. At most seven entries, even for an unread ticket.
struct Progress {
    latest: Status,
    trace: Vec<Phase>,
}
impl Progress {
    fn record(&mut self, status: Status) {
        self.latest = status;
        self.trace.push(status.phase);
    }
}

/// No answer text in progress notifications. Even a late listener can see the final state.
pub struct Ticket {
    pub answer: AnswerKey,
    pub attempt: AttemptId,
    pub panel: Panel,
    pub prior_hint: bool,
    visual_grade: u8,
    visual_cue: Option<visual::Cue>,
    pub task: TaskId,
    pub branch: BranchId,
    pub consent: Consent,
    /// Versions only. No question, system instructions or answer in the trace.
    pub policy_versions: (String, String),
    signal: CancellationToken,
    state: watch::Receiver<Progress>,
}

impl Ticket {
    /// Present an already accepted answer with the same teaching cue as
    /// its originating request, without loading the graph again.
    pub fn diagram(&self, question: &str, answer: &str) -> Option<visual::Diagram> {
        visual::for_lesson(self.visual_grade, question, answer, self.visual_cue)
    }

    pub fn status(&self) -> Status {
        self.state.borrow().latest
    }
    pub fn trace(&self) -> Vec<Phase> {
        self.state.borrow().trace.clone()
    }
    pub fn cancel(&self) {
        self.signal.cancel();
    }
    pub async fn wait_ready(&mut self) -> Result<Status> {
        self.wait_until(|p| p == Phase::Ready || p == Phase::Displaying || p.terminal())
            .await
    }
    pub async fn wait_finished(&mut self) -> Result<Status> {
        self.wait_until(Phase::terminal).await
    }
    async fn wait_until(&mut self, done: impl Fn(Phase) -> bool) -> Result<Status> {
        self.state
            .wait_for(|s| done(s.latest.phase))
            .await
            .map(|s| s.latest)
            .map_err(|_| EngineError::Closed)
    }
}

/// Only a Delivery can issue this receipt. IDs alone do not prove that an
/// application received any bytes. Clones can safely retry lost acknowledgments.
#[derive(Clone)]
pub struct Receipt {
    pub report: DisplayReceipt,
    grant: std::sync::Weak<()>,
}

/// A single grant to write these bytes. Report the actual prefix and drop
/// the delivery before switching students or issuing the next question.
pub struct Delivery {
    pub answer: AnswerKey,
    pub body: String,
    signal: CancellationToken,
    lease: Arc<()>,
    expires: tokio::time::Instant,
}
impl Delivery {
    pub fn stop_requested(&self) -> bool {
        self.signal.is_cancelled() || tokio::time::Instant::now() >= self.expires
    }
    pub fn receipt(&self, written: Option<usize>) -> Receipt {
        Receipt {
            grant: Arc::downgrade(&self.lease),
            report: DisplayReceipt {
                answer: self.answer.clone(),
                written,
            },
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Snapshot {
    pub workers: usize,
    pub confirmed_exchanges: usize,
    pub active: Option<Phase>,
    pub storage_degraded: bool,
    pub supervised_failures: u64,
}

type Reply<T> = oneshot::Sender<Result<T>>;
enum Command {
    #[cfg(test)]
    Crash,
    Open(StudentProfile, Reply<SessionKey>),
    Close(SessionKey, Reply<()>),
    Navigate(SessionKey, Navigate, Reply<Position>),
    Confirmed(AnswerKey, Reply<provider::Exchange>),
    Preferences(SessionKey, Preferences, Reply<()>),
    Model(SessionKey, String, Arc<dyn ModelProvider>, Reply<()>),
    Ask(
        SessionKey,
        Message,
        Option<AnswerKey>,
        Option<teaching::LessonHint>,
        Option<Arc<visual::Reference>>,
        Reply<Ticket>,
    ),
    Claim(AnswerKey, Reply<Delivery>),
    Confirm(Receipt, Reply<Status>),
    Inspect(Reply<Snapshot>),
}

#[derive(Clone)]
pub struct EngineHandle {
    tx: mpsc::Sender<Command>,
    stop: CancellationToken,
}

impl EngineHandle {
    async fn request<T>(&self, make: impl FnOnce(Reply<T>) -> Command) -> Result<T> {
        if self.stop.is_cancelled() {
            return Err(EngineError::Closed);
        }
        let (reply, receiver) = oneshot::channel();
        self.tx.try_send(make(reply)).map_err(|e| match e {
            mpsc::error::TrySendError::Full(_) => EngineError::Busy,
            mpsc::error::TrySendError::Closed(_) => EngineError::Closed,
        })?;
        receiver.await.map_err(|_| EngineError::Closed)?
    }
    /// The host resolves an authorized profile first. Switching discards the previous session.
    pub async fn open(&self, profile: StudentProfile) -> Result<SessionKey> {
        self.request(|r| Command::Open(profile, r)).await
    }
    pub async fn navigate(&self, session: &SessionKey, action: Navigate) -> Result<Position> {
        self.request(|r| Command::Navigate(session.clone(), action, r))
            .await
    }
    /// Retrieve only a fully confirmed, current exchange. The caller must separately
    /// authorize local persistence. Neither a preview nor a receipt suffices.
    pub async fn confirmed(&self, key: &AnswerKey) -> Result<provider::Exchange> {
        self.request(|r| Command::Confirmed(key.clone(), r)).await
    }
    pub async fn close(&self, session: &SessionKey) -> Result<()> {
        self.request(|r| Command::Close(session.clone(), r)).await
    }
    pub async fn preferences(&self, session: &SessionKey, preferences: Preferences) -> Result<()> {
        self.request(|r| Command::Preferences(session.clone(), preferences, r))
            .await
    }
    /// The host must obtain fresh consent for the named deployment before calling.
    pub async fn change_model(
        &self,
        session: &SessionKey,
        authorized_id: String,
        model: Arc<dyn ModelProvider>,
    ) -> Result<()> {
        self.request(|r| Command::Model(session.clone(), authorized_id, model, r))
            .await
    }
    pub async fn ask(&self, session: &SessionKey, question: impl Into<String>) -> Result<Ticket> {
        self.ask_with_hint(session, question, None).await
    }

    /// This one-use hint is optional and never reused on retry or navigation.
    pub async fn ask_with_hint(
        &self,
        session: &SessionKey,
        question: impl Into<String>,
        hint: Option<teaching::LessonHint>,
    ) -> Result<Ticket> {
        self.ask_with_reference(session, question, hint, None).await
    }

    /// A user-selected snapshot of a reviewed diagram, separate from the
    /// student's words. The host authorizes the source turn and branch first.
    /// Only an explicit retry of this question can reuse the same snapshot.
    pub async fn ask_with_reference(
        &self,
        session: &SessionKey,
        question: impl Into<String>,
        hint: Option<teaching::LessonHint>,
        reference: Option<visual::Reference>,
    ) -> Result<Ticket> {
        let body = question.into();
        if body.len() > 64 * 1024 {
            return Err(EngineError::Invalid);
        }
        self.request(|r| {
            Command::Ask(
                session.clone(),
                Message::text(Role::Student, body),
                None,
                hint,
                reference.map(Arc::new),
                r,
            )
        })
        .await
    }
    /// Explicit retry of the last timeout or transient failure. Never retry a refusal.
    pub async fn retry(&self, key: &AnswerKey) -> Result<Ticket> {
        self.request(|r| {
            Command::Ask(
                key.session.clone(),
                Message::text(Role::Student, String::new()),
                Some(key.clone()),
                None,
                None,
                r,
            )
        })
        .await
    }
    pub async fn claim(&self, answer: &AnswerKey) -> Result<Delivery> {
        self.request(|r| Command::Claim(answer.clone(), r)).await
    }
    pub async fn confirm(&self, receipt: Receipt) -> Result<Status> {
        self.request(|r| Command::Confirm(receipt, r)).await
    }
    pub async fn snapshot(&self) -> Result<Snapshot> {
        self.request(Command::Inspect).await
    }
    pub fn request_shutdown(&self) {
        self.stop.cancel()
    }
}

pub struct Engine {
    pub handle: EngineHandle,
    actor: Option<JoinHandle<Result<()>>>,
}

impl Engine {
    pub fn start(
        model: Arc<dyn ModelProvider>,
        ledger: Arc<dyn UsageLedger>,
        config: Config,
    ) -> Result<Self> {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| EngineError::Invalid)?
            .as_nanos();
        let namespace = format!(
            "{now:x}-{:x}-{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        );
        Self::start_with_namespace(model, ledger, config, namespace)
    }
    /// Fixed namespace for fixture replay against a fresh isolated store only.
    pub fn start_with_namespace(
        model: Arc<dyn ModelProvider>,
        ledger: Arc<dyn UsageLedger>,
        config: Config,
        namespace: String,
    ) -> Result<Self> {
        if !(1..=1024).contains(&config.mailbox)
            || !(1..=64).contains(&config.max_workers)
            || config.output_tokens == 0
            || namespace.is_empty()
            || namespace.len() > 96
            || !namespace
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
            || [
                config.turn_timeout,
                config.call_timeout,
                config.receipt_timeout,
                config.shutdown_grace,
            ]
            .iter()
            .any(|d| d.is_zero() || d.as_secs() > 86400)
            || tokio::runtime::Handle::try_current().is_err()
        {
            return Err(EngineError::Invalid);
        }
        match (deployment(model.as_ref())?, &config.remote_student) {
            (None, None) => (),
            (Some(id), Some(_))
                if id == config.model
                    && config.account != "offline"
                    && pricing_authorized(model.as_ref(), &config) => {}
            _ => return Err(EngineError::Unauthorized),
        }
        let policy = TeachingPolicy::bundled()?.with_preferences(config.preferences);
        let (tx, rx) = mpsc::channel(config.mailbox);
        let stop = CancellationToken::new();
        let handle = EngineHandle {
            tx,
            stop: stop.clone(),
        };
        let actor = tokio::spawn(actor::run(
            model, ledger, config, policy, namespace, stop, rx,
        ));
        Ok(Self {
            handle,
            actor: Some(actor),
        })
    }
    pub async fn shutdown(mut self) -> Result<()> {
        self.handle.request_shutdown();
        let task = self.actor.take().ok_or(EngineError::Closed)?;
        task.await.map_err(|_| EngineError::Task)?
    }
}
impl Drop for Engine {
    fn drop(&mut self) {
        self.handle.stop.cancel();
    }
}
