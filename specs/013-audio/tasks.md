# Tarefas 013 — `/audio`

Spec: `spec.md` · Plano: `plan.md`. Texto da spec tratado como aprovado (dono pediu a 013 desde o início, 06/12/2026). `libmp3lame` conferido no ffmpeg local e no servidor (plano B AAC/.m4a não é necessário; o probe no boot segue como guarda).

Contrato de nomes (para os workers em paralelo):
- `ytdlp::build_audio_args(url, out_dir, cookies: Option<&Path>) -> Vec<String>` e `ytdlp::fetch_audio(url, plat, cookies_dir, tmp, timeout) -> Result<Fetched, DlError>` (arquivo `a.*` no tmp).
- `audio::parse_cmd(text) -> Option<&str>` (só `/audio`), `audio::handle(ctx, st, sent, arg)`.
- `audio::AudioErr { Usage, NoAudio, Unsupported, TooBig }` com `reply()`.

Legenda: **S** scout · **W** worker (edita, não compila nem commita) · **P** principal (compila, integra, commita) · `∥` paralelo (sem cargo) · `▣` serializado (cargo `-j1`) · `[WA]` só com WhatsApp real.

## Onda 0 — Reconhecimento
- [x] **T1 (S)** Assinaturas de `ytdlp`, `handle`, `docs`, `wa`, `stickers::memfd`, `help`, probe do ffmpeg. Pronto: nota ao principal.

## Onda 1 — Peças independentes (∥, arquivos diferentes)
- [x] **T2 (W ∥)** `download/ytdlp.rs`: `build_audio_args` (`-f bestaudio/best`, `-x`, `--no-playlist`, `--max-filesize 500M`, `--no-cache-dir`, `-o <tmp>/a.%(ext)s`, cookie se houver, `--` antes da URL) e `fetch_audio`; `run` parametrizado pelo prefixo do arquivo (`v.`+`.mp4` × `a.`) sem duplicar. Testes: args, `fetch_audio` com script falso. · dep: T1
- [x] **T3 (P)** `src/audio.rs`: `parse_cmd`, `AudioErr`, `pick` (pura), `to_mp3` (ffmpeg, entrada por memfd/arquivo, saída em arquivo no tmp, `-vn -map 0:a:0 -c:a libmp3lame -b:a 128k`; sem áudio → `NoAudio`), `from_link`, `from_chat`, `send` (áudio ≤ `MAX_AUDIO`, senão documento `.mp3`), Debug `audio_ok`/`audio_recusa`. Testes: `parse_cmd`, `pick`, conversão com fixtures `lavfi`. · dep: T2
- [x] **T4 (P)** `wa.rs` (despacho ao lado do `/baixar`, `owner_only` inclui `/audio`) e `main.rs` (`mod audio`). · dep: T3

## Onda 2 — Build e teste (▣)
- [x] **T5 (P ▣)** `cargo fmt`; `clippy -j1 -- -D warnings`; `cargo test -j1`. · dep: T4

## Onda 3 — Ajuda
- [x] **T6 (W ∥)** `src/help.rs`: `CMDS` `audio` (sem alias) e `NOVIDADES`; bio ≤ 2048. · dep: T4
- [x] **T7 (P ▣)** fmt, clippy, test. · dep: T5, T6

## Onda 4 — Fechamento (P)
- [x] **T8 (P)** Marcar `[x]`; spec → "implementada"; diff sem segredos (`ideias/` fora); commit + push fast-forward. · dep: T7
- [x] **T9 (P ▣)** `cargo build --release -j1`; avisar "build pronto" + `/updatedc`. Deploy a pedido (senha do sudo na hora). · dep: T8
- [x] **T10 (P)** `projeto.md` + diário do vault; `/gerar-prompt` (validacao-wa). · dep: T9

## Só no WhatsApp real `[WA]`
- [ ] **T11 [WA]** `/audio <link>` YouTube, TikTok, Instagram, Facebook → mp3 tocável (não nota de voz).
- [ ] **T12 [WA]** Responder a vídeo / áudio / nota de voz / documento `.m4a` ou `.mp4` com `/audio` → mp3.
- [ ] **T13 [WA]** Vídeo mudo → "sem áudio"; PDF/imagem → "tipo não suportado".
- [ ] **T14 [WA]** Medir limite real de `audioMessage` (acima → documento `.mp3`) e RAM/tempo com arquivo grande.

## Paralelismo
- T2 ∥ trabalho do principal em T3 (contrato de nomes acima); T6 ∥ T5.
- Cargo `-j1`: T5 → T7 → T9, um por vez; nenhum worker roda cargo.
