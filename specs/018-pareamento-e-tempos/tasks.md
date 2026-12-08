# Tarefas — Spec 018 (spec aprovada em 2026-12-08; 8 depende de teste no WhatsApp real)

- [x] 1. RF7: apagar `session.db`, `-wal`, `-shm` só após dropar o bot (`wa.rs`); teste do helper de caminhos.
- [x] 2. RF8: logout com fim inesperado de `bot.run()` espera o painel (sem `Err`) e apaga a sessão; sem logout segue `Err`.
- [x] 3. `config.rs`: `pair_method`, `pair_phone` (valida `valid_phone`), setter de `dl_timeout_s`, clamp `delay_*` 1–30 s; testes.
- [x] 4. `main.rs`/`wa.rs`: semear do env só se vazio; `run` lê config a cada subida; `on_connected` preserva número.
- [x] 5. Painel `/pair`: duas opções com passo a passo, método ativo, estado, prazos read-only; POST grava config e reinicia só se desconectado.
- [x] 6. Painel Ajustes > Tempos: segundos, explicação por item, validação P8, itens read-only da lib.
- [x] 7. "Digitando…": `pause_for` com `send_composing` + `typing_on` (sem `send_paused`/duração proporcional).
- [ ] 8. `[WA]` validar logout→número persiste, digitando… aparece, sem restos de `session.db*`.
- [x] 9. `cargo fmt`, `clippy -j1 -D warnings`, `test -j1`; atualizar spec se o comportamento mudou.
- [ ] 10. `/gerar-prompt`, `projeto.md` no cofre, linha no diário.
