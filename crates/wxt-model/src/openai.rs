//! OpenAI Chat Completions & compatible adapter.
//!
//! Covers:
//! - Official OpenAI (`https://api.openai.com/v1/chat/completions`)
//! - Custom HTTPS OpenAI-compatible APIs (Qwen, GLM, Kimi, SiliconFlow, etc.)
//! - Strictly loopback local servers (Ollama / LM Studio) with zero API cost
//!   and zero cloud fallback.

use crate::{
    MobileTransport,
    leak::{contains_thinking_tags, leaks},
    spec::{ProviderKind, ProviderSpec},
    stream::failure,
};
use serde::{Deserialize, Serialize, de::IgnoredAny};
use std::{collections::VecDeque, sync::Mutex};
#[cfg(feature = "desktop")]
use std::time::Instant;
use tokio_util::sync::CancellationToken;
use wxt_domain::{AttemptId, Usage};
#[cfg(feature = "desktop")]
use wxt_engine::credentials::Credential;
use wxt_engine::provider::{
    Generation, ModelCapabilities, ModelError, ModelProvider, ModelRequest, ModelResponse,
    PricingMode, Support,
};

const WINDOW: u64 = 32_768;
const MAX_OUTPUT: u64 = 4096;
const MAX_TEXT: usize = 64 * 1024;
const MAX_WIRE: usize = 2 * 1024 * 1024;

enum Route {
    #[cfg(feature = "desktop")]
    Desktop(Option<Credential>),
    App(MobileTransport),
}

impl Route {
    fn secret(&self) -> Option<&str> {
        match self {
            #[cfg(feature = "desktop")]
            Self::Desktop(key) => key.as_ref().map(Credential::expose_secret),
            Self::App(_) => None,
        }
    }
}

pub struct OpenAiCompatible {
    route: Route,
    spec: ProviderSpec,
    recent: Mutex<VecDeque<(AttemptId, Option<u64>)>>,
}

impl OpenAiCompatible {
    #[cfg(feature = "desktop")]
    pub fn new(spec: ProviderSpec, credential: Option<Credential>) -> Result<Self, ModelError> {
        if !matches!(
            spec.kind,
            ProviderKind::OpenAi | ProviderKind::OpenAiCompatible | ProviderKind::Local
        ) {
            return Err(ModelError::InvalidRequest);
        }
        if spec.kind.requires_key() && credential.is_none() {
            return Err(ModelError::Authentication);
        }
        Ok(Self {
            route: Route::Desktop(credential),
            spec,
            recent: Mutex::default(),
        })
    }

    pub fn mobile(spec: ProviderSpec, transport: MobileTransport) -> Result<Self, ModelError> {
        if !matches!(
            spec.kind,
            ProviderKind::OpenAi | ProviderKind::OpenAiCompatible | ProviderKind::Local
        ) {
            return Err(ModelError::InvalidRequest);
        }
        Ok(Self {
            route: Route::App(transport),
            spec,
            recent: Mutex::default(),
        })
    }

    fn record_latency(&self, attempt: AttemptId, first_chunk_ms: Option<u64>) {
        if attempt.0.is_empty()
            || attempt.0.len() > 256
            || !attempt
                .0
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
            || self
                .route
                .secret()
                .is_some_and(|key| attempt.0.contains(key))
        {
            return;
        }
        if let Ok(mut recent) = self.recent.lock() {
            if recent.len() == 64 {
                recent.pop_front();
            }
            recent.push_back((attempt, first_chunk_ms));
        }
    }
}

impl ModelProvider for OpenAiCompatible {
    fn first_chunk_ms(&self, attempt: &AttemptId) -> Option<u64> {
        self.recent
            .lock()
            .ok()?
            .iter()
            .rev()
            .find(|(id, _)| id == attempt)
            .and_then(|(_, ms)| *ms)
    }

    fn model_id(&self) -> Option<&str> {
        Some(&self.spec.model)
    }

    fn pricing_mode(&self) -> PricingMode {
        self.spec.pricing_mode
    }

    fn capabilities(&self) -> ModelCapabilities {
        ModelCapabilities {
            text: Support::Verified,
            system: Support::Verified,
            streaming: Support::Verified,
            usage: if self.spec.kind == ProviderKind::Local {
                Support::Unknown
            } else {
                Support::Verified
            },
            structured: Support::Unsupported,
            context_window: WINDOW,
            max_output_tokens: MAX_OUTPUT,
        }
    }

    fn estimate_tokens(&self, request: &ModelRequest) -> u64 {
        encode(&self.spec, request).map_or(u64::MAX, |bytes| {
            let chars = std::str::from_utf8(&bytes)
                .map_or(bytes.len(), |s| s.chars().count()) as u64;
            chars.saturating_mul(5).div_ceil(4)
        })
    }

    fn max_cost_micros(&self, input: u64, output: u64) -> Option<u64> {
        match self.spec.pricing_mode {
            PricingMode::Estimated => self
                .spec
                .price_rate
                .map(|rate| rate.estimate_cost(input, output)),
            PricingMode::ProviderBilled => None,
            PricingMode::LocalFree => Some(0),
        }
    }

    fn generate(&self, request: ModelRequest, cancel: CancellationToken) -> Generation<'_> {
        Box::pin(async move {
            #[cfg(feature = "desktop")]
            let start = Instant::now();
            if cancel.is_cancelled() {
                return failure(ModelError::Cancelled);
            }
            let payload = match encode(&self.spec, &request) {
                Ok(payload) => payload,
                Err(err) => return failure(err),
            };
            let estimated_input = payload.len() as u64;
            let secret = self.route.secret();
            let has_leak = |s: &str| leaks(s, secret);
            if has_leak(&request.question)
                || has_leak(&request.system)
                || request
                    .history
                    .iter()
                    .any(|pair| has_leak(&pair.question) || has_leak(&pair.answer))
            {
                return failure(ModelError::InvalidRequest);
            }
            #[cfg_attr(not(feature = "desktop"), allow(unused_mut))]
            let mut first_chunk_ms = None;
            let received = match &self.route {
                Route::App(channel) => channel.post(payload, cancel.clone()).await,
                #[cfg(feature = "desktop")]
                Route::Desktop(key) => {
                    let auth = if self.spec.kind == ProviderKind::Local {
                        crate::transport::AuthScheme::LocalOptionalBearer
                    } else {
                        crate::transport::AuthScheme::Bearer
                    };
                    crate::transport::post_to(
                        &self.spec.endpoint,
                        auth,
                        payload,
                        key.as_ref(),
                        self.spec.proxy.as_deref(),
                        cancel.clone(),
                        start,
                        &mut first_chunk_ms,
                    )
                    .await
                }
            };
            let mut response = match received {
                Ok((bytes, interruption)) => {
                    let mut response = decode(
                        &self.spec,
                        &bytes,
                        request.max_output_tokens,
                        estimated_input,
                        secret,
                    );
                    if let Some(error) = interruption {
                        response.result = Err(error);
                    }
                    response
                }
                Err(error) => failure(error),
            };
            self.record_latency(request.attempt_id, first_chunk_ms);
            if cancel.is_cancelled() {
                response.result = Err(ModelError::Cancelled);
            }
            response
        })
    }
}

#[derive(Serialize)]
struct WireMessage<'a> {
    role: &'static str,
    content: &'a str,
}

fn uses_completion_tokens_only(spec: &ProviderSpec) -> bool {
    if spec.kind != ProviderKind::OpenAi {
        return false;
    }
    let m = spec.model.to_ascii_lowercase();
    m.starts_with("gpt-5") || m.starts_with("o1") || m.starts_with("o3") || m.starts_with("o4")
}

pub(crate) fn encode(spec: &ProviderSpec, req: &ModelRequest) -> Result<Vec<u8>, ModelError> {
    if req.system.trim().is_empty()
        || req.question.trim().is_empty()
        || !(1..=MAX_OUTPUT).contains(&req.max_output_tokens)
    {
        return Err(ModelError::InvalidRequest);
    }
    let content_len = req.history.iter().fold(
        req.system.len().saturating_add(req.question.len()),
        |len, pair| {
            len.saturating_add(pair.question.len())
                .saturating_add(pair.answer.len())
        },
    );
    if content_len as u64 > WINDOW - req.max_output_tokens {
        return Err(ModelError::TooLarge);
    }
    let mut messages = vec![WireMessage {
        role: "system",
        content: &req.system,
    }];
    for pair in &req.history {
        messages.push(WireMessage {
            role: "user",
            content: &pair.question,
        });
        messages.push(WireMessage {
            role: "assistant",
            content: &pair.answer,
        });
    }
    messages.push(WireMessage {
        role: "user",
        content: &req.question,
    });
    let body = if uses_completion_tokens_only(spec) {
        serde_json::json!({
            "model": spec.model,
            "messages": messages,
            "max_completion_tokens": req.max_output_tokens,
            "stream": true,
            "stream_options": {"include_usage": true},
        })
    } else {
        serde_json::json!({
            "model": spec.model,
            "messages": messages,
            "max_tokens": req.max_output_tokens,
            "temperature": 0.2,
            "stream": true,
            "stream_options": {"include_usage": true},
        })
    };
    let bytes = serde_json::to_vec(&body).map_err(|_| ModelError::InvalidRequest)?;
    if bytes.len() as u64 > WINDOW - req.max_output_tokens {
        return Err(ModelError::TooLarge);
    }
    Ok(bytes)
}

#[derive(Deserialize)]
struct Chunk {
    id: Option<String>,
    model: Option<String>,
    #[serde(default)]
    choices: Vec<Choice>,
    usage: Option<TokenReport>,
    error: Option<IgnoredAny>,
}

#[derive(Deserialize)]
struct Choice {
    #[serde(default)]
    index: usize,
    finish_reason: Option<String>,
    delta: Option<Content>,
    message: Option<Content>,
}

#[derive(Deserialize)]
struct Content {
    role: Option<String>,
    content: Option<String>,
    refusal: Option<IgnoredAny>,
    tool_calls: Option<IgnoredAny>,
    function_call: Option<IgnoredAny>,
}

#[derive(Deserialize)]
struct TokenReport {
    prompt_tokens: u64,
    completion_tokens: u64,
    total_tokens: Option<u64>,
    prompt_cache_hit_tokens: Option<u64>,
    prompt_tokens_details: Option<PromptDetails>,
}

#[derive(Deserialize)]
struct PromptDetails {
    cached_tokens: Option<u64>,
}

impl TokenReport {
    fn verified(self, spec: &ProviderSpec, limit: u64) -> Result<Usage, ModelError> {
        let input = self.prompt_tokens;
        let output = self.completion_tokens;
        let cached = self
            .prompt_tokens_details
            .and_then(|d| d.cached_tokens)
            .or(self.prompt_cache_hit_tokens)
            .unwrap_or(0);
        let uncached = input.checked_sub(cached).ok_or(ModelError::Protocol)?;
        let total = input.checked_add(output).ok_or(ModelError::Protocol)?;
        if (spec.kind != ProviderKind::Local && input == 0)
            || output > limit.saturating_add(64)
            || total > 262_144
            || self.total_tokens.is_some_and(|t| t != total)
        {
            return Err(ModelError::Protocol);
        }
        let cost_micros = match spec.pricing_mode {
            PricingMode::Estimated => spec
                .price_rate
                .map_or(0, |rate| rate.price(cached, uncached, output)),
            PricingMode::ProviderBilled | PricingMode::LocalFree => 0,
        };
        Ok(Usage {
            input_tokens: input,
            output_tokens: output,
            cost_micros,
        })
    }
}

#[derive(Default)]
struct Reply {
    seen_model: Option<String>,
    text: String,
    finish: Option<Result<(), ModelError>>,
    refused: bool,
    invalid: bool,
    too_large: bool,
    usage: Option<Usage>,
}

impl Reply {
    fn accepts_model(spec: &ProviderSpec, reported: &str) -> bool {
        if reported.is_empty() || reported.len() > 160 || reported.chars().any(char::is_control) {
            return false;
        }
        if spec.kind == ProviderKind::OpenAi {
            let expected = spec.model.to_ascii_lowercase();
            let got = reported.to_ascii_lowercase();
            return got == expected || got.starts_with(&format!("{expected}-"));
        }
        true
    }

    fn accept(
        &mut self,
        spec: &ProviderSpec,
        data: &str,
        streaming: bool,
        limit: u64,
    ) -> Result<(), ModelError> {
        let chunk: Chunk = serde_json::from_str(data).map_err(|_| ModelError::Protocol)?;
        if let Some(id) = &chunk.id
            && (id.len() > 256 || id.chars().any(char::is_control))
        {
            return Err(ModelError::Protocol);
        }
        if let Some(model) = chunk.model {
            if !Self::accepts_model(spec, &model) {
                return Err(ModelError::Protocol);
            }
            if self.seen_model.as_ref().is_some_and(|prev| prev != &model) {
                return Err(ModelError::Protocol);
            }
            self.seen_model = Some(model);
        }
        self.invalid |= chunk.error.is_some();

        match chunk.choices.len() {
            0 if streaming && chunk.usage.is_some() => {}
            0 if streaming && self.finish.is_none() && chunk.error.is_none() => {
                // Some OpenAI-compatible relays send an initial empty choices frame.
            }
            1 if self.finish.is_none() => {
                let choice = chunk.choices.into_iter().next().expect("one choice");
                self.invalid |= choice.index != 0;
                match (streaming, choice.delta, choice.message) {
                    (true, Some(part), None) | (false, None, Some(part)) => {
                        self.invalid |= part
                            .role
                            .as_deref()
                            .is_some_and(|role| role != "assistant" && !role.is_empty())
                            || (!streaming && part.role.is_none())
                            || part.tool_calls.is_some()
                            || part.function_call.is_some();
                        self.refused |= part.refusal.is_some();
                        if let Some(s) = part.content {
                            self.too_large |= self.text.len().saturating_add(s.len()) > MAX_TEXT;
                            if !self.too_large {
                                self.text.push_str(&s);
                            }
                        }
                    }
                    _ => self.invalid = true,
                }
                if let Some(reason) = choice.finish_reason.as_deref().filter(|r| !r.is_empty()) {
                    self.finish = Some(match reason {
                        "stop" => Ok(()),
                        "length" => Err(ModelError::Truncated),
                        "content_filter" => Err(ModelError::Refused),
                        "aborted" => Err(ModelError::Interrupted),
                        _ => Err(ModelError::Protocol),
                    });
                }
            }
            _ => self.invalid = true,
        }

        if let Some(report) = chunk.usage {
            let usage = report.verified(spec, limit)?;
            if self.usage.is_some_and(|prev| prev != usage) {
                return Err(ModelError::Protocol);
            }
            self.usage = Some(usage);
        }
        Ok(())
    }

    fn complete(
        self,
        spec: &ProviderSpec,
        done: bool,
        estimated_input: u64,
        secret: Option<&str>,
    ) -> ModelResponse {
        let result = if self.invalid {
            Err(ModelError::Protocol)
        } else if !done || self.finish.is_none() {
            Err(ModelError::Interrupted)
        } else if self.refused
            || leaks(&self.text, secret)
            || contains_thinking_tags(&self.text)
        {
            Err(ModelError::Refused)
        } else if let Some(Err(err)) = self.finish {
            Err(err)
        } else if self.too_large {
            Err(ModelError::TooLarge)
        } else if self.text.trim().is_empty() {
            Err(ModelError::Protocol)
        } else {
            Ok(self.text)
        };
        // Local loopback servers (older Ollama / LM Studio) may omit usage in streaming mode.
        // Because local cost is 0, settle completed local replies with bounded local estimates.
        // Cloud providers NEVER fabricate usage.
        let usage = match (self.usage, spec.pricing_mode, &result) {
            (Some(u), _, _) => Some(u),
            (None, PricingMode::LocalFree, Ok(text)) => Some(Usage {
                input_tokens: estimated_input,
                output_tokens: text.chars().count() as u64,
                cost_micros: 0,
            }),
            _ => None,
        };
        ModelResponse { result, usage }
    }
}

pub(crate) fn decode(
    spec: &ProviderSpec,
    bytes: &[u8],
    limit: u64,
    estimated_input: u64,
    secret: Option<&str>,
) -> ModelResponse {
    if bytes.len() > MAX_WIRE {
        return failure(ModelError::TooLarge);
    }
    let Ok(raw) = std::str::from_utf8(bytes) else {
        return failure(ModelError::Protocol);
    };
    let input = raw.trim_start_matches('\u{feff}').trim();
    let mut reply = Reply::default();
    if input.starts_with('{') {
        return match reply.accept(spec, input, false, limit) {
            Ok(()) => reply.complete(spec, true, estimated_input, secret),
            Err(e) => failure(e),
        };
    }
    let mut done = false;
    for line in input.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty()
            || trimmed.starts_with(':')
            || trimmed.starts_with("event:")
            || trimmed.starts_with("id:")
        {
            continue;
        }
        let Some(data) = trimmed.strip_prefix("data:").map(str::trim) else {
            return failure(ModelError::Protocol);
        };
        if done && reply.usage.is_none() {
            return failure(ModelError::Protocol);
        }
        reply.invalid |= done;
        if data == "[DONE]" {
            done = true;
        } else if let Err(e) = reply.accept(spec, data, true, limit) {
            return failure(e);
        }
    }
    reply.complete(spec, done, estimated_input, secret)
}
