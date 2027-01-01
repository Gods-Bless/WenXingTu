//! DeepSeek text-only Chat Completions. No tools, search, automatic retries,
//! or provider fallback. Only the host may supply a credential.
#[cfg(all(test, feature = "desktop"))]
mod tests;
mod wire;

use crate::{MobileTransport, stream::failure};
use std::{collections::VecDeque, sync::Mutex, time::Instant};
use tokio_util::sync::CancellationToken;
use wxt_domain::AttemptId;
#[cfg(feature = "desktop")]
use wxt_engine::credentials::Credential;
use wxt_engine::provider::{
    Generation, ModelCapabilities, ModelError, ModelProvider, ModelRequest, Support,
};

// Local privacy and cost caps, deliberately smaller than the deployment limits.
const WINDOW: u64 = 32_768;
const MAX_OUTPUT: u64 = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeepSeekModel {
    Flash,
    Pro,
}

impl DeepSeekModel {
    pub fn id(self) -> &'static str {
        match self {
            Self::Flash => "deepseek-flash",
            Self::Pro => "deepseek-v4-pro",
        }
    }

    fn accepts(self, reported: &str) -> bool {
        let aliases: &[&str] = match self {
            Self::Flash => &["deepseek-v4-flash", "deepseek-v4.1-flash-1214"],
            Self::Pro => &["deepseek-v4-pro-0813"],
        };
        self.id().eq_ignore_ascii_case(reported)
            || aliases.iter().any(|a| a.eq_ignore_ascii_case(reported))
    }

    /// Peak, all cache misses, in millionths of CNY. This is a local estimate,
    /// not an amount confirmed by the service.
    pub fn estimate_cost(self, input: u64, output: u64) -> u64 {
        self.price(0, input, output)
    }

    // Peak CNY per million tokens, in hundredths. Round once per attempt.
    // https://api-docs.deepseek.com/zh-cn/quick_start/pricing/
    fn price(self, cached: u64, uncached: u64, output: u64) -> u64 {
        let (hit, miss, generated) = match self {
            Self::Flash => (4, 200, 800),
            Self::Pro => (30, 900, 2700),
        };
        let amount =
            u128::from(cached) * hit + u128::from(uncached) * miss + u128::from(output) * generated;
        u64::try_from(amount.div_ceil(100)).unwrap_or(u64::MAX)
    }
}

#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub struct DeepSeekDiagnostics {
    /// From provider entry to first received JSON chunk, excluding SSE heartbeats.
    pub first_chunk_ms: Option<u64>,
    pub elapsed_ms: u64,
    /// Only a validated UUID from this response. Never a prompt or raw event.
    pub request_id: Option<String>,
}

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

pub struct DeepSeek {
    route: Route,
    model: DeepSeekModel,
    #[cfg(feature = "desktop")]
    proxy: Option<String>,
    recent: Mutex<VecDeque<(AttemptId, DeepSeekDiagnostics)>>,
}

impl DeepSeek {
    #[cfg(feature = "desktop")]
    pub fn new(credential: Credential, model: DeepSeekModel) -> Self {
        Self {
            route: Route::Desktop(credential),
            model,
            proxy: None,
            recent: Mutex::default(),
        }
    }

    #[cfg(feature = "desktop")]
    pub fn with_proxy(mut self, proxy: Option<String>) -> Self {
        self.proxy = proxy;
        self
    }

    /// The app supplies only a one-shot transport channel. The credential
    /// must remain in that app's HTTPS client.
    pub fn mobile(transport: MobileTransport, model: DeepSeekModel) -> Self {
        Self {
            route: Route::App(transport),
            model,
            #[cfg(feature = "desktop")]
            proxy: None,
            recent: Mutex::default(),
        }
    }

    pub fn diagnostics(&self, attempt: &AttemptId) -> Option<DeepSeekDiagnostics> {
        self.recent
            .lock()
            .ok()?
            .iter()
            .rev()
            .find(|(id, _)| id == attempt)
            .map(|(_, d)| d.clone())
    }

    fn record(&self, attempt: AttemptId, diagnostics: DeepSeekDiagnostics) {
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
            recent.push_back((attempt, diagnostics));
        }
    }
}

impl ModelProvider for DeepSeek {
    fn first_chunk_ms(&self, attempt: &AttemptId) -> Option<u64> {
        self.diagnostics(attempt)?.first_chunk_ms
    }
    fn model_id(&self) -> Option<&str> {
        Some(self.model.id())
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
        // Reserve using encoded UTF-8 bytes, including envelope and escaping.
        // A remote token count would be a second disclosure.
        wire::encode(self.model, request).map_or(u64::MAX, |bytes| bytes.len() as u64)
    }

    fn max_cost_micros(&self, input: u64, output: u64) -> Option<u64> {
        Some(self.model.estimate_cost(input, output))
    }

    fn generate(&self, request: ModelRequest, cancel: CancellationToken) -> Generation<'_> {
        Box::pin(async move {
            let start = Instant::now();
            if cancel.is_cancelled() {
                return failure(ModelError::Cancelled);
            }
            let payload = match wire::encode(self.model, &request) {
                Ok(payload) => payload,
                Err(err) => return failure(err),
            };
            let secret = self.route.secret();
            let leaks = |s: &str| wire::leaks(s, secret);
            if leaks(&request.question)
                || leaks(&request.system)
                || request
                    .history
                    .iter()
                    .any(|pair| leaks(&pair.question) || leaks(&pair.answer))
            {
                return failure(ModelError::InvalidRequest);
            }
            let mut diagnostics = DeepSeekDiagnostics::default();
            let received = match &self.route {
                Route::App(channel) => channel.post(payload, cancel.clone()).await,
                #[cfg(feature = "desktop")]
                Route::Desktop(key) => {
                    if self.proxy.is_some() {
                        crate::transport::post_to(
                            crate::spec::DEEPSEEK_ENDPOINT,
                            crate::transport::AuthScheme::DeepSeekBearer,
                            payload,
                            Some(key),
                            self.proxy.as_deref(),
                            cancel.clone(),
                            start,
                            &mut diagnostics.first_chunk_ms,
                        )
                        .await
                    } else {
                        crate::transport::post(
                            payload,
                            key,
                            cancel.clone(),
                            start,
                            &mut diagnostics.first_chunk_ms,
                        )
                        .await
                    }
                }
            };
            let mut response = match received {
                Ok((bytes, interruption)) => {
                    let mut response = wire::decode(
                        self.model,
                        &bytes,
                        request.max_output_tokens,
                        secret,
                        &mut diagnostics.request_id,
                    );
                    if let Some(error) = interruption {
                        // Body cannot be used after a failed transfer. Keep only
                        // an independently verified report from a 200 response.
                        response.result = Err(error);
                    }
                    response
                }
                Err(error) => failure(error),
            };
            diagnostics.elapsed_ms = start.elapsed().as_millis() as u64;
            self.record(request.attempt_id, diagnostics);
            // Preserve usage if the last chunk happened to race cancellation.
            if cancel.is_cancelled() {
                response.result = Err(ModelError::Cancelled);
            }
            response
        })
    }
}
