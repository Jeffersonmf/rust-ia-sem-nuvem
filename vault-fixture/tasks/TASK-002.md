# TASK-002: Validação de CPF Nunca Foi Implementada

## Status
- Prioridade: Média
- Responsável: Backlog

## Contexto
O formulário de cadastro aceita qualquer string de 11 dígitos como CPF, inclusive sequências óbvias como "00000000000" ou "11111111111". O contrato da Consultoria Terceirizada listava "validação de documentos" como entregue.

## Critérios de Aceite
1. Rejeitar CPFs com todos os dígitos iguais.
2. Validar os dois dígitos verificadores conforme o algoritmo oficial.
3. Mensagem de erro deve indicar qual dígito verificador falhou.

## Especificações Técnicas
- Handler em `internal/customer/validation.go`.
- Não existe nenhuma função de validação de CPF hoje — o campo só checa `len(cpf) == 11`.

## Verificação
- `go test ./internal/customer/... -run TestCPFValidation`
