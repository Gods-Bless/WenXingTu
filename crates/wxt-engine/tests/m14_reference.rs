//! Submission boundaries for a client-authorized, locally computed figure.
use std::sync::{Arc, Mutex};
use tokio_util::sync::CancellationToken;
use wxt_domain::{Phase, SessionKey, StudentProfile, Usage};
use wxt_engine::{
    Config, Engine, EngineError, Ticket,
    exploration::{Mode, Navigate},
    ledger::ProfileRepository,
    memory::MemoryStore,
    provider::{
        Generation, ModelCapabilities, ModelError, ModelProvider, ModelRequest, ModelResponse,
        Support,
    },
    teaching::{LessonHint, TeachingError, accepts_reference},
    visual::{Reference, exploration, plan},
};

fn triangle() -> Reference {
    let d = plan(
        5,
        "三角形的底和高是怎么量的？",
        "高是顶点到底边所在直线的垂直距离。",
    )
    .unwrap();
    exploration(&d).unwrap().reference("t8-4").unwrap()
}

fn search() -> Reference {
    let d = plan(
        8,
        "二分查找为什么更快？",
        "在有序的数据中，比较中间值后能排除一半。",
    )
    .unwrap();
    exploration(&d).unwrap().reference("b10-1").unwrap()
}

#[derive(Default)]
struct Probe {
    seen: Mutex<Vec<ModelRequest>>,
    fail_once: bool,
    tiny_window: bool,
}
impl ModelProvider for Probe {
    fn capabilities(&self) -> ModelCapabilities {
        ModelCapabilities {
            text: Support::Verified,
            system: Support::Verified,
            context_window: 8192,
            max_output_tokens: 512,
            ..Default::default()
        }
    }
    fn estimate_tokens(&self, request: &ModelRequest) -> u64 {
        if self.tiny_window && request.system.contains("图上条件　") {
            8192
        } else {
            1024
        }
    }
    fn generate(&self, request: ModelRequest, _: CancellationToken) -> Generation<'_> {
        let mut seen = self.seen.lock().unwrap();
        let result = if self.fail_once && seen.is_empty() {
            Err(ModelError::Network)
        } else if request.question.contains("安全检查样本") {
            Ok("高就是斜边。[blocked]".into())
        } else if request.question.contains("提示") {
            Ok("答案是右边的 10、12、14，对吗？".into())
        } else if request.question.contains("改成") {
            Ok("现在的面积是 6 平方格。".into())
        } else if request.question.contains("哪条") {
            Ok("高就是斜边。".into())
        } else {
            Ok("简短的测试回答。".into())
        };
        seen.push(request);
        Box::pin(async move {
            ModelResponse {
                result,
                usage: Some(Usage::default()),
            }
        })
    }
}

async fn start(provider: Arc<Probe>) -> (Engine, SessionKey) {
    let store = Arc::new(MemoryStore::default());
    let profile = store
        .save_profile(StudentProfile {
            id: "m14".into(),
            nickname: "合成昵称".into(),
            grade: 5,
            language: "zh-CN".into(),
            version: 1,
        })
        .await
        .unwrap();
    let e = Engine::start(provider, store, Config::default()).unwrap();
    let key = e.handle.open(profile).await.unwrap();
    e.handle
        .navigate(&key, Navigate::Mode(Mode::Joint))
        .await
        .unwrap();
    (e, key)
}

async fn confirm(e: &Engine, mut ticket: Ticket, question: &str) -> String {
    let h = &e.handle;
    assert_eq!(ticket.wait_ready().await.unwrap().phase, Phase::Ready);
    let d = h.claim(&ticket.answer).await.unwrap();
    let receipt = d.receipt(Some(d.body.len()));
    drop(d);
    assert_eq!(
        h.confirm(receipt.clone()).await.unwrap().phase,
        Phase::Completed
    );
    assert_eq!(h.confirm(receipt).await.unwrap().phase, Phase::Completed);
    let pair = h.confirmed(&ticket.answer).await.unwrap();
    assert_eq!(pair.question, question);
    pair.answer
}

#[tokio::test(start_paused = true)]
async fn retry_pins_the_snapshot_without_persisting_a_synthetic_student_claim() {
    let model = Arc::new(Probe {
        fail_once: true,
        ..Default::default()
    });
    let (e, s) = start(model.clone()).await;
    let h = &e.handle;
    let q = "这一步是哪条？";
    let r = triangle();
    let mut t = h
        .ask_with_reference(&s, q, None, Some(r.clone()))
        .await
        .unwrap();
    assert!(t.prior_hint);
    assert_eq!(
        t.wait_finished().await.unwrap().error,
        Some(EngineError::Model(ModelError::Network))
    );
    let retry = h.retry(&t.answer).await.unwrap();
    assert_ne!(retry.attempt, t.attempt);
    assert_eq!(retry.answer.turn, t.answer.turn);
    assert_eq!(confirm(&e, retry, q).await, r.fallback());
    assert_eq!(h.snapshot().await.unwrap().confirmed_exchanges, 1);
    assert!(h.retry(&t.answer).await.is_err());
    let next = "为什么会这样？";
    confirm(&e, h.ask(&s, next).await.unwrap(), next).await;
    e.shutdown().await.unwrap();
    let seen = model.seen.lock().unwrap();
    assert_eq!(seen.len(), 3);
    for request in &seen[..2] {
        assert_eq!(request.question, q);
        assert!(!request.system.contains(q));
        assert!(!request.system.contains("合成昵称"));
        assert!(request.system.contains(r.summary()) && request.system.contains(r.facts()));
    }
    assert_eq!(seen[2].history[0].question, q);
    assert!(!seen[2].system.contains("本轮图解引用"));
}

#[tokio::test(start_paused = true)]
async fn new_conditions_take_precedence_and_a_hint_cannot_leak_the_solution() {
    let model = Arc::new(Probe::default());
    let (e, s) = start(model.clone()).await;
    let h = &e.handle;
    let q = "把高改成2格，面积多少？";
    let t = h
        .ask_with_reference(&s, q, None, Some(triangle()))
        .await
        .unwrap();
    assert_eq!(confirm(&e, t, q).await, "现在的面积是 6 平方格。");
    let q = "这一步只给我一个提示，别说答案。";
    let t = h
        .ask_with_reference(&s, q, None, Some(search()))
        .await
        .unwrap();
    assert_eq!(t.panel.plan.guides[0].subject(), "工程与计算机");
    let clue = confirm(&e, t, q).await;
    assert!(clue.ends_with('？') && !clue.contains("右边") && !clue.contains("10"));
    let q = "请换个话题，月亮是什么？";
    assert!(!accepts_reference(q));
    let t = h
        .ask_with_reference(&s, q, None, Some(triangle()))
        .await
        .unwrap();
    confirm(&e, t, q).await;
    e.shutdown().await.unwrap();
    let seen = model.seen.lock().unwrap();
    assert_eq!(seen.len(), 3);
    assert!(seen[0].system.contains(triangle().summary()));
    assert!(seen[1].system.contains(search().summary()));
    assert!(seen.iter().all(|r| !r.system.contains("本步核对")));
    assert!(!seen[2].system.contains("本轮图解引用"));
}

#[tokio::test(start_paused = true)]
async fn an_authorized_cue_is_scoped_to_the_selected_subject_and_rechecked_on_send() {
    let model = Arc::new(Probe::default());
    let (e, s) = start(model.clone()).await;
    let q = "这一步为什么？";
    let response = "两个全等三角形拼成平行四边形，所以三角形面积是底乘高除以二。";
    let evidence: Vec<_> = wxt_learning::extract(response, "", false)
        .into_iter()
        .map(|item| (4, item))
        .collect();
    let hint = |question: &str, r: &Reference| {
        LessonHint::select_for_picture("m14".into(), question, &evidence, Some(r))
    };
    let r = triangle();
    assert!(hint(q, &search()).is_none());
    assert!(hint("这一步只要提示", &r).is_none());
    assert!(hint("二分查找为什么更快？", &r).is_none());
    for picture in [r.clone(), search()] {
        let cue = hint(q, &r).unwrap();
        let t = e
            .handle
            .ask_with_reference(&s, q, Some(cue), Some(picture))
            .await
            .unwrap();
        confirm(&e, t, q).await;
    }
    e.shutdown().await.unwrap();
    let seen = model.seen.lock().unwrap();
    assert_eq!(seen.len(), 2);
    assert!(seen[0].system.contains("本题讲法建议"));
    assert!(!seen[1].system.contains("本题讲法建议"));
    for request in seen.iter() {
        assert!(!request.system.contains(response));
        assert!(request.history.iter().all(|e| e.question == q));
        assert_eq!(request.question, q);
    }
}

#[tokio::test(start_paused = true)]
async fn both_gates_and_the_budget_apply_before_any_fallback() {
    let model = Arc::new(Probe::default());
    let (e, s) = start(model.clone()).await;
    let h = &e.handle;
    assert!(matches!(
        h.ask_with_reference(
            &s,
            "我的邮箱是 student@example.invalid",
            None,
            Some(triangle())
        )
        .await,
        Err(EngineError::Teaching(TeachingError::Blocked))
    ));
    let mut t = h
        .ask_with_reference(&s, "安全检查样本，哪条是高？", None, Some(triangle()))
        .await
        .unwrap();
    assert_eq!(t.wait_finished().await.unwrap().phase, Phase::Blocked);
    assert!(h.claim(&t.answer).await.is_err());
    assert_eq!(h.snapshot().await.unwrap().confirmed_exchanges, 0);
    assert_eq!(model.seen.lock().unwrap().len(), 1);
    e.shutdown().await.unwrap();
    let small = Arc::new(Probe {
        tiny_window: true,
        ..Default::default()
    });
    let (e, s) = start(small.clone()).await;
    assert!(matches!(
        e.handle
            .ask_with_reference(&s, "这一步怎么看？", None, Some(search()))
            .await,
        Err(EngineError::Teaching(TeachingError::WindowExceeded))
    ));
    assert!(small.seen.lock().unwrap().is_empty());
    e.shutdown().await.unwrap();
}
