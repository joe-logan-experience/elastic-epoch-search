use clap::Parser;
use std::net::SocketAddr;
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct S3Config {
    pub bucket: String,
    pub prefix: String, // leading/trailing slashes normalized
    pub endpoint: Option<String>,
    pub region: Option<String>,
    pub force_path_style: bool,
}

#[derive(Parser, Debug, Clone)]
#[command(author, version, about)]
pub struct Args {
    /// Bind address, e.g. 0.0.0.0:8080
    #[arg(long, env = "TANTIVYSTORE_BIND", default_value = "0.0.0.0:8080")]
    pub bind: String,

    /// S3 URI e.g., s3://bucket/prefix/
    #[arg(long, env = "TANTIVYSTORE_S3_URI")]
    pub s3_uri: String,

    /// Optional AWS endpoint URL (for MinIO or custom S3-compatible)
    #[arg(long, env = "AWS_ENDPOINT_URL")]
    pub aws_endpoint_url: Option<String>,

    /// Optional AWS region (not required for MinIO)
    #[arg(long, env = "AWS_REGION")]
    pub aws_region: Option<String>,

    /// Postgres URL
    #[arg(long, env = "TANTIVYSTORE_DATABASE_URL")]
    pub database_url: String,

    /// Redis URL
    #[arg(long, env = "TANTIVYSTORE_REDIS_URL")]
    pub redis_url: String,

    /// Local cache for downloaded indices
    #[arg(long, env = "TANTIVYSTORE_CACHE_DIR", default_value = "/tmp/tantivystore-cache")]
    pub cache_dir: String,

    /// Role: serve|worker|both (both = default in Docker entrypoint)
    #[arg(long, env = "TANTIVYSTORE_ROLE", default_value = "both")]
    pub role: String,
}

#[derive(Clone)]
pub struct Config {
    pub bind: SocketAddr,
    pub s3: S3Config,
    pub database_url: String,
    pub redis_url: String,
    pub cache_dir: PathBuf,
    pub role: String,
}

impl Config {
    pub fn from_args(args: Args) -> anyhow::Result<Self> {
        let bind: SocketAddr = args.bind.parse()?;
        // parse s3://bucket/prefix
        let s3_uri = args.s3_uri.trim().trim_end_matches('/').to_string();
        let (bucket, prefix) = if let Some(rest) = s3_uri.strip_prefix("s3://") {
            match rest.split_once('/') {
                Some((b, p)) => (b.to_string(), format!("{}/", p.trim_matches('/'))),
                None => (rest.to_string(), String::new()),
            }
        } else {
            anyhow::bail!("TANTIVYSTORE_S3_URI must start with s3://");
        };

        let force_path_style = args.aws_endpoint_url.is_some(); // needed for MinIO/local
        Ok(Self {
            bind,
            s3: S3Config {
                bucket,
                prefix,
                endpoint: args.aws_endpoint_url,
                region: args.aws_region,
                force_path_style,
            },
            database_url: args.database_url,
            redis_url: args.redis_url,
            cache_dir: PathBuf::from(args.cache_dir),
            role: args.role,
        })
    }
}
