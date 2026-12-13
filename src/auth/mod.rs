
use clap::Arg;
use cli_engine::{
    CommandResult,
    CommandSpec,
    GroupSpec,
    Module,
    RuntimeCommandSpec,
    RuntimeGroupSpec,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

pub const AUTH_PROVIDER_NAME: &str = "vpn-tool";

const AUTH_FILE: &str = "auth.json";
const SESSION_FILE: &str = "session";

#[derive(Debug, Serialize, Deserialize)]
pub struct AuthRecord {
    pub version: u32,
    pub pin_hash: String,
    pub pin_id: String,
}

#[derive(Debug, Clone)]
pub struct ConfigPaths {
    pub config_dir: PathBuf,
    pub auth_file: PathBuf,
    pub session_file: PathBuf,
}

pub fn config_paths() -> Result<ConfigPaths, String> {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .ok_or_else(|| "Could not determine home directory".to_string())?;

    let config_dir = home.join(".vpn-tool");

    Ok(ConfigPaths {
        auth_file: config_dir.join(AUTH_FILE),
        session_file: config_dir.join(SESSION_FILE),
        config_dir,
    })
}

fn ensure_config_dir(path: &Path) -> Result<(), String> {
    fs::create_dir_all(path).map_err(|e| e.to_string())?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        fs::set_permissions(
            path,
            fs::Permissions::from_mode(0o700),
        )
        .map_err(|e| e.to_string())?;
    }

    Ok(())
}

fn set_private_file(path: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        fs::set_permissions(
            path,
            fs::Permissions::from_mode(0o600),
        )
        .map_err(|e| e.to_string())?;
    }

    Ok(())
}

fn sha256_hex(value: &str) -> String {
    let hash = Sha256::digest(value.as_bytes());

    hash.iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn make_record(pin: &str) -> AuthRecord {
    let hash = sha256_hex(pin);
    let id_hash = sha256_hex(&format!("pin-id:{hash}"));

    AuthRecord {
        version: 1,
        pin_hash: hash,
        pin_id: id_hash[..16].to_string(),
    }
}

fn load_auth(path: &Path) -> Option<AuthRecord> {
    let data = fs::read_to_string(path).ok()?;
    serde_json::from_str(&data).ok()
}

fn save_auth(path: &Path, pin: &str) -> Result<AuthRecord, String> {
    let record = make_record(pin);

    let data = serde_json::to_vec_pretty(&record)
        .map_err(|e| e.to_string())?;

    fs::write(path, data).map_err(|e| e.to_string())?;

    set_private_file(path)?;

    Ok(record)
}

fn is_registered(path: &Path) -> bool {
    path.is_file()
}

fn is_logged_in(path: &Path) -> bool {
    fs::read_to_string(path)
        .map(|value| value.trim() == "logged_in")
        .unwrap_or(false)
}

fn set_session(path: &Path, value: &str) -> Result<(), String> {
    fs::write(path, value).map_err(|e| e.to_string())?;
    set_private_file(path)
}

fn remove_file_ignore_missing(path: &Path) -> Result<(), String> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

fn ask_line(prompt: &str) -> Result<String, String> {
    print!("{prompt}");
    io::stdout().flush().map_err(|e| e.to_string())?;

    let mut value = String::new();

    io::stdin()
        .read_line(&mut value)
        .map_err(|e| e.to_string())?;

    Ok(value.trim_end_matches(&['\r', '\n'][..]).to_string())
}

fn resolve_new_pin(
    pin: &str,
    confirm_flag: &str,
    pin_prompt: &str,
    confirm_prompt: &str,
) -> Result<String, String> {
    let has_pin_flag = !pin.trim().is_empty();

    let pin = if has_pin_flag {
        pin.to_string()
    } else {
        ask_line(pin_prompt)?
    };

    if pin.is_empty() {
        return Err("PIN cannot be empty.".into());
    }

    let has_confirm_flag = !confirm_flag.trim().is_empty();

    let confirm = if has_confirm_flag {
        confirm_flag.to_string()
    } else if !has_pin_flag {
        ask_line(confirm_prompt)?
    } else {
        return Ok(pin);
    };

    if pin != confirm {
        return Err("PINs do not match.".into());
    }

    Ok(pin)
}

fn arg_value<'a>(args: &'a serde_json::Map<String, Value>, name: &str) -> &'a str {
    args.get(name)
        .and_then(Value::as_str)
        .unwrap_or("")
}

fn verify_pin(
    path: &Path,
    supplied_pin: &str,
    prompt: &str,
) -> bool {
    let pin = if supplied_pin.trim().is_empty() {
        match ask_line(prompt) {
            Ok(value) => value,
            Err(_) => return false,
        }
    } else {
        supplied_pin.to_string()
    };

    if pin.is_empty() {
        return false;
    }

    match load_auth(path) {
        Some(record) => sha256_hex(&pin) == record.pin_hash,
        None => false,
    }
}

pub fn require_login(
    paths: &ConfigPaths,
    flag_pin: &str,
) -> Result<(), String> {
    if !is_registered(&paths.auth_file) {
        return Err(
            "Not registered. Run: vpn-tool auth register".into(),
        );
    }

    if is_logged_in(&paths.session_file) {
        return Ok(());
    }

    if !flag_pin.trim().is_empty() {
        if !verify_pin(
            &paths.auth_file,
            flag_pin,
            "Enter PIN: ",
        ) {
            return Err("Invalid PIN.".into());
        }

        ensure_config_dir(&paths.config_dir)?;
        set_session(&paths.session_file, "logged_in")?;

        return Ok(());
    }

    Err("Not logged in. Run: vpn-tool auth login".into())
}

fn command_error(
    error: impl ToString,
) -> cli_engine::CliCoreError {
    cli_engine::CliCoreError::message(error.to_string())
}

fn string_arg(
    name: &'static str,
    description: &'static str,
) -> Arg {
    Arg::new(name)
        .long(name)
        .value_name("VALUE")
        .help(description)
        .num_args(1)
}

// ============================================================
// REGISTER
// ============================================================

fn register_command() -> RuntimeCommandSpec {
    RuntimeCommandSpec::new(
        CommandSpec::new("register", "Register a new PIN")
            .no_auth(true)
            .with_system(AUTH_PROVIDER_NAME)
            .with_arg(string_arg("pin", "PIN value"))
            .with_arg(string_arg("confirm-pin", "Confirm PIN value")),
        async |_credential, args| {
            let result = (|| -> Result<Value, String> {
                let paths = config_paths()?;

                if is_registered(&paths.auth_file) {
                    return Err("Error: PIN already registered.".into());
                }

                let pin = resolve_new_pin(
                    arg_value(&args, "pin"),
                    arg_value(&args, "confirm-pin"),
                    "Enter new PIN: ",
                    "Confirm new PIN: ",
                )?;

                ensure_config_dir(&paths.config_dir)?;

                let record = save_auth(&paths.auth_file, &pin)?;

                set_session(
                    &paths.session_file,
                    "logged_out",
                )?;

                Ok(json!({
                    "message": "PIN registered successfully.",
                    "pin_id": record.pin_id,
                    "next": "vpn-tool auth login"
                }))
            })();

            match result {
                Ok(value) => Ok(CommandResult::new(value)),
                Err(error) => Err(command_error(error)),
            }
        },
    )
}

// ============================================================
// LOGIN
// ============================================================

fn login_command() -> RuntimeCommandSpec {
    RuntimeCommandSpec::new(
        CommandSpec::new("login", "Login with PIN")
            .no_auth(true)
            .with_system(AUTH_PROVIDER_NAME)
            .with_arg(string_arg("pin", "PIN value")),
        async |_credential, args| {
            let result = (|| -> Result<Value, String> {
                let paths = config_paths()?;

                if !is_registered(&paths.auth_file) {
                    return Err(
                        "Error: No PIN registered. Run: vpn-tool auth register".into(),
                    );
                }

                if !verify_pin(
                    &paths.auth_file,
                    arg_value(&args, "pin"),
                    "Enter PIN: ",
                ) {
                    return Err("Error: Invalid PIN.".into());
                }

                ensure_config_dir(&paths.config_dir)?;

                set_session(
                    &paths.session_file,
                    "logged_in",
                )?;

                Ok(json!({
                    "message": "Login successful.",
                    "logged_in": true
                }))
            })();

            match result {
                Ok(value) => Ok(CommandResult::new(value)),
                Err(error) => Err(command_error(error)),
            }
        },
    )
}

// ============================================================
// LOGOUT
// ============================================================

fn logout_command() -> RuntimeCommandSpec {
    RuntimeCommandSpec::new(
        CommandSpec::new("logout", "Logout")
            .no_auth(true)
            .with_system(AUTH_PROVIDER_NAME)
            .with_arg(string_arg("pin", "PIN value")),
        async |_credential, args| {
            let result = (|| -> Result<Value, String> {
                let paths = config_paths()?;

                if !is_registered(&paths.auth_file) {
                    return Err("Error: No PIN registered.".into());
                }

                if !verify_pin(
                    &paths.auth_file,
                    arg_value(&args, "pin"),
                    "Enter PIN: ",
                ) {
                    return Err("Error: Invalid PIN.".into());
                }

                remove_file_ignore_missing(
                    &paths.session_file,
                )?;

                Ok(json!({
                    "message": "Logout successful.",
                    "logged_in": false
                }))
            })();

            match result {
                Ok(value) => Ok(CommandResult::new(value)),
                Err(error) => Err(command_error(error)),
            }
        },
    )
}

// ============================================================
// STATUS
// ============================================================

fn status_command() -> RuntimeCommandSpec {
    RuntimeCommandSpec::new(
        CommandSpec::new("status", "Show authentication status")
            .no_auth(true)
            .with_system(AUTH_PROVIDER_NAME),
        async |_credential, _args| {
            let result = (|| -> Result<Value, String> {
                let paths = config_paths()?;

                let registered = is_registered(&paths.auth_file);
                let logged_in = is_logged_in(&paths.session_file);

                let pin_id = if registered {
                    load_auth(&paths.auth_file)
                        .map(|record| record.pin_id)
                } else {
                    None
                };

                Ok(json!({
                    "registered": registered,
                    "pin_id": pin_id,
                    "logged_in": logged_in
                }))
            })();

            match result {
                Ok(value) => Ok(CommandResult::new(value)),
                Err(error) => Err(command_error(error)),
            }
        },
    )
}

// ============================================================
// RESET
// ============================================================

fn reset_command() -> RuntimeCommandSpec {
    RuntimeCommandSpec::new(
        CommandSpec::new("reset", "Reset PIN")
            .no_auth(true)
            .with_system(AUTH_PROVIDER_NAME)
            .with_arg(string_arg("pin", "New PIN value"))
            .with_arg(string_arg("confirm-pin", "Confirm new PIN")),
        async |_credential, args| {
            let result = (|| -> Result<Value, String> {
                let paths = config_paths()?;

                if !is_registered(&paths.auth_file) {
                    return Err("Error: No PIN registered.".into());
                }

                if !verify_pin(
                    &paths.auth_file,
                    "",
                    "Enter current PIN: ",
                ) {
                    return Err("Error: Invalid current PIN.".into());
                }

                let pin = resolve_new_pin(
                    arg_value(&args, "pin"),
                    arg_value(&args, "confirm-pin"),
                    "Enter new PIN: ",
                    "Confirm new PIN: ",
                )?;

                ensure_config_dir(&paths.config_dir)?;

                let record = save_auth(
                    &paths.auth_file,
                    &pin,
                )?;

                remove_file_ignore_missing(
                    &paths.session_file,
                )?;

                Ok(json!({
                    "message": "PIN reset successfully.",
                    "pin_id": record.pin_id,
                    "logged_in": false
                }))
            })();

            match result {
                Ok(value) => Ok(CommandResult::new(value)),
                Err(error) => Err(command_error(error)),
            }
        },
    )
}

// ============================================================
// REMOVE
// ============================================================

fn remove_command() -> RuntimeCommandSpec {
    RuntimeCommandSpec::new(
        CommandSpec::new("remove", "Remove authentication")
            .no_auth(true)
            .with_system(AUTH_PROVIDER_NAME)
            .with_arg(string_arg("pin", "PIN value")),
        async |_credential, args| {
            let result = (|| -> Result<Value, String> {
                let paths = config_paths()?;

                if !is_registered(&paths.auth_file) {
                    return Err("Error: No PIN registered.".into());
                }

                if !verify_pin(
                    &paths.auth_file,
                    arg_value(&args, "pin"),
                    "Enter PIN: ",
                ) {
                    return Err("Error: Invalid PIN.".into());
                }

                remove_file_ignore_missing(
                    &paths.auth_file,
                )?;

                remove_file_ignore_missing(
                    &paths.session_file,
                )?;

                Ok(json!({
                    "message": "Authentication removed.",
                    "registered": false
                }))
            })();

            match result {
                Ok(value) => Ok(CommandResult::new(value)),
                Err(error) => Err(command_error(error)),
            }
        },
    )
}

// ============================================================
// AUTH MODULE
// ============================================================

pub fn module() -> Module {
    Module::new("VPN Authentication", |_context| {
        RuntimeGroupSpec::new(
            GroupSpec::new(
                "auth",
                "Manage local PIN authentication",
            ),
        )
        .with_command(register_command())
        .with_command(login_command())
        .with_command(logout_command())
        .with_command(status_command())
        .with_command(reset_command())
        .with_command(remove_command())
    })
}
