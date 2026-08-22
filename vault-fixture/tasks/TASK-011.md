# TASK-011: Pontos de Fidelidade Somam Errado em Pedidos com Cupom

## Status
- Prioridade: Baixa
- Responsável: Backlog

## Contexto
Pontos de fidelidade são calculados sobre o valor bruto do pedido, mesmo quando um cupom de desconto foi aplicado — clientes recebem mais pontos do que deveriam quando usam cupom, o que já foi identificado por usuários em fóruns públicos como um "truque" para farmar pontos.

## Critérios de Aceite
1. Pontos devem ser calculados sobre o valor líquido (após desconto de cupom).
2. Frete não deve contar para o cálculo de pontos, com ou sem cupom.
3. Corrigir retroativamente o saldo de contas que exploraram o comportamento atual é uma decisão de negócio separada — fora do escopo técnico desta task.

## Especificações Técnicas
- `internal/loyalty/points_calculator.go` usa `order.GrossTotal` em vez de `order.NetTotal`.

## Verificação
- `go test ./internal/loyalty/... -run TestPointsWithCoupon`
