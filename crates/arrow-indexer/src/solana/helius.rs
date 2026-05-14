use axum::{
    extract::{State, TypedHeader},
    headers::Authorization,
    headers::authorization::Bearer,
    http::StatusCode,
    response::Json,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::Arc;

use arrow_common::kafka::topics;
use crate::IndexerState;
use super::parser::parse_helius_transaction;

// ── Helius Enhanced Transaction Webhook payload ───────────────────────────────

#[derive(Debug, Deserialize)]
pub struct HeliusWebhookPayload(pub Vec<HeliusTransaction>);

#[derive(Debug, Deserialize, Serialize)]
pub struct HeliusTransaction {
    pub signature:         String,
    pub timestamp:         i64,
    pub slot:              u64,
    #[serde(rename = "type")]
    pub tx_type:           String,
    pub source:            Option<String>,
    pub fee:               u64,
    #[serde(rename = "feePayer")]
    pub fee_payer:         String,
    #[serde(rename = "accountData")]
    pub account_data:      Vec<AccountData>,
    #[serde(rename = "tokenTransfers")]
    pub token_transfers:   Vec<TokenTransfer>,
    #[serde(rename = "nativeTransfers")]
    pub native_transfers:  Vec<NativeTransfer>,
    pub events:            Option<HeliusEvents>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct AccountData {
    pub account:               String,
    #[serde(rename = "nativeBalanceChange")]
    pub native_balance_change: i64,
    #[serde(rename = "tokenBalanceChanges")]
    pub token_balance_changes: Vec<TokenBalanceChange>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct TokenBalanceChange {
    pub mint:                  String,
    #[serde(rename = "rawTokenAmount")]
    pub raw_token_amount:      TokenAmount,
    #[serde(rename = "tokenAccount")]
    pub token_account:         String,
    #[serde(rename = "userAccount")]
    pub user_account:          String,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct TokenAmount {
    #[serde(rename = "tokenAmount")]
    pub token_amount: String,
    pub decimals:     u8,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct TokenTransfer {
    #[serde(rename = "fromUserAccount")]
    pub from_user_account:   Option<String>,
    #[serde(rename = "toUserAccount")]
    pub to_user_account:     Option<String>,
    #[serde(rename = "fromTokenAccount")]
    pub from_token_account:  Option<String>,
    #[serde(rename = "toTokenAccount")]
    pub to_token_account:    Option<String>,
    #[serde(rename = "tokenAmount")]
    pub token_amount:        f64,
    pub mint:                String,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct NativeTransfer {
    #[serde(rename = "fromUserAccount")]
    pub from_user_account: Option<String>,
    #[serde(rename = "toUserAccount")]
    pub to_user_account:   Option<String>,
    pub amount:            u64,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct HeliusEvents {
    pub nft:  Option<NftEvent>,
    pub swap: Option<SwapEvent>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct NftEvent {
    pub description: String,
    #[serde(rename = "type")]
    pub nft_type:    String,
    pub amount:      u64,
    pub buyer:       Option<String>,
    pub seller:      Option<String>,
    pub nfts:        Vec<NftInfo>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct NftInfo {
    pub mint:           String,
    #[serde(rename = "tokenStandard")]
    pub token_standard: String,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct SwapEvent {
    #[serde(rename = "innerSwaps")]
    pub inner_swaps: Vec<InnerSwap>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct InnerSwap {
    #[serde(rename = "programInfo")]
    pub program_info:   Option<ProgramInfo>,
    #[serde(rename = "tokenInputs")]
    pub token_inputs:   Vec<TokenTransfer>,
    #[serde(rename = "tokenOutputs")]
    pub token_outputs:  Vec<TokenTransfer>,
    #[serde(rename = "nativeInput")]
    pub native_input:   Option<NativeTransfer>,
    #[serde(rename = "nativeOutput")]
    pub native_output:  Option<NativeTransfer>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct ProgramInfo {
    pub source:           String,
    pub account:          String,
    #[serde(rename = "programName")]
    pub program_name:     String,
    #[serde(rename = "instructionName")]
    pub instruction_name: String,
}

// ── Webhook handler ───────────────────────────────────────────────────────────

pub async fn handle_webhook(
    State(state): State<Arc<IndexerState>>,
    TypedHeader(auth): TypedHeader<Authorization<Bearer>>,
    Json(payload): Json<HeliusWebhookPayload>,
) -> StatusCode {
    if auth.token() != state.helius_secret {
        tracing::warn!("Invalid Helius webhook secret");
        return StatusCode::UNAUTHORIZED;
    }

    for tx in payload.0 {
        let key = tx.signature.clone();

        match parse_helius_transaction(&tx) {
            Ok(parsed) => {
                if let Err(e) = state
                    .publisher
                    .publish(topics::RAW_TXN_SOLANA, &key, &parsed)
                    .await
                {
                    tracing::error!(sig = %key, "Failed to publish to Kafka: {}", e);
                }
            }
            Err(e) => {
                tracing::warn!(sig = %key, "Failed to parse Helius transaction: {}", e);
            }
        }
    }

    StatusCode::OK
}
