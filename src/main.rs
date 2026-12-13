
use std::process::ExitCode;

use cli_engine::{BuildInfo, Cli, CliConfig};

mod auth;
mod connect;
mod countries;
mod create;
mod disconnect;
mod gnu;
mod healthz;
mod ip;
mod status;
mod test;

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn build_cli() -> Cli {
    let config = CliConfig::new(
        "vpn-tool",
        "VPN Gateway Manager CLI",
        "vpn-tool",
    )
    .with_build(BuildInfo::new(VERSION))
    .with_module(auth::module())
    .with_command(gnu::command())
    .with_command(healthz::command())
    .with_command(countries::command())
    .with_command(create::command())
    .with_command(connect::command())
    .with_command(disconnect::command())
    .with_command(status::command())
    .with_command(test::command())
    .with_command(ip::command());

    Cli::new(config)
}

#[tokio::main]
async fn main() -> ExitCode {
    build_cli().execute().await
}
