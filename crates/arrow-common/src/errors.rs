use thiserror::Error;

#[derive(Debug, Error)]
pub enum ArrowError {
    #[error("Not found: {0}")]
    NotFound(String),

    #[error("Unauthorized")]
    Unauthorized,

    #[error("Forbidden: {0}")]
    Forbidden(String),

    #[error("Validation error: {0}")]
    Validation(String),

    #[error("Rate limit exceeded")]
    RateLimitExceeded,

    #[error("Database error: {0}")]
    Database(#[from] sqlx::Error),

    #[error("Cache error: {0}")]
    Cache(#[from] redis::RedisError),

    #[error("Serialization error: {0}")]
    Serialization(#[from] serde_json::Error),

    #[error("External API error: {0}")]
    ExternalApi(String),

    #[error("Invalid signature")]
    InvalidSignature,

    #[error("Nonce expired or invalid")]
    InvalidNonce,

    #[error("Wallet already registered")]
    WalletAlreadyRegistered,

    #[error("Internal error: {0}")]
    Internal(String),
}

impl From<anyhow::Error> for ArrowError {
    fn from(e: anyhow::Error) -> Self {
        ArrowError::Internal(e.to_string())
    }
}
