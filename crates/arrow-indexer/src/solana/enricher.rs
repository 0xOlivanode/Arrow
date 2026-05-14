use arrow_common::models::transaction::ProcessedTransaction;

/// Known DeFi program IDs for Solana — used to tag transactions with protocol source.
const PROGRAM_MAP: &[(&str, &str)] = &[
    ("JUP6LkbZbjS1jKKwapdHNy74zcZ3tLUZoi5QNyVTaV4", "Jupiter"),
    ("9xQeWvG816bUx9EPjHmaT23yvVM2ZWbrrpZb9PusVFin", "Serum"),
    ("675kPX9MHTjS2zt1qfr1NYHuzeLXfQM9H24wFSUt1Mp8",  "Raydium"),
    ("whirLbMiicVdio4qvUfM5KAg6Ct8VwpYzGff3uctyCc",   "Orca Whirlpool"),
    ("M2mx93ekt1fmXSVkTrUL9xVFHkmME8HTUi5Cyc5aF7K",   "Magic Eden"),
    ("HYPERfwdTjyJ2SCaKHmpF2MtrXqWxrsotYDsTrshHWq8", "Hyperspace"),
    ("TSWAPaqyCSx2KABk68Shruf4rp7CxcAi9LVKatKoGkK",   "Tensor"),
    ("MarBmsSgKXdrN1egZf5sqe1TMai9K1rChYNDJgjq7aD",   "Marinade"),
    ("So1endDq2YkqhipRh3WViPa8hdiSpxWy6z3Z6tMCpAo",   "Solend"),
];

pub fn identify_protocol(program_account: &str) -> Option<&'static str> {
    PROGRAM_MAP
        .iter()
        .find(|(id, _)| *id == program_account)
        .map(|(_, name)| *name)
}

/// Enrich a processed transaction with protocol identification and token symbols.
/// Prices are looked up from Redis cache populated by arrow-price service.
pub async fn enrich(
    tx: &mut ProcessedTransaction,
    redis: &mut redis::aio::ConnectionManager,
) -> anyhow::Result<()> {
    // Tag protocol source from raw_data program accounts
    if tx.program_source.is_none() {
        if let Some(accounts) = tx.raw_data.get("accountData").and_then(|v| v.as_array()) {
            for account in accounts {
                if let Some(addr) = account.get("account").and_then(|v| v.as_str()) {
                    if let Some(protocol) = identify_protocol(addr) {
                        tx.program_source = Some(protocol.to_string());
                        break;
                    }
                }
            }
        }
    }

    // Look up SOL price for native amount → USD conversion
    if let Some(native_amount) = tx.native_amount {
        let price_key = "price:solana:native";
        let sol_price: Option<f64> = redis::cmd("GET")
            .arg(price_key)
            .query_async::<_, Option<String>>(redis)
            .await
            .ok()
            .flatten()
            .and_then(|s| s.parse().ok());

        if let Some(price) = sol_price {
            tx.usd_value = native_amount * price;
        }
    }

    Ok(())
}
