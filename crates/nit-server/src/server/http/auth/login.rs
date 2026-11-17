//! `GET /auth/login` — choose how to sign in: one button per enabled
//! provider, always (even when there is only one), each carrying `?next=`
//! to where the visitor was headed. A provider with its own step (dev
//! trust's email form) renders it on its own page.

use askama::Template;
use axum::extract::{Query, State};
use axum::response::{IntoResponse, Redirect, Response};
use serde::Deserialize;

use super::session::SessionError;
use super::{return_to, OptionalUser};
use crate::auth::ProviderKind;
use crate::config::AuthProvider;
use crate::state::AppState;

#[derive(Deserialize)]
pub struct LoginQuery {
    next: Option<String>,
    error: Option<String>,
    /// With `error=wrong-provider`: the provider the account uses…
    used: Option<String>,
    /// …and the one that was tried.
    tried: Option<String>,
}

pub async fn handler(
    State(state): State<AppState>,
    OptionalUser(user): OptionalUser,
    Query(query): Query<LoginQuery>,
) -> Response {
    let next = return_to::sanitize(query.next.as_deref());
    // Already signed in: nothing to choose.
    if user.is_some() {
        return Redirect::to(next).into_response();
    }
    let error = query
        .error
        .as_deref()
        .map(|code| LoginError::from_query(code, query.used.as_deref(), query.tried.as_deref()));
    chooser(&state.auth.providers, next, error).into_response()
}

/// Why the visitor is back at the chooser. Carried as a fixed code plus
/// provider names that must parse as a [`ProviderKind`], so nothing from
/// the URL is ever echoed into the page.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LoginError {
    /// The email's account belongs to another provider (no linking).
    WrongProvider {
        used: ProviderKind,
        tried: ProviderKind,
    },
    /// The email belongs to a different Google account (`sub` mismatch).
    AccountMismatch,
    /// The account isn't on this server's list.
    NotInvited,
    /// Anything else (the handshake failed, an unverified email, …).
    Failed,
}

impl LoginError {
    fn from_query(code: &str, used: Option<&str>, tried: Option<&str>) -> Self {
        match code {
            "wrong-provider" => match (
                used.and_then(|p| p.parse().ok()),
                tried.and_then(|p| p.parse().ok()),
            ) {
                (Some(used), Some(tried)) => LoginError::WrongProvider { used, tried },
                _ => LoginError::Failed,
            },
            "account-mismatch" => LoginError::AccountMismatch,
            "not-invited" => LoginError::NotInvited,
            _ => LoginError::Failed,
        }
    }

    fn message(self) -> String {
        match self {
            LoginError::WrongProvider { used, tried } => format!(
                "You signed up with {}. Use that — you can't sign in with {}.",
                used.label(),
                tried.label(),
            ),
            LoginError::AccountMismatch => {
                "This email belongs to a different Google account.".to_string()
            }
            LoginError::NotInvited => {
                "That account hasn't been invited to this server.".to_string()
            }
            LoginError::Failed => "Sign-in failed. Try again.".to_string(),
        }
    }

    fn query(self) -> String {
        match self {
            LoginError::WrongProvider { used, tried } => {
                format!("error=wrong-provider&used={used}&tried={tried}")
            }
            LoginError::AccountMismatch => "error=account-mismatch".to_string(),
            LoginError::NotInvited => "error=not-invited".to_string(),
            LoginError::Failed => "error=failed".to_string(),
        }
    }

    /// The chooser, showing this error, returning to `next` afterwards.
    pub fn url(self, next: &str) -> String {
        let base = return_to::login_url(next);
        let sep = if base.contains('?') { '&' } else { '?' };
        format!("{base}{sep}{}", self.query())
    }
}

impl From<&SessionError> for LoginError {
    fn from(e: &SessionError) -> Self {
        match e {
            SessionError::WrongProvider {
                provider,
                attempted,
                ..
            } => LoginError::WrongProvider {
                used: *provider,
                tried: *attempted,
            },
            SessionError::SubjectMismatch { .. } => LoginError::AccountMismatch,
            SessionError::NotInvited { .. } => LoginError::NotInvited,
            SessionError::User(_) | SessionError::Token(_) => LoginError::Failed,
        }
    }
}

/// `templates/auth/login.html`: one button per enabled provider.
#[derive(Template)]
#[template(path = "auth/login.html")]
struct Chooser {
    heading: &'static str,
    error: Option<String>,
    providers: Vec<Entry>,
    /// URL-encoded: a query value in every button's href.
    next: String,
}

/// Where a provider's sign-in starts, and its button label.
struct Entry {
    path: &'static str,
    label: &'static str,
}

impl From<&AuthProvider> for Entry {
    fn from(provider: &AuthProvider) -> Self {
        let (path, label) = match provider {
            AuthProvider::Google(_) => ("/auth/google/login", "Sign in with Google"),
            #[cfg(feature = "dev-login")]
            AuthProvider::DevTrust => ("/auth/dev/login", "Dev login"),
        };
        Entry { path, label }
    }
}

fn chooser(providers: &[AuthProvider], next: &str, error: Option<LoginError>) -> Chooser {
    Chooser {
        heading: "Sign in",
        error: error.map(LoginError::message),
        providers: providers.iter().map(Entry::from).collect(),
        next: urlencoding::encode(next).into_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::GoogleOAuth;

    fn google() -> AuthProvider {
        AuthProvider::Google(GoogleOAuth {
            client_id: "id".into(),
            client_secret: "secret".into(),
        })
    }

    #[test]
    fn a_single_provider_still_gets_a_chooser() {
        let html = chooser(&[google()], "/auth/device?code=XYZ", None)
            .render()
            .unwrap();
        assert!(html.contains(r#"href="/auth/google/login?next=%2Fauth%2Fdevice%3Fcode%3DXYZ""#));
        assert!(!html.contains(r#"class="error""#));
    }

    #[cfg(feature = "dev-login")]
    #[test]
    fn a_dev_server_lists_every_provider_in_configured_order() {
        let html = chooser(&[AuthProvider::DevTrust, google()], "/", None)
            .render()
            .unwrap();
        let dev = html.find(r#"href="/auth/dev/login?next=%2F""#).unwrap();
        let google = html.find(r#"href="/auth/google/login?next=%2F""#).unwrap();
        assert!(dev < google);
    }

    const DEV_INTO_GOOGLE: LoginError = LoginError::WrongProvider {
        used: ProviderKind::Google,
        tried: ProviderKind::DevTrust,
    };

    #[test]
    fn a_wrong_provider_bounce_says_which_method_to_use() {
        let html = chooser(&[google()], "/", Some(DEV_INTO_GOOGLE))
            .render()
            .unwrap();
        assert!(html.contains("You signed up with Google."), "{html}");
        assert!(html.contains("sign in with Dev login."), "{html}");
    }

    #[test]
    fn the_error_round_trips_through_the_url() {
        let url = DEV_INTO_GOOGLE.url("/w/a");
        assert_eq!(
            url,
            "/auth/login?next=%2Fw%2Fa&error=wrong-provider&used=google&tried=dev-trust"
        );
        assert_eq!(
            LoginError::from_query("wrong-provider", Some("google"), Some("dev-trust")),
            DEV_INTO_GOOGLE
        );
        assert_eq!(LoginError::Failed.url("/"), "/auth/login?error=failed");
        assert_eq!(
            LoginError::from_query("not-invited", None, None),
            LoginError::NotInvited
        );
    }

    #[test]
    fn nothing_from_the_url_reaches_the_page() {
        let forged = LoginError::from_query("wrong-provider", Some("<script>"), Some("google"));
        assert_eq!(forged, LoginError::Failed);
        let html = chooser(&[google()], "/", Some(forged)).render().unwrap();
        assert!(!html.contains("<script>"));
        assert_eq!(
            LoginError::from_query("<b>", None, None),
            LoginError::Failed
        );
    }
}
