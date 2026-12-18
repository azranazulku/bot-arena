//! Login with GitHub (OAuth 2.0 authorization code flow with PKCE).

use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use reqwest::{Client, Url};
use serde::Deserialize;

pub struct GitHub {
    client: Client,
    client_id: String,
    client_secret: String,
    /// The website and the API. Tests use their own.
    web: String,
    api: String,
}

/// A GitHub account. Nothing else is asked for.
#[derive(Debug, Deserialize)]
pub struct Account {
    pub id: i64,
    pub login: String,
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: Option<String>,
    /// GitHub reports errors with the status 200.
    error: Option<String>,
}

impl GitHub {
    pub fn new(client_id: String, client_secret: String) -> Result<Self, reqwest::Error> {
        Self::with_addresses(
            client_id,
            client_secret,
            "https://github.com".into(),
            "https://api.github.com".into(),
        )
    }

    pub fn with_addresses(
        client_id: String,
        client_secret: String,
        web: String,
        api: String,
    ) -> Result<Self, reqwest::Error> {
        let client = Client::builder()
            .user_agent("bot-arena")
            .timeout(Duration::from_secs(10))
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        Ok(Self {
            client,
            client_id,
            client_secret,
            web,
            api,
        })
    }

    /// Returns where the user is asked to log in. No scope is requested, so GitHub only
    /// gives access to public information.
    pub fn login_url(&self, redirect: &str, state: &str, verifier: &str) -> Result<Url, String> {
        let challenge = URL_SAFE_NO_PAD.encode(arena_store::hash(verifier.as_bytes()));
        Url::parse_with_params(
            &format!("{}/login/oauth/authorize", self.web),
            [
                ("client_id", self.client_id.as_str()),
                ("redirect_uri", redirect),
                ("state", state),
                ("code_challenge", &challenge),
                ("code_challenge_method", "S256"),
            ],
        )
        .map_err(|error| error.to_string())
    }

    /// Finds out who logged in. The access token is used once and then forgotten.
    pub async fn account(
        &self,
        code: &str,
        verifier: &str,
        redirect: &str,
    ) -> Result<Account, String> {
        // Errors of reqwest contain the address, but neither the body nor the headers, so
        // no secret can end up in the log.
        let fail = |error: reqwest::Error| format!("GitHub login: {error}");
        let response: TokenResponse = self
            .client
            .post(format!("{}/login/oauth/access_token", self.web))
            .header("Accept", "application/json")
            .form(&[
                ("client_id", self.client_id.as_str()),
                ("client_secret", &self.client_secret),
                ("code", code),
                ("code_verifier", verifier),
                ("redirect_uri", redirect),
            ])
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(fail)?
            .json()
            .await
            .map_err(fail)?;
        let token = response.access_token.ok_or_else(|| {
            let reason = response.error.unwrap_or_default();
            format!("GitHub login: no access token ({reason:?})")
        })?;
        self.client
            .get(format!("{}/user", self.api))
            .header("Accept", "application/vnd.github+json")
            .bearer_auth(token)
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(fail)?
            .json()
            .await
            .map_err(fail)
    }
}
