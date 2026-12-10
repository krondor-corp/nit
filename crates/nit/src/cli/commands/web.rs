//! `nit web` — the web app, in the browser of whoever is at the terminal.

use std::io;
use std::process::{Command, Stdio};

use clap::Args;

use crate::browser::Browser;
use crate::cli::op::{NoOutput, Op};
use crate::context::{AppCtx, ContextError, Ctx};
use crate::web::{Relay, Tunnel};

/// The web app: workers and their threads, in your browser (until
/// stopped)
#[derive(Args, Debug, Clone)]
pub struct Web {
    /// The loopback port to listen on; a free one if not given
    #[arg(long, default_value_t = 0)]
    pub port: u16,
    /// Answer at this address too: a tunnel to the port, such as
    /// `tailscale serve --https=8443 http://127.0.0.1:PORT`. Without it,
    /// only loopback names are answered
    #[arg(long, value_name = "https://NAME[:PORT]")]
    pub url: Option<Tunnel>,
    /// Print the link, and open no browser
    #[arg(long)]
    pub no_open: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum WebError {
    #[error(transparent)]
    Context(#[from] ContextError),
    #[error("could not listen on loopback: {0}")]
    Listen(io::Error),
}

impl Op for Web {
    type Context = Ctx;
    type Error = WebError;
    type Output = NoOutput;

    /// The daemon, started if need be, and serving this nit's procedures:
    /// the app calls them.
    fn build_context(&self, app: AppCtx) -> Result<Ctx, WebError> {
        Ok(Ctx::connect(app)?)
    }

    fn run(&self, ctx: Ctx) -> Result<NoOutput, WebError> {
        let relay = Relay::bind(self.port, ctx.paths.socket(), self.url.clone())
            .map_err(WebError::Listen)?;
        let link = relay.link().map_err(WebError::Listen)?;
        if let Some(tunnel) = &self.url {
            let port = relay.port().map_err(WebError::Listen)?;
            eprintln!(
                "nit web: warning: serving beyond loopback, at {}: whoever reaches \
                 it with the link is this account's nit.",
                tunnel.origin()
            );
            if !tunnel.secure() {
                eprintln!("nit web: warning: and over plain http, token and all.");
            }
            eprintln!("nit web: the tunnel goes to http://127.0.0.1:{port}");
        }
        eprintln!("nit web: {link}");
        eprintln!("(the link holds this run's token; Ctrl-C stops it)");
        if !self.no_open {
            open(&link);
        }
        relay.serve().map_err(WebError::Listen)?;
        Ok(NoOutput)
    }
}

/// The link in the browser here, as the TUI opens a PR: said, not fatal,
/// when there is none or it fails.
fn open(link: &str) {
    let Some(browser) = Browser::here() else {
        eprintln!("nit web: no browser here: open the link yourself");
        return;
    };
    let words = browser.command(link);
    let opened = Command::new(&words[0])
        .args(&words[1..])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    if let Err(e) = opened {
        eprintln!(
            "nit web: could not run {}: {e}: open the link yourself",
            words[0]
        );
    }
}
