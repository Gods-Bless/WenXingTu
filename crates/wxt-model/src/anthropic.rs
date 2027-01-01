//! Anthropic Claude native Messages API adapter (`POST /v1/messages`).
//!
//! Handles top-level `system`, strictly alternating `user`/`assistant` turns,
//! streaming SSE events (`message_start`, `content_block_start`,
//! `content_block_delta`, `message_delta` with cumulative `output_tokens`,
//! `message_stop`, in-stream `error`), and whole-JSON responses.

use crate::{
    MobileTransport,
    leak::{contains_thinking_tags, leaks},
    spec::{ProviderKind, ProviderSpec},
    stream::failure,
};
use serde::{Deserialize, Serialize};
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
    Desktop(Credential),
    App(MobileTransport),
}

impl Route {
    fn secret(&self) -> Option<&str> {
        match self {
            #[cfg(feature = "desktop")]
            Self::Desktop(key) => Some(key.expose_secret()),
            Self::App(_) => None,
        }
    }
}

pub struct Anthropic {
    route: Route,
    spec: ProviderSpec,
    recent: Mutex<VecDeque<(AttemptId, Option<u64>)>>,
}

impl Anthropic {
    #[cfg(feature = "desktop")]
    pub fn new(spec: ProviderSpec, credential: Credential) -> Result<Self, ModelError> {
        if spec.kind != ProviderKind::Anthropic {
            return Err(ModelError::InvalidRequest);
        }
        Ok(Self {
            route: Route::Desktop(credential),
            spec,
            recent: Mutex::default(),
        })
    }

    pub fn mobile(spec: ProviderSpec, transport: MobileTransport) -> Result<Self, ModelError> {
        if spec.kind != ProviderKind::Anthropic {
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

impl ModelProvider for Anthropic {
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
            usage: Support::Verified,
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
                    crate::transport::post_to(
                        &self.spec.endpoint,
                        crate::transport::AuthScheme::Anthropic,
                        payload,
                        Some(key),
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
                    let mut response = decode(&self.spec, &bytes, request.max_output_tokens, secret);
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
    // Anthropic requires strictly alternating user / assistant messages, starting with user.
    let mut messages = Vec::with_capacity(req.history.len() * 2 + 1);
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
    let body = serde_json::json!({
        "model": spec.model,
        "max_tokens": req.max_output_tokens,
        "temperature": 0.2,
        "stream": true,
        "system": req.system,
        "messages": messages,
    });
    let bytes = serde_json::to_vec(&body).map_err(|_| ModelError::InvalidRequest)?;
    if bytes.len() as u64 > WINDOW - req.max_output_tokens {
        return Err(ModelError::TooLarge);
    }
    Ok(bytes)
}

#[derive(Deserialize)]
struct StreamEvent {
    #[serde(rename = "type")]
    kind: String,
    message: Option<MessageBody>,
    content_block: Option<ContentBlock>,
    delta: Option<Delta>,
    usage: Option<AnthropicUsage>,
    error: Option<AnthropicError>,
}

#[derive(Deserialize)]
struct WholeMessage {
    #[serde(rename = "type")]
    kind: String,
    role: Option<String>,
    #[serde(default)]
    content: Vec<ContentBlock>,
    stop_reason: Option<String>,
    usage: Option<AnthropicUsage>,
    error: Option<AnthropicError>,
}

#[derive(Deserialize)]
struct MessageBody {
    role: String,
    usage: Option<AnthropicUsage>,
}

#[derive(Deserialize)]
struct ContentBlock {
    #[serde(rename = "type")]
    kind: String,
    text: Option<String>,
}

#[derive(Deserialize)]
struct Delta {
    #[serde(rename = "type")]
    kind: Option<String>,
    text: Option<String>,
    stop_reason: Option<String>,
}

#[derive(Deserialize, Default)]
struct AnthropicUsage {
    input_tokens: Option<u64>,
    output_tokens: Option<u64>,
    cache_read_input_tokens: Option<u64>,
    cache_creation_input_tokens: Option<u64>,
}

#[derive(Deserialize)]
struct AnthropicError {
    #[serde(rename = "type")]
    kind: Option<String>,
}

fn map_api_error(err: Option<&AnthropicError>) -> ModelError {
    match err.and_then(|e| e.kind.as_deref()) {
        Some("authentication_error" | "permission_error") => ModelError::Authentication,
        Some("rate_limit_error") => ModelError::RateLimited,
        Some("overloaded_error" | "api_error") => ModelError::Unavailable,
        Some("invalid_request_error" | "request_too_large") => ModelError::InvalidRequest,
        _ => ModelError::Failed,
    }
}

fn map_stop_reason(reason: &str) -> Result<(), ModelError> {
    match reason {
        "end_turn" | "stop_sequence" => Ok(()),
        "max_tokens" => Err(ModelError::Truncated),
        "refusal" => Err(ModelError::Refused),
        _ => Err(ModelError::Protocol),
    }
}

#[derive(Default)]
struct State {
    started: bool,
    done: bool,
    text: String,
    finish: Option<Result<(), ModelError>>,
    stream_error: Option<ModelError>,
    invalid: bool,
    too_large: bool,
    input_uncached: Option<u64>,
    input_cached: u64,
    input_cache_create: u64,
    output_tokens: Option<u64>,
}

impl State {
    fn record_usage(&mut self, u: &AnthropicUsage, limit: u64) -> Result<(), ModelError> {
        if let Some(input) = u.input_tokens {
            self.input_uncached = Some(input);
        }
        if let Some(read) = u.cache_read_input_tokens {
            self.input_cached = read;
        }
        if let Some(created) = u.cache_creation_input_tokens {
            self.input_cache_create = created;
        }
        if let Some(out) = u.output_tokens {
            // message_delta.usage.output_tokens is cumulative across the whole message.
            if self.output_tokens.is_some_and(|prev| out < prev)
                || out > limit.saturating_add(64)
            {
                return Err(ModelError::Protocol);
            }
            self.output_tokens = Some(out);
        }
        Ok(())
    }

    fn build_usage(&self, spec: &ProviderSpec) -> Option<Usage> {
        let base_in = self.input_uncached?;
        let output = self.output_tokens?;
        let uncached = base_in.checked_add(self.input_cache_create)?;
        let input_tokens = uncached.checked_add(self.input_cached)?;
        if input_tokens == 0 || input_tokens.checked_add(output)? > 262_144 {
            return None;
        }
        let cost_micros = match spec.pricing_mode {
            PricingMode::Estimated => spec
                .price_rate
                .map_or(0, |rate| rate.price(self.input_cached, uncached, output)),
            PricingMode::ProviderBilled | PricingMode::LocalFree => 0,
        };
        Some(Usage {
            input_tokens,
            output_tokens: output,
            cost_micros,
        })
    }

    fn apply_event(&mut self, data: &str, limit: u64) -> Result<(), ModelError> {
        let event: StreamEvent = serde_json::from_str(data).map_err(|_| ModelError::Protocol)?;
        match event.kind.as_str() {
            "ping" | "content_block_stop" => {}
            "message_start" => {
                if self.started {
                    return Err(ModelError::Protocol);
                }
                let msg = event.message.ok_or(ModelError::Protocol)?;
                if msg.role != "assistant" {
                    return Err(ModelError::Protocol);
                }
                if let Some(u) = msg.usage.as_ref() {
                    self.record_usage(u, limit)?;
                }
                self.started = true;
            }
            "content_block_start" => {
                if !self.started || self.done {
                    return Err(ModelError::Protocol);
                }
                let block = event.content_block.ok_or(ModelError::Protocol)?;
                if block.kind != "text" {
                    self.invalid = true;
                    return Ok(());
                }
                if let Some(s) = block.text {
                    self.push_text(&s);
                }
            }
            "content_block_delta" => {
                if !self.started || self.done {
                    return Err(ModelError::Protocol);
                }
                let delta = event.delta.ok_or(ModelError::Protocol)?;
                if delta.kind.as_deref() != Some("text_delta") {
                    self.invalid = true;
                    return Ok(());
                }
                if let Some(s) = delta.text {
                    self.push_text(&s);
                }
            }
            "message_delta" => {
                if !self.started || self.done {
                    return Err(ModelError::Protocol);
                }
                if let Some(delta) = event.delta
                    && let Some(reason) = delta.stop_reason.as_deref()
                {
                    self.finish = Some(map_stop_reason(reason));
                }
                if let Some(u) = event.usage.as_ref() {
                    self.record_usage(u, limit)?;
                }
            }
            "message_stop" => {
                if !self.started {
                    return Err(ModelError::Protocol);
                }
                self.done = true;
            }
            "error" => {
                self.stream_error = Some(map_api_error(event.error.as_ref()));
            }
            _ => {
                self.invalid = true;
            }
        }
        Ok(())
    }

    fn push_text(&mut self, s: &str) {
        self.too_large |= self.text.len().saturating_add(s.len()) > MAX_TEXT;
        if !self.too_large {
            self.text.push_str(s);
        }
    }

    fn complete(self, spec: &ProviderSpec, secret: Option<&str>) -> ModelResponse {
        let usage = self.build_usage(spec);
        let result = if let Some(err) = self.stream_error {
            Err(err)
        } else if self.invalid {
            Err(ModelError::Protocol)
        } else if !self.done || self.finish.is_none() {
            Err(ModelError::Interrupted)
        } else if leaks(&self.text, secret) || contains_thinking_tags(&self.text) {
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
        ModelResponse { result, usage }
    }
}

pub(crate) fn decode(
    spec: &ProviderSpec,
    bytes: &[u8],
    limit: u64,
    secret: Option<&str>,
) -> ModelResponse {
    if bytes.len() > MAX_WIRE {
        return failure(ModelError::TooLarge);
    }
    let Ok(raw) = std::str::from_utf8(bytes) else {
        return failure(ModelError::Protocol);
    };
    let input = raw.trim_start_matches('\u{feff}').trim();
    if input.starts_with('{') {
        let Ok(msg) = serde_json::from_str::<WholeMessage>(input) else {
            return failure(ModelError::Protocol);
        };
        if msg.kind == "error" {
            return failure(map_api_error(msg.error.as_ref()));
        }
        if msg.kind != "message" || msg.role.as_deref() != Some("assistant") {
            return failure(ModelError::Protocol);
        }
        let mut state = State {
            started: true,
            done: true,
            ..Default::default()
        };
        for block in msg.content {
            if block.kind != "text" {
                state.invalid = true;
            } else if let Some(t) = block.text {
                state.push_text(&t);
            }
        }
        state.finish = msg.stop_reason.as_deref().map(map_stop_reason);
        if let Some(u) = msg.usage.as_ref()
            && state.record_usage(u, limit).is_err()
        {
            return failure(ModelError::Protocol);
        }
        return state.complete(spec, secret);
    }

    let mut state = State::default();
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
        if state.done {
            state.invalid = true;
            continue;
        }
        if let Err(err) = state.apply_event(data, limit) {
            return failure(err);
        }
    }
    state.complete(spec, secret)
}
