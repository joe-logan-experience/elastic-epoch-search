use crate::storage::S3Store;
use anyhow::Context;
use serde_json::Value;
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Clone)]
pub struct WalWriter {
    store: S3Store,
}

impl WalWriter {
    pub fn new(store: S3Store) -> Self {
        Self { store }
    }

    /// Append a batch of documents as NDJSON into a new WAL segment.
    /// Returns the S3 key used.
    pub async fn append_batch(&self, dataset: &str, docs: &[Value]) -> anyhow::Result<String> {
        let ts = OffsetDateTime::now_utc().unix_timestamp();
        let key = format!("{}/wal/wal-{}-{}.jsonl", dataset, ts, Uuid::new_v4());
        let mut buf = Vec::with_capacity(docs.len() * 256);
        for d in docs {
            serde_json::to_writer(&mut buf, d)?;
            buf.extend_from_slice(b"\n");
        }
        self.store.put_bytes(&key, buf).await.with_context(|| format!("upload wal {}", key))?;
        Ok(key)
    }
}
