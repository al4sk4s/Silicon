# Plano 015 — Twitter/X (o COMO)

Status: plano (2026-12-06) · Spec: `specs/015-twitter/spec.md` · Constituição v1.1.0 · sem crate nova, sem tocar `whatsapp-rust`.

## Decisão tomada (2026-12-06)
1. **`t.co` fora do escopo (confirmado pelo dono).** O projeto não tem crate HTTP e a RF3 pede resolver o redirect antes de validar. Opções: (a) tirar `t.co` (link curto raro em grupo; quem cola costuma colar `x.com`); (b) `curl --max-redirs 0 -sI` via `Command`, que adiciona dependência de binário no servidor. **Proposta: (a)**; a RF3 sai da spec e `t.co` cai em "link não suportado". Confirmar.

## Medido no servidor (2026-12-06, yt-dlp 2026.12.06, gallery-dl 1.32.21)
- yt-dlp tem extrator `twitter` e usa **guest token, sem login**; tweet só de texto: `ERROR: [twitter] 20: No video could be found in this tweet`.
- gallery-dl tem extrator `twitter`; tweet sem mídia: `No results for <url>` (sem erro, saída vazia).
- Não medido: tweet com vídeo/foto real e tweet sensível/protegido (sem ID público confiável à mão): capturar o stderr de login no primeiro `[WA]` e virar fixture.

## Módulos tocados
- **`download/mod.rs`:** `Platform::Twitter` (`name()` = `"twitter"`); frases de `BAD_HOST`/`NO_URL` (5 variações, 9 linhas em `mod.rs:62-66`) citam Twitter/X; sem variante nova: tweet sem mídia usa `NotFound`.
- **`download/url.rs`:** `validate`: `twitter.com`, `x.com` → `Twitter`. Embeds `fixupx.com`, `fxtwitter.com`, `vxtwitter.com`, `fixvx.com` → `Twitter` **e a URL devolvida é reescrita** para `https://x.com<caminho>` (só path+query; o host de embed nunca é buscado). A reescrita acontece depois da checagem de charset/IP/subdomínio já existente, com o mesmo `is(d)` (nunca sufixo solto). Testes: bons (`x.com`, `twitter.com`, `mobile.twitter.com`, 4 embeds), maus (`x.com.evil.io`, `notx.com`, `fakex.com`, `twitter.com@evil.com`, `fixupx.com.evil.io`), e a reescrita.
- **`download/ytdlp.rs`:** `build_args`/`build_audio_args` já servem (TikTok/Instagram/Facebook: `-f` padrão, teto 100 MB); nada por plataforma além do que existe. `classify`: acrescentar `"no video could be found"` (→ `NotFound`, cai no gallery-dl como hoje) e, para `Twitter`, os trechos de login do X (`"nsfw"`, `"protected"`, `"age-restricted"`, `"authenticate"`) em `LoginRequired` **antes** de `NotFound`; os reais confirmar no `[WA]`.
- **`download/gallery.rs`:** `Platform` já é parâmetro e o cookie vem de `cookies::path`; conferir se o gallery-dl recebe `--cookies` para `Twitter` (mesmo código das outras) e que **só o tweet do link** é pedido (sem `--range` extra; o extrator `twitter` com URL de status já devolve só aquele tweet; evitar `-o retweets/quoted`, padrão desligado). Saída vazia + yt-dlp `NotFound` = `DlError::NoMedia` (hoje vira `NotFound`/mensagem genérica) só para Twitter.
- **`download/handle.rs`:** GIF do X: o yt-dlp devolve mp4 sem áudio curto. Marcar `gif_playback` quando `plat == Twitter` e o vídeo não tem faixa de áudio (reusa `probe_codecs`, já chamada em `ensure_compatible`). `shortcut:` vídeo mudo curto de tweet vira loop mesmo se não for GIF; aceitável, reavaliar se confundir. Debug `baixar_tw_ok` (tipo, bytes) e `baixar_tw_recusa` (motivo; sem usuário/URL).
- **`audio.rs`:** nada (usa `url::validate`; `Twitter` entra sozinho). Teste `pick` com link de `x.com`.
- **Cookies/painel:** `config.rs` `cookies_key` aceita `twitter` (e o teste `cookies_status_roundtrip`); `cookies.rs` `json_to_netscape`: `Twitter => "x.com"` (**o cookie de login do X vale em `.x.com` e `.twitter.com`; gravar ambos os domínios no netscape** para o yt-dlp achar nos dois hosts) + teste; `panel/pages/downloader.rs` `PLATS` ganha `Twitter` (`[(…); 4]`) com o aviso "a conta do cookie pode ser sinalizada pelo X; use conta secundária" (escapado; nunca exibir cookie).
- **`help.rs`:** `CMDS` `baixar` e `audio` citam Twitter/X; `NOVIDADES` ganha a linha; bio ≤ 2048 (teste existente). Avisar o dono: `/updatedc`.
- **Sem tocar:** `Cargo.toml`, sessão do WhatsApp, constituição, `state.rs`, `wa.rs`.

## Riscos e mitigação
- **SSRF:** reescrita de embed usa só path; `t.co` fora. Host validado antes de qualquer processo filho (como hoje; `--` antes da URL).
- **Conta do cookie bloqueada pelo X:** opcional, aviso no painel, sem cookie por padrão.
- **yt-dlp quebra com mudança do X:** atualizar com `sudo yt-dlp -U` (padrão do projeto); erro vira "não achei"/"login" sem travar.
- **Álbum de fotos depende do gallery-dl sem login:** medir no `[WA]`; se o X exigir login para foto, a mensagem de login já orienta (cookie no painel).
- **Privacidade (P6):** só o tweet do link; sem texto/legenda; log sem URL, sem `@usuário`.
- **P8:** mesmas travas (`dl_limit`, `dl_sem`, atraso 1–2 s).

## Config
Nada novo em config; cookie `twitter` opcional (padrão: ausente).

## Estratégia de teste
- `cargo test`: `validate` (bons/maus/reescrita), `classify` com stderrs do yt-dlp/gallery-dl (incl. `No video could be found`), `cookies_key("twitter")`, `json_to_netscape` Twitter (domínios `x.com` e `twitter.com`), `PLATS`, `pick` do `/audio` com `x.com`, teste do script falso do yt-dlp com `Platform::Twitter`, bio ≤ 2048.
- Só `[WA]`: vídeo; GIF em loop; 4 fotos em álbum; tweet só de texto (recusa); sensível sem/com cookie; `/audio` de tweet; link de embed; capturar o stderr real de login para fixture.
