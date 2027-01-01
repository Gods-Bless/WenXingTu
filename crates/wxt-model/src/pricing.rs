//! Built-in reference unit-price catalog in hundredths of CNY per 1M tokens.
//!
//! Used ONLY for local conservative budget estimation. USD-billed providers
//! are converted at a conservative reference rate (1 USD = 7.20 CNY) and
//! rounded up per attempt. Actual invoices always come from the provider.
//! Unknown or custom-proxy deployments return None so the engine enforces
//! request-count and token limits instead of fabricating a zero price.

use crate::spec::ProviderKind;

/// Reference rates in hundredths of CNY per 1,000,000 tokens.
/// Example: `200` means ¥2.00 / 1M tokens = 2 micro-CNY per token.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PriceRate {
    pub cached_input: u128,
    pub uncached_input: u128,
    pub output: u128,
}

impl PriceRate {
    /// Conservative upper bound assuming zero cache hits, in micro-CNY (1e-6 CNY).
    pub fn estimate_cost(self, input: u64, output: u64) -> u64 {
        self.price(0, input, output)
    }

    /// Settlement estimate in micro-CNY (1e-6 CNY), rounded up once per attempt.
    pub fn price(self, cached: u64, uncached: u64, output: u64) -> u64 {
        let amount = u128::from(cached)
            .saturating_mul(self.cached_input)
            .saturating_add(u128::from(uncached).saturating_mul(self.uncached_input))
            .saturating_add(u128::from(output).saturating_mul(self.output));
        u64::try_from(amount.div_ceil(100)).unwrap_or(u64::MAX)
    }
}

/// Look up a built-in reference rate for an official provider/host and model.
/// Returns `None` for custom proxies or unlisted models.
pub fn lookup(kind: ProviderKind, host: &str, model: &str) -> Option<PriceRate> {
    let m = model.to_ascii_lowercase();
    let h = host.to_ascii_lowercase();
    match kind {
        ProviderKind::Local => None,
        ProviderKind::DeepSeek => deepseek_rate(&m),
        ProviderKind::OpenAi => openai_rate(&m),
        ProviderKind::Anthropic => anthropic_rate(&m),
        ProviderKind::Gemini => gemini_rate(&m),
        ProviderKind::OpenAiCompatible => match h.as_str() {
            "api.openai.com" => openai_rate(&m),
            "api.deepseek.com" => deepseek_rate(&m),
            "dashscope.aliyuncs.com" => qwen_rate(&m),
            "open.bigmodel.cn" => glm_rate(&m),
            "api.moonshot.cn" => kimi_rate(&m),
            _ => None,
        },
    }
}

fn deepseek_rate(m: &str) -> Option<PriceRate> {
    if matches!(
        m,
        "deepseek-flash" | "deepseek-v4-flash" | "deepseek-v4.1-flash-1214"
    ) {
        Some(PriceRate {
            cached_input: 4,
            uncached_input: 200,
            output: 800,
        })
    } else if matches!(m, "deepseek-v4-pro" | "deepseek-v4-pro-0813") {
        Some(PriceRate {
            cached_input: 30,
            uncached_input: 900,
            output: 2700,
        })
    } else if m == "deepseek-chat" {
        Some(PriceRate {
            cached_input: 20,
            uncached_input: 200,
            output: 800,
        })
    } else {
        None
    }
}

// Reference conversion: 1 USD = 7.20 CNY.
fn openai_rate(m: &str) -> Option<PriceRate> {
    if m == "gpt-4o-mini" || m.starts_with("gpt-4o-mini-") {
        Some(PriceRate {
            cached_input: 54,
            uncached_input: 108,
            output: 432,
        })
    } else if m == "gpt-4o" || m.starts_with("gpt-4o-") {
        Some(PriceRate {
            cached_input: 900,
            uncached_input: 1800,
            output: 7200,
        })
    } else if m == "gpt-4.1-nano" || m.starts_with("gpt-4.1-nano-") {
        Some(PriceRate {
            cached_input: 18,
            uncached_input: 72,
            output: 288,
        })
    } else if m == "gpt-4.1-mini" || m.starts_with("gpt-4.1-mini-") {
        Some(PriceRate {
            cached_input: 72,
            uncached_input: 288,
            output: 1152,
        })
    } else if m == "gpt-4.1" || m.starts_with("gpt-4.1-") {
        Some(PriceRate {
            cached_input: 360,
            uncached_input: 1440,
            output: 5760,
        })
    } else if m == "gpt-5-nano" || m.starts_with("gpt-5-nano-") {
        Some(PriceRate {
            cached_input: 4,
            uncached_input: 36,
            output: 288,
        })
    } else if m == "gpt-5-mini" || m.starts_with("gpt-5-mini-") {
        Some(PriceRate {
            cached_input: 18,
            uncached_input: 180,
            output: 1440,
        })
    } else if m == "gpt-5" || m.starts_with("gpt-5-") {
        Some(PriceRate {
            cached_input: 90,
            uncached_input: 900,
            output: 7200,
        })
    } else {
        None
    }
}

fn anthropic_rate(m: &str) -> Option<PriceRate> {
    if m.starts_with("claude-3-5-haiku") {
        Some(PriceRate {
            cached_input: 58,
            uncached_input: 576,
            output: 2880,
        })
    } else if m.starts_with("claude-haiku-4-5") || m.starts_with("claude-4-5-haiku") {
        Some(PriceRate {
            cached_input: 72,
            uncached_input: 720,
            output: 3600,
        })
    } else if m.starts_with("claude-sonnet-4")
        || m.starts_with("claude-3-7-sonnet")
        || m.starts_with("claude-3-5-sonnet")
    {
        Some(PriceRate {
            cached_input: 216,
            uncached_input: 2160,
            output: 10800,
        })
    } else if m.starts_with("claude-opus-4") {
        Some(PriceRate {
            cached_input: 1080,
            uncached_input: 10800,
            output: 54000,
        })
    } else {
        None
    }
}

fn gemini_rate(m: &str) -> Option<PriceRate> {
    if m.starts_with("gemini-3.5-flash-lite")
        || m.starts_with("gemini-3.1-flash-lite")
        || m.starts_with("gemini-2.5-flash-lite")
        || m.starts_with("gemini-2.0-flash")
        || m == "gemini-flash-lite-latest"
    {
        Some(PriceRate {
            cached_input: 18,
            uncached_input: 72,
            output: 288,
        })
    } else if m.starts_with("gemini-3.5-flash")
        || m.starts_with("gemini-3-flash")
        || m.starts_with("gemini-2.5-flash")
        || m == "gemini-flash-latest"
    {
        Some(PriceRate {
            cached_input: 54,
            uncached_input: 216,
            output: 1800,
        })
    } else if m.starts_with("gemini-3.1-pro")
        || m.starts_with("gemini-3-pro")
        || m.starts_with("gemini-2.5-pro")
        || m == "gemini-pro-latest"
    {
        Some(PriceRate {
            cached_input: 225,
            uncached_input: 900,
            output: 7200,
        })
    } else {
        None
    }
}

// Domestic official direct-host CNY rates (per 1M tokens in hundredths CNY).
fn qwen_rate(m: &str) -> Option<PriceRate> {
    if m == "qwen-turbo" || m.starts_with("qwen-turbo-") || m == "qwen-flash" {
        Some(PriceRate {
            cached_input: 15,
            uncached_input: 30,
            output: 60,
        })
    } else if m == "qwen-plus" || m.starts_with("qwen-plus-") {
        Some(PriceRate {
            cached_input: 40,
            uncached_input: 80,
            output: 200,
        })
    } else if m == "qwen-max" || m.starts_with("qwen-max-") {
        Some(PriceRate {
            cached_input: 120,
            uncached_input: 240,
            output: 960,
        })
    } else {
        None
    }
}

fn glm_rate(m: &str) -> Option<PriceRate> {
    if m == "glm-4-air" || m.starts_with("glm-4-air-") {
        Some(PriceRate {
            cached_input: 50,
            uncached_input: 50,
            output: 50,
        })
    } else if m == "glm-4-plus" {
        Some(PriceRate {
            cached_input: 500,
            uncached_input: 500,
            output: 500,
        })
    } else {
        None
    }
}

fn kimi_rate(m: &str) -> Option<PriceRate> {
    if m.starts_with("kimi-k2") {
        Some(PriceRate {
            cached_input: 100,
            uncached_input: 400,
            output: 1600,
        })
    } else if m == "moonshot-v1-8k" {
        Some(PriceRate {
            cached_input: 200,
            uncached_input: 200,
            output: 200,
        })
    } else {
        None
    }
}
