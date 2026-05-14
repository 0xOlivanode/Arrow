use chrono::{DateTime, TimeZone, Utc};
use arrow_common::models::transaction::{ProcessedTransaction, TokenTransferEvent, TransactionType};
use super::helius::{HeliusTransaction, TokenTransfer};

pub fn parse_helius_transaction(tx: &HeliusTransaction) -> anyhow::Result<ProcessedTransaction> {
    let block_time = Utc.timestamp_opt(tx.timestamp, 0).single()
        .ok_or_else(|| anyhow::anyhow!("Invalid timestamp"))?;

    let tx_type = classify_transaction(tx);

    let affected_addresses = collect_affected_addresses(tx);
    let token_mints        = tx.token_transfers.iter().map(|t| t.mint.clone()).collect();
    let token_transfers    = parse_token_transfers(&tx.token_transfers);

    let (from_address, to_address) = extract_primary_addresses(tx);
    let native_amount = extract_native_amount(tx);
    let program_source = tx.source.clone();

    Ok(ProcessedTransaction {
        id:               None,
        chain:            "solana".to_string(),
        signature:        tx.signature.clone(),
        block_number:     None,
        slot:             Some(tx.slot as i64),
        block_time,
        from_address,
        to_address,
        transaction_type: tx_type.as_str().to_string(),
        program_source,
        native_amount,
        usd_value:        0.0, // enriched downstream after price lookup
        fee:              Some(tx.fee as f64 / 1_000_000_000.0),
        status:           "confirmed".to_string(),
        token_mints,
        affected_addresses,
        token_transfers,
        raw_data:         serde_json::to_value(tx).unwrap_or_default(),
    })
}

fn classify_transaction(tx: &HeliusTransaction) -> TransactionType {
    if let Some(events) = &tx.events {
        if events.nft.is_some() {
            return TransactionType::NftSale;
        }
        if events.swap.is_some() {
            return TransactionType::Swap;
        }
    }

    match tx.tx_type.as_str() {
        "TRANSFER"              => TransactionType::Transfer,
        "SWAP"                  => TransactionType::Swap,
        "NFT_SALE"              => TransactionType::NftSale,
        "NFT_LISTING"           => TransactionType::NftListing,
        "NFT_MINT"              => TransactionType::NftMint,
        "STAKE_SOL"             => TransactionType::StakingDeposit,
        "UNSTAKE_SOL"           => TransactionType::StakingWithdraw,
        "ADD_LIQUIDITY"         => TransactionType::LiquidityAdd,
        "REMOVE_LIQUIDITY"      => TransactionType::LiquidityRemove,
        _                       => TransactionType::Unknown,
    }
}

fn collect_affected_addresses(tx: &HeliusTransaction) -> Vec<String> {
    let mut addresses: Vec<String> = tx
        .account_data
        .iter()
        .map(|a| a.account.clone())
        .collect();
    addresses.sort();
    addresses.dedup();
    addresses
}

fn parse_token_transfers(transfers: &[TokenTransfer]) -> Vec<TokenTransferEvent> {
    transfers
        .iter()
        .map(|t| TokenTransferEvent {
            token_address: t.mint.clone(),
            token_symbol:  None, // enriched downstream
            from_address:  t.from_user_account.clone(),
            to_address:    t.to_user_account.clone(),
            amount:        t.token_amount.to_string(),
            decimals:      9, // default; enriched downstream from token metadata
            usd_value:     None,
        })
        .collect()
}

fn extract_primary_addresses(tx: &HeliusTransaction) -> (Option<String>, Option<String>) {
    // For native transfers, use first transfer's from/to
    if let Some(first) = tx.native_transfers.first() {
        return (first.from_user_account.clone(), first.to_user_account.clone());
    }
    // For token transfers, use first transfer's from/to
    if let Some(first) = tx.token_transfers.first() {
        return (first.from_user_account.clone(), first.to_user_account.clone());
    }
    (Some(tx.fee_payer.clone()), None)
}

fn extract_native_amount(tx: &HeliusTransaction) -> Option<f64> {
    let total: i64 = tx
        .native_transfers
        .iter()
        .map(|t| t.amount as i64)
        .sum();

    if total > 0 {
        Some(total as f64 / 1_000_000_000.0) // lamports → SOL
    } else {
        None
    }
}
