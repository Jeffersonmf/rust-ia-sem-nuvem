# TASK-012: Exportação de Relatório Trava com Mais de 10 Mil Linhas

## Status
- Prioridade: Média
- Responsável: Backlog

## Contexto
O botão "Exportar CSV" na tela de pedidos carrega o resultado inteiro da query em memória antes de gerar o arquivo. Contas grandes com histórico acima de ~10 mil pedidos derrubam o processo por OOM (o container tem limite de 512MB), e o operador só vê um erro genérico "algo deu errado" sem entender a causa.

## Critérios de Aceite
1. Exportação deve funcionar para qualquer volume de pedidos sem OOM.
2. Deve usar streaming (escrever linha a linha conforme lê do banco), não carregar tudo em memória.
3. Erro de OOM anterior deve virar um erro claro se acontecer de novo, não um 500 genérico.

## Especificações Técnicas
- `internal/admin/export_handler.go` faz `rows, _ := db.Query(...); allRows := rows.CollectAll()` antes de escrever qualquer coisa no CSV.

## Verificação
- Teste com dataset sintético de 50 mil linhas, monitorando uso de memória do processo durante a exportação.
