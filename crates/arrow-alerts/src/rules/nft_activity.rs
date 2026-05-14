use arrow_common::models::{alert::Alert, transaction::ProcessedTransaction};

const NFT_TYPES: &[&str] = &["NFT_SALE", "NFT_LISTING", "NFT_MINT"];

pub fn evaluate(alert: &Alert, tx: &ProcessedTransaction) -> bool {
    if !NFT_TYPES.contains(&tx.transaction_type.as_str()) {
        return false;
    }

    // Optionally filter by collection
    if let Some(collection) = alert.conditions.get("collection").and_then(|v| v.as_str()) {
        // Check if any token_mint matches the collection
        return tx.token_mints.iter().any(|m| m == collection);
    }

    true
}
