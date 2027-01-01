//! Session host shared by the desktop executable and the in-process app.
//! Building with --no-default-features omits the HTTP listener, terminal,
//! signal handlers and external HTTPS executable.
mod chat;
#[cfg(feature = "desktop")]
mod demo;
mod options;
#[cfg(feature = "desktop")]
mod terminal;

type AppResult<T> = Result<T, Box<dyn std::error::Error>>;
pub use chat::{Mobile, MobileService};
#[cfg(feature = "desktop")]
pub use chat::run;
#[cfg(feature = "desktop")]
pub use demo::run as run_demo;
pub use options::Options;

// A phone does not install process-wide signal handlers; cancellation comes
// from the selected turn or from the runtime's own shutdown token instead.
enum Interrupt {
    App,
    #[cfg(all(feature = "desktop", unix))]
    Desktop(tokio::signal::unix::Signal),
    #[cfg(all(feature = "desktop", windows))]
    Desktop(tokio::signal::windows::CtrlC),
}
impl Interrupt {
    async fn recv(&mut self) -> Option<()> {
        match self {
            Self::App => std::future::pending().await,
            #[cfg(feature = "desktop")]
            Self::Desktop(signal) => signal.recv().await,
        }
    }
}
