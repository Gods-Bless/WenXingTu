//! Validated provider specifications, endpoint normalization, and loopback guards.
//!
//! No external URL parser crate is needed. Ambiguous syntax (userinfo `@`,
//! query strings, fragments, backslashes, control characters, path traversal)
//! is rejected unconditionally so endpoints are unambiguous and auditable.

use crate::{
    DeepSeekModel,
    pricing::{self, PriceRate},
};
use std::net::{Ipv4Addr, Ipv6Addr};
use wxt_engine::provider::PricingMode;

pub const DEEPSEEK_ENDPOINT: &str = "https://api.deepseek.com/chat/completions";
pub const OPENAI_ENDPOINT: &str = "https://api.openai.com/v1/chat/completions";
pub const ANTHROPIC_ENDPOINT: &str = "https://api.anthropic.com/v1/messages";
pub const GEMINI_BASE: &str = "https://generativelanguage.googleapis.com";
pub const OLLAMA_DEFAULT_BASE: &str = "http://127.0.0.1:11434/v1";
pub const LMSTUDIO_DEFAULT_BASE: &str = "http://127.0.0.1:1234/v1";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProviderKind {
    DeepSeek,
    OpenAi,
    Anthropic,
    Gemini,
    OpenAiCompatible,
    Local,
}

impl ProviderKind {
    pub fn parse(name: &str) -> Option<Self> {
        match name.to_ascii_lowercase().as_str() {
            "deepseek" => Some(Self::DeepSeek),
            "openai" => Some(Self::OpenAi),
            "anthropic" | "claude" => Some(Self::Anthropic),
            "gemini" | "google" => Some(Self::Gemini),
            "openai-compat" | "openai-compatible" | "custom" => Some(Self::OpenAiCompatible),
            "local" | "ollama" | "lmstudio" | "local-model" => Some(Self::Local),
            _ => None,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::DeepSeek => "deepseek",
            Self::OpenAi => "openai",
            Self::Anthropic => "anthropic",
            Self::Gemini => "gemini",
            Self::OpenAiCompatible => "openai-compat",
            Self::Local => "local",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::DeepSeek => "DeepSeek",
            Self::OpenAi => "OpenAI",
            Self::Anthropic => "Anthropic Claude",
            Self::Gemini => "Google Gemini",
            Self::OpenAiCompatible => "OpenAI 兼容服务",
            Self::Local => "本机模型",
        }
    }

    /// Stable non-secret ledger & keychain account identifier.
    pub fn account(self) -> &'static str {
        self.id()
    }

    pub fn is_local(self) -> bool {
        matches!(self, Self::Local)
    }

    pub fn requires_key(self) -> bool {
        !self.is_local()
    }

    pub fn default_model(self) -> Option<&'static str> {
        match self {
            Self::DeepSeek => Some(DeepSeekModel::Flash.id()),
            Self::OpenAi => Some("gpt-4.1-mini"),
            Self::Anthropic => Some("claude-haiku-4-5"),
            Self::Gemini => Some("gemini-3.5-flash"),
            Self::OpenAiCompatible | Self::Local => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SpecError {
    InvalidModel,
    InvalidBaseUrl,
    BaseUrlRequired,
    BaseUrlNotAllowed,
    NonLoopbackLocalUrl,
    InsecureRemoteUrl,
    InvalidProxyUrl,
}

impl SpecError {
    pub fn message(self) -> &'static str {
        match self {
            Self::InvalidModel => "模型名称无效。请确认已填写有效的模型标识。",
            Self::InvalidBaseUrl => "接口地址无效。请使用标准 URL，勿包含查询参数、用户名或特殊字符。",
            Self::BaseUrlRequired => "OpenAI 兼容服务必须通过 --base-url 指定 HTTPS 接口地址。",
            Self::BaseUrlNotAllowed => "官方直连服务使用固定官方端点；如需自定义地址，请改用 openai-compat。",
            Self::NonLoopbackLocalUrl => {
                "本机模型仅允许连接本机回环地址（127.0.0.1、localhost 或 [::1]），禁止连接外部主机。"
            }
            Self::InsecureRemoteUrl => "远程模型接口必须使用 https:// 地址。",
            Self::InvalidProxyUrl => {
                "代理地址仅支持本机回环端口（如 http://127.0.0.1:7890 或 socks5h://127.0.0.1:7890），不含路径或账号密码。"
            }
        }
    }
}

/// Validated, immutable description of one active model deployment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderSpec {
    pub kind: ProviderKind,
    pub model: String,
    pub endpoint: String,
    pub host: String,
    pub base_url: Option<String>,
    pub proxy: Option<String>,
    pub price_rate: Option<PriceRate>,
    pub pricing_mode: PricingMode,
}

impl ProviderSpec {
    pub fn deepseek(model: DeepSeekModel) -> Self {
        let id = model.id().to_owned();
        let rate = pricing::lookup(ProviderKind::DeepSeek, "api.deepseek.com", &id);
        Self {
            kind: ProviderKind::DeepSeek,
            model: id,
            endpoint: DEEPSEEK_ENDPOINT.into(),
            host: "api.deepseek.com".into(),
            base_url: None,
            proxy: None,
            price_rate: rate,
            pricing_mode: PricingMode::Estimated,
        }
    }

    pub fn with_proxy(mut self, proxy: Option<&str>) -> Result<Self, SpecError> {
        match proxy.map(str::trim).filter(|s| !s.is_empty()) {
            None => {
                self.proxy = None;
                Ok(self)
            }
            Some(raw) => {
                if self.kind.is_local() {
                    return Err(SpecError::InvalidProxyUrl);
                }
                self.proxy = Some(validate_loopback_proxy(raw)?);
                Ok(self)
            }
        }
    }

    pub fn build(
        kind: ProviderKind,
        model: Option<&str>,
        base_url: Option<&str>,
    ) -> Result<Self, SpecError> {
        let base_url = base_url.map(str::trim).filter(|s| !s.is_empty());
        match kind {
            ProviderKind::DeepSeek => {
                if base_url.is_some() {
                    return Err(SpecError::BaseUrlNotAllowed);
                }
                let chosen = match model.unwrap_or("flash") {
                    "flash" | "deepseek-flash" => DeepSeekModel::Flash,
                    "pro" | "deepseek-v4-pro" => DeepSeekModel::Pro,
                    _ => return Err(SpecError::InvalidModel),
                };
                Ok(Self::deepseek(chosen))
            }
            ProviderKind::OpenAi => {
                if base_url.is_some() {
                    return Err(SpecError::BaseUrlNotAllowed);
                }
                let model = validate_model_id(
                    model.or_else(|| kind.default_model()).ok_or(SpecError::InvalidModel)?,
                    false,
                )?;
                let rate = pricing::lookup(kind, "api.openai.com", &model);
                Ok(Self {
                    kind,
                    model,
                    endpoint: OPENAI_ENDPOINT.into(),
                    host: "api.openai.com".into(),
                    base_url: None,
                    proxy: None,
                    pricing_mode: if rate.is_some() {
                        PricingMode::Estimated
                    } else {
                        PricingMode::ProviderBilled
                    },
                    price_rate: rate,
                })
            }
            ProviderKind::Anthropic => {
                if base_url.is_some() {
                    return Err(SpecError::BaseUrlNotAllowed);
                }
                let model = validate_model_id(
                    model.or_else(|| kind.default_model()).ok_or(SpecError::InvalidModel)?,
                    false,
                )?;
                let rate = pricing::lookup(kind, "api.anthropic.com", &model);
                Ok(Self {
                    kind,
                    model,
                    endpoint: ANTHROPIC_ENDPOINT.into(),
                    host: "api.anthropic.com".into(),
                    base_url: None,
                    proxy: None,
                    pricing_mode: if rate.is_some() {
                        PricingMode::Estimated
                    } else {
                        PricingMode::ProviderBilled
                    },
                    price_rate: rate,
                })
            }
            ProviderKind::Gemini => {
                if base_url.is_some() {
                    return Err(SpecError::BaseUrlNotAllowed);
                }
                let model = validate_model_id(
                    model.or_else(|| kind.default_model()).ok_or(SpecError::InvalidModel)?,
                    true,
                )?;
                let rate = pricing::lookup(kind, "generativelanguage.googleapis.com", &model);
                let endpoint = format!(
                    "{GEMINI_BASE}/v1beta/models/{model}:streamGenerateContent?alt=sse"
                );
                Ok(Self {
                    kind,
                    model,
                    endpoint,
                    host: "generativelanguage.googleapis.com".into(),
                    base_url: None,
                    proxy: None,
                    pricing_mode: if rate.is_some() {
                        PricingMode::Estimated
                    } else {
                        PricingMode::ProviderBilled
                    },
                    price_rate: rate,
                })
            }
            ProviderKind::OpenAiCompatible => {
                let raw_base = base_url.ok_or(SpecError::BaseUrlRequired)?;
                let model = validate_model_id(model.ok_or(SpecError::InvalidModel)?, false)?;
                let (endpoint, host, canonical_base) =
                    normalize_openai_endpoint(raw_base, false)?;
                let rate = pricing::lookup(kind, &host, &model);
                Ok(Self {
                    kind,
                    model,
                    endpoint,
                    host,
                    base_url: Some(canonical_base),
                    proxy: None,
                    pricing_mode: if rate.is_some() {
                        PricingMode::Estimated
                    } else {
                        PricingMode::ProviderBilled
                    },
                    price_rate: rate,
                })
            }
            ProviderKind::Local => {
                let raw_base = base_url.unwrap_or(OLLAMA_DEFAULT_BASE);
                let model = validate_model_id(model.ok_or(SpecError::InvalidModel)?, false)?;
                let (endpoint, host, canonical_base) = normalize_openai_endpoint(raw_base, true)?;
                Ok(Self {
                    kind,
                    model,
                    endpoint,
                    host,
                    base_url: Some(canonical_base),
                    proxy: None,
                    price_rate: None,
                    pricing_mode: PricingMode::LocalFree,
                })
            }
        }
    }

    /// Build a sibling spec on the same provider & endpoint with a new model ID.
    pub fn with_model(&self, model: &str) -> Result<Self, SpecError> {
        let mut next = Self::build(self.kind, Some(model), self.base_url.as_deref())?;
        next.proxy = self.proxy.clone();
        Ok(next)
    }

    pub fn deepseek_model(&self) -> Option<DeepSeekModel> {
        if self.kind != ProviderKind::DeepSeek {
            return None;
        }
        match self.model.as_str() {
            "deepseek-flash" => Some(DeepSeekModel::Flash),
            "deepseek-v4-pro" => Some(DeepSeekModel::Pro),
            _ => None,
        }
    }
}

pub fn validate_model_id(raw: &str, path_segment_only: bool) -> Result<String, SpecError> {
    let model = raw.trim();
    if model.is_empty()
        || model.len() > 128
        || model.contains("..")
        || model.starts_with('/')
        || model.ends_with('/')
    {
        return Err(SpecError::InvalidModel);
    }
    let valid = model.bytes().all(|b| {
        if path_segment_only {
            b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.')
        } else {
            b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':' | b'/')
        }
    });
    if !valid {
        return Err(SpecError::InvalidModel);
    }
    Ok(model.to_owned())
}

fn normalize_openai_endpoint(
    raw: &str,
    loopback_only: bool,
) -> Result<(String, String, String), SpecError> {
    let (scheme, authority, host_only, path) = parse_base_url(raw, loopback_only)?;
    let trimmed_path = path.trim_end_matches('/');
    let endpoint_path = if trimmed_path.ends_with("/chat/completions") {
        trimmed_path.to_owned()
    } else if trimmed_path.is_empty() {
        "/v1/chat/completions".to_owned()
    } else {
        format!("{trimmed_path}/chat/completions")
    };
    let endpoint = format!("{scheme}://{authority}{endpoint_path}");
    let canonical_base = format!("{scheme}://{authority}{trimmed_path}");
    let display_host = if loopback_only {
        authority.to_owned()
    } else {
        host_only.to_owned()
    };
    Ok((endpoint, display_host, canonical_base))
}

fn parse_base_url(raw: &str, loopback_only: bool) -> Result<(&str, &str, &str, &str), SpecError> {
    if raw.is_empty()
        || raw.len() > 512
        || !raw.bytes().all(|b| (0x21..=0x7E).contains(&b))
        || raw.contains(['?', '#', '@', '\\', '"', '\''])
    {
        return Err(SpecError::InvalidBaseUrl);
    }
    let (scheme, rest) = if let Some(rest) = raw.strip_prefix("https://") {
        ("https", rest)
    } else if let Some(rest) = raw.strip_prefix("http://") {
        if !loopback_only {
            return Err(SpecError::InsecureRemoteUrl);
        }
        ("http", rest)
    } else {
        return Err(if loopback_only {
            SpecError::InvalidBaseUrl
        } else {
            SpecError::InsecureRemoteUrl
        });
    };
    let (authority, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, ""),
    };
    if authority.is_empty() || path.contains("//") || path.split('/').any(|seg| seg == "..") {
        return Err(SpecError::InvalidBaseUrl);
    }
    let host_only = split_authority(authority)?;
    if loopback_only {
        if !is_loopback_host(host_only) {
            return Err(SpecError::NonLoopbackLocalUrl);
        }
    } else {
        if is_loopback_host(host_only) || !is_valid_remote_host(host_only) {
            return Err(SpecError::InvalidBaseUrl);
        }
    }
    Ok((scheme, authority, host_only, path))
}

fn split_authority(authority: &str) -> Result<&str, SpecError> {
    if let Some(rest) = authority.strip_prefix('[') {
        let end = rest.find(']').ok_or(SpecError::InvalidBaseUrl)?;
        let ipv6 = &rest[..end];
        ipv6.parse::<Ipv6Addr>()
            .map_err(|_| SpecError::InvalidBaseUrl)?;
        let after = &rest[end + 1..];
        if !after.is_empty() {
            let port = after.strip_prefix(':').ok_or(SpecError::InvalidBaseUrl)?;
            validate_port(port)?;
        }
        Ok(&authority[..end + 2])
    } else {
        let (host, port) = match authority.rsplit_once(':') {
            Some((h, p)) => (h, Some(p)),
            None => (authority, None),
        };
        if host.is_empty() || host.contains(':') {
            return Err(SpecError::InvalidBaseUrl);
        }
        if let Some(port) = port {
            validate_port(port)?;
        }
        Ok(host)
    }
}

fn validate_port(port: &str) -> Result<(), SpecError> {
    if port.is_empty() || !port.bytes().all(|b| b.is_ascii_digit()) {
        return Err(SpecError::InvalidBaseUrl);
    }
    let parsed: u16 = port.parse().map_err(|_| SpecError::InvalidBaseUrl)?;
    if parsed == 0 {
        return Err(SpecError::InvalidBaseUrl);
    }
    Ok(())
}

pub(crate) fn is_loopback_host(host: &str) -> bool {
    if host.eq_ignore_ascii_case("localhost") {
        return true;
    }
    if let Ok(ip) = host.parse::<Ipv4Addr>() {
        return ip.is_loopback();
    }
    if let Some(inner) = host.strip_prefix('[').and_then(|s| s.strip_suffix(']'))
        && let Ok(ip) = inner.parse::<Ipv6Addr>()
    {
        return ip.is_loopback();
    }
    false
}

/// Validate an explicit local loopback proxy URL (`http`, `https`, `socks5`, `socks5h`)
/// with an explicit port and no path, credentials, or query string.
pub fn validate_loopback_proxy(raw: &str) -> Result<String, SpecError> {
    if raw.is_empty()
        || raw.len() > 128
        || !raw.bytes().all(|b| (0x21..=0x7E).contains(&b))
        || raw.contains(['?', '#', '@', '\\', '"', '\''])
    {
        return Err(SpecError::InvalidProxyUrl);
    }
    let (scheme, rest) = if let Some(r) = raw.strip_prefix("http://") {
        ("http", r)
    } else if let Some(r) = raw.strip_prefix("https://") {
        ("https", r)
    } else if let Some(r) = raw.strip_prefix("socks5h://") {
        ("socks5h", r)
    } else if let Some(r) = raw.strip_prefix("socks5://") {
        ("socks5", r)
    } else {
        return Err(SpecError::InvalidProxyUrl);
    };
    let authority = rest.trim_end_matches('/');
    if authority.is_empty() || authority.contains('/') {
        return Err(SpecError::InvalidProxyUrl);
    }
    // Require explicit port so proxy destination is unambiguous.
    let has_port = if let Some(after) = authority.strip_prefix('[') {
        after.find(']').is_some_and(|idx| after[idx + 1..].starts_with(':'))
    } else {
        authority.contains(':')
    };
    if !has_port {
        return Err(SpecError::InvalidProxyUrl);
    }
    let host = split_authority(authority).map_err(|_| SpecError::InvalidProxyUrl)?;
    if !is_loopback_host(host) {
        return Err(SpecError::InvalidProxyUrl);
    }
    Ok(format!("{scheme}://{authority}"))
}

#[cfg(feature = "desktop")]
pub(crate) fn is_loopback_proxy(url: &str) -> bool {
    validate_loopback_proxy(url).is_ok()
}

/// Defense-in-depth re-check used directly inside the desktop curl transport.
#[cfg(feature = "desktop")]
pub(crate) fn is_loopback_endpoint(url: &str) -> bool {
    parse_base_url(url, true).is_ok()
}

/// Defense-in-depth re-check for remote HTTPS endpoints (allows `?alt=sse` for Gemini).
#[cfg(feature = "desktop")]
pub(crate) fn is_safe_https_endpoint(url: &str) -> bool {
    let base = url.strip_suffix("?alt=sse").unwrap_or(url);
    parse_base_url(base, false).is_ok() && base.starts_with("https://")
}

fn is_valid_remote_host(host: &str) -> bool {
    if host.starts_with('[') {
        // Bracketed non-loopback IPv6 already parsed by split_authority
        return host
            .strip_prefix('[')
            .and_then(|s| s.strip_suffix(']'))
            .and_then(|s| s.parse::<Ipv6Addr>().ok())
            .is_some_and(|ip| !ip.is_loopback() && !ip.is_unspecified());
    }
    if let Ok(ip) = host.parse::<Ipv4Addr>() {
        return !ip.is_loopback() && !ip.is_unspecified();
    }
    // DNS hostname: at least two labels, valid RFC-1123 characters.
    let labels: Vec<&str> = host.split('.').collect();
    labels.len() >= 2
        && labels.iter().all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}
