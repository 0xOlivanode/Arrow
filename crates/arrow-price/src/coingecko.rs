use redis::aio::ConnectionManager;
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use arrow_common::{cache, kafka::{topics, KafkaPublisher}};

const TOP_TOKENS: &[(&str, &str)] = &[
    ("solana",      "sol"),
    ("ethereum",    "eth"),
    ("bitcoin",     "btc"),
    ("usd-coin",    "usdc"),
    ("tether",      "usdt"),
    ("bonk",        "bonk"),
    ("jito-governance-token", "jto"),
    ("jupiter-exchange-solana", "jup"),
    ("pyth-network", "pyth"),
    ("wen-4",       "wen"),
];

#[derive(Debug, Deserialize)]
struct CoinGeckoPrice {
    usd: f64,
}

pub async fn poll_prices(
    http:      &reqwest::Client,
    redis:     &mut ConnectionManager,
    publisher: &Arc<KafkaPublisher>,
) -> anyhow::Result<()> {
    let ids: Vec<&str> = TOP_TOKENS.iter().map(|(id, _)| *id).collect();
    let ids_str = ids.join(",");

    let api_key = std::env::var("COINGECKO_API_KEY").unwrap_or_default();
    let url = format!(
        "https://api.coingecko.com/api/v3/simple/price?ids={}&vs_currencies=usd",
        ids_str
    );

    let response: HashMap<String, CoinGeckoPrice> = http
        .get(&url)
        .header("x-cg-pro-api-key", &api_key)
        .send()
        .await?
        .json()
        .await?;

    for (id, price) in &response {
        let symbol = TOP_TOKENS.iter()
            .find(|(tid, _)| *tid == id.as_str())
            .map(|(_, sym)| *sym)
            .unwrap_or(id.as_str());

        // Cache price with 60-second TTL
        let key = cache::price_key("global", symbol);
        redis::cmd("SETEX")
            .arg(&key)
            .arg(60_u64)
            .arg(price.usd.to_string())
            .query_async::<_, ()>(redis)
            .await
            .ok();

        // Also cache native SOL separately for indexer enrichment
        if symbol == "sol" {
            redis::cmd("SETEX")
                .arg("price:solana:native")
                .arg(60_u64)
                .arg(price.usd.to_string())
                .query_async::<_, ()>(redis)
                .await
                .ok();
        }

        // Publish price update to Kafka
        let event = serde_json::json!({
            "token_id":  id,
            "symbol":    symbol,
            "price_usd": price.usd,
            "source":    "coingecko",
            "timestamp": chrono::Utc::now(),
        });
        publisher.publish(topics::PRICE_UPDATES, symbol, &event).await.ok();
    }

    tracing::debug!("Updated {} token prices from CoinGecko", response.len());
    Ok(())
}
