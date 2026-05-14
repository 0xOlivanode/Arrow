use std::sync::Arc;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

mod behavior;
mod consumer;
mod pnl;
mod portfolio;
mod snapshots;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv().ok();
    tracing_subscriber::registry()
        .with(tracing_subscriber::EnvFilter::new(
            std::env::var("RUST_LOG")
                .unwrap_or_else(|_| "arrow_analytics=debug".into()),
        ))
        .with(tracing_subscriber::fmt::layer().json())
        .init();

    let db    = arrow_common::db::create_pool(&std::env::var("DATABASE_URL")?).await?;
    let redis = arrow_common::cache::create_connection_manager(&std::env::var("REDIS_URL")?).await?;

    tracing::info!("Arrow Analytics service starting");

    // Run snapshot scheduler and Kafka consumer concurrently
    tokio::join!(
        snapshots::run_scheduler(db.clone(), redis.clone()),
        consumer::run(db.clone(), redis.clone()),
    );

    Ok(())
}
