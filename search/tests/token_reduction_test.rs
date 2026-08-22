//! Replica a métrica central do talk que inspirou este projeto ("IA sem
//! Nuvem, em Golang"): comparar o custo de contexto de concatenar o vault
//! inteiro contra o de retornar só os documentos relevantes para uma
//! query. O demo original (Go + Kronk, vault de 26 notas) mediu ~47.000
//! tokens (ingênuo) vs ~4.000 tokens (semântico) — ~91% de redução.
//!
//! A comparação aqui usa o conteúdo INTEIRO das notas selecionadas (não
//! os snippets truncados que a API realmente devolve) contra o vault
//! inteiro — a mesma metodologia do demo original, para o número ser
//! comparável e honesto: mede o ganho de *seleção* (poucas notas
//! relevantes, não todas), não um truque de truncar texto.

mod support;

use proto::search::{IndexNoteRequest, SearchRequest};
use search::vault;
use std::collections::HashMap;

/// ~3.5 chars/token — mesma heurística usada no demo original em Go, para
/// os números continuarem comparáveis entre as duas versões.
fn estimate_tokens(chars: usize) -> usize {
    (chars as f64 / 3.5) as usize
}

#[tokio::test]
async fn semantic_search_selects_a_small_fraction_of_the_vault_for_a_targeted_query() {
    let mut client = support::spawn_system().await;

    let notes = vault::load_dir(&support::vault_fixture_dir()).expect("load vault fixture");
    let content_len_by_id: HashMap<String, usize> = notes
        .iter()
        .map(|n| (n.note_id.clone(), n.content.len()))
        .collect();
    let naive_concat_chars: usize = content_len_by_id.values().sum();

    for note in &notes {
        client
            .index_note(IndexNoteRequest {
                note_id: note.note_id.clone(),
                title: note.title.clone(),
                content: note.content.clone(),
            })
            .await
            .expect("index_note não deveria falhar");
    }

    let response = client
        .search(SearchRequest {
            query: "corrigir bug de concorrência no estoque durante uma promoção".to_string(),
            top_k: 3,
        })
        .await
        .expect("search não deveria falhar")
        .into_inner();

    assert!(!response.results.is_empty());

    let selected_full_chars: usize = response
        .results
        .iter()
        .map(|r| content_len_by_id[&r.note_id])
        .sum();

    let naive_tokens = estimate_tokens(naive_concat_chars);
    let selected_tokens = estimate_tokens(selected_full_chars);
    let reduction_pct = 100.0 * (1.0 - selected_tokens as f64 / naive_tokens as f64);

    println!(
        "vault inteiro concatenado: ~{naive_tokens} tokens ({} notas) | top-{} selecionado (docs inteiros): ~{selected_tokens} tokens | redução: {reduction_pct:.1}%",
        notes.len(),
        response.results.len(),
    );

    // Limiar conservador: este vault de fixture (12 notas) é bem menor
    // que o do demo original (26), então a redução proporcional aqui
    // tende a ser menor que os ~91% medidos lá — a asserção prova a
    // ordem de grandeza do ganho neste vault, não tenta reproduzir o
    // número exato de um sistema com dataset e modelo diferentes.
    assert!(
        reduction_pct > 50.0,
        "redução de tokens abaixo do esperado: {reduction_pct:.1}%"
    );

    // Bônus, não parte da asserção principal: a resposta real da API usa
    // snippets truncados, não os documentos inteiros usados na
    // comparação acima — o custo de contexto real é ainda menor.
    let snippet_chars: usize = response.results.iter().map(|r| r.snippet.len()).sum();
    println!(
        "payload real da API (snippets truncados): ~{} tokens",
        estimate_tokens(snippet_chars)
    );
}
