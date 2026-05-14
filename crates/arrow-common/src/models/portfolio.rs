use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Portfolio {
    pub profile_id:    Uuid,
    pub total_usd:     f64,
    pub change_24h:    f64,
    pub change_24h_pct: f64,
    pub breakdown:     Vec<PortfolioToken>,
    pub wallets:       Vec<WalletPortionSummary>,
    pub updated_at:    DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PortfolioToken {
    pub token_address: String,
    pub symbol:        String,
    pub name:          String,
    pub logo_uri:      Option<String>,
    pub total_amount:  f64,
    pub usd_price:     f64,
    pub usd_value:     f64,
    pub allocation_pct: f64,
    pub chains:        Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WalletPortionSummary {
    pub address:   String,
    pub chain:     String,
    pub label:     Option<String>,
    pub usd_value: f64,
    pub pct:       f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PortfolioHistory {
    pub profile_id: Uuid,
    pub period:     String,
    pub data_points: Vec<PortfolioDataPoint>,
    pub start_value: f64,
    pub end_value:   f64,
    pub change_pct:  f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PortfolioDataPoint {
    pub timestamp:  DateTime<Utc>,
    pub usd_value:  f64,
    pub breakdown:  HashMap<String, f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PnlSummary {
    pub profile_id:       Uuid,
    pub realized_pnl:     f64,
    pub unrealized_pnl:   f64,
    pub total_pnl:        f64,
    pub pnl_by_token:     Vec<TokenPnl>,
    pub best_trade:       Option<TradeResult>,
    pub worst_trade:      Option<TradeResult>,
    pub calculated_at:    DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenPnl {
    pub token_address: String,
    pub symbol:        String,
    pub realized:      f64,
    pub unrealized:    f64,
    pub total:         f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TradeResult {
    pub token_symbol:  String,
    pub buy_price:     f64,
    pub sell_price:    f64,
    pub pnl:           f64,
    pub pnl_pct:       f64,
    pub tx_signature:  String,
}
