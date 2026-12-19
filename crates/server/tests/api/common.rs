//! Starts the server with its own database and a stand-in for GitHub.

use std::collections::HashMap;
use std::path::PathBuf;
use std::{env, fs};

use arena_store::{BotFiles, Limits, Store, hash};
use axum::extract::Form;
use axum::http::{HeaderMap, Method};
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use reqwest::{Client, RequestBuilder, Response, Url};
use serde_json::{Value, json};
use server::{App, ConnectionLimits, GitHub, router, serve};
use sqlx::PgPool;
use tokio::net::TcpListener;

/// Small limits, so that tests reach them quickly.
pub const LIMITS: Limits = Limits {
    active_bots: 2,
    uploads_per_hour: 3,
    requests_per_hour: 2,
    queue_length: 200,
    stored_bytes: 1024 * 1024,
};

pub struct Server {
    pub address: String,
    pub store: Store,
    pub bots_dir: PathBuf,
    client: Client,
}

/// What a logged-in browser knows.
pub struct Browser<'a> {
    server: &'a Server,
    pub cookie: String,
    pub token: String,
}

async fn listen(router: Router) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    format!("http://localhost:{port}")
}

/// The codes of the fake GitHub are `<account id>:<PKCE challenge>`.
fn fake_github() -> Router {
    let token = async |Form(form): Form<HashMap<String, String>>| {
        let (id, challenge) = form["code"].split_once(':').unwrap();
        let verifier = hash(form["code_verifier"].as_bytes());
        let is_valid = form["client_id"] == "test-id"
            && form["client_secret"] == "test-secret"
            && form["redirect_uri"].ends_with("/api/auth/callback")
            && URL_SAFE_NO_PAD.encode(verifier) == challenge;
        Json(if is_valid {
            json!({ "access_token": format!("token-{id}") })
        } else {
            json!({ "error": "bad_verification_code" })
        })
    };
    let user = async |headers: HeaderMap| {
        let token = headers["authorization"].to_str().unwrap();
        let id: i64 = token
            .strip_prefix("Bearer token-")
            .unwrap()
            .parse()
            .unwrap();
        Json(json!({ "id": id, "login": format!("user{id}"), "email": "not used" }))
    };
    Router::new()
        .route("/login/oauth/access_token", post(token))
        .route("/user", get(user))
}

impl Server {
    pub async fn start(pool: PgPool) -> Self {
        Self::start_with(pool, LIMITS).await
    }

    pub async fn start_with(pool: PgPool, limits: Limits) -> Self {
        let github = listen(fake_github()).await;
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://localhost:{}", listener.local_addr().unwrap().port());
        let store = Store::new(pool);
        // The port is different for every running test.
        let bots_dir =
            env::temp_dir().join(format!("arena-server-{}", address.replace([':', '/'], "")));
        let _ = fs::remove_dir_all(&bots_dir);
        fs::create_dir_all(&bots_dir).unwrap();
        let app = App {
            store: store.clone(),
            files: BotFiles::new(&bots_dir),
            limits,
            github: Some(
                GitHub::with_addresses(
                    "test-id".into(),
                    "test-secret".into(),
                    github.clone(),
                    github,
                )
                .unwrap(),
            ),
            origin: address.clone(),
            web_dir: concat!(env!("CARGO_MANIFEST_DIR"), "/tests/api/web").into(),
        };
        tokio::spawn(serve(listener, router(app), ConnectionLimits::default()));
        let client = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap();
        Self {
            address,
            store,
            bots_dir,
            client,
        }
    }

    pub fn request(&self, method: Method, path: &str) -> RequestBuilder {
        self.client
            .request(method, format!("{}{path}", self.address))
    }

    pub async fn get(&self, path: &str) -> Response {
        self.request(Method::GET, path).send().await.unwrap()
    }

    /// Starts a login. Returns the cookie and what GitHub is told.
    pub async fn begin_login(&self) -> (String, HashMap<String, String>) {
        let response = self.get("/api/auth/login").await;
        assert_eq!(response.status(), 303);
        let cookie = new_cookie(&response, "__Host-login").unwrap();
        let url = Url::parse(response.headers()["location"].to_str().unwrap()).unwrap();
        assert_eq!(url.path(), "/login/oauth/authorize");
        (cookie, url.query_pairs().into_owned().collect())
    }

    pub async fn return_from_github(&self, cookie: &str, query: &[(&str, &str)]) -> Response {
        self.request(Method::GET, "/api/auth/callback")
            .query(query)
            .header("cookie", cookie)
            .send()
            .await
            .unwrap()
    }

    /// Logs a GitHub account in.
    pub async fn login(&self, account: i64) -> Browser<'_> {
        let (cookie, asked) = self.begin_login().await;
        let code = format!("{account}:{}", asked["code_challenge"]);
        let query = [("code", code.as_str()), ("state", &asked["state"])];
        let response = self.return_from_github(&cookie, &query).await;
        assert_eq!(response.headers()["location"], "/");
        let cookie = new_cookie(&response, "__Host-session").unwrap();
        let mut browser = Browser {
            server: self,
            cookie,
            token: String::new(),
        };
        let me: Value = browser.get("/api/me").await.json().await.unwrap();
        browser.token = me["csrfToken"].as_str().unwrap().to_owned();
        browser
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.bots_dir);
    }
}

impl Browser<'_> {
    pub async fn get(&self, path: &str) -> Response {
        let request = self.server.request(Method::GET, path);
        request.header("cookie", &self.cookie).send().await.unwrap()
    }

    /// A request as our own page sends it.
    pub fn change(&self, method: Method, path: &str) -> RequestBuilder {
        self.server
            .request(method, path)
            .header("cookie", &self.cookie)
            .header("origin", &self.server.address)
            .header("x-csrf-token", &self.token)
    }
}

/// Returns `name=value` if the response sets this cookie, after checking its attributes.
pub fn new_cookie(response: &Response, name: &str) -> Option<String> {
    let cookies = response.headers().get_all("set-cookie");
    let cookie = cookies
        .iter()
        .map(|value| value.to_str().unwrap())
        .find(|value| value.starts_with(&format!("{name}=")))?;
    for attribute in ["Path=/", "HttpOnly", "Secure", "SameSite=Lax"] {
        assert!(cookie.split("; ").any(|part| part == attribute), "{cookie}");
    }
    assert!(!cookie.contains("Domain"), "{cookie}");
    Some(cookie.split(';').next().unwrap().to_owned())
}

pub async fn error_of(response: Response) -> String {
    let body: Value = response.json().await.unwrap();
    body["error"].as_str().unwrap().to_owned()
}
