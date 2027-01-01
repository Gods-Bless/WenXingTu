use crate::AppResult;
use std::{ffi::OsString, path::PathBuf, sync::Arc};
use wxt_domain::{Preferences, StudentId};
use wxt_engine::{
    Config,
    credentials::Credential,
    ledger::Limit,
    provider::{ModelProvider, PricingMode},
};
use wxt_local::credentials::{read_key_file_for, read_keychain_for};
#[cfg(feature = "desktop")]
use wxt_model::build_provider;
use wxt_model::{
    DeepSeekModel, LMSTUDIO_DEFAULT_BASE, MobileTransport, OLLAMA_DEFAULT_BASE, ProviderKind,
    ProviderSpec, ReplayModel, build_mobile_provider,
};

enum Source {
    LocalAdmin,
    Offline,
    File(PathBuf),
    Keychain,
    LocalNoKey,
    App(MobileTransport),
}

pub struct Options {
    source: Source,
    pub dir: PathBuf,
    pub check: bool,
    pub budget_fen: u64,
    pub max_requests: u64,
    pub max_tokens: Option<u64>,
    pub overrides: (Option<u64>, Option<u64>),
    pub spec: ProviderSpec,
}

pub fn deployment(name: &str) -> Option<DeepSeekModel> {
    match name.to_ascii_lowercase().as_str() {
        "flash" | "deepseek-flash" => Some(DeepSeekModel::Flash),
        "pro" | "deepseek-v4-pro" => Some(DeepSeekModel::Pro),
        _ => None,
    }
}

impl Options {
    pub(crate) fn mobile_with_spec(
        dir: PathBuf,
        transport: Option<MobileTransport>,
        spec: ProviderSpec,
    ) -> Self {
        let (source, dir) = match transport {
            Some(channel) => (Source::App(channel), dir.join("live")),
            None => (Source::Offline, dir.join("replay")),
        };
        Self {
            source,
            dir,
            check: false,
            budget_fen: 100,
            max_requests: 60,
            max_tokens: None,
            overrides: (None, None),
            spec,
        }
    }

    pub(crate) fn session_provider(
        &self,
        key: Option<&Credential>,
    ) -> AppResult<Arc<dyn ModelProvider>> {
        if let Source::App(channel) = &self.source {
            return build_mobile_provider(self.spec.clone(), channel.clone())
                .map_err(|_| "无法初始化移动端模型适配器。".into());
        }
        if self.offline() || self.local() {
            return Ok(Arc::new(
                ReplayModel::from_json(include_str!("../../../evals/fixtures/moon.json"))
                    .map_err(|_| "无效的回放样例")?,
            ));
        }
        provider_for_spec(&self.spec, key)
    }

    /// True whenever an actual model backend (cloud OR local loopback) is active.
    pub(crate) fn remote(&self) -> bool {
        !self.offline() && !self.local()
    }

    /// True when the active model runs strictly on local loopback (Ollama / LM Studio).
    pub fn local_model(&self) -> bool {
        self.remote() && self.spec.kind.is_local()
    }

    /// Effective finite token limit if configured or required by unpriced/local mode.
    pub fn effective_max_tokens(&self) -> Option<u64> {
        if let Some(cap) = self.max_tokens {
            return Some(cap);
        }
        if self.remote() && self.spec.pricing_mode != PricingMode::Estimated {
            return Some(
                self.max_requests
                    .saturating_mul(32_768)
                    .min(i64::MAX as u64),
            );
        }
        None
    }

    pub fn parse(args: &[OsString], check: bool) -> Result<Self, &'static str> {
        let mut source = None;
        let mut dir = None;
        let mut provider_raw: Option<String> = None;
        let mut base_url: Option<String> = None;
        let mut proxy_raw: Option<String> = None;
        let mut model_raw: Option<String> = None;
        let mut budget = None;
        let mut requests = None;
        let mut max_tokens = None;
        let mut allow_deepseek = false;
        let mut allow_remote = false;
        let mut allow_local_model = false;
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            let mut value = || {
                args.next()
                    .filter(|v| !v.is_empty() && !v.to_string_lossy().starts_with("--"))
                    .ok_or("缺少选项值。")
            };
            match arg.to_str() {
                Some("--local") if source.is_none() && !check => source = Some(Source::LocalAdmin),
                Some("--offline") if source.is_none() && !check => source = Some(Source::Offline),
                Some("--keychain") if source.is_none() => source = Some(Source::Keychain),
                Some("--key-file") if source.is_none() => {
                    source = Some(Source::File(value()?.into()))
                }
                Some("--data-dir") if dir.is_none() => dir = Some(PathBuf::from(value()?)),
                Some("--provider") if provider_raw.is_none() => {
                    let v = value()?.to_str().ok_or("服务商名称必须为有效 UTF-8。")?;
                    if ProviderKind::parse(v).is_none() {
                        return Err(
                            "服务商可选 deepseek、openai、anthropic、gemini、openai-compat、ollama、lmstudio。",
                        );
                    }
                    provider_raw = Some(v.to_owned());
                }
                Some("--base-url") if base_url.is_none() => {
                    let v = value()?.to_str().ok_or("接口地址必须为有效 UTF-8。")?;
                    base_url = Some(v.to_owned());
                }
                Some("--proxy") if proxy_raw.is_none() => {
                    let v = value()?.to_str().ok_or("代理地址必须为有效 UTF-8。")?;
                    proxy_raw = Some(v.to_owned());
                }
                Some("--model") if model_raw.is_none() => {
                    let v = value()?.to_str().ok_or("模型名称必须为有效 UTF-8。")?;
                    model_raw = Some(v.to_owned());
                }
                Some("--allow-deepseek") if !allow_deepseek => allow_deepseek = true,
                Some("--allow-remote") if !allow_remote => allow_remote = true,
                Some("--allow-local-model") if !allow_local_model => allow_local_model = true,
                Some("--budget-fen") if budget.is_none() => budget = Some(number(value()?, 10000)?),
                Some("--max-requests") if requests.is_none() => {
                    requests = Some(number(value()?, 1000)?)
                }
                Some("--max-tokens") if max_tokens.is_none() => {
                    max_tokens = Some(range_number(value()?, 1_000, 100_000_000)?)
                }
                _ => return Err("选项重复、冲突或无法识别。请不要把密钥作为参数。"),
            }
        }

        let any_consent = allow_deepseek || allow_remote || allow_local_model;

        if matches!(source, Some(Source::LocalAdmin))
            && (any_consent
                || provider_raw.is_some()
                || base_url.is_some()
                || proxy_raw.is_some()
                || model_raw.is_some()
                || budget.is_some()
                || requests.is_some()
                || max_tokens.is_some())
        {
            return Err("本地管理模式不接受联网、模型或额度设置。");
        } else if matches!(source, Some(Source::Offline))
            && (any_consent
                || provider_raw.is_some()
                || base_url.is_some()
                || proxy_raw.is_some()
                || model_raw.is_some()
                || max_tokens.is_some())
        {
            return Err("离线回放不接受外发选项。");
        }

        let (source, spec) = match source {
            Some(Source::LocalAdmin) => (
                Source::LocalAdmin,
                ProviderSpec::deepseek(DeepSeekModel::Flash),
            ),
            Some(Source::Offline) => (
                Source::Offline,
                ProviderSpec::deepseek(DeepSeekModel::Flash),
            ),
            other => {
                let kind = match provider_raw.as_deref() {
                    Some(raw) => ProviderKind::parse(raw).expect("validated above"),
                    None => ProviderKind::DeepSeek,
                };
                if kind.is_local() {
                    if allow_deepseek || allow_remote {
                        return Err(
                            "本机模型请使用 --allow-local-model 授权，不可混用云端外发参数。",
                        );
                    }
                    if !allow_local_model {
                        return Err(
                            "尚未允许连接本机模型服务。请添加 --allow-local-model 明确确认仅连本机回环地址。",
                        );
                    }
                    if proxy_raw.is_some() {
                        return Err("本机回环模型不接受代理选项。");
                    }
                    let default_base = if provider_raw
                        .as_deref()
                        .is_some_and(|p| p.eq_ignore_ascii_case("lmstudio"))
                    {
                        LMSTUDIO_DEFAULT_BASE
                    } else {
                        OLLAMA_DEFAULT_BASE
                    };
                    let effective_base = base_url.as_deref().unwrap_or(default_base);
                    if model_raw.is_none() {
                        return Err("本机模型请通过 --model 指定模型名称（例如 qwen2.5:7b）。");
                    }
                    let spec = ProviderSpec::build(kind, model_raw.as_deref(), Some(effective_base))
                        .map_err(|e| e.message())?;
                    let src = other.unwrap_or(Source::LocalNoKey);
                    (src, spec)
                } else {
                    let src = other.ok_or(
                        "尚未选择凭据来源。请使用 --key-file 指定文件或 --keychain 读取系统凭据。",
                    )?;
                    if allow_local_model {
                        return Err("云端服务请使用 --allow-remote（或 DeepSeek 专用的 --allow-deepseek）。");
                    }
                    match kind {
                        ProviderKind::DeepSeek => {
                            if !allow_deepseek && !allow_remote {
                                return Err("尚未允许向 DeepSeek 发送请求，本次没有联网。");
                            }
                        }
                        _ => {
                            if allow_deepseek {
                                return Err(
                                    "--allow-deepseek 仅用于 DeepSeek；其他云端服务请使用 --allow-remote。",
                                );
                            }
                            if !allow_remote {
                                return Err("尚未允许向远程模型服务发送请求，本次没有联网。");
                            }
                        }
                    }
                    if kind == ProviderKind::DeepSeek
                        && let Some(m) = model_raw.as_deref()
                        && deployment(m).is_none()
                    {
                        return Err("模型可选 flash 或 pro。");
                    }
                    let spec = ProviderSpec::build(kind, model_raw.as_deref(), base_url.as_deref())
                        .and_then(|s| s.with_proxy(proxy_raw.as_deref()))
                        .map_err(|e| e.message())?;
                    (src, spec)
                }
            }
        };

        let dir = dir
            .or_else(|| {
                std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
                    .map(PathBuf::from)
                    .filter(|p| p.is_absolute())
                    .map(|p| p.join(".wenxingtu"))
            })
            .ok_or("请用 --data-dir 指定用户专用目录。")?;
        // Keep synthetic answers out of a live student's graph, even with an
        // explicitly chosen common base directory.
        let dir = if matches!(source, Source::Offline) {
            dir.join("replay")
        } else {
            dir
        };
        Ok(Self {
            source,
            dir,
            check,
            spec,
            budget_fen: budget.unwrap_or(100),
            max_requests: requests.unwrap_or(60),
            max_tokens,
            overrides: (budget, requests),
        })
    }

    pub fn offline(&self) -> bool {
        matches!(self.source, Source::Offline)
    }

    pub fn local(&self) -> bool {
        matches!(self.source, Source::LocalAdmin)
    }

    pub fn account(&self) -> &'static str {
        if self.offline() {
            "offline"
        } else if self.local() {
            "deepseek"
        } else {
            self.spec.kind.account()
        }
    }

    pub fn credential(&self) -> AppResult<Option<Credential>> {
        let account = self.account();
        let key = match &self.source {
            Source::Offline | Source::LocalAdmin | Source::LocalNoKey | Source::App(_) => {
                return Ok(None);
            }
            Source::File(path) => read_key_file_for(path, account).map_err(|_| {
                format!(
                    "无法读取 {} 密钥。请核对单行密钥文件格式与权限，Unix 要求 chmod 600。",
                    self.spec.kind.display_name()
                )
            })?,
            Source::Keychain => read_keychain_for(account).map_err(|_| {
                format!(
                    "系统凭据项 wenxingtu / {account} 不可用。可明确选择 --key-file 仅供本次进程读取。"
                )
            })?,
        };
        Ok(Some(key))
    }

    pub fn keychain(&self) -> bool {
        matches!(self.source, Source::Keychain)
    }

    pub fn config(&self, student: StudentId, prefs: Preferences) -> Config {
        let max_tokens = self
            .effective_max_tokens()
            .unwrap_or(Limit::default().max_tokens);
        let cap = Limit {
            max_cost_micros: self.budget_fen * 10_000,
            max_requests: self.max_requests,
            max_tokens,
        };
        Config {
            account: self.account().into(),
            remote_student: self.remote().then_some(student),
            model: if self.offline() || self.local() {
                "fixture".into()
            } else {
                self.spec.model.clone()
            },
            preferences: prefs,
            account_limit: cap,
            student_limit: cap,
            output_tokens: if self.check { 128 } else { 768 },
            allow_unpriced: self.remote() && self.spec.pricing_mode != PricingMode::Estimated,
            ..Default::default()
        }
    }
}

fn number(arg: &OsString, max: u64) -> Result<u64, &'static str> {
    range_number(arg, 1, max)
}

fn range_number(arg: &OsString, min: u64, max: u64) -> Result<u64, &'static str> {
    arg.to_str()
        .and_then(|s| s.parse::<u64>().ok())
        .filter(|n| (min..=max).contains(n))
        .ok_or("限额必须为范围内的正整数。")
}

pub fn provider_for_spec(
    spec: &ProviderSpec,
    key: Option<&Credential>,
) -> AppResult<Arc<dyn ModelProvider>> {
    #[cfg(not(feature = "desktop"))]
    {
        let _ = (spec, key);
        Err("此构建未启用桌面传输。".into())
    }
    #[cfg(feature = "desktop")]
    {
        let cloned = match key {
            Some(secret) => Some(Credential::new(secret.expose_secret().to_owned())?),
            None => None,
        };
        build_provider(spec.clone(), cloned).map_err(|_| "无法创建模型适配器，请检查凭据和模型配置。".into())
    }
}
