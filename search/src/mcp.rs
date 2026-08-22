use crate::embedder_client::EmbedderHandle;
use crate::index::VectorIndex;
use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock, Implementation, ServerCapabilities, ServerInfo};
use rmcp::{schemars, tool, tool_handler, tool_router, ErrorData as McpError, ServerHandler};
use serde_json::json;
use std::sync::Arc;

const DEFAULT_TOP_K: u32 = 3;

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
pub struct SearchVaultArgs {
    /// O que procurar no vault, em linguagem natural — não precisa ser
    /// palavras literais do título da nota.
    pub query: String,
    /// Quantas notas retornar. Padrão: 3.
    #[serde(default)]
    pub top_k: Option<u32>,
}

/// Adapta o mesmo índice vetorial e o mesmo `Embedder` que o serviço gRPC
/// `Search` usa para uma superfície MCP: um agente (Cline, Claude Code,
/// ...) pode chamar `search_vault` como tool durante uma sessão, em vez
/// de pedir pra ler o vault inteiro manualmente.
///
/// Deliberadamente NÃO reimplementa a lógica de busca — só embrulha
/// `EmbedderHandle`/`VectorIndex`, os mesmos tipos usados por
/// `service::SearchService`. MCP e gRPC são duas fachadas sobre o mesmo
/// domínio, não dois sistemas paralelos.
#[derive(Clone)]
pub struct McpVaultServer {
    embedder: EmbedderHandle,
    index: Arc<VectorIndex>,
    // Só é lido pelo código gerado pela macro `#[tool_router]` abaixo — o
    // analisador de dead-code não enxerga isso.
    #[allow(dead_code)]
    tool_router: ToolRouter<McpVaultServer>,
}

impl McpVaultServer {
    pub fn new(embedder: EmbedderHandle, index: Arc<VectorIndex>) -> Self {
        Self {
            embedder,
            index,
            tool_router: Self::tool_router(),
        }
    }
}

#[tool_router]
impl McpVaultServer {
    #[tool(
        description = "Busca semântica no vault de notas: recebe uma query em linguagem \
                        natural e retorna só as notas mais relevantes (top-k), não o vault \
                        inteiro. Prefira isso a ler todos os arquivos do vault manualmente — \
                        custa uma fração do contexto."
    )]
    async fn search_vault(
        &self,
        Parameters(args): Parameters<SearchVaultArgs>,
    ) -> Result<CallToolResult, McpError> {
        let top_k = args.top_k.unwrap_or(DEFAULT_TOP_K) as usize;

        let query_vector =
            self.embedder.embed_one(args.query).await.map_err(|e| {
                McpError::internal_error(format!("falha ao embedar query: {e}"), None)
            })?;

        let results = self.index.search(&query_vector, top_k);

        let payload = json!({
            "results": results.iter().map(|r| json!({
                "note_id": r.note_id,
                "title": r.title,
                "snippet": r.snippet,
                "score": r.score,
            })).collect::<Vec<_>>(),
        });

        Ok(CallToolResult::success(vec![ContentBlock::text(
            payload.to_string(),
        )]))
    }
}

#[tool_handler]
impl ServerHandler for McpVaultServer {
    fn get_info(&self) -> ServerInfo {
        ServerInfo::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::from_build_env())
            .with_instructions(
                "Servidor MCP de busca semântica sobre um vault de notas (backlog de \
                 engenharia). Use a tool search_vault para recuperar só as notas relevantes \
                 para a tarefa atual, em vez de pedir para ler o vault inteiro."
                    .to_string(),
            )
    }
}
