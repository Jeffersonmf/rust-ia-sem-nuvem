use std::fs;
use std::path::{Path, PathBuf};

/// Uma nota Markdown lida do vault, antes de ser embedada e indexada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VaultNote {
    pub note_id: String,
    pub title: String,
    pub content: String,
}

/// Carrega recursivamente todo `.md` sob `root`, ignorando diretórios
/// ocultos (`.obsidian`, `.git`, ...) — igual a como o Obsidian trata o
/// próprio vault. A ordem de retorno é determinística (ordenada por
/// caminho), para que indexação e testes sejam reprodutíveis.
pub fn load_dir(root: &Path) -> std::io::Result<Vec<VaultNote>> {
    let mut paths = Vec::new();
    collect_markdown_files(root, &mut paths)?;
    paths.sort();

    paths
        .into_iter()
        .map(|path| {
            let content = fs::read_to_string(&path)?;
            let note_id = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("nota-sem-nome")
                .to_string();
            let title = extract_title(&content).unwrap_or_else(|| note_id.clone());
            Ok(VaultNote {
                note_id,
                title,
                content,
            })
        })
        .collect()
}

fn collect_markdown_files(dir: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();

        if path.is_dir() {
            let is_hidden = path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with('.'));
            if !is_hidden {
                collect_markdown_files(&path, out)?;
            }
        } else if path.extension().is_some_and(|ext| ext == "md") {
            out.push(path);
        }
    }
    Ok(())
}

/// Extrai o título do primeiro heading de nível 1 (`# Título`). Cai de
/// volta para o `note_id` (nome do arquivo) se a nota não tiver um —
/// nunca falha por causa de uma nota mal formatada.
fn extract_title(content: &str) -> Option<String> {
    content
        .lines()
        .find(|line| line.trim_start().starts_with("# "))
        .map(|line| {
            line.trim_start()
                .trim_start_matches("# ")
                .trim()
                .to_string()
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn extracts_title_from_first_h1_heading() {
        let content = "algum texto antes\n# TASK-001: Corrigir bug\ncorpo da nota";
        assert_eq!(
            extract_title(content),
            Some("TASK-001: Corrigir bug".to_string())
        );
    }

    #[test]
    fn returns_none_when_there_is_no_h1_heading() {
        assert_eq!(extract_title("só um parágrafo, sem heading"), None);
    }

    #[test]
    fn load_dir_skips_hidden_directories_and_non_markdown_files() {
        let tmp = tempfile::tempdir().unwrap();
        fs::create_dir(tmp.path().join(".obsidian")).unwrap();
        fs::write(tmp.path().join(".obsidian/config.json"), "{}").unwrap();
        fs::write(tmp.path().join("nota.md"), "# Uma Nota\ncorpo").unwrap();
        fs::write(tmp.path().join("imagem.png"), "não é markdown").unwrap();

        let notes = load_dir(tmp.path()).unwrap();

        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].title, "Uma Nota");
    }

    #[test]
    fn load_dir_recurses_into_regular_subdirectories() {
        let tmp = tempfile::tempdir().unwrap();
        fs::create_dir(tmp.path().join("tasks")).unwrap();
        fs::write(tmp.path().join("tasks/TASK-001.md"), "# Primeira\ncorpo").unwrap();

        let notes = load_dir(tmp.path()).unwrap();

        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].note_id, "TASK-001");
    }

    #[test]
    fn falls_back_to_filename_when_note_has_no_heading() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(tmp.path().join("sem-titulo.md"), "corpo sem heading nenhum").unwrap();

        let notes = load_dir(tmp.path()).unwrap();

        assert_eq!(notes[0].title, "sem-titulo");
    }

    #[test]
    fn load_dir_result_is_deterministically_ordered() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(tmp.path().join("z.md"), "# Z").unwrap();
        fs::write(tmp.path().join("a.md"), "# A").unwrap();

        let notes = load_dir(tmp.path()).unwrap();

        assert_eq!(notes[0].note_id, "a");
        assert_eq!(notes[1].note_id, "z");
    }
}
