//! In-process transport for one private app installation. No server,
//! localhost port, shell command, OS signal, pairing token or API key.
use super::*;
use std::{
    path::PathBuf,
    sync::mpsc::sync_channel,
    thread::{self, JoinHandle},
};
use wxt_model::{DeepSeekModel, MobileTransport, ProviderKind, ProviderSpec};

const START: &str = "无法打开本机档案。请确认目录可用且未被占用。";
const STOP: &str = "本地会话已结束。";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reply {
    id: u64,
    status: u16,
    body: String,
}

/// Opaque owned session. Open and close on a background isolate: both must
/// wait for the SQLite worker and may involve recovery or checkpointing.
pub struct Mobile {
    portal: Portal,
    transport: Option<MobileTransport>,
    shutdown: CancellationToken,
    thread: Option<JoinHandle<bool>>,
}

/// Explicit non-secret provider selection for an online mobile session.
#[derive(Clone, Debug)]
pub struct MobileService {
    pub provider: String,
    pub model: Option<String>,
    pub base_url: Option<String>,
    pub max_requests: Option<u64>,
    pub budget_fen: Option<u64>,
    pub max_tokens: Option<u64>,
}

impl MobileService {
    /// Validate provider, model, URL, and numeric limits without opening SQLite
    /// or closing an active host.
    pub fn validate(&self) -> Result<(), &'static str> {
        let kind = ProviderKind::parse(&self.provider).ok_or(
            "不支持的模型服务商。可选 deepseek、openai、anthropic、gemini、openai-compat、local。",
        )?;
        ProviderSpec::build(kind, self.model.as_deref(), self.base_url.as_deref())
            .map_err(|e| e.message())?;
        match (self.budget_fen, self.max_requests) {
            (None, None) => {}
            (Some(budget_fen), Some(max_requests))
                if (1..=1000).contains(&max_requests) && (1..=10000).contains(&budget_fen) => {}
            _ => return Err("累计额度应为 1 至 1000 次、1 至 10000 分。"),
        }
        if let Some(tokens) = self.max_tokens
            && !(1_000..=100_000_000).contains(&tokens)
        {
            return Err("Token 上限应为 1000 至 100000000。");
        }
        Ok(())
    }
}

impl Mobile {
    /// `root` must be an absolute path in private, non-backed-up app storage.
    /// Displaying student profiles requires no connection. Selecting online
    /// mode still requires per-profile consent before any model traffic.
    pub fn open(root: PathBuf, online: bool) -> Result<Self, &'static str> {
        Self::start(
            root,
            online,
            ProviderSpec::deepseek(DeepSeekModel::Flash),
            (None, None),
            None,
        )
    }

    /// Apply explicitly approved lifetime ceilings for the shared live ledger.
    /// These never reset prior spending, unverified attempts or student usage.
    /// Offline replay cannot change the live ceilings.
    pub fn open_with_limits(
        root: PathBuf,
        online: bool,
        max_requests: u64,
        budget_fen: u64,
    ) -> Result<Self, &'static str> {
        if !online {
            return Self::open(root, false);
        }
        if !(1..=1000).contains(&max_requests) || !(1..=10000).contains(&budget_fen) {
            return Err("累计额度应为 1 至 1000 次、1 至 10000 分。");
        }
        Self::start(
            root,
            true,
            ProviderSpec::deepseek(DeepSeekModel::Flash),
            (Some(budget_fen), Some(max_requests)),
            None,
        )
    }

    /// Open a live mobile session configured for any supported model provider
    /// (DeepSeek, OpenAI, Anthropic, Gemini, OpenAI-compatible, or loopback local).
    /// Credentials never cross this boundary.
    pub fn open_service(root: PathBuf, service: MobileService) -> Result<Self, &'static str> {
        service.validate()?;
        let kind = ProviderKind::parse(&service.provider).expect("validated");
        let spec = ProviderSpec::build(kind, service.model.as_deref(), service.base_url.as_deref())
            .expect("validated");
        Self::start(
            root,
            true,
            spec,
            (service.budget_fen, service.max_requests),
            service.max_tokens,
        )
    }

    fn start(
        root: PathBuf,
        online: bool,
        spec: ProviderSpec,
        overrides: (Option<u64>, Option<u64>),
        max_tokens: Option<u64>,
    ) -> Result<Self, &'static str> {
        if !root.is_absolute() {
            return Err(START);
        }
        let transport = online.then(MobileTransport::default);
        let mut settings = Options::mobile_with_spec(root, transport.clone(), spec);
        settings.overrides = overrides;
        settings.max_tokens = max_tokens;
        let shutdown = CancellationToken::new();
        let stop = shutdown.clone();
        let (ready, receiver) = sync_channel(1);
        let thread = thread::Builder::new()
            .name("wxt-session".into())
            .stack_size(4 * 1024 * 1024)
            .spawn(move || {
                let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
                    .enable_time()
                    .build()
                else {
                    return false;
                };
                runtime.block_on(async {
                    let Ok(mut host) = Host::open(settings, None, Interrupt::App).await else {
                        return false;
                    };
                    let result = serve(&mut host, ready, stop).await;
                    host.close().await.is_ok() && result.is_ok()
                })
            })
            .map_err(|_| START)?;
        let Ok(portal) = receiver.recv() else {
            let _ = thread.join();
            return Err(START);
        };
        Ok(Self {
            portal,
            transport,
            shutdown,
            thread: Some(thread),
        })
    }

    /// The caller must serialize exchanges for a given handle. `/run` queues
    /// the command and returns immediately. Only `/ack` after visible delivery
    /// can promote an answer into a learning event. No automatic retries.
    pub fn exchange(&self, path: &str, body: &str) -> Result<String, &'static str> {
        if self.portal.send.is_closed() {
            return Err(STOP);
        }
        let value = match path {
            "/state" | "/run" | "/ack" | "/cancel" if body.len() <= 24 * 1024 => {
                let mut state = self.portal.state.lock().map_err(|_| STOP)?;
                self.portal.apply(&mut state, path, body.as_bytes())?
            }
            "/poll" => {
                let state = self.portal.state.lock().map_err(|_| STOP)?;
                let allowed = state
                    .flight
                    .as_ref()
                    .is_some_and(|flight| !flight.cancel.is_cancelled());
                let pending = self
                    .transport
                    .as_ref()
                    .filter(|_| allowed)
                    .and_then(MobileTransport::poll);
                drop(state);
                match pending {
                    Some((id, data)) => json!({
                        "active":id,
                        "request":data.map(|body| json!({"id":id,"body":body})),
                    }),
                    None => json!({"active":null,"request":null}),
                }
            }
            // Permit JSON escapes around a 2 MiB response. The transport
            // separately enforces the decoded size and uses one-shot ids.
            "/reply" if body.len() <= 12 * 1024 * 1024 + 1024 => {
                let r: Reply = serde_json::from_str(body).map_err(|_| BAD)?;
                let channel = self.transport.as_ref().ok_or(DENIED)?;
                let state = self.portal.state.lock().map_err(|_| STOP)?;
                if !state
                    .flight
                    .as_ref()
                    .is_some_and(|f| !f.cancel.is_cancelled())
                    || !channel.reply(r.id, r.status, r.body)
                {
                    return Err(CONFLICT);
                }
                json!({})
            }
            _ => return Err(BAD),
        };
        serde_json::to_string(&value).map_err(|_| BAD)
    }

    /// Cancel the active command, drain SQLite work, and release the writer
    /// lock before allowing the same directory to be opened again.
    pub fn close(mut self) -> Result<(), &'static str> {
        self.finish()
    }

    fn finish(&mut self) -> Result<(), &'static str> {
        self.shutdown.cancel();
        if let Some(thread) = self.thread.take()
            && !matches!(thread.join(), Ok(true))
        {
            return Err(STOP);
        }
        Ok(())
    }
}
impl Drop for Mobile {
    fn drop(&mut self) {
        let _ = self.finish();
    }
}

async fn serve(
    host: &mut Host,
    ready: std::sync::mpsc::SyncSender<Portal>,
    shutdown: CancellationToken,
) -> AppResult<()> {
    let mut ui = view::Browser::default();
    let (send, mut rx) = mpsc::channel(1);
    let portal = Portal {
        send,
        state: Arc::new(Mutex::new(State {
            snapshot: ui.snapshot(host).await?,
            ..Default::default()
        })),
    };
    ready.send(portal.clone()).map_err(|_| STOP)?;
    loop {
        let command = tokio::select! {
            biased;
            _=shutdown.cancelled()=>break,
            Some(command)=rx.recv()=>command,
        };
        if !process(host, &mut ui, &portal, command, shutdown.cancelled()).await? {
            break;
        }
    }
    Ok(())
}
