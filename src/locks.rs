use anyhow::Context;
use redis::AsyncCommands;
use std::time::Duration;

#[derive(Clone)]
pub struct DistLock {
    client: redis::Client,
}

impl DistLock {
    pub fn new(redis_url: &str) -> anyhow::Result<Self> {
        let client = redis::Client::open(redis_url)?;
        Ok(Self { client })
    }

    /// Try to acquire a lock with TTL. Returns true if acquired.
    pub async fn try_acquire(&self, key: &str, holder: &str, ttl_secs: u64) -> anyhow::Result<bool> {
        let mut conn = self.client.get_async_connection().await?;
        // SET key value NX EX ttl
        let ok: Option<String> = redis::cmd("SET")
            .arg(key)
            .arg(holder)
            .arg("NX")
            .arg("EX")
            .arg(ttl_secs)
            .query_async(&mut conn)
            .await
            .with_context(|| format!("acquire lock {}", key))?;
        Ok(ok.is_some())
    }

    pub async fn release(&self, key: &str, holder: &str) -> anyhow::Result<()> {
        // release only if we still own it
        let mut conn = self.client.get_async_connection().await?;
        let current: Option<String> = conn.get(key).await?;
        if current.as_deref() == Some(holder) {
            let _: () = conn.del(key).await?;
        }
        Ok(())
    }
}
