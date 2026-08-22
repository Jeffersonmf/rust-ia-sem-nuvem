# TASK-004: Notificação de Envio é um TODO Disfarçado

## Status
- Prioridade: Alta (impacto de suporte)
- Responsável: Backlog

## Contexto
O contrato da Consultoria Terceirizada listava "notificação de envio por e-mail" como entregue. Na prática, `internal/notification/shipping_notifier.go` só grava um log local e retorna sucesso — nenhum e-mail é enviado. Clientes não sabem quando o pedido despachou, gerando volume alto de chamados "cadê meu pedido".

## Critérios de Aceite
1. E-mail real deve ser disparado ao mudar status do pedido para "enviado".
2. Falha no envio deve ser re-tentada (backoff) e alertada, não engolida silenciosamente.
3. Template de e-mail deve incluir código de rastreio.

## Especificações Técnicas
- Provedor de e-mail já configurado em `internal/email/client.go` (usado só pro fluxo de cadastro hoje) — reaproveitar, não criar um novo.

## Verificação
- Teste de integração cobrindo o disparo real contra o provedor em modo sandbox.
