# Trade-offs and assumptions

## 1. BGE-small-en-v1.5 (384 dim), not `embeddinggemma-300m` (768 dim, used in the original demo)

The Go demo (`kronk-tech-demo-golangsp`) uses
`embeddinggemma-300m-qat-q8_0` via Kronk. Here I use **BGE-small** via
`fastembed-rs`: ~5x smaller on disk (~130MB vs. larger models), loads in
~100ms (measured, with a warm cache), and has competitive retrieval
quality at this project's scale (a vault of tens to hundreds of notes,
validated by the golden test, which consistently surfaces the correct
notes). For a much larger vault, or a more specialized domain where
fine semantic nuance matters more, `embeddinggemma` would be the right
choice: it is a footprint-for-robustness trade-off, not a technical
limitation of the design (`EmbedderHandle` on the `search` side neither
knows nor cares which model `Embedder` uses; dimension auto-detection
exists precisely for this).

## 2. Parallel exact search (Rayon), not HNSW/DuckDB

The original demo uses DuckDB and the VSS extension (HNSW). Here, search
is exact cosine similarity over all notes, parallelized with Rayon. This
is **not** unfamiliarity with the technique: it is a decision informed
by evidence from the original demo itself. The reference vault
(`obsidian_vault/tasks`, 26 notes) is already the same order of
magnitude as this project (vault-fixture, 12 notes), and at this scale
ANN is over-engineering: exact search over a few hundred to a few
thousand 384-dimensional vectors runs in fractions of a millisecond
with simple data parallelism, without the maintenance cost of an
approximate index (rebuilds, parameter tuning, the possibility of not
finding the true nearest neighbor). HNSW would start to pay off in the
hundreds-of-thousands-of-notes range; that is not the case for an
engineering backlog or personal-notes vault.

## 3. Internal gRPC plus MCP at the edge, not MCP-only or gRPC-only

It is easy to imagine the two simpler alternatives (MCP everywhere, or
gRPC everywhere), and both would be wrong for different audiences:

- **MCP only**: MCP is optimized for an agent's tool-calling pattern
  (JSON schema, one call at a time, HTTP session). Using it for
  `search` to call `embedder` hundreds of times per second, in batch,
  would mean paying the overhead of a protocol designed for a different
  use case.
- **gRPC only**: Cline (and other agents: Claude Code, Cursor) does not
  speak gRPC, it speaks MCP. Without the MCP facade, there would be no
  way to reproduce the original talk's central demonstration ("watch
  Cline use the vault via a tool call").

That is why both facades coexist over the same domain
(`VectorIndex`/`EmbedderHandle`) instead of one being a reimplementation
of the other. See `src/service.rs` (gRPC) and `src/mcp.rs` (MCP), both
thin, with no business logic of their own.

## 4. The fixture vault reuses the "XYZ Company / Consultoria Terceirizada" narrative from the original demo

`vault-fixture/tasks/` uses the same engineering-ticket format
(Status/Context/Acceptance Criteria/Technical Specification) and the
same fictional story (fictional company XYZ Company, fictional
consultancy Consultoria Terceirizada) as the vault in the original Go
demo, created by me for that talk and therefore free to reuse. Each
individual task's content was written from scratch (not a literal copy
of the original vault), but the premise and format are deliberately the
same: it produces a realistic vault, with a clear "signal" (TASK-001,
the race condition) amid "noise" of generic technical debt. That is
exactly the structure that makes the retrieval golden test (and the
token-reduction benchmark) mean something. The vault content itself is
in Portuguese, matching the original demo's language.

## 5. `Search` (RPC) returns a truncated snippet; the token benchmark uses the full document

The `snippet` field in `SearchResult` (gRPC/MCP) is truncated to ~160
characters: enough for a client to decide whether a result is relevant
without paying the context cost of the entire document. The
`token_reduction_test.rs` test measures the reduction using the
**entire** content of the selected notes (not the snippets) against the
whole vault, using the same methodology as the original demo (which
returns full documents, not snippets), so the numbers are comparable.
The API's real response is even cheaper than that comparison, reported
separately in the test as a bonus, not as the main claim.

## 6. Vendored OpenSSL in `embedder` (not in `search`)

`fastembed`/`hf-hub` (via `ureq`) use `native-tls`, which on Linux falls
back to the system's OpenSSL, requiring `pkg-config`+`libssl-dev` at
build time and a `libssl.so` at runtime. Since the `embedder` runtime
image is `distroless` (no package manager, no extra dynamic library
beyond the minimum), the solution is to link OpenSSL **statically**:
`openssl = { version = "0.10", features = ["vendored"] }` in
`embedder`'s `Cargo.toml`, compiled from source in the builder (requires
`build-essential`+`perl`, added only to the builder, not the runtime).
`search` has no such dependency (confirmed: `cargo tree --edges=normal`
shows no `openssl`/`native-tls` in the production dependency tree),
which is why it stays on the simpler `scratch`/musl pattern shared with
the other projects in this portfolio.

## 7. `embedder`'s builder pinned to Debian 12 (bookworm), not "latest"

`rust:1-slim` (with no Debian version tag) has already moved its base to
trixie (Debian 13). Discovered in practice: a build made with that
builder produced a binary requiring a newer GLIBC than the runtime image
(`gcr.io/distroless/cc-debian12`, Debian 12) has, failing at runtime
with `GLIBC_2.38 not found`. Builder and runtime need to be on the same
Debian generation when the binary is not statically linked against libc
(it is not, here: only OpenSSL and onnxruntime are static; glibc itself
is dynamic). Pinning `rust:1-slim-bookworm` fixes this and makes the
coupling explicit instead of implicit.

## 8. No Docker healthcheck on `embedder`

`scratch`/`distroless` images have no shell, `curl`, or `nc`; there is
no way to write a real `HEALTHCHECK CMD` without bloating the image just
for that (installing a diagnostic tool in an image whose whole point is
"minimal surface" would be contradictory). Instead of faking a readiness
check the image cannot actually prove from the inside, resilience was
moved to where it is honest: `search` tries to connect to the
`Embedder` with retry/backoff at its own boot
(`wait_for_embedder` in `search/src/main.rs`, up to ~30s), a real
problem for any distributed system with a dependency between services,
not a workaround specific to Docker Compose.

## 9. Model cache (~130MB) mounted as a volume, never baked into the image

Neither the `embedder` image nor the Git repository carries the model
weights. `docker-compose.yml` mounts `./embedder/.fastembed_cache` as a
volume: if empty, it downloads on first startup (requires network); if
already populated (as it is after running the tests locally once),
startup makes no network calls at all. This keeps the image small
(91MB) and the repository free of large versioned binaries.

## 10. Tool-calling reliability in manual testing: local gpt-oss-20b vs. Claude

During manual testing with Cline (VS Code), the `gpt-oss-20b-Q8_0` model
(served locally via Kronk) showed intermittent failures calling the
`search_vault` tool when Cline exposes its full toolset (file
read/write, command execution, MCP, etc.) alongside it. Two distinct
failures were observed in separate attempts ("expected function-name
prefix" and "missing message marker", both indicating malformed model
output for function calls). In a third attempt, the model ignored the
MCP tool entirely and read the vault files directly via Cline's native
file tools.

Isolating the cause: three independent tests confirmed that this
project's MCP server responds correctly, including a direct call to
Kronk's chat-completions API with a single tool defined
(`search_vault`), which returned a well-formed `tool_call` on the first
try. The failure occurs specifically when the model has to choose among
many simultaneous tools (Cline's full toolset plus MCP), not in the MCP
integration itself.

Conclusion: this is not a limitation of this project, but an observed
characteristic of smaller local models in multi-tool orchestration,
relative to larger models such as Claude. For testing and
demonstrating the full flow via Cline, the Claude Code provider
(reusing the already-installed Claude Code CLI's authentication, at no
extra API cost) is used as a validated alternative. This does not
change the "cloud-free" architecture of the search itself: `embedder`
and `search` continue running entirely on the local machine; the only
variable swapped is the model orchestrating the tool call in the MCP
client, a component external to this project.
