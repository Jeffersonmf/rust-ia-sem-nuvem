# 🧠 IA sem Nuvem, em Rust

![Rust](https://img.shields.io/badge/rust-1.97%2B-orange.svg?logo=rust)
![Tests](https://img.shields.io/badge/tests-22%20passing-brightgreen.svg)
![Clippy](https://img.shields.io/badge/clippy-0%20warnings-brightgreen.svg)
![Docker](https://img.shields.io/badge/docker-2%20services-blue.svg?logo=docker)
![MCP](https://img.shields.io/badge/MCP-Cline%20compatible-9cf.svg)
![License](https://img.shields.io/badge/license-MIT-lightgrey.svg)

**por [Jefferson Marchetti](mailto:jeffersonm.ferreira@gmail.com)**

Busca semântica local — sem nenhuma chamada de rede pra fora da própria
máquina, sem GPU de nuvem, sem API paga — sobre um vault de notas
(estilo Obsidian), em dois microsserviços Rust que conversam por gRPC e
expõem uma tool MCP pro Cline usar durante uma sessão de código.

> Em junho de 2026 apresentei **"IA sem Nuvem, em Golang"** na comunidade
> GolangSP: como montar um servidor MCP com busca semântica local usando
> [Kronk](https://github.com/ardanlabs/kronk), comparando ao vivo um modo
> "ingênuo" (concatena o vault inteiro) contra um modo "inteligente"
> (busca vetorial, retorna só o relevante) — **~47 mil tokens contra ~4
> mil**, mesma qualidade de resposta. Este projeto é a mesma tese, escrita
> do zero como um sistema de produção em Rust: dois microsserviços gRPC,
> alocação de memória consciente, alto throughput, e a mesma prova ao
> vivo, agora com números melhores.

## Índice

- [Para quem está avaliando](#para-quem-está-avaliando)
- [O que este projeto demonstra](#o-que-este-projeto-demonstra)
- [A prova: redução de tokens](#a-prova-redução-de-tokens)
- [Arquitetura](#arquitetura)
- [Uso](#uso)
- [Usando com o Cline](#usando-com-o-cline)
- [Testes](#testes)
- [Docker](#docker)
- [Estrutura do projeto](#estrutura-do-projeto)
- [Trade-offs e decisões](#trade-offs-e-decisões)
- [Contato](#contato)

## Para quem está avaliando

Quatro comandos, do zero. O segundo já baixa (ou reaproveita, se já
rodou antes) o modelo real de embeddings e roda os 22 testes contra ele
— sem mock nenhum:

```bash
git clone <este-repositório> && cd rust-ia-sem-nuvem
make check       # fmt + clippy -D warnings + 22 testes (modelo real, sem mocks)
make docker-up    # sobe os 2 serviços via docker compose
curl -X POST http://localhost:8000/mcp -H "Content-Type: application/json" \
  -H "Accept: application/json, text/event-stream" \
  -d '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"curl","version":"1.0"}}}'
```

A primeira execução de `make check`/`make docker-up` baixa ~130MB do
modelo de embeddings (Hugging Face) — depois disso fica em cache local
(`embedder/.fastembed_cache/`, gitignored) e as próximas execuções não
tocam a rede.

Pré-requisitos: Rust 1.97+, `protoc` (`brew install protobuf` /
`apt install protobuf-compiler`), e Docker/OrbStack para a parte de
container.

## O que este projeto demonstra

- **gRPC de verdade, não de fachada**: contrato `.proto` compartilhado
  (`proto/`), dois serviços que se comunicam por ele
  (`search` → `embedder`), streaming server-side (`StreamMetrics`).
- **Microsserviços com motivo, não por moda**: `embedder` (CPU-bound,
  boot caro) e `search` (leve, stateful só na RAM) têm perfis de recurso
  diferentes — ver [`docs/design.md`](./docs/design.md).
- **Alocação de memória consciente**: inferência ONNX roda em
  `spawn_blocking` (não trava o runtime async), batching explícito na
  indexação vs. chamada unitária na busca (throughput vs. latência,
  deliberado — ver a mesma seção).
- **Alto throughput com Rayon**: busca por similaridade de cosseno
  paralelizada sobre todo o índice, escala com o número de núcleos.
- **MCP de verdade, testado**: mesmo protocolo que o Cline fala,
  validado por handshake real (`initialize` → `tools/list` →
  `tools/call`) num teste de integração automatizado.
- **Correção provada, não alegada**: golden test de qualidade de
  retrieval e benchmark de redução de tokens, ambos contra o modelo real.
- **Leitura crítica de decisões anteriores**: o modelo de embedding, o
  índice (exato vs. ANN) e o protocolo (gRPC vs. MCP) foram escolhidos e
  documentados com o trade-off explícito contra o que o demo original em
  Go fez — ver [`docs/trade-offs.md`](./docs/trade-offs.md).

## A prova: redução de tokens

Mesma métrica central do talk original, medida automaticamente em
[`search/tests/token_reduction_test.rs`](./search/tests/token_reduction_test.rs)
contra o vault de fixture (12 notas, formato ticket de engenharia):

```
vault inteiro concatenado:      ~3220 tokens (12 notas)
top-3 selecionado (docs inteiros): ~816 tokens   → 74.7% de redução
payload real da API (snippets):    ~143 tokens   → 95.6% de redução
```

A mesma ideia do slide final da talk: **contexto certo > contexto
completo** — e aqui virou um teste automatizado, não só um slide.

## Arquitetura

```mermaid
flowchart TD
    User(["👤 Desenvolvedor\n(VS Code)"])
    Cline["🤖 Cline"]
    Search["🔎 search\ngRPC :50052 · MCP :8000/mcp\níndice vetorial em memória"]
    Embedder["🧠 embedder\ngRPC :50051\nfastembed / ONNX local"]
    Vault["📁 vault-fixture/tasks\nnotas Markdown"]

    User -->|"corrija o bug de estoque"| Cline
    Cline -->|"MCP: search_vault(query)"| Search
    Search -->|"gRPC: Embed/EmbedBatch"| Embedder
    Search -->|"boot: indexa"| Vault

    style Search fill:#51cf66,color:#fff
    style Embedder fill:#339af0,color:#fff
```

Ver [`docs/design.md`](./docs/design.md) para o fluxo completo (batch vs.
unitário, readiness gate, retry no boot) e o porquê de cada escolha.

## Uso

```bash
make run-embedder    # sobe o Embedder (porta 50051)
make run-search       # sobe o Search, indexando vault-fixture/tasks (50052 gRPC / 8000 MCP)
```

Ou via Docker (ver [Docker](#docker) abaixo):

```bash
make docker-up
```

## Usando com o Cline

Com os dois serviços de pé (localmente ou via `make docker-up`),
configure o Cline (extensão VS Code) para falar com o MCP deste projeto:

1. Abra as configurações de MCP servers do Cline.
2. Adicione um servidor do tipo **Streamable HTTP** apontando para
   `http://localhost:8000/mcp`.
3. Peça pro Cline algo que exija contexto do vault — ex.: *"usando a tool
   search_vault, encontre a task sobre o bug de concorrência no
   estoque"*. O Cline chama `search_vault`, recebe só as notas
   relevantes (não o vault inteiro), e responde com o contexto certo.

Mesmo fluxo do talk original — troque só o backend por este, em Rust.

## Testes

22 testes em quatro camadas, todos contra o modelo de embeddings real
(nenhum mock de ML) — `make test`:

```mermaid
flowchart TB
    subgraph U["16 unitários"]
        U1["cosseno: idêntico=1, ortogonal=0, oposto=-1, nunca panica"]
        U2["vault: parsing de título, recursão, ordem determinística"]
        U3["métricas: percentis via hdrhistogram batem com o esperado"]
    end
    subgraph G["3 golden retrieval"]
        G1["query em linguagem natural encontra a nota certa (sem keywords literais)"]
    end
    subgraph T["1 benchmark de tokens"]
        T1["vault inteiro vs. top-k selecionado — replica a métrica do talk"]
    end
    subgraph M["1 MCP end-to-end"]
        M1["initialize → tools/list → tools/call, client HTTP genérico"]
    end
```

## Docker

Duas estratégias diferentes, cada uma justificada pela dependência real
de cada serviço (ver [`docs/trade-offs.md`](./docs/trade-offs.md)):

| Serviço | Base | Motivo | Tamanho |
|---|---|---|---|
| `search` | `scratch` (musl estático) | Sem dependência nativa | **8.5MB** |
| `embedder` | `distroless/cc` (glibc) | onnxruntime precisa de libstdc++ | **91MB** |

```bash
make docker-up      # 🐳 builda e sobe os dois via docker compose
make docker-logs      # 🐳 segue os logs
make docker-down       # 🐳 derruba
```

## Estrutura do projeto

```
proto/                  # contrato .proto compartilhado (embedder.proto, search.proto)
embedder/
  src/model.rs             # carrega o modelo (fastembed/ONNX)
  src/service.rs             # implementação gRPC (spawn_blocking pro trabalho CPU-bound)
  Dockerfile                  # builder Debian 12 + OpenSSL vendorizado -> distroless/cc
search/
  src/index.rs                 # VectorIndex: busca por cosseno paralela (Rayon)
  src/embedder_client.rs         # client gRPC pro Embedder (auto-detecção de dimensão)
  src/service.rs                  # implementação gRPC (Search, IndexNote, StreamMetrics)
  src/mcp.rs                       # fachada MCP (tool search_vault), mesmo índice
  src/vault.rs                      # parsing de notas Markdown
  src/main.rs                        # boot: readiness gate, retry, sobe gRPC + MCP juntos
  tests/
    golden_retrieval_test.rs           # qualidade de retrieval, modelo real
    token_reduction_test.rs             # a métrica central do talk
    mcp_test.rs                          # protocolo MCP real, ponta a ponta
  Dockerfile                              # builder + musl -> scratch
vault-fixture/tasks/       # 12 notas formato ticket de engenharia (TASK-XXX.md)
docker-compose.yml            # orquestra os 2 serviços
docs/
  design.md                      # arquitetura e o porquê de cada decisão
  trade-offs.md                    # toda suposição, com a alternativa considerada
.github/workflows/ci.yml            # fmt + clippy + test (modelo real) + docker, por push
```

## Trade-offs e decisões

Resumo — detalhes completos em [`docs/trade-offs.md`](./docs/trade-offs.md):

1. **BGE-small (384 dim)**, não `embeddinggemma-300m` (768 dim, do demo original) — footprint vs. robustez, documentado.
2. **Busca exata paralela (Rayon)**, não HNSW/DuckDB — o próprio demo original, na mesma escala de vault, já mostrava que ANN seria over-engineering aqui.
3. **gRPC interno + MCP na borda** — protocolo certo pra cada audiência, não um substituindo o outro.
4. **Vault de fixture reaproveita o formato e a narrativa fictícia (XYZ Company/Consultoria Terceirizada) do demo original** — conteúdo de cada task escrito de novo, premissa e formato mantidos de propósito.
5. **OpenSSL vendorizado no `embedder`** — evita depender de `libssl.so` numa imagem `distroless` sem gerenciador de pacotes.
6. **Sem healthcheck Docker no `embedder`** — imagem sem shell; resiliência via retry no boot do `search`, não um `HEALTHCHECK` fingido.

## Licença

[MIT](./LICENSE)

## Contato

**Jefferson Marchetti** — [jeffersonm.ferreira@gmail.com](mailto:jeffersonm.ferreira@gmail.com)

Dúvidas sobre qualquer decisão deste projeto estão documentadas em
[`docs/design.md`](./docs/design.md) e [`docs/trade-offs.md`](./docs/trade-offs.md) —
e o que não estiver, é só perguntar.
