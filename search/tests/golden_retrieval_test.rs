//! Teste "golden" de qualidade de retrieval: sobe os dois microsserviços
//! reais (modelo de embeddings real, índice real), indexa o vault de
//! fixture (`vault-fixture/tasks/`, formato TASK-XXX.md) via a RPC real
//! `IndexNote`, e confere que uma query em linguagem natural — sem
//! nenhuma palavra literal do título da nota certa — encontra a nota
//! certa via `Search`. Prova que a busca é *semântica* de verdade, não
//! coincidência de palavras-chave.

mod support;

use proto::search::{IndexNoteRequest, SearchRequest};
use search::vault;

async fn index_fixture_vault(
    client: &mut proto::search::search_client::SearchClient<tonic::transport::Channel>,
) {
    let notes = vault::load_dir(&support::vault_fixture_dir()).expect("load vault fixture");
    assert!(
        !notes.is_empty(),
        "vault-fixture/tasks/ não deveria estar vazio"
    );

    for note in notes {
        client
            .index_note(IndexNoteRequest {
                note_id: note.note_id,
                title: note.title,
                content: note.content,
            })
            .await
            .expect("index_note não deveria falhar");
    }
}

#[tokio::test]
async fn finds_the_stock_race_condition_task_by_meaning_not_keywords() {
    let mut client = support::spawn_system().await;
    index_fixture_vault(&mut client).await;

    // Nenhuma palavra desta query aparece literalmente no título de
    // TASK-001 ("Corrigir Race Condition no Inventário") — só na
    // *descrição* do problema, em outras palavras.
    let response = client
        .search(SearchRequest {
            query: "bug de concorrência fazendo o estoque do produto ficar negativo quando \
                    muitos pedidos chegam ao mesmo tempo"
                .to_string(),
            top_k: 3,
        })
        .await
        .expect("search não deveria falhar")
        .into_inner();

    let ids: Vec<&str> = response
        .results
        .iter()
        .map(|r| r.note_id.as_str())
        .collect();
    assert_eq!(
        ids.first(),
        Some(&"TASK-001"),
        "esperava TASK-001 no topo do ranking, resultados: {ids:?}"
    );
}

#[tokio::test]
async fn finds_the_payment_data_leak_task_by_meaning_not_keywords() {
    let mut client = support::spawn_system().await;
    index_fixture_vault(&mut client).await;

    let response = client
        .search(SearchRequest {
            query: "informação sensível de cartão de crédito exposta em texto puro nos registros do sistema"
                .to_string(),
            top_k: 3,
        })
        .await
        .expect("search não deveria falhar")
        .into_inner();

    let ids: Vec<&str> = response
        .results
        .iter()
        .map(|r| r.note_id.as_str())
        .collect();
    assert!(
        ids.contains(&"TASK-006"),
        "esperava TASK-006 (log vazando cartão) no top-3, resultados: {ids:?}"
    );
}

#[tokio::test]
async fn unrelated_query_still_returns_the_least_dissimilar_results_without_erroring() {
    let mut client = support::spawn_system().await;
    index_fixture_vault(&mut client).await;

    let response = client
        .search(SearchRequest {
            query: "receita de bolo de chocolate".to_string(),
            top_k: 3,
        })
        .await
        .expect("search não deveria falhar mesmo para queries fora do domínio do vault")
        .into_inner();

    assert_eq!(response.results.len(), 3);
}
