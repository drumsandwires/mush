mod format;
mod repl;
mod version;

use clap::{CommandFactory, Parser};
// #[cfg(target_os = "linux")]
use mush_core::shell::Shell;
use mush_core::wire::zmq::ZmqClient;
use mush_core::{Response, addrs};
use mush_tracing::tracing;

use std::path::PathBuf;

/// mash — Audio shell
#[derive(Parser)]
#[command(version, about)]
struct Cli {
    /// Log level: error, warn, info, debug, trace [default: info]
    #[arg(long, value_name = "LEVEL", default_value = "warn")]
    log_level: tracing::Level,

    /// Log file path [default: ~/.local/share/drumsandwires/<bin>.log]
    #[arg(long, value_name = "PATH")]
    log_file: Option<PathBuf>,

    /// Enable tokio-console on the given port [default: 6669]
    #[arg(long, default_value = "false")]
    tokio_console: bool,

    /// tokio-console port [default: 6669]
    #[arg(long, value_name = "PORT")]
    console_port: Option<u16>,
}

struct MashShell;

impl Shell for MashShell {
    fn name(&self) -> &'static str {
        env!("CARGO_BIN_NAME")
    }
    fn prompt(&self) -> &'static str {
        env!("CARGO_BIN_NAME")
    }
    fn sink_name(&self) -> &'static str {
        concat!(env!("CARGO_BIN_NAME"), "-reedline")
    }
    fn banner(&self) -> String {
        format!(
            "Welcome to {} — Audio shell. Type 'help' for commands.",
            version::short()
        )
    }
    async fn evaluate(&self, client: &mut ZmqClient, input: &str) -> Response {
        repl::evaluate(client, input).await
    }
}

#[tokio::main]
async fn main() {
    let cli = Cli::parse();
    let app_name = Cli::command().get_name().to_owned();

    let config = mush_tracing::resolve_config(
        cli.log_level,
        cli.log_file
            .or_else(|| mush_tracing::default_logfile(&app_name)),
        cli.tokio_console,
        cli.console_port,
    );

    let _guard = mush_tracing::init(config);

    tracing::info!(shell = app_name, version = version::compact(), "starting");
    tracing::debug!(version = version::long(), "full version");

    #[cfg(target_os = "linux")]
    log_alsa::set_error_handler();

    let result =
        mush_core::shell::run(MashShell, addrs::CMD_INPROC, addrs::PUB_INPROC, 44_100).await;

    // before: ....expect("shell exited with error");
    if let Err(e) = result {
        eprintln!("mish: {e}");
        std::process::exit(1);
    }
}
