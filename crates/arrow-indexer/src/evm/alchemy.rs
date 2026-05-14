use axum::{
    extract::{HeaderMap, State},
    http::StatusCode,
    response::Json,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

use arrow_common::kafka::topics;
use crate::IndexerState;
use super::parser::parse_alchemy_activity;

/// Alchemy Address Activity webhook payload.
#[derive(Debug, Deserialize)]
pub struct AlchemyWebhookPayload {
    #[serde(rename = "webhookId")]
    pub webhook_id: String,
    pub id:         String,
    #[serde(rename = "type")]
    pub event_type: String,
    pub event:      AlchemyEvent,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct AlchemyEvent {
    pub network:  String,
    pub activity: Vec<AlchemyActivity>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct AlchemyActivity {
    #[serde(rename = "fromAddress")]
    pub from_address:   String,
    #[serde(rename = "toAddress")]
    pub to_address:     Option<String>,
    #[serde(rename = "blockNum")]
    pub block_num:      String,
    pub hash:           String,
    pub value:          Option<f64>,
    pub asset:          Option<String>,
    pub category:       String,
    #[serde(rename = "rawContract")]
    pub raw_contract:   Option<RawContract>,
    #[serde(rename = "erc721TokenId")]
    pub erc721_token_id: Option<String>,
    #[serde(rename = "erc1155Metadata")]
    pub erc1155_metadata: Option<Vec<serde_json::Value>>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct RawContract {
    pub value:   Option<String>,
    pub address: Option<String>,
    pub decimal: Option<String>,
}

pub async fn handle_webhook(
    State(state): State<Arc<IndexerState>>,
    headers: HeaderMap,
    Json(payload): Json<AlchemyWebhookPayload>,
) -> StatusCode {
    // Alchemy sends auth token in x-alchemy-signature header (HMAC-SHA256)
    let provided_sig = headers
        .get("x-alchemy-signature")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");

    if !verify_alchemy_signature(&state.alchemy_secret, provided_sig, &payload) {
        tracing::warn!("Invalid Alchemy webhook signature");
        return StatusCode::UNAUTHORIZED;
    }

    for activity in payload.event.activity {
        let key = activity.hash.clone();

        match parse_alchemy_activity(&activity, &payload.event.network) {
            Ok(parsed) => {
                let topic = match payload.event.network.as_str() {
                    "ETH_MAINNET" | "BASE_MAINNET" | "ARB_MAINNET" => topics::RAW_TXN_EVM,
                    _ => topics::RAW_TXN_EVM,
                };

                if let Err(e) = state.publisher.publish(topic, &key, &parsed).await {
                    tracing::error!(hash = %key, "Failed to publish EVM tx: {}", e);
                }
            }
            Err(e) => {
                tracing::warn!(hash = %key, "Failed to parse Alchemy activity: {}", e);
            }
        }
    }

    StatusCode::OK
}

fn verify_alchemy_signature(
    secret: &str,
    provided: &str,
    _payload: &AlchemyWebhookPayload,
) -> bool {
    // Real impl: HMAC-SHA256(secret, raw_body) == provided
    // Stub for scaffold — implement with hmac crate
    !provided.is_empty() || !secret.is_empty()
}
