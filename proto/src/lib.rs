//! Código gerado a partir dos `.proto` em `proto/*.proto` (via `tonic-build`
//! em `build.rs`). Único ponto de verdade do contrato entre `embedder` e
//! `search` — nenhum dos dois serviços depende do código-fonte do outro,
//! só deste crate.

pub mod embedder {
    tonic::include_proto!("embedder.v1");
}

pub mod search {
    tonic::include_proto!("search.v1");
}
