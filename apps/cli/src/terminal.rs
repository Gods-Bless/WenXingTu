//! The input thread holds no runtime or database reference. An idle read must
//! not force a second Enter on shutdown. Only the writer owns the grant.
use crate::{AppResult, demo::write_answer};
use std::{
    io::{self, BufRead, IsTerminal, Write},
    thread,
    time::Duration,
};
use tokio::sync::{mpsc, oneshot};
use wxt_domain::Phase;
use wxt_engine::{EngineHandle, Ticket};

const MAX_LINE: usize = 16 * 1024;

// Keep one registration for the lifetime of the process. Switching between
// input, model and display must never create a gap in Ctrl+C handling.
#[cfg(unix)]
pub type Interrupt = tokio::signal::unix::Signal;
#[cfg(windows)]
pub type Interrupt = tokio::signal::windows::CtrlC;

pub fn interrupts() -> io::Result<Interrupt> {
    #[cfg(unix)]
    {
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::interrupt())
    }
    #[cfg(windows)]
    {
        tokio::signal::windows::ctrl_c()
    }
}
pub enum Input {
    Line(String),
    Invalid,
    Failed,
}

fn line(r: &mut impl BufRead) -> io::Result<Option<Input>> {
    let mut bytes = Vec::new();
    let mut too_long = false;
    loop {
        let buf = r.fill_buf()?;
        if buf.is_empty() {
            if bytes.is_empty() && !too_long {
                return Ok(None);
            }
            break;
        }
        let newline = buf.iter().position(|b| *b == b'\n');
        let n = newline.unwrap_or(buf.len());
        if bytes.len() + n > MAX_LINE {
            too_long = true;
        }
        if !too_long {
            bytes.extend_from_slice(&buf[..n]);
        }
        r.consume(n + usize::from(newline.is_some()));
        if newline.is_some() {
            break;
        }
    }
    Ok(Some(match String::from_utf8(bytes) {
        Ok(s) if !too_long => Input::Line(s),
        _ => Input::Invalid,
    }))
}

pub struct Terminal {
    lines: mpsc::Receiver<Input>,
    interactive: bool,
}
impl Terminal {
    pub fn start() -> io::Result<Self> {
        let interactive = io::stdin().is_terminal();
        let (tx, lines) = mpsc::channel(1);
        thread::Builder::new()
            .name("wxt-input".into())
            .spawn(move || {
                let mut reader = io::stdin().lock();
                loop {
                    let item = match line(&mut reader) {
                        Ok(Some(value)) => value,
                        Ok(None) => break,
                        Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                        Err(_) => {
                            let _ = tx.blocking_send(Input::Failed);
                            break;
                        }
                    };
                    if tx.blocking_send(item).is_err() {
                        break;
                    }
                }
            })?;
        Ok(Self { lines, interactive })
    }
    pub async fn next(
        &mut self,
        interrupt: &mut Interrupt,
        recording: bool,
    ) -> AppResult<Option<String>> {
        if self.interactive {
            print!(
                "{}",
                if recording {
                    "你〔本机记录中〕　"
                } else {
                    "你　"
                }
            );
            io::stdout().flush()?;
        }
        // An interrupted or rejected line still ends the confirmation window.
        // Return an empty turn so the host drops all pending previews.
        tokio::select! {
            biased;
            stop=interrupt.recv()=>{
                if stop.is_none(){return Err("中断监听已关闭。".into());}
                println!("\n已取消输入。");
                Ok(Some(String::new()))
            }
            input=self.lines.recv()=>match input {
                Some(Input::Line(s))=>Ok(Some(s)),
                Some(Input::Invalid)=>{
                    println!("这行内容太长或编码无效，请重新输入。");
                    Ok(Some(String::new()))
                },
                Some(Input::Failed)=>Err("读取输入失败。".into()),
                None=>Ok(None),
            }
        }
    }
}

pub async fn display(
    h: &EngineHandle,
    ticket: &mut Ticket,
    interrupt: &mut Interrupt,
) -> AppResult<Phase> {
    let delivery = h.claim(&ticket.answer).await?;
    tokio::select! {
        biased;
        _ = interrupt.recv() => {
            ticket.cancel();
            return Ok(h.confirm(delivery.receipt(Some(0))).await?.phase);
        }
        _ = std::future::ready(()) => {}
    }
    let (tx, rx) = oneshot::channel();
    thread::Builder::new()
        .name("wxt-output".into())
        .spawn(move || {
            let result = write_answer(&mut io::stdout(), &delivery);
            let receipt = delivery.receipt(result.as_ref().ok().copied());
            drop(delivery);
            let _ = tx.send((receipt, result));
        })?;
    let wait = async {
        tokio::pin!(rx);
        tokio::select! {
            biased;
            _ = interrupt.recv() => { ticket.cancel(); rx.await }
            result = &mut rx => result,
        }
    };
    let (receipt, result) = tokio::time::timeout(Duration::from_secs(10), wait)
        .await
        .map_err(|_| "终端写入超时，展示范围未知。")?
        .map_err(|_| "终端写入中断。")?;
    let status = h.confirm(receipt).await?;
    result?;
    Ok(status.phase)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invalid_line_does_not_become_a_second_question() {
        let mut input = vec![b'x'; MAX_LINE + 8];
        input.extend_from_slice(b"\n\xff\nok\n");
        let mut reader = std::io::BufReader::with_capacity(3, &input[..]);
        for _ in 0..2 {
            assert!(matches!(line(&mut reader).unwrap(), Some(Input::Invalid)));
        }
        assert!(matches!(line(&mut reader).unwrap(),Some(Input::Line(s)) if s=="ok"));
        assert!(line(&mut reader).unwrap().is_none());
    }
}
