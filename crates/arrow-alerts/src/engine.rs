use std::sync::Arc;
use std::time::Duration;
use sqlx::PgPool;
use redis::aio::ConnectionManager;

use arrow_common::{
    cache,
    models::{alert::{Alert, AlertType}, transaction::ProcessedTransaction},
};
use crate::channels::NotificationDispatcher;

pub struct AlertEngine {
    db:         PgPool,
    redis:      ConnectionManager,
    dispatcher: Arc<NotificationDispatcher>,
}

impl AlertEngine {
    pub fn new(
        db:         PgPool,
        redis:      ConnectionManager,
        dispatcher: Arc<NotificationDispatcher>,
    ) -> Self {
        Self { db, redis, dispatcher }
    }

    pub async fn evaluate(&self, tx: &ProcessedTransaction) -> anyhow::Result<()> {
        let involved: Vec<&str> = tx.affected_addresses.iter().map(|s| s.as_str()).collect();

        let alerts: Vec<Alert> = sqlx::query_as!(
            Alert,
            r#"
            SELECT a.id, a.profile_id, a.name,
                   a.alert_type AS "alert_type: AlertType",
                   a.chain, a.conditions, a.channels,
                   a.is_active, a.cooldown_seconds, a.created_at
            FROM alerts a
            JOIN alert_wallet_watches aww ON a.id = aww.alert_id
            WHERE aww.wallet_address = ANY($1)
              AND a.is_active = true
            "#,
            &involved,
        )
        .fetch_all(&self.db)
        .await?;

        for alert in &alerts {
            if self.should_fire(alert, tx).await? {
                self.fire_alert(alert, tx).await?;
            }
        }

        Ok(())
    }

    async fn should_fire(&self, alert: &Alert, tx: &ProcessedTransaction) -> anyhow::Result<bool> {
        let rate_key = cache::alert_ratelimit_key(
            &alert.id.to_string(),
            tx.from_address.as_deref().unwrap_or(""),
        );

        let mut redis = self.redis.clone();
        let already_fired: bool = redis::cmd("EXISTS")
            .arg(&rate_key)
            .query_async(&mut redis)
            .await
            .unwrap_or(false);

        if already_fired {
            return Ok(false);
        }

        let matches = self.evaluate_conditions(alert, tx)?;

        if matches {
            redis::cmd("SETEX")
                .arg(&rate_key)
                .arg(alert.cooldown_seconds)
                .arg(1)
                .query_async::<_, ()>(&mut redis)
                .await
                .ok();
        }

        Ok(matches)
    }

    fn evaluate_conditions(&self, alert: &Alert, tx: &ProcessedTransaction) -> anyhow::Result<bool> {
        match alert.alert_type {
            AlertType::LargeTransfer => {
                let threshold = alert.conditions
                    .get("threshold_usd")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(10_000.0);
                Ok(tx.usd_value >= threshold)
            }
            AlertType::NftActivity => {
                Ok(tx.transaction_type == "NFT_SALE"
                    || tx.transaction_type == "NFT_LISTING"
                    || tx.transaction_type == "NFT_MINT")
            }
            AlertType::TokenMovement => {
                let watched_mint = alert.conditions
                    .get("token_mint")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                Ok(tx.token_mints.iter().any(|m| m == watched_mint))
            }
            AlertType::WalletActivity => Ok(true),
            AlertType::SmartMoney => {
                // Phase 2: check Redis set of known smart money wallets
                Ok(false)
            }
            AlertType::PriceChange => {
                // Phase 2: price feed driven
                Ok(false)
            }
        }
    }

    async fn fire_alert(&self, alert: &Alert, tx: &ProcessedTransaction) -> anyhow::Result<()> {
        tracing::info!(
            alert_id = %alert.id,
            tx = %tx.signature,
            alert_type = ?alert.alert_type,
            "Firing alert"
        );

        sqlx::query!(
            r#"
            INSERT INTO alert_events
                (id, alert_id, chain, tx_signature, triggered_at, payload, delivery_status)
            VALUES
                (gen_random_uuid(), $1, $2, $3, NOW(), $4, 'pending')
            "#,
            alert.id,
            tx.chain,
            tx.signature,
            serde_json::to_value(tx)?,
        )
        .execute(&self.db)
        .await?;

        self.dispatcher.dispatch(alert, tx).await?;

        Ok(())
    }
}
