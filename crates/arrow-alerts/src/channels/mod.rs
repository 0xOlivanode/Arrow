pub mod email;
pub mod push;
pub mod webhook;

use arrow_common::models::{alert::Alert, transaction::ProcessedTransaction};

pub struct NotificationDispatcher {
    http: reqwest::Client,
}

impl NotificationDispatcher {
    pub fn new() -> Self {
        Self {
            http: reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(10))
                .build()
                .unwrap(),
        }
    }

    pub async fn dispatch(
        &self,
        alert: &Alert,
        tx: &ProcessedTransaction,
    ) -> anyhow::Result<()> {
        let channels: Vec<serde_json::Value> = serde_json::from_value(alert.channels.clone())
            .unwrap_or_default();

        for channel in channels {
            let channel_type = channel.get("type").and_then(|v| v.as_str()).unwrap_or("");

            match channel_type {
                "email"   => email::send(&self.http, &channel, alert, tx).await?,
                "webhook" => webhook::send(&self.http, &channel, alert, tx).await?,
                "push"    => push::send(&channel, alert, tx).await?,
                _         => tracing::warn!("Unknown notification channel: {}", channel_type),
            }
        }

        Ok(())
    }
}
