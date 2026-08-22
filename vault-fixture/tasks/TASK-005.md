# TASK-005: Paginação da Listagem de Pedidos Não Pagina

## Status
- Prioridade: Baixa
- Responsável: Backlog

## Contexto
O endpoint `GET /admin/orders?page=N&size=M` aceita os parâmetros mas ignora `page` — sempre retorna os primeiros `M` registros. Em contas com histórico grande, isso torna impossível ver pedidos além dos mais recentes pela tela administrativa.

## Critérios de Aceite
1. `page` deve efetivamente deslocar o offset da consulta.
2. Resposta deve incluir metadados de paginação (total de páginas, total de registros).
3. Página inválida (negativa ou além do total) retorna lista vazia, não erro 500.

## Especificações Técnicas
- Query em `internal/admin/orders_repository.go` — falta o `OFFSET` na cláusula SQL.

## Verificação
- `go test ./internal/admin/... -run TestOrdersPagination`
