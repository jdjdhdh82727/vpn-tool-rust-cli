
use clap::Arg;
use cli_engine::{
    CommandResult,
    CommandSpec,
    RuntimeCommandSpec,
};
use serde_json::{json, Value};

use crate::auth::{config_paths, require_login};

pub const API_SYSTEM: &str = "vpn-gateway-api";

pub const DEFAULT_API_BASE: &str =
    "https://vpn-gateway-manager.runsite.app";

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

fn arg_value<'a>(
    args: &'a serde_json::Map<String, Value>,
    name: &str,
) -> &'a str {
    args.get(name)
        .and_then(Value::as_str)
        .unwrap_or("")
}

fn resolve_api_base(args: &serde_json::Map<String, Value>) -> String {
    let flag = arg_value(args, "api-base");

    let base = if !flag.trim().is_empty() {
        flag.to_string()
    } else {
        std::env::var("VPN_API_BASE")
            .ok()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| DEFAULT_API_BASE.to_string())
    };

    base.trim_end_matches('/').to_string()
}

fn command_error(
    error: impl ToString,
) -> cli_engine::CliCoreError {
    cli_engine::CliCoreError::message(error.to_string())
}

fn runtime_info(
    config_dir: &std::path::Path,
    api_base: &str,
) -> Value {
    let termux_version = std::env::var("TERMUX_VERSION")
        .unwrap_or_default();

    let shell = std::env::var("SHELL")
        .unwrap_or_default();

    let sysname = std::env::consts::OS;
    let machine = std::env::consts::ARCH;

    let release = sys_info_release();

    json!({
        "cli_version": VERSION,
        "api_base": api_base,
        "option_parser": "clap (Rust)",
        "rust_version": rustc_version(),
        "termux": !termux_version.is_empty(),
        "termux_version": termux_version,
        "shell": shell,
        "sysname": sysname,
        "release": release,
        "machine": machine,
        "config_dir": config_dir.to_string_lossy()
    })
}

fn sys_info_release() -> String {
    #[cfg(target_os = "linux")]
    {
        std::fs::read_to_string("/proc/sys/kernel/osrelease")
            .unwrap_or_default()
            .trim()
            .to_string()
    }

    #[cfg(not(target_os = "linux"))]
    {
        String::new()
    }
}

fn rustc_version() -> String {
    option_env!("RUSTC_VERSION")
        .unwrap_or("unknown")
        .to_string()
}

/// Show runtime and environment details.
pub fn command() -> RuntimeCommandSpec {
    RuntimeCommandSpec::new(
        CommandSpec::new(
            "gnu",
            "Show runtime and environment details",
        )
        .no_auth(true)
        .with_system(API_SYSTEM)
        .with_arg(
            Arg::new("pin")
                .long("pin")
                .value_name("PIN")
                .help("Authentication PIN")
                .num_args(1),
        )
        .with_arg(
            Arg::new("api-base")
                .long("api-base")
                .value_name("URL")
                .help("VPN API base URL")
                .num_args(1),
        ),

        async |_credential, args| {
            let result = (|| -> Result<Value, String> {
                let paths = config_paths()?;

                require_login(
                    &paths,
                    arg_value(&args, "pin"),
                )?;

                let api_base = resolve_api_base(&args);

                Ok(runtime_info(
                    &paths.config_dir,
                    &api_base,
                ))
            })();

            match result {
                Ok(value) => Ok(CommandResult::new(value)),
                Err(error) => Err(command_error(error)),
            }
        },
    )
}
