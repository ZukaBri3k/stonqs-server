//! `/api/*`: the same routes on both ports. What differs is how a login is handed back — a token
//! in the body on the API port, an `HttpOnly` cookie on the web port (ADR-1002, ADR-1007).

use crate::commands::{self, Outcome};
use crate::devices::Device;
use crate::{Port, Server};
use axum::extract::{ConnectInfo, DefaultBodyLimit, FromRequestParts, Path, State};
use axum::http::request::Parts;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::sse::{Event as SseEvent, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use std::net::SocketAddr;
use std::sync::Arc;

const COOKIE: &str = "stonqs_session";
/// Sent only back to `/api`, only over HTTPS, never to script, never from another site.
const COOKIE_RULES: &str = "Path=/api; HttpOnly; Secure; SameSite=Strict";
/// Step 1 carries no files (ADR-1004 sets limits per command later); a command's arguments fit.
const BODY_LIMIT: usize = 4 * 1024 * 1024;

pub(crate) fn router(server: Arc<Server>, port: Port) -> Router {
    Router::new()
        .route("/api/version", get(version))
        .route("/api/login", post(login))
        .route("/api/session", get(session))
        .route("/api/events", get(events))
        .route("/api/{command}", post(command))
        .layer(DefaultBodyLimit::max(BODY_LIMIT))
        // A portfolio is nobody's cache's business, a proxy's or the browser's.
        .layer(tower_http::set_header::SetResponseHeaderLayer::overriding(
            header::CACHE_CONTROL,
            header::HeaderValue::from_static("no-store"),
        ))
        .layer(Extension(port))
        .with_state(server)
}

/// Unauthenticated: a client compares it with its own before it asks for a password (ADR-1001).
async fn version() -> Json<Value> {
    Json(json!({ "version": env!("CARGO_PKG_VERSION") }))
}

#[derive(Deserialize)]
struct Login {
    password: String,
    #[serde(default)]
    device: String,
}

async fn login(
    State(server): State<Arc<Server>>,
    Extension(port): Extension<Port>,
    ConnectInfo(from): ConnectInfo<SocketAddr>,
    Json(login): Json<Login>,
) -> Response {
    if !server.limiter.attempt(from.ip()) {
        return StatusCode::TOO_MANY_REQUESTS.into_response();
    }
    // A few checks at a time: each one is Argon2id, and a flood of them is a way to stop the box.
    let Ok(_turn) = server.checks.acquire().await else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    let password = login.password;
    let checker = server.clone();
    let right = tokio::task::spawn_blocking(move || checker.password.verify(&password))
        .await
        .unwrap_or(false);
    if !right {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    server.limiter.succeeded(from.ip());
    let profile = server.hosts.profile_for(None).ok();
    let token = match server.devices.issue(&login.device, profile) {
        Ok(token) => token,
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    };
    match port {
        Port::Api => Json(json!({ "token": token })).into_response(),
        Port::Web => {
            let cookie = format!("{COOKIE}={token}; {COOKIE_RULES}; Max-Age=31536000");
            ([(header::SET_COOKIE, cookie)], Json(json!({}))).into_response()
        }
    }
}

async fn session(State(server): State<Arc<Server>>, device: Device) -> Response {
    let profile = server.hosts.profile_for(device.profile.as_deref()).ok();
    Json(json!({ "device": device.name, "profile": profile })).into_response()
}

async fn command(
    State(server): State<Arc<Server>>,
    Path(name): Path<String>,
    device: Device,
    body: axum::body::Bytes,
) -> Response {
    let args: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    let runner = server.clone();
    let id = device.id.clone();
    let outcome = tokio::task::spawn_blocking(move || {
        commands::run(&runner.hosts, &runner.devices, &device, &name, args)
    })
    .await;
    match outcome {
        Ok(Outcome::Answer(Ok(value))) => Json(json!({ "ok": value })).into_response(),
        Ok(Outcome::Answer(Err(err))) => Json(json!({ "err": err })).into_response(),
        Ok(Outcome::OpenProfile(profile)) => match server.devices.set_profile(&id, &profile) {
            Ok(()) => Json(json!({ "ok": null })).into_response(),
            Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
        },
        Ok(Outcome::Unknown) => StatusCode::NOT_FOUND.into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

/// What the device's profile announces, for as long as the device listens (ADR-1003). A device
/// that switches profile reloads, and so listens again to the new one.
async fn events(State(server): State<Arc<Server>>, device: Device) -> Response {
    let finder = server.clone();
    let host = tokio::task::spawn_blocking(move || finder.hosts.for_device(&device)).await;
    let Ok(Ok((_, host))) = host else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let listening = (host.subscribe(), server.stopping.subscribe());
    let stream = futures_util::stream::unfold(listening, |(mut heard, mut stopping)| async move {
        let event = tokio::select! {
            event = heard.recv() => event,
            _ = stopping.wait_for(|stopped| *stopped) => return None,
        };
        let sent = match event {
            Ok(event) => vec![Ok::<_, std::convert::Infallible>(
                SseEvent::default().event(event.name).data(event.payload),
            )],
            // What was missed is unknown: the device is told everything changed.
            Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => crate::hosts::EVERYTHING
                .map(|kind| {
                    Ok(SseEvent::default()
                        .event("data:changed")
                        .data(json!({ "scope": kind }).to_string()))
                })
                .to_vec(),
            Err(tokio::sync::broadcast::error::RecvError::Closed) => return None,
        };
        Some((sent, (heard, stopping)))
    });
    let stream = futures_util::StreamExt::flat_map(stream, futures_util::stream::iter);
    Sse::new(stream).keep_alive(KeepAlive::default()).into_response()
}

/// A logged-in device: a bearer token (the desktop app) or the session cookie (the web).
impl FromRequestParts<Arc<Server>> for Device {
    type Rejection = StatusCode;

    async fn from_request_parts(parts: &mut Parts, server: &Arc<Server>) -> Result<Device, StatusCode> {
        let token = bearer(&parts.headers).or_else(|| cookie(&parts.headers));
        token
            .and_then(|token| server.devices.find(&token))
            .ok_or(StatusCode::UNAUTHORIZED)
    }
}

fn bearer(headers: &HeaderMap) -> Option<String> {
    let value = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    value.strip_prefix("Bearer ").map(str::to_string)
}

fn cookie(headers: &HeaderMap) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .find_map(|pair| {
            pair.trim()
                .strip_prefix(&format!("{COOKIE}="))
                .map(str::to_string)
        })
}
