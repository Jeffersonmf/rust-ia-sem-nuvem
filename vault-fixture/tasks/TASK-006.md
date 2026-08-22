# TASK-006: Log Vazando Número de Cartão Sem Máscara

## Status
- Prioridade: Crítica (compliance/segurança)
- Responsável: Backlog

## Contexto
`internal/payment/gateway_client.go` loga o payload completo da requisição ao gateway de pagamento em nível `DEBUG`, incluindo o número do cartão em texto puro. Em ambientes onde o log level DEBUG está ativo (incluindo, por engano, um ambiente de homologação com dados reais), isso é um vazamento de dado de cartão.

## Critérios de Aceite
1. Número de cartão nunca deve aparecer em log, em nenhum nível.
2. Máscara padrão: primeiros 6 e últimos 4 dígitos visíveis, resto com `*`.
3. Auditoria: varrer logs históricos retidos e sinalizar se há exposição anterior.

## Especificações Técnicas
- Adicionar um `Stringer`/`MarshalLogObject` customizado para o tipo `PaymentRequest` que aplica a máscara antes de qualquer serialização para log.

## Verificação
- Teste garantindo que `PaymentRequest{...}.String()` nunca contém o PAN completo.
