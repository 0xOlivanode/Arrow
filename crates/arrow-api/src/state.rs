use arrow_common::{cache, db};
use redis::aio::ConnectionManager;
use sqlx::PgPool;
use std::sync::Arc;

use crate::ws::hub::WsHub;

pub struct AppState {
    pub db:         PgPool,
    pub db_read:    PgPool,
    pub redis:      ConnectionManager,
    pub ws_hub:     Arc<WsHub>,
    pub jwt_secret: String,
    pub http:       reqwest::Client,
}

impl AppState {
    pub async fn init() -> anyhow::Result<Self> {
        let database_url      = std::env::var("DATABASE_URL")?;
        let read_replica_url  = std::env::var("DATABASE_READ_URL")
            .unwrap_or_else(|_| database_url.clone());
        let redis_url         = std::env::var("REDIS_URL")?;

        let db       = db::create_pool(&database_url).await?;
        let db_read  = db::create_read_pool(&read_replica_url).await?;

        sqlx::migrate!("../../migrations").run(&db).await?;

        let redis    = cache::create_connection_manager(&redis_url).await?;

        let ws_hub   = Arc::new(WsHub::new());
        tokio::spawn(ws_hub.clone().run());

        let http     = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(10))
            .user_agent("ArrowApp/1.0")
            .build()?;

        Ok(Self {
            db,
            db_read,
            redis,
            ws_hub,
            jwt_secret: std::env::var("JWT_SECRET")?,
            http,
        })
    }
}
