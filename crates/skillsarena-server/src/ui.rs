//! The web app. With the `embedded-ui` feature the built Vue app
//! (`frontend/dist`) is compiled into the binary; any path that isn't an API
//! route gets a file or `index.html` (client-side routing).

#[cfg(feature = "embedded-ui")]
use axum::http::header;
use axum::http::{StatusCode, Uri};
use axum::response::{Html, IntoResponse, Response};

#[cfg(feature = "embedded-ui")]
#[derive(rust_embed::RustEmbed)]
#[folder = "../../frontend/dist"]
struct Assets;

#[cfg(feature = "embedded-ui")]
pub async fn serve(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    if path.starts_with("v1/") || path.starts_with("internal/") {
        return (
            StatusCode::NOT_FOUND,
            axum::Json(serde_json::json!({"error": "not found", "code": "not_found"})),
        )
            .into_response();
    }
    if let Some(f) = Assets::get(path).filter(|_| !path.is_empty()) {
        let mime = mime_guess::from_path(path).first_or_octet_stream();
        // Vite puts content hashes in asset names: cache those forever.
        let cache = if path.starts_with("assets/") {
            "public, max-age=31536000, immutable"
        } else {
            "no-cache"
        };
        return (
            [
                (header::CONTENT_TYPE, mime.as_ref().to_string()),
                (header::CACHE_CONTROL, cache.to_string()),
            ],
            f.data.into_owned(),
        )
            .into_response();
    }
    match Assets::get("index.html") {
        Some(f) => (
            [(header::CACHE_CONTROL, "no-cache")],
            Html(f.data.into_owned()),
        )
            .into_response(),
        None => (
            StatusCode::NOT_FOUND,
            "the web app wasn't built into this binary",
        )
            .into_response(),
    }
}

#[cfg(not(feature = "embedded-ui"))]
pub async fn serve(uri: Uri) -> Response {
    if uri.path().starts_with("/v1/") || uri.path().starts_with("/internal/") {
        return (
            StatusCode::NOT_FOUND,
            axum::Json(serde_json::json!({"error": "not found", "code": "not_found"})),
        )
            .into_response();
    }
    Html(
        "<!doctype html><title>skillsarena</title><body style=\"font-family:system-ui;max-width:40rem;margin:4rem auto\">\
         <h1>skillsarena API is running</h1><p>This build doesn't include the web app. For development, run \
         <code>npm run dev</code> in <code>frontend/</code> and open the address it prints; release builds \
         (<code>--features embedded-ui</code>) serve it from here.</p></body>",
    )
    .into_response()
}
