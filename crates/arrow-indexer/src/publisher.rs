use arrow_common::kafka::KafkaPublisher as CommonPublisher;
use serde::Serialize;

pub struct KafkaPublisher {
    inner: CommonPublisher,
}

impl KafkaPublisher {
    pub fn new(brokers: &str) -> anyhow::Result<Self> {
        Ok(Self {
            inner: CommonPublisher::new(brokers)?,
        })
    }

    pub async fn publish<T: Serialize>(
        &self,
        topic: &str,
        key: &str,
        payload: &T,
    ) -> anyhow::Result<()> {
        self.inner.publish(topic, key, payload).await
    }
}
