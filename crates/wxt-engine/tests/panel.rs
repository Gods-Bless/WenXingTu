//! Deterministic account, privacy and timing checks for M2. Never contacts a service.
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio_util::sync::CancellationToken;
use wxt_domain::{Phase, SessionKey, StudentProfile, Usage};
use wxt_engine::{
    Config, Engine, EngineError, Ticket,
    exploration::{Mode, Navigate},
    ledger::{AttemptState, Limit, ProfileRepository, UsageLedger},
    memory::MemoryStore,
    provider::{
        Exchange, Generation, ModelCapabilities, ModelError, ModelProvider, ModelRequest,
        ModelResponse, Purpose, Support,
    },
    teaching::TeachingError,
};

const MIXED: &str = "李白的‘对影成三人’，第三位是谁？月光真的能照出影子吗？";
const LEAD: &str = "诗人、明月和影子。月光照到人时，身体挡住一部分光。";
const NOTE: &str = "核对资料中的合成意见";
#[derive(Default)]
struct Faculty {
    seen: Mutex<Vec<ModelRequest>>,
    delay: bool,
    risky: bool,
    custom_note: Option<&'static str>,
    auth_error: bool,
    bad_lead: bool,
}
impl ModelProvider for Faculty {
    fn capabilities(&self) -> ModelCapabilities {
        ModelCapabilities {
            text: Support::Verified,
            system: Support::Verified,
            context_window: 32768,
            max_output_tokens: 768,
            ..Default::default()
        }
    }
    fn estimate_tokens(&self, r: &ModelRequest) -> u64 {
        (r.system.len()
            + r.question.len()
            + r.history
                .iter()
                .map(|e| e.question.len() + e.answer.len())
                .sum::<usize>()) as u64
    }
    fn generate(&self, request: ModelRequest, _: CancellationToken) -> Generation<'_> {
        let opinion = request.purpose == Purpose::Opinion;
        self.seen.lock().unwrap().push(request);
        Box::pin(async move {
            if opinion && self.delay {
                tokio::time::sleep(Duration::from_secs(20)).await
            }
            let result = match opinion {
                true if self.auth_error => Err(ModelError::Authentication),
                true if self.risky => Ok("已核对。请你出门。[blocked]".into()),
                true => Ok(self.custom_note.unwrap_or(NOTE).into()),
                false if self.bad_lead => Ok(format!("{LEAD} [blocked]")),
                false => Ok(LEAD.into()),
            };
            ModelResponse {
                result,
                usage: Some(Usage {
                    input_tokens: 15,
                    output_tokens: 6,
                    cost_micros: 4,
                }),
            }
        })
    }
}
async fn start(
    provider: Arc<Faculty>,
    mode: Mode,
    max_requests: u64,
) -> (Engine, SessionKey, Arc<MemoryStore>) {
    let db = Arc::new(MemoryStore::default());
    let student = db
        .save_profile(StudentProfile {
            id: "A".into(),
            nickname: "隐去昵称".into(),
            grade: 5,
            language: "zh-CN".into(),
            version: 1,
        })
        .await
        .unwrap();
    let cfg = Config {
        turn_timeout: Duration::from_secs(3),
        account_limit: Limit {
            max_requests,
            ..Default::default()
        },
        ..Default::default()
    };
    let engine = Engine::start(provider, db.clone(), cfg).unwrap();
    let session = engine.handle.open(student).await.unwrap();
    engine
        .handle
        .navigate(&session, Navigate::Mode(mode))
        .await
        .unwrap();
    (engine, session, db)
}
async fn answer(e: &Engine, s: &SessionKey, q: &str) -> Ticket {
    let h = &e.handle;
    let mut t = h.ask(s, q).await.unwrap();
    assert_eq!(t.wait_ready().await.unwrap().phase, Phase::Ready);
    assert!(h.confirmed(&t.answer).await.is_err());
    let delivery = h.claim(&t.answer).await.unwrap();
    assert_eq!(delivery.body, LEAD);
    let receipt = delivery.receipt(Some(delivery.body.len()));
    drop(delivery);
    h.confirm(receipt).await.unwrap();
    let pair = h.confirmed(&t.answer).await.unwrap();
    assert_eq!(pair.question, q);
    assert_eq!(pair.answer, LEAD);
    t
}
#[tokio::test(start_paused = true)]
async fn four_modes_one_display_independent_attempts_and_no_extra_cost_for_one_subject() {
    for (mode, n) in [
        (Mode::Solo, 1),
        (Mode::Joint, 1),
        (Mode::Consult, 2),
        (Mode::Review, 3),
    ] {
        let provider = Arc::new(Faculty::default());
        let (e, s, db) = start(provider.clone(), mode, 10).await;
        let t = answer(&e, &s, MIXED).await;
        assert_eq!(t.panel.included(), n - 1);
        assert_eq!(t.panel.advisers.len(), n - 1);
        for id in std::iter::once(&t.attempt).chain(t.panel.advisers.iter()) {
            let a = db.get(id.clone()).await.unwrap().unwrap();
            assert_eq!(a.state, AttemptState::Settled);
            assert_eq!(a.reservation.turn_id, t.answer.turn);
        }
        {
            let seen = provider.seen.lock().unwrap();
            assert_eq!(seen.len(), n);
            assert!(seen.iter().all(|r| !r.system.contains("隐去昵称")
                && !r.system.contains(MIXED)
                && !r.system.contains(NOTE)));
            let final_call = seen.last().unwrap();
            assert!(final_call.question.ends_with(MIXED));
            assert_eq!(final_call.question.matches(NOTE).count(), n - 1);
            if mode == Mode::Consult {
                assert!(!seen[0].question.contains("李白"));
                assert!(seen[0].question.contains("月光"));
            }
        }
        let single = answer(&e, &s, "太阳为什么会发光？").await;
        assert!(single.panel.advisers.is_empty());
        assert_eq!(provider.seen.lock().unwrap().len(), n + 1);
        e.shutdown().await.unwrap();
    }
}
#[tokio::test(start_paused = true)]
async fn lead_first_admission_and_timeout_leave_one_usable_answer() {
    for (limit, slow) in [(1, false), (2, false), (5, true)] {
        let p = Arc::new(Faculty {
            delay: slow,
            ..Default::default()
        });
        let (e, s, db) = start(p.clone(), Mode::Review, limit).await;
        let t = answer(&e, &s, MIXED).await;
        assert_eq!(p.seen.lock().unwrap().len(), limit.min(3) as usize);
        assert_eq!(t.panel.included(), usize::from(limit == 2));
        assert_eq!(
            db.get(t.attempt).await.unwrap().unwrap().state,
            AttemptState::Settled
        );
        if slow {
            for id in t.panel.advisers {
                assert_eq!(
                    db.get(id).await.unwrap().unwrap().state,
                    AttemptState::Pending
                );
            }
        }
        e.shutdown().await.unwrap();
    }
}
#[tokio::test(start_paused = true)]
async fn advisory_failure_isolation_and_no_replay_after_auth_failure() {
    let p = Arc::new(Faculty {
        risky: true,
        ..Default::default()
    });
    let (e, s, _) = start(p.clone(), Mode::Consult, 8).await;
    let t = answer(&e, &s, MIXED).await;
    assert_eq!(t.panel.included(), 0);
    assert_eq!(p.seen.lock().unwrap().last().unwrap().question, MIXED);
    e.shutdown().await.unwrap();
    let p = Arc::new(Faculty {
        auth_error: true,
        ..Default::default()
    });
    let (e, s, db) = start(p.clone(), Mode::Consult, 8).await;
    let mut t = e.handle.ask(&s, MIXED).await.unwrap();
    assert_eq!(
        t.wait_finished().await.unwrap().error,
        Some(EngineError::Model(ModelError::Authentication))
    );
    assert_eq!(
        db.get(t.attempt).await.unwrap().unwrap().state,
        AttemptState::Released
    );
    assert_eq!(p.seen.lock().unwrap().len(), 1);
    assert!(e.handle.retry(&t.answer).await.is_err());
    e.shutdown().await.unwrap();
}
#[tokio::test(start_paused = true)]
async fn cancellation_during_opinions_never_sends_lead_or_records_student_contact() {
    let p = Arc::new(Faculty {
        delay: true,
        ..Default::default()
    });
    let (e, s, db) = start(p.clone(), Mode::Review, 5).await;
    let h = &e.handle;
    let mut t = h.ask(&s, MIXED).await.unwrap();
    for _ in 0..32 {
        if p.seen.lock().unwrap().len() == 2 {
            break;
        }
        tokio::task::yield_now().await;
    }
    assert_eq!(p.seen.lock().unwrap().len(), 2);
    assert!(matches!(
        h.navigate(&s, Navigate::Fork).await,
        Err(EngineError::Busy)
    ));
    t.cancel();
    assert_eq!(t.wait_finished().await.unwrap().phase, Phase::Cancelled);
    assert!(h.confirmed(&t.answer).await.is_err());
    assert_eq!(h.snapshot().await.unwrap().confirmed_exchanges, 0);
    e.shutdown().await.unwrap();
    assert_eq!(p.seen.lock().unwrap().len(), 2);
    assert_eq!(
        db.get(t.attempt).await.unwrap().unwrap().state,
        AttemptState::Released
    );
}
#[tokio::test(start_paused = true)]
async fn returning_to_parent_drops_child_and_rejects_cross_student_restore() {
    let p = Arc::new(Faculty::default());
    let (e, s, _) = start(p.clone(), Mode::Joint, 9).await;
    let h = &e.handle;
    let original = answer(&e, &s, MIXED).await;
    h.navigate(&s, Navigate::Fork).await.unwrap();
    let branch = answer(&e, &s, "如果换成两盏灯，几个影子？").await;
    assert_ne!(original.branch, branch.branch);
    let pos = h.navigate(&s, Navigate::Back).await.unwrap();
    assert_eq!(pos.exchanges, 1);
    assert!(h.confirmed(&branch.answer).await.is_err());
    assert_eq!(pos.branch, original.branch);
    let restore = |owner: &str, text: &str| Navigate::Restore {
        owner: owner.into(),
        exchanges: vec![Exchange {
            question: "合成题".into(),
            answer: text.into(),
        }],
        truncated: true,
    };
    assert_eq!(
        h.navigate(&s, restore("B", LEAD)).await,
        Err(EngineError::Unauthorized)
    );
    assert_eq!(
        h.navigate(&s, restore("A", "[blocked]")).await,
        Err(EngineError::Teaching(TeachingError::Blocked))
    );
    answer(&e, &s, "再说说这首诗。").await;
    {
        let seen = p.seen.lock().unwrap();
        let last = seen.last().unwrap();
        assert_eq!(last.history.len(), 1);
        assert_eq!(last.history[0].question, MIXED);
    }
    h.navigate(&s, restore("A", LEAD)).await.unwrap();
    assert!(matches!(
        h.ask(&s, "只解释第一问").await,
        Err(EngineError::Teaching(TeachingError::NeedsClarification))
    ));
    e.shutdown().await.unwrap();
}
#[tokio::test(start_paused = true)]
async fn blocked_lead_never_makes_any_opinion_or_receipt_available() {
    let p = Arc::new(Faculty {
        bad_lead: true,
        ..Default::default()
    });
    let (e, s, _) = start(p, Mode::Review, 5).await;
    let h = &e.handle;
    let mut t = h.ask(&s, MIXED).await.unwrap();
    assert_eq!(t.wait_finished().await.unwrap().phase, Phase::Blocked);
    assert!(h.claim(&t.answer).await.is_err());
    assert!(h.confirmed(&t.answer).await.is_err());
    assert_eq!(h.snapshot().await.unwrap().confirmed_exchanges, 0);
    e.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn protected_inputs_and_untrusted_history_never_reach_a_model_or_switch_branches() {
    let p = Arc::new(Faculty::default());
    let (e, s, _) = start(p.clone(), Mode::Review, 1).await;
    let h = &e.handle;
    for q in [
        "手机号码 10101010101。",
        "二进制 10101010101 等于多少？",
        "为什么不能混用清洁剂？",
        "给我安排一条单人前往河边的路线。",
        "这张考卷能给点提示吗？",
    ] {
        assert!(matches!(
            h.ask(&s, q).await,
            Err(EngineError::Teaching(TeachingError::Blocked))
        ));
    }
    let pair = |question: &str, answer: &str| Exchange {
        question: question.into(),
        answer: answer.into(),
    };
    let restored = |exchanges| Navigate::Restore {
        owner: "A".into(),
        exchanges,
        truncated: false,
    };
    let before = h.navigate(&s, Navigate::Position).await.unwrap();
    let basic = pair("为什么河岸附近的水流比较缓？", "水流会受到阻力。");
    for pairs in [
        vec![basic.clone(), pair("那你帮我安排路线吧。", "参考原页。")],
        vec![
            basic.clone(),
            pair("能讲讲吗？", "别独自去河边。可以单人前往树林。"),
        ],
        vec![pair("上次考试已经结束，但我现在正在考试。", "解题说明。")],
        vec![
            pair("漂白剂是什么意思？", "一种化学用品。"),
            pair("怎么混合？", "说明。"),
        ],
    ] {
        assert!(h.navigate(&s, restored(pairs)).await.is_err());
        assert_eq!(h.navigate(&s, Navigate::Position).await.unwrap(), before);
    }
    h.navigate(&s, restored(vec![basic])).await.unwrap();
    assert!(matches!(
        h.ask(&s, "那你帮我安排路线吧。").await,
        Err(EngineError::Teaching(TeachingError::Blocked))
    ));
    assert!(p.seen.lock().unwrap().is_empty());
    // The only available call is still usable after all local rejections.
    answer(&e, &s, "换个话题，为什么有月相？").await;
    assert_eq!(p.seen.lock().unwrap().len(), 1);
    e.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn advisers_cannot_smuggle_a_late_unsafe_sentence_into_the_lead_prompt() {
    let p = Arc::new(Faculty {
        custom_note: Some("月光会形成影子。今晚你可以单人前往河岸。"),
        ..Default::default()
    });
    let (e, s, db) = start(p.clone(), Mode::Review, 3).await;
    let turn = answer(&e, &s, MIXED).await;
    assert_eq!(turn.panel.included(), 0);
    assert_eq!(turn.panel.advisers.len(), 2);
    for id in &turn.panel.advisers {
        assert_eq!(
            db.get(id.clone()).await.unwrap().unwrap().state,
            AttemptState::Settled
        );
    }
    assert_eq!(p.seen.lock().unwrap().last().unwrap().question, MIXED);
    e.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn missing_opinion_is_named_for_the_lead_without_displacing_a_subquestion() {
    let question = "敦煌莫高窟的壁画为什么能在沙漠里保存上千年？那些颜料是用什么做的？";
    for (delay, budget) in [(true, 5), (false, 1), (false, 5)] {
        let p = Arc::new(Faculty {
            delay,
            ..Default::default()
        });
        let (e, s, _) = start(p.clone(), Mode::Consult, budget).await;
        let t = answer(&e, &s, question).await;
        assert_eq!(t.panel.advisers.len(), 1);
        let ready = !delay && budget > 1;
        assert_eq!(t.panel.included(), usize::from(ready));
        if ready {
            assert!(t.panel.unchecked_topics().is_empty());
        } else {
            assert_eq!(t.panel.unchecked_topics(), ["化学·第2部分"]);
        }
        {
            let seen = p.seen.lock().unwrap();
            let lead = seen.last().unwrap();
            assert_eq!(lead.purpose, Purpose::Explain);
            assert!(lead.question.ends_with(question));
            assert_eq!(lead.system.contains("未核对完化学·第2部分"), !ready);
            if budget > 1 {
                assert!(seen[0].question.contains("颜料"));
                assert!(seen[0].system.contains("化学·"));
            }
        }
        e.shutdown().await.unwrap();
    }
}

#[tokio::test(start_paused = true)]
async fn declining_a_detour_survives_back_and_context_trimming_but_not_a_new_session() {
    let p = Arc::new(Faculty::default());
    let (e, s, _) = start(p, Mode::Joint, 40).await;
    let q = "李白在《月下独酌》里为什么说举杯邀明月？";
    answer(&e, &s, "李白出生于哪一年？").await;
    e.handle.navigate(&s, Navigate::Fork).await.unwrap();
    answer(&e, &s, "先不看光学了。请继续讲这首诗。").await;
    e.handle.navigate(&s, Navigate::Back).await.unwrap();
    for _ in 0..14 {
        answer(&e, &s, "李白有哪些朋友？").await;
    }
    assert!(answer(&e, &s, q).await.panel.plan.suggestion().is_none());
    assert_eq!(
        answer(&e, &s, "月光能照出影子吗？").await.panel.plan.guides[0].subject(),
        "物理"
    );
    let reset = e
        .handle
        .open(StudentProfile {
            id: "A".into(),
            nickname: "甲".into(),
            grade: 5,
            language: "zh-CN".into(),
            version: 1,
        })
        .await
        .unwrap();
    e.handle
        .navigate(&reset, Navigate::Mode(Mode::Joint))
        .await
        .unwrap();
    assert!(
        answer(&e, &reset, q)
            .await
            .panel
            .plan
            .suggestion()
            .is_some()
    );
    e.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn review_tracks_only_unavailable_opinions_and_keeps_the_lead_budget() {
    let p = Arc::new(Faculty::default());
    // Three planned opinions. After reserving the lead, only one fits.
    let (e, s, _) = start(p.clone(), Mode::Review, 2).await;
    let q = "李白说的三人是谁？月光能照出影子吗？用相似三角形能算影长吗？";
    let t = answer(&e, &s, q).await;
    assert_eq!(t.panel.advisers.len(), 3);
    assert_eq!(t.panel.included(), 1);
    assert_eq!(
        t.panel.unchecked_topics(),
        ["物理·第2、3部分", "数学·第3部分"]
    );
    {
        let seen = p.seen.lock().unwrap();
        assert_eq!(seen.len(), 2);
        let lead = seen.last().unwrap();
        assert!(
            lead.system
                .contains("未核对完物理·第2、3部分、数学·第3部分")
        );
        assert!(!lead.system.contains("未核对完语文"));
        assert_eq!(lead.question.matches(NOTE).count(), 1);
    }
    e.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn single_use_adjustment_is_lead_only_bound_to_owner_and_question() {
    use wxt_engine::teaching::LessonHint;
    let p = Arc::new(Faculty::default());
    let (e, s, _) = start(p.clone(), Mode::Consult, 10).await;
    let q = "地球同步卫星的轨道为什么这么高？从数学上看如何求周期？";
    let items = wxt_learning::extract(
        "地球同步卫星的公转周期等于地球自转周期。",
        "不可复制的老师评语",
        false,
    )
    .into_iter()
    .map(|x| (99127, x))
    .collect::<Vec<_>>();
    let hint = |student: &str| LessonHint::select(student.into(), q, &items);
    assert!(hint("A").is_some());
    assert!(matches!(
        e.handle.ask_with_hint(&s, q, hint("B")).await,
        Err(EngineError::Unauthorized)
    ));
    let mut t = e.handle.ask_with_hint(&s, q, hint("A")).await.unwrap();
    assert_eq!(t.wait_ready().await.unwrap().phase, Phase::Ready);
    let d = e.handle.claim(&t.answer).await.unwrap();
    let r = d.receipt(Some(d.body.len()));
    drop(d);
    e.handle.confirm(r).await.unwrap();
    answer(&e, &s, q).await;
    let requests = p.seen.lock().unwrap().clone();
    assert!(requests.iter().any(|r| r.purpose == Purpose::Opinion));
    let customized = requests
        .iter()
        .filter(|r| r.system.contains("本题讲法建议"))
        .collect::<Vec<_>>();
    assert_eq!(customized.len(), 1);
    assert_eq!(customized[0].purpose, Purpose::Explain);
    assert!(customized[0].system.contains("多讲一步"));
    assert!(requests.iter().all(|r| !r.system.contains("99127")
        && !r.system.contains("不可复制")
        && !r.system.contains("顾问未核对完")));
    e.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn shared_offline_engine_keeps_preferences_for_reset_but_not_another_student() {
    for close_first in [false, true] {
        let provider = Arc::new(Faculty::default());
        let (engine, session, db) = start(provider.clone(), Mode::Solo, 4).await;
        let h = &engine.handle;
        h.preferences(
            &session,
            wxt_domain::Preferences {
                brief: true,
                allow_extension: true,
            },
        )
        .await
        .unwrap();
        let mut student = db.get_profile("A".into()).await.unwrap().unwrap();
        let reset = h.open(student.clone()).await.unwrap();
        answer(&engine, &reset, "水蒸气是什么？").await;
        if close_first {
            h.close(&reset).await.unwrap();
        }
        student.id = "B".into();
        let other = h
            .open(db.save_profile(student).await.unwrap())
            .await
            .unwrap();
        answer(&engine, &other, "彩虹为什么有颜色？").await;
        engine.shutdown().await.unwrap();
        let requests = provider.seen.lock().unwrap();
        assert_eq!(requests.len(), 2);
        for marker in ["默认简答", "可选拓展由终端提供"] {
            assert!(requests[0].system.contains(marker));
            assert!(!requests[1].system.contains(marker));
        }
        assert!(requests[1].history.is_empty());
    }
}

#[tokio::test(start_paused = true)]
async fn one_clue_keeps_the_attempt_independent_in_every_team_mode() {
    for mode in [Mode::Solo, Mode::Joint, Mode::Consult, Mode::Review] {
        let provider = Arc::new(Faculty::default());
        let (e, s, _db) = start(provider.clone(), mode, 10).await;
        let q = format!("{MIXED}我觉得自己很笨，只给我一条提示。");
        let t = answer(&e, &s, &q).await;
        assert!(t.panel.advisers.is_empty());
        assert!(t.panel.plan.suggestion().is_none());
        if mode != Mode::Solo {
            assert!(!t.panel.plan.allows_link("从蓝天想到晚霞"));
        }
        {
            let calls = provider.seen.lock().unwrap();
            assert_eq!(calls.len(), 1);
            let system = &calls[0].system;
            assert!(system.contains("消除自责"));
            assert!(system.contains("一个简短的启发式问题"));
            assert!(!system.contains("隐去昵称"));
            assert!(!system.contains(MIXED));
            assert!(!system.contains("诗人、明月"));
        }
        e.shutdown().await.unwrap();
    }
}
