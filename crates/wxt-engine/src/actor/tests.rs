//! No host, model crate, network, real clock or disk required.
use super::*;
use crate::{
    Engine,
    ledger::{Attempt, AttemptState, ProfileRepository, Reservation, StoreFuture},
    memory::MemoryStore,
    provider::{Generation, ModelCapabilities, ModelRequest, ModelResponse, Support},
};
use std::sync::atomic::{AtomicUsize, Ordering};
use tokio::time::advance;
use wxt_domain::Usage;

#[derive(Default)]
struct Provider {
    deployment: Option<&'static str>,
    pricing: crate::provider::PricingMode,
    estimate: Option<u64>,
    expect_follow_up: bool,
    panic_id: bool,
    calls: AtomicUsize,
    incomplete_chunks: Option<AtomicUsize>,
    panic_preparing: bool,
    panic_generating: bool,
}
impl ModelProvider for Provider {
    fn model_id(&self) -> Option<&str> {
        assert!(!self.panic_id, "injected deployment lookup fault");
        self.deployment
    }

    fn pricing_mode(&self) -> crate::provider::PricingMode {
        self.pricing
    }

    fn max_cost_micros(&self, _: u64, _: u64) -> Option<u64> {
        self.estimate
    }
    fn capabilities(&self) -> ModelCapabilities {
        assert!(!self.panic_preparing, "injected adapter fault");
        ModelCapabilities {
            text: Support::Verified,
            system: Support::Verified,
            context_window: 8192,
            max_output_tokens: 512,
            ..Default::default()
        }
    }
    fn estimate_tokens(&self, _: &ModelRequest) -> u64 {
        300
    }
    fn generate(&self, request: ModelRequest, _: CancellationToken) -> Generation<'_> {
        Box::pin(async move {
            let n = self.calls.fetch_add(1, Ordering::Relaxed);
            if self.expect_follow_up {
                assert_eq!(request.history.len(), 1);
                assert_eq!(request.history[0].question, "为什么天空是蓝色的？");
                assert_eq!(request.history[0].answer, "合成回答");
                assert!(request.system.contains("默认简答"));
            }
            if let Some(chunks) = &self.incomplete_chunks {
                loop {
                    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                    chunks.fetch_add(1, Ordering::Relaxed);
                }
            }
            assert!(
                !self.panic_generating || n != 0,
                "injected model task fault"
            );
            ModelResponse {
                result: Ok("合成回答".into()),
                usage: Some(Usage::default()),
            }
        })
    }
}
async fn student(db: &MemoryStore, id: &str) -> StudentProfile {
    db.save_profile(StudentProfile {
        id: id.into(),
        nickname: "小禾".into(),
        grade: 6,
        language: "zh".into(),
        version: 1,
    })
    .await
    .unwrap()
}

fn remote_config() -> Config {
    Config {
        remote_student: Some("A".into()),
        model: "flash".into(),
        account: "deepseek".into(),
        account_limit: crate::ledger::Limit {
            max_cost_micros: 40,
            ..Default::default()
        },
        ..Default::default()
    }
}

#[tokio::test(start_paused = true)]
async fn remote_provider_needs_consent_deployment_student_and_budget() {
    let provider = Arc::new(Provider {
        deployment: Some("flash"),
        ..Default::default()
    });
    let db = Arc::new(MemoryStore::default());
    for config in [
        Config {
            remote_student: None,
            ..remote_config()
        },
        Config {
            model: "other".into(),
            ..remote_config()
        },
        Config {
            account_limit: Default::default(),
            ..remote_config()
        },
    ] {
        assert!(matches!(
            Engine::start(provider.clone(), db.clone(), config),
            Err(EngineError::Unauthorized)
        ));
    }
    let engine = Engine::start(provider.clone(), db.clone(), remote_config()).unwrap();
    let h = &engine.handle;
    assert_eq!(
        h.open(student(&db, "B").await).await,
        Err(EngineError::Unauthorized)
    );
    let session = h.open(student(&db, "A").await).await.unwrap();
    let mut no_price = h.ask(&session, "月光是什么？").await.unwrap();
    assert_eq!(
        no_price.wait_finished().await.unwrap().error,
        Some(EngineError::Unauthorized)
    );
    assert_eq!(provider.calls.load(Ordering::Relaxed), 0);
    let expensive = Arc::new(Provider {
        deployment: Some("pro"),
        estimate: Some(41),
        ..Default::default()
    });
    h.change_model(&session, "pro".into(), expensive.clone())
        .await
        .unwrap();
    let mut over = h.ask(&session, "月光是什么？").await.unwrap();
    assert_eq!(
        over.wait_finished().await.unwrap().error,
        Some(EngineError::Storage(StoreError::BudgetExceeded))
    );
    assert_eq!(expensive.calls.load(Ordering::Relaxed), 0);
    engine.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn unpriced_and_local_free_providers_require_finite_request_and_token_caps() {
    use crate::provider::PricingMode;
    for mode in [PricingMode::ProviderBilled, PricingMode::LocalFree] {
        let provider = Arc::new(Provider {
            deployment: Some("custom-model"),
            pricing: mode,
            estimate: None,
            ..Default::default()
        });
        let db = Arc::new(MemoryStore::default());
        // Rejected without explicit allow_unpriced or without finite token/request caps.
        for bad in [
            Config {
                remote_student: Some("A".into()),
                model: "custom-model".into(),
                account: "openai-compat".into(),
                allow_unpriced: false,
                account_limit: crate::ledger::Limit {
                    max_requests: 5,
                    max_tokens: 1000,
                    ..Default::default()
                },
                ..Default::default()
            },
            Config {
                remote_student: Some("A".into()),
                model: "custom-model".into(),
                account: "openai-compat".into(),
                allow_unpriced: true,
                account_limit: crate::ledger::Limit {
                    max_requests: 5,
                    ..Default::default()
                },
                ..Default::default()
            },
        ] {
            assert!(matches!(
                Engine::start(provider.clone(), db.clone(), bad),
                Err(EngineError::Unauthorized)
            ));
        }

        // Accepted when allow_unpriced = true and both request & token caps are finite.
        let cap = crate::ledger::Limit {
            max_cost_micros: i64::MAX as u64,
            max_requests: 2,
            max_tokens: 900, // estimate_tokens()=300 + output_tokens=512 = 812 -> fits once, blocks second!
        };
        let engine = Engine::start(
            provider.clone(),
            db.clone(),
            Config {
                remote_student: Some("A".into()),
                model: "custom-model".into(),
                account: "openai-compat".into(),
                allow_unpriced: true,
                output_tokens: 512,
                account_limit: cap,
                student_limit: cap,
                ..Default::default()
            },
        )
        .unwrap();
        let h = &engine.handle;
        let session = h.open(student(&db, "A").await).await.unwrap();
        let mut t1 = h.ask(&session, "月光是什么？").await.unwrap();
        assert_eq!(t1.wait_ready().await.unwrap().phase, Phase::Ready);
        let row = db.get(t1.attempt).await.unwrap().unwrap();
        assert_eq!(row.reservation.estimated.cost_micros, 0);
        let d = h.claim(&t1.answer).await.unwrap();
        h.confirm(d.receipt(Some(d.body.len()))).await.unwrap();
        assert_eq!(provider.calls.load(Ordering::Relaxed), 1);
        engine.shutdown().await.unwrap();
    }
}

#[tokio::test(start_paused = true)]
async fn same_service_switch_keeps_confirmed_history_and_preferences() {
    let db = Arc::new(MemoryStore::default());
    let initial = Arc::new(Provider {
        deployment: Some("flash"),
        estimate: Some(10),
        ..Default::default()
    });
    let next = Arc::new(Provider {
        deployment: Some("pro"),
        estimate: Some(40),
        expect_follow_up: true,
        ..Default::default()
    });
    let engine = Engine::start(initial.clone(), db.clone(), remote_config()).unwrap();
    let h = &engine.handle;
    let session = h.open(student(&db, "A").await).await.unwrap();
    let broken = Arc::new(Provider {
        panic_id: true,
        ..Default::default()
    });
    assert_eq!(
        h.change_model(&session, "pro".into(), broken).await,
        Err(EngineError::Task)
    );
    assert_eq!(
        h.change_model(&session, "wrong".into(), next.clone()).await,
        Err(EngineError::Unauthorized)
    );
    for (model, question, reservation) in [
        ("flash", "为什么天空是蓝色的？", 10),
        ("pro", "那为什么傍晚又是红色的？", 40),
    ] {
        if model == "pro" {
            h.preferences(
                &session,
                wxt_domain::Preferences {
                    brief: true,
                    ..Default::default()
                },
            )
            .await
            .unwrap();
            h.change_model(&session, model.into(), next.clone())
                .await
                .unwrap();
        }
        let mut t = h.ask(&session, question).await.unwrap();
        assert_eq!(t.wait_ready().await.unwrap().phase, Phase::Ready);
        let row = db.get(t.attempt).await.unwrap().unwrap();
        assert_eq!(row.reservation.model, model);
        assert_eq!(row.reservation.estimated.cost_micros, reservation);
        let answer = h.claim(&t.answer).await.unwrap();
        h.confirm(answer.receipt(Some(answer.body.len())))
            .await
            .unwrap();
    }
    assert_eq!(initial.calls.load(Ordering::Relaxed), 1);
    assert_eq!(next.calls.load(Ordering::Relaxed), 1);
    engine.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn r12_continuous_fragments_do_not_extend_the_whole_turn() {
    use std::time::Duration;
    let db = Arc::new(MemoryStore::default());
    let model = Arc::new(Provider {
        incomplete_chunks: Some(AtomicUsize::new(0)),
        ..Default::default()
    });
    let engine = Engine::start(
        model.clone(),
        db.clone(),
        Config {
            turn_timeout: Duration::from_secs(5),
            call_timeout: Duration::from_secs(60),
            ..Default::default()
        },
    )
    .unwrap();
    let h = &engine.handle;
    let session = h.open(student(&db, "A").await).await.unwrap();
    let mut t = h.ask(&session, "问题").await.unwrap();
    assert_eq!(t.wait_finished().await.unwrap().phase, Phase::TimedOut);
    assert!(h.claim(&t.answer).await.is_err());
    assert!(!t.trace().contains(&Phase::Ready));
    engine.shutdown().await.unwrap();
    let fragments = model.incomplete_chunks.as_ref().unwrap();
    assert!((4..=5).contains(&fragments.load(Ordering::Relaxed)));
    assert_eq!(
        db.get(t.attempt).await.unwrap().unwrap().state,
        AttemptState::Pending
    );
}

#[tokio::test(start_paused = true)]
async fn r13_review_finishing_at_deadline_cannot_grant_display() {
    let model = Arc::new(Provider::default());
    let ledger = Arc::new(MemoryStore::default());
    let profile = student(&ledger, "A").await;
    let mut actor = Actor {
        supervisor: Supervisor::new(model.clone(), ledger),
        model,
        policy: TeachingPolicy::bundled().unwrap(),
        config: Config::default(),
        namespace: "test".into(),
        stop: CancellationToken::new(),
        seq: 0,
        session: None,
        active: None,
        writer: Weak::new(),
    };
    let session = actor.open(profile).unwrap();
    let mut ticket = actor.start(session, "问题", None, None, None).unwrap();
    let done = actor.supervisor.next().await;
    actor.active.as_mut().unwrap().transition(Phase::Reviewing);
    advance(actor.config.turn_timeout).await;
    actor.review_finished(done.key, Ok(done.result.unwrap()));
    assert_eq!(ticket.wait_finished().await.unwrap().phase, Phase::TimedOut);
    assert!(!ticket.trace().contains(&Phase::Ready));
    assert!(actor.claim(ticket.answer).is_err());
}

#[tokio::test(start_paused = true)]
async fn r14_provider_panic_isolated_before_and_after_send() {
    for preparing in [true, false] {
        let model = Arc::new(Provider {
            panic_preparing: preparing,
            panic_generating: true,
            ..Default::default()
        });
        let db = Arc::new(MemoryStore::default());
        let engine = Engine::start(model.clone(), db.clone(), Config::default()).unwrap();
        let h = &engine.handle;
        let session = h.open(student(&db, "A").await).await.unwrap();
        let result = h.ask(&session, "问题").await;
        if preparing {
            assert!(matches!(result, Err(EngineError::Task)));
            assert_eq!(model.calls.load(Ordering::Relaxed), 0);
        } else {
            let mut ticket = result.unwrap();
            assert_eq!(
                ticket.wait_finished().await.unwrap().error,
                Some(EngineError::Task)
            );
            assert_eq!(
                db.get(ticket.attempt).await.unwrap().unwrap().state,
                AttemptState::Pending
            );
            assert!(h.claim(&ticket.answer).await.is_err());
            let mut next = h.ask(&session, "下一问").await.unwrap();
            assert_eq!(next.wait_ready().await.unwrap().phase, Phase::Ready);
        }
        let state = h.snapshot().await.unwrap();
        assert_eq!(state.workers, 0);
        assert_eq!(state.supervised_failures, 1);
        engine.shutdown().await.unwrap();
    }
}

#[tokio::test(start_paused = true)]
async fn r15_actor_panic_revokes_outstanding_delivery_and_closes_handles() {
    let db = Arc::new(MemoryStore::default());
    let model = Arc::new(Provider::default());
    let engine = Engine::start(model.clone(), db.clone(), Config::default()).unwrap();
    let h = &engine.handle;
    let session = h.open(student(&db, "A").await).await.unwrap();
    let mut ticket = h.ask(&session, "问题").await.unwrap();
    ticket.wait_ready().await.unwrap();
    let grant = h.claim(&ticket.answer).await.unwrap();
    assert!(h.tx.try_send(Command::Crash).is_ok());
    h.tx.closed().await;
    assert!(grant.stop_requested());
    assert_eq!(ticket.wait_finished().await, Err(EngineError::Closed));
    assert!(matches!(
        h.ask(&session, "再问").await,
        Err(EngineError::Closed)
    ));
    assert_eq!(engine.shutdown().await, Err(EngineError::Task));
    assert_eq!(model.calls.load(Ordering::Relaxed), 1);
}

enum Fault {
    SendUnavailable,
    SendBusy { committed: bool },
    Settlement,
    SecondAdmissionAndSettlement,
}

struct FaultyLedger {
    db: MemoryStore,
    fault: Fault,
}
impl UsageLedger for FaultyLedger {
    fn reserve(&self, r: Reservation) -> StoreFuture<'_, Attempt> {
        if matches!(self.fault, Fault::SecondAdmissionAndSettlement)
            && r.attempt_id.0.ends_with("-op2")
        {
            return Box::pin(async { Err(StoreError::Busy) });
        }
        self.db.reserve(r)
    }
    fn authorize_send(&self, id: AttemptId) -> StoreFuture<'_, bool> {
        match self.fault {
            Fault::SendUnavailable => Box::pin(async { Err(StoreError::Unavailable) }),
            Fault::SendBusy { committed } => Box::pin(async move {
                if committed {
                    assert!(self.db.authorize_send(id).await?);
                }
                Err(StoreError::Busy)
            }),
            _ => self.db.authorize_send(id),
        }
    }
    fn cancel(&self, id: AttemptId) -> StoreFuture<'_, Attempt> {
        self.db.cancel(id)
    }
    fn settle(&self, _: AttemptId, _: Usage) -> StoreFuture<'_, Attempt> {
        Box::pin(async { Err(StoreError::Busy) })
    }
    fn get(&self, id: AttemptId) -> StoreFuture<'_, Option<Attempt>> {
        self.db.get(id)
    }
}

#[tokio::test(start_paused = true)]
async fn r16_failed_send_marker_or_settlement_stops_new_calls() {
    for fail_at_send in [true, false] {
        let db = Arc::new(FaultyLedger {
            db: MemoryStore::default(),
            fault: if fail_at_send {
                Fault::SendUnavailable
            } else {
                Fault::Settlement
            },
        });
        let model = Arc::new(Provider::default());
        let engine = Engine::start(model.clone(), db.clone(), Config::default()).unwrap();
        let h = &engine.handle;
        let session = h.open(student(&db.db, "A").await).await.unwrap();
        let mut t = h.ask(&session, "问题").await.unwrap();
        let unavailable = EngineError::Storage(StoreError::Unavailable);
        assert_eq!(t.wait_finished().await.unwrap().error, Some(unavailable));
        assert!(h.claim(&t.answer).await.is_err());
        let entry = db.get(t.attempt).await.unwrap().unwrap();
        assert_eq!(
            entry.state,
            if fail_at_send {
                AttemptState::Reserved
            } else {
                AttemptState::MayHaveSent
            }
        );
        assert!(entry.accounted_usage().is_some());
        assert!(h.snapshot().await.unwrap().storage_degraded);
        assert!(matches!(h.ask(&session,"再问").await, Err(e) if e == unavailable));
        assert_eq!(engine.shutdown().await, Err(unavailable));
        assert_eq!(
            model.calls.load(Ordering::Relaxed),
            usize::from(!fail_at_send)
        );
    }
}

#[tokio::test(start_paused = true)]
async fn no_profile_switch_while_old_terminal_writer_is_alive() {
    for expire in [true, false] {
        let db = Arc::new(MemoryStore::default());
        let engine =
            Engine::start(Arc::new(Provider::default()), db.clone(), Config::default()).unwrap();
        let h = &engine.handle;
        let session = h.open(student(&db, "A").await).await.unwrap();
        let other = student(&db, "B").await;
        let mut t = h.ask(&session, "问题").await.unwrap();
        t.wait_ready().await.unwrap();
        let grant = h.claim(&t.answer).await.unwrap();
        if expire {
            advance(Config::default().receipt_timeout).await;
        } else {
            h.confirm(grant.receipt(None)).await.unwrap();
        }
        assert_eq!(
            t.wait_finished().await.unwrap().phase,
            Phase::DisplayUnknown
        );
        assert!(grant.stop_requested());
        assert_eq!(h.open(other.clone()).await, Err(EngineError::Busy));
        assert_eq!(h.close(&session).await, Err(EngineError::Busy));
        assert!(matches!(
            h.ask(&session, "问题").await,
            Err(EngineError::Busy)
        ));
        drop(grant);
        h.open(other).await.unwrap();
        assert_eq!(h.snapshot().await.unwrap().confirmed_exchanges, 0);
        engine.shutdown().await.unwrap();
    }
}

#[tokio::test(start_paused = true)]
async fn evicted_exchange_never_silently_changes_ordinal_references() {
    let db = Arc::new(MemoryStore::default());
    let model = Arc::new(Provider::default());
    let engine = Engine::start(model.clone(), db.clone(), Config::default()).unwrap();
    let h = &engine.handle;
    let session = h.open(student(&db, "A").await).await.unwrap();
    for i in 0..65 {
        let mut t = h.ask(&session, format!("问题{i}")).await.unwrap();
        t.wait_ready().await.unwrap();
        let d = h.claim(&t.answer).await.unwrap();
        h.confirm(d.receipt(Some(d.body.len()))).await.unwrap();
    }
    assert_eq!(h.snapshot().await.unwrap().confirmed_exchanges, 64);
    assert!(matches!(
        h.ask(&session, "只解释第二问").await,
        Err(EngineError::Teaching(TeachingError::NeedsClarification))
    ));
    assert_eq!(model.calls.load(Ordering::Relaxed), 65);
    engine.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn old_receipt_cannot_be_relabelled_to_confirm_a_new_delivery() {
    let db = Arc::new(MemoryStore::default());
    let engine =
        Engine::start(Arc::new(Provider::default()), db.clone(), Config::default()).unwrap();
    let h = &engine.handle;
    let session = h.open(student(&db, "A").await).await.unwrap();
    let mut first = h.ask(&session, "第一题").await.unwrap();
    first.wait_ready().await.unwrap();
    let first_grant = h.claim(&first.answer).await.unwrap();
    let mut receipt = first_grant.receipt(Some(first_grant.body.len()));
    drop(first_grant);
    h.confirm(receipt.clone()).await.unwrap();
    let mut second = h.ask(&session, "第二题").await.unwrap();
    second.wait_ready().await.unwrap();
    let grant = h.claim(&second.answer).await.unwrap();
    receipt.report.answer = second.answer.clone();
    assert_eq!(h.confirm(receipt).await, Err(EngineError::Stale));
    assert_eq!(second.status().phase, Phase::Displaying);
    h.confirm(grant.receipt(Some(grant.body.len())))
        .await
        .unwrap();
    engine.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn send_marker_backpressure_reconciles_only_the_unsent_reservation() {
    for committed in [false, true] {
        let db = Arc::new(FaultyLedger {
            db: MemoryStore::default(),
            fault: Fault::SendBusy { committed },
        });
        let model = Arc::new(Provider::default());
        let engine = Engine::start(model.clone(), db.clone(), Config::default()).unwrap();
        let h = &engine.handle;
        let session = h.open(student(&db.db, "A").await).await.unwrap();
        let mut t = h.ask(&session, "问题").await.unwrap();
        assert_eq!(
            t.wait_finished().await.unwrap().error,
            Some(StoreError::Busy.into())
        );
        assert_eq!(model.calls.load(Ordering::Relaxed), 0);
        let entry = db.get(t.attempt).await.unwrap().unwrap();
        let expected = if committed {
            AttemptState::Pending
        } else {
            AttemptState::Released
        };
        assert_eq!(entry.state, expected);
        assert_eq!(entry.accounted_usage().is_some(), committed);
        engine.shutdown().await.unwrap();
    }
}

#[tokio::test(start_paused = true)]
async fn adviser_backpressure_must_not_hide_another_advisers_settlement_failure() {
    let db = Arc::new(FaultyLedger {
        db: MemoryStore::default(),
        fault: Fault::SecondAdmissionAndSettlement,
    });
    let model = Arc::new(Provider::default());
    let engine = Engine::start(model.clone(), db.clone(), Config::default()).unwrap();
    let h = &engine.handle;
    let session = h.open(student(&db.db, "A").await).await.unwrap();
    h.navigate(&session, Navigate::Mode(crate::exploration::Mode::Review))
        .await
        .unwrap();
    let mut t = h
        .ask(
            &session,
            "李白的‘对影成三人’，第三位是谁？月光真的能照出影子吗？",
        )
        .await
        .unwrap();
    assert_eq!(t.panel.advisers.len(), 2);
    let err = EngineError::Storage(StoreError::Unavailable);
    assert_eq!(t.wait_finished().await.unwrap().error, Some(err));
    assert_eq!(
        db.get(t.attempt).await.unwrap().unwrap().state,
        AttemptState::Released
    );
    assert_eq!(
        db.get(t.panel.advisers[0].clone())
            .await
            .unwrap()
            .unwrap()
            .state,
        AttemptState::MayHaveSent
    );
    assert!(h.snapshot().await.unwrap().storage_degraded);
    assert!(matches!(h.ask(&session, "再问").await, Err(e) if e == err));
    assert_eq!(model.calls.load(Ordering::Relaxed), 1);
    assert_eq!(engine.shutdown().await, Err(err));
}
