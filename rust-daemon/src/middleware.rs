use axum::extract::Request;
use axum::response::{IntoResponse, Response};
use axum::middleware::Next;
use std::time::Instant;

/// Production middleware: API key check + request logging
pub async fn security_layer(
    req: Request,
    next: Next,
    api_key: String,
) -> Response {
    let start = Instant::now();
    let method = req.method().clone();
    let uri = req.uri().clone();
    let peer = req
        .headers()
        .get("x-forwarded-for")
        .and_then(|h| h.to_str().ok())
        .or_else(|| req.extensions().get::<axum::extract::ConnectInfo<std::net::SocketAddr>>().map(|i| i.0.ip().to_string().as_str()))
        .unwrap_or("unknown")
        .to_string();

    // Skip API key for health endpoint
    if uri.path() != "/health" && uri.path() != "/daemon/health" {
        if !api_key.is_empty() {
            let provided = req
                .headers()
                .get("x-api-key")
                .and_then(|h| h.to_str().ok())
                .unwrap_or("");
            if provided != api_key {
                tracing::warn!("unauthorized request from {} to {}", peer, uri);
                return axum::http::StatusCode::UNAUTHORIZED.into_response();
            }
        }
    }

    let response = next.run(req).await;
    let elapsed = start.elapsed();
    let status = response.status().as_u16();

    if status >= 400 {
        tracing::warn!("{} {} {} – {}ms (from {})", method, uri, status, elapsed.as_millis(), peer);
    } else {
        tracing::info!("{} {} {} – {}ms (from {})", method, uri, status, elapsed.as_millis(), peer);
    }

    response
}
