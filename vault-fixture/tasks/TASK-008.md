# TASK-008: Busca de Produtos Ignora o Filtro de Categoria

## Status
- Prioridade: Média
- Responsável: Backlog

## Contexto
O endpoint de busca (`GET /products/search?q=...&category=...`) aceita o parâmetro `category` mas a query gerada nunca o usa — a busca sempre retorna resultados de todas as categorias, mesmo quando o cliente filtra explicitamente na UI.

## Critérios de Aceite
1. Resultado deve respeitar o filtro de categoria quando informado.
2. Combinação `q` + `category` deve funcionar (E lógico, não OU).
3. Categoria inexistente retorna lista vazia, não erro.

## Especificações Técnicas
- `internal/catalog/search.go`, função `BuildSearchQuery` — o parâmetro `category` é recebido mas nunca chega a ser adicionado ao `WHERE`.

## Verificação
- `go test ./internal/catalog/... -run TestSearchRespectsCategory`
