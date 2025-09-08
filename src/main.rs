mod config;
mod errors;
mod storage;
mod locks;
mod schema;
mod wal;
mod indexer;
mod search;
mod http;
mod worker;

use clap::Parser;
use config::{Args, Config};
use http::router;
use search::IndexCache;
use storage::S3Store;
use wal::WalWriter;
use locks::DistLock;

use std::sync::Arc;
use tracing::{info, Level};
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Set up logging
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info,sqlx=warn"));
    tracing_subscriber::fmt().with_env_filter(filter).compact().init();

    let args = Args::parse();
    let cfg = Config::from_args(args)?;

    // S3
    let s3 = S3Store::new(&cfg.s3).await?;

    // Postgres
    let db = sqlx::postgres::PgPoolOptions::new()
        .max_connections(10)
        .connect(&cfg.database_url)
        .await?;

    // Redis lock
    let lock = DistLock::new(&cfg.redis_url)?;

    // Run migrations if invoked as `migrate`
    if std::env::args().any(|a| a == "migrate") {
        run_migrations(&db).await?;
        println!("migrations ok");
        return Ok(());
    }

    // Ensure schema exists before starting any role (idempotent)
    run_migrations(&db).await?;

    match cfg.role.as_str() {
        "serve" => {
            run_server(cfg, s3, db).await
        }
        "worker" => {
            worker::run_worker(s3, db, lock).await
        }
        "both" | _ => {
            let cfg_clone = Config { role: "serve".to_string(), ..cfg.clone() };
            let s3_clone = s3.clone();
            let db_clone = db.clone();
            let lock_clone = lock.clone();
            let server = tokio::spawn(async move {
                if let Err(e) = run_server(cfg_clone, s3_clone, db_clone).await {
                    eprintln!("server failed: {:?}", e);
                }
            });
            let worker = tokio::spawn(async move {
                if let Err(e) = worker::run_worker(s3, db, lock_clone).await {
                    eprintln!("worker failed: {:?}", e);
                }
            });
            let _ = tokio::join!(server, worker);
            Ok(())
        }
    }
}

async fn run_server(cfg: Config, s3: S3Store, db: sqlx::PgPool) -> anyhow::Result<()> {
    let wal = WalWriter::new(s3.clone());
    let cache = IndexCache::new(s3.clone(), cfg.cache_dir.clone());
    let state = Arc::new(http::AppState {
        s3, wal, cache, db
    });
    let app = router(state);
    let addr = cfg.bind;
    tracing::info!(?addr, "listening");
    axum::serve(tokio::net::TcpListener::bind(addr).await?, app).await?;
    Ok(())
}

async fn run_migrations(db: &sqlx::PgPool) -> anyhow::Result<()> {
    // Embed and run all migrations in ./migrations
    static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");
    MIGRATOR.run(db).await?;
    Ok(())
}
