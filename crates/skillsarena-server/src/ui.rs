//! The web app. The built Vue app (`frontend/dist`) is compiled into the
//! binary by `build.rs` whenever it has been built; any path that isn't an API
//! route gets a file or `index.html` (client-side routing).

use axum::http::{StatusCode, Uri, header};
use axum::response::{Html, IntoResponse, Response};

fn asset(path: &str) -> Option<&'static [u8]> {
    crate::embedded::UI
        .iter()
        .find(|(p, _)| *p == path)
        .map(|(_, b)| *b)
}

pub async fn serve(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    if path.starts_with("v1/") || path.starts_with("internal/") {
        return (
            StatusCode::NOT_FOUND,
            axum::Json(serde_json::json!({"error": "not found", "code": "not_found"})),
        )
            .into_response();
    }
    if !path.is_empty()
        && let Some(bytes) = asset(path)
    {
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
            bytes,
        )
            .into_response();
    }
    match asset("index.html") {
        Some(index) => ([(header::CACHE_CONTROL, "no-cache")], Html(index)).into_response(),
        None => Html(
            "<!doctype html><title>skillsarena</title><body style=\"font-family:system-ui;max-width:40rem;margin:4rem auto\">\
             <h1>skillsarena API is running</h1><p>This build doesn't include the web app. Build it with \
             <code>cd frontend &amp;&amp; npm ci &amp;&amp; npm run build</code> and rebuild skillsarena, or for development run \
             <code>npm run dev</code> in <code>frontend/</code> and open the address it prints.</p></body>",
        )
        .into_response(),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_core_pack_is_embedded() {
        assert!(
            crate::embedded::CORE_PACK
                .iter()
                .any(|(p, _)| *p == "csv-dates/CHALLENGE.md")
        );
    }
}
