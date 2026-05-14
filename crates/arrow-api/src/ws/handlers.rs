use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        Extension, State,
    },
    response::Response,
};
use futures::{sink::SinkExt, stream::StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::Arc;

use crate::{middleware::auth::AuthUser, state::AppState};

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum ClientMessage {
    Subscribe   { wallets: Vec<String> },
    Unsubscribe { wallets: Vec<String> },
    Ping,
}

#[derive(Debug, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum ServerMessage {
    Pong,
    Error       { message: String },
    Connected   { connection_id: String },
}

pub async fn ws_handler(
    ws: WebSocketUpgrade,
    Extension(auth): Extension<AuthUser>,
    State(state): State<Arc<AppState>>,
) -> Response {
    ws.on_upgrade(move |socket| handle_socket(socket, auth, state))
}

async fn handle_socket(socket: WebSocket, auth: AuthUser, state: Arc<AppState>) {
    let (conn_id, mut rx) = state.ws_hub.connect().await;
    let (mut sender, mut receiver) = socket.split();

    // Send connection confirmation
    let welcome = serde_json::to_string(&ServerMessage::Connected {
        connection_id: conn_id.to_string(),
    })
    .unwrap_or_default();
    let _ = sender.send(Message::Text(welcome.into())).await;

    // Task: relay hub events to WebSocket client
    let mut send_task = tokio::spawn(async move {
        while let Some(event) = rx.recv().await {
            let text = serde_json::to_string(&event).unwrap_or_default();
            if sender.send(Message::Text(text.into())).await.is_err() {
                break;
            }
        }
    });

    // Task: receive client messages (subscribe/unsubscribe/ping)
    let hub        = state.ws_hub.clone();
    let conn_id_c  = conn_id;
    let mut recv_task = tokio::spawn(async move {
        while let Some(Ok(msg)) = receiver.next().await {
            match msg {
                Message::Text(text) => {
                    match serde_json::from_str::<ClientMessage>(&text) {
                        Ok(ClientMessage::Subscribe { wallets }) => {
                            // Limit subscriptions per connection
                            let limited: Vec<_> = wallets.into_iter().take(50).collect();
                            hub.subscribe(conn_id_c, limited).await;
                        }
                        Ok(ClientMessage::Unsubscribe { wallets }) => {
                            hub.unsubscribe(conn_id_c, wallets).await;
                        }
                        Ok(ClientMessage::Ping) => {
                            // pong is sent back through hub broadcast — or handle inline
                        }
                        Err(_) => {}
                    }
                }
                Message::Close(_) => break,
                _                 => {}
            }
        }
    });

    // Abort peer task when either side disconnects
    tokio::select! {
        _ = &mut send_task => recv_task.abort(),
        _ = &mut recv_task => send_task.abort(),
    }

    state.ws_hub.disconnect(conn_id).await;
    tracing::debug!(conn = %conn_id, user = %auth.user_id, "WebSocket disconnected");
}
