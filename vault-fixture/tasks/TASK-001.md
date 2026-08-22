# TASK-001: Corrigir Race Condition no Inventário

## Status
- Prioridade: Alta
- Responsável: Time de Plataforma

## Contexto
Causa raiz do incidente de estoque negativo durante a campanha promocional. Sob alto tráfego (flash sale), múltiplas goroutines conseguem passar pela checagem de estoque disponível antes da subtração ser aplicada — check-then-act clássico sem lock.

## Critérios de Aceite
1. A redução de estoque deve ser atômica.
2. O sistema deve verificar `estoque_disponivel >= quantidade_solicitada` antes de deduzir.
3. O estoque nunca deve ficar abaixo de zero.
4. Retornar erro claro `ErrInsufficientStock` quando a validação falhar.

## Especificações Técnicas
- Lógica em `internal/inventory/service.go`, função `DeductStock`.
- Implementação atual usa um `if` simples sem lock nem operação atômica.
- Usar mutex ou operação atômica compare-and-swap.

## Verificação
- `go test ./internal/inventory/... -race -v` deve passar.
