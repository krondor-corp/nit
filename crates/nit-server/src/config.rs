//! Server configuration, from the environment.
//!
//! | Variable | Meaning | Default |
//! |---|---|---|
//! | `LISTEN_ADDRESS` | Where to listen | `127.0.0.1:7410` |
//! | `HOST_NAME` | The public URL clients reach the server at | `http://<LISTEN_ADDRESS>` |
//! | `NIT_DATA_DIR` | Where the database and generated secret live | `./data` |
//! | `NIT_AUTH` | Login providers, comma-separated | `google` |
//! | `GOOGLE_O_AUTH_CLIENT_ID` / `GOOGLE_O_AUTH_CLIENT_SECRET` | Google OAuth client | required for `google` |
//! | `NIT_ADMIN_EMAILS` | Who may sign in with Google, as instance admins | none |
//! | `SERVICE_SECRET` | Signs session cookies | generated, kept in the data dir |
//! | `LOG_LEVEL` | `trace` … `error` | `info` |

use std::env;
use std::fs;
use std::io::{self, ErrorKind};
use std::net::{AddrParseError, SocketAddr};
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use rand::Rng;

use crate::auth::ProviderKind;

/// The file a generated `SERVICE_SECRET` is kept in, under the data dir.
const SECRET_FILE: &str = "service_secret";

#[derive(Debug, Clone)]
pub struct Config {
    pub listen_address: SocketAddr,
    pub data_dir: PathBuf,
    pub log_level: tracing::Level,
    pub auth: AuthConfig,
}

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("invalid LISTEN_ADDRESS: {0}")]
    InvalidAddress(#[from] AddrParseError),
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error(
        "unknown NIT_AUTH provider `{name}` (known: google; dev-trust needs a \
         `--features dev-login` build)"
    )]
    UnknownAuthProvider { name: String },
    #[error("NIT_AUTH lists no providers")]
    NoAuthProviders,
    #[error(
        "google sign-in needs GOOGLE_O_AUTH_CLIENT_ID and GOOGLE_O_AUTH_CLIENT_SECRET \
         (or set NIT_AUTH to another provider)"
    )]
    GoogleMissing,
    #[error(
        "{provider} sign-in only answers on loopback, and HOST_NAME is {host_name}: \
         refusing to start"
    )]
    LoopbackOnlyProvider {
        provider: ProviderKind,
        host_name: String,
    },
}

impl Config {
    pub fn from_env() -> Result<Self, ConfigError> {
        let listen_address: SocketAddr = env::var("LISTEN_ADDRESS")
            .unwrap_or_else(|_| "127.0.0.1:7410".to_string())
            .parse()?;
        let data_dir = PathBuf::from(env::var("NIT_DATA_DIR").unwrap_or_else(|_| "data".into()));
        let log_level = env::var("LOG_LEVEL")
            .ok()
            .and_then(|l| l.parse().ok())
            .unwrap_or(tracing::Level::INFO);
        let auth = AuthConfig::resolve(&data_dir, listen_address)?;
        Ok(Self {
            listen_address,
            data_dir,
            log_level,
            auth,
        })
    }

    /// The SQLite file: `<data_dir>/nit.db`.
    pub fn database_path(&self) -> PathBuf {
        self.data_dir.join("nit.db")
    }
}

/// Auth configuration: the login providers this server offers, the
/// session-cookie secret, and who may sign in.
#[derive(Debug, Clone)]
pub struct AuthConfig {
    /// The public URL the server is reached at. Builds the OAuth callback
    /// and the device-login link.
    pub host_name: String,
    /// Enabled login providers, in `NIT_AUTH` order (the order the sign-in
    /// page lists them). Never empty.
    pub providers: Vec<AuthProvider>,
    /// Who may sign in with Google. They are instance admins. Until invites
    /// exist, nobody else gets an account that way.
    pub admin_emails: Vec<String>,
    /// HS256 signing key for the session cookie.
    pub service_secret: String,
}

/// A way to assert a signing-in user's email.
#[derive(Debug, Clone)]
pub enum AuthProvider {
    /// Google OAuth asserts the email.
    Google(GoogleOAuth),
    /// The operator asserts the email. Compiled in only with the
    /// `dev-login` cargo feature; refused at startup off loopback.
    #[cfg(feature = "dev-login")]
    DevTrust,
}

#[derive(Debug, Clone)]
pub struct GoogleOAuth {
    pub client_id: String,
    pub client_secret: String,
}

impl AuthProvider {
    /// Which provider this is — also its `NIT_AUTH` token and the
    /// `users.auth_provider` value for accounts it creates.
    pub fn kind(&self) -> ProviderKind {
        match self {
            AuthProvider::Google(_) => ProviderKind::Google,
            #[cfg(feature = "dev-login")]
            AuthProvider::DevTrust => ProviderKind::DevTrust,
        }
    }

    fn as_google(&self) -> Option<&GoogleOAuth> {
        match self {
            AuthProvider::Google(g) => Some(g),
            #[cfg(feature = "dev-login")]
            AuthProvider::DevTrust => None,
        }
    }

    /// Providers that trust the operator may only answer on loopback.
    fn is_loopback_only(&self) -> bool {
        match self {
            AuthProvider::Google(_) => false,
            #[cfg(feature = "dev-login")]
            AuthProvider::DevTrust => true,
        }
    }

    /// Logged at startup when this provider is on.
    pub fn startup_warning(&self) -> Option<&'static str> {
        match self {
            AuthProvider::Google(_) => None,
            #[cfg(feature = "dev-login")]
            AuthProvider::DevTrust => {
                Some("dev-trust login is on: ANY email signs in as admin. Dev only.")
            }
        }
    }
}

impl AuthConfig {
    fn resolve(data_dir: &Path, listen_address: SocketAddr) -> Result<Self, ConfigError> {
        let host_name = env::var("HOST_NAME")
            .ok()
            .filter(|h| !h.is_empty())
            .unwrap_or_else(|| format!("http://{listen_address}"));
        let admin_emails = env::var("NIT_ADMIN_EMAILS")
            .unwrap_or_default()
            .split(',')
            .map(|s| s.trim().to_lowercase())
            .filter(|s| !s.is_empty())
            .collect();
        let providers = resolve_providers(
            env::var("NIT_AUTH").ok().as_deref(),
            &host_name,
            env::var("GOOGLE_O_AUTH_CLIENT_ID").ok(),
            env::var("GOOGLE_O_AUTH_CLIENT_SECRET").ok(),
        )?;
        let service_secret = match env::var("SERVICE_SECRET").ok().filter(|s| !s.is_empty()) {
            Some(secret) => secret,
            None => persisted_secret(data_dir)?,
        };
        Ok(Self {
            host_name,
            providers,
            admin_emails,
            service_secret,
        })
    }

    /// `{host_name}/auth/google/callback` — the redirect URI Google sends
    /// the browser back to. Must match the OAuth client's configuration.
    pub fn callback_url(&self) -> String {
        format!("{}/auth/google/callback", self.base_url())
    }

    /// `host_name` without a trailing slash.
    pub fn base_url(&self) -> &str {
        self.host_name.trim_end_matches('/')
    }

    /// The Google OAuth client, when Google sign-in is enabled.
    pub fn google(&self) -> Option<&GoogleOAuth> {
        self.providers.iter().find_map(AuthProvider::as_google)
    }

    /// Whether `email` may have an account through Google.
    pub fn is_admin_email(&self, email: &str) -> bool {
        self.admin_emails.iter().any(|e| e == email)
    }

    /// Name of the browser session cookie. See [`session_cookie_name`].
    pub fn session_cookie(&self) -> String {
        session_cookie_name(&self.host_name)
    }

    /// Whether cookies should carry `Secure`.
    pub fn is_https(&self) -> bool {
        self.host_name.starts_with("https://")
    }
}

/// `session`, or `session-<port>` for a loopback server on an explicit
/// port. Browsers scope cookies by host and ignore the port, so two dev
/// servers (one per worktree) sharing one name would overwrite each
/// other's cookie, and each would reject the other's signature: signing
/// into one would sign you out of the other.
fn session_cookie_name(host_name: &str) -> String {
    let port = url::Url::parse(host_name)
        .ok()
        .filter(|_| is_loopback(host_name))
        .and_then(|u| u.port());
    match port {
        Some(port) => format!("session-{port}"),
        None => "session".to_string(),
    }
}

/// Parse the `NIT_AUTH` provider list (unset → `google`). Fails closed: an
/// unknown or not-compiled-in provider, a provider missing its
/// credentials, or a loopback-only provider on a public host all refuse to
/// start rather than quietly dropping the provider.
fn resolve_providers(
    spec: Option<&str>,
    host_name: &str,
    google_client_id: Option<String>,
    google_client_secret: Option<String>,
) -> Result<Vec<AuthProvider>, ConfigError> {
    let mut providers: Vec<AuthProvider> = Vec::new();
    for name in spec
        .unwrap_or(ProviderKind::Google.as_str())
        .split(',')
        .map(str::trim)
    {
        if name.is_empty() {
            continue;
        }
        let unknown = || ConfigError::UnknownAuthProvider {
            name: name.to_string(),
        };
        let kind: ProviderKind = name.parse().map_err(|_| unknown())?;
        if providers.iter().any(|p| p.kind() == kind) {
            continue;
        }
        let provider = match kind {
            ProviderKind::Google => {
                let (Some(client_id), Some(client_secret)) = (
                    google_client_id.clone().filter(|s| !s.is_empty()),
                    google_client_secret.clone().filter(|s| !s.is_empty()),
                ) else {
                    return Err(ConfigError::GoogleMissing);
                };
                AuthProvider::Google(GoogleOAuth {
                    client_id,
                    client_secret,
                })
            }
            #[cfg(feature = "dev-login")]
            ProviderKind::DevTrust => AuthProvider::DevTrust,
            // Not compiled into this build.
            #[cfg(not(feature = "dev-login"))]
            ProviderKind::DevTrust => return Err(unknown()),
        };
        if provider.is_loopback_only() && !is_loopback(host_name) {
            return Err(ConfigError::LoopbackOnlyProvider {
                provider: provider.kind(),
                host_name: host_name.to_string(),
            });
        }
        providers.push(provider);
    }
    if providers.is_empty() {
        return Err(ConfigError::NoAuthProviders);
    }
    Ok(providers)
}

/// True when `host_name` is a URL on this machine.
fn is_loopback(host_name: &str) -> bool {
    url::Url::parse(host_name)
        .ok()
        .and_then(|u| {
            u.host_str()
                .map(|h| matches!(h, "127.0.0.1" | "localhost" | "[::1]"))
        })
        .unwrap_or(false)
}

/// The secret in `<data_dir>/service_secret`, generated on first start so
/// sessions survive a restart without anyone having to configure one.
fn persisted_secret(data_dir: &Path) -> Result<String, ConfigError> {
    let path = data_dir.join(SECRET_FILE);
    let io = |source| ConfigError::Io {
        path: path.clone(),
        source,
    };
    match fs::read_to_string(&path) {
        Ok(secret) if !secret.trim().is_empty() => return Ok(secret.trim().to_string()),
        Ok(_) => {}
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => return Err(io(e)),
    }
    let secret: String = rand::rng()
        .sample_iter(&rand::distr::Alphanumeric)
        .take(64)
        .map(char::from)
        .collect();
    fs::create_dir_all(data_dir).map_err(io)?;
    fs::write(&path, &secret).map_err(io)?;
    #[cfg(unix)]
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).map_err(io)?;
    tracing::info!(
        "no SERVICE_SECRET configured: generated one and kept it in {}",
        path.display()
    );
    Ok(secret)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PUBLIC: &str = "https://nit.krondor.org";
    const LOOPBACK: &str = "http://127.0.0.1:7410";

    fn creds() -> (Option<String>, Option<String>) {
        (Some("client-id".into()), Some("client-secret".into()))
    }

    fn kinds(providers: &[AuthProvider]) -> Vec<ProviderKind> {
        providers.iter().map(AuthProvider::kind).collect()
    }

    #[test]
    fn a_production_server_keeps_the_plain_session_cookie() {
        assert_eq!(session_cookie_name(PUBLIC), "session");
        assert_eq!(
            session_cookie_name("https://nit.krondor.org:8443"),
            "session"
        );
    }

    #[test]
    fn two_worktree_servers_on_loopback_get_their_own_cookies() {
        assert_eq!(session_cookie_name(LOOPBACK), "session-7410");
        assert_eq!(session_cookie_name("http://127.0.0.1:7411"), "session-7411");
    }

    #[test]
    fn google_is_the_default_and_needs_its_credentials() {
        let (id, secret) = creds();
        let providers = resolve_providers(None, PUBLIC, id, secret).unwrap();
        assert_eq!(kinds(&providers), [ProviderKind::Google]);

        let err = resolve_providers(None, PUBLIC, None, None).unwrap_err();
        assert!(matches!(err, ConfigError::GoogleMissing));
        let err = resolve_providers(None, PUBLIC, Some(String::new()), Some("s".into()));
        assert!(matches!(err, Err(ConfigError::GoogleMissing)));
    }

    #[test]
    fn an_unknown_provider_or_an_empty_list_refuses_to_start() {
        let (id, secret) = creds();
        let err = resolve_providers(Some("google,github"), PUBLIC, id, secret).unwrap_err();
        assert!(matches!(err, ConfigError::UnknownAuthProvider { name } if name == "github"));

        let err = resolve_providers(Some(" , "), PUBLIC, None, None).unwrap_err();
        assert!(matches!(err, ConfigError::NoAuthProviders));
    }

    #[test]
    fn repeated_providers_collapse_to_one() {
        let (id, secret) = creds();
        let providers = resolve_providers(Some("google, google"), PUBLIC, id, secret).unwrap();
        assert_eq!(kinds(&providers), [ProviderKind::Google]);
    }

    #[cfg(not(feature = "dev-login"))]
    #[test]
    fn a_release_build_refuses_dev_trust_even_on_loopback() {
        let err = resolve_providers(Some("dev-trust"), LOOPBACK, None, None).unwrap_err();
        assert!(matches!(err, ConfigError::UnknownAuthProvider { name } if name == "dev-trust"));
    }

    #[cfg(feature = "dev-login")]
    #[test]
    fn dev_trust_signs_in_on_loopback_without_google_credentials() {
        for host in [LOOPBACK, "http://localhost:7410", "http://[::1]:7410"] {
            let providers = resolve_providers(Some("dev-trust"), host, None, None).unwrap();
            assert_eq!(kinds(&providers), [ProviderKind::DevTrust], "{host}");
        }
    }

    #[cfg(feature = "dev-login")]
    #[test]
    fn dev_trust_on_a_public_host_refuses_to_start() {
        let (id, secret) = creds();
        let err = resolve_providers(Some("google,dev-trust"), PUBLIC, id, secret).unwrap_err();
        assert!(matches!(
            err,
            ConfigError::LoopbackOnlyProvider {
                provider: ProviderKind::DevTrust,
                ..
            }
        ));
    }

    #[test]
    fn a_generated_secret_is_kept_and_reused() {
        let dir = tempfile::TempDir::new().unwrap();
        let first = persisted_secret(dir.path()).unwrap();
        assert_eq!(first.len(), 64);
        assert_eq!(persisted_secret(dir.path()).unwrap(), first);
    }
}
