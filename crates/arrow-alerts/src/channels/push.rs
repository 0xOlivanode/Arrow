use arrow_common::models::{alert::Alert, transaction::ProcessedTransaction};
use serde_json::Value;

/// Push notification — Phase 2 feature. Stub for scaffold.
pub async fn send(
    channel: &Value,
    alert:   &Alert,
    tx:      &ProcessedTransaction,
) -> anyhow::Result<()> {
    let _device_token = channel.get("device_token").and_then(|v| v.as_str())
        .ok_or_else(|| anyhow::anyhow!("Missing device token"))?;

    tracing::info!(alert_id = %alert.id, "Push notification (stub — implement with FCM/APNs)");
    Ok(())
}
