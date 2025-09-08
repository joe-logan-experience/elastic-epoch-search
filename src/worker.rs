use crate::locks::DistLock;
use crate::storage::S3Store;
use crate::indexer::{build_index_from_wals, upload_index_epoch};
use std::sync::Arc;
use std::time::Duration;
use tracing::{info, warn};

pub async fn run_worker(s3: S3Store, db: sqlx::PgPool, lock: DistLock) -> anyhow::Result<()> {
    let holder = format!("worker-{}", uuid::Uuid::new_v4());
    loop {
        // Take a global compactor lock (coarse)
        if lock.try_acquire("tantivystore:compactor", &holder, 30).await? {
            // find unprocessed wal segments for any dataset
            let rows: Vec<(String, String)> = sqlx::query_as("SELECT dataset, s3_key FROM wal_segments WHERE processed = false ORDER BY created_at ASC LIMIT 100")
                .fetch_all(&db)
                .await?;
            if rows.is_empty() {
                // sleep briefly
                tokio::time::sleep(Duration::from_secs(2)).await;
                let _ = lock.release("tantivystore:compactor", &holder).await;
                continue;
            }
            // Group by dataset
            let mut by_ds: std::collections::BTreeMap<String, Vec<String>> = std::collections::BTreeMap::new();
            for (ds, key) in rows {
                by_ds.entry(ds).or_default().push(key);
            }
            for (dataset, wal_keys) in by_ds {
                info!("Compacting dataset={} wal_count={}", dataset, wal_keys.len());
                match build_index_from_wals(&s3, &dataset, &wal_keys).await {
                    Ok((index_dir, doc_count)) => {
                        let epoch = upload_index_epoch(&s3, &dataset, &index_dir, &wal_keys).await?;
                        // mark processed
                        let mut tx = db.begin().await?;
                        for k in &wal_keys {
                            let _ = sqlx::query("UPDATE wal_segments SET processed=true WHERE s3_key=$1").bind(k).execute(&mut *tx).await?;
                        }
                        let _ = sqlx::query("INSERT INTO index_epochs(dataset, epoch) VALUES($1,$2) ON CONFLICT DO NOTHING")
                            .bind(&dataset).bind(&epoch).execute(&mut *tx).await?;
                        tx.commit().await?;
                        info!("Compacted dataset={} epoch={} docs={}", dataset, epoch, doc_count);
                    }
                    Err(e) => {
                        warn!("Compaction failed for dataset {}: {:?}", dataset, e);
                    }
                }
            }
            let _ = lock.release("tantivystore:compactor", &holder).await;
        } else {
            // someone else is compacting
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
    }
}
