use sqlx::PgPool;
use uuid::Uuid;

pub async fn analyze(db: &PgPool, profile_id: Uuid) -> anyhow::Result<serde_json::Value> {
    let stats = sqlx::query!(
        r#"
        SELECT
            COUNT(*)                                                    AS total_txns,
            COUNT(*) FILTER (WHERE t.tx_type = 'SWAP')                 AS swap_count,
            COUNT(*) FILTER (WHERE t.tx_type LIKE 'NFT_%')             AS nft_count,
            COUNT(*) FILTER (WHERE t.tx_type = 'TRANSFER')             AS transfer_count,
            COUNT(*) FILTER (WHERE t.tx_type LIKE 'STAKING_%')         AS staking_count,
            COUNT(*) FILTER (WHERE t.tx_type LIKE 'LIQUIDITY_%')       AS liquidity_count,
            COALESCE(AVG(t.usd_value), 0)                              AS avg_txn_usd,
            COALESCE(MAX(t.usd_value), 0)                              AS largest_txn_usd,
            COUNT(DISTINCT DATE_TRUNC('day', t.block_time))            AS active_days,
            COUNT(DISTINCT t.program_source)                           AS distinct_protocols
        FROM transactions t
        JOIN wallets w ON (t.from_address = w.address OR t.to_address = w.address)
        JOIN profiles p ON p.id = w.profile_id
        WHERE p.id = $1
          AND t.block_time > NOW() - INTERVAL '90 days'
        "#,
        profile_id,
    )
    .fetch_one(db)
    .await?;

    let dominant_activity = if stats.swap_count > stats.nft_count
        && stats.swap_count > stats.transfer_count
    {
        "DeFi Trader"
    } else if stats.nft_count > stats.swap_count
        && stats.nft_count > stats.transfer_count
    {
        "NFT Collector"
    } else if stats.staking_count > 0 || stats.liquidity_count > 0 {
        "Yield Farmer"
    } else {
        "HODLer"
    };

    Ok(serde_json::json!({
        "profile_id":          profile_id,
        "period":              "90d",
        "total_transactions":  stats.total_txns,
        "swap_count":          stats.swap_count,
        "nft_count":           stats.nft_count,
        "transfer_count":      stats.transfer_count,
        "staking_count":       stats.staking_count,
        "liquidity_count":     stats.liquidity_count,
        "avg_transaction_usd": stats.avg_txn_usd,
        "largest_transaction": stats.largest_txn_usd,
        "active_days":         stats.active_days,
        "distinct_protocols":  stats.distinct_protocols,
        "dominant_activity":   dominant_activity,
    }))
}
