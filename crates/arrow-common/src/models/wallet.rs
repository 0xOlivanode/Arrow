use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "chain_type", rename_all = "lowercase")]
pub enum Chain {
    Solana,
    Ethereum,
    Base,
    Arbitrum,
    Polygon,
    Starknet,
}

impl Chain {
    pub fn as_str(&self) -> &'static str {
        match self {
            Chain::Solana   => "solana",
            Chain::Ethereum => "ethereum",
            Chain::Base     => "base",
            Chain::Arbitrum => "arbitrum",
            Chain::Polygon  => "polygon",
            Chain::Starknet => "starknet",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct Wallet {
    pub id:                 Uuid,
    pub profile_id:         Uuid,
    pub address:            String,
    pub chain:              Chain,
    pub label:              Option<String>,
    pub category:           Option<String>,
    pub is_primary:         bool,
    pub is_public:          bool,
    pub verified_at:        Option<DateTime<Utc>>,
    pub verification_nonce: Option<String>,
    pub created_at:         DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WalletBalance {
    pub wallet_address: String,
    pub chain:          Chain,
    pub tokens:         Vec<TokenBalance>,
    pub total_usd:      f64,
    pub fetched_at:     DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenBalance {
    pub token_address: String,
    pub symbol:        String,
    pub name:          String,
    pub decimals:      u8,
    pub raw_amount:    String,
    pub ui_amount:     f64,
    pub usd_price:     f64,
    pub usd_value:     f64,
    pub logo_uri:      Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AddWalletRequest {
    pub address:  String,
    pub chain:    Chain,
    pub label:    Option<String>,
    pub category: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VerifyWalletRequest {
    pub address:   String,
    pub chain:     Chain,
    pub signature: String,
    pub nonce:     String,
}
