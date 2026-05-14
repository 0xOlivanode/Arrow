use std::sync::Arc;
use std::time::Duration;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

mod cache;
mod coingecko;
mod defillama;
mod jupiter;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv().ok();
    tracing_subscriber::registry()
        .with(tracing_subscriber::EnvFilter::new(
            std::env::var("RUST_LOG")
                .unwrap_or_else(|_| "arrow_price=debug".into()),
        ))
        .with(tracing_subscriber::fmt::layer().json())
        .init();

    let redis  = arrow_common::cache::create_connection_manager(&std::env::var("REDIS_URL")?).await?;
    let kafka  = Arc::new(arrow_common::kafka::KafkaPublisher::new(&std::env::var("KAFKA_BROKERS")?)?);
    let http   = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .user_agent("ArrowApp/1.0")
        .build()?;

    tracing::info!("Arrow Price service starting");

    // Poll CoinGecko every 30 seconds for top tokens
    let cg_redis  = redis.clone();
    let cg_kafka  = kafka.clone();
    let cg_http   = http.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(30));
        loop {
            interval.tick().await;
            if let Err(e) = coingecko::poll_prices(&cg_http, &mut cg_redis.clone(), &cg_kafka).await {
                tracing::error!("CoinGecko poll error: {}", e);
            }
        }
    });

    // Poll Jupiter (Solana on-chain prices) every 15 seconds
    let jup_redis = redis.clone();
    let jup_kafka = kafka.clone();
    let jup_http  = http.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(15));
        loop {
            interval.tick().await;
            if let Err(e) = jupiter::poll_prices(&jup_http, &mut jup_redis.clone(), &jup_kafka).await {
                tracing::error!("Jupiter poll error: {}", e);
            }
        }
    });

    // Keep alive
    tokio::signal::ctrl_c().await?;
    Ok(())
}
