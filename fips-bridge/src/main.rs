mod fips;
mod handlers;

use clap::Parser;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use tower_http::cors::CorsLayer;

#[derive(Parser, Debug)]
#[command(name = "fips-bridge")]
struct Cli {
    /// FIPS control socket path (overrides FIPS_CONTROL_SOCKET env var).
    #[arg(short = 's', long)]
    socket: Option<PathBuf>,

    /// HTTP listen address.
    #[arg(short = 'a', long, default_value = "127.0.0.1:8088")]
    listen: SocketAddr,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt::init();

    let cli = Cli::parse();
    let socket = cli
        .socket
        .or_else(|| std::env::var("FIPS_CONTROL_SOCKET").ok().map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("/run/fips/control.sock"));

    tracing::info!(socket = %socket.display(), listen = %cli.listen, "fips-bridge starting");

    let state = handlers::AppState {
        socket: Arc::new(socket),
    };
    // MVP: permissive CORS for local frontend dev; tighten before any non-local deployment.
    let app = handlers::router(state).layer(CorsLayer::permissive());

    let listener = tokio::net::TcpListener::bind(cli.listen).await?;
    axum::serve(listener, app).await?;
    Ok(())
}
