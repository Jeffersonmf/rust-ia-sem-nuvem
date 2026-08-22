use clap::Parser;
use embedder::model;
use embedder::service::EmbedderService;
use proto::embedder::embedder_server::EmbedderServer;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Instant;
use tonic::transport::Server;

/// Serviço de embeddings: transforma texto em vetores localmente, via um
/// modelo ONNX pequeno (BGE-small, 384 dimensões) — sem nenhuma chamada a
/// uma API de nuvem depois do primeiro download do modelo.
#[derive(Debug, Parser)]
#[command(name = "embedder", version, about)]
struct Cli {
    /// Endereço em que o servidor gRPC escuta.
    #[arg(long, default_value = "0.0.0.0:50051")]
    addr: SocketAddr,

    /// Diretório onde o modelo baixado fica em cache entre execuções.
    #[arg(long, default_value = "./.fastembed_cache")]
    cache_dir: PathBuf,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    let cli = Cli::parse();

    tracing::info!(cache_dir = %cli.cache_dir.display(), "carregando modelo de embeddings (BGE-small-en-v1.5)...");
    let start = Instant::now();
    let text_model = model::load_default(cli.cache_dir)?;
    tracing::info!(elapsed = ?start.elapsed(), "modelo carregado");

    let service = EmbedderService::new(text_model);

    tracing::info!(addr = %cli.addr, "Embedder ouvindo");
    Server::builder()
        .add_service(EmbedderServer::new(service))
        .serve_with_shutdown(cli.addr, shutdown_signal())
        .await?;

    Ok(())
}

async fn shutdown_signal() {
    tokio::signal::ctrl_c()
        .await
        .expect("falha ao instalar o handler de Ctrl+C");
    tracing::info!("sinal de encerramento recebido, desligando graciosamente...");
}
