//! 接口只允许执行一次已获授权的调用。重试、选模型和展示均由引擎裁决。

use std::{future::Future, pin::Pin};

use tokio_util::sync::CancellationToken;
use wxt_domain::{AttemptId, Usage};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Support {
    Verified,
    Unsupported,
    #[default]
    Unknown,
}

/// 模型部署对应的实际能力。未验证的能力不能默认启用。
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ModelCapabilities {
    pub text: Support,
    pub streaming: Support,
    pub system: Support,
    pub structured: Support,
    pub usage: Support,
    pub context_window: u64,
    pub max_output_tokens: u64,
}

/// 此处的上文只包括经引擎筛选、已确认展示的问答。
#[derive(Clone, Eq, PartialEq)]
pub struct Exchange {
    pub question: String,
    pub answer: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Purpose {
    Explain,
    Opinion,
}

// 含私人文本的对象刻意不实现 Debug 或序列化。
#[derive(Clone)]
pub struct ModelRequest {
    pub attempt_id: AttemptId,
    pub purpose: Purpose,
    pub system: String,
    pub history: Vec<Exchange>,
    pub question: String,
    pub max_output_tokens: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ModelError {
    Authentication,
    InsufficientBalance,
    RateLimited,
    Unavailable,
    Network,
    Timeout,
    Cancelled,
    Truncated,
    Interrupted,
    Refused,
    Failed,
    InvalidRequest,
    ModelNotFound,
    Protocol,
    TooLarge,
}

/// 错误不携带半段文本或服务商响应。即使正文失效，仍可核对本次用量。
pub struct ModelResponse {
    pub result: Result<String, ModelError>,
    /// 只有完整、可信的用量报告才为 Some。None 不能当成零消耗。
    pub usage: Option<Usage>,
}

pub type Generation<'a> = Pin<Box<dyn Future<Output = ModelResponse> + Send + 'a>>;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum PricingMode {
    /// Local reference price table estimates cost_micros in CNY millionths.
    #[default]
    Estimated,
    /// Provider bills externally; no built-in unit price. Capped by requests & tokens.
    ProviderBilled,
    /// Local loopback model with zero API cost. Capped by requests & tokens.
    LocalFree,
}

/// Capabilities and token estimates must be bounded, pure local operations.
/// Generation must yield, honor cancellation, and never log request contents.
pub trait ModelProvider: Send + Sync {
    /// Optional local telemetry, never a grant to show text.
    fn first_chunk_ms(&self, _attempt: &AttemptId) -> Option<u64> {
        None
    }
    /// Active providers (cloud or local loopback) must identify their deployment
    /// to the consent gate. Offline replay/mock providers return None.
    fn model_id(&self) -> Option<&str> {
        None
    }

    /// How this deployment accounts for cost. Defaults to Estimated so legacy
    /// providers without an explicit price still fail closed at admission.
    fn pricing_mode(&self) -> PricingMode {
        PricingMode::Estimated
    }

    /// Estimated upper bound in millionths of the account currency.
    fn max_cost_micros(&self, _input: u64, _output: u64) -> Option<u64> {
        None
    }

    fn capabilities(&self) -> ModelCapabilities;

    /// 对当前部署已组装的请求做本地估算（不含预留输出），不触发网络访问。
    fn estimate_tokens(&self, request: &ModelRequest) -> u64;

    /// 适配器内部聚合并验证流，禁止透明重发、切换服务商或自行展示原始流。
    fn generate(&self, request: ModelRequest, cancel: CancellationToken) -> Generation<'_>;
}
