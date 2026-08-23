# Design

## Overview

```
┌────────────┐   gRPC   ┌────────────┐   gRPC     ┌──────────────┐
│   Cline /   │ ───────▶ │            │ ─────────▶ │              │
│ MCP agent   │   MCP    │   Search   │  Embed/    │   Embedder   │
│             │ ───────▶ │  (:50052   │  EmbedBatch│  (:50051)    │
└────────────┘   :8000   │   :8000)   │            │  fastembed/  │
                          │  in-memory │            │  local ONNX  │
                          │  index     │            └──────────────┘
                          └────────────┘
```

Two binaries, one Cargo workspace, one shared contract (`proto/`).
`embedder` knows nothing about the vault, the index, or MCP: it only
turns text into vectors. `search` knows nothing about ONNX/fastembed: it
only calls `Embedder` via `EmbedderHandle` and performs the similarity
math.

## Why two services, not a single binary

Separating `embedder` from `search` is not just "because
microservices". The motivation is concrete: `embedder` is CPU-bound and
has a high fixed boot cost (loading the ONNX model), while `search` is
lightweight and stateless with respect to that cost. In production,
`embedder` would scale via CPU-optimized replicas (possibly with GPU),
and `search` would scale via memory-optimized replicas (the index lives
in RAM): two different resource profiles, two different deployment
cycles (swapping the embedding model should not require redeploying the
search index).

## Why gRPC internally and MCP at the edge

See `docs/trade-offs.md` for the full decision. Summary: gRPC is for
service-to-service communication (typed contract via `.proto`, no
ambiguity); MCP is for an AI agent to discover and invoke capabilities
dynamically. `search` exposes both facades over the same
`VectorIndex`/`EmbedderHandle` (`src/service.rs` for gRPC, `src/mcp.rs`
for MCP): there is no duplicate index and no duplicated logic.

## Indexing (batch) vs. search (single): throughput vs. latency

```rust
// boot: embed the whole vault in one call, throughput matters
let vectors = embedder.embed_many(contents).await?;

// per query: embed one piece of text, latency matters
let query_vector = self.embedder.embed_one(req.query).await?;
```

`EmbedBatch` (gRPC) and `fastembed`'s internal batching exist precisely
for this: indexing N notes at once is more efficient than N sequential
calls (less network/serialization overhead, and the model processes a
batch more efficiently than text one at a time). Searching is the
reverse path: one query at a time, where cutting first-response latency
matters more than optimizing for batch throughput.

## Parallelism in the index (Rayon)

`VectorIndex::search` (`src/index.rs`) computes cosine similarity
against all indexed notes in parallel via `par_iter()`, then sorts and
truncates to `top_k`. Correct and simple: exact search, no
approximation, over a personal- or team-scale vault (tens to a few
thousand notes). See `docs/trade-offs.md` on why this is a deliberate
choice, not the absence of HNSW.

## Boot: readiness gate and dimension auto-detection

Patterns deliberately copied from the original Go demo
(`kronk-tech-demo-golangsp/mcp_vault/cmd/smart/main.go`):

1. **Dimension auto-detection** (`EmbedderHandle::probe_dimensions`):
   embeds a probe text at boot to discover the model's vector
   dimension, instead of hardcoding `384`. Swapping the Embedder's
   model does not require changing a line of `Search`.
2. **Readiness gate**: all vault indexing happens **before** binding
   the gRPC/MCP ports (`main.rs`, `index_vault` runs before
   `Server::builder()...serve(...)`). No request is accepted against a
   partially populated index.
3. **Boot retry** (`wait_for_embedder`): unlike the original demo
   (where both processes always started on the same machine, in the
   same order, manually), `search` here tolerates the `Embedder` not
   being ready yet. Relevant under `docker compose up`, where there is
   no guarantee of readiness order between containers, only of start
   order.

## Observability: `StreamMetrics` and hdrhistogram

See `src/metrics.rs`. Atomic counters and a latency histogram
(`hdrhistogram`, not a `Vec` of samples) exposed both by a dedicated
server-streaming RPC (`StreamMetrics`, pushing a snapshot on each
interval) and, implicitly, available for traditional scraping if a
Prometheus exporter were added later. The choice of `hdrhistogram`
already leaves that path open without rework.

## Tests: four layers, no model mock

See `search/tests/`. All integration tests bring up the real `Embedder`
(real ONNX model, loaded once per test binary via `OnceLock` plus a
dedicated thread; see the comment in `tests/support/mod.rs`), never a
double/mock of the embedding model. The four layers:

1. **Unit** (`src/*.rs`): pure domain logic (cosine similarity, vault
   parsing, metric percentiles).
2. **Golden retrieval** (`golden_retrieval_test.rs`): natural-language
   queries, with no literal words from the title, find the correct
   note.
3. **Token-reduction benchmark** (`token_reduction_test.rs`): replicates
   the central metric from the original talk.
4. **MCP end-to-end** (`mcp_test.rs`): a generic HTTP client (`reqwest`,
   not the server-side `rmcp` library) speaks the real protocol
   (`initialize`, `tools/list`, `tools/call`).

## Packaging: two Dockerfiles, two strategies

`search/Dockerfile` follows the same pattern as the other two projects
in this portfolio (static musl for `scratch`, ~8.5MB). `embedder/Dockerfile`
cannot follow the same pattern. Real technical reason, not preference,
documented in `docs/trade-offs.md`.
