use crate::config::S3Config;
use anyhow::Context;
use aws_sdk_s3 as s3;
use aws_sdk_s3::primitives::ByteStream;
use aws_smithy_types::byte_stream::Length;
use std::path::{Path, PathBuf};
use tokio::fs;
use walkdir::WalkDir;

#[derive(Clone)]
pub struct S3Store {
    client: s3::Client,
    pub bucket: String,
    pub prefix: String,
}

impl S3Store {
    pub async fn new(cfg: &S3Config) -> anyhow::Result<Self> {
        let mut loader = aws_config::from_env();
        if let Some(ref ep) = cfg.endpoint {
            loader = loader.endpoint_url(ep);
        }
        if let Some(ref region) = cfg.region {
            loader = loader.region(Box::leak(region.clone().into_boxed_str()) as &str);
        }
        let base = loader.load().await;

        let mut s3cfg = s3::config::Builder::from(&base);
        if cfg.force_path_style {
            s3cfg = s3cfg.force_path_style(true);
        }
        let client = s3::Client::from_conf(s3cfg.build());
        Ok(Self {
            client,
            bucket: cfg.bucket.clone(),
            prefix: cfg.prefix.clone(),
        })
    }

    fn key(&self, key: &str) -> String {
        format!("{}{}", self.prefix, key.trim_start_matches('/'))
    }

    pub async fn put_bytes(&self, key: &str, data: Vec<u8>) -> anyhow::Result<()> {
        let key = self.key(key);
        self.client
            .put_object()
            .bucket(&self.bucket)
            .key(&key)
            .body(ByteStream::from(Vec::from(data)))
            .send()
            .await
            .with_context(|| format!("put_object {}", key))?;
        Ok(())
    }

    pub async fn put_file(&self, key: &str, path: &Path) -> anyhow::Result<()> {
        let key = self.key(key);
        let stream = ByteStream::read_from()
            .path(path)
            .buffer_size(1024 * 1024)
            .build()
            .await?;
        self.client
            .put_object()
            .bucket(&self.bucket)
            .key(&key)
            .body(stream)
            .send()
            .await
            .with_context(|| format!("put_object {}", key))?;
        Ok(())
    }

    pub async fn get_to_path(&self, key: &str, dest: &Path) -> anyhow::Result<()> {
        let key = self.key(key);
        let out = self
            .client
            .get_object()
            .bucket(&self.bucket)
            .key(&key)
            .send()
            .await
            .with_context(|| format!("get_object {}", key))?;
        let data = out.body.collect().await?;
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).await.ok();
        }
        fs::write(dest, &data.into_bytes()).await?;
        Ok(())
    }

    pub async fn list_prefix(&self, prefix: &str) -> anyhow::Result<Vec<String>> {
        let mut keys = Vec::new();
        let mut token = None;
        let pfx = self.key(prefix);
        loop {
            let mut req = self
                .client
                .list_objects_v2()
                .bucket(&self.bucket)
                .prefix(&pfx);
            if let Some(t) = token.take() {
                req = req.continuation_token(t);
            }
            let resp = req.send().await?;
            if let Some(contents) = resp.contents {
                for obj in contents {
                    if let Some(k) = obj.key {
                        // strip global prefix
                        let stripped = k.strip_prefix(&self.prefix).unwrap_or(&k);
                        keys.push(stripped.to_string());
                    }
                }
            }
            if let Some(next) = resp.next_continuation_token {
                token = Some(next);
            } else {
                break;
            }
        }
        Ok(keys)
    }

    pub async fn upload_dir(&self, key_prefix: &str, dir: &Path) -> anyhow::Result<()> {
        for entry in WalkDir::new(dir) {
            let entry = entry?;
            let path = entry.path();
            if path.is_dir() { continue; }
            let rel = path.strip_prefix(dir).unwrap();
            let key = format!("{}/{}", key_prefix.trim_end_matches('/'), rel.display());
            self.put_file(&key, path).await?;
        }
        Ok(())
    }
}
