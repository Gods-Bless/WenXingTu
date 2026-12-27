//! Chat Completions text subset. Synthetic decoded data events, no HTTP or credentials.
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;
use wxt_domain::StudentProfile;
use wxt_engine::{
    provider::{Exchange, ModelError, ModelProvider, ModelRequest},
    teaching::TeachingPolicy,
};
use wxt_model::{MockModel, ReplayModel};

fn lesson() -> ModelRequest {
    let policy = TeachingPolicy::from_resources(
        "education/v1\n尊重学生的选择。",
        "general/v1\n先回答问题。",
    )
    .unwrap();
    let student = StudentProfile {
        id: "local-student".into(),
        nickname: "小禾".into(),
        grade: 6,
        language: "zh-CN".into(),
        version: 1,
    };
    let previous = Exchange {
        question: "月光也能照出影子吗？".into(),
        answer: "可以，物体挡住了月光。".into(),
    };
    policy
        .prepare(
            &MockModel::new([]),
            "local-attempt".into(),
            wxt_engine::teaching::TeachingInput {
                student: &student,
                history: &[previous],
                question: "说简单点好吗？",
                max_output_tokens: 64,
            },
        )
        .unwrap()
}

#[test]
fn only_allowlisted_request_fields_leave_the_engine() {
    let r = lesson();
    let mut messages = vec![json!({"role":"system","content":r.system})];
    for pair in r.history {
        messages.push(json!({"role":"user","content":pair.question}));
        messages.push(json!({"role":"assistant","content":pair.answer}));
    }
    messages.push(json!({"role":"user","content":r.question}));
    let body = json!({"model":"fixture-text", "messages":messages,
        "max_tokens":r.max_output_tokens, "stream":true, "stream_options":{"include_usage":true}});
    let expected = include_str!("../../../evals/fixtures/chat-request.json");
    assert!(body == serde_json::from_str::<Value>(expected).unwrap());
    for local in ["小禾", "local-student", "local-attempt"] {
        assert!(!expected.contains(local));
    }
}

// Test-only projection of these single-choice fixtures onto the engine's replay events.
// A stop reason alone cannot prove the transport delivered the final stream marker.
fn project(events: &[Value]) -> (ReplayModel, Option<(u64, u64)>) {
    let mut frames = vec![json!({"event":"start"})];
    let mut tokens = None;
    let mut finish = None;
    let mut refused = false;
    for event in events.iter().take_while(|e| *e != "[DONE]") {
        let c = &event["choices"][0];
        refused |= c["delta"]["refusal"].is_string();
        if let Some(text) = c["delta"]["content"].as_str() {
            frames.push(json!({"event":"text","value":text}));
        }
        if let Some(reason) = c["finish_reason"].as_str() {
            finish = Some(match reason {
                "stop" => "complete",
                "length" => "truncated",
                "content_filter" => "refused",
                _ => "error",
            });
        }
        let u = &event["usage"];
        if !u.is_null() {
            tokens = u["prompt_tokens"]
                .as_u64()
                .zip(u["completion_tokens"].as_u64());
        }
    }
    if events.last().is_some_and(|v| v == "[DONE]")
        && let Some(reason) = finish
    {
        let reason = if refused { "refused" } else { reason };
        frames.push(json!({"event":reason}));
    }
    // No price in the wire sample. Preserve the counts separately, never settle at zero.
    let model = ReplayModel::from_json(&Value::Array(frames).to_string()).unwrap();
    (model, tokens)
}

#[tokio::test]
async fn text_or_terminal_error_and_no_invented_charge() {
    use ModelError::*;
    let raw = include_str!("../../../evals/fixtures/chat-streams.json");
    let cases: Value = serde_json::from_str(raw).unwrap();
    for (name, expected, counts) in [
        (
            "success",
            Ok("挡住月光的地方，地面会暗一些。"),
            Some((72, 14)),
        ),
        ("refused", Err(Refused), None),
        ("filtered", Err(Refused), None),
        ("truncated", Err(Truncated), None),
        ("interrupted", Err(Interrupted), None),
        ("no_finish", Err(Interrupted), None),
    ] {
        let (model, tokens) = project(cases[name].as_array().unwrap());
        let response = model.generate(lesson(), CancellationToken::new()).await;
        assert_eq!(response.result.as_deref().map_err(|e| *e), expected);
        assert_eq!(tokens, counts);
        assert_eq!(response.usage, None);
    }
}
