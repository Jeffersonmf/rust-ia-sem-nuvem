# Design

## Visão geral

```
┌────────────┐   gRPC   ┌────────────┐   gRPC     ┌──────────────┐
│   Cline /   │ ───────▶ │            │ ─────────▶ │              │
│ agente MCP  │   MCP    │   Search   │  Embed/    │   Embedder   │
│             │ ───────▶ │  (:50052   │  EmbedBatch│  (:50051)    │
└────────────┘   :8000   │   :8000)   │            │  fastembed/  │
                          │  índice em │            │  ONNX local  │
                          │  memória   │            └──────────────┘
                          └────────────┘
```

Dois binários, um workspace Cargo, um contrato (`proto/`) compartilhado.
`embedder` não sabe nada sobre vault, índice ou MCP — só transforma texto
em vetor. `search` não sabe nada sobre ONNX/fastembed — só chama
`Embedder` via `EmbedderHandle` e faz a matemática de similaridade.

## Por que dois serviços, não um binário só

Separar `embedder` de `search` não é só "porque microsserviços" — a
motivação é concreta: `embedder` é CPU-bound e tem um custo de boot fixo
alto (carregar o modelo ONNX), enquanto `search` é leve e stateless em
relação a isso. Em produção, `embedder` escalaria por réplicas
CPU-otimizadas (talvez com GPU), e `search` escalaria por réplicas de
memória (o índice vive em RAM) — dois perfis de recurso diferentes, dois
ciclos de deploy diferentes (trocar de modelo de embedding não deveria
exigir redeploy do índice de busca).

## Por que gRPC internamente e MCP na borda

Ver `docs/trade-offs.md` para a decisão completa. Resumo: gRPC é para
comunicação serviço-a-serviço (contrato tipado via `.proto`, sem
ambiguidade); MCP é para um *agente de IA* descobrir e invocar
capacidades dinamicamente. `search` expõe as duas fachadas sobre o
**mesmo** `VectorIndex`/`EmbedderHandle` (`src/service.rs` para gRPC,
`src/mcp.rs` para MCP) — não há dois índices, não há lógica duplicada.

## Indexação (lote) vs busca (unitária): throughput vs latência

```rust
// boot: embeda o vault inteiro numa chamada — throughput importa
let vectors = embedder.embed_many(contents).await?;

// por query: embeda um texto — latência importa
let query_vector = self.embedder.embed_one(req.query).await?;
```

`EmbedBatch` (gRPC) e o batching interno do `fastembed` existem
justamente para isso: indexar N notas de uma vez é mais eficiente que N
chamadas sequenciais (menos overhead de rede/serialização, e o modelo
processa em lote de forma mais eficiente que texto a texto). Buscar é o
caminho inverso — uma query por vez, onde cortar latência da primeira
resposta importa mais que otimizar por lote.

## Paralelismo no índice (Rayon)

`VectorIndex::search` (`src/index.rs`) calcula similaridade de cosseno
contra **todas** as notas indexadas em paralelo via `par_iter()`, depois
ordena e corta pro `top_k`. Correto e simples: busca exata, sem
aproximação, sobre um vault de escala pessoal/de equipe (dezenas a
poucos milhares de notas) — ver `docs/trade-offs.md` sobre por que isso
é uma escolha deliberada, não ausência de HNSW.

## Boot: readiness gate + auto-detecção de dimensão

Padrões copiados de propósito do demo original em Go
(`kronk-tech-demo-golangsp/mcp_vault/cmd/smart/main.go`):

1. **Auto-detecção de dimensão** (`EmbedderHandle::probe_dimensions`):
   embeda um texto de sonda no boot pra descobrir a dimensão do vetor do
   modelo, em vez de fixar `384` em código. Trocar o modelo do Embedder
   não exige mudar uma linha do `Search`.
2. **Readiness gate**: toda a indexação do vault acontece **antes** do
   bind das portas gRPC/MCP (`main.rs`, `index_vault` roda antes de
   `Server::builder()...serve(...)`). Nenhuma requisição é aceita contra
   um índice parcialmente populado.
3. **Retry no boot** (`wait_for_embedder`): diferente do demo original
   (onde os dois processos sempre subiam na mesma máquina, na mesma
   ordem, manualmente), aqui `search` tolera o `Embedder` ainda não
   estar pronto — relevante em `docker compose up`, onde não há garantia
   de ordem de prontidão entre containers, só de ordem de start.

## Observabilidade: `StreamMetrics` + hdrhistogram

Ver `src/metrics.rs`. Contadores atômicos + histograma de latência
(`hdrhistogram`, não um `Vec` de amostras) expostos tanto por uma RPC
server-streaming dedicada (`StreamMetrics`, empurra um snapshot a cada
intervalo) quanto, implicitamente, disponíveis para scraping tradicional
se um exportador Prometheus fosse adicionado depois — a escolha de
`hdrhistogram` já deixa esse caminho aberto sem retrabalho.

## Testes: quatro camadas, sem mock do modelo

Ver `search/tests/`. Todos os testes de integração sobem o `Embedder`
**real** (modelo ONNX real, carregado uma vez por binário de teste via
`OnceLock` + thread dedicada — ver comentário em `tests/support/mod.rs`)
— nunca um double/mock do modelo de embeddings. As quatro camadas:

1. **Unitário** (`src/*.rs`) — domínio puro: cosseno, parsing de vault,
   percentis de métricas.
2. **Golden retrieval** (`golden_retrieval_test.rs`) — queries em
   linguagem natural, sem palavras literais do título, encontram a nota
   certa.
3. **Benchmark de redução de tokens** (`token_reduction_test.rs`) —
   replica a métrica central do talk original.
4. **MCP end-to-end** (`mcp_test.rs`) — um client HTTP genérico
   (`reqwest`, não a lib `rmcp` do lado servidor) fala o protocolo real:
   `initialize` → `tools/list` → `tools/call`.

## Empacotamento: dois Dockerfiles, duas estratégias

`search/Dockerfile` segue o padrão dos outros dois projetos deste
portfólio (musl estático → `scratch`, ~8.5MB). `embedder/Dockerfile` **não
pode** seguir o mesmo padrão — motivo técnico real, não preferência,
documentado em `docs/trade-offs.md`.
