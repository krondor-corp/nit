//! [`Relay`] — the web app's way in: a port on loopback, relayed to the
//! daemon's socket, for whoever holds its token.
//!
//! The daemon listens on its socket and nothing else. A browser can't
//! open a socket, so `nit web` listens on a loopback port and passes each
//! request on. The port is open to anything on the machine, so it asks
//! for the token it made: in the link it prints (exchanged for a cookie
//! at once, so the link's token leaves the address bar), then in that
//! cookie. One request per connection: each is checked, and none rides
//! on a connection another opened.
//!
//! A browser on another machine reaches the port the way any loopback
//! link of a Rex terminal is reached: `rex open` (or `$BROWSER`, which a
//! Rex terminal sets to it) forwards it to the Rex client first.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;

use rand::Rng;

/// The cookie the token is kept in, once the link is opened.
const COOKIE: &str = "nit_web";
/// The longest request head taken: nit's are a few hundred bytes.
const MAX_HEAD: usize = 64 * 1024;

pub struct Relay {
    listener: TcpListener,
    socket: PathBuf,
    token: Arc<str>,
}

impl Relay {
    /// Listen on `port` of 127.0.0.1 (a free one for 0), for the daemon
    /// on `socket`, with a token of its own.
    pub fn bind(port: u16, socket: &Path) -> io::Result<Self> {
        let listener = TcpListener::bind(("127.0.0.1", port))?;
        let bytes: [u8; 32] = rand::rng().random();
        let token: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
        Ok(Self {
            listener,
            socket: socket.to_path_buf(),
            token: token.into(),
        })
    }

    /// What to open: the app, with the token.
    pub fn link(&self) -> io::Result<String> {
        let port = self.listener.local_addr()?.port();
        Ok(format!("http://localhost:{port}/?token={}", self.token))
    }

    /// Relay each connection, on a thread of its own, until killed.
    pub fn serve(self) -> io::Result<()> {
        for client in self.listener.incoming() {
            let Ok(client) = client else { continue };
            let socket = self.socket.clone();
            let token = self.token.clone();
            thread::spawn(move || {
                if let Err(e) = relay(client, &socket, &token) {
                    eprintln!("nit web: {e}");
                }
            });
        }
        Ok(())
    }
}

/// One request: checked, then passed to the daemon and its answer back.
fn relay(client: TcpStream, socket: &Path, token: &str) -> io::Result<()> {
    let mut reader = BufReader::new(client.try_clone()?);
    let head = read_head(&mut reader)?;
    let mut client = client;
    match admit(&head, token) {
        Admit::Refuse => {
            return respond(
                &mut client,
                "401 Unauthorized",
                &[("Content-Type", "text/plain; charset=utf-8")],
                "Open the link `nit web` printed: this port asks for its token.\n",
            )
        }
        Admit::Exchange { location } => {
            let cookie = format!("{COOKIE}={token}; Path=/; HttpOnly; SameSite=Strict");
            return respond(
                &mut client,
                "303 See Other",
                &[("Location", &location), ("Set-Cookie", &cookie)],
                "",
            );
        }
        Admit::Pass => {}
    }

    let mut daemon = UnixStream::connect(socket)?;
    daemon.write_all(forwarded(&head).as_bytes())?;
    // What the client sends after the head (a body) goes on as it comes;
    // what the daemon answers comes back until it closes.
    let mut upstream = daemon.try_clone()?;
    let body = thread::spawn(move || {
        let _ = io::copy(&mut reader, &mut upstream);
        let _ = upstream.shutdown(Shutdown::Write);
    });
    io::copy(&mut daemon, &mut client)?;
    let _ = client.shutdown(Shutdown::Both);
    let _ = body.join();
    Ok(())
}

/// A request's head: its first line and headers, without the blank line.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Head {
    method: String,
    target: String,
    version: String,
    headers: Vec<(String, String)>,
}

impl Head {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

fn read_head(reader: &mut impl BufRead) -> io::Result<Head> {
    let bad = |why: &str| io::Error::new(io::ErrorKind::InvalidData, why.to_string());
    let mut lines = Vec::new();
    let mut taken = 0;
    loop {
        let mut line = String::new();
        let read = reader.read_line(&mut line)?;
        taken += read;
        if read == 0 || taken > MAX_HEAD {
            return Err(bad("the request's head ended early or ran too long"));
        }
        let line = line.trim_end_matches(['\r', '\n']).to_string();
        if line.is_empty() {
            break;
        }
        lines.push(line);
    }
    let mut first = lines
        .first()
        .ok_or_else(|| bad("no request line"))?
        .split(' ');
    let (Some(method), Some(target), Some(version)) = (first.next(), first.next(), first.next())
    else {
        return Err(bad("not an HTTP request line"));
    };
    let headers = lines[1..]
        .iter()
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.trim().to_string(), value.trim().to_string()))
        .collect();
    Ok(Head {
        method: method.to_string(),
        target: target.to_string(),
        version: version.to_string(),
        headers,
    })
}

#[derive(Debug, PartialEq, Eq)]
enum Admit {
    /// Its cookie holds the token.
    Pass,
    /// The link, with the token: set the cookie and go to `location`.
    Exchange {
        location: String,
    },
    Refuse,
}

fn admit(head: &Head, token: &str) -> Admit {
    let (path, query) = head
        .target
        .split_once('?')
        .unwrap_or((head.target.as_str(), ""));
    let mut linked = false;
    let rest: Vec<&str> = query
        .split('&')
        .filter(|pair| !pair.is_empty())
        .filter(|pair| match pair.strip_prefix("token=") {
            Some(given) => {
                linked |= same(given, token);
                false
            }
            None => true,
        })
        .collect();
    if linked && head.method == "GET" {
        let location = match rest.is_empty() {
            true => path.to_string(),
            false => format!("{path}?{}", rest.join("&")),
        };
        return Admit::Exchange { location };
    }
    let cookie = head
        .header("Cookie")
        .into_iter()
        .flat_map(|cookies| cookies.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .any(|(name, value)| name == COOKIE && same(value, token));
    match cookie {
        true => Admit::Pass,
        false => Admit::Refuse,
    }
}

/// Whether `given` is the token, taking as long whatever it is.
fn same(given: &str, token: &str) -> bool {
    given.len() == token.len()
        && given
            .bytes()
            .zip(token.bytes())
            .fold(0, |differ, (a, b)| differ | (a ^ b))
            == 0
}

/// The head as the daemon gets it: one request on the connection, and
/// without the cookie, which is the relay's and not the daemon's.
fn forwarded(head: &Head) -> String {
    let mut out = format!("{} {} {}\r\n", head.method, head.target, head.version);
    for (name, value) in &head.headers {
        let hop = ["connection", "keep-alive", "cookie", "upgrade"]
            .iter()
            .any(|hop| name.eq_ignore_ascii_case(hop));
        if !hop {
            out.push_str(&format!("{name}: {value}\r\n"));
        }
    }
    out.push_str("Connection: close\r\n\r\n");
    out
}

fn respond(
    client: &mut TcpStream,
    status: &str,
    headers: &[(&str, &str)],
    body: &str,
) -> io::Result<()> {
    let mut out = format!("HTTP/1.1 {status}\r\n");
    for (name, value) in headers {
        out.push_str(&format!("{name}: {value}\r\n"));
    }
    out.push_str(&format!(
        "Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    ));
    client.write_all(out.as_bytes())?;
    client.flush()?;
    let mut rest = [0u8; 1024];
    let _ = client.shutdown(Shutdown::Write);
    // What the client still sends is read and dropped, so it sees the
    // answer rather than a reset.
    while matches!(client.read(&mut rest), Ok(n) if n > 0) {}
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    const TOKEN: &str = "ab12";

    fn head(text: &str) -> Head {
        read_head(&mut Cursor::new(text.as_bytes())).unwrap()
    }

    #[test]
    fn the_link_trades_its_token_for_a_cookie_and_drops_it_from_the_address() {
        let linked = head("GET /?token=ab12 HTTP/1.1\r\nHost: localhost:4180\r\n\r\n");
        assert_eq!(
            admit(&linked, TOKEN),
            Admit::Exchange {
                location: "/".into()
            }
        );
        let deep = head("GET /w/app/main?tab=threads&token=ab12 HTTP/1.1\r\n\r\n");
        assert_eq!(
            admit(&deep, TOKEN),
            Admit::Exchange {
                location: "/w/app/main?tab=threads".into()
            }
        );
    }

    #[test]
    fn the_cookie_lets_a_request_through_and_nothing_else_does() {
        let kept = head("POST /rpc HTTP/1.1\r\nCookie: theme=dark; nit_web=ab12\r\n\r\n");
        assert_eq!(admit(&kept, TOKEN), Admit::Pass);
        for refused in [
            "POST /rpc HTTP/1.1\r\n\r\n",
            "POST /rpc HTTP/1.1\r\nCookie: nit_web=ab13\r\n\r\n",
            "POST /rpc HTTP/1.1\r\nCookie: nit_web=ab1\r\n\r\n",
            // The token in the address is taken only to open the app.
            "POST /rpc?token=ab12 HTTP/1.1\r\n\r\n",
            "GET /?token=wrong HTTP/1.1\r\n\r\n",
        ] {
            assert_eq!(admit(&head(refused), TOKEN), Admit::Refuse, "{refused}");
        }
    }

    #[test]
    fn the_daemon_gets_one_request_without_the_relay_s_cookie() {
        let browser = head(
            "POST /rpc HTTP/1.1\r\nHost: localhost:4180\r\nOrigin: http://localhost:4180\r\n\
             Cookie: nit_web=ab12\r\nConnection: keep-alive\r\nContent-Length: 2\r\n\r\n",
        );
        let sent = forwarded(&browser);
        assert_eq!(
            sent,
            "POST /rpc HTTP/1.1\r\nHost: localhost:4180\r\nOrigin: http://localhost:4180\r\n\
             Content-Length: 2\r\nConnection: close\r\n\r\n"
        );
    }

    #[test]
    fn a_head_that_never_ends_is_not_a_request() {
        assert!(read_head(&mut Cursor::new(
            b"GET / HTTP/1.1\r\nHost: x\r\n".as_slice()
        ))
        .is_err());
    }
}
