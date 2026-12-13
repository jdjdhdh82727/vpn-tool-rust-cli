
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

fn encode_query(value: &str) -> String {
    let mut encoded = String::new();

    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'_'
            | b'.'
            | b'~' => encoded.push(byte as char),

            _ => {
                encoded.push_str(&format!("%{:02X}", byte));
            }
        }
    }

    encoded
}

fn command_error(
    error: impl ToString,
) -> cli_engine::CliCoreError {
    cli_engine::CliCoreError::message(error.to_string())
}

/// POST /api/vpn/connect?countryCode=XX
pub fn command() -> RuntimeCommandSpec {
    RuntimeCommandSpec::new(
        CommandSpec::new(
            "connect",
            "Run connect for a country",
        )
        .no_auth(true)
        .with_system(API_SYSTEM)
        .with_arg(
            Arg::new("country")
                .short('c')
                .long("country")
                .value_name("CODE")
                .help("Country ISO code")
                .required(true)
                .num_args(1),
        )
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
            let result = async {
                let paths = config_paths()
                    .map_err(command_error)?;

                require_login(
                    &paths,
                    arg_value(&args, "pin"),
                )
                .map_err(command_error)?;

                let country = arg_value(&args, "country");

                if country.trim().is_empty() {
                    return Err(command_error(
                        "Country ISO code is required.",
                    ));
                }

                let country = encode_query(country);
                let base = resolve_api_base(&args);

                let url = format!(
                    "{}/api/vpn/connect?countryCode={}",
                    base,
                    country
                );

                let response = reqwest::Client::new()
                    .post(&url)
                    .send()
                    .await
                    .map_err(command_error)?;

                let status = response.status();

                let body = response
                    .text()
                    .await
                    .map_err(command_error)?;

                let body: Value =
                    serde_json::from_str(&body)
                        .unwrap_or_else(|_| {
                            Value::String(body)
                        });

                Ok::<_, cli_engine::CliCoreError>(
                    CommandResult::new(json!({
                        "status": status.as_u16(),
                        "success": status.is_success(),
                        "country": arg_value(&args, "country"),
                        "body": body
                    }))
                )
            }.await;

            result
        },
    )
}
