# Plano 020
- `src/ia.rs` (novo): `parse(text) -> Trigger {None, Vazio, Pergunta(&str)}`; `parse_cmd` de
  `/claude on|off|status`; `ask(question)` (processo `claude -p`, pergunta por stdin, prazo 30 s) e `pronto()`; `build_body` e `extract` puros e testáveis;
  `clip(500)`. Nenhuma chave no processo do bot (login do Claude Code do usuário do serviço).
- `state.rs`: `ia_limit: Limiter`, `ia_busy: tokio::sync::Semaphore(1)`.
- `config.rs`: `ia_on(jid)` / `set_ia_on(jid, bool)` sobre `settings`.
- `wa.rs`: `/claude` do dono antes do retorno por barra; gatilho sem barra em
  `Action::Command` antes de `!text.starts_with('/')`, só `text_content` (sem legenda);
  `assume` → limites → `pause_for` → `ask` → `say`. `diag_cmd` intacto.
- `help.rs`: `claude` em `CMDS` com `fmt` sem barra; `NOVIDADES`.
- Teste real opt-in: `cargo test -- --ignored ia_real` (gasta um pouco do plano).
