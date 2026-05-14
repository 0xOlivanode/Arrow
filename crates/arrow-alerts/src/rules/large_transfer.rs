use arrow_common::models::{alert::Alert, transaction::ProcessedTransaction};

pub fn evaluate(alert: &Alert, tx: &ProcessedTransaction) -> bool {
    let threshold = alert.conditions
        .get("threshold_usd")
        .and_then(|v| v.as_f64())
        .unwrap_or(10_000.0);

    tx.usd_value >= threshold
}
