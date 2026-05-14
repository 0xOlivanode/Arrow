use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "alert_type", rename_all = "snake_case")]
pub enum AlertType {
    LargeTransfer,
    NftActivity,
    TokenMovement,
    SmartMoney,
    WalletActivity,
    PriceChange,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct Alert {
    pub id:               Uuid,
    pub profile_id:       Uuid,
    pub name:             String,
    pub alert_type:       AlertType,
    pub chain:            Option<String>,
    pub conditions:       serde_json::Value,
    pub channels:         serde_json::Value,
    pub is_active:        bool,
    pub cooldown_seconds: i32,
    pub created_at:       DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateAlertRequest {
    pub name:             String,
    pub alert_type:       AlertType,
    pub chain:            Option<String>,
    pub wallet_addresses: Vec<String>,
    pub conditions:       AlertConditions,
    pub channels:         Vec<NotificationChannel>,
    pub cooldown_seconds: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlertConditions {
    /// For LargeTransfer: minimum USD value to trigger
    pub threshold_usd:  Option<f64>,
    /// For TokenMovement: specific token mint/address to watch
    pub token_mint:     Option<String>,
    /// For NftActivity: filter by collection address
    pub collection:     Option<String>,
    /// For PriceChange: percentage change to trigger
    pub price_change_pct: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum NotificationChannel {
    Email   { address: String },
    Webhook { url: String, secret: Option<String> },
    Push    { device_token: String },
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct AlertEvent {
    pub id:              Uuid,
    pub alert_id:        Uuid,
    pub chain:           String,
    pub tx_signature:    Option<String>,
    pub triggered_at:    DateTime<Utc>,
    pub payload:         serde_json::Value,
    pub delivered_at:    Option<DateTime<Utc>>,
    pub delivery_status: String,
}
