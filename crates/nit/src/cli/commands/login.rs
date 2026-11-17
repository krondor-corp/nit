//! `nit login` — device authorization. Ask the server for a code, send
//! the user to a browser to approve it (signing in there, with whatever
//! providers the server offers), poll until it is approved, and save the
//! key the server minted.

use std::process::Command;
use std::thread::sleep;
use std::time::{Duration, Instant};

use clap::Args;
use nit_api::auth::WhoAmI;
use serde_json::{json, Value};

use crate::cli::client::{Client, ClientError};
use crate::cli::config::{self, Config, ConfigError};
use crate::cli::ctx::{Ctx, CtxError};
use crate::cli::op::{NoOutput, Op};
use crate::cli::ui;

#[derive(Args)]
pub struct Login {
    /// Print the link without trying to open a browser
    #[arg(long)]
    pub no_browser: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum LoginError {
    #[error(transparent)]
    Ctx(#[from] CtxError),
    #[error(transparent)]
    Client(#[from] ClientError),
    #[error(transparent)]
    Config(#[from] ConfigError),
    #[error("the code expired before it was approved: run `nit login` again")]
    Expired,
}

impl Op for Login {
    type Output = NoOutput;
    type Error = LoginError;

    fn run(&self, ctx: &Ctx) -> Result<NoOutput, LoginError> {
        let client = ctx.client()?;

        let grant = client.post_json("/auth/device/code", json!({ "client": hostname() }))?;
        let device_code = field(&grant, "device_code")?;
        let user_code = field(&grant, "user_code")?;
        let link = field(&grant, "verification_uri_complete")?;
        let interval = grant["interval"].as_u64().unwrap_or(2).max(1);
        let expires_in = grant["expires_in"].as_u64().unwrap_or(600);

        ui::progress(&format!(
            "To sign in, open:\n    {}\n  and check the code is {}",
            ui::highlight(link),
            ui::highlight(user_code),
        ));
        if !self.no_browser {
            open_browser(link);
        }
        ui::progress("waiting for you to approve it…");

        let deadline = Instant::now() + Duration::from_secs(expires_in);
        let token = loop {
            if Instant::now() >= deadline {
                return Err(LoginError::Expired);
            }
            sleep(Duration::from_secs(interval));
            let poll =
                client.post_json("/auth/device/token", json!({ "device_code": device_code }))?;
            match poll["status"].as_str() {
                Some("authorization_pending") => continue,
                Some("approved") => break field(&poll, "api_key")?.to_string(),
                _ => return Err(LoginError::Expired),
            }
        };

        let path = config::save(&Config {
            server: Some(client.server().to_string()),
            api_key: Some(token.clone()),
        })?;
        // Prove the key works, and say who it is.
        let me = Client::new(client.server(), Some(token)).call(&WhoAmI {})?;
        ui::success(&format!(
            "logged in to {} as {}, in the workspace {}",
            client.server(),
            ui::highlight(&me.email),
            ui::highlight(&me.workspace),
        ));
        ui::progress(&format!("saved to {}", path.display()));
        Ok(NoOutput)
    }
}

fn field<'a>(value: &'a Value, name: &'static str) -> Result<&'a str, ClientError> {
    value[name].as_str().ok_or(ClientError::Shape(name))
}

/// This machine's name, for naming the key the login mints.
fn hostname() -> String {
    Command::new("hostname")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "unknown device".to_string())
}

/// Best effort: the link is printed either way.
fn open_browser(url: &str) {
    #[cfg(target_os = "macos")]
    let program = "open";
    #[cfg(all(unix, not(target_os = "macos")))]
    let program = "xdg-open";
    #[cfg(windows)]
    let program = "explorer";
    let _ = Command::new(program).arg(url).spawn();
}
