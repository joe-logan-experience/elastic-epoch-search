use crate::schema::build_schema;
use crate::storage::S3Store;
use anyhow::Context;
use serde_json::Value;
use std::path::{Path, PathBuf};
use tantivy::Index;
use tantivy::schema::{TantivyDocument, OwnedValue}; // OwnedValue converts from serde_json::Value
use tempfile::{tempdir, TempDir};
use time::OffsetDateTime;
use uuid::Uuid;
use tokio::io::AsyncBufReadExt;

async fn read_lines_from_s3(store: &S3Store, key: &str) -> anyhow::Result<Vec<Value>> {
    // Download to temp then read to avoid loading entire object in memory for huge files.
    let tmpdir = tempdir()?;
    let file_path = tmpdir.path().join("wal.jsonl");
    store.get_to_path(key, &file_path).await?;
    let file = tokio::fs::File::open(&file_path).await?;
    let reader = tokio::io::BufReader::new(file);
    let mut lines = reader.lines();
    let mut out = Vec::new();
    while let Some(line) = lines.next_line().await? {
        if line.trim().is_empty() { continue; }
        let v: Value = serde_json::from_str(&line)?;
        out.push(v);
    }
    Ok(out)
}

fn extract_text(v: &Value, out: &mut String, max_bytes: usize) {
    match v {
        Value::String(s) => {
            if out.len() < max_bytes {
                if !out.is_empty() { out.push(' '); }
                let remaining = max_bytes.saturating_sub(out.len());
                if remaining > 0 {
                    let slice = &s[..std::cmp::min(remaining, s.len())];
                    out.push_str(slice);
                }
            }
        }
        Value::Array(a) => {
            for item in a {
                extract_text(item, out, max_bytes);
                if out.len() >= max_bytes { break; }
            }
        }
        Value::Object(map) => {
            for (_k, v2) in map {
                extract_text(v2, out, max_bytes);
                if out.len() >= max_bytes { break; }
            }
        }
        _ => {}
    }
}

pub async fn build_index_from_wals(store: &S3Store, dataset: &str, wal_keys: &[String]) -> anyhow::Result<(PathBuf, usize)> {
    let schema = build_schema();
    let tmp = tempdir()?;
    let tmp_root = tmp.path().to_path_buf();
    let index_path = tmp_root.join("tantivy_index");
    std::fs::create_dir_all(&index_path)?;
    let index = Index::create_in_dir(&index_path, schema.clone())?;
    let mut writer = index.writer(50_000_000)?; // 50MB heap

    let body = schema.get_field("body").unwrap();
    let tsf = schema.get_field("ts").unwrap();
    let attrs = schema.get_field("attrs").unwrap();
    let doc_id = schema.get_field("doc_id").unwrap();

    let mut count = 0usize;
    for key in wal_keys {
        let docs = read_lines_from_s3(store, key).await.with_context(|| format!("read wal {}", key))?;
        for d in docs {
            let mut doc = TantivyDocument::default();
            // Extract text for body
            let mut text = String::new();
            extract_text(&d, &mut text, 1_000_000); // cap 1MB per doc
            doc.add_text(body, text);
            // Add attrs as JSON
            // (OwnedValue implements `From<serde_json::Value>`).
            doc.add_field_value(attrs, OwnedValue::from(d.clone()));
            // Try to use id / uuid if present
            if let Some(id) = d.get("id").and_then(|v| v.as_str()).map(|s| s.to_string())
                .or_else(|| d.get("id").and_then(|v| v.as_i64()).map(|n| n.to_string())) {
                doc.add_text(doc_id, id);
            }
            // Timestamp if present
            if let Some(t) = d.get("ts").and_then(|v| v.as_i64())
                .or_else(|| d.get("timestamp").and_then(|v| v.as_i64())) {
                doc.add_i64(tsf, t);
            } else {
                let now = OffsetDateTime::now_utc().unix_timestamp();
                doc.add_i64(tsf, now);
            }
            writer.add_document(doc)?;
            count += 1;
        }
    }
    writer.commit()?;
    // Keep the tempdir on disk (prevent auto-delete) so the caller can upload it.
    let keep_root = tmp.into_path(); // <-- no longer auto-removed
    Ok((keep_root.join("tantivy_index"), count))
}

pub async fn upload_index_epoch(store: &S3Store, dataset: &str, local_index_dir: &Path, wal_keys: &[String]) -> anyhow::Result<String> {
    let epoch = format!("epoch-{}", Uuid::new_v4());
    let meta = serde_json::json!({
        "epoch": epoch,
        "wal_keys": wal_keys,
        "created_at": OffsetDateTime::now_utc().unix_timestamp()
    });
    let meta_bytes = serde_json::to_vec(&meta)?;
    let key_prefix = format!("{}/index/{}", dataset, epoch);
    store.put_bytes(&format!("{}/meta.json", key_prefix), meta_bytes).await?;
    store.upload_dir(&key_prefix, local_index_dir).await?;
    // Best-effort cleanup of the temp index directory parent (the former TempDir root).
    if let Some(parent) = local_index_dir.parent() {
        let _ = tokio::fs::remove_dir_all(parent).await;
    } else {
        let _ = tokio::fs::remove_dir_all(local_index_dir).await;
    }
    Ok(epoch)
}
