//! No network, external providers, credentials, user profiles or shared state.
use super::*;
use serde_json::{Value, json};
use wxt_domain::Usage;
use wxt_engine::provider::{Exchange, ModelResponse, Purpose};

const MODEL: DeepSeekModel = DeepSeekModel::Flash;
const SENTINEL: &str = "synthetic-secret-only";

fn request() -> ModelRequest {
    ModelRequest {
        attempt_id: "private-id".into(),
        purpose: Purpose::Explain,
        system: "尊重学生的选择。\n先回答问题。\n年级参考为 6 年级。请用简体中文作答。".into(),
        history: vec![Exchange {
            question: "月光也能照出影子吗？".into(),
            answer: "可以，物体挡住了月光。".into(),
        }],
        question: "说简单点好吗？".into(),
        max_output_tokens: 64,
    }
}

fn provider() -> DeepSeek {
    DeepSeek::new(Credential::new(SENTINEL.into()).unwrap(), MODEL)
}

fn sse(frames: &[Value]) -> String {
    let mut raw = String::from(": keep-alive\r\n\r\n");
    for chunk in frames {
        raw.push_str("data: ");
        if chunk == "[DONE]" {
            raw.push_str("[DONE]");
        } else {
            let mut chunk = chunk.clone();
            chunk["id"] = json!("fixture");
            chunk["model"] = json!(MODEL.id());
            raw.push_str(&chunk.to_string());
        }
        raw.push_str("\r\n\r\n");
    }
    raw
}

fn read(raw: &str) -> ModelResponse {
    wire::decode(MODEL, raw.as_bytes(), 64, Some(SENTINEL), &mut None)
}

fn frame(text: &str, reason: Option<&str>) -> Value {
    json!({"choices":[{"index":0,"delta":{"content":text},"finish_reason":reason}]})
}

fn usage() -> Value {
    json!({
        "prompt_tokens": 201, "completion_tokens": 18, "total_tokens": 219,
        "prompt_cache_hit_tokens": 125, "prompt_cache_miss_tokens":76,
        "prompt_tokens_details": {"cached_tokens":125}
    })
}

#[test]
fn request_allowlist_excludes_identifiers_credentials_and_tool_access() {
    let req = request();
    let encoded = wire::encode(MODEL, &req).unwrap();
    let mut expected: Value =
        serde_json::from_str(include_str!("../../../../evals/fixtures/chat-request.json")).unwrap();
    expected["model"] = json!("deepseek-flash");
    expected["temperature"] = json!(0.2);
    expected["thinking"] = json!({"type":"disabled"});
    assert!(serde_json::from_slice::<Value>(&encoded).unwrap() == expected);
    assert_eq!(provider().estimate_tokens(&req), encoded.len() as u64);
    assert_eq!(provider().model_id(), Some("deepseek-flash"));
    assert_eq!(provider().max_cost_micros(100, 20), Some(360));
}

#[test]
fn intended_deployment_prices_in_micro_cny_are_integer_upper_bounds() {
    assert_eq!(MODEL.price(1, 0, 0), 1);
    assert_eq!(MODEL.price(125, 76, 18), 301);
    assert_eq!(MODEL.estimate_cost(201, 18), 546);
    let pro = DeepSeekModel::Pro;
    assert_eq!(pro.id(), "deepseek-v4-pro");
    assert_eq!(pro.price(125, 76, 18), 1208);
    assert_eq!(pro.estimate_cost(201, 18), 2295);
    assert_eq!(pro.estimate_cost(u64::MAX, u64::MAX), u64::MAX);
    assert!(!MODEL.accepts(pro.id()));
}

#[test]
fn production_parser_handles_the_m0_compatibility_fixtures() {
    use ModelError::*;
    let cases: Value =
        serde_json::from_str(include_str!("../../../../evals/fixtures/chat-streams.json")).unwrap();
    for (name, expected) in [
        ("success", Ok("挡住月光的地方，地面会暗一些。")),
        ("refused", Err(Refused)),
        ("filtered", Err(Refused)),
        ("truncated", Err(Truncated)),
        ("interrupted", Err(Interrupted)),
        ("no_finish", Err(Interrupted)),
    ] {
        let res = read(&sse(cases[name].as_array().unwrap()));
        assert_eq!(res.result.as_deref().map_err(|e| *e), expected);
        let bill = Usage {
            input_tokens: 72,
            output_tokens: 14,
            cost_micros: 256,
        };
        assert_eq!(res.usage, (name == "success").then_some(bill));
    }
}

#[test]
fn inline_and_separate_reports_agree_with_whole_json() {
    let mut last = frame("", Some("stop"));
    last["usage"] = usage();
    let first = frame("你好", None);
    let raw = sse(&[first, last, json!("[DONE]")]);
    let bill = Some(Usage {
        input_tokens: 201,
        output_tokens: 18,
        cost_micros: 301,
    });
    for input in [
        raw.clone(),
        sse(&[frame("你好",Some("stop")),json!({"choices":[],"usage":usage()}),json!("[DONE]")]),
        json!({"id":"whole", "model":"deepseek-flash", "usage":usage(),
               "choices":[{"index":0,"message":{"role":"assistant","content":"你好","reasoning_content":"ignored"},"finish_reason":"stop"}]}).to_string(),
    ] {
        let result = read(&input);
        assert_eq!(result.result.as_deref(),Ok("你好"));
        assert_eq!(result.usage,bill);
    }
    let incomplete = read(raw.split("data: [DONE]").next().unwrap());
    assert_eq!(incomplete.result, Err(ModelError::Interrupted));
    assert_eq!(incomplete.usage, bill);
}

#[test]
fn no_tools_refusal_prefix_or_secret_even_if_payload_is_split() {
    for part in [
        json!({"tool_calls":[{}]}),
        json!({"function_call":{}}),
        json!({"role":"user"}),
        json!({"refusal":"拒绝"}),
        json!({"content":"secret-only"}),
    ] {
        let mut last = frame("", Some("stop"));
        last["usage"] = usage();
        last["choices"][0]["delta"] = part;
        let result = read(&sse(&[frame("synthetic-", None), last, json!("[DONE]")]));
        assert!(result.result.is_err());
        assert_eq!(result.usage.unwrap().cost_micros, 301);
    }
}

#[test]
fn malformed_usage_and_conflicting_bills_can_never_settle() {
    let done = json!("[DONE]");
    let first = frame("你好", Some("stop"));
    for (field, bad) in [
        ("prompt_cache_hit_tokens", json!(90)),
        ("prompt_cache_miss_tokens", json!(0)),
        ("prompt_tokens", json!(u64::MAX)),
        ("total_tokens", json!(220)),
        ("completion_tokens", json!(-1)),
        ("completion_tokens", json!(1.01)),
        ("prompt_tokens_details", json!({"cached_tokens":126})),
    ] {
        let mut report = usage();
        report[field] = bad;
        let res = read(&sse(&[
            first.clone(),
            json!({"choices":[],"usage":report}),
            done.clone(),
        ]));
        assert_eq!(res.result, Err(ModelError::Protocol));
        assert_eq!(res.usage, None);
    }
    let mut other = usage();
    other["total_tokens"] = json!(220);
    other["completion_tokens"] = json!(19);
    let res = read(&sse(&[
        first,
        json!({"choices":[],"usage":usage()}),
        json!({"choices":[],"usage":other}),
        done,
    ]));
    assert_eq!(res.result, Err(ModelError::Protocol));
    assert_eq!(res.usage, None);
}

#[test]
fn malformed_or_mixed_attempts_are_not_answers() {
    let first = frame("你", None);
    let last = frame("好", Some("stop"));
    let done = json!("[DONE]");
    let raw = sse(&[first.clone(), last.clone(), done.clone()]);
    for input in [
        raw.replacen("fixture", "another-call", 1),
        raw.replace("deepseek-flash", "deepseek-v4-pro"),
        raw.replace("\"index\":0", "\"index\":1"),
        format!("{raw}data: [DONE]\n\n"),
        format!("{raw}data: junk\n\n"),
        sse(&[first, last.clone(), last, done]),
        "data: {incomplete\n\ndata: [DONE]".to_owned(),
        "data: {\"error\":{\"message\":\"private\"}}".to_owned(),
    ] {
        assert_eq!(read(&input).result, Err(ModelError::Protocol));
    }
    assert_eq!(
        wire::decode(MODEL, &[0xff], 64, Some(SENTINEL), &mut None).result,
        Err(ModelError::Protocol)
    );
}

#[test]
fn stop_reason_does_not_promote_empty_or_partial_text() {
    for (reason, expected) in [
        ("aborted", ModelError::Interrupted),
        ("insufficient_system_resource", ModelError::Unavailable),
        ("tool_calls", ModelError::Protocol),
        ("unknown", ModelError::Protocol),
        ("stop", ModelError::Protocol),
    ] {
        let res = read(&sse(&[frame("", Some(reason)), json!("[DONE]")]));
        assert_eq!(res.result, Err(expected));
    }
    let res = read(&sse(&[frame("你好", Some("stop")), json!("[DONE]")]));
    assert_eq!(res.result.as_deref(), Ok("你好"));
    assert!(res.usage.is_none());
}

#[tokio::test]
async fn cancelled_invalid_and_credential_echo_requests_fail_before_transport() {
    let model = provider();
    let token = CancellationToken::new();
    token.cancel();
    let response = model.generate(request(), token).await;
    assert_eq!(response.result, Err(ModelError::Cancelled));
    let mut unsafe_request = request();
    unsafe_request.history[0].answer = SENTINEL.into();
    let response = model
        .generate(unsafe_request, CancellationToken::new())
        .await;
    assert_eq!(response.result, Err(ModelError::InvalidRequest));
    let mut huge = request();
    huge.question = "题".repeat(32_768);
    assert_eq!(model.estimate_tokens(&huge), u64::MAX);
    let response = model.generate(huge, CancellationToken::new()).await;
    assert_eq!(response.result, Err(ModelError::TooLarge));
}

#[test]
fn diagnostics_allow_only_uuid_and_evict_oldest_after_64_attempts() {
    let model = provider();
    let raw = sse(&[frame("private-answer", Some("stop")), json!("[DONE]")]);
    let uuid = "11111111-2222-3333-4444-555555555555";
    for (raw_id, expected) in [
        (uuid, Some(uuid)),
        (SENTINEL, None),
        ("arbitrary-identifier", None),
        ("zzzzzzzz-2222-3333-4444-555555555555", None),
    ] {
        let mut diagnostics = DeepSeekDiagnostics::default();
        let result = wire::decode(
            MODEL,
            raw.replace("fixture", raw_id).as_bytes(),
            64,
            Some(SENTINEL),
            &mut diagnostics.request_id,
        );
        assert!(result.result.is_ok());
        assert_eq!(diagnostics.request_id.as_deref(), expected);
        assert!(!format!("{diagnostics:?}").contains(SENTINEL));
        assert!(!format!("{diagnostics:?}").contains("private-answer"));
    }
    for n in 0..65 {
        model.record(
            AttemptId(format!("trial-{n}")),
            DeepSeekDiagnostics {
                elapsed_ms: n,
                ..Default::default()
            },
        );
    }
    assert!(model.diagnostics(&"trial-0".into()).is_none());
    assert_eq!(model.diagnostics(&"trial-1".into()).unwrap().elapsed_ms, 1);
    assert_eq!(
        model.diagnostics(&"trial-64".into()).unwrap().elapsed_ms,
        64
    );
    model.record(SENTINEL.into(), DeepSeekDiagnostics::default());
    assert!(model.diagnostics(&SENTINEL.into()).is_none());
}

#[test]
fn body_violations_keep_only_known_unambiguous_usage() {
    let mut last = frame("答", Some("stop"));
    last["usage"] = usage();
    let done = json!("[DONE]");
    let malformed = read(&sse(&[last.clone(), done.clone(), done.clone()]));
    assert_eq!(malformed.result, Err(ModelError::Protocol));
    assert_eq!(malformed.usage.unwrap().cost_micros, 301);
    let too_large = read(&sse(&[
        frame(&"x".repeat(65_536), None),
        last.clone(),
        done.clone(),
    ]));
    assert_eq!(too_large.result, Err(ModelError::TooLarge));
    assert_eq!(too_large.usage.unwrap().cost_micros, 301);
    let hidden = read(&sse(&[
        frame("<thi", None),
        frame("nk>hidden", None),
        last.clone(),
        done.clone(),
    ]));
    assert_eq!(hidden.result, Err(ModelError::Refused));
    last["usage"]["completion_tokens"] = json!(0);
    last["usage"]["total_tokens"] = json!(201);
    let forged = read(&sse(&[last, done]));
    assert_eq!(forged.result, Err(ModelError::Protocol));
    assert_eq!(forged.usage, None);
}

#[test]
fn post_terminator_frames_cannot_supply_the_first_usage_report() {
    let last = frame("合成回答", Some("stop"));
    let done = json!("[DONE]");
    let bill = json!({"choices":[],"usage":usage()});
    let late = read(&sse(&[last.clone(), done.clone(), bill.clone()]));
    assert_eq!(late.result, Err(ModelError::Protocol));
    assert_eq!(late.usage, None);

    let mut conflict = bill.clone();
    conflict["usage"]["completion_tokens"] = json!(19);
    conflict["usage"]["total_tokens"] = json!(220);
    let late_conflict = read(&sse(&[last, bill, done, conflict]));
    assert_eq!(late_conflict.result, Err(ModelError::Protocol));
    assert_eq!(late_conflict.usage, None);
}
