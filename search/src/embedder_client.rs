use proto::embedder::embedder_client::EmbedderClient;
use proto::embedder::{EmbedBatchRequest, EmbedRequest};
use tonic::transport::Channel;
use tonic::Status;

/// Cliente gRPC fino sobre o serviço `Embedder`. `search` nunca sabe nada
/// sobre `fastembed`/ONNX — só conhece este contrato tipado.
#[derive(Clone)]
pub struct EmbedderHandle {
    client: EmbedderClient<Channel>,
}

impl EmbedderHandle {
    /// Conecta de forma "lazy": não falha se o Embedder ainda não estiver
    /// de pé no momento da chamada — a conexão real só acontece na
    /// primeira RPC. Isso importa em Docker Compose, onde a ordem exata
    /// de boot dos dois serviços não é garantida.
    pub fn connect_lazy(embedder_addr: String) -> anyhow::Result<Self> {
        let channel = Channel::from_shared(embedder_addr)?.connect_lazy();
        Ok(Self {
            client: EmbedderClient::new(channel),
        })
    }

    pub async fn embed_one(&self, text: String) -> Result<Vec<f32>, Status> {
        let response = self
            .client
            .clone()
            .embed(EmbedRequest { text })
            .await?
            .into_inner();
        Ok(response.vector)
    }

    pub async fn embed_many(&self, texts: Vec<String>) -> Result<Vec<Vec<f32>>, Status> {
        if texts.is_empty() {
            return Ok(vec![]);
        }
        let response = self
            .client
            .clone()
            .embed_batch(EmbedBatchRequest { texts })
            .await?
            .into_inner();
        Ok(response.embeddings.into_iter().map(|e| e.vector).collect())
    }

    /// Sonda a dimensão do vetor embedando um texto qualquer — usado no
    /// boot para descobrir a dimensão do modelo em vez de fixá-la em
    /// código (se o Embedder trocar de modelo, `search` se adapta sem
    /// mudar uma linha). Mesmo padrão de `embeddingDims()` na versão Go
    /// original (`mcp_vault/cmd/smart/main.go`).
    pub async fn probe_dimensions(&self) -> Result<usize, Status> {
        let vector = self.embed_one("dimension probe".to_string()).await?;
        Ok(vector.len())
    }
}
