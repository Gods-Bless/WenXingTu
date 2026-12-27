use crate::AppResult;
use std::{ffi::OsString, path::PathBuf, sync::Arc};
use wxt_domain::{Preferences, StudentId};
use wxt_engine::{Config, credentials::Credential, ledger::Limit, provider::ModelProvider};
use wxt_local::credentials::{read_key_file, read_keychain};
use wxt_model::{DeepSeek, DeepSeekModel, ReplayModel};

enum Source {
    Local,
    Offline,
    File(PathBuf),
    Keychain,
}

pub struct Options {
    source: Source,
    pub dir: PathBuf,
    pub check: bool,
    pub budget_fen: u64,
    pub max_requests: u64,
    pub overrides: (Option<u64>, Option<u64>),
    pub model: DeepSeekModel,
}

pub fn deployment(name: &str) -> Option<DeepSeekModel> {
    match name {
        "flash" | "deepseek-flash" => Some(DeepSeekModel::Flash),
        "pro" | "deepseek-v4-pro" => Some(DeepSeekModel::Pro),
        _ => None,
    }
}

impl Options {
    pub fn parse(args: &[OsString], check: bool) -> Result<Self, &'static str> {
        let mut source = None;
        let mut dir = None;
        let mut model = None;
        let mut budget = None;
        let mut requests = None;
        let mut consent = false;
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            let mut value = || {
                args.next()
                    .filter(|v| !v.is_empty() && !v.to_string_lossy().starts_with("--"))
                    .ok_or("缺少选项值。")
            };
            match arg.to_str() {
                Some("--local") if source.is_none() && !check => source = Some(Source::Local),
                Some("--offline") if source.is_none() && !check => source = Some(Source::Offline),
                Some("--keychain") if source.is_none() => source = Some(Source::Keychain),
                Some("--key-file") if source.is_none() => {
                    source = Some(Source::File(value()?.into()))
                }
                Some("--data-dir") if dir.is_none() => dir = Some(PathBuf::from(value()?)),
                Some("--allow-deepseek") if !consent => consent = true,
                Some("--model") if model.is_none() => {
                    model = Some(
                        deployment(value()?.to_str().unwrap_or(""))
                            .ok_or("模型可选 flash 或 pro。")?,
                    )
                }
                Some("--budget-fen") if budget.is_none() => budget = Some(number(value()?, 10000)?),
                Some("--max-requests") if requests.is_none() => {
                    requests = Some(number(value()?, 1000)?)
                }
                _ => return Err("选项重复、冲突或无法识别。请不要把密钥作为参数。"),
            }
        }
        let source = source
            .ok_or("尚未选择凭据来源。请使用 --key-file 指定文件或 --keychain 读取系统凭据。")?;
        if matches!(source, Source::Local) {
            if consent || model.is_some() || budget.is_some() || requests.is_some() {
                return Err("本地管理模式不接受联网、模型或额度设置。");
            }
        } else if matches!(source, Source::Offline) {
            if consent || model.is_some() {
                return Err("离线回放不接受外发选项。");
            }
        } else if !consent {
            return Err("尚未允许向 DeepSeek 发送请求，本次没有联网。");
        }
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
            model: model.unwrap_or(DeepSeekModel::Flash),
            budget_fen: budget.unwrap_or(100),
            max_requests: requests.unwrap_or(60),
            overrides: (budget, requests),
        })
    }
    pub fn offline(&self) -> bool {
        matches!(self.source, Source::Offline)
    }
    pub fn local(&self) -> bool {
        matches!(self.source, Source::Local)
    }
    pub fn account(&self) -> &'static str {
        if self.offline() {
            "offline"
        } else {
            "deepseek"
        }
    }
    pub fn credential(&self) -> AppResult<Option<Credential>> {
        let key = match &self.source {
            Source::Offline | Source::Local => return Ok(None),
            Source::File(path) => read_key_file(path).map_err(|_|"无法读取密钥。请核对单行密钥文件与权限，Unix 要求 chmod 600。")?,
            Source::Keychain => read_keychain().map_err(|_| "系统凭据项 wenxingtu / deepseek 不可用。可明确选择 --key-file 仅供本次进程读取。")?,
        };
        Ok(Some(key))
    }
    pub fn keychain(&self) -> bool {
        matches!(self.source, Source::Keychain)
    }
    pub fn config(&self, student: StudentId, prefs: Preferences) -> Config {
        let cap = Limit {
            max_cost_micros: self.budget_fen * 10_000,
            max_requests: self.max_requests,
            ..Default::default()
        };
        Config {
            account: self.account().into(),
            remote_student: (!self.offline() && !self.local()).then_some(student),
            model: if self.offline() || self.local() {
                "fixture"
            } else {
                self.model.id()
            }
            .into(),
            preferences: prefs,
            account_limit: cap,
            student_limit: cap,
            output_tokens: if self.check { 128 } else { 768 },
            ..Default::default()
        }
    }
}
fn number(arg: &OsString, max: u64) -> Result<u64, &'static str> {
    arg.to_str()
        .and_then(|s| s.parse::<u64>().ok())
        .filter(|n| (1..=max).contains(n))
        .ok_or("限额必须为范围内的正整数。")
}

pub fn provider(
    key: Option<&Credential>,
    model: DeepSeekModel,
) -> AppResult<Arc<dyn ModelProvider>> {
    match key {
        Some(secret) => Ok(Arc::new(DeepSeek::new(
            Credential::new(secret.expose_secret().to_owned())?,
            model,
        ))),
        None => Ok(Arc::new(
            ReplayModel::from_json(include_str!("../../../evals/fixtures/moon.json"))
                .map_err(|_| "无效的回放样例")?,
        )),
    }
}
