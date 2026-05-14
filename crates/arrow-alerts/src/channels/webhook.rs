use arrow_common::models::{alert::Alert, transaction::ProcessedTransaction};
use serde_json::Value;

pub async fn send(
    http:    &reqwest::Client,
    channel: &Value,
    alert:   &Alert,
    tx:      &ProcessedTransaction,
) -> anyhow::Result<()> {
    let url = channel.get("url").and_then(|v| v.as_str())
        .ok_or_else(|| anyhow::anyhow!("Missing webhook URL"))?;

    let payload = serde_json::json!({
        "alert_id":    alert.id,
        "alert_name":  alert.name,
        "alert_type":  format!("{:?}", alert.alert_type),
        "transaction": {
            "signature":  tx.signature,
            "chain":      tx.chain,
            "type":       tx.transaction_type,
            "usd_value":  tx.usd_value,
            "from":       tx.from_address,
            "to":         tx.to_address,
            "block_time": tx.block_time,
        },
        "triggered_at": chrono::Utc::now(),
    });

    let mut req = http.post(url).json(&payload);

    // Add HMAC signature if secret provided
    if let Some(secret) = channel.get("secret").and_then(|v| v.as_str()) {
        let sig = compute_hmac(secret, &payload.to_string());
        req = req.header("X-Arrow-Signature", sig);
    }

    req.send().await?;

    tracing::info!(alert_id = %alert.id, url = %url, "Webhook alert sent");
    Ok(())
}

fn compute_hmac(secret: &str, body: &str) -> String {
    // Stub: use hmac + sha2 crates in production
    format!("sha256={}", sha256_stub(secret, body))
}

fn sha256_stub(secret: &str, body: &str) -> String {
    // Replace with real HMAC-SHA256 implementation
    format!("{}-{}", &secret[..4.min(secret.len())], body.len())
}
