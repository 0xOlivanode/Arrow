use redis::aio::ConnectionManager;
use sqlx::PgPool;
use std::time::Duration;
use tokio::time;

/// Hourly snapshot scheduler — writes balance_snapshots for all tracked wallets.
pub async fn run_scheduler(db: PgPool, redis: ConnectionManager) {
    let mut interval = time::interval(Duration::from_secs(3600));
    loop {
        interval.tick().await;
        if let Err(e) = take_snapshots(&db, &redis).await {
            tracing::error!("Snapshot error: {}", e);
        }
    }
}

async fn take_snapshots(db: &PgPool, redis: &ConnectionManager) -> anyhow::Result<()> {
    // Get all distinct tracked wallet addresses
    let wallets = sqlx::query!(
        "SELECT DISTINCT address, chain::text FROM wallets WHERE verified_at IS NOT NULL"
    )
    .fetch_all(db)
    .await?;

    tracing::info!("Taking balance snapshots for {} wallets", wallets.len());

    for wallet in wallets {
        let chain   = wallet.chain.unwrap_or_default();
        let address = wallet.address;

        // Read current balance from Redis cache
        let cache_key = arrow_common::cache::wallet_balance_key(&chain, &address);
        let mut redis = redis.clone();

        let cached: Option<String> = redis::cmd("GET")
            .arg(&cache_key)
            .query_async(&mut redis)
            .await
            .unwrap_or(None);

        if let Some(balance_json) = cached {
            if let Ok(balance) = serde_json::from_str::<serde_json::Value>(&balance_json) {
                if let Some(tokens) = balance.get("tokens").and_then(|v| v.as_array()) {
                    for token in tokens {
                        let _ = sqlx::query!(
                            r#"
                            INSERT INTO balance_snapshots
                                (wallet_address, chain, token_address, token_symbol,
                                 balance, usd_price, usd_value, snapshot_at)
                            VALUES ($1, $2::chain_type, $3, $4, $5, $6, $7, NOW())
                            "#,
                            address,
                            chain,
                            token.get("token_address").and_then(|v| v.as_str()).unwrap_or(""),
                            token.get("symbol").and_then(|v| v.as_str()),
                            token.get("raw_amount").and_then(|v| v.as_str()).unwrap_or("0"),
                            token.get("usd_price").and_then(|v| v.as_f64()),
                            token.get("usd_value").and_then(|v| v.as_f64()),
                        )
                        .execute(db)
                        .await;
                    }
                }
            }
        }
    }

    tracing::info!("Snapshot cycle complete");
    Ok(())
}
