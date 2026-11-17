//! What Google sign-in decides, without Google: who may have an account,
//! and what a disabled provider looks like from outside.

mod common;

use axum::http::StatusCode;

use common::Server;
use nit_server::auth::User;
use nit_server::config::{AuthProvider, GoogleOAuth};
use nit_server::server::http::auth::session::{mint_session, Authority, SessionError};
use nit_server::workspaces::Membership;

fn google() -> AuthProvider {
    AuthProvider::Google(GoogleOAuth {
        client_id: "client-id".into(),
        client_secret: "client-secret".into(),
    })
}

fn sub(sub: &str) -> Authority {
    Authority::Google { sub: sub.into() }
}

#[tokio::test]
async fn only_listed_emails_get_an_account_through_google() {
    let server = Server::with(vec![google()], &["ada@example.com"]).await;

    let stranger = mint_session(&server.state, "mallory@example.com", "M", sub("m"), "/").await;
    assert!(matches!(stranger, Err(SessionError::NotInvited { .. })));
    assert!(User::find_by_email("mallory@example.com", &server.state.db)
        .await
        .unwrap()
        .is_none());

    let invited = mint_session(&server.state, "ada@example.com", "Ada", sub("a"), "/").await;
    assert_eq!(invited.unwrap().status(), StatusCode::SEE_OTHER);
    let ada = User::find_by_email("ada@example.com", &server.state.db)
        .await
        .unwrap()
        .unwrap();
    assert!(ada.is_admin());
    assert_eq!(ada.auth_subject(), Some("a"));
    // The account came with its personal workspace.
    let memberships = Membership::for_user(ada.id(), &server.state.db)
        .await
        .unwrap();
    assert_eq!(memberships.len(), 1);
    assert_eq!(memberships[0].workspace.name(), "Ada");
}

#[tokio::test]
async fn a_different_google_account_cannot_take_over_an_email() {
    let server = Server::with(vec![google()], &["ada@example.com"]).await;
    mint_session(&server.state, "ada@example.com", "Ada", sub("a"), "/")
        .await
        .unwrap();
    let other = mint_session(&server.state, "ada@example.com", "Ada", sub("b"), "/").await;
    assert!(matches!(other, Err(SessionError::SubjectMismatch { .. })));
}

#[tokio::test]
async fn the_chooser_offers_google_and_starts_a_guarded_round_trip() {
    let server = Server::with(vec![google()], &[]).await;

    let chooser = server
        .get("/auth/login?next=/auth/device?code=ABCD-EFGH", None)
        .await;
    assert!(
        chooser.body.contains("Sign in with Google"),
        "{}",
        chooser.body
    );

    let start = server.get("/auth/google/login?next=/w/ada", None).await;
    assert_eq!(start.status, StatusCode::SEE_OTHER);
    let location = start.location.clone().unwrap();
    assert!(location.starts_with("https://accounts.google.com/o/oauth2/v2/auth?"));
    assert!(location.contains("client_id=client-id"));
    assert!(
        location.contains("redirect_uri=http%3A%2F%2F127.0.0.1%3A7410%2Fauth%2Fgoogle%2Fcallback")
    );
    // The nonce in `state` is also in a cookie only the callback reads.
    let nonce = start.cookie("oauth_state").unwrap();
    let nonce = nonce.strip_prefix("oauth_state=").unwrap();
    assert!(location.contains(&format!("state={nonce}.")), "{location}");
    assert!(start.set_cookies[0].contains("Path=/auth/google"));
}

#[tokio::test]
async fn a_callback_this_browser_did_not_start_is_refused() {
    let server = Server::with(vec![google()], &["ada@example.com"]).await;
    // A crafted link: a state, but no matching cookie in this browser.
    let forged = server
        .get(
            "/auth/google/callback?code=abc&state=deadbeef.L3cvYWRh",
            None,
        )
        .await;
    assert_eq!(forged.status, StatusCode::SEE_OTHER);
    assert_eq!(
        forged.location.as_deref(),
        Some("/auth/login?next=%2Fw%2Fada&error=failed")
    );
    assert!(forged.cookie("session-7410").is_none());
}

#[tokio::test]
async fn a_provider_that_is_off_has_no_routes() {
    let server = Server::with(vec![google()], &[]).await;
    assert_eq!(
        server.get("/auth/dev/login", None).await.status,
        StatusCode::NOT_FOUND
    );
}
