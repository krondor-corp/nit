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
//! Rex terminal sets to it) forwards it to the Rex client first. Or
//! through a tunnel to the port (`tailscale serve`), at an address it is
//! told ([`Tunnel`]): it answers no other name, and says why.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::Arc;
use std::thread;

use rand::Rng;

/// The cookie the token is kept in, once the link is opened.
const COOKIE: &str = "nit_web";
/// The longest request head taken: nit's are a few hundred bytes.
const MAX_HEAD: usize = 64 * 1024;

/// An address beyond loopback the port is also reached at: a tunnel to
/// it, such as `tailscale serve`, which passes on the name it was asked
/// for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tunnel {
    /// As a browser sends it in `Origin`: `https://name[:port]`.
    origin: String,
    /// As a browser sends it in `Host`: `name[:port]`.
    host: String,
    secure: bool,
}

impl Tunnel {
    pub fn origin(&self) -> &str {
        &self.origin
    }

    pub fn secure(&self) -> bool {
        self.secure
    }
}

impl FromStr for Tunnel {
    type Err = String;

    /// `http(s)://name[:port]`, without a path: a port a scheme implies
    /// is dropped, as browsers drop it.
    fn from_str(url: &str) -> Result<Self, String> {
        let bad = || format!("{url}: give the tunnel's address as https://NAME[:PORT]");
        let (scheme, rest) = url.split_once("://").ok_or_else(bad)?;
        let scheme = scheme.to_ascii_lowercase();
        let implied = match scheme.as_str() {
            "https" => ":443",
            "http" => ":80",
            _ => return Err(bad()),
        };
        let host = rest.strip_suffix('/').unwrap_or(rest).to_ascii_lowercase();
        if host.is_empty() || host.contains(['/', '?', '#', '@', ' ']) {
            return Err(bad());
        }
        let host = host.strip_suffix(implied).unwrap_or(&host).to_string();
        Ok(Self {
            origin: format!("{scheme}://{host}"),
            secure: scheme == "https",
            host,
        })
    }
}

pub struct Relay {
    listener: TcpListener,
    socket: PathBuf,
    token: Arc<str>,
    tunnel: Option<Arc<Tunnel>>,
}

impl Relay {
    /// Listen on `port` of 127.0.0.1 (a free one for 0), for the daemon
    /// on `socket`, with a token of its own; and answer at `tunnel` too,
    /// if given.
    pub fn bind(port: u16, socket: &Path, tunnel: Option<Tunnel>) -> io::Result<Self> {
        let listener = TcpListener::bind(("127.0.0.1", port))?;
        let bytes: [u8; 32] = rand::rng().random();
        let token: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
        Ok(Self {
            listener,
            socket: socket.to_path_buf(),
            token: token.into(),
            tunnel: tunnel.map(Arc::new),
        })
    }

    /// The port it listens on.
    pub fn port(&self) -> io::Result<u16> {
        Ok(self.listener.local_addr()?.port())
    }

    /// What to open: the app, with the token, at the tunnel if there is
    /// one.
    pub fn link(&self) -> io::Result<String> {
        let at = match &self.tunnel {
            Some(tunnel) => tunnel.origin.clone(),
            None => format!("http://localhost:{}", self.port()?),
        };
        Ok(format!("{at}/?token={}", self.token))
    }

    /// Relay each connection, on a thread of its own, until killed.
    pub fn serve(self) -> io::Result<()> {
        for client in self.listener.incoming() {
            let Ok(client) = client else { continue };
            let socket = self.socket.clone();
            let token = self.token.clone();
            let tunnel = self.tunnel.clone();
            thread::spawn(move || {
                if let Err(e) = relay(client, &socket, &token, tunnel.as_deref()) {
                    eprintln!("nit web: {e}");
                }
            });
        }
        Ok(())
    }
}

/// One request: checked, then passed to the daemon and its answer back.
fn relay(client: TcpStream, socket: &Path, token: &str, tunnel: Option<&Tunnel>) -> io::Result<()> {
    let mut reader = BufReader::new(client.try_clone()?);
    let head = read_head(&mut reader)?;
    let mut client = client;
    let via = match reach(&head, tunnel) {
        Ok(via) => via,
        Err(why) => {
            return respond(
                &mut client,
                "403 Forbidden",
                &[("Content-Type", "text/plain; charset=utf-8")],
                &why,
            )
        }
    };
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
            let secure = match via {
                Via::Tunnel => tunnel.is_some_and(Tunnel::secure),
                Via::Loopback => false,
            };
            let cookie = format!(
                "{COOKIE}={token}; Path=/; HttpOnly; SameSite=Strict{}",
                if secure { "; Secure" } else { "" }
            );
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
    daemon.write_all(forwarded(&head, via).as_bytes())?;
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

/// How a request reached the port.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Via {
    /// At a loopback name: the daemon checks it as it is.
    Loopback,
    /// Through the tunnel, from the app's own page there.
    Tunnel,
}

/// How a request came, or why it is not answered: a name the port was
/// not told it is reached at (another page's, rebound to it), or a page
/// at the tunnel that is not the app's.
fn reach(head: &Head, tunnel: Option<&Tunnel>) -> Result<Via, String> {
    let host = head.header("Host").unwrap_or_default();
    if loopback(host) {
        return Ok(Via::Loopback);
    }
    let Some(tunnel) = tunnel else {
        return Err(format!(
            "`nit web` answers at loopback only, and this came for {host}. To \
             serve it through a tunnel to its port (`tailscale serve`), start \
             it with `--url` and the tunnel's address.\n"
        ));
    };
    if !host.eq_ignore_ascii_case(&tunnel.host) {
        return Err(format!(
            "`nit web` answers at loopback and {} only.\n",
            tunnel.origin
        ));
    }
    let site = head.header("Sec-Fetch-Site");
    let origin = head.header("Origin");
    let own = site.is_none_or(|site| site == "same-origin" || site == "none")
        && origin.is_none_or(|origin| origin.eq_ignore_ascii_case(&tunnel.origin));
    match own {
        true => Ok(Via::Tunnel),
        false => Err("only nit's own pages may call nit\n".to_string()),
    }
}

/// `localhost`, `127.0.0.1` or `[::1]`, with any port.
fn loopback(host: &str) -> bool {
    let name = match host.strip_prefix('[') {
        Some(rest) => rest.split(']').next().unwrap_or_default(),
        None => host.split(':').next().unwrap_or_default(),
    };
    matches!(name, "localhost" | "127.0.0.1" | "::1")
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
/// without the cookie, which is the relay's and not the daemon's. What
/// came through the tunnel the relay has checked as the daemon checks
/// loopback, so it goes on as the app's page on loopback.
fn forwarded(head: &Head, via: Via) -> String {
    let mut out = format!("{} {} {}\r\n", head.method, head.target, head.version);
    for (name, value) in &head.headers {
        let hop = ["connection", "keep-alive", "cookie", "upgrade"]
            .iter()
            .any(|hop| name.eq_ignore_ascii_case(hop));
        let value = match via {
            Via::Tunnel if name.eq_ignore_ascii_case("host") => "localhost",
            Via::Tunnel if name.eq_ignore_ascii_case("origin") => "http://localhost",
            _ => value.as_str(),
        };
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
    use std::os::unix::net::UnixListener;
    use std::sync::mpsc;
    use std::time::Duration;

    use tempfile::TempDir;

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
        let sent = forwarded(&browser, Via::Loopback);
        assert_eq!(
            sent,
            "POST /rpc HTTP/1.1\r\nHost: localhost:4180\r\nOrigin: http://localhost:4180\r\n\
             Content-Length: 2\r\nConnection: close\r\n\r\n"
        );
    }

    fn tunnel() -> Tunnel {
        "https://box.tail1.ts.net:8443/".parse().unwrap()
    }

    #[test]
    fn a_tunnel_s_address_is_taken_as_a_browser_will_send_it() {
        let at = tunnel();
        assert_eq!(at.origin(), "https://box.tail1.ts.net:8443");
        assert!(at.secure());
        let plain: Tunnel = "HTTPS://Box.tail1.ts.net:443".parse().unwrap();
        assert_eq!(plain.origin(), "https://box.tail1.ts.net");
        for bad in [
            "box.ts.net",
            "ftp://box",
            "https://",
            "https://box/app",
            "https://u@box",
        ] {
            assert!(bad.parse::<Tunnel>().is_err(), "{bad}");
        }
    }

    #[test]
    fn another_name_is_told_the_port_answers_at_loopback_unless_given_a_tunnel() {
        let tunnelled =
            head("GET / HTTP/1.1\r\nHost: box.tail1.ts.net:8443\r\nSec-Fetch-Site: none\r\n\r\n");
        let why = reach(&tunnelled, None).unwrap_err();
        assert!(why.contains("--url"), "{why}");
        assert_eq!(reach(&tunnelled, Some(&tunnel())), Ok(Via::Tunnel));
        let local = head("GET / HTTP/1.1\r\nHost: localhost:4180\r\n\r\n");
        assert_eq!(reach(&local, None), Ok(Via::Loopback));
        assert_eq!(reach(&local, Some(&tunnel())), Ok(Via::Loopback));
    }

    #[test]
    fn through_the_tunnel_only_the_app_s_own_page_is_answered() {
        let at = tunnel();
        let rebound = head("GET / HTTP/1.1\r\nHost: evil.example:8443\r\n\r\n");
        assert!(reach(&rebound, Some(&at)).is_err());
        let forged = head(
            "POST /rpc HTTP/1.1\r\nHost: box.tail1.ts.net:8443\r\n\
             Origin: https://evil.example\r\nSec-Fetch-Site: cross-site\r\n\r\n",
        );
        assert!(reach(&forged, Some(&at)).is_err());
    }

    #[test]
    fn the_daemon_gets_what_came_through_the_tunnel_as_from_its_page_on_loopback() {
        let browser = head(
            "POST /rpc HTTP/1.1\r\nHost: box.tail1.ts.net:8443\r\n\
             Origin: https://box.tail1.ts.net:8443\r\nSec-Fetch-Site: same-origin\r\n\r\n",
        );
        assert_eq!(reach(&browser, Some(&tunnel())), Ok(Via::Tunnel));
        assert_eq!(
            forwarded(&browser, Via::Tunnel),
            "POST /rpc HTTP/1.1\r\nHost: localhost\r\nOrigin: http://localhost\r\n\
             Sec-Fetch-Site: same-origin\r\nConnection: close\r\n\r\n"
        );
    }

    #[test]
    fn a_head_that_never_ends_is_not_a_request() {
        assert!(read_head(&mut Cursor::new(
            b"GET / HTTP/1.1\r\nHost: x\r\n".as_slice()
        ))
        .is_err());
    }

    #[test]
    fn a_stream_of_changes_is_passed_on_as_it_is_written_not_when_it_ends() {
        let dir = TempDir::new().unwrap();
        let socket = dir.path().join("nit.sock");
        let daemon = UnixListener::bind(&socket).unwrap();
        let (end, ended) = mpsc::channel::<()>();
        // A daemon that says one change, then holds the stream open until
        // the test has read it.
        thread::spawn(move || {
            let (mut asked, _) = daemon.accept().unwrap();
            let _ = read_head(&mut BufReader::new(asked.try_clone().unwrap()));
            asked
                .write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n\r\n\
                      event: lagged\ndata: {}\n\n",
                )
                .unwrap();
            let _ = ended.recv();
        });
        let port = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let at = port.local_addr().unwrap();
        let relayed = socket.clone();
        thread::spawn(move || {
            let (client, _) = port.accept().unwrap();
            let _ = relay(client, &relayed, TOKEN, None);
        });

        let mut browser = TcpStream::connect(at).unwrap();
        browser
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        browser
            .write_all(b"GET /events HTTP/1.1\r\nHost: localhost\r\nCookie: nit_web=ab12\r\n\r\n")
            .unwrap();
        let mut heard = String::new();
        let mut buffer = [0u8; 256];
        while !heard.contains("data: {}\n\n") {
            let read = browser
                .read(&mut buffer)
                .expect("the change, before the stream ends");
            assert!(read > 0, "the stream ended first: {heard}");
            heard.push_str(&String::from_utf8_lossy(&buffer[..read]));
        }
        assert!(heard.contains("event: lagged"), "{heard}");
        drop(end);
    }
}
