use std::sync::Arc;
use futures::StreamExt;
use rdkafka::Message;

use arrow_common::{
    kafka::{create_consumer, topics},
    models::transaction::ProcessedTransaction,
};
use crate::engine::AlertEngine;

pub async fn run(engine: Arc<AlertEngine>) -> anyhow::Result<()> {
    let brokers = std::env::var("KAFKA_BROKERS")?;

    let consumer = create_consumer(
        &brokers,
        "arrow-alert-engine",
        &[topics::PROCESSED_TXN],
    )?;

    tracing::info!("Alert consumer started, listening on {}", topics::PROCESSED_TXN);

    let mut stream = consumer.stream();
    while let Some(msg) = stream.next().await {
        match msg {
            Ok(msg) => {
                if let Some(payload) = msg.payload() {
                    match serde_json::from_slice::<ProcessedTransaction>(payload) {
                        Ok(tx) => {
                            if let Err(e) = engine.evaluate(&tx).await {
                                tracing::error!(sig = %tx.signature, "Alert evaluation error: {}", e);
                            }
                        }
                        Err(e) => {
                            tracing::warn!("Failed to deserialize transaction: {}", e);
                        }
                    }
                }
            }
            Err(e) => tracing::error!("Kafka consumer error: {}", e),
        }
    }

    Ok(())
}
