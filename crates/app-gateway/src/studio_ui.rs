//! The Studio is the Next.js `/studio` page. `npm run build` in `apps/web` prerenders it, and the
//! gateway serves that HTML and its `/_next/static` files. One process then serves the app and
//! the API it calls, and the look is the one the Next.js build produces.
//!
//! When the build is missing, `/studio` redirects to `STUDIO_URL` (default `http://localhost:3000/studio`).

use std::path::{Component, Path, PathBuf};

use axum::{
    extract::Path as AxumPath,
    http::{header, StatusCode},
    response::{IntoResponse, Redirect, Response},
};

/// `STUDIO_BUILD_DIR`, or `apps/web/.next` in this workspace.
pub fn studio_build_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("STUDIO_BUILD_DIR") {
        return PathBuf::from(dir);
    }
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .parent()
        .and_then(Path::parent)
        .unwrap_or_else(|| Path::new("."))
        .join("apps/web/.next")
}

fn fallback_redirect() -> Response {
    let url =
        std::env::var("STUDIO_URL").unwrap_or_else(|_| "http://localhost:3000/studio".to_string());
    Redirect::temporary(&url).into_response()
}

pub async fn studio_workspace_handler() -> Response {
    let html_path = studio_build_dir().join("server/app/studio.html");
    match tokio::task::spawn_blocking(move || std::fs::read(html_path)).await {
        Ok(Ok(bytes)) => (
            [
                (header::CONTENT_TYPE, "text/html; charset=utf-8"),
                (header::CACHE_CONTROL, "no-cache"),
            ],
            bytes,
        )
            .into_response(),
        _ => fallback_redirect(),
    }
}

/// Only plain file names inside the build's `static` folder. No `..`, no empty or hidden segments.
fn safe_static_path(raw: &str) -> Option<PathBuf> {
    let path = Path::new(raw);
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => {
                let text = part.to_str()?;
                if text.starts_with('.') {
                    return None;
                }
                out.push(text);
            }
            _ => return None,
        }
    }
    if out.as_os_str().is_empty() {
        None
    } else {
        Some(out)
    }
}

fn content_type_for(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).unwrap_or("") {
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "map" => "application/json",
        "html" => "text/html; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "wasm" => "application/wasm",
        "txt" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

/// Serves `/_next/static/<path>` from the Next.js build. Hashed file names are cached for a year.
pub async fn next_static_handler(AxumPath(asset): AxumPath<String>) -> Response {
    // The route captures everything after /_next/, so the path starts with "static/".
    let Some(rel) = safe_static_path(&asset) else {
        return (StatusCode::NOT_FOUND, "not found").into_response();
    };
    if rel.components().next().and_then(|c| c.as_os_str().to_str()) != Some("static") {
        return (StatusCode::NOT_FOUND, "not found").into_response();
    }
    let file = studio_build_dir().join(&rel);
    let content_type = content_type_for(&file);
    match tokio::task::spawn_blocking(move || std::fs::read(file)).await {
        Ok(Ok(bytes)) => (
            [
                (header::CONTENT_TYPE, content_type),
                (header::CACHE_CONTROL, "public, max-age=31536000, immutable"),
            ],
            bytes,
        )
            .into_response(),
        _ => (StatusCode::NOT_FOUND, "not found").into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_traversal_and_hidden_segments() {
        assert!(safe_static_path("../secret").is_none());
        assert!(safe_static_path("chunks/../../x").is_none());
        assert!(safe_static_path(".env").is_none());
        assert!(safe_static_path("chunks/.hidden.js").is_none());
        assert!(safe_static_path("").is_none());
        assert_eq!(
            safe_static_path("chunks/app.js").unwrap(),
            PathBuf::from("chunks/app.js")
        );
    }
}
