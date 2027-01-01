//! Google Gemini native `streamGenerateContent?alt=sse` adapter.
//!
//! Sends the API key strictly in the `x-goog-api-key` HTTP header (never in URL
//! query parameters), maps roles to `user`/`model` with `systemInstruction`,
//! ignores `thought: true` reasoning parts, maps safety blocks to `Refused`,
//! and verifies `usageMetadata`.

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

pub struct Gemini {
    route: Route,
    spec: ProviderSpec,
    recent: Mutex<VecDeque<(AttemptId, Option<u64>)>>,
}

impl Gemini {
    #[cfg(feature = "desktop")]
    pub fn new(spec: ProviderSpec, credential: Credential) -> Result<Self, ModelError> {
        if spec.kind != ProviderKind::Gemini {
            return Err(ModelError::InvalidRequest);
        }
        Ok(Self {
            route: Route::Desktop(credential),
            spec,
            recent: Mutex::default(),
        })
    }

    pub fn mobile(spec: ProviderSpec, transport: MobileTransport) -> Result<Self, ModelError> {
        if spec.kind != ProviderKind::Gemini {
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

impl ModelProvider for Gemini {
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
        let billed_output = wire_max_output(&self.spec.model, output);
        match self.spec.pricing_mode {
            PricingMode::Estimated => self
                .spec
                .price_rate
                .map(|rate| rate.estimate_cost(input, billed_output)),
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
                        crate::transport::AuthScheme::Gemini,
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
struct Part<'a> {
    text: &'a str,
}

#[derive(Serialize)]
struct Content<'a> {
    role: &'static str,
    parts: [Part<'a>; 1],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ThinkingPolicy {
    /// Model does not use explicit `thinkingConfig` (e.g., `gemini-2.0-flash`).
    None,
    /// Flash models that support `thinkingBudget: 0` so all output tokens go
    /// to student-visible text.
    DisableBudget,
    /// Gemini 3.x Pro / `gemini-pro-latest` models with mandatory thinking
    /// controlled by `thinkingLevel: "low"`, plus output token headroom so
    /// hidden reasoning does not truncate student-visible text.
    LowLevel { headroom: u64 },
    /// Gemini 2.5 Pro models with mandatory thinking controlled by a bounded
    /// `thinkingBudget`, plus matching output token headroom.
    LowBudget { budget: u64, headroom: u64 },
}

fn thinking_policy(model: &str) -> ThinkingPolicy {
    let m = model.to_ascii_lowercase();
    if m.contains("pro") {
        if m.starts_with("gemini-3") || m == "gemini-pro-latest" {
            ThinkingPolicy::LowLevel { headroom: 2048 }
        } else if m.starts_with("gemini-2.5") {
            ThinkingPolicy::LowBudget {
                budget: 1024,
                headroom: 1024,
            }
        } else {
            ThinkingPolicy::None
        }
    } else if m.starts_with("gemini-2.5-flash")
        || m.starts_with("gemini-3")
        || m.starts_with("gemini-flash")
    {
        ThinkingPolicy::DisableBudget
    } else {
        ThinkingPolicy::None
    }
}

fn wire_max_output(model: &str, max_output_tokens: u64) -> u64 {
    match thinking_policy(model) {
        ThinkingPolicy::LowLevel { headroom } | ThinkingPolicy::LowBudget { headroom, .. } => {
            max_output_tokens.saturating_add(headroom).min(MAX_OUTPUT)
        }
        ThinkingPolicy::None | ThinkingPolicy::DisableBudget => max_output_tokens,
    }
}

pub(crate) fn encode(spec: &ProviderSpec, req: &ModelRequest) -> Result<Vec<u8>, ModelError> {
    if req.system.trim().is_empty()
        || req.question.trim().is_empty()
        || !(1..=MAX_OUTPUT).contains(&req.max_output_tokens)
    {
        return Err(ModelError::InvalidRequest);
    }
    let wire_max = wire_max_output(&spec.model, req.max_output_tokens);
    let content_len = req.history.iter().fold(
        req.system.len().saturating_add(req.question.len()),
        |len, pair| {
            len.saturating_add(pair.question.len())
                .saturating_add(pair.answer.len())
        },
    );
    if content_len as u64 > WINDOW - wire_max {
        return Err(ModelError::TooLarge);
    }
    let mut contents = Vec::with_capacity(req.history.len() * 2 + 1);
    for pair in &req.history {
        contents.push(Content {
            role: "user",
            parts: [Part {
                text: &pair.question,
            }],
        });
        contents.push(Content {
            role: "model",
            parts: [Part { text: &pair.answer }],
        });
    }
    contents.push(Content {
        role: "user",
        parts: [Part {
            text: &req.question,
        }],
    });
    let mut generation_config = serde_json::json!({
        "maxOutputTokens": wire_max,
        "temperature": 0.2,
    });
    match thinking_policy(&spec.model) {
        ThinkingPolicy::DisableBudget => {
            generation_config["thinkingConfig"] = serde_json::json!({
                "thinkingBudget": 0
            });
        }
        ThinkingPolicy::LowLevel { .. } => {
            generation_config["thinkingConfig"] = serde_json::json!({
                "thinkingLevel": "low"
            });
        }
        ThinkingPolicy::LowBudget { budget, .. } => {
            generation_config["thinkingConfig"] = serde_json::json!({
                "thinkingBudget": budget
            });
        }
        ThinkingPolicy::None => {}
    }
    let body = serde_json::json!({
        "systemInstruction": {
            "parts": [{"text": req.system}]
        },
        "contents": contents,
        "generationConfig": generation_config,
    });
    let bytes = serde_json::to_vec(&body).map_err(|_| ModelError::InvalidRequest)?;
    if bytes.len() as u64 > WINDOW - wire_max {
        return Err(ModelError::TooLarge);
    }
    Ok(bytes)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Chunk {
    #[serde(default)]
    candidates: Vec<Candidate>,
    prompt_feedback: Option<PromptFeedback>,
    usage_metadata: Option<UsageMetadata>,
    error: Option<GeminiError>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Candidate {
    index: Option<usize>,
    content: Option<CandidateContent>,
    finish_reason: Option<String>,
}

#[derive(Deserialize)]
struct CandidateContent {
    role: Option<String>,
    #[serde(default)]
    parts: Vec<ResponsePart>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ResponsePart {
    text: Option<String>,
    thought: Option<bool>,
    function_call: Option<IgnoredAny>,
    executable_code: Option<IgnoredAny>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PromptFeedback {
    block_reason: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UsageMetadata {
    prompt_token_count: Option<u64>,
    candidates_token_count: Option<u64>,
    thoughts_token_count: Option<u64>,
    cached_content_token_count: Option<u64>,
}

#[derive(Deserialize)]
struct GeminiError {
    code: Option<u16>,
    status: Option<String>,
}

fn map_error(err: &GeminiError) -> ModelError {
    match (err.code, err.status.as_deref()) {
        (Some(401 | 403), _) | (_, Some("UNAUTHENTICATED" | "PERMISSION_DENIED")) => {
            ModelError::Authentication
        }
        (Some(404), _) | (_, Some("NOT_FOUND")) => ModelError::ModelNotFound,
        (Some(429), _) | (_, Some("RESOURCE_EXHAUSTED")) => ModelError::RateLimited,
        (Some(500..=599), _) | (_, Some("UNAVAILABLE" | "INTERNAL")) => ModelError::Unavailable,
        (Some(400), _) | (_, Some("INVALID_ARGUMENT")) => ModelError::InvalidRequest,
        _ => ModelError::Failed,
    }
}

fn map_finish_reason(reason: &str) -> Result<(), ModelError> {
    match reason {
        "STOP" => Ok(()),
        "MAX_TOKENS" => Err(ModelError::Truncated),
        "SAFETY"
        | "RECITATION"
        | "BLOCKLIST"
        | "PROHIBITED_CONTENT"
        | "SPII"
        | "IMAGE_SAFETY"
        | "LANGUAGE" => Err(ModelError::Refused),
        _ => Err(ModelError::Protocol),
    }
}

#[derive(Default)]
struct State {
    text: String,
    finish: Option<Result<(), ModelError>>,
    refused: bool,
    invalid: bool,
    too_large: bool,
    api_error: Option<ModelError>,
    usage: Option<Usage>,
}

impl State {
    fn accept(&mut self, spec: &ProviderSpec, chunk: Chunk, limit: u64) -> Result<(), ModelError> {
        if let Some(err) = chunk.error {
            self.api_error = Some(map_error(&err));
            return Ok(());
        }
        if chunk
            .prompt_feedback
            .as_ref()
            .and_then(|f| f.block_reason.as_deref())
            .is_some()
        {
            self.refused = true;
            self.finish = Some(Err(ModelError::Refused));
        }
        if !chunk.candidates.is_empty() {
            if chunk.candidates.len() > 1 {
                self.invalid = true;
                return Ok(());
            }
            let cand = chunk.candidates.into_iter().next().expect("one candidate");
            if cand.index.unwrap_or(0) != 0 {
                self.invalid = true;
                return Ok(());
            }
            if let Some(content) = cand.content {
                if content
                    .role
                    .as_deref()
                    .is_some_and(|role| role != "model" && !role.is_empty())
                {
                    self.invalid = true;
                }
                for part in content.parts {
                    if part.function_call.is_some() || part.executable_code.is_some() {
                        self.invalid = true;
                    } else if part.thought == Some(true) {
                        // Never surface internal reasoning parts to students.
                    } else if let Some(t) = part.text {
                        self.too_large |= self.text.len().saturating_add(t.len()) > MAX_TEXT;
                        if !self.too_large {
                            self.text.push_str(&t);
                        }
                    }
                }
            }
            if let Some(reason) = cand.finish_reason.as_deref().filter(|r| !r.is_empty()) {
                self.finish = Some(map_finish_reason(reason));
            }
        }
        if let Some(meta) = chunk.usage_metadata
            && let Some(prompt) = meta.prompt_token_count
        {
            let cached = meta.cached_content_token_count.unwrap_or(0);
            let uncached = prompt.checked_sub(cached).ok_or(ModelError::Protocol)?;
            let candidates = meta.candidates_token_count.unwrap_or(0);
            let thoughts = meta.thoughts_token_count.unwrap_or(0);
            let output = candidates
                .checked_add(thoughts)
                .ok_or(ModelError::Protocol)?;
            let total = prompt.checked_add(output).ok_or(ModelError::Protocol)?;
            if prompt == 0 || candidates > limit.saturating_add(64) || total > 262_144 {
                return Err(ModelError::Protocol);
            }
            let cost_micros = match spec.pricing_mode {
                PricingMode::Estimated => spec
                    .price_rate
                    .map_or(0, |rate| rate.price(cached, uncached, output)),
                PricingMode::ProviderBilled | PricingMode::LocalFree => 0,
            };
            self.usage = Some(Usage {
                input_tokens: prompt,
                output_tokens: output,
                cost_micros,
            });
        }
        Ok(())
    }

    fn complete(self, secret: Option<&str>) -> ModelResponse {
        let result = if let Some(err) = self.api_error {
            Err(err)
        } else if self.invalid {
            Err(ModelError::Protocol)
        } else if self.refused {
            Err(ModelError::Refused)
        } else if self.finish.is_none() {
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
        ModelResponse {
            result,
            usage: self.usage,
        }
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
    let wire_limit = wire_max_output(&spec.model, limit);
    let input = raw.trim_start_matches('\u{feff}').trim();
    let mut state = State::default();
    if input.starts_with('{') {
        let Ok(chunk) = serde_json::from_str::<Chunk>(input) else {
            return failure(ModelError::Protocol);
        };
        return match state.accept(spec, chunk, wire_limit) {
            Ok(()) => state.complete(secret),
            Err(err) => failure(err),
        };
    }
    if input.starts_with('[') {
        let Ok(chunks) = serde_json::from_str::<Vec<Chunk>>(input) else {
            return failure(ModelError::Protocol);
        };
        for chunk in chunks {
            if let Err(err) = state.accept(spec, chunk, wire_limit) {
                return failure(err);
            }
        }
        return state.complete(secret);
    }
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
        if data == "[DONE]" {
            continue;
        }
        let Ok(chunk) = serde_json::from_str::<Chunk>(data) else {
            return failure(ModelError::Protocol);
        };
        if let Err(err) = state.accept(spec, chunk, wire_limit) {
            return failure(err);
        }
    }
    state.complete(secret)
}
