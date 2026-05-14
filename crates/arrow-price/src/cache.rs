use redis::aio::ConnectionManager;

pub async fn get_price(redis: &mut ConnectionManager, chain: &str, token: &str) -> Option<f64> {
    let key = arrow_common::cache::price_key(chain, token);
    redis::cmd("GET")
        .arg(&key)
        .query_async::<_, Option<String>>(redis)
        .await
        .ok()
        .flatten()
        .and_then(|s| s.parse().ok())
}

pub async fn set_price(
    redis: &mut ConnectionManager,
    chain: &str,
    token: &str,
    price: f64,
    ttl_secs: u64,
) -> anyhow::Result<()> {
    let key = arrow_common::cache::price_key(chain, token);
    redis::cmd("SETEX")
        .arg(&key)
        .arg(ttl_secs)
        .arg(price.to_string())
        .query_async::<_, ()>(redis)
        .await?;
    Ok(())
}
