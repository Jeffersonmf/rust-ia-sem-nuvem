//! Helpers compartilhados pelos testes de integração: sobem os dois
//! microsserviços de verdade (Embedder com o modelo ONNX real, Search com
//! um índice vazio) em portas efêmeras, e devolvem um client gRPC já
//! conectado. Nenhum mock — o mesmo binário e a mesma lógica que rodam em
//! produção.

use embedder::model;
use embedder::service::EmbedderService;
use proto::embedder::embedder_server::EmbedderServer;
use proto::search::search_client::SearchClient;
use proto::search::search_server::SearchServer;
use search::embedder_client::EmbedderHandle;
use search::index::VectorIndex;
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

async fn spawn_search(embedder_addr: SocketAddr) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind search");
    let addr = listener.local_addr().expect("local_addr");

    let embedder = EmbedderHandle::connect_lazy(format!("http://{embedder_addr}"))
        .expect("connect_lazy não deveria falhar");
    let index = Arc::new(VectorIndex::new());
    let metrics = Arc::new(Metrics::new());
    let service = SearchService::new(embedder, index, metrics);

    tokio::spawn(async move {
        Server::builder()
            .add_service(SearchServer::new(service))
            .serve_with_incoming(TcpListenerStream::new(listener))
            .await
            .expect("search server crashed");
    });

    addr
}

static SEARCH_ADDR: OnceLock<SocketAddr> = OnceLock::new();

/// Sobe Embedder + Search reais em portas efêmeras, uma única vez por
/// binário de teste, e devolve um client gRPC do Search já conectado.
///
/// Cada `#[tokio::test]` roda no seu próprio runtime Tokio isolado — um
/// `Arc`/`OnceLock` comum não sobreviveria ao fim do primeiro teste que o
/// inicializasse. Por isso os servidores rodam num runtime próprio, numa
/// thread OS dedicada que vive por todo o processo do binário de teste:
/// o modelo ONNX real (custoso de carregar) é carregado uma única vez e
/// compartilhado por todos os testes deste arquivo, em vez de uma vez por
/// teste — o que também evita contenção no lock de cache do `hf-hub`
/// quando testes rodam em paralelo.
pub async fn spawn_system() -> SearchClient<Channel> {
    let addr = *SEARCH_ADDR.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let rt = tokio::runtime::Runtime::new().expect("build dedicated test runtime");
            rt.block_on(async move {
                let embedder_addr = spawn_embedder().await;
                let search_addr = spawn_search(embedder_addr).await;
                tx.send(search_addr)
                    .expect("send search_addr back to test thread");
                // Mantém o runtime (e os servidores) vivos pelo resto do processo.
                std::future::pending::<()>().await;
            });
        });
        rx.recv().expect("servidores de teste deveriam inicializar")
    });

    SearchClient::connect(format!("http://{addr}"))
        .await
        .expect("connect ao Search server")
}
