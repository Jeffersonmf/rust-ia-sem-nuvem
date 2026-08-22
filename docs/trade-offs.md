# Trade-offs e suposições

## 1. BGE-small-en-v1.5 (384 dim), não `embeddinggemma-300m` (768 dim, usado no demo original)

O demo em Go (`kronk-tech-demo-golangsp`) usa `embeddinggemma-300m-qat-q8_0`
via Kronk. Aqui uso **BGE-small** via `fastembed-rs`: ~5x menor em disco
(~130MB vs modelos maiores), carrega em ~100ms (medido, com cache
quente), e tem qualidade de retrieval competitiva na escala deste
projeto (vault de dezenas a centenas de notas — validado pelo golden
test, que bate consistentemente as notas certas). Para um vault muito
maior, ou um domínio mais especializado onde nuance semântica fina
importa mais, `embeddinggemma` seria a escolha certa — é uma troca de
footprint por robustez, não uma limitação técnica do design (o
`EmbedderHandle` do lado `search` não sabe nem se importa qual modelo o
`Embedder` usa; a auto-detecção de dimensão existe exatamente para isso).

## 2. Busca exata paralela (Rayon), não HNSW/DuckDB

O demo original usa DuckDB + extensão VSS (HNSW) — aqui a busca é cosseno
exato sobre todas as notas, paralelizado com Rayon. Isso **não** é
ignorância da técnica: é uma decisão informada pela evidência do próprio
demo original. O vault de referência (`obsidian_vault/tasks`, 26 notas)
já é da mesma ordem de grandeza deste projeto (vault-fixture, 12 notas) —
e nessa escala, ANN é over-engineering: busca exata sobre algumas
centenas a poucos milhares de vetores de 384 dimensões roda em frações
de milissegundo com paralelismo de dados simples, sem o custo de
manutenção de um índice aproximado (rebuild, tuning de parâmetros,
possibilidade de não achar o vizinho mais próximo de verdade). HNSW
passaria a valer a pena na casa de centenas de milhares de notas — não é
o caso de um vault de backlog de engenharia ou de notas pessoais.

## 3. gRPC interno + MCP na borda, não MCP-only ou gRPC-only

Dá pra imaginar as duas alternativas mais simples — só MCP em tudo, ou só
gRPC em tudo — e as duas seriam erradas para audiências diferentes:

- **Só MCP**: MCP é otimizado para o padrão de tool-calling de um agente
  (schema JSON, uma chamada por vez, sessão HTTP) — usar isso para
  `search` chamar `embedder` centenas de vezes por segundo, em lote,
  seria pagar overhead de protocolo desenhado pra outro caso de uso.
- **Só gRPC**: o Cline (e outros agentes: Claude Code, Cursor) não fala
  gRPC — fala MCP. Sem a fachada MCP, não haveria como reproduzir a
  demonstração central do talk original ("watch Cline usar o vault via
  tool call").

Por isso as duas fachadas coexistem sobre o mesmo domínio
(`VectorIndex`/`EmbedderHandle`) em vez de uma ser reimplementação da
outra — ver `src/service.rs` (gRPC) e `src/mcp.rs` (MCP), ambos
delgados, sem lógica de negócio própria.

## 4. Vault de fixture reaproveita a narrativa "XYZ Company / Consultoria Terceirizada" do demo original

`vault-fixture/tasks/` usa o mesmo formato de ticket de engenharia
(Status/Contexto/Critérios de Aceite/Especificações Técnicas) e a mesma
história fictícia (empresa fictícia XYZ Company, consultoria fictícia
Consultoria Terceirizada) do vault do demo original em Go — criada por mim para aquele
talk, então livre para reaproveitar. O conteúdo de cada task individual
foi escrito de novo (não é uma cópia literal do vault original), mas a
premissa e o formato são deliberadamente os mesmos: dá um vault
realista, com um "sinal" claro (TASK-001, a race condition) em meio a
"ruído" de débito técnico genérico — exatamente a estrutura que faz o
golden test de retrieval (e o benchmark de redução de tokens) significar
alguma coisa.

## 5. `Search` (RPC) devolve snippet truncado; o benchmark de tokens usa o documento inteiro

O campo `snippet` em `SearchResult` (gRPC/MCP) é truncado em ~160
caracteres — o suficiente pra um cliente decidir se o resultado é
relevante sem pagar o custo de contexto do documento inteiro. O teste
`token_reduction_test.rs` mede a redução usando o conteúdo **inteiro**
das notas selecionadas (não os snippets) contra o vault inteiro — a
mesma metodologia do demo original (que retorna documentos completos,
não snippets), pra o número ser comparável. A resposta real da API é
ainda mais barata que essa comparação, reportada à parte no teste como
bônus, não como a alegação principal.

## 6. OpenSSL vendorizado no `embedder` (não no `search`)

`fastembed`/`hf-hub` (via `ureq`) usam `native-tls`, que em Linux cai
para OpenSSL do sistema — exigindo `pkg-config`+`libssl-dev` em build-time
e uma `libssl.so` em runtime. Como a imagem runtime do `embedder` é
`distroless` (sem gerenciador de pacotes, sem lib dinâmica extra além do
mínimo), a solução é linkar OpenSSL **estaticamente**: `openssl = {
version = "0.10", features = ["vendored"] }` no `Cargo.toml` do
`embedder`, compilado a partir do source no builder (precisa de
`build-essential`+`perl`, adicionados só no builder, não no runtime). O
`search` não tem essa dependência (confirmado: `cargo tree
--edges=normal` não mostra `openssl`/`native-tls` na árvore de produção)
— por isso continua no padrão `scratch`/musl mais simples dos outros
projetos deste portfólio.

## 7. Builder do `embedder` fixado em Debian 12 (bookworm), não "latest"

`rust:1-slim` (sem tag de versão do Debian) já mudou de base para trixie
(Debian 13) — descoberto na prática: um build feito com esse builder
produzia um binário exigindo uma GLIBC mais nova do que a runtime image
(`gcr.io/distroless/cc-debian12`, Debian 12) tem, falhando em runtime com
`GLIBC_2.38 not found`. Builder e runtime precisam estar na mesma geração
de Debian quando o binário não é estaticamente linkado contra a libc
(que não é, aqui — só o OpenSSL e o onnxruntime são estáticos; a glibc
em si é dinâmica). Fixar `rust:1-slim-bookworm` resolve isso e deixa o
acoplamento explícito em vez de implícito.

## 8. Sem healthcheck Docker no `embedder`

Imagens `scratch`/`distroless` não têm shell, `curl`, `nc` — não dá pra
escrever um `HEALTHCHECK CMD` de verdade sem inflar a imagem só para
isso (instalar uma ferramenta de diagnóstico numa imagem cuja tese é
"superfície mínima" seria contraditório). Em vez de fingir uma
verificação de prontidão que a imagem não consegue provar de dentro, a
resiliência foi movida para onde ela é honesta: `search` tenta se
conectar ao `Embedder` com retry/backoff no próprio boot
(`wait_for_embedder` em `search/src/main.rs`, até ~30s) — um problema
real de qualquer sistema distribuído com dependência entre serviços, não
um workaround específico de Docker Compose.

## 9. Cache do modelo (`~130MB`) montado como volume, nunca embutido na imagem

Nem a imagem do `embedder` nem o repositório Git carregam os pesos do
modelo. `docker-compose.yml` monta `./embedder/.fastembed_cache` como
volume — se vazio, baixa na primeira subida (precisa de rede); se já
populado (como fica depois de rodar os testes localmente uma vez), a
subida não faz nenhuma chamada de rede. Mantém a imagem pequena (91MB) e
o repositório livre de binários grandes versionados.
