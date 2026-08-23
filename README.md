# 🧠 IA sem Nuvem, em Rust

![Rust](https://img.shields.io/badge/rust-1.97%2B-orange.svg?logo=rust)
![Tests](https://img.shields.io/badge/tests-22%20passing-brightgreen.svg)
![Clippy](https://img.shields.io/badge/clippy-0%20warnings-brightgreen.svg)
![Docker](https://img.shields.io/badge/docker-2%20services-blue.svg?logo=docker)
![MCP](https://img.shields.io/badge/MCP-Cline%20compatible-9cf.svg)
![License](https://img.shields.io/badge/license-MIT-lightgrey.svg)

**Autor:** [Jefferson Marchetti](mailto:jeffersonm.ferreira@gmail.com)
**Talk original:** [IA sem Nuvem em Golang, GolangSP (YouTube)](https://www.youtube.com/watch?v=hKJ-kUwpsgw)

## Visão geral

Sistema de busca semântica local sobre uma base de notas em Markdown, sem
dependência de serviços de IA em nuvem. A solução é composta por dois
microsserviços em Rust que se comunicam via gRPC e expõem uma ferramenta
MCP (Model Context Protocol) para uso com agentes de codificação como o
Cline.

O projeto é a reimplementação em Rust da arquitetura apresentada na talk
["IA sem Nuvem em Golang"](https://www.youtube.com/watch?v=hKJ-kUwpsgw)
(comunidade GolangSP, junho de 2026). A talk demonstrou, usando o
framework [Kronk](https://github.com/ardanlabs/kronk) em Go, a diferença
entre um servidor MCP que retorna todo o conteúdo de uma base de
conhecimento e um servidor que retorna apenas os trechos relevantes para
uma consulta: aproximadamente 47 mil tokens contra 4 mil, com a mesma
qualidade de resposta. Este projeto reproduz a mesma arquitetura como um
sistema em Rust, com foco em comunicação entre serviços via gRPC,
alocação de memória controlada e alto throughput.

## Funcionalidades

- Geração de embeddings local via ONNX (`fastembed`), sem chamadas a APIs externas.
- Índice vetorial em memória, com busca por similaridade de cosseno paralelizada (Rayon).
- Comunicação entre serviços via gRPC, com contrato definido em Protocol Buffers.
- RPC de streaming para métricas de latência e throughput (percentis via `hdrhistogram`).
- Integração com agentes de codificação via MCP, com suporte testado ao Cline.
- Suíte de testes automatizados executada contra o modelo de embeddings real, sem mocks.
- Imagens Docker por serviço, com builds multi-stage.

## Arquitetura

```mermaid
flowchart TD
    User(["Desenvolvedor\n(VS Code)"])
    Cline["Cline"]
    Search["search\ngRPC :50052 · MCP :8000/mcp\níndice vetorial em memória"]
    Embedder["embedder\ngRPC :50051\nfastembed / ONNX local"]
    Vault["vault-fixture/tasks\nnotas Markdown"]

    User -->|"tarefa de código"| Cline
    Cline -->|"MCP: search_vault(query)"| Search
    Search -->|"gRPC: Embed / EmbedBatch"| Embedder
    Search -->|"boot: indexação"| Vault

    style Search fill:#51cf66,color:#fff
    style Embedder fill:#339af0,color:#fff
```

| Serviço | Responsabilidade | Portas |
|---|---|---|
| `embedder` | Geração de embeddings via modelo ONNX local | gRPC 50051 |
| `search` | Indexação, busca vetorial, API gRPC e servidor MCP | gRPC 50052, MCP 8000 |

Documentação detalhada de arquitetura em [`docs/design.md`](./docs/design.md).

## Requisitos

- Rust 1.97+
- `protoc` (Protocol Buffers compiler): `brew install protobuf` ou `apt install protobuf-compiler`
- Docker (opcional, para execução via containers)

## Como executar

### Localmente

```bash
make run-embedder    # sobe o Embedder (porta 50051)
make run-search       # sobe o Search, indexando vault-fixture/tasks (50052 gRPC / 8000 MCP)
```

### Via Docker

```bash
make docker-up
```

Na primeira execução, o modelo de embeddings (~130MB) é baixado do
Hugging Face e armazenado em cache local
(`embedder/.fastembed_cache/`, gitignored). Execuções subsequentes não
requerem acesso à rede.

## Verificação

### Suíte automatizada

```bash
git clone <este-repositório> && cd rust-ia-sem-nuvem
make check
```

`make check` executa `cargo fmt --check`, `cargo clippy -D warnings` e os
22 testes, todos contra o modelo de embeddings real (sem mocks),
incluindo o golden test de retrieval, o benchmark de redução de tokens e
o teste MCP end-to-end. Saída esperada:

```text
test result: ok. 16 passed; 0 failed   # unitários
test result: ok. 3 passed; 0 failed    # golden retrieval
test result: ok. 1 passed; 0 failed    # benchmark de redução de tokens
test result: ok. 1 passed; 0 failed    # MCP end-to-end
```

### Verificação manual do MCP

Com os serviços em execução (`make docker-up` ou `make run-embedder` +
`make run-search`), o comando abaixo faz o handshake MCP completo e
chama a tool `search_vault` diretamente, sem depender do Cline:

```bash
SESSION_ID=$(curl -sD - -o /dev/null -X POST http://localhost:8000/mcp \
  -H "Content-Type: application/json" -H "Accept: application/json, text/event-stream" \
  -d '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"teste","version":"1.0"}}}' \
  | grep -i "mcp-session-id" | awk '{print $2}' | tr -d '\r')

curl -s -X POST http://localhost:8000/mcp -H "Content-Type: application/json" -H "Accept: application/json, text/event-stream" \
  -H "mcp-session-id: $SESSION_ID" -d '{"jsonrpc":"2.0","method":"notifications/initialized"}' > /dev/null

curl -s -X POST http://localhost:8000/mcp -H "Content-Type: application/json" -H "Accept: application/json, text/event-stream" \
  -H "mcp-session-id: $SESSION_ID" \
  -d '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"search_vault","arguments":{"query":"bug de concorrência causando estoque negativo","top_k":3}}}' \
  | grep "^data:" | tail -1 | sed 's/^data: //' | python3 -m json.tool
```

Resposta esperada: um JSON com `results` contendo `TASK-001` (a nota
sobre a race condition no inventário) entre os três primeiros itens,
cada um com `note_id`, `title`, `snippet` e `score`.

### Via Docker

```bash
make docker-up
```

Saída esperada nos logs (`make docker-logs`): `Embedder ouvindo` na
porta 50051, seguido de `Search (gRPC) ouvindo` na 50052 e `MCP (tool
search_vault) ouvindo em /mcp` na 8000.

## Integração com o Cline (MCP)

Com os serviços em execução, configure no Cline um servidor MCP do tipo
**Streamable HTTP** apontando para `http://localhost:8000/mcp`. A
ferramenta disponibilizada é `search_vault(query, top_k)`, que retorna
as notas mais relevantes para uma consulta em linguagem natural, em vez
do vault inteiro.

Exemplo de prompt: *"usando a tool search_vault, encontre a task sobre
o bug de concorrência no estoque"*.

## Testes

22 testes distribuídos em quatro categorias, todos executados contra o
modelo de embeddings real (`make test`):

| Categoria | Quantidade | Cobertura |
|---|---|---|
| Unitários | 16 | Funções puras de domínio: similaridade de cosseno, parsing de notas, percentis de latência |
| Qualidade de retrieval | 3 | Consultas em linguagem natural retornam a nota correta, sem depender de palavras-chave literais |
| Benchmark de redução de contexto | 1 | Mede a redução de tokens entre concatenar o vault inteiro e retornar só os resultados relevantes |
| Integração MCP | 1 | Protocolo completo (`initialize`, `tools/list`, `tools/call`) via cliente HTTP genérico |

## Resultados

Métrica equivalente à apresentada na talk original, medida
automaticamente pelo teste
[`token_reduction_test.rs`](./search/tests/token_reduction_test.rs)
sobre o vault de exemplo (12 notas):

| Cenário | Tokens estimados | Redução |
|---|---|---|
| Vault completo concatenado | ~3.220 | — |
| Top-3 resultados (documento completo) | ~816 | 74,7% |
| Resposta da API (snippet truncado) | ~143 | 95,6% |

## Docker

| Serviço | Imagem base | Motivo | Tamanho |
|---|---|---|---|
| `search` | `scratch` (binário estático musl) | Sem dependência nativa | 8,5MB |
| `embedder` | `distroless/cc` (glibc) | onnxruntime depende de libstdc++ | 91MB |

```bash
make docker-up      # builda e sobe os dois serviços via docker compose
make docker-logs     # acompanha os logs
make docker-down     # encerra os containers
```

## Estrutura do projeto

```
proto/                        contrato .proto compartilhado (embedder.proto, search.proto)
embedder/
  src/model.rs                 carregamento do modelo (fastembed/ONNX)
  src/service.rs                implementação gRPC (spawn_blocking para trabalho CPU-bound)
  Dockerfile                     builder Debian 12 + OpenSSL vendorizado -> distroless/cc
search/
  src/index.rs                   VectorIndex: busca por cosseno paralela (Rayon)
  src/embedder_client.rs          client gRPC para o Embedder (auto-detecção de dimensão)
  src/service.rs                   implementação gRPC (Search, IndexNote, StreamMetrics)
  src/mcp.rs                        servidor MCP (tool search_vault), sobre o mesmo índice
  src/vault.rs                       parsing de notas Markdown
  src/main.rs                         boot: readiness gate, retry, gRPC + MCP no mesmo processo
  tests/
    golden_retrieval_test.rs           qualidade de retrieval, modelo real
    token_reduction_test.rs             benchmark de redução de contexto
    mcp_test.rs                          protocolo MCP, ponta a ponta
  Dockerfile                              builder + musl -> scratch
vault-fixture/tasks/           12 notas em formato de ticket de engenharia (TASK-XXX.md)
docker-compose.yml                orquestração dos 2 serviços
docs/
  design.md                          arquitetura e decisões de design
  trade-offs.md                       trade-offs técnicos e alternativas consideradas
.github/workflows/ci.yml               fmt + clippy + test (modelo real) + docker, por push
```

## Decisões técnicas

Resumo. Detalhes e alternativas consideradas em
[`docs/trade-offs.md`](./docs/trade-offs.md).

1. **Modelo de embeddings**: BGE-small (384 dimensões). O demo original
   em Go usa `embeddinggemma-300m` (768 dimensões); a escolha aqui
   prioriza tamanho de download e tempo de carregamento para a escala
   deste projeto.
2. **Busca vetorial**: implementada como busca exata paralela (Rayon),
   sem estrutura de índice aproximado (HNSW). Adequado para dezenas a
   centenas de notas; o próprio demo original, na mesma ordem de
   grandeza, já não se beneficiaria de ANN.
3. **Protocolo**: gRPC para comunicação interna entre serviços, MCP para
   integração com agentes de codificação. As duas fachadas operam sobre
   o mesmo índice.
4. **Conteúdo de exemplo**: `vault-fixture/` reutiliza o formato de
   ticket de engenharia do demo original, com nomes de empresa
   genéricos.
5. **OpenSSL**: linkado estaticamente (`vendored`) no `embedder`, para
   evitar dependência de biblioteca dinâmica na imagem de runtime
   distroless.
6. **Health check**: não implementado na imagem do `embedder` (imagem
   `distroless`, sem shell). A resiliência é implementada via retry no
   boot do `search`.
7. **Tool-calling em teste manual**: modelos locais menores (testado com
   `gpt-oss-20b` via Kronk) mostraram confiabilidade inferior a modelos
   como Claude na orquestração de múltiplas tools simultâneas no Cline.
   A integração MCP em si foi validada de forma isolada e funciona
   corretamente; a limitação está na seleção de tool pelo modelo
   orquestrador, não neste projeto.

## Licença

[MIT](./LICENSE)
