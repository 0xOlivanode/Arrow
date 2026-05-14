use redis::aio::ConnectionManager;
use sqlx::PgPool;

use arrow_common::{cache, models::transaction::ProcessedTransaction};

/// Invalidate cached portfolio for any profile that owns one of the affected wallets.
pub async fn invalidate_cache(
    db:    &PgPool,
    redis: &mut ConnectionManager,
    tx:    &ProcessedTransaction,
) -> anyhow::Result<()> {
    let affected: Vec<&str> = tx.affected_addresses.iter().map(|s| s.as_str()).collect();

    let profiles = sqlx::query!(
        r#"
        SELECT DISTINCT p.id
        FROM profiles p
        JOIN wallets w ON w.profile_id = p.id
        WHERE w.address = ANY($1)
        "#,
        &affected,
    )
    .fetch_all(db)
    .await?;

    for profile in profiles {
        let key = cache::portfolio_key(&profile.id.to_string());
        redis::cmd("DEL")
            .arg(&key)
            .query_async::<_, ()>(redis)
            .await
            .ok();

        tracing::debug!(profile_id = %profile.id, "Invalidated portfolio cache");
    }

    Ok(())
}
