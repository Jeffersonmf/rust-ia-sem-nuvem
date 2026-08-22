# TASK-009: Fluxo de Reembolso Não Existe de Verdade

## Status
- Prioridade: Alta (impacto financeiro e de suporte)
- Responsável: Backlog

## Contexto
A tela administrativa tem um botão "Processar Reembolso" que muda o status do pedido para "reembolsado" no banco, mas não chama o gateway de pagamento para devolver o dinheiro de fato. O time financeiro descobriu isso ao reconciliar o extrato do gateway com os pedidos marcados como reembolsados no sistema — nenhum valor havia sido de fato devolvido aos clientes.

## Critérios de Aceite
1. "Processar Reembolso" deve chamar a API de estorno do gateway antes de mudar o status.
2. Se o estorno falhar, o status do pedido não deve mudar, e o erro deve ser exibido ao operador.
3. Reembolso parcial deve ser suportado (não só total).

## Especificações Técnicas
- `internal/admin/refund_handler.go` só faz `UPDATE orders SET status = 'refunded'` — sem nenhuma chamada externa.

## Verificação
- Teste de integração contra o gateway em modo sandbox, cobrindo sucesso, falha, e reembolso parcial.
