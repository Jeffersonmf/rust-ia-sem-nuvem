use rayon::prelude::*;
use std::collections::HashMap;
use std::sync::RwLock;

#[derive(Debug, Clone)]
pub struct IndexedNote {
    pub note_id: String,
    pub title: String,
    pub content: String,
    pub vector: Vec<f32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ScoredNote {
    pub note_id: String,
    pub title: String,
    pub snippet: String,
    pub score: f32,
}

/// Índice vetorial em memória, buscado por similaridade de cosseno em
/// paralelo (Rayon) sobre todas as notas.
///
/// **Por que não HNSW/ANN aqui**: um vault pessoal do Obsidian tipicamente
/// tem centenas a poucos milhares de notas — busca exata paralela nessa
/// escala já roda em frações de milissegundo (ver benchmark em
/// `docs/design.md`), e busca exata nunca erra o vizinho mais próximo,
/// ao contrário de ANN. Trocar por HNSW só se justificaria na casa de
/// centenas de milhares de notas — decisão documentada, não ausência de
/// conhecimento da técnica.
#[derive(Default)]
pub struct VectorIndex {
    notes: RwLock<HashMap<String, IndexedNote>>,
}

impl VectorIndex {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn upsert(&self, note: IndexedNote) {
        self.notes
            .write()
            .unwrap()
            .insert(note.note_id.clone(), note);
    }

    pub fn len(&self) -> usize {
        self.notes.read().unwrap().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Busca as `top_k` notas mais similares a `query_vector` por
    /// similaridade de cosseno, em paralelo sobre todas as notas
    /// indexadas.
    pub fn search(&self, query_vector: &[f32], top_k: usize) -> Vec<ScoredNote> {
        let notes = self.notes.read().unwrap();

        let mut scored: Vec<ScoredNote> = notes
            .par_iter()
            .map(|(_, note)| ScoredNote {
                note_id: note.note_id.clone(),
                title: note.title.clone(),
                snippet: snippet_of(&note.content),
                score: cosine_similarity(query_vector, &note.vector),
            })
            .collect();

        scored.sort_unstable_by(|a, b| b.score.total_cmp(&a.score));
        scored.truncate(top_k);
        scored
    }
}

fn snippet_of(content: &str) -> String {
    const MAX_CHARS: usize = 160;
    let trimmed = content.trim();
    match trimmed.char_indices().nth(MAX_CHARS) {
        Some((byte_idx, _)) => format!("{}…", &trimmed[..byte_idx]),
        None => trimmed.to_string(),
    }
}

/// Similaridade de cosseno entre dois vetores. Retorna `0.0` (não
/// relacionado) se algum dos vetores tiver magnitude zero, em vez de
/// dividir por zero — vetores nulos não deveriam existir vindos do
/// modelo de embeddings, mas essa função não confia nisso.
fn cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
    let dot: f32 = a.iter().zip(b).map(|(x, y)| x * y).sum();
    let norm_a = a.iter().map(|x| x * x).sum::<f32>().sqrt();
    let norm_b = b.iter().map(|x| x * x).sum::<f32>().sqrt();

    if norm_a == 0.0 || norm_b == 0.0 {
        return 0.0;
    }
    dot / (norm_a * norm_b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(id: &str, vector: Vec<f32>) -> IndexedNote {
        IndexedNote {
            note_id: id.to_string(),
            title: id.to_string(),
            content: format!("conteúdo de {id}"),
            vector,
        }
    }

    #[test]
    fn identical_vectors_score_one() {
        assert!((cosine_similarity(&[1.0, 0.0], &[1.0, 0.0]) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn orthogonal_vectors_score_zero() {
        assert!(cosine_similarity(&[1.0, 0.0], &[0.0, 1.0]).abs() < 1e-6);
    }

    #[test]
    fn opposite_vectors_score_minus_one() {
        assert!((cosine_similarity(&[1.0, 0.0], &[-1.0, 0.0]) - (-1.0)).abs() < 1e-6);
    }

    #[test]
    fn zero_vector_never_panics_and_scores_zero() {
        assert_eq!(cosine_similarity(&[0.0, 0.0], &[1.0, 0.0]), 0.0);
    }

    #[test]
    fn search_ranks_by_similarity_descending() {
        let index = VectorIndex::new();
        index.upsert(note("far", vec![0.0, 1.0]));
        index.upsert(note("close", vec![0.99, 0.01]));
        index.upsert(note("exact", vec![1.0, 0.0]));

        let results = index.search(&[1.0, 0.0], 3);

        assert_eq!(results.len(), 3);
        assert_eq!(results[0].note_id, "exact");
        assert_eq!(results[1].note_id, "close");
        assert_eq!(results[2].note_id, "far");
    }

    #[test]
    fn search_respects_top_k() {
        let index = VectorIndex::new();
        for i in 0..10 {
            index.upsert(note(&i.to_string(), vec![i as f32, 1.0]));
        }
        assert_eq!(index.search(&[5.0, 1.0], 3).len(), 3);
    }

    #[test]
    fn upsert_with_same_id_replaces_the_note() {
        let index = VectorIndex::new();
        index.upsert(note("a", vec![1.0, 0.0]));
        index.upsert(note("a", vec![0.0, 1.0]));
        assert_eq!(index.len(), 1);
        assert_eq!(index.search(&[0.0, 1.0], 1)[0].note_id, "a");
    }
}
