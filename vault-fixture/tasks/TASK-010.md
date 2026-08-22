# TASK-010: Força de Senha Não É Validada no Cadastro

## Status
- Prioridade: Média (segurança)
- Responsável: Backlog

## Contexto
O formulário de cadastro aceita qualquer senha, incluindo "123456" ou a string vazia enviada diretamente via API (o frontend valida, mas a API não). Auditoria encontrou múltiplas contas de teste da própria Consultoria Terceirizada com senha vazia ainda ativas em produção.

## Critérios de Aceite
1. API deve rejeitar senhas com menos de 10 caracteres.
2. Exigir ao menos uma letra, um número, e um caractere especial.
3. Rejeitar as 100 senhas mais comuns (lista padrão).
4. Validação deve acontecer no backend, não só no frontend.

## Especificações Técnicas
- `internal/auth/registration_handler.go` — não chama nenhuma função de validação de senha antes de fazer o hash e persistir.

## Verificação
- `go test ./internal/auth/... -run TestPasswordStrength`
