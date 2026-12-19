# Plano 020
- `src/ia.rs` (novo): `parse(text) -> Trigger {None, Vazio, Pergunta(&str)}`; `parse_cmd` de
  `/claude on|off|status`; `ask(question, key) -> Result<String, IaErr>` (ureq em
  `spawn_blocking`, prazo global 20 s); `build_body` e `extract` puros e testáveis;
  `clip(500)`. Chave lida de `ANTHROPIC_API_KEY` por chamada (nunca guardada em `AppState`).
- `state.rs`: `ia_limit: Limiter`, `ia_busy: tokio::sync::Semaphore(1)`.
- `config.rs`: `ia_on(jid)` / `set_ia_on(jid, bool)` sobre `settings`.
- `wa.rs`: `/claude` do dono antes do retorno por barra; gatilho sem barra em
  `Action::Command` antes de `!text.starts_with('/')`, só `text_content` (sem legenda);
  `assume` → limites → `pause_for` → `ask` → `say`. `diag_cmd` intacto.
- `help.rs`: `claude` em `CMDS` com `fmt` sem barra; `NOVIDADES`.
- Injeção do cliente nos testes: `ask` recebe um `Fn` (função de envio) para simular a API.
