# Spec 020 — `claude pergunta` (IA no WhatsApp)

Status: **aprovada pelo dono em 2026-12-19** (escolhas 1–5 e emenda 1.4.0).

## O quê
Em chat com papel `comando` e IA ligada, uma mensagem que começa com `claude` (sem barra,
sem distinguir maiúsculas) seguido de espaço e pergunta recebe uma resposta curta, clara e
com humor quando couber, citando a mensagem.

## Requisitos
- RF1 Gatilho: texto da própria mensagem, 1ª palavra `claude`, depois espaço em branco
  (inclui quebra de linha) e pergunta. Aceita espaços iniciais. Ignora `claudete`, `oi claude`,
  `/claude pergunta`, legenda de mídia, mídia e citação como fonte.
- RF2 `claude` sozinho em chat autorizado: exemplo local, sem chamar a API.
- RF3 Só em `Action::Command` (P2). Chat sem papel, `monitorado` e `alerta` nunca chegam ao
  texto; `diag_cmd` não lê texto descartado sem barra. Respeita "Liberar comandos" (019).
- RF4 Ignora edição, eco e reentrega; `assume` (`Shared::claim`) uma vez por mensagem,
  antes de gastar tokens ou mostrar "digitando".
- RF5 Ativação por chat, **desligada por padrão**: o dono manda `/claude on|off|status` no
  chat (papel `comando`). `on` avisa que a pergunta vai à Anthropic e pode gerar custo.
  Guardado em `settings` (`ia:<jid>`). `/claude ...` de não-dono: silêncio.
- RF6 Sem `ANTHROPIC_API_KEY` no serviço: `on` avisa "sem chave" e nada é chamado.
- RF7 Uma pergunta = no máximo uma chamada, sem retry nem troca de modelo.
- RF8 Envia só o texto após o prefixo (sem autor, JID, citação, dados do grupo). Nada de
  pergunta, resposta, corpo de erro ou chave em log, banco, painel ou memória.
- RF9 Limites: 1.000 caracteres na pergunta (acima: aviso curto, sem chamada), 3 por
  chat/minuto (`Limiter` próprio; 2º aviso em silêncio), 1 chamada simultânea por conta,
  20 s no total, 500 caracteres na resposta (corta em fronteira de caractere).
- RF10 Falha (sem texto, truncada, 401/403, 429, 5xx, timeout): aviso curto, sem detalhe.
- RF11 A resposta é só texto: se começar com `/`, ganha um prefixo para nunca virar comando.
- RF12 `/b`, `/help`, figurinhas, monitor e downloads não dependem da IA.
- RF13 `src/help.rs`: `claude` aparece na ajuda e na bio **sem barra**; bio ≤ 2048.

## Escolhas aprovadas
Haiku 5.5 (`claude-haiku-5-5`), `output_config.effort = high`; alternativa Sonnet 5.5 em
`low` só por decisão do dono. `ureq` (já no lock) + `serde_json`, chamada em `spawn_blocking`.
`max_tokens` 2.048 (o raciocínio adaptativo conta no teto) (orçamento comporta o esforço alto; só blocos `text` são usados).

## Constituição
Emenda 1.4.0: gatilho sem barra em chat `comando` e envio de texto a serviço externo
(Anthropic) só em chat ligado pelo dono. P1/P2/P4 mantidos.

## Ativar / desativar
Chave: `Environment=ANTHROPIC_API_KEY=...` no serviço (fora do git; ver `deploy/`). Por chat:
`/claude on` e `/claude off`. Revogar tudo: remover a chave e reiniciar.

## Não faz
Histórico, ferramentas, imagens, painel de IA, resposta em grupo sem ativação.

## Testes
Locais, sem internet, com resposta simulada (ver `plan.md`). Testes [WA] e de API real,
com custo, dependem de autorização do dono.
