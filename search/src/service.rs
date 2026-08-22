use crate::embedder_client::EmbedderHandle;
use crate::index::{IndexedNote, VectorIndex};
use crate::metrics::Metrics;
use proto::search::search_server::Search;
use proto::search::{
    IndexNoteRequest, IndexNoteResponse, MetricsSnapshot, SearchRequest, SearchResponse,
    SearchResult, StreamMetricsRequest,
};
use std::pin::Pin;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio_stream::wrappers::IntervalStream;
use tokio_stream::{Stream, StreamExt};
use tonic::{Request, Response, Status};
use tracing::instrument;

const DEFAULT_TOP_K: u32 = 3;
const MIN_METRICS_INTERVAL_MS: u32 = 100;

/// Implementação gRPC do serviço `Search`: mantém o índice vetorial em
/// memória, delega a vetorização ao `Embedder` via `EmbedderHandle`, e
/// expõe métricas ao vivo via `StreamMetrics`.
pub struct SearchService {
    embedder: EmbedderHandle,
    index: Arc<VectorIndex>,
    metrics: Arc<Metrics>,
}

impl SearchService {
    pub fn new(embedder: EmbedderHandle, index: Arc<VectorIndex>, metrics: Arc<Metrics>) -> Self {
        Self {
            embedder,
            index,
            metrics,
        }
    }
}

#[tonic::async_trait]
impl Search for SearchService {
    #[instrument(skip_all, fields(note_id = %request.get_ref().note_id))]
    async fn index_note(
        &self,
        request: Request<IndexNoteRequest>,
    ) -> Result<Response<IndexNoteResponse>, Status> {
        let req = request.into_inner();
        if req.note_id.is_empty() {
            return Err(Status::invalid_argument("note_id não pode ser vazio"));
        }

        let vector = self
            .embedder
            .embed_one(req.content.clone())
            .await
            .map_err(|e| Status::internal(format!("falha ao embedar nota {}: {e}", req.note_id)))?;

        self.index.upsert(IndexedNote {
            note_id: req.note_id,
            title: req.title,
            content: req.content,
            vector,
        });

        Ok(Response::new(IndexNoteResponse { ok: true }))
    }

    #[instrument(skip_all, fields(query = %request.get_ref().query))]
    async fn search(
        &self,
        request: Request<SearchRequest>,
    ) -> Result<Response<SearchResponse>, Status> {
        let start = Instant::now();
        let req = request.into_inner();
        if req.query.trim().is_empty() {
            return Err(Status::invalid_argument("query não pode ser vazia"));
        }
        let top_k = if req.top_k == 0 {
            DEFAULT_TOP_K
        } else {
            req.top_k
        } as usize;

        let query_vector = self
            .embedder
            .embed_one(req.query)
            .await
            .map_err(|e| Status::internal(format!("falha ao embedar query: {e}")))?;

        let results = self.index.search(&query_vector, top_k);
        self.metrics.record_query(start.elapsed());

        let results = results
            .into_iter()
            .map(|r| SearchResult {
                note_id: r.note_id,
                title: r.title,
                snippet: r.snippet,
                score: r.score,
            })
            .collect();

        Ok(Response::new(SearchResponse { results }))
    }

    type StreamMetricsStream = Pin<Box<dyn Stream<Item = Result<MetricsSnapshot, Status>> + Send>>;

    async fn stream_metrics(
        &self,
        request: Request<StreamMetricsRequest>,
    ) -> Result<Response<Self::StreamMetricsStream>, Status> {
        let interval_ms = request
            .into_inner()
            .interval_ms
            .max(MIN_METRICS_INTERVAL_MS);
        let metrics = Arc::clone(&self.metrics);
        let index = Arc::clone(&self.index);

        let ticker = tokio::time::interval(Duration::from_millis(u64::from(interval_ms)));

        // `Result<_, Status>` é o tipo de item exigido pela stream gerada
        // pelo tonic para esta RPC — `Status` (176 bytes) não é algo que
        // este código controle, então o lint de "Err muito grande" não
        // tem uma correção aplicável aqui.
        #[allow(clippy::result_large_err)]
        let stream = IntervalStream::new(ticker).map(move |_| {
            let snap = metrics.snapshot();
            Ok(MetricsSnapshot {
                queries_total: snap.queries_total,
                queries_per_second: snap.queries_per_second,
                p50_latency_ms: snap.p50_latency_ms,
                p99_latency_ms: snap.p99_latency_ms,
                indexed_notes: index.len() as u64,
                uptime_seconds: snap.uptime_seconds,
            })
        });

        Ok(Response::new(Box::pin(stream)))
    }
}
