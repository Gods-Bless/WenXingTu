//! One mailbox and one mutable session per engine. Only this loop grants display.
#[cfg(test)]
mod tests;
use crate::{
    Command, Config, Delivery, EngineError, Progress, Receipt, Result, Snapshot, Status, Ticket,
    exploration::{Navigate, Trail},
    ledger::{StoreError, UsageLedger},
    provider::{Exchange, ModelError, ModelProvider},
    supervisor::{Done, Job, Supervisor},
    teaching::{self, TeachingError, TeachingPolicy},
    visual::Reference,
};
use std::{
    future::pending,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{Arc, Weak},
};
use tokio::{
    sync::{mpsc, watch},
    time::{Instant, sleep_until},
};
use tokio_util::sync::CancellationToken;
use wxt_domain::{
    AnswerKey, AnswerVersionId, AttemptId, BranchId, Consent, Phase, SessionId, SessionKey,
    StudentProfile, TaskId, Turn, TurnId,
};

struct Active {
    key: AnswerKey,
    turn: Turn,
    deadline: Instant,
    signal: CancellationToken,
    progress: watch::Sender<Progress>,
    question: String,
    reference: Option<Arc<Reference>>,
    body: Option<String>,
    checked_shift: Option<String>,
}
impl Active {
    fn transition(&mut self, to: Phase) {
        self.turn.advance(to).expect("legal actor transition");
        self.progress.send_modify(|p| p.record(Status::new(to)));
    }
}

struct Session {
    key: SessionKey,
    student: StudentProfile,
    history: Vec<Exchange>,
    trail: Trail,
    suppressions: crate::teachers::Suppressions,
    confirmed: Option<AnswerKey>,
    evicted: bool,
    retry: Option<(AnswerKey, String, Option<Arc<Reference>>)>,
    last_receipt: Option<(Receipt, Status)>,
}

struct Actor {
    config: Config,
    policy: TeachingPolicy,
    model: Arc<dyn ModelProvider>,
    supervisor: Supervisor,
    stop: CancellationToken,
    namespace: String,
    seq: u64,
    session: Option<Session>,
    active: Option<Active>,
    writer: Weak<()>,
}

pub(super) async fn run(
    model: Arc<dyn ModelProvider>,
    ledger: Arc<dyn UsageLedger>,
    config: Config,
    policy: TeachingPolicy,
    namespace: String,
    stop: CancellationToken,
    mut commands: mpsc::Receiver<Command>,
) -> Result<()> {
    // A panic must revoke any outstanding display grant and all child tokens.
    let _stop_on_exit = stop.clone().drop_guard();
    let mut actor = Actor {
        config,
        policy,
        supervisor: Supervisor::new(model.clone(), ledger),
        model,
        stop: stop.clone(),
        namespace,
        seq: 0,
        session: None,
        active: None,
        writer: Weak::new(),
    };
    loop {
        let timer = actor.active.as_ref().map(|a| a.deadline);
        let cancel = actor
            .active
            .as_ref()
            .filter(|a| a.turn.phase() != Phase::Displaying)
            .map(|a| a.signal.clone());
        tokio::select! {
            biased;
            _ = stop.cancelled() => break,
            _ = async {
                match cancel {
                    Some(c) => c.cancelled().await,
                    None => pending().await,
                }
            } => actor.expire(),
            _ = async {
                match timer {
                    Some(t) => sleep_until(t).await,
                    None => pending().await,
                }
            } => actor.expire(),
            outcome = actor.supervisor.next(), if actor.supervisor.len() > 0 => {
                actor.model_finished(outcome);
            }
            command = commands.recv() => match command {
                Some(cmd) => {
                    actor.expire();
                    actor.command(cmd);
                }
                None => break,
            }
        }
    }
    commands.close();
    stop.cancel();
    actor.expire();
    if actor.active.is_some() {
        actor.end(Phase::DisplayUnknown, None, None);
    }
    actor.session = None;
    actor
        .supervisor
        .drain(Instant::now() + actor.config.shutdown_grace)
        .await
}

impl Actor {
    fn end(&mut self, phase: Phase, error: Option<EngineError>, written: Option<usize>) -> Status {
        let mut a = self.active.take().expect("active turn");
        a.turn.advance(phase).expect("valid terminal state");
        a.signal.cancel();
        let status = Status {
            phase,
            error,
            written,
        };
        if error.is_some_and(EngineError::allows_manual_retry) {
            self.session.as_mut().expect("active session").retry =
                Some((a.key, a.question, a.reference));
        }
        a.progress.send_modify(|p| p.record(status));
        status
    }

    fn expire(&mut self) {
        let Some(a) = &self.active else { return };
        if a.turn.phase() == Phase::Displaying {
            if Instant::now() >= a.deadline {
                self.end(Phase::DisplayUnknown, None, None);
            }
        } else if a.signal.is_cancelled() {
            self.end(Phase::Cancelled, None, None);
        } else if Instant::now() >= a.deadline {
            self.end(Phase::TimedOut, Some(EngineError::Timeout), None);
        }
    }
    fn session(&self, key: &SessionKey) -> Result<&Session> {
        self.session
            .as_ref()
            .filter(|s| s.key == *key)
            .ok_or(EngineError::Stale)
    }
    fn occupied(&self) -> bool {
        // Expiry invalidates the grant, but the writer can still be inside an
        // OS write. Do not hand the terminal to another student until it exits.
        self.active.is_some() || self.writer.upgrade().is_some()
    }
    fn set_preferences(&mut self, preferences: wxt_domain::Preferences) -> Result<()> {
        self.policy = TeachingPolicy::bundled()?.with_preferences(preferences);
        self.config.preferences = preferences;
        Ok(())
    }
    fn open(&mut self, student: StudentProfile) -> Result<SessionKey> {
        if self
            .config
            .remote_student
            .as_ref()
            .is_some_and(|id| id != &student.id)
        {
            return Err(EngineError::Unauthorized);
        }
        if self.occupied() {
            return Err(EngineError::Busy);
        }
        if !student.is_valid() {
            return Err(EngineError::Invalid);
        }
        // A fresh exploration for the same profile keeps its preferences.
        // Hosts reusing an offline engine must reapply the next student's own.
        if self
            .session
            .as_ref()
            .is_some_and(|s| s.student.id != student.id)
        {
            self.set_preferences(Default::default())?;
        }
        self.seq += 1;
        let key = SessionKey {
            id: SessionId(format!("{}-s{}", self.namespace, self.seq)),
            epoch: self.seq,
        };
        self.session = Some(Session {
            key: key.clone(),
            student,
            history: vec![],
            trail: Trail::new(&key),
            suppressions: Default::default(),
            confirmed: None,
            evicted: false,
            retry: None,
            last_receipt: None,
        });
        Ok(key)
    }

    fn start(
        &mut self,
        session: SessionKey,
        question: &str,
        retry: Option<AnswerKey>,
        hint: Option<teaching::LessonHint>,
        reference: Option<Arc<Reference>>,
    ) -> Result<Ticket> {
        if self.occupied() || self.supervisor.len() >= self.config.max_workers {
            return Err(EngineError::Busy);
        }
        if self.supervisor.degraded {
            return Err(EngineError::Storage(StoreError::Unavailable));
        }
        self.seq += 1;
        let serial = format!("{}-{}", self.namespace, self.seq);
        let id = AttemptId(format!("{serial}-a"));
        let s = self.session(&session)?;
        let (turn_id, text, reference) = match retry {
            None => (
                TurnId(format!("{serial}-t")),
                question.to_owned(),
                reference.filter(|_| teaching::accepts_reference(question)),
            ),
            Some(previous) => {
                let (_, q, reference) = s
                    .retry
                    .as_ref()
                    .filter(|(k, ..)| *k == previous)
                    .ok_or(EngineError::Stale)?;
                (previous.turn, q.clone(), reference.clone())
            }
        };
        let deadline = Instant::now() + self.config.turn_timeout;
        if s.evicted && teaching::requires_full_history(&text) {
            return Err(TeachingError::NeedsClarification.into());
        }
        let student = s.student.id.clone();
        if hint.as_ref().is_some_and(|h| h.owner != student) {
            return Err(EngineError::Unauthorized);
        }
        let position = s.trail.position(s.history.len());
        let visual_grade = s.student.grade;
        let (request, panel, consultations, visual_cue) = catch_unwind(AssertUnwindSafe(|| {
            let mut request = self.policy.prepare_with_reference(
                &*self.model,
                id.clone(),
                teaching::TeachingInput {
                    student: &s.student,
                    history: &s.history,
                    question: &text,
                    max_output_tokens: self.config.output_tokens,
                },
                reference.as_deref(),
            )?;
            let (mut panel, consultations) = crate::supervisor::panel::arrange(
                &*self.model,
                &mut request,
                position.mode,
                s.student.grade,
                self.config.max_workers - self.supervisor.len(),
                reference.as_deref(),
            );
            s.suppressions.apply(&mut panel.plan);
            let cue = hint.and_then(|h| h.apply(&*self.model, &mut request, reference.as_deref()));
            Ok::<_, TeachingError>((request, panel, consultations, cue))
        }))
        .map_err(|_| {
            self.supervisor.failures += 1;
            EngineError::Task
        })??;
        let key = AnswerKey {
            session,
            turn: turn_id.clone(),
            version: AnswerVersionId(format!("{serial}-v")),
        };
        let signal = self.stop.child_token();
        let (progress, state) = watch::channel(Progress {
            latest: Status::new(Phase::Created),
            trace: vec![Phase::Created],
        });
        let mut current = Active {
            key: key.clone(),
            turn: Turn::new(turn_id),
            deadline,
            signal: signal.clone(),
            progress,
            checked_shift: if reference.is_none() {
                teaching::checked_shift(&text, &request.history)
            } else {
                None
            },
            question: text,
            reference,
            body: None,
        };
        current.transition(Phase::Preparing);
        let prior_hint = current.reference.is_some() || !request.history.is_empty();
        self.supervisor.start(
            Job {
                key: key.clone(),
                student,
                panel: panel.clone(),
                consultations,
                request,
                deadline,
                signal: signal.clone(),
            },
            &self.config,
        );
        current.transition(Phase::Generating);
        self.session.as_mut().expect("active session").retry = None;
        self.active = Some(current);
        let (education, task) = self.policy.versions();
        Ok(Ticket {
            visual_grade,
            visual_cue,
            panel,
            prior_hint,
            task: TaskId(format!("{}-explain", key.turn)),
            branch: position.branch,
            consent: Consent::Temporary,
            policy_versions: (education.to_owned(), task.to_owned()),
            answer: key,
            attempt: id,
            signal,
            state,
        })
    }

    fn model_finished(&mut self, done: Done) {
        self.expire();
        let Some(a) = self.active.as_mut().filter(|a| a.key == done.key) else {
            return;
        };
        match done.result {
            Ok(text) => {
                a.transition(Phase::Reviewing);
                let result =
                    self.policy
                        .review_with_reference(&a.question, a.reference.as_deref(), text);
                // No local check can rescue a response that failed review.
                let result = result.and_then(|text| {
                    if let Some(checked) = a.checked_shift.take() {
                        self.policy.review(&checked)?;
                        Ok(checked)
                    } else {
                        Ok(text)
                    }
                });
                self.review_finished(done.key, result);
            }
            Err(err) => {
                let phase = match err {
                    EngineError::Timeout => Phase::TimedOut,
                    EngineError::Model(ModelError::Refused) => Phase::Blocked,
                    _ => Phase::Failed,
                };
                self.end(phase, Some(err), None);
            }
        }
    }

    fn review_finished(
        &mut self,
        key: AnswerKey,
        result: std::result::Result<String, TeachingError>,
    ) {
        self.expire();
        let Some(a) = self
            .active
            .as_mut()
            .filter(|a| a.key == key && a.turn.phase() == Phase::Reviewing)
        else {
            return;
        };
        match result {
            Ok(text) => {
                a.body = Some(text);
                a.transition(Phase::Ready);
            }
            Err(error) => {
                self.end(Phase::Blocked, Some(error.into()), None);
            }
        }
    }

    fn claim(&mut self, key: AnswerKey) -> Result<Delivery> {
        let a = self
            .active
            .as_mut()
            .filter(|a| a.key == key)
            .ok_or(EngineError::Stale)?;
        if a.turn.phase() != Phase::Ready || a.signal.is_cancelled() || Instant::now() >= a.deadline
        {
            return Err(EngineError::NotReady);
        }
        let body = a.body.as_ref().ok_or(EngineError::NotReady)?.clone();
        a.deadline = Instant::now() + self.config.receipt_timeout;
        a.transition(Phase::Displaying);
        let lease = Arc::new(());
        self.writer = Arc::downgrade(&lease);
        Ok(Delivery {
            lease,
            expires: a.deadline,
            answer: key,
            body,
            signal: a.signal.clone(),
        })
    }

    fn confirm(&mut self, receipt: Receipt) -> Result<Status> {
        let r = &receipt.report;
        let s = self.session(&r.answer.session)?;
        if let Some((last, status)) = &s.last_receipt
            && last.grant.ptr_eq(&receipt.grant)
            && last.report == *r
        {
            return Ok(*status);
        }
        if !self.writer.ptr_eq(&receipt.grant) {
            return Err(EngineError::Stale);
        }
        let a = self
            .active
            .as_ref()
            .filter(|a| a.key == r.answer)
            .ok_or(EngineError::Stale)?;
        if a.turn.phase() != Phase::Displaying {
            return Err(EngineError::NotReady);
        }
        let body = a.body.as_ref().ok_or(EngineError::NotReady)?;
        let phase = match r.written {
            None => Phase::DisplayUnknown,
            Some(n) if !body.is_char_boundary(n) => return Err(EngineError::Invalid),
            Some(n) if n == body.len() => Phase::Completed,
            Some(_) => Phase::Partial,
        };
        // Never use an unseen suffix or a cancelled delivery as the next question's history.
        if phase == Phase::Completed && !a.signal.is_cancelled() {
            let session = self.session.as_mut().expect("active session");
            session.confirmed = Some(a.key.clone());
            session.suppressions.record(&a.question);
            session.evicted |= teaching::remember(
                &mut session.history,
                Exchange {
                    question: a.question.clone(),
                    answer: body.clone(),
                },
            );
        }
        let status = self.end(phase, None, r.written);
        self.session.as_mut().expect("active session").last_receipt = Some((receipt, status));
        Ok(status)
    }

    fn require_idle(&self, session: &SessionKey) -> Result<()> {
        self.session(session)?;
        if self.occupied() {
            return Err(EngineError::Busy);
        }
        Ok(())
    }

    fn command(&mut self, cmd: Command) {
        match cmd {
            #[cfg(test)]
            Command::Crash => panic!("injected session failure"),
            Command::Open(student, reply) => {
                let _ = reply.send(self.open(student));
            }
            Command::Preferences(session, preferences, reply) => {
                let result = self
                    .require_idle(&session)
                    .and_then(|()| self.set_preferences(preferences));
                let _ = reply.send(result);
            }
            Command::Model(session, authorized_id, provider, reply) => {
                let result = self.require_idle(&session).and_then(|()| {
                    if self.config.remote_student.is_none()
                        || crate::deployment(provider.as_ref())?.as_deref()
                            != Some(authorized_id.as_str())
                        || !crate::pricing_authorized(provider.as_ref(), &self.config)
                    {
                        return Err(EngineError::Unauthorized);
                    }
                    self.config.model = authorized_id;
                    self.supervisor.replace_model(provider.clone());
                    self.model = provider;
                    self.session.as_mut().expect("validated").retry = None;
                    Ok(())
                });
                let _ = reply.send(result);
            }
            Command::Confirmed(key, reply) => {
                let result = self.session(&key.session).and_then(|s| {
                    if s.confirmed.as_ref() != Some(&key) {
                        return Err(EngineError::Stale);
                    }
                    s.history.last().cloned().ok_or(EngineError::Stale)
                });
                let _ = reply.send(result);
            }
            Command::Navigate(key, action, reply) => {
                let result = self.require_idle(&key).and_then(|()| {
                    let s = self.session.as_mut().expect("validated");
                    let changed = !matches!(action, Navigate::Position);
                    self.seq += 1;
                    let fresh = BranchId(format!("{}-b{}", key.id, self.seq));
                    let restore = matches!(action, Navigate::Restore { .. });
                    let pos = s.trail.change(
                        action,
                        fresh,
                        &s.student.id,
                        &mut s.history,
                        &mut s.evicted,
                        &self.policy,
                    )?;
                    if restore {
                        s.suppressions = crate::teachers::Suppressions::from_history(&s.history);
                    }
                    if changed {
                        s.retry = None;
                        s.last_receipt = None;
                        s.confirmed = None;
                    }
                    Ok(pos)
                });
                let _ = reply.send(result);
            }
            Command::Close(key, reply) => {
                let result = self.require_idle(&key).and_then(|()| {
                    if self.config.remote_student.is_none() {
                        self.set_preferences(Default::default())?;
                    }
                    self.session = None;
                    Ok(())
                });
                let _ = reply.send(result);
            }
            Command::Ask(session, message, retry, hint, reference, reply) => {
                if reply.is_closed() {
                    return;
                }
                let result = self.start(
                    session,
                    message.as_text().unwrap_or_default(),
                    retry,
                    hint,
                    reference,
                );
                if let Err(Ok(ticket)) = reply.send(result) {
                    ticket.cancel();
                }
            }
            Command::Claim(key, reply) => {
                if let Err(Ok(_)) = reply.send(self.claim(key)) {
                    self.end(Phase::DisplayUnknown, None, None);
                }
            }
            Command::Confirm(receipt, reply) => {
                let _ = reply.send(self.confirm(receipt));
            }
            Command::Inspect(reply) => {
                let _ = reply.send(Ok(Snapshot {
                    workers: self.supervisor.len(),
                    active: self.active.as_ref().map(|a| a.turn.phase()),
                    confirmed_exchanges: self.session.as_ref().map_or(0, |s| s.history.len()),
                    storage_degraded: self.supervisor.degraded,
                    supervised_failures: self.supervisor.failures,
                }));
            }
        }
    }
}
