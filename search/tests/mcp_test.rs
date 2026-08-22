//! Prova, com um client HTTP real (não a lib `rmcp` do lado servidor),
//! que a fachada MCP funciona ponta a ponta: handshake `initialize`,
//! `tools/list` mostra `search_vault`, e `tools/call` retorna resultados
//! reais do índice. É o mesmo protocolo que o Cline fala.

mod support;

use proto::search::IndexNoteRequest;
use search::vault;
use serde_json::{json, Value};

/// Extrai o primeiro payload JSON de uma resposta em formato SSE
/// (`data: {...}`) — o transporte streamable-http do MCP responde assim
/// mesmo para chamadas request/response simples. A primeira linha
/// `data:` costuma vir vazia (keep-alive), então pula até achar uma com
/// conteúdo de verdade.
fn parse_sse_json(body: &str) -> Value {
    body.lines()
        .filter_map(|line| line.strip_prefix("data: "))
        .find(|data| !data.is_empty())
        .map(|data| serde_json::from_str(data).expect("linha `data:` deveria ser JSON válido"))
        .expect("resposta SSE deveria conter ao menos uma linha `data:` com payload")
}

#[tokio::test]
async fn mcp_handshake_lists_and_calls_search_vault_end_to_end() {
    let mut grpc_client = support::spawn_system().await;

    // Indexa o vault via a mesma RPC gRPC usada pelos outros testes —
    // o servidor MCP compartilha esse índice, não tem o seu próprio.
    let notes = vault::load_dir(&support::vault_fixture_dir()).expect("load vault fixture");
    for note in notes {
        grpc_client
            .index_note(IndexNoteRequest {
                note_id: note.note_id,
                title: note.title,
                content: note.content,
            })
            .await
            .expect("index_note não deveria falhar");
    }

    let http = reqwest::Client::new();
    let mcp_url = format!("{}/mcp", support::mcp_base_url());

    // 1) initialize — estabelece a sessão MCP.
    let init_response = http
        .post(&mcp_url)
        .header("Accept", "application/json, text/event-stream")
        .json(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2024-11-05",
                "capabilities": {},
                "clientInfo": { "name": "integration-test", "version": "1.0" },
            },
        }))
        .send()
        .await
        .expect("initialize não deveria falhar");

    let session_id = init_response
        .headers()
        .get("mcp-session-id")
        .expect("resposta de initialize deveria trazer mcp-session-id")
        .to_str()
        .expect("session id deveria ser ASCII")
        .to_string();

    let init_body = init_response.text().await.expect("ler corpo de initialize");
    let init_json = parse_sse_json(&init_body);
    assert_eq!(init_json["result"]["serverInfo"]["name"], "rmcp");

    // 2) notifications/initialized — completa o handshake MCP.
    http.post(&mcp_url)
        .header("Accept", "application/json, text/event-stream")
        .header("mcp-session-id", &session_id)
        .json(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))
        .send()
        .await
        .expect("notifications/initialized não deveria falhar");

    // 3) tools/list — confirma que search_vault está registrada e documentada.
    let list_response = http
        .post(&mcp_url)
        .header("Accept", "application/json, text/event-stream")
        .header("mcp-session-id", &session_id)
        .json(&json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {} }))
        .send()
        .await
        .expect("tools/list não deveria falhar")
        .text()
        .await
        .expect("ler corpo de tools/list");
    let list_json = parse_sse_json(&list_response);
    let tool_names: Vec<&str> = list_json["result"]["tools"]
        .as_array()
        .expect("tools deveria ser um array")
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert!(
        tool_names.contains(&"search_vault"),
        "esperava search_vault em tools/list, veio: {tool_names:?}"
    );

    // 4) tools/call — chama search_vault de verdade, exatamente como o Cline faria.
    let call_response = http
        .post(&mcp_url)
        .header("Accept", "application/json, text/event-stream")
        .header("mcp-session-id", &session_id)
        .json(&json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": {
                "name": "search_vault",
                "arguments": {
                    "query": "informação sensível de cartão de crédito exposta em texto puro",
                    "top_k": 3,
                },
            },
        }))
        .send()
        .await
        .expect("tools/call não deveria falhar")
        .text()
        .await
        .expect("ler corpo de tools/call");
    let call_json = parse_sse_json(&call_response);

    assert_eq!(call_json["result"]["isError"], false);
    let text_payload = call_json["result"]["content"][0]["text"]
        .as_str()
        .expect("content[0].text deveria ser uma string");
    let results: Value = serde_json::from_str(text_payload).expect("payload deveria ser JSON");
    let note_ids: Vec<&str> = results["results"]
        .as_array()
        .expect("results deveria ser um array")
        .iter()
        .map(|r| r["note_id"].as_str().unwrap())
        .collect();
    assert!(
        note_ids.contains(&"TASK-006"),
        "esperava TASK-006 (log vazando cartão) no top-3 via MCP, veio: {note_ids:?}"
    );
}
