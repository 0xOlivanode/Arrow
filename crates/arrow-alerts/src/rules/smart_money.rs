use arrow_common::models::{alert::Alert, transaction::ProcessedTransaction};

/// Smart money tracking — Phase 2 feature.
/// Requires a Redis set of known smart money wallet addresses.
pub async fn evaluate(
    alert: &Alert,
    tx: &ProcessedTransaction,
    redis: &mut redis::aio::ConnectionManager,
) -> bool {
    let counterparty = match tx.to_address.as_deref() {
        Some(addr) => addr,
        None       => return false,
    };

    let is_smart_money: bool = redis::cmd("SISMEMBER")
        .arg("smart_money:wallets")
        .arg(counterparty)
        .query_async(redis)
        .await
        .unwrap_or(false);

    is_smart_money
}
