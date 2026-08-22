//! Helpers compartilhados pelos testes de integração: sobem os três
//! serviços de verdade (Embedder com o modelo ONNX real, Search com um
//! índice vazio, e o servidor MCP) em portas efêmeras, e devolvem
//! clients já conectados. Nenhum mock — o mesmo binário e a mesma lógica
//! que rodam em produção.

use embedder::model;
use embedder::service::EmbedderService;
use proto::embedder::embedder_server::EmbedderServer;
use proto::search::search_client::SearchClient;
use proto::search::search_server::SearchServer;
use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
use search::embedder_client::EmbedderHandle;
use search::index::VectorIndex;
use search::mcp::McpVaultServer;
use search::metrics::Metrics;
use search::service::SearchService;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use tokio::net::TcpListener;
use tokio_stream::wrappers::TcpListenerStream;
use tonic::transport::{Channel, Server};

/// Cache do modelo compartilhado com o crate `embedder` — evita rebaixar
/// ~130MB toda vez que a suíte de testes roda.
fn model_cache_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../embedder/.fastembed_cache")
}

pub fn vault_fixture_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../vault-fixture/tasks")
}

async fn spawn_embedder() -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind embedder");
    let addr = listener.local_addr().expect("local_addr");

    let text_model =
        model::load_default(model_cache_dir()).expect("modelo de embeddings deveria carregar");
    let service = EmbedderService::new(text_model);

    tokio::spawn(async move {
        Server::builder()
            .add_service(EmbedderServer::new(service))
            .serve_with_incoming(TcpListenerStream::new(listener))
            .await
            .expect("embedder server crashed");
    });

    addr
}

async fn spawn_search(embedder_addr: SocketAddr) -> (SocketAddr, Arc<VectorIndex>, EmbedderHandle) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind search");
    let addr = listener.local_addr().expect("local_addr");

    let embedder = EmbedderHandle::connect_lazy(format!("http://{embedder_addr}"))
        .expect("connect_lazy não deveria falhar");
    let index = Arc::new(VectorIndex::new());
    let metrics = Arc::new(Metrics::new());
    let service = SearchService::new(embedder.clone(), Arc::clone(&index), metrics);

    tokio::spawn(async move {
        Server::builder()
            .add_service(SearchServer::new(service))
            .serve_with_incoming(TcpListenerStream::new(listener))
            .await
            .expect("search server crashed");
    });

    (addr, index, embedder)
}

async fn spawn_mcp(embedder: EmbedderHandle, index: Arc<VectorIndex>) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind mcp");
    let addr = listener.local_addr().expect("local_addr");

    tokio::spawn(async move {
        let service = StreamableHttpService::new(
            move || Ok(McpVaultServer::new(embedder.clone(), Arc::clone(&index))),
            LocalSessionManager::default().into(),
            StreamableHttpServerConfig::default(),
        );
        let router = axum::Router::new().nest_service("/mcp", service);
        axum::serve(listener, router)
            .await
            .expect("mcp server crashed");
    });

    addr
}

// `support` é compilado uma vez por binário de teste (golden_retrieval_test,
// token_reduction_test, mcp_test) — cada um usa só um subconjunto destes
// campos/funções, então "não lido" é esperado dependendo de qual binário
// está sendo checado, não um bug de um deles em particular.
#[allow(dead_code)]
struct System {
    search_addr: SocketAddr,
    mcp_addr: SocketAddr,
}

static SYSTEM: OnceLock<System> = OnceLock::new();

/// Sobe Embedder + Search + MCP reais em portas efêmeras, uma única vez
/// por binário de teste (ver comentário em [`system`]), e devolve o
/// endereço de cada um.
fn system() -> &'static System {
    SYSTEM.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let rt = tokio::runtime::Runtime::new().expect("build dedicated test runtime");
            rt.block_on(async move {
                let embedder_addr = spawn_embedder().await;
                let (search_addr, index, embedder) = spawn_search(embedder_addr).await;
                let mcp_addr = spawn_mcp(embedder, index).await;
                tx.send(System {
                    search_addr,
                    mcp_addr,
                })
                .expect("send System back to test thread");
                // Mantém o runtime (e os três servidores) vivos pelo resto do processo.
                std::future::pending::<()>().await;
            });
        });
        rx.recv().expect("servidores de teste deveriam inicializar")
    })
}

/// Devolve um client gRPC do `Search` já conectado ao sistema
/// compartilhado (ver [`system`] sobre por que é compartilhado entre
/// testes do mesmo binário: o modelo ONNX real só é carregado uma vez).
pub async fn spawn_system() -> SearchClient<Channel> {
    let addr = system().search_addr;
    SearchClient::connect(format!("http://{addr}"))
        .await
        .expect("connect ao Search server")
}

/// URL base do servidor MCP (streamable HTTP) do sistema compartilhado —
/// o path da tool fica em `{mcp_base_url()}/mcp`.
#[allow(dead_code)]
pub fn mcp_base_url() -> String {
    format!("http://{}", system().mcp_addr)
}
