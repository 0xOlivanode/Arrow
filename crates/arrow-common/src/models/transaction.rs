use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use super::wallet::Chain;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TransactionType {
    Transfer,
    Swap,
    NftSale,
    NftListing,
    NftMint,
    StakingDeposit,
    StakingWithdraw,
    LiquidityAdd,
    LiquidityRemove,
    ContractInteraction,
    Unknown,
}

impl TransactionType {
    pub fn as_str(&self) -> &'static str {
        match self {
            TransactionType::Transfer           => "TRANSFER",
            TransactionType::Swap               => "SWAP",
            TransactionType::NftSale            => "NFT_SALE",
            TransactionType::NftListing         => "NFT_LISTING",
            TransactionType::NftMint            => "NFT_MINT",
            TransactionType::StakingDeposit     => "STAKING_DEPOSIT",
            TransactionType::StakingWithdraw    => "STAKING_WITHDRAW",
            TransactionType::LiquidityAdd       => "LIQUIDITY_ADD",
            TransactionType::LiquidityRemove    => "LIQUIDITY_REMOVE",
            TransactionType::ContractInteraction => "CONTRACT_INTERACTION",
            TransactionType::Unknown            => "UNKNOWN",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s {
            "TRANSFER"             => TransactionType::Transfer,
            "SWAP"                 => TransactionType::Swap,
            "NFT_SALE"             => TransactionType::NftSale,
            "NFT_LISTING"          => TransactionType::NftListing,
            "NFT_MINT"             => TransactionType::NftMint,
            "STAKING_DEPOSIT"      => TransactionType::StakingDeposit,
            "STAKING_WITHDRAW"     => TransactionType::StakingWithdraw,
            "LIQUIDITY_ADD"        => TransactionType::LiquidityAdd,
            "LIQUIDITY_REMOVE"     => TransactionType::LiquidityRemove,
            "CONTRACT_INTERACTION" => TransactionType::ContractInteraction,
            _                      => TransactionType::Unknown,
        }
    }
}

/// Canonical processed transaction — chain-agnostic.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessedTransaction {
    pub id:               Option<Uuid>,
    pub chain:            String,
    pub signature:        String,
    pub block_number:     Option<i64>,
    pub slot:             Option<i64>,
    pub block_time:       DateTime<Utc>,
    pub from_address:     Option<String>,
    pub to_address:       Option<String>,
    pub transaction_type: String,
    pub program_source:   Option<String>,
    pub native_amount:    Option<f64>,
    pub usd_value:        f64,
    pub fee:              Option<f64>,
    pub status:           String,
    pub token_mints:      Vec<String>,
    pub affected_addresses: Vec<String>,
    pub token_transfers:  Vec<TokenTransferEvent>,
    pub raw_data:         serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenTransferEvent {
    pub token_address: String,
    pub token_symbol:  Option<String>,
    pub from_address:  Option<String>,
    pub to_address:    Option<String>,
    pub amount:        String,
    pub decimals:      u8,
    pub usd_value:     Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransactionPage {
    pub transactions: Vec<ProcessedTransaction>,
    pub next_cursor:  Option<String>,
    pub has_more:     bool,
}
