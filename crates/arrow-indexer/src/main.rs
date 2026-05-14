use axum::{extract::State, routing::post, Json, Router};
use std::sync::Arc;
use tokio::net::TcpListener;
use tower_http::trace::TraceLayer;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

mod evm;
mod publisher;
mod solana;

use publisher::KafkaPublisher;

pub struct IndexerState {
    pub publisher:       Arc<KafkaPublisher>,
    pub helius_secret:   String,
    pub alchemy_secret:  String,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv().ok();
    tracing_subscriber::registry()
        .with(tracing_subscriber::EnvFilter::new(
            std::env::var("RUST_LOG")
                .unwrap_or_else(|_| "arrow_indexer=debug".into()),
        ))
        .with(tracing_subscriber::fmt::layer().json())
        .init();

    let brokers          = std::env::var("KAFKA_BROKERS")?;
    let helius_secret    = std::env::var("HELIUS_WEBHOOK_SECRET")?;
    let alchemy_secret   = std::env::var("ALCHEMY_WEBHOOK_SECRET")?;

    let publisher = Arc::new(KafkaPublisher::new(&brokers)?);

    let state = Arc::new(IndexerState {
        publisher,
        helius_secret,
        alchemy_secret,
    });

    let app = Router::new()
        .route("/webhooks/helius",  post(solana::helius::handle_webhook))
        .route("/webhooks/alchemy", post(evm::alchemy::handle_webhook))
        .layer(TraceLayer::new_for_http())
        .with_state(state);

    let listener = TcpListener::bind("0.0.0.0:8081").await?;
    tracing::info!("Arrow Indexer listening on {}", listener.local_addr()?);
    axum::serve(listener, app).await?;

    Ok(())
}
