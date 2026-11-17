//! Mint a session for an email the caller has already authenticated.
//! Every login provider ends here, so what a session *is* — user row,
//! personal workspace, claims, cookie — can't drift between them.
//!
//! No account linking: an account belongs to the provider that created
//! it. The same email arriving through another provider is refused, as is
//! a Google sign-in whose `sub` differs from the one recorded.

use axum::http::header::SET_COOKIE;
use axum::response::{IntoResponse, Redirect, Response};
use chrono::{Duration, Utc};
use jsonwebtoken::{encode, EncodingKey, Header};

use super::{set_cookie, Claims};
use crate::auth::{ProviderKind, User};
use crate::config::AuthConfig;
use crate::state::AppState;
use crate::workspaces::Workspace;

pub const COOKIE_MAX_AGE_SECS: i64 = 60 * 60 * 24 * 7;

/// Who authenticated the email.
pub enum Authority {
    /// Google asserted the email; `sub` is Google's stable account id.
    Google { sub: String },
    /// The operator typed it. There is no one else to ask, so every
    /// dev-trust account is an admin.
    #[cfg(feature = "dev-login")]
    DevTrust,
}

impl Authority {
    /// The provider, stored as `users.auth_provider`.
    fn provider(&self) -> ProviderKind {
        match self {
            Authority::Google { .. } => ProviderKind::Google,
            #[cfg(feature = "dev-login")]
            Authority::DevTrust => ProviderKind::DevTrust,
        }
    }

    /// The provider's stable account id, stored as `users.auth_subject`.
    fn subject(&self) -> Option<&str> {
        match self {
            Authority::Google { sub } => Some(sub),
            #[cfg(feature = "dev-login")]
            Authority::DevTrust => None,
        }
    }

    /// Whether a new account may be created for `email`, and as an admin.
    /// Google: only the `NIT_ADMIN_EMAILS` list, as admins — until invites
    /// exist there is no other way in. Dev trust: anyone, as admin.
    fn admits(&self, auth: &AuthConfig, email: &str) -> bool {
        match self {
            Authority::Google { .. } => auth.is_admin_email(email),
            #[cfg(feature = "dev-login")]
            Authority::DevTrust => true,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum SessionError {
    #[error("{email} signs in with {provider}, not {attempted}; accounts aren't linked across sign-in methods")]
    WrongProvider {
        email: String,
        provider: ProviderKind,
        attempted: ProviderKind,
    },
    #[error("{email} belongs to a different {provider} account")]
    SubjectMismatch {
        email: String,
        provider: ProviderKind,
    },
    #[error("{email} has not been invited to this server")]
    NotInvited { email: String },
    #[error("user provisioning failed: {0}")]
    User(#[from] sqlx::Error),
    #[error("session token encode failed: {0}")]
    Token(#[from] jsonwebtoken::errors::Error),
}

/// Find or create the user for `email`, sign a session JWT, and answer
/// with the cookie and a redirect to `next` (an already-sanitized
/// same-origin path; see [`super::return_to`]).
pub async fn mint_session(
    state: &AppState,
    email: &str,
    name: &str,
    authority: Authority,
    next: &str,
) -> Result<Response, SessionError> {
    let user = find_or_create_user(state, email, name, &authority).await?;

    let now = Utc::now();
    let exp = now + Duration::seconds(COOKIE_MAX_AGE_SECS);
    let claims = Claims {
        sub: match &authority {
            Authority::Google { sub } => sub.clone(),
            #[cfg(feature = "dev-login")]
            Authority::DevTrust => format!("dev:{email}"),
        },
        email: user.email().to_string(),
        name: user.name().to_string(),
        iat: now.timestamp() as usize,
        exp: exp.timestamp() as usize,
    };
    let token = encode(
        &Header::default(),
        &claims,
        &EncodingKey::from_secret(state.auth.service_secret.as_bytes()),
    )?;
    let cookie = set_cookie(
        &state.auth.session_cookie(),
        &token,
        "/",
        COOKIE_MAX_AGE_SECS,
        state.auth.is_https(),
    );

    tracing::info!(
        email = user.email(),
        admin = user.is_admin(),
        provider = %authority.provider(),
        "user signed in"
    );
    Ok(([(SET_COOKIE, cookie)], Redirect::to(next)).into_response())
}

/// Look up the user by email (refusing a cross-provider or cross-account
/// sign-in), or create the account, bound to this provider, with its
/// personal workspace.
async fn find_or_create_user(
    state: &AppState,
    email: &str,
    name: &str,
    authority: &Authority,
) -> Result<User, SessionError> {
    if let Some(existing) = User::find_by_email(email, &state.db).await? {
        return match check_identity(
            existing.auth_provider(),
            existing.auth_subject(),
            authority,
            email,
        )? {
            Identity::Known => Ok(existing),
            Identity::RecordSubject(sub) => {
                Ok(existing.record_auth_subject(sub, &state.db).await?)
            }
        };
    }
    if !authority.admits(&state.auth, email) {
        return Err(SessionError::NotInvited {
            email: email.to_string(),
        });
    }
    let user = User::create(
        email,
        name,
        true,
        authority.provider(),
        authority.subject(),
        &state.db,
    )
    .await?;
    Workspace::create_personal(&user, &state.db).await?;
    Ok(user)
}

/// What a sign-in for an existing account needs.
#[derive(Debug, PartialEq)]
enum Identity<'a> {
    /// Same provider, same (or no) subject.
    Known,
    /// Same provider; the row has no subject yet, so record it.
    RecordSubject(&'a str),
}

fn check_identity<'a>(
    stored_provider: ProviderKind,
    stored_subject: Option<&str>,
    authority: &'a Authority,
    email: &str,
) -> Result<Identity<'a>, SessionError> {
    if stored_provider != authority.provider() {
        return Err(SessionError::WrongProvider {
            email: email.to_string(),
            provider: stored_provider,
            attempted: authority.provider(),
        });
    }
    match (stored_subject, authority.subject()) {
        (Some(stored), Some(sub)) if stored != sub => Err(SessionError::SubjectMismatch {
            email: email.to_string(),
            provider: authority.provider(),
        }),
        (None, Some(sub)) => Ok(Identity::RecordSubject(sub)),
        _ => Ok(Identity::Known),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn google(sub: &str) -> Authority {
        Authority::Google { sub: sub.into() }
    }

    #[test]
    fn alice_signs_back_in_with_her_google_account() {
        let authority = google("alice-sub");
        let check = check_identity(
            ProviderKind::Google,
            Some("alice-sub"),
            &authority,
            "alice@example.com",
        );
        assert_eq!(check.unwrap(), Identity::Known);
    }

    #[test]
    fn a_row_without_a_subject_records_it_on_the_next_sign_in() {
        let authority = google("alice-sub");
        let check = check_identity(ProviderKind::Google, None, &authority, "alice@example.com");
        assert_eq!(check.unwrap(), Identity::RecordSubject("alice-sub"));
    }

    #[test]
    fn a_different_google_account_with_alices_email_is_refused() {
        // The address was reassigned to someone else's Google account, say.
        let mallory = google("mallory-sub");
        let err = check_identity(
            ProviderKind::Google,
            Some("alice-sub"),
            &mallory,
            "alice@example.com",
        );
        assert!(matches!(err, Err(SessionError::SubjectMismatch { .. })));
    }

    #[test]
    fn an_account_from_another_provider_is_never_linked() {
        let authority = google("alice-sub");
        let err = check_identity(
            ProviderKind::DevTrust,
            None,
            &authority,
            "alice@example.com",
        );
        assert!(matches!(
            err,
            Err(SessionError::WrongProvider {
                attempted: ProviderKind::Google,
                ..
            })
        ));
    }

    #[cfg(feature = "dev-login")]
    #[test]
    fn dev_trust_cannot_sign_into_a_google_account() {
        let err = check_identity(
            ProviderKind::Google,
            Some("alice-sub"),
            &Authority::DevTrust,
            "alice@example.com",
        );
        assert!(matches!(
            err,
            Err(SessionError::WrongProvider {
                attempted: ProviderKind::DevTrust,
                ..
            })
        ));
    }
}
