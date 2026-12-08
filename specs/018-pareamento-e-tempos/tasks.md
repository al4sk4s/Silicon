# Tarefas — Spec 018 (bloqueadas até o dono aprovar a spec e decidir a pergunta 1)

- [ ] 1. RF7: apagar `session.db`, `-wal`, `-shm` só após dropar o bot (`wa.rs`); teste do helper de caminhos.
- [ ] 2. RF8: fim inesperado de `bot.run()` vira espera + log, sem `Err`; apaga sessão se logged_out.
- [ ] 3. `config.rs`: `pair_method`, `pair_phone` (valida `valid_phone`), setter de `dl_timeout_s`, clamp `delay_*` 1–10 s; testes.
- [ ] 4. `main.rs`/`wa.rs`: semear do env só se vazio; `run` lê config a cada subida; `on_connected` preserva número.
- [ ] 5. Painel `/pair`: duas opções com passo a passo, método ativo, estado, prazos read-only; POST grava config e reinicia só se desconectado.
- [ ] 6. Painel Ajustes > Tempos: segundos, explicação por item, validação P8, itens read-only da lib.
- [ ] 7. "Digitando…": helper com `send_composing`/`send_paused` + `typing_on`; teste do cálculo de duração.
- [ ] 8. `[WA]` validar logout→número persiste, digitando… aparece, sem restos de `session.db*`.
- [ ] 9. `cargo fmt`, `clippy -j1 -D warnings`, `test -j1`; atualizar spec se o comportamento mudou.
- [ ] 10. `/gerar-prompt`, `projeto.md` no cofre, linha no diário.
