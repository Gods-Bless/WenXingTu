//! Desktop host. Only an explicitly authorized chat or check may contact DeepSeek.
mod chat;
mod demo;
mod options;
mod terminal;

use std::{error::Error, ffi::OsString, process::ExitCode};

type AppResult<T> = Result<T, Box<dyn Error>>;
const HELP: &str = include_str!("../../../resources/locales/zh-CN-help.txt");

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    // Never echo a bad command line, provider response or panic payload.
    std::panic::set_hook(Box::new(|_| {
        eprintln!("问星图遇到内部错误，本次操作已中止。")
    }));
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let result = match args.as_slice() {
        [a] if a == "--version" || a == "-V" => {
            println!("wenxingtu {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        [] => {
            println!("{HELP}");
            return ExitCode::SUCCESS;
        }
        [a] if a == "--help" || a == "-h" => {
            println!("{HELP}");
            return ExitCode::SUCCESS;
        }
        [a] if a == "demo" => demo::run(false).await,
        [a, b] if a == "demo" && b == "cancel" => demo::run(true).await,
        [mode, rest @ ..] if mode == "chat" || mode == "check" || mode == "web" => {
            let web = mode == "web";
            // A directory alone is not a model choice or permission to send.
            // Incomplete online options must still fail, never fall back.
            let offline;
            let rest =
                if web && (rest.is_empty() || matches!(rest, [flag, _] if flag == "--data-dir")) {
                    offline = [vec![OsString::from("--offline")], rest.to_vec()].concat();
                    &offline[..]
                } else {
                    rest
                };
            match options::Options::parse(rest, mode == "check") {
                Ok(settings) => chat::run(settings, web).await,
                Err(message) => {
                    eprintln!("{message}\n{HELP}");
                    return ExitCode::from(2);
                }
            }
        }
        _ => {
            eprintln!("{HELP}");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("问星图未完成本次操作。{err}");
            ExitCode::FAILURE
        }
    }
}
