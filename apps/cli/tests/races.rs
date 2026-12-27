//! Race contracts at the public Engine API. Every test uses virtual time.
//! Model gates, not wall-clock sleeps, decide when a provider can finish.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tokio::{
    sync::Notify,
    time::{advance, timeout},
};
use wxt_domain::{AttemptId, Phase, SessionKey, StudentProfile, Usage};
use wxt_engine::{
    Config, Engine, EngineError, EngineHandle,
    ledger::{Attempt, AttemptState, ProfileRepository, Reservation, StoreFuture, UsageLedger},
    memory::MemoryStore,
    provider::ModelError,
};
use wxt_model::{MockModel, Scenario};

const Q: &str = "月光为什么能照出影子？";
const A: &str = "月光会被物体遮挡。";
const USAGE: Usage = Usage {
    input_tokens: 10,
    output_tokens: 9,
    cost_micros: 2,
};

fn profile(id: &str) -> StudentProfile {
    StudentProfile {
        id: id.into(),
        nickname: "小禾".to_owned(),
        grade: 6,
        language: "zh-CN".to_owned(),
        version: 1,
    }
}

struct Lab {
    engine: Engine,
    model: Arc<MockModel>,
    ledger: Arc<MemoryStore>,
    session: SessionKey,
}

async fn lab(scripts: impl IntoIterator<Item = Scenario>, config: Config) -> Lab {
    let ledger = Arc::new(MemoryStore::default());
    let student = ledger.save_profile(profile("a")).await.unwrap();
    let model = Arc::new(MockModel::new(scripts));
    let engine = Engine::start(model.clone(), ledger.clone(), config).unwrap();
    let session = engine.handle.open(student).await.unwrap();
    Lab {
        engine,
        model,
        ledger,
        session,
    }
}

async fn drained(handle: &EngineHandle) {
    for _ in 0..64 {
        if handle.snapshot().await.unwrap().workers == 0 {
            return;
        }
        tokio::task::yield_now().await;
    }
    panic!("completed provider was not reaped");
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Boundary {
    #[default]
    Reserved,
    Registered,
    Settling,
}

// Pause exactly one worker at the chosen storage boundary; retries run normally.
#[derive(Default)]
struct PausedLedger {
    inner: MemoryStore,
    at: Boundary,
    paused: AtomicBool,
    reached: Notify,
    resume: Notify,
}

impl PausedLedger {
    async fn pause_once(&self, at: Boundary) {
        if at == self.at && !self.paused.swap(true, Ordering::Relaxed) {
            self.reached.notify_one();
            self.resume.notified().await;
        }
    }
}

impl UsageLedger for PausedLedger {
    fn reserve(&self, r: Reservation) -> StoreFuture<'_, Attempt> {
        Box::pin(async move {
            let entry = self.inner.reserve(r).await?;
            self.pause_once(Boundary::Reserved).await;
            Ok(entry)
        })
    }
    fn authorize_send(&self, id: AttemptId) -> StoreFuture<'_, bool> {
        Box::pin(async move {
            let granted = self.inner.authorize_send(id).await?;
            self.pause_once(Boundary::Registered).await;
            Ok(granted)
        })
    }
    fn cancel(&self, id: AttemptId) -> StoreFuture<'_, Attempt> {
        self.inner.cancel(id)
    }
    fn settle(&self, id: AttemptId, usage: Usage) -> StoreFuture<'_, Attempt> {
        Box::pin(async move {
            self.pause_once(Boundary::Settling).await;
            self.inner.settle(id, usage).await
        })
    }
    fn get(&self, id: AttemptId) -> StoreFuture<'_, Option<Attempt>> {
        self.inner.get(id)
    }
}

#[tokio::test(start_paused = true)]
async fn r01_cancel_before_send_releases_the_reservation() {
    let ledger = Arc::new(PausedLedger::default());
    let student = ledger.inner.save_profile(profile("a")).await.unwrap();
    let provider = Arc::new(MockModel::new([Scenario::answer(A, USAGE)]));
    let engine = Engine::start(provider.clone(), ledger.clone(), Config::default()).unwrap();
    let session = engine.handle.open(student).await.unwrap();
    let mut turn = engine.handle.ask(&session, Q).await.unwrap();
    timeout(Duration::from_secs(1), ledger.reached.notified())
        .await
        .unwrap();
    turn.cancel();
    assert_eq!(turn.wait_finished().await.unwrap().phase, Phase::Cancelled);
    ledger.resume.notify_one();
    drained(&engine.handle).await;
    assert_eq!(provider.call_count(), 0);
    assert_eq!(
        ledger.get(turn.attempt).await.unwrap().unwrap().state,
        AttemptState::Released
    );
    engine.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn cancel_or_expire_between_committed_send_marker_and_model_entry() {
    for cancel in [true, false] {
        let ledger = Arc::new(PausedLedger {
            at: Boundary::Registered,
            ..Default::default()
        });
        let student = ledger.inner.save_profile(profile("a")).await.unwrap();
        let model = Arc::new(MockModel::new([Scenario::answer(A, USAGE)]));
        let engine = Engine::start(model.clone(), ledger.clone(), Config::default()).unwrap();
        let h = &engine.handle;
        let session = h.open(student).await.unwrap();
        let mut t = h.ask(&session, Q).await.unwrap();
        timeout(Duration::from_secs(1), ledger.reached.notified())
            .await
            .unwrap();
        let expected = if cancel {
            t.cancel();
            Phase::Cancelled
        } else {
            advance(Config::default().turn_timeout).await;
            Phase::TimedOut
        };
        assert_eq!(t.wait_finished().await.unwrap().phase, expected);
        ledger.resume.notify_one();
        drained(h).await;
        assert_eq!(model.call_count(), 0);
        assert!(h.claim(&t.answer).await.is_err());
        assert_eq!(
            ledger.get(t.attempt.clone()).await.unwrap().unwrap().state,
            AttemptState::Pending
        );
        assert!(!ledger.authorize_send(t.attempt).await.unwrap());
        engine.shutdown().await.unwrap();
    }
}

#[tokio::test(start_paused = true)]
async fn r02_r06_ignored_cancel_allows_new_question_but_only_the_old_bill_survives() {
    let (late, gate) = Scenario::answer("过期文字", USAGE).ignore_cancel().pause();
    let l = lab([late, Scenario::answer(A, USAGE)], Config::default()).await;
    let h = &l.engine.handle;
    let mut old = h.ask(&l.session, "晚霞为什么是红色的？").await.unwrap();
    timeout(Duration::from_secs(1), gate.started())
        .await
        .unwrap();
    old.cancel();
    assert_eq!(old.wait_finished().await.unwrap().phase, Phase::Cancelled);
    let mut new = h.ask(&l.session, Q).await.unwrap();
    assert_eq!(new.wait_ready().await.unwrap().phase, Phase::Ready);
    gate.release();
    drained(h).await;
    assert!(h.claim(&old.answer).await.is_err());
    assert_eq!(h.snapshot().await.unwrap().confirmed_exchanges, 0);
    let shown = h.claim(&new.answer).await.unwrap();
    assert_eq!(shown.body, A);
    h.confirm(shown.receipt(Some(shown.body.len())))
        .await
        .unwrap();
    assert_eq!(h.snapshot().await.unwrap().confirmed_exchanges, 1);
    assert_eq!(old.status().phase, Phase::Cancelled);
    assert_eq!(
        l.ledger.get(old.attempt).await.unwrap().unwrap().actual,
        Some(USAGE)
    );
    assert_eq!(l.model.call_count(), 2);
    l.engine.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn r03_r04_cancel_before_or_after_ready_always_revokes_unclaimed_text() {
    for already_ready in [false, true] {
        let (script, gate) = Scenario::answer(A, USAGE).ignore_cancel().pause();
        let l = lab([script], Config::default()).await;
        let h = &l.engine.handle;
        let mut t = h.ask(&l.session, Q).await.unwrap();
        timeout(Duration::from_secs(1), gate.started())
            .await
            .unwrap();
        gate.release();
        if already_ready {
            assert_eq!(t.wait_ready().await.unwrap().phase, Phase::Ready);
        }
        t.cancel();
        assert!(h.claim(&t.answer).await.is_err());
        assert_eq!(t.wait_finished().await.unwrap().phase, Phase::Cancelled);
        drained(h).await;
        assert_eq!(h.snapshot().await.unwrap().confirmed_exchanges, 0);
        assert_eq!(
            l.ledger.get(t.attempt).await.unwrap().unwrap().actual,
            Some(USAGE)
        );
        l.engine.shutdown().await.unwrap();
    }
}

#[tokio::test(start_paused = true)]
async fn r05_after_grant_record_actual_utf8_prefix_only() {
    let l = lab([Scenario::answer(A, USAGE)], Config::default()).await;
    let h = &l.engine.handle;
    let mut t = h.ask(&l.session, Q).await.unwrap();
    assert_eq!(t.wait_ready().await.unwrap().phase, Phase::Ready);
    let grant = h.claim(&t.answer).await.unwrap();
    assert!(h.claim(&t.answer).await.is_err());
    let bytes = "月光".len();
    assert_eq!(&grant.body[..bytes], "月光");
    assert_eq!(
        h.confirm(grant.receipt(Some(1))).await,
        Err(EngineError::Invalid)
    );
    t.cancel();
    assert!(grant.stop_requested());
    let receipt = grant.receipt(Some(bytes));
    let status = h.confirm(receipt.clone()).await.unwrap();
    assert_eq!(status.phase, Phase::Partial);
    assert_eq!(status.written, Some(bytes));
    assert_eq!(t.wait_finished().await.unwrap(), status);
    assert_eq!(h.confirm(receipt).await.unwrap(), status);
    assert_eq!(h.snapshot().await.unwrap().confirmed_exchanges, 0);
    l.engine.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn r07_closed_profile_cannot_publish_into_the_next_session() {
    let (late, gate) = Scenario::answer(A, USAGE).ignore_cancel().pause();
    let l = lab([late], Config::default()).await;
    let h = &l.engine.handle;
    let mut old = h.ask(&l.session, Q).await.unwrap();
    timeout(Duration::from_secs(1), gate.started())
        .await
        .unwrap();
    assert_eq!(h.close(&l.session).await, Err(EngineError::Busy));
    old.cancel();
    assert_eq!(old.wait_finished().await.unwrap().phase, Phase::Cancelled);
    h.close(&l.session).await.unwrap();
    let other = l.ledger.save_profile(profile("b")).await.unwrap();
    let new_key = h.open(other).await.unwrap();
    assert_ne!(new_key, l.session);
    gate.release();
    drained(h).await;
    assert!(h.claim(&old.answer).await.is_err());
    assert!(h.ask(&l.session, Q).await.is_err());
    let entry = l.ledger.get(old.attempt).await.unwrap().unwrap();
    assert_eq!(entry.reservation.student_id, profile("a").id);
    assert_eq!(entry.actual, Some(USAGE));
    assert_eq!(h.snapshot().await.unwrap().confirmed_exchanges, 0);
    l.engine.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn r08_cancellation_bypasses_full_mailbox() {
    let (blocked, gate) = Scenario::answer(A, USAGE).pause();
    let l = lab(
        [blocked],
        Config {
            mailbox: 1,
            ..Config::default()
        },
    )
    .await;
    let h = &l.engine.handle;
    let mut t = h.ask(&l.session, Q).await.unwrap();
    timeout(Duration::from_secs(1), gate.started())
        .await
        .unwrap();
    // Both futures get their first poll in this same task, before the actor runs.
    let (queued, ()) = tokio::join!(biased; h.snapshot(), async {
        assert_eq!(h.snapshot().await, Err(EngineError::Busy));
        t.cancel();
    });
    queued.unwrap();
    assert_eq!(t.wait_finished().await.unwrap().phase, Phase::Cancelled);
    drained(h).await;
    assert_eq!(
        l.ledger.get(t.attempt).await.unwrap().unwrap().state,
        AttemptState::Pending
    );
    l.engine.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn r09_unclaimed_turn_expires_and_missing_receipt_never_counts_as_displayed() {
    for claim in [false, true] {
        let l = lab(
            [Scenario::answer(A, USAGE)],
            Config {
                turn_timeout: Duration::from_secs(10),
                receipt_timeout: Duration::from_secs(2),
                ..Config::default()
            },
        )
        .await;
        let h = &l.engine.handle;
        let mut t = h.ask(&l.session, Q).await.unwrap();
        t.wait_ready().await.unwrap();
        let (expected, late_receipt) = if claim {
            let grant = h.claim(&t.answer).await.unwrap();
            t.cancel();
            assert!(grant.stop_requested());
            advance(Duration::from_secs(2)).await;
            (Phase::DisplayUnknown, Some(grant.receipt(Some(A.len()))))
        } else {
            advance(Duration::from_secs(10)).await;
            (Phase::TimedOut, None)
        };
        assert_eq!(t.wait_finished().await.unwrap().phase, expected);
        if let Some(receipt) = late_receipt {
            assert_eq!(h.confirm(receipt).await, Err(EngineError::Stale));
        }
        assert!(h.claim(&t.answer).await.is_err());
        assert_eq!(h.snapshot().await.unwrap().confirmed_exchanges, 0);
        l.engine.shutdown().await.unwrap();
    }
}

#[tokio::test(start_paused = true)]
async fn r10_saturated_workers_refuse_new_request_without_sending() {
    let (late, gate) = Scenario::answer(A, USAGE).ignore_cancel().pause();
    let l = lab(
        [late, Scenario::answer(A, USAGE)],
        Config {
            max_workers: 1,
            ..Config::default()
        },
    )
    .await;
    let h = &l.engine.handle;
    let mut old = h.ask(&l.session, Q).await.unwrap();
    timeout(Duration::from_secs(1), gate.started())
        .await
        .unwrap();
    old.cancel();
    old.wait_finished().await.unwrap();
    assert!(matches!(h.ask(&l.session, Q).await, Err(EngineError::Busy)));
    assert_eq!(l.model.call_count(), 1);
    gate.release();
    drained(h).await;
    let mut next = h.ask(&l.session, Q).await.unwrap();
    assert_eq!(next.wait_ready().await.unwrap().phase, Phase::Ready);
    l.engine.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn r11_deadline_wins_a_tie_and_retry_requires_current_answer_identity() {
    let deadline = Duration::from_secs(5);
    let l = lab(
        [
            Scenario::answer(A, USAGE).with_delay(deadline),
            Scenario::failure(ModelError::Interrupted, None),
            Scenario::answer(A, USAGE),
        ],
        Config {
            turn_timeout: deadline,
            ..Config::default()
        },
    )
    .await;
    let h = &l.engine.handle;
    let mut first = h.ask(&l.session, Q).await.unwrap();
    assert_eq!(first.wait_finished().await.unwrap().phase, Phase::TimedOut);
    drained(h).await;
    assert!(h.claim(&first.answer).await.is_err());
    assert_eq!(l.model.call_count(), 1);
    let mut failed = h.retry(&first.answer).await.unwrap();
    assert_eq!(failed.wait_finished().await.unwrap().phase, Phase::Failed);
    assert!(h.retry(&first.answer).await.is_err());
    assert_eq!(l.model.call_count(), 2);
    let mut third = h.retry(&failed.answer).await.unwrap();
    assert_eq!(third.answer.turn, first.answer.turn);
    assert_eq!(third.task, first.task);
    assert_eq!(third.branch, first.branch);
    assert_ne!(third.attempt, first.attempt);
    assert_ne!(third.answer.version, failed.answer.version);
    assert_ne!(third.attempt, failed.attempt);
    assert_eq!(third.wait_ready().await.unwrap().phase, Phase::Ready);
    assert!(h.claim(&failed.answer).await.is_err());
    assert_eq!(h.claim(&third.answer).await.unwrap().body, A);
    l.engine.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn call_timeout_ends_an_unresponsive_model_before_the_turn_expires() {
    let (script, gate) = Scenario::answer(A, USAGE).ignore_cancel().pause();
    let call_timeout = Duration::from_secs(3);
    let l = lab(
        [script],
        Config {
            call_timeout,
            ..Config::default()
        },
    )
    .await;
    let h = &l.engine.handle;
    let mut turn = h.ask(&l.session, Q).await.unwrap();
    timeout(Duration::from_secs(1), gate.started())
        .await
        .unwrap();
    advance(call_timeout).await;
    let status = timeout(Duration::from_secs(1), turn.wait_finished())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(status.phase, Phase::TimedOut);
    assert_eq!(status.error, Some(EngineError::Timeout));
    gate.release();
    drained(h).await;
    assert_eq!(
        l.ledger.get(turn.attempt).await.unwrap().unwrap().state,
        AttemptState::Pending
    );
    assert!(h.claim(&turn.answer).await.is_err());
    assert_eq!(l.model.call_count(), 1);
    l.engine.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn r12_late_settlement_during_retry_keeps_the_current_answer_and_both_bills() {
    let ledger = Arc::new(PausedLedger {
        at: Boundary::Settling,
        ..PausedLedger::default()
    });
    let student = ledger.inner.save_profile(profile("a")).await.unwrap();
    let old_usage = Usage {
        cost_micros: 1,
        ..USAGE
    };
    let model = Arc::new(MockModel::new([
        Scenario::answer("旧答案", old_usage),
        Scenario::answer(A, USAGE),
    ]));
    let deadline = Duration::from_secs(5);
    let config = Config {
        turn_timeout: deadline,
        ..Config::default()
    };
    let engine = Engine::start(model.clone(), ledger.clone(), config).unwrap();
    let h = &engine.handle;
    let session = h.open(student).await.unwrap();
    let mut old = h.ask(&session, Q).await.unwrap();
    timeout(Duration::from_secs(1), ledger.reached.notified())
        .await
        .unwrap();
    advance(deadline).await;
    assert_eq!(old.wait_finished().await.unwrap().phase, Phase::TimedOut);
    let mut new = h.retry(&old.answer).await.unwrap();
    assert_eq!(new.answer.turn, old.answer.turn);
    assert_ne!(new.answer.version, old.answer.version);
    assert_ne!(new.attempt, old.attempt);
    assert_eq!(new.wait_ready().await.unwrap().phase, Phase::Ready);
    ledger.resume.notify_one();
    drained(h).await;
    assert!(h.claim(&old.answer).await.is_err());
    assert_eq!(old.status().phase, Phase::TimedOut);
    let grant = h.claim(&new.answer).await.unwrap();
    assert_eq!(grant.body, A);
    h.confirm(grant.receipt(Some(A.len()))).await.unwrap();
    assert_eq!(h.snapshot().await.unwrap().confirmed_exchanges, 1);
    assert_eq!(
        ledger.get(old.attempt).await.unwrap().unwrap().actual,
        Some(old_usage)
    );
    assert_eq!(
        ledger.get(new.attempt).await.unwrap().unwrap().actual,
        Some(USAGE)
    );
    assert_eq!(model.call_count(), 2);
    engine.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn review_only_receives_a_complete_answer_that_arrives_before_expiry() {
    // M0 review is synchronous. Exercise both sides of the deadline at its input.
    let deadline = Duration::from_secs(3);
    for (delay, expected) in [
        (Duration::from_secs(2), Phase::Blocked),
        (deadline, Phase::TimedOut),
    ] {
        let l = lab(
            [Scenario::answer("回答的末尾被拦截[BLOCKED]", USAGE).with_delay(delay)],
            Config {
                turn_timeout: deadline,
                ..Config::default()
            },
        )
        .await;
        let h = &l.engine.handle;
        let mut t = h.ask(&l.session, Q).await.unwrap();
        assert_eq!(t.wait_ready().await.unwrap().phase, expected);
        assert!(h.claim(&t.answer).await.is_err());
        assert_eq!(h.snapshot().await.unwrap().confirmed_exchanges, 0);
        drained(h).await;
        if expected == Phase::Blocked {
            assert_eq!(
                l.ledger.get(t.attempt).await.unwrap().unwrap().actual,
                Some(USAGE)
            );
        }
        l.engine.shutdown().await.unwrap();
    }
}

#[tokio::test(start_paused = true)]
async fn r19_shutdown_collects_late_usage_and_never_offers_stale_text() {
    let (late, gate) = Scenario::answer(A, USAGE).ignore_cancel().pause();
    let l = lab([late], Config::default()).await;
    let h = l.engine.handle.clone();
    let t = h.ask(&l.session, Q).await.unwrap();
    timeout(Duration::from_secs(1), gate.started())
        .await
        .unwrap();
    h.request_shutdown();
    gate.release();
    l.engine.shutdown().await.unwrap();
    assert!(matches!(h.claim(&t.answer).await, Err(EngineError::Closed)));
    assert_eq!(
        l.ledger.get(t.attempt).await.unwrap().unwrap().actual,
        Some(USAGE)
    );
}

#[tokio::test(start_paused = true)]
async fn shutdown_times_out_without_releasing_a_possibly_sent_request() {
    let (stuck, gate) = Scenario::answer(A, USAGE).ignore_cancel().pause();
    let l = lab([stuck], Config::default()).await;
    let t = l.engine.handle.ask(&l.session, Q).await.unwrap();
    timeout(Duration::from_secs(1), gate.started())
        .await
        .unwrap();
    assert_eq!(l.engine.shutdown().await, Err(EngineError::Timeout));
    gate.release();
    let attempt = l.ledger.get(t.attempt).await.unwrap().unwrap();
    assert!(matches!(
        attempt.state,
        AttemptState::MayHaveSent | AttemptState::Pending
    ));
    assert_eq!(
        attempt.accounted_usage(),
        Some(attempt.reservation.estimated)
    );
    assert_eq!(l.model.call_count(), 1);
}

#[tokio::test(start_paused = true)]
async fn r20_repeated_cancel_and_close_returns_to_zero_workers() {
    for _ in 0..16 {
        let (blocked, gate) = Scenario::answer(A, USAGE).pause();
        let l = lab([blocked], Config::default()).await;
        let h = &l.engine.handle;
        let mut t = h.ask(&l.session, Q).await.unwrap();
        timeout(Duration::from_secs(1), gate.started())
            .await
            .unwrap();
        t.cancel();
        assert_eq!(t.wait_finished().await.unwrap().phase, Phase::Cancelled);
        drained(h).await;
        h.close(&l.session).await.unwrap();
        l.engine.shutdown().await.unwrap();
    }
}
