use std::sync::Arc;
use std::time::Duration;

use crate::state::AppState;
use arrow_common::cache;

const ANON_LIMIT:       i64 = 60;
const AUTH_LIMIT:       i64 = 300;
const WINDOW_SECONDS:   u64 = 60;

pub async fn check_rate_limit(
    state: &Arc<AppState>,
    user_id: Option<&str>,
    ip: &str,
) -> bool {
    let key = match user_id {
        Some(uid) => cache::api_ratelimit_key(uid),
        None      => format!("api:ratelimit:ip:{}", ip),
    };

    let limit = if user_id.is_some() { AUTH_LIMIT } else { ANON_LIMIT };

    let mut cache = cache::Cache::new(state.redis.clone());
    let count = cache
        .incr(&key, Some(Duration::from_secs(WINDOW_SECONDS)))
        .await
        .unwrap_or(0);

    count <= limit
}
