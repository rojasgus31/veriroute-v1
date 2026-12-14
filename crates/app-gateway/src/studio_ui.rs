use axum::response::Redirect;

/// The Studio lives in the Next.js app. Set `STUDIO_URL` when it is not on localhost:3000.
pub async fn studio_workspace_handler() -> Redirect {
    let url = std::env::var("STUDIO_URL").unwrap_or_else(|_| "http://localhost:3000/studio".to_string());
    Redirect::temporary(&url)
}
