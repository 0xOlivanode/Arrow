use redis::aio::ConnectionManager;
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::Arc;

use arrow_common::kafka::KafkaPublisher;

/// DeFiLlama prices API — useful for long-tail tokens not on CoinGecko.
pub async fn get_prices(
    http:   &reqwest::Client,
    tokens: &[(&str, &str)], // [(chain, address)]
) -> anyhow::Result<HashMap<String, f64>> {
    let coins: Vec<String> = tokens
        .iter()
        .map(|(chain, addr)| format!("{}:{}", chain, addr))
        .collect();

    let url = format!(
        "https://coins.llama.fi/prices/current/{}",
        coins.join(",")
    );

    #[derive(Deserialize)]
    struct LlamaResponse {
        coins: HashMap<String, LlamaCoin>,
    }

    #[derive(Deserialize)]
    struct LlamaCoin {
        price: f64,
        symbol: String,
    }

    let response: LlamaResponse = http.get(&url).send().await?.json().await?;

    Ok(response.coins
        .into_iter()
        .map(|(k, v)| (k, v.price))
        .collect())
}
