//! Contract tests use only explicitly synthetic traffic.
use std::{sync::Arc, time::Duration};
use tokio_util::sync::CancellationToken;
use wxt_domain::Usage;
use wxt_engine::provider::{
    Exchange, ModelError, ModelProvider, ModelRequest, ModelResponse, Support,
};
use wxt_model::{MockModel, ReplayModel, Scenario, offline_capabilities};

const MOON: &str = include_str!("../../../evals/fixtures/moon.json");
const ANSWER: &str = "可以。月光照到物体时，背后有些地方接收到的光较少，就会出现影子。";
const USAGE: Usage = Usage {
    input_tokens: 48,
    output_tokens: 33,
    cost_micros: 2,
};

fn request() -> ModelRequest {
    ModelRequest {
        attempt_id: "fake-1".into(),
        purpose: wxt_engine::provider::Purpose::Explain,
        system: "解释给六年级学生听。".into(),
        question: "月光也能照出影子吗？".into(),
        history: Vec::new(),
        max_output_tokens: 64,
    }
}

async fn replay(json: &str) -> ModelResponse {
    ReplayModel::from_json(json)
        .expect("valid synthetic frames")
        .generate(request(), CancellationToken::new())
        .await
}

#[tokio::test]
async fn both_implementations_satisfy_the_same_offline_contract() {
    let providers: [Box<dyn ModelProvider>; 2] = [
        Box::new(MockModel::new([
            Scenario::answer(ANSWER, USAGE),
            Scenario::answer(ANSWER, USAGE),
        ])),
        Box::new(ReplayModel::from_json(MOON).unwrap()),
    ];
    for provider in providers {
        let caps = provider.capabilities();
        assert_eq!(caps.text, Support::Verified);
        assert_eq!(caps.structured, Support::Unsupported);
        let mut req = request();
        let base = provider.estimate_tokens(&req);
        assert!(base > req.question.chars().count() as u64);
        req.history.push(Exchange {
            question: "诗人邀请谁？".into(),
            answer: "月亮。".into(),
        });
        assert!(provider.estimate_tokens(&req) > base);
        for id in ["test1", "test2"] {
            req.attempt_id = id.into();
            let result = provider
                .generate(req.clone(), CancellationToken::new())
                .await;
            assert_eq!(result.result.as_deref(), Ok(ANSWER));
            assert_eq!(result.usage, Some(USAGE));
        }
    }
}

#[tokio::test]
async fn identical_text_split_differently_and_usage_repeated_do_not_change_the_result() {
    let a = replay(MOON).await;
    let b = replay(
        r#"[
            {"event":"start"},
            {"event":"text","value":"可以。月光照到物体时，背后有些地方接收到的光较少，就会出现影子。"},
            {"event":"usage","input_tokens":48,"output_tokens":33,"cost_micros":2,"final_report":true},
            {"event":"usage","input_tokens":48,"output_tokens":33,"cost_micros":2,"final_report":true},
            {"event":"complete"}
        ]"#,
    )
    .await;
    assert_eq!(a.result, b.result);
    assert_eq!(a.usage, b.usage);
    assert_eq!(b.usage, Some(USAGE));
}

#[tokio::test]
async fn incomplete_or_rejected_stream_never_returns_a_partial_answer() {
    for (terminal, expected) in [
        ("", ModelError::Interrupted),
        (r#",{"event":"interrupted"}"#, ModelError::Interrupted),
        (
            r#",{"event":"structured","value":"{}"},{"event":"complete"}"#,
            ModelError::Protocol,
        ),
        (r#",{"event":"refused"}"#, ModelError::Refused),
        (r#",{"event":"truncated"}"#, ModelError::Truncated),
        (r#",{"event":"error"}"#, ModelError::Failed),
        (r#",{"event":"start"}"#, ModelError::Protocol),
        (
            r#",{"event":"complete"},{"event":"complete"}"#,
            ModelError::Protocol,
        ),
    ] {
        let json = format!(
            r#"[{{"event":"start"}},{{"event":"text","value":"看似完整的句子。"}}{terminal}]"#
        );
        let response = replay(&json).await;
        assert_eq!(response.result, Err(expected));
        assert_eq!(response.usage, None);
    }
}

#[tokio::test]
async fn only_confirmed_usage_is_returned_even_for_an_interrupted_attempt() {
    let interrupted = replay(
        r#"[{"event":"start"},{"event":"usage","input_tokens":48,"output_tokens":33,"cost_micros":2,"final_report":true}]"#,
    ).await;
    assert_eq!(interrupted.result, Err(ModelError::Interrupted));
    assert_eq!(interrupted.usage, Some(USAGE));

    let missing = replay(
        r#"[{"event":"start"},{"event":"text","value":"无确认用量"},{"event":"usage","input_tokens":48,"output_tokens":5,"cost_micros":1,"final_report":false},{"event":"complete"}]"#,
    ).await;
    assert_eq!(missing.result.as_deref(), Ok("无确认用量"));
    assert_eq!(missing.usage, None);
}

#[tokio::test]
async fn invalid_body_keeps_only_an_unambiguous_final_bill() {
    let bill = r#"{"event":"usage","input_tokens":48,"output_tokens":33,"cost_micros":2,"final_report":true}"#;
    let end = r#"{"event":"complete"}"#;
    let structured = r#"{"event":"structured","value":"{}"}"#;
    let conflict = r#"{"event":"usage","input_tokens":48,"output_tokens":33,"cost_micros":3,"final_report":true}"#;
    for (tail, expected) in [
        (format!("{bill},{end},{end}"), Some(USAGE)),
        (format!("{structured},{bill},{end}"), Some(USAGE)),
        (format!("{bill},{structured},{end}"), Some(USAGE)),
        (format!("{bill},{end},{bill}"), Some(USAGE)),
        (format!("{bill},{end},{conflict}"), None),
        (format!("{bill},{structured},{conflict},{end}"), None),
    ] {
        let json = format!(
            r#"[{{"event":"start"}},{{"event":"text","value":"这部分也不可见。"}},{tail}]"#
        );
        let response = replay(&json).await;
        assert_eq!(response.result, Err(ModelError::Protocol));
        assert_eq!(response.usage, expected);
    }
}

#[tokio::test]
async fn decreasing_or_conflicting_cumulative_reports_cannot_be_settled() {
    for final_amount in [1, 3] {
        let response = replay(&format!(
            r#"[
                {{"event":"start"}},
                {{"event":"text","value":"不可信的报告"}},
                {{"event":"usage","input_tokens":48,"output_tokens":33,"cost_micros":2,"final_report":true}},
                {{"event":"usage","input_tokens":48,"output_tokens":33,"cost_micros":{final_amount},"final_report":true}},
                {{"event":"complete"}}
            ]"#
        )).await;
        assert_eq!(response.result, Err(ModelError::Protocol));
        assert_eq!(response.usage, None);
    }
}

#[tokio::test]
async fn malformed_empty_or_oversized_fixtures_are_rejected() {
    assert!(matches!(
        ReplayModel::from_json("invalid"),
        Err(ModelError::Protocol)
    ));
    assert!(matches!(
        ReplayModel::from_json(r#"[{"event":"unknown","private":"ignored"}]"#),
        Err(ModelError::Protocol)
    ));
    assert!(matches!(
        ReplayModel::from_json(&" ".repeat(300_000)),
        Err(ModelError::TooLarge)
    ));
    for frames in [
        r#"[{"event":"complete"}]"#,
        r#"[{"event":"start"},{"event":"complete"}]"#,
        r#"[{"event":"start"},{"event":"text","value":"  "},{"event":"complete"}]"#,
    ] {
        assert_eq!(replay(frames).await.result, Err(ModelError::Protocol));
    }
    let response = replay(&format!(
        r#"[{{"event":"start"}},{{"event":"text","value":"{}"}},{{"event":"complete"}}]"#,
        "长".repeat(30_000)
    ))
    .await;
    assert_eq!(response.result, Err(ModelError::TooLarge));
}

#[tokio::test]
async fn pre_cancel_invalid_input_and_unknown_capabilities_do_not_consume_a_script() {
    let mock = MockModel::new([Scenario::answer("继续。", USAGE)]);
    let cancel = CancellationToken::new();
    cancel.cancel();
    assert_eq!(
        mock.generate(request(), cancel).await.result,
        Err(ModelError::Cancelled)
    );
    let mut req = request();
    req.question = "题".repeat(9000);
    assert_eq!(
        mock.generate(req, CancellationToken::new()).await.result,
        Err(ModelError::InvalidRequest)
    );
    assert_eq!(mock.call_count(), 0);
    let mut caps = offline_capabilities();
    caps.system = Support::Unknown;
    let mock = mock.with_capabilities(caps);
    assert_eq!(
        mock.generate(request(), CancellationToken::new())
            .await
            .result,
        Err(ModelError::InvalidRequest)
    );
    assert_eq!(mock.call_count(), 0);
}

#[tokio::test]
async fn pause_does_not_block_cancellation_or_a_second_request() {
    let (first, gate) = Scenario::answer("旧回答", USAGE).pause();
    let provider = Arc::new(MockModel::new([first, Scenario::without_usage("新回答")]));
    let cancel = CancellationToken::new();
    let first_call = {
        let token = cancel.clone();
        let model = provider.clone();
        tokio::spawn(async move { model.generate(request(), token).await })
    };
    gate.started().await;
    let second = ModelRequest {
        attempt_id: "fake-2".into(),
        ..request()
    };
    let response = provider.generate(second, CancellationToken::new()).await;
    assert_eq!(response.result.as_deref(), Ok("新回答"));
    assert_eq!(response.usage, None);
    cancel.cancel();
    assert_eq!(first_call.await.unwrap().result, Err(ModelError::Cancelled));
    assert_eq!(provider.call_count(), 2);
}

#[tokio::test(start_paused = true)]
async fn controllable_clock_simulates_a_late_billable_result() {
    let (scenario, gate) = Scenario::answer("迟到的答复", USAGE)
        .ignore_cancel()
        .with_delay(Duration::from_secs(30))
        .pause();
    let mock = MockModel::new([scenario]);
    let token = CancellationToken::new();
    let control = token.clone();
    let handle = tokio::spawn(async move { mock.generate(request(), token).await });
    gate.started().await;
    control.cancel();
    gate.release();
    tokio::task::yield_now().await;
    assert!(!handle.is_finished());
    tokio::time::advance(Duration::from_secs(30)).await;
    let late = handle.await.unwrap();
    assert_eq!(late.result.as_deref(), Ok("迟到的答复"));
    assert_eq!(late.usage, Some(USAGE));
}

#[tokio::test]
async fn neither_overlong_output_nor_provider_failure_triggers_hidden_retry() {
    let mock = MockModel::new([
        Scenario::failure(ModelError::Failed, Some(USAGE)),
        Scenario::answer("一二三", USAGE),
    ]);
    let first = mock.generate(request(), CancellationToken::new()).await;
    assert_eq!(first.result, Err(ModelError::Failed));
    assert_eq!(first.usage, Some(USAGE));
    assert_eq!(mock.call_count(), 1);
    let mut next = request();
    next.attempt_id = "fake-2".into();
    next.max_output_tokens = 2;
    let second = mock.generate(next, CancellationToken::new()).await;
    assert_eq!(second.result, Err(ModelError::TooLarge));
    assert_eq!(second.usage, Some(USAGE));
    assert_eq!(mock.call_count(), 2);
}
