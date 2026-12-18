use axum::http::{HeaderValue, Uri, header};
use axum::response::Response;

const CSP: &str = "default-src 'none'; script-src 'self'; worker-src 'self'; \
    connect-src 'self'; style-src 'self'; img-src 'self'; base-uri 'self'; \
    form-action 'none'; frame-ancestors 'none'";
/// The match worker compiles WebAssembly, which the page itself never does.
const WORKER_CSP: &str = "default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; \
    connect-src 'self'";

/// Adds security headers to every response.
pub async fn add(uri: Uri, mut response: Response) -> Response {
    let path = uri.path();
    let is_worker = path.starts_with("/worker-");
    let headers = response.headers_mut();
    for (name, value) in [
        (
            header::CONTENT_SECURITY_POLICY,
            if is_worker { WORKER_CSP } else { CSP },
        ),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::REFERRER_POLICY, "no-referrer"),
        (
            header::CACHE_CONTROL,
            // Answers of the API can be private. Browsers may keep files, but must ask
            // whether they have changed.
            if path.starts_with("/api/") {
                "no-store"
            } else {
                "no-cache"
            },
        ),
        (
            header::HeaderName::from_static("cross-origin-opener-policy"),
            "same-origin",
        ),
        (
            header::HeaderName::from_static("cross-origin-resource-policy"),
            "same-origin",
        ),
    ] {
        headers.insert(name, HeaderValue::from_static(value));
    }
    response
}
