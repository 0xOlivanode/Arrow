use arrow_common::models::{alert::Alert, transaction::ProcessedTransaction};
use serde_json::Value;

pub async fn send(
    http:    &reqwest::Client,
    channel: &Value,
    alert:   &Alert,
    tx:      &ProcessedTransaction,
) -> anyhow::Result<()> {
    let to = channel.get("address").and_then(|v| v.as_str())
        .ok_or_else(|| anyhow::anyhow!("Missing email address"))?;

    let smtp_host = std::env::var("SMTP_HOST").unwrap_or_default();
    let api_key   = std::env::var("SMTP_PASSWORD").unwrap_or_default();

    let body = serde_json::json!({
        "personalizations": [{
            "to": [{ "email": to }]
        }],
        "from": { "email": "alerts@arrowapp.io", "name": "Arrow Alerts" },
        "subject": format!("Arrow Alert: {}", alert.name),
        "content": [{
            "type": "text/plain",
            "value": format!(
                "Your alert '{}' was triggered.\n\nTransaction: {}\nValue: ${:.2}\nChain: {}\n\nView on Arrow: https://arrowapp.io/tx/{}",
                alert.name, tx.signature, tx.usd_value, tx.chain, tx.signature
            )
        }]
    });

    // SendGrid API
    let _ = http
        .post("https://api.sendgrid.com/v3/mail/send")
        .header("Authorization", format!("Bearer {}", api_key))
        .json(&body)
        .send()
        .await?;

    tracing::info!(alert_id = %alert.id, to = %to, "Email alert sent");
    Ok(())
}
