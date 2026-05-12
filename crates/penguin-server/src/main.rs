//! Penguin Server - REST API and Query Interface

use std::net::SocketAddr;

use anyhow::Result;
use clap::Parser;
use penguin_server::ServerFactory;
use tracing::{info, Level};
use tracing_subscriber::FmtSubscriber;

#[derive(Parser, Debug)]
#[clap(author, version, about, long_about = None)]
struct Args {
    /// Path to configuration file
    #[clap(short, long, default_value = "config.yaml")]
    config: String,

    /// Server host
    #[clap(long, env = "PENGUIN_HOST", default_value = "127.0.0.1")]
    host: String,

    /// Server port
    #[clap(short, long, env = "PENGUIN_PORT", default_value = "8080")]
    port: u16,

    /// Log level
    #[clap(long, env = "PENGUIN_LOG_LEVEL", default_value = "info")]
    log_level: String,
}

#[tokio::main]
async fn main() -> Result<()> {
    let args = Args::parse();

    // Initialize logging
    let log_level = match args.log_level.to_lowercase().as_str() {
        "trace" => Level::TRACE,
        "debug" => Level::DEBUG,
        "info" => Level::INFO,
        "warn" => Level::WARN,
        "error" => Level::ERROR,
        _ => Level::INFO,
    };

    let subscriber = FmtSubscriber::builder()
        .with_max_level(log_level)
        .with_target(false)
        .with_thread_ids(true)
        .with_file(true)
        .with_line_number(true)
        .finish();

    tracing::subscriber::set_global_default(subscriber)?;

    info!("Starting Penguin Server v{}", env!("CARGO_PKG_VERSION"));

    // Create server using factory
    let addr: SocketAddr = format!("{}:{}", args.host, args.port).parse()?;
    let server = ServerFactory::from_config_file(&args.config).await?;

    info!("Configuration loaded from {}", args.config);

    // Start server
    server.serve(addr).await?;

    Ok(())
}
