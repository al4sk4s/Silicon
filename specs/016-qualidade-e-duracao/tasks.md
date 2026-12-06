# Tarefas 016 — Qualidade e duração

Spec: `spec.md` · Plano: `plan.md`. Legenda: **P** principal · **W** worker (sonnet, nunca commita) · **S** scout (haiku, só leitura) · `▣` cargo `-j1`, um por vez (nenhum outro build/teste/subagente que compile junto) · `[WA]` só com WhatsApp real · `‖` pode rodar em paralelo (não compila).

## Fase 1 — Bancada e base (sem mexer no envio)
- [ ] **T1 (W ‖)** `../silicon-scratch/bench016.sh`: para 3–4 clips (movimento alto, GIF, vertical, parado; o dono indica ou uso os de `~/Downloads`) × 10/30/60 s × cada degrau das escadas nitidez/fluidez do plano, mede tamanho real, tempo por segundo de vídeo e RAM de pico (`/usr/bin/time -v`); compara amostra de 3×1 s × fator 1,15 com o encode completo. Saída CSV. Feito = CSV + 5 linhas de conclusão (escada final, fator, tempo p/ 60 s). Só ffmpeg, **sem cargo**.
- [ ] **T2 (W ‖)** `config.rs`: chaves `sticker_sound_max_kb` (300–1500, 900), `sticker_framing` (esticar|cortar|inteiro), `sticker_priority` (nitidez|fluidez); `sticker_sound_max_s` 1..=60 padrão 30; `video_sticker_mode` aceita `qualidade`, padrão `qualidade`; migração idempotente `migr_016` (silicon/ausente→qualidade, `10`→`30`, malvin fica); testes (11 vale, 61 erra, modo inválido→qualidade, migração roda 1×). Feito = testes de config escritos. Não compila sozinho: roda junto com T7.
- [ ] **T3 (W)** `convert.rs`/`mod.rs`: `Mode`, `Framing`, `Priority`, `AnimOpts`, `Rung`; `to_animated(bytes,&AnimOpts)` e `make(kind,bytes,&AnimOpts)` no lugar de `malvin: bool`; modos silicon/malvin **idênticos** ao de hoje; `mod.rs` monta `AnimOpts` do config. Dep.: T2. Feito = comportamento antigo preservado (testes atuais passam).
- [ ] **T4 (P ▣)** fmt, clippy `-j1 -D warnings`, test `-j1` de T2+T3. Dep.: T2, T3.

## Fase 2 — Núcleo `qualidade`
- [ ] **T5 (W)** Escadas `qualidade` (nitidez e fluidez) com os números **finais de T1**; filtros de enquadramento (esticar/cortar/inteiro); função pura de estimativa e `timeout = max(25,4×secs)`; testes puros (monotônica, q≥40 até o antepenúltimo, fórmula do timeout, parse de `Framing`/`Priority`). Dep.: T1, T4.
- [ ] **T6 (P)** Encoder `libwebp_anim`+`yuv420p` (`yuva420p` no inteiro), intermediário x264 crf10 em memfd, amostragem 3×1 s, ≤3 encodes completos, `TOTAL_BUDGET_S=300`, timeout como erro distinto no Debug, teto de bytes (500 KB sem som / `sticker_sound_max_kb` com som). Se a estimativa não convergir → opus só nesse ponto. Dep.: T5.
- [ ] **T7 (P ▣)** fmt/clippy/test `-j1` + teste com fixture de ffmpeg (30 s com som: ≤ teto, 512×512, ≥2 quadros). Dep.: T6.

## Fase 3 — Som e duração real (fecha 014 fase B)
- [ ] **T8 (W)** `extract_audio`: `-vn -map 0:a:0`, `afade` 0,02/0,12 s (início do out = `dur-0,12`); com som `secs = sticker_sound_max_s` direto (sem `ANIM_SECS.min`); `Sound::New(ogg, ceil(real_ms/1000))` via `audio_level`/`probe_ogg`, probe falhou→`secs`; remove o `shortcut` (~`mod.rs:581`); teste Ogg = ceil ±0,3 s. Dep.: T4. Pode ir em paralelo com T5 se os arquivos não colidirem (T8 mexe em `extract_audio`/`mod.rs`, T5 em escada).
- [ ] **T9 (P ▣)** fmt/clippy/test `-j1` de T8; atualiza status da spec 014 (fase B absorvida, concluída). Dep.: T8, T7.

## Fase 4 — Painel
- [ ] **T10 (W ‖)** `panel/pages/settings.rs` + `panel/tests.rs`: `CATS` ganha as 3 chaves; campos (select de modo com `qualidade`, número 1–60, kb, selects framing/priority); salvar com validação no servidor; ajustar asserts (10→30, ~240–275 e ~786). Dep.: T2.
- [ ] **T11 (P ▣)** fmt/clippy/test `-j1`; confere P5 (painel só LAN/senha, nada novo exposto). Dep.: T10.

## Fase 5 — Fechar e validar
- [ ] **T12 (P)** `src/help.rs`: `CMDS` e `NOVIDADES` (figurinha com som até 30–60 s, opções do painel); teste bio ≤ 2048. Dep.: T11.
- [ ] **T13 (P ▣)** fmt/clippy/test finais `-j1`; sem segredo no diff (`*.db`, `session/`, `.env`); `git fetch` + conferir branches; commit + push; `cargo build --release -j1`; avisar "build pronto" (dono roda `deploy.sh`). Dep.: T9, T11, T12.
- [ ] **T14 (P)** Vault: `projeto.md` + diário; `/gerar-prompt`.

## `[WA]` (dono, número de teste)
- [ ] **T15** Aprovação visual: mesmo clip em `silicon` × `qualidade` (nitidez e fluidez); esticar × cortar × inteiro.
- [ ] **T16** Som de 30 s e de 60 s toca no Android; `duration_seconds` correto; sem estouro de timeout; caso 9–11 s da 014 toca.
- [ ] **T17** Calibração do teto de KB: subir `sticker_sound_max_kb` (900→1000→1200→1500) até parar de tocar; fixar o padrão no maior que toca (iOS se possível).
- [ ] **T18** iPhone do amigo (RF9): versão do app, ícone aparece?, tocou?; depois de atualizar na App Store. Se ícone aparece e não toca → experimento separado (waveform; campo 24 é `premium`, **não** setar às cegas).
- [ ] **T19** `/updatedc` no grupo depois do deploy.

## Paralelismo
- **Sem build (podem rodar juntos):** T1 ‖ T2; depois T3; T10 ‖ T5/T8 (arquivos diferentes).
- **Serializados `▣` (um por vez):** T4 → T7 → T9 → T11 → T13.
- Ordem sugerida: T1+T2 → T3 → T4 → T5 → T6 → T7 → T8 → T9 → T10 → T11 → T12 → T13 → T14 → `[WA]`.
