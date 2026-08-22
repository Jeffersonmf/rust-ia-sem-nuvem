use proto::embedder::embedder_server::Embedder;
use proto::embedder::{EmbedBatchRequest, EmbedBatchResponse, EmbedRequest, EmbedResponse};
use std::sync::Arc;
use tonic::{Request, Response, Status};
use tracing::instrument;

/// Implementação gRPC do serviço `Embedder`, sobre um modelo `fastembed`
/// carregado uma única vez no boot.
///
/// `TextEmbedding` é `Send + Sync` e `embed()` recebe `&self` — múltiplas
/// chamadas concorrentes não precisam de nenhum `Mutex` aqui. O trabalho
/// pesado (inferência ONNX, puramente CPU-bound) roda em
/// `spawn_blocking`: bloquear uma das poucas threads do runtime async do
/// Tokio com uma inferência de dezenas de ms travaria todas as outras
/// requisições que só estão esperando I/O.
pub struct EmbedderService {
    model: Arc<fastembed::TextEmbedding>,
}

impl EmbedderService {
    pub fn new(model: fastembed::TextEmbedding) -> Self {
        Self {
            model: Arc::new(model),
        }
    }

    async fn embed_texts(&self, texts: Vec<String>) -> Result<Vec<Vec<f32>>, Status> {
        let model = Arc::clone(&self.model);
        let n = texts.len();
        tokio::task::spawn_blocking(move || model.embed(texts, None))
            .await
            .map_err(|e| Status::internal(format!("tarefa de embedding cancelada: {e}")))?
            .map_err(|e| Status::internal(format!("falha ao gerar embedding de {n} texto(s): {e}")))
    }
}

#[tonic::async_trait]
impl Embedder for EmbedderService {
    #[instrument(skip_all)]
    async fn embed(
        &self,
        request: Request<EmbedRequest>,
    ) -> Result<Response<EmbedResponse>, Status> {
        let text = request.into_inner().text;
        if text.trim().is_empty() {
            return Err(Status::invalid_argument(
                "texto vazio não pode ser embedado",
            ));
        }

        let mut vectors = self.embed_texts(vec![text]).await?;
        let vector = vectors
            .pop()
            .ok_or_else(|| Status::internal("modelo não retornou nenhum vetor"))?;

        Ok(Response::new(EmbedResponse { vector }))
    }

    #[instrument(skip_all)]
    async fn embed_batch(
        &self,
        request: Request<EmbedBatchRequest>,
    ) -> Result<Response<EmbedBatchResponse>, Status> {
        let texts = request.into_inner().texts;
        if texts.is_empty() {
            return Ok(Response::new(EmbedBatchResponse { embeddings: vec![] }));
        }

        let vectors = self.embed_texts(texts).await?;
        let embeddings = vectors
            .into_iter()
            .map(|vector| EmbedResponse { vector })
            .collect();

        Ok(Response::new(EmbedBatchResponse { embeddings }))
    }
}
