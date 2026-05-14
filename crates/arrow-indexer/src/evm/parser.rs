use chrono::Utc;
use arrow_common::models::transaction::{ProcessedTransaction, TokenTransferEvent, TransactionType};
use super::alchemy::AlchemyActivity;

pub fn parse_alchemy_activity(
    activity: &AlchemyActivity,
    network: &str,
) -> anyhow::Result<ProcessedTransaction> {
    let chain = network_to_chain(network);
    let tx_type = classify_activity(activity);

    let affected_addresses = {
        let mut addrs = vec![activity.from_address.clone()];
        if let Some(to) = &activity.to_address {
            addrs.push(to.clone());
        }
        addrs
    };

    let token_transfers = if activity.category == "token" {
        vec![TokenTransferEvent {
            token_address: activity.raw_contract
                .as_ref()
                .and_then(|c| c.address.clone())
                .unwrap_or_default(),
            token_symbol:  activity.asset.clone(),
            from_address:  Some(activity.from_address.clone()),
            to_address:    activity.to_address.clone(),
            amount:        activity.raw_contract
                .as_ref()
                .and_then(|c| c.value.clone())
                .unwrap_or_default(),
            decimals:      activity.raw_contract
                .as_ref()
                .and_then(|c| c.decimal.as_ref())
                .and_then(|d| d.parse().ok())
                .unwrap_or(18),
            usd_value:     None,
        }]
    } else {
        vec![]
    };

    let block_number = i64::from_str_radix(
        activity.block_num.trim_start_matches("0x"),
        16,
    ).ok();

    Ok(ProcessedTransaction {
        id:               None,
        chain:            chain.to_string(),
        signature:        activity.hash.clone(),
        block_number,
        slot:             None,
        block_time:       Utc::now(), // Alchemy doesn't include timestamp in activity webhook
        from_address:     Some(activity.from_address.clone()),
        to_address:       activity.to_address.clone(),
        transaction_type: tx_type.as_str().to_string(),
        program_source:   None,
        native_amount:    activity.value,
        usd_value:        0.0,
        fee:              None,
        status:           "confirmed".to_string(),
        token_mints:      token_transfers.iter().map(|t| t.token_address.clone()).collect(),
        affected_addresses,
        token_transfers,
        raw_data:         serde_json::to_value(activity).unwrap_or_default(),
    })
}

fn classify_activity(activity: &AlchemyActivity) -> TransactionType {
    match activity.category.as_str() {
        "token"    => TransactionType::Transfer,
        "internal" => TransactionType::Transfer,
        "external" => {
            if activity.erc721_token_id.is_some() || activity.erc1155_metadata.is_some() {
                TransactionType::NftSale
            } else {
                TransactionType::Transfer
            }
        }
        _ => TransactionType::Unknown,
    }
}

fn network_to_chain(network: &str) -> &'static str {
    match network {
        "ETH_MAINNET"  => "ethereum",
        "BASE_MAINNET" => "base",
        "ARB_MAINNET"  => "arbitrum",
        "MATIC_MAINNET" => "polygon",
        _              => "ethereum",
    }
}
