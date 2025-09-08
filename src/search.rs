use crate::storage::S3Store;
use anyhow::Context;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use tracing::{info, Level};
use tantivy::{Index, ReloadPolicy, collector::TopDocs, DocAddress};
use tantivy::query::QueryParser;
use tantivy::schema::{TantivyDocument, OwnedValue}; // OwnedValue converts from serde_json::Value
use tokio::fs;

#[derive(Clone)]
pub struct IndexCache {
    store: S3Store,
    cache_dir: PathBuf,
    // registry: dataset -> epochs (on disk)
}

impl IndexCache {
    pub fn new(store: S3Store, cache_dir: PathBuf) -> Self {
        Self { store, cache_dir }
    }

    async fn ensure_epoch_downloaded(&self, dataset: &str, epoch: &str) -> anyhow::Result<PathBuf> {
        let local = self.cache_dir.join(dataset).join("index").join(epoch);
        tracing::info!(%dataset, %epoch, path=%local.display(), "ensure_epoch_downloaded: begin");

        if local.exists() {
            tracing::info!(%dataset, %epoch, path=%local.display(), "ensure_epoch_downloaded: cache hit");
            return Ok(local);
        }

        // List all files for the epoch in object storage
        let remote_prefix = format!("{}/index/{}/", dataset, epoch);
        let keys = self.store
            .list_prefix(&remote_prefix)
            .await
            .with_context(|| format!("list_prefix failed for {}", remote_prefix))?;
        tracing::info!(%dataset, %epoch, count = keys.len(), "ensure_epoch_downloaded: downloading files");

        // Make sure the epoch root exists
        tokio::fs::create_dir_all(&local).await.with_context(|| {
            format!("create_dir_all(local epoch dir) failed: {}", local.display())
        })?;

        // Download each file to its local path, creating parent dirs as needed
        for key in keys {
            let rel = key.strip_prefix(&format!("{}/", dataset)).unwrap_or(&key);
            let local_path = self.cache_dir.join(dataset).join(rel);

            if let Some(parent) = local_path.parent() {
                tokio::fs::create_dir_all(parent).await.with_context(|| {
                    format!("create_dir_all(parent) failed: {}", parent.display())
                })?;
            }

            self.store
                .get_to_path(&key, &local_path)
                .await
                .with_context(|| format!("get_to_path failed for key={} -> {}", key, local_path.display()))?;
        }

        // Sanity check a Tantivy control file is present
        let managed = local.join(".managed.json");
        if !managed.exists() {
            anyhow::bail!("epoch downloaded but missing Tantivy managed file: {}", managed.display());
        }

        tracing::info!(%dataset, %epoch, path=%local.display(), "ensure_epoch_downloaded: done");
        Ok(local)
    }


    pub async fn available_epochs(&self, dataset: &str) -> anyhow::Result<Vec<String>> {
        let pfx = format!("{}/index/", dataset);
        let keys = self.store.list_prefix(&pfx).await?;
        // keys like dataset/index/epoch-uuid/meta.json -> extract epoch directories
        let mut epochs = std::collections::BTreeSet::new();
        for k in keys {
            if let Some(rest) = k.strip_prefix(&format!("{}/index/", dataset)) {
                if let Some((epoch, _tail)) = rest.split_once('/') {
                    epochs.insert(epoch.to_string());
                }
            }
        }
        Ok(epochs.into_iter().collect())
    }

    pub async fn search(&self, dataset: &str, q: &str, limit: usize) -> anyhow::Result<Vec<serde_json::Value>> {
        let epochs = self.available_epochs(dataset).await?;
        tracing::info!(dataset=%dataset, limit=limit, "got available epochs: {:?}", epochs);
        if epochs.is_empty() {
            // Return an empty result set rather than 500
            return Ok(vec![]);
        }

        let mut results: Vec<(f32, serde_json::Value)> = Vec::new();
        for epoch in epochs {
            let local_dir = self.ensure_epoch_downloaded(dataset, &epoch).await?;
            let index = Index::open_in_dir(&local_dir)?;
            let schema = index.schema();
            let body = schema.get_field("body").unwrap();
            let attrs = schema.get_field("attrs").unwrap();
            let reader = index
                .reader_builder()
                .reload_policy(ReloadPolicy::Manual)
                .try_into()?;
            let searcher = reader.searcher();
            let qp = QueryParser::for_index(&index, vec![body]);
            let query = qp.parse_query(q)?;
            let top_docs = searcher.search(&query, &TopDocs::with_limit(limit))?;

            for (score, addr) in top_docs {
                let retrieved: TantivyDocument = searcher.doc(addr)?;
                if let Some(vref) = retrieved.get_first(attrs) {
                    // vref: &OwnedValue; serialize borrowed value directly
                    let v = serde_json::to_value(vref)?;
                    results.push((score, v));
                }
            }
        }

        tracing::info!(dataset=%dataset, q=%q, limit=limit, "total hits before sorting: {}", results.len());    
        // sort by score desc and cap
        results.sort_by(|a,b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        Ok(results.into_iter().take(limit).map(|(_,v)| v).collect())
    }
}
