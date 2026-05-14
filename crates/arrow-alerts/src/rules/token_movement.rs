use arrow_common::models::{alert::Alert, transaction::ProcessedTransaction};

pub fn evaluate(alert: &Alert, tx: &ProcessedTransaction) -> bool {
    let watched = match alert.conditions.get("token_mint").and_then(|v| v.as_str()) {
        Some(mint) => mint,
        None       => return false,
    };

    let min_amount = alert.conditions
        .get("min_amount_usd")
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);

    let token_match = tx.token_mints.iter().any(|m| m == watched);
    let amount_ok   = tx.usd_value >= min_amount;

    token_match && amount_ok
}
