use crate::wal::WalWriter;
use crate::storage::S3Store;
use crate::search::IndexCache;
use tracing::{info, Level};
use axum::{Router, routing::{post, get}, extract::{Path, State}, Json};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::Arc;

#[derive(Clone)]
pub struct AppState {
    pub s3: S3Store,
    pub wal: WalWriter,
    pub cache: IndexCache,
    pub db: sqlx::PgPool,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum IngestBody {
    Array(Vec<Value>),
    Object(Value),
}

#[derive(Serialize)]
struct IngestResponse {
    dataset: String,
    wal_key: String,
    count: usize,
}

async fn ingest(Path(dataset): Path<String>, State(state): State<Arc<AppState>>, Json(payload): Json<IngestBody>) -> Result<Json<IngestResponse>, axum::http::StatusCode> {
    let docs = match payload {
        IngestBody::Array(v) => v,
        IngestBody::Object(v) => vec![v],
    };
    // ensure dataset exists
    let _ = sqlx::query("INSERT INTO datasets(name) VALUES($1) ON CONFLICT DO NOTHING")
        .bind(&dataset)
        .execute(&state.db)
        .await;

    let key = state.wal.append_batch(&dataset, &docs).await.map_err(|_| axum::http::StatusCode::INTERNAL_SERVER_ERROR)?;

    // track wal segment for compaction
    let _ = sqlx::query("INSERT INTO wal_segments(dataset, s3_key) VALUES($1,$2) ON CONFLICT DO NOTHING")
        .bind(&dataset)
        .bind(&key)
        .execute(&state.db)
        .await;

    Ok(Json(IngestResponse { dataset, wal_key: key, count: docs.len() }))
}

#[derive(Deserialize)]
struct SearchReq {
    q: String,
    limit: Option<usize>,
}

#[derive(Serialize)]
struct SearchResp {
    hits: Vec<Value>,
}

async fn search(
    Path(dataset): Path<String>,
    State(state): State<Arc<AppState>>,
    Json(req): Json<SearchReq>
) -> Result<Json<SearchResp>, axum::http::StatusCode> {
    let limit = req.limit.unwrap_or(50).min(1000);
    tracing::info!(dataset=%dataset, q=%req.q, limit=limit, "search request");
    let hits = state.cache.search(&dataset, &req.q, limit).await.map_err(|_| axum::http::StatusCode::INTERNAL_SERVER_ERROR)?;
    let hits = state.cache.search(&dataset, &req.q, limit).await.map_err(|e| {
        tracing::error!(error = ?e, dataset = %dataset, "search failed");
        axum::http::StatusCode::INTERNAL_SERVER_ERROR
    })?;
    Ok(Json(SearchResp { hits }))
}

async fn health() -> &'static str {
    "ok"
}

pub fn router(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/v1/datasets/:dataset/ingest", post(ingest))
        .route("/v1/datasets/:dataset/search", post(search))
        .route("/healthz", get(health))
        .with_state(state)
}
