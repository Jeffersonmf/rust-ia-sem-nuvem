use clap::Parser;
use proto::search::search_server::SearchServer;
use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
use search::embedder_client::EmbedderHandle;
use search::index::{IndexedNote, VectorIndex};
use search::mcp::McpVaultServer;
use search::metrics::Metrics;
use search::service::SearchService;
use search::vault;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;
use tonic::transport::Server;

const EMBEDDER_READY_RETRIES: u32 = 30;
const EMBEDDER_READY_RETRY_INTERVAL: Duration = Duration::from_secs(1);

/// Estimativa de tokens a partir de contagem de caracteres (~3.5
/// chars/token) — mesma heurística usada no demo original em Go, para que
/// os números continuem comparáveis entre as duas versões.
fn estimate_tokens(chars: usize) -> usize {
    (chars as f64 / 3.5) as usize
}

/// Espera o `Embedder` ficar pronto, tentando por até ~30s antes de
/// desistir.
///
/// Em `docker compose up`, não há garantia de que o container do
/// `Embedder` já esteja aceitando conexões gRPC quando o `Search` sobe —
/// `depends_on` só garante ordem de start, não prontidão, e um download
/// de modelo a frio pode levar dezenas de segundos. Um `?` direto na
/// primeira tentativa faria o `Search` crashar de cara nesse cenário.
/// Isso é um problema real de qualquer sistema distribuído com
/// dependências entre serviços, não um workaround específico de Docker.
async fn wait_for_embedder(embedder: &EmbedderHandle) -> anyhow::Result<usize> {
    let mut last_err = None;
    for attempt in 1..=EMBEDDER_READY_RETRIES {
        match embedder.probe_dimensions().await {
            Ok(dims) => return Ok(dims),
            Err(err) => {
                tracing::warn!(
                    attempt,
                    max_attempts = EMBEDDER_READY_RETRIES,
                    %err,
                    "Embedder ainda não respondeu, tentando de novo..."
                );
                last_err = Some(err);
                tokio::time::sleep(EMBEDDER_READY_RETRY_INTERVAL).await;
            }
        }
    }
    Err(anyhow::anyhow!(
        "Embedder não respondeu após {EMBEDDER_READY_RETRIES} tentativas: {:?}",
        last_err
    ))
}

/// Serviço de busca semântica sobre um vault de notas Markdown. Mantém o
/// índice vetorial em memória, delega embeddings ao serviço `Embedder`
/// via gRPC, e busca por similaridade de cosseno em paralelo (Rayon).
///
/// Expõe o mesmo índice por duas fachadas: gRPC (`Search`, para outros
/// serviços) e MCP (`search_vault`, para agentes de IA como o Cline).
#[derive(Debug, Parser)]
#[command(name = "search", version, about)]
struct Cli {
    /// Endereço em que o servidor gRPC escuta.
    #[arg(long, default_value = "0.0.0.0:50052")]
    addr: SocketAddr,

    /// Endereço em que o servidor MCP (streamable HTTP, path `/mcp`) escuta.
    #[arg(long, default_value = "0.0.0.0:8000")]
    mcp_addr: SocketAddr,

    /// Endereço gRPC do serviço Embedder.
    #[arg(long, default_value = "http://localhost:50051")]
    embedder_addr: String,

    /// Diretório de um vault (Markdown, ex.: estilo Obsidian) para indexar
    /// no boot. Se omitido, o índice começa vazio e é populado só via
    /// RPC `IndexNote`.
    #[arg(long)]
    vault_dir: Option<PathBuf>,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    let cli = Cli::parse();

    tracing::info!(embedder_addr = %cli.embedder_addr, "conectando ao Embedder...");
    let embedder = EmbedderHandle::connect_lazy(cli.embedder_addr)?;
    let dims = wait_for_embedder(&embedder).await?;
    tracing::info!(
        dims,
        "Embedder respondeu — dimensão do vetor detectada automaticamente"
    );

    let index = Arc::new(VectorIndex::new());
    let metrics = Arc::new(Metrics::new());

    // Readiness gate: toda a indexação do vault acontece ANTES do bind das
    // portas gRPC e MCP — nenhuma requisição é aceita contra um índice
    // parcialmente populado. Mesma ordem de boot da versão Go original
    // (mcp_vault/cmd/smart/main.go): carregar modelo -> carregar docs ->
    // embedar tudo -> construir índice -> só então escutar.
    if let Some(vault_dir) = &cli.vault_dir {
        index_vault(vault_dir, &embedder, &index).await?;
    }

    let shutdown = CancellationToken::new();
    spawn_mcp_server(
        cli.mcp_addr,
        embedder.clone(),
        Arc::clone(&index),
        shutdown.child_token(),
    );

    let service = SearchService::new(embedder, Arc::clone(&index), metrics);

    tracing::info!(addr = %cli.addr, indexed_notes = index.len(), "Search (gRPC) ouvindo");
    Server::builder()
        .add_service(SearchServer::new(service))
        .serve_with_shutdown(cli.addr, async move {
            shutdown_signal().await;
            shutdown.cancel();
        })
        .await?;

    Ok(())
}

/// Sobe o servidor MCP (streamable HTTP, montado em `/mcp`) numa task em
/// background, ao lado do servidor gRPC — mesma instância de processo,
/// mesmo índice em memória, duas fachadas de protocolo diferentes. Ver
/// `docs/design.md` para por que gRPC e MCP coexistem em vez de um
/// substituir o outro.
fn spawn_mcp_server(
    addr: SocketAddr,
    embedder: EmbedderHandle,
    index: Arc<VectorIndex>,
    cancellation: CancellationToken,
) {
    tokio::spawn(async move {
        let mcp_service = StreamableHttpService::new(
            move || Ok(McpVaultServer::new(embedder.clone(), Arc::clone(&index))),
            LocalSessionManager::default().into(),
            StreamableHttpServerConfig::default().with_cancellation_token(cancellation.clone()),
        );
        let router = axum::Router::new().nest_service("/mcp", mcp_service);

        let listener = match tokio::net::TcpListener::bind(addr).await {
            Ok(listener) => listener,
            Err(err) => {
                tracing::error!(%addr, %err, "falha ao bindar o endereço do servidor MCP");
                return;
            }
        };

        tracing::info!(%addr, "MCP (tool search_vault) ouvindo em /mcp");
        if let Err(err) = axum::serve(listener, router)
            .with_graceful_shutdown(async move { cancellation.cancelled().await })
            .await
        {
            tracing::error!(%err, "servidor MCP encerrou com erro");
        }
    });
}

async fn index_vault(
    vault_dir: &Path,
    embedder: &EmbedderHandle,
    index: &VectorIndex,
) -> anyhow::Result<()> {
    tracing::info!(vault_dir = %vault_dir.display(), "carregando vault...");
    let notes = vault::load_dir(vault_dir)?;

    let total_chars: usize = notes.iter().map(|n| n.content.len()).sum();
    tracing::info!(
        notes = notes.len(),
        total_chars,
        naive_concat_est_tokens = estimate_tokens(total_chars),
        "vault carregado — isso é o custo do modo ingênuo (concatenar tudo em toda query)"
    );

    // Embeda o vault inteiro numa única chamada em lote — throughput
    // importa aqui, não latência individual por nota (contraste com
    // `search`, que embeda uma query por vez porque latência é o que
    // importa nesse caminho).
    let start = Instant::now();
    let contents: Vec<String> = notes.iter().map(|n| n.content.clone()).collect();
    let vectors = embedder.embed_many(contents).await?;

    for (note, vector) in notes.into_iter().zip(vectors) {
        index.upsert(IndexedNote {
            note_id: note.note_id,
            title: note.title,
            content: note.content,
            vector,
        });
    }

    tracing::info!(
        elapsed = ?start.elapsed(),
        indexed_notes = index.len(),
        "índice pronto — cada busca agora custa só o top-k retornado, não o vault inteiro"
    );

    Ok(())
}

async fn shutdown_signal() {
    tokio::signal::ctrl_c()
        .await
        .expect("falha ao instalar o handler de Ctrl+C");
    tracing::info!("sinal de encerramento recebido, desligando graciosamente...");
}
