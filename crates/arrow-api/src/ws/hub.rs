use futures::StreamExt;
use rdkafka::Message;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use tokio::sync::{mpsc, RwLock};
use uuid::Uuid;

pub type ConnectionId  = Uuid;
pub type WalletAddress = String;

pub struct WsHub {
    connections:   RwLock<HashMap<ConnectionId, mpsc::Sender<Value>>>,
    subscriptions: RwLock<HashMap<WalletAddress, HashSet<ConnectionId>>>,
}

impl WsHub {
    pub fn new() -> Self {
        Self {
            connections:   RwLock::new(HashMap::new()),
            subscriptions: RwLock::new(HashMap::new()),
        }
    }

    pub async fn connect(&self) -> (ConnectionId, mpsc::Receiver<Value>) {
        let id       = Uuid::new_v4();
        let (tx, rx) = mpsc::channel(256);
        self.connections.write().await.insert(id, tx);
        (id, rx)
    }

    pub async fn disconnect(&self, conn_id: ConnectionId) {
        self.connections.write().await.remove(&conn_id);
        let mut subs = self.subscriptions.write().await;
        for watchers in subs.values_mut() {
            watchers.remove(&conn_id);
        }
    }

    pub async fn subscribe(&self, conn_id: ConnectionId, wallets: Vec<WalletAddress>) {
        let mut subs = self.subscriptions.write().await;
        for wallet in wallets {
            subs.entry(wallet).or_default().insert(conn_id);
        }
    }

    pub async fn unsubscribe(&self, conn_id: ConnectionId, wallets: Vec<WalletAddress>) {
        let mut subs = self.subscriptions.write().await;
        for wallet in wallets {
            if let Some(set) = subs.get_mut(&wallet) {
                set.remove(&conn_id);
            }
        }
    }

    pub async fn broadcast_wallet_event(&self, wallet: &str, event: Value) {
        let subs  = self.subscriptions.read().await;
        let conns = self.connections.read().await;

        if let Some(watchers) = subs.get(wallet) {
            for conn_id in watchers {
                if let Some(tx) = conns.get(conn_id) {
                    let _ = tx.try_send(event.clone());
                }
            }
        }
    }

    /// Long-running task: consume Kafka wallet activity → fan-out to WebSocket connections.
    pub async fn run(self: Arc<Self>) {
        let brokers = std::env::var("KAFKA_BROKERS")
            .unwrap_or_else(|_| "localhost:9092".into());

        let consumer = match arrow_common::kafka::create_consumer(
            &brokers,
            "arrow-ws-fanout",
            &[
                arrow_common::kafka::topics::WALLET_ACTIVITY,
                arrow_common::kafka::topics::ALERTS_TRIGGERED,
                arrow_common::kafka::topics::BALANCE_CHANGES,
            ],
        ) {
            Ok(c)  => c,
            Err(e) => {
                tracing::error!("WsHub Kafka consumer failed to start: {}", e);
                return;
            }
        };

        let mut stream = consumer.stream();
        while let Some(msg) = stream.next().await {
            match msg {
                Ok(msg) => {
                    if let Some(payload) = msg.payload() {
                        if let Ok(event) = serde_json::from_slice::<Value>(payload) {
                            if let Some(wallet) = event
                                .get("wallet_address")
                                .and_then(|v| v.as_str())
                            {
                                self.broadcast_wallet_event(wallet, event).await;
                            }
                        }
                    }
                }
                Err(e) => tracing::warn!("WsHub Kafka error: {}", e),
            }
        }
    }
}
