# TASK-003: Cálculo de Frete Duplicado e Divergente

## Status
- Prioridade: Média
- Responsável: Backlog

## Contexto
Existem duas implementações do cálculo de frete — uma em `checkout/shipping.go` e outra copiada (com pequenas diferenças) em `admin/reports/shipping_report.go`. Elas divergem em como arredondam frete fracionado, gerando relatórios administrativos que não batem com o valor cobrado do cliente.

## Critérios de Aceite
1. Existir uma única função de cálculo de frete, reaproveitada nos dois lugares.
2. Arredondamento documentado e testado (atualmente é `math.Floor` num lugar e `math.Round` no outro).
3. Relatório administrativo bater exatamente com o valor cobrado no checkout, retroativamente.

## Especificações Técnicas
- Extrair para `internal/shipping/calculator.go`, usado por ambos os chamadores.

## Verificação
- `go test ./internal/shipping/...`
