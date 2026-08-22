# Backlog — Plataforma de E-commerce (XYZ Company)

## Contexto (leia antes de pegar qualquer task)

Em 2025 a XYZ Company contratou a **Consultoria Terceirizada** para reescrever a
plataforma de vendas do zero, prometendo "arquitetura moderna, escalável,
pronta para Black Friday". Entregaram no prazo, fizeram a festa de
encerramento de contrato, e foram embora.

Três semanas depois, durante a primeira campanha promocional grande, o time
de operações começou a receber chamados de clientes reportando pedidos com
**estoque negativo** — produtos vendidos que não existiam mais no depósito.
Faturamento bloqueado, devolução em massa, e o time de suporte trabalhando
no escuro porque a Consultoria Terceirizada não documentou praticamente nada além do código.

Desde então o time de plataforma (três pessoas, internos) ficou com a
missão de estabilizar o que foi herdado. Esse vault é o backlog dessa
auditoria — task por task, na ordem em que os problemas foram encontrados.

## Prioridade máxima — bloqueando o negócio

- **TASK-001** — Race condition no módulo de inventário. Causa raiz do
  incidente de estoque negativo. Ninguém pega outra task até essa estar
  fechada e validada em produção.

## Backlog geral — débito técnico herdado da Consultoria Terceirizada

TASK-002 a TASK-012 são o restante do que a auditoria encontrou: validações
que nunca foram implementadas, cálculos espalhados sem teste, funcionalidades
que o contrato dizia "concluídas" e na prática eram só um TODO com nome
bonito, e um punhado de coisas que qualquer revisor sênior teria pego.
