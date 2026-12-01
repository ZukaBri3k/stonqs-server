//! The web port (ADR-1007): the built frontend, and `/api/*` answered in the same process so the
//! page, its API and its cookie share one origin.

use crate::{Port, Server, api};
use axum::Router;
use axum::http::{HeaderName, HeaderValue, header};
use std::path::Path;
use std::sync::Arc;
use tower_http::services::ServeDir;
use tower_http::set_header::SetResponseHeaderLayer;

/// The desktop's own policy (`tauri.conf.json`) without the plugin frames, which a server does not
/// serve (ADR-1005), and with what a page on the open web also needs said.
const POLICY: &str = "default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; \
                      font-src 'self' data:; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; \
                      form-action 'self'";

pub(crate) fn router(server: Arc<Server>, root: &Path) -> Router {
    let fixed = |name: HeaderName, value: &'static str| {
        SetResponseHeaderLayer::overriding(name, HeaderValue::from_static(value))
    };
    api::router(server, Port::Web)
        .fallback_service(ServeDir::new(root))
        .layer(fixed(header::CONTENT_SECURITY_POLICY, POLICY))
        .layer(fixed(header::X_CONTENT_TYPE_OPTIONS, "nosniff"))
        .layer(fixed(header::X_FRAME_OPTIONS, "DENY"))
        .layer(fixed(header::REFERRER_POLICY, "no-referrer"))
}
