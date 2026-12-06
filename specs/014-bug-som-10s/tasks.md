# Tarefas 014 — Bug: som que não toca na figurinha de ~10 s (fase A)

Status: tarefas (2026-12-06) · Spec: `spec.md` · Plano: `plan.md`
Escopo: **só fase A** (diagnóstico, envio idêntico). Fase B não vira tarefa antes do log real e do OK do dono.
Legenda: `[x]` pronta · `[P]` pode rodar em paralelo (não compila) · `[S]` serializada (cargo, `-j1`, um por vez) · `[WA]` só valida com WhatsApp real.

## [x] T1 — Mapear chamadores de `audio_level` e padrão `ffmpeg_gen` · scout · [P]
- Entrega: lista de chamadores de `audio_level` (esperado: só `stickers/mod.rs` + testes de `convert.rs`), trecho do bloco `if Kind::Video && sticker_sound` em `mod.rs` (~336–380) e como `ffmpeg_gen` gera fixtures.
- Pronto: relatório curto com arquivo:linha. Nada editado.
- Dep.: nenhuma.

## [x] T2 — `convert.rs`: `audio_level` em ms + `diverge` · worker · [P] com T3 só se arquivos diferentes (aqui o mesmo arquivo → T2 antes de T3)
- Entrega: `audio_level` devolve `(pico, rms, dur_ms)` (hoje trunca em s); `pub fn diverge(declared_s: u32, real_ms: u32) -> bool` = `|declared*1000 − real| > 300`. Ajustar o teste existente de `audio_level` e o chamador em `mod.rs` (formatar ms → s com 1 casa, sem mudar a lógica de "som mudo").
- Testes: `diverge` — 9000 ms vs 9 s ok; 9000 vs 10 s diverge; 10100 vs 10 s ok; fronteira 300 ms (ok) / 301 ms (diverge).
- Pronto: código escrito (compilação só em T6).
- Dep.: T1.

## [x] T3 — `convert.rs`: `probe_ogg`, `SrcInfo`, `parse_src`, `probe_source` · worker
- Entrega:
  - `pub async fn probe_ogg(ogg:&[u8]) -> Option<u32>` — `ffprobe -i pipe:0 -show_entries format=duration` (ms, duração do container).
  - `pub struct SrcInfo { video_ms: Option<u32>, a_codec: Option<String>, a_rate: Option<u32>, has_audio: bool }`.
  - `pub fn parse_src(&str) -> SrcInfo` (pura).
  - `pub async fn probe_source(bytes:&[u8]) -> Option<SrcInfo>` — ffprobe no memfd (`MemFile::path()`), `-show_entries stream=codec_type,codec_name,sample_rate:format=duration`; `None` = ffprobe falhou (≠ `has_audio=false`).
- Testes: `parse_src` com saída fixa (com áudio, sem áudio, vazio); `probe_ogg` e `audio_level` com Ogg gerado por ffmpeg `lavfi` (padrão `ffmpeg_gen`; 9,0 s e 10,8 s; duração ±300 ms).
- Pronto: código + testes escritos.
- Dep.: T2 (mesmo arquivo).
- `extract_audio` **não muda**.

## [x] T4 — `stickers/mod.rs`: linhas Debug `figurinha_som` e `som_duracao_diverge` · worker
- Entrega: no bloco de vídeo com `sticker_sound`, antes da extração chamar `probe_source`; depois da extração, com o Ogg, `probe_ogg` + `audio_level`; uma linha Debug `figurinha_som`: `vídeo X,X s; ogg decodificado Y,Y s; container Z,Z s; cap C; declarado C; N bytes; origem a_codec/a_rate; faixa sim|não|sondagem-falhou`. Se `diverge(cap, dur_ms)` → segunda linha `som_duracao_diverge` com os mesmos números.
- Restrições: **só números** (P4: sem áudio, sem nome de arquivo); `Sound::New(ogg, cap)` e `AudioOptions.duration_seconds` inalterados (envio idêntico); ffprobe fora do `SEM`.
- Pronto: código escrito; diff mostra que nada do que vai ao WhatsApp mudou.
- Dep.: T3.

## [x] T5 — Revisão do diff contra constituição e plano · principal · [P]
- Entrega: conferir P1 (nada novo é enviado), P4 (log só números), envio idêntico, `help.rs`/bio **não** mudam.
- Pronto: diff revisado, ajustes pedidos aos workers se houver.
- Dep.: T4.

## [x] T6 — Verificação: fmt, clippy, test · principal · [S]
- Entrega: `cargo fmt`; `cargo clippy -j1 -- -D warnings`; `cargo test -j1` — um de cada vez, só no repo principal.
- Pronto: tudo verde (reportar a saída real se falhar e corrigir).
- Dep.: T5.

## [x] T7 — Commit e push · principal · [S]
- Entrega: dois commits em `main`: (a) `docs: specs 011–014 + planos` (inclui este `tasks.md`; **sem** `ideias/`); (b) `feat(014): diagnóstico do som da figurinha (fase A)`. `git fetch` antes; push fast-forward; conferir que o diff não tem `*.db`, `session/`, `.env`, cookies.
- Dep.: T6.

## [x] T8 — Build release · principal · [S]
- Entrega: `cargo build --release -j1` no repo principal; confirmar que `target/release/silicon` é do código atual; avisar "build pronto" (o dono roda `deploy.sh`).
- Dep.: T7.

## [x] T9 — Fechamento: vault e próximo prompt · principal · [P]
- Entrega: atualizar `02-Projetos/Silicon/projeto.md` (estado, decisões e por quê, próximos passos) e o diário `03-Rotina/Diario/2026-12-06.md`; rodar `/gerar-prompt implementacao` para a tarefa [2/4] (spec 011).
- Dep.: T8.

## T10 — [WA] Reproduzir o caso e ler o log · dono
- Entrega: o dono manda um vídeo de 9–11 s com `/figurinha` depois do deploy e lê `figurinha_som` / `som_duracao_diverge` no Debug (critério de aceite 2). Define a causa e libera (ou não) a fase B.
- Dep.: T8 + deploy. Fora desta sessão.

## Ordem e paralelismo
`T1` → `T2` → `T3` → `T4` → `T5` → `T6` → `T7` → `T8` → `T9`; `T10` depois.
- Paralelo (sem build): T1 e a leitura inicial; T5 e o início de T9 (rascunho das notas do vault).
- T2→T3→T4 são sequenciais por tocarem `convert.rs` e depender das assinaturas; nenhum deles compila.
- Serializados (cargo `-j1`, um por vez): T6, T7 (fmt antes do commit), T8.
- Fase B (declarar duração real; regravar o Ogg em memfd com `-flush_packets`/`-page_duration` e revalidar): **fora** destas tarefas; só após T10 e OK do dono.
