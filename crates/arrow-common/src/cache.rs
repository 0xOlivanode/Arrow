use redis::aio::ConnectionManager;
use redis::AsyncCommands;
use serde::{de::DeserializeOwned, Serialize};
use std::time::Duration;

pub async fn create_connection_manager(redis_url: &str) -> anyhow::Result<ConnectionManager> {
    let client = redis::Client::open(redis_url)?;
    let manager = ConnectionManager::new(client).await?;
    Ok(manager)
}

pub struct Cache {
    conn: ConnectionManager,
}

impl Cache {
    pub fn new(conn: ConnectionManager) -> Self {
        Self { conn }
    }

    pub async fn get<T: DeserializeOwned>(&mut self, key: &str) -> anyhow::Result<Option<T>> {
        let raw: Option<String> = self.conn.get(key).await?;
        match raw {
            Some(s) => Ok(Some(serde_json::from_str(&s)?)),
            None    => Ok(None),
        }
    }

    pub async fn set<T: Serialize>(&mut self, key: &str, value: &T, ttl: Duration) -> anyhow::Result<()> {
        let json = serde_json::to_string(value)?;
        self.conn.set_ex(key, json, ttl.as_secs()).await?;
        Ok(())
    }

    pub async fn del(&mut self, key: &str) -> anyhow::Result<()> {
        self.conn.del(key).await?;
        Ok(())
    }

    pub async fn exists(&mut self, key: &str) -> anyhow::Result<bool> {
        let count: i64 = self.conn.exists(key).await?;
        Ok(count > 0)
    }

    /// Atomic check-and-set: returns false if key already exists.
    pub async fn set_nx(&mut self, key: &str, value: &str, ttl: Duration) -> anyhow::Result<bool> {
        let result: bool = redis::cmd("SET")
            .arg(key)
            .arg(value)
            .arg("NX")
            .arg("EX")
            .arg(ttl.as_secs())
            .query_async(&mut self.conn)
            .await?;
        Ok(result)
    }

    pub async fn incr(&mut self, key: &str, ttl: Option<Duration>) -> anyhow::Result<i64> {
        let count: i64 = self.conn.incr(key, 1_i64).await?;
        if count == 1 {
            if let Some(ttl) = ttl {
                self.conn.expire(key, ttl.as_secs() as i64).await?;
            }
        }
        Ok(count)
    }
}

// ── Key builders ─────────────────────────────────────────────────────────────

pub fn wallet_balance_key(chain: &str, address: &str) -> String {
    format!("wallet:{}:{}:balance", chain, address)
}

pub fn portfolio_key(profile_id: &str) -> String {
    format!("profile:{}:portfolio", profile_id)
}

pub fn price_key(chain: &str, token: &str) -> String {
    format!("price:{}:{}", chain, token)
}

pub fn session_key(jti: &str) -> String {
    format!("session:{}", jti)
}

pub fn nonce_key(nonce: &str) -> String {
    format!("auth:nonce:{}", nonce)
}

pub fn alert_ratelimit_key(alert_id: &str, address: &str) -> String {
    format!("alert:ratelimit:{}:{}", alert_id, address)
}

pub fn api_ratelimit_key(user_id: &str) -> String {
    format!("api:ratelimit:{}", user_id)
}

pub fn feed_key(profile_id: &str, page: u32) -> String {
    format!("profile:{}:feed:page:{}", profile_id, page)
}
