//! 模型适配器。仅接收获准的一次请求，支持 DeepSeek、OpenAI 及兼容协议、
//! Anthropic Claude、Google Gemini 与仅限本机回环地址的本地模型。回放和模拟实现完全离线。

mod anthropic;
mod deepseek;
mod gemini;
mod leak;
mod mobile;
mod openai;
pub mod pricing;
#[cfg(test)]
mod providers_tests;
pub mod spec;
#[cfg(feature = "desktop")]
mod transport;

pub use anthropic::Anthropic;
pub use deepseek::{DeepSeek, DeepSeekDiagnostics, DeepSeekModel};
pub use gemini::Gemini;
pub use mobile::MobileTransport;
pub use openai::OpenAiCompatible;
pub use pricing::PriceRate;
pub use spec::{
    ANTHROPIC_ENDPOINT, DEEPSEEK_ENDPOINT, GEMINI_BASE, LMSTUDIO_DEFAULT_BASE, OLLAMA_DEFAULT_BASE,
    OPENAI_ENDPOINT, ProviderKind, ProviderSpec, SpecError,
};

mod stream;

use std::{
    collections::VecDeque,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;
use wxt_domain::Usage;
#[cfg(feature = "desktop")]
use wxt_engine::credentials::Credential;
use wxt_engine::provider::{
    Generation, ModelCapabilities, ModelError, ModelProvider, ModelRequest, ModelResponse, Support,
};

use stream::{Frame, aggregate, failure};

/// Build a desktop model provider from a validated specification and optional credential.
#[cfg(feature = "desktop")]
pub fn build_provider(
    spec: ProviderSpec,
    credential: Option<Credential>,
) -> Result<Arc<dyn ModelProvider>, ModelError> {
    match spec.kind {
        ProviderKind::DeepSeek => {
            let model = spec.deepseek_model().ok_or(ModelError::InvalidRequest)?;
            let key = credential.ok_or(ModelError::Authentication)?;
            Ok(Arc::new(DeepSeek::new(key, model).with_proxy(spec.proxy)))
        }
        ProviderKind::OpenAi | ProviderKind::OpenAiCompatible | ProviderKind::Local => {
            Ok(Arc::new(OpenAiCompatible::new(spec, credential)?))
        }
        ProviderKind::Anthropic => {
            let key = credential.ok_or(ModelError::Authentication)?;
            Ok(Arc::new(Anthropic::new(spec, key)?))
        }
        ProviderKind::Gemini => {
            let key = credential.ok_or(ModelError::Authentication)?;
            Ok(Arc::new(Gemini::new(spec, key)?))
        }
    }
}

/// Build an in-process mobile model provider. Credentials stay strictly in the mobile host.
pub fn build_mobile_provider(
    spec: ProviderSpec,
    transport: MobileTransport,
) -> Result<Arc<dyn ModelProvider>, ModelError> {
    match spec.kind {
        ProviderKind::DeepSeek => {
            let model = spec.deepseek_model().ok_or(ModelError::InvalidRequest)?;
            Ok(Arc::new(DeepSeek::mobile(transport, model)))
        }
        ProviderKind::OpenAi | ProviderKind::OpenAiCompatible | ProviderKind::Local => {
            Ok(Arc::new(OpenAiCompatible::mobile(spec, transport)?))
        }
        ProviderKind::Anthropic => Ok(Arc::new(Anthropic::mobile(spec, transport)?)),
        ProviderKind::Gemini => Ok(Arc::new(Gemini::mobile(spec, transport)?)),
    }
}

/// 只代表合成协议，不代表任何实际模型部署。
pub fn offline_capabilities() -> ModelCapabilities {
    ModelCapabilities {
        text: Support::Verified,
        streaming: Support::Verified,
        system: Support::Verified,
        structured: Support::Unsupported,
        usage: Support::Verified,
        context_window: 8192,
        max_output_tokens: 2048,
    }
}

// 合成模型的可重复计量规则：每个 Unicode 标量算 1，消息封装算 4，结尾算 2。
// M1 的真实适配器按实际协议及模型重新计数。
fn estimate(req: &ModelRequest) -> u64 {
    let count = |s: &str| s.chars().count() as u64 + 4;
    let current = 2 + count(&req.system) + count(&req.question);
    req.history.iter().fold(current, |n, previous| {
        n + count(&previous.question) + count(&previous.answer)
    })
}

fn validate(req: &ModelRequest, caps: ModelCapabilities) -> Result<(), ModelError> {
    if req.system.trim().is_empty()
        || req.question.trim().is_empty()
        || req.max_output_tokens == 0
        || caps.text != Support::Verified
        || caps.system != Support::Verified
        || req.max_output_tokens > caps.max_output_tokens
        || estimate(req).saturating_add(req.max_output_tokens) > caps.context_window
    {
        return Err(ModelError::InvalidRequest);
    }
    Ok(())
}

/// 固定响应可以重复播放。它的输入只能是测试夹具，不能指向外部服务。
pub struct ReplayModel {
    frames: Vec<Frame>,
}

impl ReplayModel {
    /// 超过限制或无法解码的夹具仅报告错误类型，避免把原始内容带入诊断。
    pub fn from_json(json: &str) -> Result<Self, ModelError> {
        if json.len() > 256 * 1024 {
            return Err(ModelError::TooLarge);
        }
        let frames = serde_json::from_str(json).map_err(|_| ModelError::Protocol)?;
        Ok(Self { frames })
    }
}

impl ModelProvider for ReplayModel {
    fn capabilities(&self) -> ModelCapabilities {
        offline_capabilities()
    }

    fn estimate_tokens(&self, request: &ModelRequest) -> u64 {
        estimate(request)
    }

    fn generate(&self, request: ModelRequest, cancel: CancellationToken) -> Generation<'_> {
        Box::pin(async move {
            if cancel.is_cancelled() {
                return failure(ModelError::Cancelled);
            }
            if let Err(error) = validate(&request, self.capabilities()) {
                return failure(error);
            }
            aggregate(&self.frames, request.max_output_tokens)
        })
    }
}

/// 单次可控暂停点。notify_one 保留一次信号，无需靠 sleep 猜测调度顺序。
#[derive(Default)]
pub struct Gate {
    entered: Notify,
    resume: Notify,
}

impl Gate {
    pub async fn started(&self) {
        self.entered.notified().await;
    }

    pub fn release(&self) {
        self.resume.notify_one();
    }
}

enum Outcome {
    Frames(Vec<Frame>),
    Failure(ModelResponse),
}

/// 一次尝试对应一个剧本。即使剧本设置为忽略取消，也不应获得展示权限。
pub struct Scenario {
    outcome: Outcome,
    delay: Duration,
    gate: Option<Arc<Gate>>,
    ignore_cancel: bool,
}

impl Scenario {
    fn new(outcome: Outcome) -> Self {
        Self {
            outcome,
            delay: Duration::ZERO,
            gate: None,
            ignore_cancel: false,
        }
    }

    pub fn answer(text: impl Into<String>, usage: Usage) -> Self {
        Self::new(Outcome::Frames(vec![
            Frame::Start,
            Frame::Text { value: text.into() },
            Frame::final_usage(usage),
            Frame::Complete,
        ]))
    }

    pub fn without_usage(text: impl Into<String>) -> Self {
        Self::new(Outcome::Frames(vec![
            Frame::Start,
            Frame::Text { value: text.into() },
            Frame::Complete,
        ]))
    }

    pub fn failure(error: ModelError, usage: Option<Usage>) -> Self {
        Self::new(Outcome::Failure(ModelResponse {
            result: Err(error),
            usage,
        }))
    }

    pub fn with_delay(mut self, duration: Duration) -> Self {
        self.delay = duration;
        self
    }

    pub fn ignore_cancel(mut self) -> Self {
        self.ignore_cancel = true;
        self
    }

    pub fn pause(mut self) -> (Self, Arc<Gate>) {
        let gate = Arc::new(Gate::default());
        self.gate = Some(gate.clone());
        (self, gate)
    }

    async fn run(self, max_output_tokens: u64) -> ModelResponse {
        if let Some(gate) = self.gate {
            gate.entered.notify_one();
            gate.resume.notified().await;
        }
        if !self.delay.is_zero() {
            tokio::time::sleep(self.delay).await;
        }
        match self.outcome {
            Outcome::Frames(frames) => aggregate(&frames, max_output_tokens),
            Outcome::Failure(response) => response,
        }
    }
}

/// 出队后不持有锁。只记录调用次数，不缓存输入或自动重放已消耗的剧本。
pub struct MockModel {
    scripts: Mutex<VecDeque<Scenario>>,
    calls: AtomicUsize,
    capabilities: ModelCapabilities,
}

impl MockModel {
    pub fn new(scripts: impl IntoIterator<Item = Scenario>) -> Self {
        Self {
            scripts: Mutex::new(scripts.into_iter().collect()),
            calls: AtomicUsize::new(0),
            capabilities: offline_capabilities(),
        }
    }

    pub fn with_capabilities(mut self, caps: ModelCapabilities) -> Self {
        self.capabilities = caps;
        self
    }

    pub fn call_count(&self) -> usize {
        self.calls.load(Ordering::Relaxed)
    }
}

impl ModelProvider for MockModel {
    fn capabilities(&self) -> ModelCapabilities {
        self.capabilities
    }

    fn estimate_tokens(&self, request: &ModelRequest) -> u64 {
        estimate(request)
    }

    fn generate(&self, request: ModelRequest, cancel: CancellationToken) -> Generation<'_> {
        Box::pin(async move {
            if cancel.is_cancelled() {
                return failure(ModelError::Cancelled);
            }
            if let Err(error) = validate(&request, self.capabilities()) {
                return failure(error);
            }
            let script = match self.scripts.lock() {
                Ok(mut queue) => queue.pop_front(),
                Err(_) => return failure(ModelError::Failed),
            };
            let Some(script) = script else {
                return failure(ModelError::Failed);
            };
            self.calls.fetch_add(1, Ordering::Relaxed);
            let ignore = script.ignore_cancel;
            tokio::select! {
                biased;
                _ = cancel.cancelled(), if !ignore => failure(ModelError::Cancelled),
                completed = script.run(request.max_output_tokens) => completed,
            }
        })
    }
}
