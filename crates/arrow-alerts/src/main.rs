use std::sync::Arc;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

mod channels;
mod consumer;
mod engine;
mod rules;

use channels::NotificationDispatcher;
use engine::AlertEngine;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv().ok();
    tracing_subscriber::registry()
        .with(tracing_subscriber::EnvFilter::new(
            std::env::var("RUST_LOG")
                .unwrap_or_else(|_| "arrow_alerts=debug".into()),
        ))
        .with(tracing_subscriber::fmt::layer().json())
        .init();

    let db = arrow_common::db::create_pool(&std::env::var("DATABASE_URL")?).await?;
    let redis = arrow_common::cache::create_connection_manager(
        &std::env::var("REDIS_ALERTS_URL").unwrap_or_else(|_| std::env::var("REDIS_URL").unwrap()),
    ).await?;

    let dispatcher = Arc::new(NotificationDispatcher::new());
    let engine     = Arc::new(AlertEngine::new(db, redis, dispatcher));

    tracing::info!("Arrow Alerts service starting");
    consumer::run(engine).await?;

    Ok(())
}
