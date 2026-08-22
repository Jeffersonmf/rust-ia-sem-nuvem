use fastembed::{EmbeddingModel, InitOptions, TextEmbedding};
use std::path::PathBuf;

/// Carrega o modelo de embeddings padrão deste serviço: BGE-small-en-v1.5
/// (384 dimensões, ONNX, via `fastembed`), cacheado em `cache_dir` entre
/// execuções — só baixa da rede na primeira vez.
///
/// **Por que BGE-small, não `embeddinggemma-300m` (o modelo usado no demo
/// original em Go)**: BGE-small é ~5x menor em disco e mais rápido de
/// carregar, com qualidade de retrieval competitiva para vaults pequenos
/// (dezenas a poucas centenas de notas) — a escala deste projeto. Para um
/// vault muito maior ou domínio mais especializado, `embeddinggemma`
/// (768 dim) seria a escolha certa; ver `docs/trade-offs.md`.
pub fn load_default(cache_dir: PathBuf) -> anyhow::Result<TextEmbedding> {
    TextEmbedding::try_new(
        InitOptions::new(EmbeddingModel::BGESmallENV15).with_cache_dir(cache_dir),
    )
}
