# TantivyStore (OSS-inspired MVP)

> A minimal, self-hostable text search service for massive datasets using **S3 (data)**, **Postgres (metadata)**, **Redis (locks)**, and **Tantivy** for full‑text search — all packaged as a **single Rust binary**.

This MVP is inspired by the architecture described by Braintrust for *Brainstore* — object-storage native, stateless nodes, inverted index for full‑text search, and a write-ahead log (WAL) compacted in the background into Tantivy segments.

**What you get**
- `POST /v1/datasets/:dataset/ingest` — ingest JSON or NDJSON docs into a WAL on S3
- `POST /v1/datasets/:dataset/search` — full‑text search via Tantivy across compacted indices
- `POST /v1/admin/compact` — (optional) trigger a compaction cycle immediately
- Stateless by design: uses S3 for data, Postgres for metadata, Redis for coarse distributed locks
- Single binary with two modes: `serve` (API) and `worker` (compactor); or run both in one process

## Quick start (local, with MinIO)
1. Create a `.env` from the example:
   ```bash
   cp .env.example .env
   ```
2. Bring everything up:
   ```bash
   docker compose up --build
   ```
3. Seed a dataset:
   ```bash
   curl -sS -X POST http://localhost:8080/v1/datasets/demo/ingest      -H 'content-type: application/json'      -d '[{"id":1,"body":"hello world"},{"id":2,"body":"over the rainbow"}]'
   ```
4. Search:
   ```bash
   curl -sS -X POST http://localhost:8080/v1/datasets/demo/search      -H 'content-type: application/json'      -d '{"q":"rainbow","limit":10}'
   ```
5. (Optional) Force a compaction now (otherwise the worker compacts continuously):
   ```bash
   curl -sS -X POST http://localhost:8080/v1/admin/compact
   ```

## Configuration

The service reads configuration from env vars. With Docker, these are supplied by `.env`:

- **S3 (data)**: `TANTIVYSTORE_S3_URI=s3://tantivystore-data/` and (for MinIO) `AWS_ENDPOINT_URL=http://minio:9000`, `AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY`. Path-style is enabled automatically for non-AWS endpoints.
- **Postgres (metadata)**: `TANTIVYSTORE_DATABASE_URL=postgres://postgres:postgres@postgres:5432/tantivystore`
- **Redis (locks)**: `TANTIVYSTORE_REDIS_URL=redis://redis:6379/0`
- Optional: `TANTIVYSTORE_CACHE_DIR=/data/cache` for local index cache

## Data layout (S3)

```
s3://<bucket>/<prefix-or-root>/<dataset>/
  wal/               # write-ahead log segments (NDJSON)
    wal-<ts>-<uuid>.jsonl
  index/
    epoch-<uuid>/    # tantivy index directory (uploaded as a folder of files)
      meta.json
      * (tantivy segment files)
```

## Notes

- This is an MVP: it does **not** yet provide all optimizations described in Braintrust’s post (e.g., sub-50ms hot reads, advanced query types). It does, however, follow the same principles: object-storage first, WAL→background compaction into an inverted index, stateless nodes.
- You can run multiple API and worker replicas safely; compaction uses coarse Redis locks and Postgres `SKIP LOCKED`.

## License

MIT
