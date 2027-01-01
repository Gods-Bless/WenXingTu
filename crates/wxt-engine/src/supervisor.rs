//! Every started attempt has a supervised completion path, independent of its
//! entitlement to display. The session can retire while settlement is pending.
pub(crate) mod panel;
use std::{collections::HashMap, sync::Arc};
use tokio::{
    task::{Id, JoinSet},
    time::{Instant, timeout_at},
};
use tokio_util::sync::CancellationToken;
use wxt_domain::{AnswerKey, AttemptId, Usage};

use crate::{
    Config, EngineError, Result,
    ledger::{AttemptState, Reservation, StoreError, UsageLedger},
    provider::{ModelError, ModelProvider, ModelRequest},
};

pub(super) struct Job {
    pub key: AnswerKey,
    pub student: wxt_domain::StudentId,
    pub request: ModelRequest,
    pub panel: panel::Panel,
    pub consultations: Vec<ModelRequest>,
    pub deadline: Instant,
    pub signal: CancellationToken,
}

pub(super) struct Done {
    pub key: AnswerKey,
    pub result: Result<String>,
}

pub(super) struct Supervisor {
    jobs: JoinSet<Result<String>>,
    owners: HashMap<Id, (AnswerKey, usize)>,
    model: Arc<dyn ModelProvider>,
    ledger: Arc<dyn UsageLedger>,
    pub degraded: bool,
    pub failures: u64,
}

impl Supervisor {
    pub fn new(model: Arc<dyn ModelProvider>, ledger: Arc<dyn UsageLedger>) -> Self {
        Self {
            jobs: JoinSet::new(),
            owners: HashMap::new(),
            model,
            ledger,
            degraded: false,
            failures: 0,
        }
    }

    pub fn len(&self) -> usize {
        self.owners.values().map(|(_, count)| count).sum()
    }
    pub fn replace_model(&mut self, model: Arc<dyn ModelProvider>) {
        self.model = model;
    }
    pub fn start(&mut self, job: Job, config: &Config) {
        let key = job.key.clone();
        let slots = job.consultations.len().max(1);
        let task = self.jobs.spawn(panel::coordinate(
            job,
            self.model.clone(),
            self.ledger.clone(),
            config.clone(),
        ));
        self.owners.insert(task.id(), (key, slots));
    }

    /// The only suspension point is cancel-safe join_next_with_id.
    pub async fn next(&mut self) -> Done {
        let (id, result) = match self
            .jobs
            .join_next_with_id()
            .await
            .expect("only polled with live jobs")
        {
            Ok(pair) => pair,
            Err(err) => (err.id(), Err(EngineError::Task)),
        };
        match result {
            Err(e) if uncertain_ledger(e) => self.degraded = true,
            Err(EngineError::Task) => self.failures += 1,
            _ => {}
        }
        Done {
            key: self.owners.remove(&id).expect("registered job").0,
            result,
        }
    }

    pub async fn drain(mut self, until: Instant) -> Result<()> {
        while !self.jobs.is_empty() {
            if timeout_at(until, self.next()).await.is_err() {
                self.jobs.abort_all();
                // No blind retry. Orphaned markers are reconciled by the next open.
                // Abort is cooperative. Never extend the host's shutdown deadline.
                while self.jobs.try_join_next().is_some() {}
                return Err(EngineError::Timeout);
            }
        }
        if self.degraded {
            Err(EngineError::Storage(StoreError::Unavailable))
        } else {
            Ok(())
        }
    }
}

fn uncertain_ledger(error: EngineError) -> bool {
    matches!(
        error,
        EngineError::Storage(
            StoreError::Unavailable
                | StoreError::Corrupt
                | StoreError::Closed
                | StoreError::Incompatible
        )
    )
}

fn check(signal: &CancellationToken, deadline: Instant) -> Result<()> {
    if signal.is_cancelled() {
        Err(EngineError::Model(ModelError::Cancelled))
    } else if Instant::now() >= deadline {
        Err(EngineError::Timeout)
    } else {
        Ok(())
    }
}

async fn finish(ledger: &dyn UsageLedger, id: AttemptId, usage: Option<Usage>) -> Result<()> {
    // Unlike admission, a refused write here can leave an actual charge
    // unaccounted for. Never continue taking work on an uncertain ledger.
    let committed = match usage {
        Some(u) => ledger.settle(id, u).await,
        None => ledger.cancel(id).await,
    };
    committed
        .map(|_| ())
        .map_err(|_| EngineError::Storage(StoreError::Unavailable))
}

async fn reserve(
    job: &Job,
    request: &ModelRequest,
    input_tokens: u64,
    model: &dyn ModelProvider,
    ledger: &dyn UsageLedger,
    config: &Config,
) -> Result<()> {
    check(&job.signal, job.deadline)?;
    let student = &job.student;
    let id = request.attempt_id.clone();
    let output_tokens = request.max_output_tokens;
    let cost_micros = match (&config.remote_student, model.model_id()) {
        (None, None) => config.reserved_micros,
        (Some(authorized), Some(deployment))
            if authorized == student && deployment == config.model =>
        {
            match model.pricing_mode() {
                crate::provider::PricingMode::Estimated => model
                    .max_cost_micros(input_tokens, output_tokens)
                    .filter(|n| *n > 0)
                    .ok_or(EngineError::Unauthorized)?,
                crate::provider::PricingMode::ProviderBilled
                | crate::provider::PricingMode::LocalFree => {
                    if !crate::pricing_authorized(model, config) {
                        return Err(EngineError::Unauthorized);
                    }
                    0
                }
            }
        }
        _ => return Err(EngineError::Unauthorized),
    };
    let reserved = ledger
        .reserve(Reservation {
            attempt_id: id.clone(),
            turn_id: job.key.turn.clone(),
            student_id: student.clone(),
            account: config.account.clone(),
            model: config.model.clone(),
            estimated: Usage {
                input_tokens,
                output_tokens,
                cost_micros,
            },
            account_limit: config.account_limit,
            student_limit: config.student_limit,
        })
        .await?;
    if reserved.state != AttemptState::Reserved {
        return Err(StoreError::Conflict.into());
    }
    Ok(())
}

async fn dispatch(
    request: ModelRequest,
    signal: CancellationToken,
    deadline: Instant,
    model: Arc<dyn ModelProvider>,
    ledger: Arc<dyn UsageLedger>,
    call_timeout: std::time::Duration,
) -> Result<String> {
    let id = request.attempt_id.clone();
    if let Err(err) = check(&signal, deadline) {
        finish(&*ledger, id, None).await?;
        return Err(err);
    }
    // Only a successful first conditional transition grants permission. A lost
    // acknowledgement does not permit this task to issue a second request.
    match ledger.authorize_send(id.clone()).await {
        Ok(true) => {}
        Ok(false) => return Err(StoreError::Conflict.into()),
        Err(StoreError::Busy) => {
            // No send permission. Let the ledger release only a still-reserved
            // attempt. A committed marker with a lost reply stays pending.
            finish(&*ledger, id, None).await?;
            return Err(StoreError::Busy.into());
        }
        Err(e) => return Err(e.into()),
    }
    let call_deadline = deadline.min(Instant::now() + call_timeout);
    let mut calls = JoinSet::new();
    let token = signal.child_token();
    calls.spawn(async move {
        check(&token, call_deadline)?;
        Ok::<_, EngineError>(model.generate(request, token).await)
    });
    // The model task sees its own cancellation token. Keep supervising for a
    // late usage report until the call deadline, even after the user moved on.
    let outcome = match timeout_at(call_deadline, calls.join_next()).await {
        Ok(Some(Ok(outcome))) => outcome,
        Ok(Some(Err(_))) | Ok(None) => Err(EngineError::Task),
        Err(_) => {
            calls.abort_all();
            // A completion racing the timer may already contain a final bill.
            // Keep its usage but never give late text back to the session.
            match calls.try_join_next() {
                Some(Ok(Ok(response))) => Ok(response),
                _ => Err(EngineError::Timeout),
            }
        }
    };
    let arrived = Instant::now();
    let usage = outcome.as_ref().ok().and_then(|r| r.usage);
    finish(&*ledger, id, usage).await?;
    let response = outcome?;
    if arrived >= call_deadline {
        return Err(EngineError::Timeout);
    }
    response.result.map_err(EngineError::Model)
}
