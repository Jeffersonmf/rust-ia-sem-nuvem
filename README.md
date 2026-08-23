# 🧠 Cloud-Free AI, in Rust

![Rust](https://img.shields.io/badge/rust-1.97%2B-orange.svg?logo=rust)
![Tests](https://img.shields.io/badge/tests-22%20passing-brightgreen.svg)
![Clippy](https://img.shields.io/badge/clippy-0%20warnings-brightgreen.svg)
![Docker](https://img.shields.io/badge/docker-2%20services-blue.svg?logo=docker)
![MCP](https://img.shields.io/badge/MCP-Cline%20compatible-9cf.svg)
![License](https://img.shields.io/badge/license-MIT-lightgrey.svg)

**Author:** [Jefferson Marchetti](mailto:jeffersonm.ferreira@gmail.com)
**Original talk:** ["IA sem Nuvem em Golang", GolangSP (YouTube)](https://www.youtube.com/watch?v=hKJ-kUwpsgw)

## Overview

Local semantic search system over a Markdown notes base, with no
dependency on cloud AI services. The solution is composed of two Rust
microservices that communicate over gRPC and expose an MCP (Model
Context Protocol) tool for use with coding agents such as Cline.

This project is the Rust reimplementation of the architecture presented
in the talk ["IA sem Nuvem em Golang"](https://www.youtube.com/watch?v=hKJ-kUwpsgw)
("Cloud-Free AI in Golang", GolangSP community, June 2026). The talk
demonstrated, using the [Kronk](https://github.com/ardanlabs/kronk)
framework in Go, the difference between an MCP server that returns the
entire content of a knowledge base and one that returns only the
relevant excerpts for a query: approximately 47,000 tokens versus 4,000,
with the same response quality. This project reproduces the same
architecture as a Rust system, with a focus on inter-service
communication over gRPC, controlled memory allocation, and high
throughput.

## Features

- Local embedding generation via ONNX (`fastembed`), with no external API calls.
- In-memory vector index, with cosine-similarity search parallelized (Rayon).
- Inter-service communication over gRPC, with a contract defined in Protocol Buffers.
- Streaming RPC for latency and throughput metrics (percentiles via `hdrhistogram`).
- Integration with coding agents via MCP, with tested support for Cline.
- Automated test suite run against the real embedding model, no mocks.
- Per-service Docker images, with multi-stage builds.

## Architecture

```mermaid
flowchart TD
    User(["Developer\n(VS Code)"])
    Cline["Cline"]
    Search["search\ngRPC :50052 · MCP :8000/mcp\nin-memory vector index"]
    Embedder["embedder\ngRPC :50051\nfastembed / local ONNX"]
    Vault["vault-fixture/tasks\nMarkdown notes"]

    User -->|"coding task"| Cline
    Cline -->|"MCP: search_vault(query)"| Search
    Search -->|"gRPC: Embed / EmbedBatch"| Embedder
    Search -->|"boot: indexing"| Vault

    style Search fill:#51cf66,color:#fff
    style Embedder fill:#339af0,color:#fff
```

| Service | Responsibility | Ports |
|---|---|---|
| `embedder` | Embedding generation via local ONNX model | gRPC 50051 |
| `search` | Indexing, vector search, gRPC API, and MCP server | gRPC 50052, MCP 8000 |

Detailed architecture documentation in [`docs/design.md`](./docs/design.md).

## Requirements

- Rust 1.97+
- `protoc` (Protocol Buffers compiler): `brew install protobuf` or `apt install protobuf-compiler`
- Docker (optional, for container execution)

## Running

### Locally

```bash
make run-embedder    # starts the Embedder (port 50051)
make run-search       # starts Search, indexing vault-fixture/tasks (50052 gRPC / 8000 MCP)
```

### Via Docker

```bash
make docker-up
```

On first run, the embedding model (~130MB) is downloaded from Hugging
Face and stored in a local cache (`embedder/.fastembed_cache/`,
gitignored). Subsequent runs require no network access.

## Verification

### Automated suite

```bash
git clone <this-repository> && cd rust-ia-sem-nuvem
make check
```

`make check` runs `cargo fmt --check`, `cargo clippy -D warnings`, and
the 22 tests, all against the real embedding model (no mocks), including
the retrieval golden test, the token-reduction benchmark, and the
MCP end-to-end test. Expected output:

```text
test result: ok. 16 passed; 0 failed   # unit
test result: ok. 3 passed; 0 failed    # golden retrieval
test result: ok. 1 passed; 0 failed    # token-reduction benchmark
test result: ok. 1 passed; 0 failed    # MCP end-to-end
```

### Manual MCP verification

With the services running (`make docker-up` or `make run-embedder` +
`make run-search`), the command below performs the full MCP handshake
and calls the `search_vault` tool directly, without depending on Cline:

```bash
SESSION_ID=$(curl -sD - -o /dev/null -X POST http://localhost:8000/mcp \
  -H "Content-Type: application/json" -H "Accept: application/json, text/event-stream" \
  -d '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"test","version":"1.0"}}}' \
  | grep -i "mcp-session-id" | awk '{print $2}' | tr -d '\r')

curl -s -X POST http://localhost:8000/mcp -H "Content-Type: application/json" -H "Accept: application/json, text/event-stream" \
  -H "mcp-session-id: $SESSION_ID" -d '{"jsonrpc":"2.0","method":"notifications/initialized"}' > /dev/null

curl -s -X POST http://localhost:8000/mcp -H "Content-Type: application/json" -H "Accept: application/json, text/event-stream" \
  -H "mcp-session-id: $SESSION_ID" \
  -d '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"search_vault","arguments":{"query":"bug de concorrência causando estoque negativo","top_k":3}}}' \
  | grep "^data:" | tail -1 | sed 's/^data: //' | python3 -m json.tool
```

The query above is in Portuguese because the example vault content
(`vault-fixture/tasks/`) is written in Portuguese; see
[Project structure](#project-structure). Expected response: a JSON
payload with `results` containing `TASK-001` (the note about the
inventory race condition) among the top three items, each with
`note_id`, `title`, `snippet`, and `score`.

### Via Docker

```bash
make docker-up
```

Expected output in the logs (`make docker-logs`): `Embedder ouvindo` on
port 50051, followed by `Search (gRPC) ouvindo` on 50052 and `MCP (tool
search_vault) ouvindo em /mcp` on 8000.

## Integration with Cline (MCP)

With the services running, configure an MCP server in Cline of type
**Streamable HTTP** pointing to `http://localhost:8000/mcp`. The tool
exposed is `search_vault(query, top_k)`, which returns the notes most
relevant to a natural-language query, instead of the entire vault.

Example prompt (in Portuguese, to match the example vault content):
*"usando a tool search_vault, encontre a task sobre o bug de
concorrência no estoque"*.

## Tests

22 tests across four categories, all run against the real embedding
model (`make test`):

| Category | Count | Coverage |
|---|---|---|
| Unit | 16 | Pure domain functions: cosine similarity, note parsing, latency percentiles |
| Retrieval quality | 3 | Natural-language queries return the correct note, without relying on literal keywords |
| Context-reduction benchmark | 1 | Measures the token reduction between concatenating the whole vault and returning only the relevant results |
| MCP integration | 1 | Full protocol (`initialize`, `tools/list`, `tools/call`) via a generic HTTP client |

## Results

Metric equivalent to the one presented in the original talk, measured
automatically by the test
[`token_reduction_test.rs`](./search/tests/token_reduction_test.rs)
over the example vault (12 notes):

| Scenario | Estimated tokens | Reduction |
|---|---|---|
| Whole vault concatenated | ~3,220 | — |
| Top-3 results (full document) | ~816 | 74.7% |
| API response (truncated snippet) | ~143 | 95.6% |

## Docker

| Service | Base image | Reason | Size |
|---|---|---|---|
| `search` | `scratch` (static musl binary) | No native dependency | 8.5MB |
| `embedder` | `distroless/cc` (glibc) | onnxruntime depends on libstdc++ | 91MB |

```bash
make docker-up      # builds and starts both services via docker compose
make docker-logs     # follows the logs
make docker-down     # stops the containers
```

## Project structure

```
proto/                        shared .proto contract (embedder.proto, search.proto)
embedder/
  src/model.rs                 model loading (fastembed/ONNX)
  src/service.rs                 gRPC implementation (spawn_blocking for CPU-bound work)
  Dockerfile                      Debian 12 builder + vendored OpenSSL -> distroless/cc
search/
  src/index.rs                     VectorIndex: parallel cosine search (Rayon)
  src/embedder_client.rs             gRPC client for the Embedder (dimension auto-detection)
  src/service.rs                       gRPC implementation (Search, IndexNote, StreamMetrics)
  src/mcp.rs                             MCP server (search_vault tool), over the same index
  src/vault.rs                             Markdown note parsing
  src/main.rs                               boot: readiness gate, retry, gRPC + MCP in one process
  tests/
    golden_retrieval_test.rs                 retrieval quality, real model
    token_reduction_test.rs                    context-reduction benchmark
    mcp_test.rs                                  MCP protocol, end to end
  Dockerfile                                      builder + musl -> scratch
vault-fixture/tasks/           12 notes in engineering-ticket format (TASK-XXX.md, in Portuguese)
docker-compose.yml                orchestration for both services
docs/
  design.md                          architecture and design decisions
  trade-offs.md                        technical trade-offs and alternatives considered
.github/workflows/ci.yml               fmt + clippy + test (real model) + docker, on every push
```

## Technical decisions

Summary. Full details and alternatives considered in
[`docs/trade-offs.md`](./docs/trade-offs.md).

1. **Embedding model**: BGE-small (384 dimensions). The original Go
   demo uses `embeddinggemma-300m` (768 dimensions); the choice here
   prioritizes download size and load time for the scale of this
   project.
2. **Vector search**: implemented as parallel exact search (Rayon),
   with no approximate index structure (HNSW). Adequate for tens to
   hundreds of notes; the original demo, at the same order of
   magnitude, would not benefit from ANN either.
3. **Protocol**: gRPC for internal inter-service communication, MCP for
   integration with coding agents. Both facades operate over the same
   index.
4. **Example content**: `vault-fixture/` reuses the engineering-ticket
   format from the original demo, with generic company names, written
   in Portuguese.
5. **OpenSSL**: statically linked (`vendored`) in `embedder`, to avoid
   a dynamic library dependency in the distroless runtime image.
6. **Health check**: not implemented in the `embedder` image
   (`distroless`, no shell). Resilience is implemented via retry on
   `search` boot instead.
7. **Tool-calling in manual testing**: smaller local models (tested
   with `gpt-oss-20b` via Kronk) showed lower reliability than models
   such as Claude when orchestrating multiple simultaneous tools in
   Cline. The MCP integration itself was validated in isolation and
   works correctly; the limitation lies in tool selection by the
   orchestrating model, not in this project.

## License

[MIT](./LICENSE)
