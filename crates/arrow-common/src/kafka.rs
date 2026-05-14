use rdkafka::{
    config::ClientConfig,
    consumer::{Consumer, StreamConsumer},
    producer::{FutureProducer, FutureRecord},
    Message,
};
use serde::Serialize;
use std::time::Duration;

pub struct KafkaPublisher {
    producer: FutureProducer,
}

impl KafkaPublisher {
    pub fn new(brokers: &str) -> anyhow::Result<Self> {
        let producer: FutureProducer = ClientConfig::new()
            .set("bootstrap.servers", brokers)
            .set("message.timeout.ms", "5000")
            .set("compression.type", "snappy")
            .set("batch.num.messages", "1000")
            .set("linger.ms", "10")
            .set("acks", "all")
            .create()?;

        Ok(Self { producer })
    }

    pub async fn publish<T: Serialize>(
        &self,
        topic: &str,
        key: &str,
        payload: &T,
    ) -> anyhow::Result<()> {
        let json = serde_json::to_vec(payload)?;
        self.producer
            .send(
                FutureRecord::to(topic).key(key).payload(&json),
                Duration::from_secs(5),
            )
            .await
            .map_err(|(err, _)| anyhow::anyhow!("Kafka publish error: {:?}", err))?;
        Ok(())
    }
}

pub fn create_consumer(
    brokers: &str,
    group_id: &str,
    topics: &[&str],
) -> anyhow::Result<StreamConsumer> {
    let consumer: StreamConsumer = ClientConfig::new()
        .set("bootstrap.servers", brokers)
        .set("group.id", group_id)
        .set("auto.offset.reset", "latest")
        .set("enable.auto.commit", "true")
        .set("auto.commit.interval.ms", "5000")
        .set("max.poll.interval.ms", "300000")
        .set("session.timeout.ms", "30000")
        .create()?;

    consumer.subscribe(topics)?;
    Ok(consumer)
}

// ── Topic constants ───────────────────────────────────────────────────────────

pub mod topics {
    pub const RAW_TXN_SOLANA:       &str = "arrow.raw.transactions.solana";
    pub const RAW_TXN_EVM:          &str = "arrow.raw.transactions.evm";
    pub const PROCESSED_TXN:        &str = "arrow.processed.transactions";
    pub const BALANCE_CHANGES:      &str = "arrow.processed.balance-changes";
    pub const NFT_EVENTS:           &str = "arrow.processed.nft-events";
    pub const PORTFOLIO_UPDATES:    &str = "arrow.analytics.portfolio-updates";
    pub const SNAPSHOT_TRIGGERS:    &str = "arrow.analytics.snapshot-triggers";
    pub const ALERTS_TRIGGERED:     &str = "arrow.alerts.triggered";
    pub const ALERTS_DELIVERED:     &str = "arrow.alerts.delivered";
    pub const PRICE_UPDATES:        &str = "arrow.prices.updates";
    pub const TOKEN_DISCOVERED:     &str = "arrow.prices.token-discovered";
    pub const WALLET_ACTIVITY:      &str = "arrow.social.wallet-activity";
}
