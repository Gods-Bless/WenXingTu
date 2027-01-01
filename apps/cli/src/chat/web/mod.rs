//! Web and mobile adapters to the same session, ticket, discovery and notebook used by CLI.
//! Only the host task mutates a session. Transport workers may post one command,
//! cancel that command, or acknowledge an already reviewed answer.
use super::*;
use serde::Deserialize;
use serde_json::{Value, json};
#[cfg(feature = "desktop")]
use std::net::TcpListener;
use std::{cell::RefCell, sync::Mutex};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use wxt_engine::{EngineHandle, Ticket};

pub(super) mod examples;
#[cfg(feature = "desktop")]
mod http;
mod mobile;
pub use mobile::{Mobile, MobileService};
mod view;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Command {
    seq: u64,
    op: String,
    #[serde(default)]
    text: String,
    #[serde(default)]
    id: i64,
    #[serde(default)]
    grade: u8,
    reference: Option<Selection>,
}

// The client can select a state but cannot supply text or derived facts.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Selection {
    source: u64,
    state: String,
}
struct Turn {
    body: Value,
    exploration: Option<wxt_engine::visual::Exploration>,
}
#[derive(Default)]
struct Flight {
    cancel: CancellationToken,
    ack: CancellationToken,
    delivery: Option<Value>,
}
#[derive(Default)]
struct State {
    #[cfg(feature = "desktop")]
    pin: String,
    #[cfg(feature = "desktop")]
    auth: String,
    seq: u64,
    flight: Option<Flight>,
    snapshot: Value,
    #[cfg(feature = "desktop")]
    closed: bool,
}
#[derive(Clone)]
struct Portal {
    state: Arc<Mutex<State>>,
    send: mpsc::Sender<Command>,
}

#[cfg(feature = "desktop")]
fn code<const N: usize>() -> Result<String, &'static str> {
    use std::fmt::Write;
    let mut b = [0; N];
    getrandom::fill(&mut b).map_err(|_| "503 Service Unavailable")?;
    let mut result = String::new();
    for byte in b {
        write!(result, "{byte:02x}").expect("String write")
    }
    Ok(result)
}
const CONFLICT: &str = "409 Conflict";
const BAD: &str = "400 Bad Request";
const DENIED: &str = "403 Forbidden";
impl Portal {
    #[cfg(feature = "desktop")]
    fn dispatch(&self, path: &str, auth: &str, body: &[u8]) -> Result<Value, &'static str> {
        let mut s = self.state.lock().map_err(|_| DENIED)?;
        if s.closed {
            return Err(DENIED);
        }
        if path == "/pair" {
            let pin: String = serde_json::from_slice(body).map_err(|_| BAD)?;
            if pin.is_empty() || s.pin != pin {
                return Err(DENIED);
            }
            let token = code::<32>()?;
            s.pin = code::<8>()?;
            s.auth = format!("Bearer {token}");
            println!(
                "已配对。刷新页面或换浏览器后，用新的配对码重新连接　{}",
                s.pin
            );
            return Ok(json!({"token":token}));
        }
        if auth.is_empty() || auth != s.auth {
            return Err(DENIED);
        }
        self.apply(&mut s, path, body)
    }

    // Caller has either authenticated the loopback request under this same
    // lock, or holds the owned native handle and has no HTTP surface.
    fn apply(&self, s: &mut State, path: &str, body: &[u8]) -> Result<Value, &'static str> {
        match path {
            "/run" => {
                let command: Command = serde_json::from_slice(body).map_err(|_| BAD)?;
                if let Some(selection) = &command.reference
                    && (command.op != "ask" || selection.state.len() > 32)
                {
                    return Err(BAD);
                }
                // Sequence numbers belong to this running host. Even after a
                // response is lost the same number can never start a second turn.
                if command.seq == 0 || command.seq != s.seq + 1 || s.flight.is_some() {
                    return Err(CONFLICT);
                }
                self.send.try_send(command).map_err(|_| CONFLICT)?;
                s.seq += 1;
                s.flight = Some(Flight::default());
                s.snapshot = Value::Null;
            }
            "/cancel" | "/ack" => {
                let id: u64 = serde_json::from_slice(body).map_err(|_| BAD)?;
                if s.seq != id {
                    return Err(CONFLICT);
                }
                let f = s.flight.as_mut().ok_or(CONFLICT)?;
                if path == "/cancel" && !f.ack.is_cancelled() {
                    f.cancel.cancel();
                    f.delivery = None;
                } else if path == "/ack" && f.delivery.is_some() && !f.cancel.is_cancelled() {
                    f.ack.cancel();
                    f.delivery = None;
                } else {
                    return Err(CONFLICT);
                }
            }
            "/state" => {}
            _ => return Err(BAD),
        }
        Ok(
            json!({"seq":s.seq,"busy":s.flight.is_some(),"delivery":s.flight.as_ref().and_then(|f|f.delivery.as_ref()),"view":s.snapshot}),
        )
    }
    fn set(&self, snapshot: Value) {
        let mut s = self.state.lock().expect("portal");
        s.snapshot = snapshot;
        s.flight = None;
    }
}
struct Output {
    portal: Portal,
    notes: RefCell<Vec<String>>,
    shown: RefCell<Option<Turn>>,
    stop: CancellationToken,
}
tokio::task_local! {static OUTPUT:Output;}
pub(super) fn active() -> bool {
    OUTPUT.try_with(|_| ()).is_ok()
}
pub(super) fn notice(args: std::fmt::Arguments<'_>) {
    if OUTPUT
        .try_with(|o| o.notes.borrow_mut().push(args.to_string()))
        .is_err()
    {
        println!("{args}")
    }
}
pub(super) fn stopping() -> bool {
    OUTPUT.try_with(|o| o.stop.is_cancelled()).unwrap_or(false)
}
pub(super) async fn cancelled() {
    if let Ok(stop) = OUTPUT.try_with(|o| o.stop.clone()) {
        stop.cancelled().await
    } else {
        std::future::pending::<()>().await
    }
}
pub(super) async fn deliver(
    h: &EngineHandle,
    ticket: &mut Ticket,
    question: Option<&str>,
) -> AppResult<Phase> {
    let delivery = match h.claim(&ticket.answer).await {
        Ok(d) => d,
        Err(EngineError::Stale | EngineError::NotReady) => return Ok(Phase::DisplayUnknown),
        Err(e) => return Err(e.into()),
    };
    let guides = ticket
        .panel
        .plan
        .guides
        .iter()
        .map(|g| g.name())
        .collect::<Vec<_>>();
    let mut shown = json!({"answer":&delivery.body,"guides":guides});
    let ack = OUTPUT.with(|o| {
        let mut s = o.portal.state.lock().expect("portal");
        let f = s.flight.as_mut().expect("active command");
        if !f.cancel.is_cancelled() {
            f.delivery = Some(shown.clone())
        }
        f.ack.clone()
    });
    // Allow the actor to process an incomplete receipt before the lease ends.
    let window = wxt_engine::Config::default().receipt_timeout / 2;
    let accepted = tokio::select! {
        biased;
        _=cancelled()=>false,
        _=ack.cancelled()=>true,
        _=tokio::time::sleep(window)=>false,
    };
    OUTPUT.with(|o| {
        let mut state = o.portal.state.lock().expect("portal");
        if let Some(f) = state.flight.as_mut() {
            f.delivery = None;
        }
    });
    let size = if accepted && !delivery.stop_requested() {
        delivery.body.len()
    } else {
        ticket.cancel();
        0
    };
    let phase = match h.confirm(delivery.receipt(Some(size))).await {
        Ok(s) => s.phase,
        Err(EngineError::Stale | EngineError::NotReady) => Phase::DisplayUnknown,
        Err(e) => return Err(e.into()),
    };
    if phase == Phase::Completed {
        // Keep acknowledgements, usage and learning events text-only.
        // A diagram cannot delay or invalidate the delivery receipt.
        let diagram = question.and_then(|q| ticket.diagram(q, shown["answer"].as_str()?));
        let exploration = diagram.as_ref().and_then(wxt_engine::visual::exploration);
        if let Some(diagram) = diagram {
            shown["diagram"] = json!(diagram);
        }
        OUTPUT.with(|o| {
            *o.shown.borrow_mut() = Some(Turn {
                body: shown,
                exploration,
            })
        })
    }
    Ok(phase)
}

// Both adapters run one command at a time, including cancellation and the
// receipt handshake. Finish the active command before closing the host.
async fn process(
    host: &mut Host,
    ui: &mut view::Browser,
    portal: &Portal,
    command: Command,
    stopping: impl Future,
) -> AppResult<bool> {
    let stop = portal
        .state
        .lock()
        .expect("portal")
        .flight
        .as_ref()
        .expect("queued")
        .cancel
        .clone();
    let output = Output {
        portal: portal.clone(),
        stop: stop.clone(),
        notes: RefCell::default(),
        shown: RefCell::default(),
    };
    let mut quit = false;
    let report = {
        let action = OUTPUT.scope(output, ui.process(host, command));
        tokio::pin!(action);
        tokio::select! {
            report=&mut action=>report,
            _=stopping=>{quit=true;stop.cancel();action.await}
        }
    };
    if quit {
        return Ok(false);
    }
    match report {
        Ok(v) => portal.set(v),
        Err(_) => return Err("本地会话状态异常，服务已停止。请检查本机档案后重新启动。".into()),
    }
    Ok(true)
}

#[cfg(feature = "desktop")]
pub(super) async fn serve(host: &mut Host) -> AppResult<()> {
    let server = TcpListener::bind(("127.0.0.1", 0))?;
    let (send, mut rx) = mpsc::channel(1);
    let pin = code::<8>()?;
    let mut ui = view::Browser::default();
    let state = State {
        pin: pin.clone(),
        snapshot: ui.snapshot(host).await?,
        ..Default::default()
    };
    let portal = Portal {
        send,
        state: Arc::new(Mutex::new(state)),
    };
    println!("问星图 · 本机浏览器　http://{}/", server.local_addr()?);
    println!("一次性配对码　{pin}");
    println!("仅在本机页面输入配对码。请勿分享终端内容。按 Ctrl+C 结束服务。");
    let shutdown = CancellationToken::new();
    let mut listener = tokio::spawn(http::listen(server, portal.clone(), shutdown.clone()));
    let mut signal = interrupts()?;
    let result = loop {
        let command = tokio::select! {
            _=signal.recv()=>break Ok(()),
            r=&mut listener=>break r.map_err(|_|"监听任务结束。".into()).and_then(|v|v.map_err(Into::into)),
            Some(c)=rx.recv()=>c,
        };
        match process(host, &mut ui, &portal, command, signal.recv()).await {
            Ok(true) => (),
            Ok(false) => break Ok(()),
            Err(e) => break Err(e),
        }
    };
    shutdown.cancel();
    {
        let mut state = portal.state.lock().expect("portal");
        *state = State {
            closed: true,
            ..Default::default()
        };
    }
    if !listener.is_finished() {
        let _ = listener.await;
    }
    result
}

#[cfg(all(test, feature = "desktop"))]
mod tests {
    use super::*;
    #[test]
    fn pairing_and_replay_are_single_use() {
        let (send, mut rx) = mpsc::channel(1);
        let p = Portal {
            send,
            state: Arc::new(Mutex::new(State {
                pin: "one".into(),
                ..Default::default()
            })),
        };
        let x = p.dispatch("/pair", "", br#""one""#).unwrap();
        let auth = format!("Bearer {}", x["token"].as_str().unwrap());
        assert!(p.dispatch("/pair", "", br#""one""#).is_err());
        assert!(p.dispatch("/state", "", b"{}").is_err());
        let a = br#"{"op":"ask","seq":1}"#;
        assert!(p.dispatch("/run", &auth, a).is_ok());
        assert!(p.dispatch("/ack", &auth, b"1").is_err());
        assert!(p.dispatch("/run", &auth, a).is_err());
        assert!(p.dispatch("/cancel", &auth, b"2").is_err());
        assert!(p.dispatch("/cancel", &auth, b"1").is_ok());
        assert_eq!(rx.try_recv().unwrap().seq, 1);
        p.set(Value::Null);
        assert!(p.dispatch("/run", &auth, a).is_err());
        assert!(rx.try_recv().is_err());
    }
}
