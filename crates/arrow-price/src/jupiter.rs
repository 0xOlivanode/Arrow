use redis::aio::ConnectionManager;
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::Arc;

use arrow_common::kafka::{topics, KafkaPublisher};

const TRACKED_SOLANA_MINTS: &[&str] = &[
    "So11111111111111111111111111111111111111112",  // SOL (wrapped)
    "EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v", // USDC
    "Es9vMFrzaCERmJfrF4H2FYD4KCoNkY11McCe8BenwNYB", // USDT
    "DezXAZ8z7PnrnRJjz3wXBoRgixCa6xjnB7YaB1pPB263", // BONK
    "JUPyiwrYJFskUPiHa7hkeR8VUtAeFoSYbKedZNsDvCN",  // JUP
    "HZ1JovNiVvGrGNiiYvEozEVgZ58xaU3RKwX8eACQBCt3", // PYTH
];

#[derive(Debug, Deserialize)]
struct JupiterPriceData {
    price: String,
}

#[derive(Debug, Deserialize)]
struct JupiterResponse {
    data: HashMap<String, JupiterPriceData>,
}

pub async fn poll_prices(
    http:      &reqwest::Client,
    redis:     &mut ConnectionManager,
    publisher: &Arc<KafkaPublisher>,
) -> anyhow::Result<()> {
    let ids = TRACKED_SOLANA_MINTS.join(",");
    let url = format!(
        "{}/price?ids={}",
        std::env::var("JUPITER_PRICE_API").unwrap_or_else(|_| "https://price.jup.ag/v6".into()),
        ids
    );

    let response: JupiterResponse = http.get(&url).send().await?.json().await?;

    for (mint, price_data) in &response.data {
        let price: f64 = price_data.price.parse().unwrap_or(0.0);

        // Cache by mint address for indexer enrichment
        let key = format!("price:solana:{}", mint);
        redis::cmd("SETEX")
            .arg(&key)
            .arg(30_u64)
            .arg(price.to_string())
            .query_async::<_, ()>(redis)
            .await
            .ok();

        let event = serde_json::json!({
            "token_address": mint,
            "chain":         "solana",
            "price_usd":     price,
            "source":        "jupiter",
            "timestamp":     chrono::Utc::now(),
        });
        publisher.publish(topics::PRICE_UPDATES, mint, &event).await.ok();
    }

    tracing::debug!("Updated {} Solana token prices from Jupiter", response.data.len());
    Ok(())
}
