use std::sync::Arc;

use launcher_session_bridge::{CloseKind, Params, Proxy, ProxyEvent, ProxyOptions};
use tauri::{AppHandle, Manager};
use tokio::sync::Mutex;

#[derive(Default)]
pub struct SessionBridgeState {
    proxy: Mutex<Option<Proxy>>,
}

fn state(app: &AppHandle) -> Arc<SessionBridgeState> {
    if let Some(state) = app.try_state::<Arc<SessionBridgeState>>() {
        return Arc::clone(&state);
    }
    app.manage(Arc::new(SessionBridgeState::default()));
    Arc::clone(&app.state::<Arc<SessionBridgeState>>())
}

/// Starts a proxy in front of `host:port` and returns the local port to point `DreamSeeker` at, or
/// `None` to connect directly (the proxy couldn't start).
pub async fn route(
    app: &AppHandle,
    host: &str,
    port: &str,
    server_id: Option<String>,
) -> Option<u16> {
    let state = state(app);
    let mut current = state.proxy.lock().await;
    current.take();

    let mut options = ProxyOptions::default();
    if let Some(server_id) = server_id {
        options.refresh_params = Some(Arc::new(move |params: Params| {
            let server_id = server_id.clone();
            Box::pin(async move { with_fresh_ticket(params, &server_id).await })
        }));
    }

    match Proxy::start(format!("{host}:{port}"), options).await {
        Ok((proxy, events)) => {
            let local_port = proxy.port();
            tracing::info!(upstream = %format!("{host}:{port}"), local_port, "Routing through the session bridge");
            tauri::async_runtime::spawn(log_events(events));
            *current = Some(proxy);
            Some(local_port)
        }
        Err(e) => {
            tracing::warn!("Session bridge unavailable, connecting directly: {e}");
            None
        }
    }
}

pub async fn close(app: &AppHandle) {
    if let Some(state) = app.try_state::<Arc<SessionBridgeState>>() {
        state.proxy.lock().await.take();
    }
}

async fn with_fresh_ticket(mut params: Params, server_id: &str) -> Params {
    if params.get("auth_ticket").is_none() {
        return params;
    }
    let token = match crate::auth::TokenStorage::get_tokens() {
        Ok(Some(tokens)) if !crate::auth::TokenStorage::is_expired() => tokens.access_token,
        Ok(_) => {
            tracing::warn!("Reconnect: hub authentication expired, keeping the old ticket");
            return params;
        }
        Err(e) => {
            tracing::warn!("Reconnect: failed to read auth tokens ({e}), keeping the old ticket");
            return params;
        }
    };
    match crate::hwid::exchange_hub_ticket(&token, server_id).await {
        Ok(ticket) => {
            tracing::info!(server_id, "Reconnect: minted a fresh hub ticket");
            params.set("auth_ticket", ticket);
        }
        Err(e) => {
            tracing::warn!("Reconnect: failed to mint a hub ticket ({e}), keeping the old one");
        }
    }
    params
}

async fn log_events(mut events: tokio::sync::mpsc::UnboundedReceiver<ProxyEvent>) {
    while let Some(event) = events.recv().await {
        match event {
            ProxyEvent::Login {
                conn,
                repeat: true,
                restored,
            } => tracing::info!(conn, restored, "Reconnect login through the session bridge"),
            ProxyEvent::Closed(report) => {
                let how = match report.kind() {
                    CloseKind::ClientLeft => "client left (quit or .reconnect)",
                    CloseKind::ServerClosed => "server closed the connection",
                    CloseKind::Lost => "connection lost",
                };
                tracing::info!(
                    conn = report.conn,
                    lifetime_s = report.lifetime.as_secs(),
                    "Game connection ended: {how}"
                );
            }
            _ => {}
        }
    }
}
