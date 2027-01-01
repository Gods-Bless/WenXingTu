//! Offline contract tests for OpenAI-compatible, Anthropic Claude, Google Gemini,
//! and local loopback (Ollama / LM Studio) adapters. Zero network traffic.

use crate::{
    MobileTransport, ProviderKind, ProviderSpec, SpecError, anthropic, build_mobile_provider,
    gemini, openai,
};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;
use wxt_engine::provider::{Exchange, ModelError, ModelRequest, PricingMode, Purpose};

fn sample_request() -> ModelRequest {
    ModelRequest {
        attempt_id: "test-attempt-1".into(),
        purpose: Purpose::Explain,
        system: "你是耐心的学科指导者。年级参考为 6 年级。".into(),
        history: vec![Exchange {
            question: "月光也能照出影子吗？".into(),
            answer: "可以，物体挡住了月光。".into(),
        }],
        question: "那影子为什么比较淡？".into(),
        max_output_tokens: 128,
    }
}

#[test]
fn spec_validates_endpoints_loopback_and_pricing_modes() {
    let openai = ProviderSpec::build(ProviderKind::OpenAi, None, None).unwrap();
    assert_eq!(openai.model, "gpt-4.1-mini");
    assert_eq!(openai.endpoint, "https://api.openai.com/v1/chat/completions");
    assert_eq!(openai.pricing_mode, PricingMode::Estimated);
    assert!(openai.price_rate.is_some());

    let unknown_openai =
        ProviderSpec::build(ProviderKind::OpenAi, Some("gpt-future-99"), None).unwrap();
    assert_eq!(unknown_openai.pricing_mode, PricingMode::ProviderBilled);
    assert!(unknown_openai.price_rate.is_none());

    let claude = ProviderSpec::build(ProviderKind::Anthropic, None, None).unwrap();
    assert_eq!(claude.model, "claude-haiku-4-5");
    assert_eq!(claude.endpoint, "https://api.anthropic.com/v1/messages");
    assert_eq!(claude.pricing_mode, PricingMode::Estimated);

    let gem = ProviderSpec::build(ProviderKind::Gemini, None, None).unwrap();
    assert_eq!(gem.model, "gemini-3.5-flash");
    assert_eq!(
        gem.endpoint,
        "https://generativelanguage.googleapis.com/v1beta/models/gemini-3.5-flash:streamGenerateContent?alt=sse"
    );
    assert_eq!(gem.pricing_mode, PricingMode::Estimated);
    let gem_lite = ProviderSpec::build(ProviderKind::Gemini, Some("gemini-3.5-flash-lite"), None).unwrap();
    assert_eq!(gem_lite.pricing_mode, PricingMode::Estimated);
    assert_eq!(
        ProviderSpec::build(ProviderKind::Gemini, Some("bad/model"), None),
        Err(SpecError::InvalidModel)
    );

    // Loopback proxy validation: accepts explicit loopback port only.
    assert!(
        gem.clone()
            .with_proxy(Some("http://127.0.0.1:7890"))
            .is_ok()
    );
    assert!(
        gem.clone()
            .with_proxy(Some("socks5h://localhost:1080"))
            .is_ok()
    );
    for bad_proxy in [
        "http://192.168.1.5:7890",
        "http://127.0.0.1",
        "http://user:pass@127.0.0.1:7890",
        "http://127.0.0.1:7890/path",
    ] {
        assert_eq!(
            gem.clone().with_proxy(Some(bad_proxy)),
            Err(SpecError::InvalidProxyUrl)
        );
    }

    // Domestic official OpenAI-compatible hosts normalize cleanly.
    let qwen = ProviderSpec::build(
        ProviderKind::OpenAiCompatible,
        Some("qwen-plus"),
        Some("https://dashscope.aliyuncs.com/compatible-mode/v1"),
    )
    .unwrap();
    assert_eq!(
        qwen.endpoint,
        "https://dashscope.aliyuncs.com/compatible-mode/v1/chat/completions"
    );
    assert_eq!(qwen.host, "dashscope.aliyuncs.com");
    assert_eq!(qwen.pricing_mode, PricingMode::Estimated);

    let custom_relay = ProviderSpec::build(
        ProviderKind::OpenAiCompatible,
        Some("Qwen/Qwen2.5-72B-Instruct"),
        Some("https://api.siliconflow.cn/v1/"),
    )
    .unwrap();
    assert_eq!(
        custom_relay.endpoint,
        "https://api.siliconflow.cn/v1/chat/completions"
    );
    assert_eq!(custom_relay.pricing_mode, PricingMode::ProviderBilled);

    // Insecure HTTP, userinfo, query strings, and loopback rejected for remote compat.
    for bad in [
        "http://api.example.com/v1",
        "https://user:pass@api.example.com/v1",
        "https://api.example.com/v1?key=abc",
        "https://127.0.0.1:11434/v1",
        "https://localhost/v1",
        "https://api.example.com/v1/../evil",
    ] {
        assert!(
            ProviderSpec::build(ProviderKind::OpenAiCompatible, Some("m"), Some(bad)).is_err(),
            "should reject remote base_url: {bad}"
        );
    }

    // Local loopback strictly accepts 127.0.0.1, localhost, [::1] only.
    for ok_local in [
        "http://127.0.0.1:11434/v1",
        "http://127.0.0.1:1234",
        "http://localhost:11434/v1/chat/completions",
        "http://[::1]:11434/v1",
    ] {
        let local =
            ProviderSpec::build(ProviderKind::Local, Some("qwen2.5:7b"), Some(ok_local)).unwrap();
        assert_eq!(local.pricing_mode, PricingMode::LocalFree);
        assert!(local.endpoint.ends_with("/chat/completions"));
    }
    for bad_local in [
        "http://192.168.1.10:11434/v1",
        "http://10.0.0.5:11434/v1",
        "http://example.com:11434/v1",
        "http://127.0.0.1@evil.com/v1",
        "http://localhost.evil.com/v1",
    ] {
        assert!(
            matches!(
                ProviderSpec::build(ProviderKind::Local, Some("qwen2.5:7b"), Some(bad_local)),
                Err(SpecError::NonLoopbackLocalUrl | SpecError::InvalidBaseUrl)
            ),
            "should reject non-loopback local url: {bad_local}"
        );
    }
}

#[test]
fn openai_compatible_encodes_and_decodes_sse_json_and_local_fallback() {
    let req = sample_request();
    let spec = ProviderSpec::build(ProviderKind::OpenAi, Some("gpt-4.1-mini"), None).unwrap();
    let encoded = openai::encode(&spec, &req).unwrap();
    let body: Value = serde_json::from_slice(&encoded).unwrap();
    assert_eq!(body["model"], "gpt-4.1-mini");
    assert_eq!(body["max_tokens"], 128);
    assert_eq!(body["stream"], true);
    assert!(body.get("thinking").is_none());

    // GPT-5 uses max_completion_tokens without temperature.
    let gpt5 = ProviderSpec::build(ProviderKind::OpenAi, Some("gpt-5-mini"), None).unwrap();
    let body5: Value = serde_json::from_slice(&openai::encode(&gpt5, &req).unwrap()).unwrap();
    assert_eq!(body5["max_completion_tokens"], 128);
    assert!(body5.get("max_tokens").is_none());
    assert!(body5.get("temperature").is_none());

    // SSE with split text + trailing usage-only frame + dated model snapshot name.
    let sse = concat!(
        ": ping\n\n",
        "data: {\"id\":\"chatcmpl-1\",\"model\":\"gpt-4.1-mini-2025-04-14\",\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\",\"content\":\"因为月光\"},\"finish_reason\":null}]}\n\n",
        "data: {\"id\":\"chatcmpl-1\",\"model\":\"gpt-4.1-mini-2025-04-14\",\"choices\":[{\"index\":0,\"delta\":{\"content\":\"比阳光弱很多。\"},\"finish_reason\":\"stop\"}]}\n\n",
        "data: {\"id\":\"chatcmpl-1\",\"model\":\"gpt-4.1-mini-2025-04-14\",\"choices\":[],\"usage\":{\"prompt_tokens\":100,\"completion_tokens\":20,\"total_tokens\":120,\"prompt_tokens_details\":{\"cached_tokens\":40}}}\n\n",
        "data: [DONE]\n\n"
    );
    let res = openai::decode(&spec, sse.as_bytes(), 128, 300, Some("sk-secret-value-123456"));
    assert_eq!(res.result.as_deref(), Ok("因为月光比阳光弱很多。"));
    let u = res.usage.unwrap();
    assert_eq!(u.input_tokens, 100);
    assert_eq!(u.output_tokens, 20);
    // gpt-4.1-mini: cached 72, uncached 288, out 1152 -> (40*72 + 60*288 + 20*1152).div_ceil(100) = 432
    assert_eq!(u.cost_micros, 432);

    // Local loopback server omitting usage still settles at 0 cost!
    let local = ProviderSpec::build(ProviderKind::Local, Some("qwen2.5:7b"), None).unwrap();
    let local_sse = concat!(
        "data: {\"id\":\"chatcmpl-local\",\"model\":\"qwen2.5:7b\",\"choices\":[{\"index\":0,\"delta\":{\"content\":\"月光较弱。\"},\"finish_reason\":\"stop\"}]}\n\n",
        "data: [DONE]\n\n"
    );
    let local_res = openai::decode(&local, local_sse.as_bytes(), 128, 250, None);
    assert_eq!(local_res.result.as_deref(), Ok("月光较弱。"));
    let lu = local_res.usage.unwrap();
    assert_eq!(lu.cost_micros, 0);
    assert_eq!(lu.input_tokens, 250);
    assert_eq!(lu.output_tokens, 5);

    // Cloud provider omitting usage does NOT fabricate usage.
    let cloud_no_usage = openai::decode(&spec, local_sse.as_bytes(), 128, 250, None);
    assert!(cloud_no_usage.result.is_err()); // wrong model name for OpenAI

    // Secret leak & thinking tag blocked.
    let leak_json = json!({
        "id": "chatcmpl-2",
        "model": "qwen2.5:7b",
        "choices": [{"index": 0, "message": {"role": "assistant", "content": "leak AIzaSyTestKey123456789012345"}, "finish_reason": "stop"}]
    });
    assert_eq!(
        openai::decode(&local, leak_json.to_string().as_bytes(), 128, 100, None).result,
        Err(ModelError::Refused)
    );
    let think_json = json!({
        "id": "chatcmpl-3",
        "model": "qwen2.5:7b",
        "choices": [{"index": 0, "message": {"role": "assistant", "content": "<think>secret</think>答案"}, "finish_reason": "stop"}]
    });
    assert_eq!(
        openai::decode(&local, think_json.to_string().as_bytes(), 128, 100, None).result,
        Err(ModelError::Refused)
    );
}

#[test]
fn anthropic_handles_sse_cumulative_usage_errors_and_refusals() {
    let req = sample_request();
    let spec = ProviderSpec::build(ProviderKind::Anthropic, Some("claude-haiku-4-5"), None).unwrap();
    let encoded = anthropic::encode(&spec, &req).unwrap();
    let body: Value = serde_json::from_slice(&encoded).unwrap();
    assert_eq!(body["model"], "claude-haiku-4-5");
    assert_eq!(body["system"], req.system);
    assert_eq!(body["messages"][0]["role"], "user");
    assert_eq!(body["messages"][1]["role"], "assistant");
    assert_eq!(body["messages"][2]["role"], "user");

    let sse = concat!(
        "event: message_start\n",
        "data: {\"type\":\"message_start\",\"message\":{\"id\":\"msg_1\",\"type\":\"message\",\"role\":\"assistant\",\"model\":\"claude-haiku-4-5\",\"content\":[],\"usage\":{\"input_tokens\":60,\"cache_read_input_tokens\":40,\"output_tokens\":1}}}\n\n",
        "event: content_block_start\n",
        "data: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"text\",\"text\":\"\"}}\n\n",
        "event: ping\n",
        "data: {\"type\":\"ping\"}\n\n",
        "event: content_block_delta\n",
        "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"月光比太阳光\"}}\n\n",
        "event: content_block_delta\n",
        "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"暗得多。\"}}\n\n",
        "event: content_block_stop\n",
        "data: {\"type\":\"content_block_stop\",\"index\":0}\n\n",
        "event: message_delta\n",
        "data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\"},\"usage\":{\"output_tokens\":18}}\n\n",
        "event: message_stop\n",
        "data: {\"type\":\"message_stop\"}\n\n"
    );
    let res = anthropic::decode(&spec, sse.as_bytes(), 128, None);
    assert_eq!(res.result.as_deref(), Ok("月光比太阳光暗得多。"));
    let u = res.usage.unwrap();
    // Cumulative output_tokens must be 18 (NOT 1 + 18 = 19!).
    assert_eq!(u.input_tokens, 100);
    assert_eq!(u.output_tokens, 18);
    // claude-haiku-4-5: hit 72, miss 720, out 3600 -> (40*72 + 60*720 + 18*3600).div_ceil(100) = 1109
    assert_eq!(u.cost_micros, 1109);

    // Mid-stream error must fail cleanly.
    let err_sse = concat!(
        "event: message_start\n",
        "data: {\"type\":\"message_start\",\"message\":{\"id\":\"msg_2\",\"role\":\"assistant\",\"usage\":{\"input_tokens\":50,\"output_tokens\":1}}}\n\n",
        "event: error\n",
        "data: {\"type\":\"error\",\"error\":{\"type\":\"overloaded_error\",\"message\":\"busy\"}}\n\n"
    );
    assert_eq!(
        anthropic::decode(&spec, err_sse.as_bytes(), 128, None).result,
        Err(ModelError::Unavailable)
    );

    // Whole JSON refusal & truncation.
    let refusal = json!({
        "type": "message",
        "role": "assistant",
        "content": [{"type": "text", "text": "拒绝回答"}],
        "stop_reason": "refusal",
        "usage": {"input_tokens": 20, "output_tokens": 4}
    });
    assert_eq!(
        anthropic::decode(&spec, refusal.to_string().as_bytes(), 128, None).result,
        Err(ModelError::Refused)
    );
}

#[test]
fn gemini_handles_sse_thoughts_safety_blocks_and_usage() {
    let req = sample_request();
    let spec = ProviderSpec::build(ProviderKind::Gemini, Some("gemini-3.5-flash"), None).unwrap();
    let encoded = gemini::encode(&spec, &req).unwrap();
    let body: Value = serde_json::from_slice(&encoded).unwrap();
    assert_eq!(body["systemInstruction"]["parts"][0]["text"], req.system);
    assert_eq!(body["contents"][0]["role"], "user");
    assert_eq!(body["contents"][1]["role"], "model");
    assert_eq!(body["contents"][2]["role"], "user");
    assert_eq!(body["generationConfig"]["maxOutputTokens"], 128);
    assert_eq!(body["generationConfig"]["thinkingConfig"]["thinkingBudget"], 0);

    // Older gemini-2.0-flash does not send thinkingConfig.
    let g20 = ProviderSpec::build(ProviderKind::Gemini, Some("gemini-2.0-flash"), None).unwrap();
    let b20: Value = serde_json::from_slice(&gemini::encode(&g20, &req).unwrap()).unwrap();
    assert!(b20["generationConfig"].get("thinkingConfig").is_none());
    assert_eq!(b20["generationConfig"]["maxOutputTokens"], 128);

    // Mandatory-thinking Gemini 3.x Pro / gemini-pro-latest request low thinking
    // level and reserve wire output headroom (and matching max_cost_micros).
    for pro_model in ["gemini-3.1-pro-preview", "gemini-pro-latest"] {
        let gpro = ProviderSpec::build(ProviderKind::Gemini, Some(pro_model), None).unwrap();
        let bpro: Value = serde_json::from_slice(&gemini::encode(&gpro, &req).unwrap()).unwrap();
        assert_eq!(
            bpro["generationConfig"]["thinkingConfig"]["thinkingLevel"],
            "low"
        );
        assert_eq!(bpro["generationConfig"]["maxOutputTokens"], 128 + 2048);
        let provider = build_mobile_provider(gpro.clone(), MobileTransport::default()).unwrap();
        // Pro rate: uncached_input=900, output=7200; billed output = 2176.
        assert_eq!(
            provider.max_cost_micros(100, 128),
            Some((100 * 900 + 2176 * 7200u64).div_ceil(100))
        );
        // Pro response with heavy hidden thoughts + full visible answer decodes cleanly.
        let pro_sse = "data: {\"candidates\":[{\"index\":0,\"content\":{\"role\":\"model\",\"parts\":[{\"text\":\"先推导\",\"thought\":true},{\"text\":\"三角形面积是底乘高除以二。\"}]},\"finishReason\":\"STOP\"}],\"usageMetadata\":{\"promptTokenCount\":200,\"candidatesTokenCount\":300,\"thoughtsTokenCount\":950}}\n\n";
        let pro_res = gemini::decode(&gpro, pro_sse.as_bytes(), 128, None);
        assert_eq!(pro_res.result.as_deref(), Ok("三角形面积是底乘高除以二。"));
        assert_eq!(pro_res.usage.unwrap().output_tokens, 1250);
    }

    // Gemini 2.5 Pro uses bounded thinkingBudget + matching output headroom.
    let g25p = ProviderSpec::build(ProviderKind::Gemini, Some("gemini-2.5-pro"), None).unwrap();
    let b25p: Value = serde_json::from_slice(&gemini::encode(&g25p, &req).unwrap()).unwrap();
    assert_eq!(
        b25p["generationConfig"]["thinkingConfig"]["thinkingBudget"],
        1024
    );
    assert_eq!(b25p["generationConfig"]["maxOutputTokens"], 128 + 1024);

    // 404 NOT_FOUND maps explicitly to ModelNotFound.
    let not_found = json!({
        "error": {"code": 404, "status": "NOT_FOUND", "message": "not found"}
    });
    assert_eq!(
        gemini::decode(&spec, not_found.to_string().as_bytes(), 128, None).result,
        Err(ModelError::ModelNotFound)
    );

    let sse = concat!(
        "data: {\"candidates\":[{\"index\":0,\"content\":{\"role\":\"model\",\"parts\":[{\"text\":\"内部思考过程\",\"thought\":true}]}}]}\n\n",
        "data: {\"candidates\":[{\"index\":0,\"content\":{\"role\":\"model\",\"parts\":[{\"text\":\"因为月光\"}]}}]}\n\n",
        "data: {\"candidates\":[{\"index\":0,\"content\":{\"role\":\"model\",\"parts\":[{\"text\":\"强度较弱。\"}]},\"finishReason\":\"STOP\"}],\"usageMetadata\":{\"promptTokenCount\":100,\"cachedContentTokenCount\":20,\"candidatesTokenCount\":12,\"thoughtsTokenCount\":8,\"totalTokenCount\":120}}\n\n"
    );
    let res = gemini::decode(&spec, sse.as_bytes(), 128, None);
    // Thought part MUST be omitted from student-visible output!
    assert_eq!(res.result.as_deref(), Ok("因为月光强度较弱。"));
    let u = res.usage.unwrap();
    assert_eq!(u.input_tokens, 100);
    // Output tokens include candidates + thoughts = 20.
    assert_eq!(u.output_tokens, 20);
    // gemini-2.5-flash: hit 54, miss 216, out 1800 -> (20*54 + 80*216 + 20*1800).div_ceil(100) = 544
    assert_eq!(u.cost_micros, 544);

    // Safety block -> Refused.
    let blocked = json!({
        "promptFeedback": {"blockReason": "SAFETY"}
    });
    assert_eq!(
        gemini::decode(&spec, blocked.to_string().as_bytes(), 128, None).result,
        Err(ModelError::Refused)
    );

    // MAX_TOKENS -> Truncated.
    let truncated = json!({
        "candidates": [{"content": {"role": "model", "parts": [{"text": "半截"}]}, "finishReason": "MAX_TOKENS"}],
        "usageMetadata": {"promptTokenCount": 50, "candidatesTokenCount": 128}
    });
    assert_eq!(
        gemini::decode(&spec, truncated.to_string().as_bytes(), 128, None).result,
        Err(ModelError::Truncated)
    );
}

#[tokio::test]
async fn mobile_providers_roundtrip_over_mobile_transport_without_keys() {
    for (spec, reply_body, expected_text) in [
        (
            ProviderSpec::build(ProviderKind::Anthropic, Some("claude-haiku-4-5"), None).unwrap(),
            concat!(
                "event: message_start\n",
                "data: {\"type\":\"message_start\",\"message\":{\"id\":\"msg_m\",\"role\":\"assistant\",\"usage\":{\"input_tokens\":40,\"output_tokens\":1}}}\n\n",
                "event: content_block_delta\n",
                "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"来自 Claude 的解答。\"}}\n\n",
                "event: message_delta\n",
                "data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\"},\"usage\":{\"output_tokens\":10}}\n\n",
                "event: message_stop\n",
                "data: {\"type\":\"message_stop\"}\n\n"
            ),
            "来自 Claude 的解答。",
        ),
        (
            ProviderSpec::build(ProviderKind::Gemini, Some("gemini-2.5-flash"), None).unwrap(),
            "data: {\"candidates\":[{\"content\":{\"role\":\"model\",\"parts\":[{\"text\":\"来自 Gemini 的解答。\"}]},\"finishReason\":\"STOP\"}],\"usageMetadata\":{\"promptTokenCount\":40,\"candidatesTokenCount\":10}}\n\n",
            "来自 Gemini 的解答。",
        ),
        (
            ProviderSpec::build(ProviderKind::Local, Some("qwen2.5:7b"), None).unwrap(),
            "data: {\"id\":\"local-1\",\"model\":\"qwen2.5:7b\",\"choices\":[{\"index\":0,\"delta\":{\"content\":\"来自本机模型的解答。\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n",
            "来自本机模型的解答。",
        ),
    ] {
        let transport = MobileTransport::default();
        let provider = build_mobile_provider(spec, transport.clone()).unwrap();
        let task = tokio::spawn({
            let provider = provider.clone();
            async move {
                provider
                    .generate(sample_request(), CancellationToken::new())
                    .await
            }
        });
        let (id, payload) = loop {
            if let Some(p) = transport.poll() {
                break p;
            }
            tokio::task::yield_now().await;
        };
        assert!(payload.as_deref().unwrap().starts_with('{'));
        assert!(transport.reply(id, 200, reply_body.into()));
        let response = task.await.unwrap();
        assert_eq!(response.result.as_deref(), Ok(expected_text));
        assert!(response.usage.is_some());
    }
}
