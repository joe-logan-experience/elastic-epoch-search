-- datasets registered so we know their S3 location (prefix derived from config + dataset name)
CREATE TABLE IF NOT EXISTS datasets (
  name TEXT PRIMARY KEY,
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- each WAL segment uploaded to S3 is tracked here for compaction
CREATE TABLE IF NOT EXISTS wal_segments (
  dataset TEXT NOT NULL REFERENCES datasets(name) ON DELETE CASCADE,
  s3_key TEXT PRIMARY KEY,
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  processed BOOLEAN NOT NULL DEFAULT FALSE
);

-- basic index epochs for listing
CREATE TABLE IF NOT EXISTS index_epochs (
  dataset TEXT NOT NULL REFERENCES datasets(name) ON DELETE CASCADE,
  epoch TEXT NOT NULL,
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  PRIMARY KEY (dataset, epoch)
);
