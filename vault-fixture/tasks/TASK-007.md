# TASK-007: Desconto Progressivo Calcula Errado Acima de 3 Faixas

## Status
- Prioridade: Média
- Responsável: Backlog

## Contexto
A régua de desconto progressivo (mais unidades = maior desconto por faixa) foi implementada com uma cadeia de `if/else if` que só cobre 3 faixas. Pedidos que cruzam a 4ª faixa (acima de 50 unidades) recebem o desconto da 3ª faixa aplicado sobre o total, não o desconto correto calculado faixa a faixa.

## Critérios de Aceite
1. Suportar número arbitrário de faixas, configurável.
2. Desconto deve ser calculado faixa a faixa (marginal), não "faixa vencedora sobre o total".
3. Cobrir com teste de tabela todas as faixas configuradas hoje.

## Especificações Técnicas
- `internal/pricing/progressive_discount.go` — trocar a cadeia de `if/else` por iteração sobre a tabela de faixas ordenada.

## Verificação
- `go test ./internal/pricing/... -run TestProgressiveDiscount`
