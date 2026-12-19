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
- RF5 **Mudança 2026-12-19 (dono):** ativação **por conta, pelo painel** (Contas → "Ligar IA" /
  "Desligar IA"), **desligada por padrão** e não herdada por conta nova. Sem comando de chat
  (`/claude` não existe mais; a memória da 021 também só no painel). Ligar mostra o aviso de custo/privacidade. Guardado em `settings`
  (`ia_on`) da conta. Só a conta com a IA ligada reconhece o gatilho e faz `assume`; com duas
  contas ligadas no mesmo grupo vale a regra de sempre (`Shared::claim`, uma só responde).
- RF6 Sem Claude Code instalado e logado para o usuário do serviço (`claude auth status`): `on` avisa "indisponível" e nada é chamado.
- RF7 Uma pergunta = no máximo uma chamada, sem retry nem troca de modelo.
- RF8 Envia só o texto após o prefixo (sem autor, JID, citação, dados do grupo), **exceto o bloco de dados da spec 021 (memória por chat e texto da mensagem citada)**. Nada de
  pergunta, resposta, corpo de erro ou chave em log, banco, painel ou memória.
- RF9 Limites: 1.000 caracteres na pergunta (acima: aviso curto, sem chamada), 3 por
  chat/minuto (`Limiter` próprio; 2º aviso em silêncio), 1 chamada simultânea por conta,
  30 s no total, 500 caracteres na resposta (corta em fronteira de caractere).
- RF10 Falha (sem texto, truncada, 401/403, 429, 5xx, timeout): aviso curto, sem detalhe.
- RF11 A resposta é só texto: se começar com `/`, ganha um prefixo para nunca virar comando.
- RF12 `/b`, `/help`, figurinhas, monitor e downloads não dependem da IA.
- RF13 `src/help.rs`: `claude` aparece na ajuda e na bio **sem barra**; bio ≤ 2048.

## Escolhas aprovadas
Haiku 5.5 (`claude-haiku-5-5`), `output_config.effort = high`; alternativa Sonnet 5.5 em
`low` só por decisão do dono. **Mudança 2026-12-19 (decisão do dono, sem chave de API):** a IA vem do **Claude Code local** (`claude -p`, login da assinatura Pro/Max), como no projeto Model-Asker: `--tools ""`, `--safe-mode`, `--no-session-persistence`, `--name`, `--system-prompt`, `--model`, `--effort high`, `--output-format json`; pergunta por stdin; `ANTHROPIC_API_KEY` removida do ambiente do filho; `CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC`/`DISABLE_ATTACHMENTS`/`DISABLE_PROMPT_CACHING`; pasta de trabalho vazia (temp). Prazo total 30 s. Só `serde_json` como dependência. Sem `ureq`.
Resposta aceita só com `is_error=false` e `stop_reason=end_turn`; texto = campo `result`. (orçamento comporta o esforço alto; só blocos `text` são usados).

## Constituição
Emenda 1.4.0: gatilho sem barra em chat `comando` e envio de texto a serviço externo
(Anthropic) só em chat ligado pelo dono. P1/P2/P4 mantidos.

## Ativar / desativar
O serviço roda como `silicon` (sem shell, `ProtectHome`), então o `claude` do dono em `~/.local/bin` não serve e a credencial dele (`0600`) não pode ser copiada (o token de renovação gira). **Validado pelo dono em 2026-12-19, sem token:** `sudo install -m755 "$(readlink -f ~/.local/bin/claude)" /usr/local/bin/claude` e `sudo -u silicon -H env HOME=/var/lib/silicon claude auth login` (login no navegador; fica em `/var/lib/silicon/.claude`). Atualizou o `claude` do dono → repetir o `install`. Ligar/desligar: painel, Contas, botão da conta. Revogar tudo: `sudo -u silicon -H env HOME=/var/lib/silicon claude auth logout` e reiniciar.

## Não faz
Histórico (a memória por chat é a spec 021), ferramentas, imagens, painel de IA, resposta em grupo sem ativação.

## Testes
Locais, sem internet, com resposta simulada (ver `plan.md`). Testes [WA] e de API real,
com custo, dependem de autorização do dono.

## Riscos conhecidos
As perguntas gastam do limite Pro/Max do dono (sem teto diário; só 3/min por chat). Uso da assinatura por um serviço que atende outras pessoas pode não estar coberto pelos termos do plano (não verificado). A API oficial é a saída se isso mudar: trocar `ia::ask`.
