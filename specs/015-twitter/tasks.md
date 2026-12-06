# Tarefas 015 — Twitter/X

Spec: `spec.md` · Plano: `plan.md`. Legenda: **P** principal · `▣` cargo `-j1` · `[WA]` só com WhatsApp real.

- [x] **T1 (P)** `Platform::Twitter`, frases de `BAD_HOST` (`mod.rs`); `validate` + reescrita de embed (`url.rs`) com testes.
- [x] **T2 (P)** `classify`: "no video could be found" → `NotFound` (`ytdlp.rs`) + teste.
- [x] **T3 (P)** Cookies: `cookies_key("twitter")`, `json_to_netscape` aceita `x.com` e `twitter.com`, `PLATS` do painel.
- [x] **T4 (P)** GIF do X (mp4 sem áudio) → `gif_playback`; Debug `baixar_tw_ok`.
- [x] **T5 (P)** `help.rs`: `baixar`, `audio`, `NOVIDADES`.
- [x] **T6 (P ▣)** fmt, clippy `-j1 -D warnings`, test `-j1`.
- [ ] **T7 (P)** commit + push; `cargo build --release -j1`; deploy; vault + diário.

## `[WA]`
- [ ] **T8** Vídeo de tweet; GIF em loop; 4 fotos em álbum; tweet só de texto (recusa); sensível sem/com cookie (capturar stderr real de login); `/audio` de tweet; link `fixupx.com`; `t.co` recusa.
- [ ] **T9** Trocar o link de teste do cookie `twitter` no painel (`PLATS`) por um tweet com vídeo real (o atual é provisório).
