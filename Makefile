.DEFAULT_GOAL := help
.PHONY: help build test test-mcp fmt fmt-check lint check ci \
        run-embedder run-search docker-up docker-down docker-logs clean

help: ## 📖 Lista os comandos disponíveis
	@echo "🧠 ia-sem-nuvem — comandos:"
	@echo ""
	@grep -E '^[a-zA-Z_-]+:.*?## .*$$' $(MAKEFILE_LIST) | sort | awk 'BEGIN {FS = ":.*?## "}; {printf "  \033[36m%-16s\033[0m %s\n", $$1, $$2}'

build: ## 🔨 Compila os dois serviços (debug)
	@echo "🔨 Compilando..."
	@cargo build --workspace

test: ## 🧪 Roda toda a suíte (inclui golden test + MCP end-to-end, com modelo real)
	@echo "🧪 Rodando testes (baixa/usa o modelo real na primeira vez)..."
	@cargo test --workspace

fmt: ## 🎨 Formata o código (cargo fmt)
	@echo "🎨 Formatando..."
	@cargo fmt

fmt-check: ## 🎨 Verifica formatação sem alterar nada
	@cargo fmt --check

lint: ## 🔍 Clippy estrito — qualquer warning quebra o build
	@echo "🔍 Rodando clippy..."
	@cargo clippy --workspace --all-targets -- -D warnings

check: fmt-check lint test ## ✅ Roda tudo que o CI roda, localmente

ci: check ## 🤖 Alias de check, usado pelo pipeline de CI

run-embedder: ## 🧠 Roda o Embedder localmente (porta 50051)
	@echo "🧠 Subindo Embedder..."
	@cargo run --release -p embedder -- --cache-dir embedder/.fastembed_cache

run-search: ## 🔎 Roda o Search localmente, indexando o vault de fixture (portas 50052 gRPC / 8000 MCP)
	@echo "🔎 Subindo Search..."
	@cargo run --release -p search -- --vault-dir vault-fixture/tasks

docker-up: ## 🐳 Sobe os dois serviços via docker compose (embedder + search)
	@echo "🐳 Buildando e subindo os dois serviços..."
	@docker compose up --build -d
	@echo "✅ gRPC do Search em :50052 · MCP em :8000/mcp · Embedder (interno) em :50051"

docker-down: ## 🐳 Derruba os containers
	@docker compose down

docker-logs: ## 🐳 Segue os logs dos dois serviços
	@docker compose logs -f

clean: ## 🧹 Remove artefatos de build (target/) de todos os crates
	@echo "🧹 Limpando..."
	@cargo clean
