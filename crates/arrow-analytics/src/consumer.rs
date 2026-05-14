use futures::StreamExt;
use rdkafka::Message;
use redis::aio::ConnectionManager;
use sqlx::PgPool;

use arrow_common::{
    kafka::{create_consumer, topics},
    models::transaction::ProcessedTransaction,
};

use crate::portfolio;

pub async fn run(db: PgPool, redis: ConnectionManager) {
    let brokers = std::env::var("KAFKA_BROKERS")
        .unwrap_or_else(|_| "localhost:9092".into());

    let consumer = match create_consumer(
        &brokers,
        "arrow-analytics-engine",
        &[topics::PROCESSED_TXN],
    ) {
        Ok(c)  => c,
        Err(e) => {
            tracing::error!("Analytics consumer failed to start: {}", e);
            return;
        }
    };

    let mut stream = consumer.stream();
    while let Some(msg) = stream.next().await {
        match msg {
            Ok(msg) => {
                if let Some(payload) = msg.payload() {
                    if let Ok(tx) = serde_json::from_slice::<ProcessedTransaction>(payload) {
                        // On each processed transaction: store in DB + trigger portfolio recompute
                        if let Err(e) = persist_transaction(&db, &tx).await {
                            tracing::error!(sig = %tx.signature, "Failed to persist tx: {}", e);
                        }

                        // Trigger portfolio cache invalidation for affected profile(s)
                        if let Err(e) = portfolio::invalidate_cache(&db, &mut redis.clone(), &tx).await {
                            tracing::error!(sig = %tx.signature, "Portfolio invalidation error: {}", e);
                        }
                    }
                }
            }
            Err(e) => tracing::error!("Analytics Kafka error: {}", e),
        }
    }
}

async fn persist_transaction(db: &PgPool, tx: &ProcessedTransaction) -> anyhow::Result<()> {
    sqlx::query!(
        r#"
        INSERT INTO transactions
            (chain, tx_hash, slot, block_time, from_address, to_address,
             tx_type, program_source, native_amount, usd_value, status, raw_data)
        VALUES
            ($1::chain_type, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
        ON CONFLICT (tx_hash, block_time) DO NOTHING
        "#,
        tx.chain,
        tx.signature,
        tx.slot,
        tx.block_time,
        tx.from_address,
        tx.to_address,
        tx.transaction_type,
        tx.program_source,
        tx.native_amount,
        tx.usd_value,
        tx.status,
        tx.raw_data,
    )
    .execute(db)
    .await?;

    Ok(())
}
