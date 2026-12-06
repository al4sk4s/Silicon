# Plano 012 — `/baixar` com YouTube e opção de qualidade (o COMO)

Status: plano (2026-12-06) · Spec: `specs/012-youtube/spec.md` · Constituição v1.1.0 (sem emenda) · whatsapp-rust `eeb24da` (pin fixo).

## Decisões a confirmar
1. **Subir `MAX_TOTAL` de 100 MB para 500 MB vale para todas as plataformas** (spec RF4), então o `gallery-dl`
   (`--filesize-max 100M`, soma > 100 MB → `TooBig`) **não muda**: fotos continuam em 100 MB. Só o caminho do yt-dlp sobe. Confirmar.
2. **RAM:** `build_video` faz `tokio::fs::read` do arquivo inteiro + o `upload()` da lib guarda em memória; 500 MB ≈ pico de 1–1,5 GB.
   Proposta: subir o teto, **medir no servidor [WA]** (spec já prevê) e, se estourar, baixar `MAX_TOTAL`. Se a medição ruim, trocar por `upload_stream`
   é uma spec à parte. Confirmar se o servidor tem RAM (o dono sabe).
3. **Timeout:** hoje `dl_timeout_s` (padrão 120 s) para tudo. Vídeo de 500 MB não baixa em 2 min. Proposta: `timeout = dl_timeout_s + (MB estimado/…)` **sem config nova** —
   no YouTube usar `dl_timeout_s × 5` (padrão 600 s), nas outras plataformas igual a hoje; medir [WA] e ajustar a constante. Confirmar.

## Fatos do código (lidos)
- `url::validate` aceita só TikTok/Instagram/Facebook (host exato ou subdomínio real); `DlError::BadHost` tem 5 frases listando as 3 plataformas.
- `ytdlp::build_args(url, out_dir, cookies)`: `-f` com preferência H.264/AAC, `--no-playlist`, `--max-filesize 100M`, `--` antes da URL; saída `v.%(ext)s`, mesclada em mp4.
  `classify(stderr)`: `LoginRequired` antes de `NotFound`; live **não** é detectada hoje.
- `handle.rs`: `MAX_VIDEO` 64 MB (acima = documento, `as_document`), `MAX_TOTAL` 100 MB; `ensure_compatible` recodifica só se não for H.264+AAC (timeout fixo 120 s).
- Cookies: `cookies::path(dir, plat)` → `<dir>/<plat.name()>.txt`; `json_to_netscape` casa `Platform` → domínio; `Store::cookies_key` só aceita `tiktok|instagram` (config.rs:230);
  `panel/pages/downloader.rs` tem `PLATS: [(Platform, nome, url_exemplo); 2]` — Facebook **não** está lá (spec 009), YouTube entra.

## Módulos tocados
- **`src/download/mod.rs`:** `Platform::YouTube` (`name()` = `"youtube"`); `DlError::Live` (novo: "Não baixo transmissão ao vivo.") e texto de `TooBig` ajustado;
  as 5 frases de `BAD_HOST` e `NO_URL` passam a citar YouTube (teste `respostas_..._sao_5` segue válido).
- **`src/download/url.rs`:** `is("youtube.com") || is("youtu.be")` → `Platform::YouTube` (cobre `m.`, `music.`, `/shorts/`, pois `music.youtube.com` é subdomínio). `youtube-nocookie`/`youtubekids` ficam de fora.
  Testes: watch, youtu.be, shorts, music, `m.`; maus: `youtube.com.evil.io`, `notyoutube.com`, `youtu.be@evil.com`.
- **`src/download/handle.rs`:**
  - `parse_cmd` continua devolvendo o resto; novo `pub fn parse_opts(arg:&str) -> (Quality, &str)` (puro): primeiro token
    `best|1080|720|480` (sem caixa) → `Quality::{Best, H(u32)}`, resto = texto; sem opção → `Quality::H(720)`. Opção digitada depois do link não vale.
    A opção é lida **antes** de `url::first_url`; fora do YouTube é ignorada (sem erro).
  - `MAX_TOTAL` = 500 MB; `MAX_VIDEO` (64 MB → documento) ajustado para o limite real de vídeo do WhatsApp (~100 MB; pesquisado, medir [WA]) — decisão
    de aviso de 1 linha ("Passou do limite de vídeo, vai como arquivo" já existe em `build_video`).
  - Live: antes do download, `ytdlp::fetch` já falha com stderr contendo "live"/"is live" → `classify` ganha `DlError::Live` (e "premiere"/"will begin" → `Live`).
    `shortcut:` sem pré-checagem de `is_live` via `--dump-json` (custa 1 chamada extra); só usa o stderr do yt-dlp, que já recusa live por `--no-playlist`/formatos ausentes — validar [WA].
  - Debug `baixar_yt_ok` (bytes, altura) / `baixar_yt_recusa` (motivo; só host).
- **`src/download/ytdlp.rs`:**
  - `build_args(url, out_dir, cookies, plat, q: Quality)`: para `YouTube` troca o `-f` por
    `bv*[height<=N][vcodec^=avc1]+ba[acodec^=mp4a]/bv*[height<=N]+ba/b[height<=N]/b` (`Best`: sem `height<=`, mas com `-S "res,vcodec:h264"` para
    ordenar e `--max-filesize 500M` fazer o resto: se o melhor passa do teto, o yt-dlp pega o próximo que cabe — "desce de altura" sem laço no Rust). Demais plataformas: o `-f` atual.
    `--max-filesize` sobe para `500M` para todas.
  - `fetch(...)` ganha `q: Quality` e timeout vindo do chamador. `run` copia o cookie do `Platform` (YouTube usa `youtube.txt`) — **zero mudança**, já genérico.
  - `classify`: `login`/`sign in to confirm`/`age` → `LoginRequired` (YouTube diz "Sign in to confirm your age" e "confirm you're not a bot"; a frase de "bot" é `LoginRequired` também, com a mesma resposta).
- **`src/config.rs`:** `cookies_key` aceita `youtube` (1 linha + teste atual `cookies_status_roundtrip` troca o `is_err()` de youtube por `ok`).
- **`src/download/cookies.rs`:** `json_to_netscape` ramo `YouTube => "youtube.com"` (o filtro de domínio deve incluir `.google.com`? **não**: yt-dlp só precisa de `.youtube.com`; testar com cookie real [WA]).
- **`src/panel/pages/downloader.rs`:** `PLATS` ganha `(Platform::YouTube, "YouTube", "https://www.youtube.com/watch?v=...")`; texto de aviso (conta do cookie pode ser sinalizada; use conta secundária).
  Rotas do painel já são por `plat_of(name)` (genéricas).
- **`src/help.rs`:** `/help baixar` (sintaxe `best|1080|720|480`, exemplos, "teto 500 MB, acima de 100 MB vai como arquivo"), `NOVIDADES` (bio ≤ 2048). Avisar `/updatedc`.
- Sem tocar: `wa.rs` (despacho do `/baixar` já existe), `state.rs`, `Cargo.toml`.

## Riscos e mitigação
- **yt-dlp quebra com frequência no YouTube:** o boot já avisa yt-dlp > 60 dias; manutenção do dono (`pacman -Syu`). Mensagem `Other` em falha desconhecida.
- **Cookie do Google:** pode sinalizar a conta; aviso no painel + recomendação de conta secundária. Cookie nunca em log/painel (padrão atual: só status).
- **Pico de RAM/tempo** com 500 MB (decisões 2 e 3) e **serviço travado por download longo:** `dl_sem` já limita a 1 simultâneo; o semáforo fica preso até 10 min. Aceitável para 6 amigos; log `Busy` já existe.
- **Ban/uso excessivo no WhatsApp (P8):** 1 mensagem por comando; upload de 500 MB leva minutos — sem rajada.
- **Disco:** tempdir 0600 (`tempfile`) com até 500 MB; apagado ao fim (drop). Verificar espaço do `/tmp` do servidor.

## Estratégia de teste
- `cargo test`: `url` (tabela acima); `parse_opts` (`best <link>`, `1080 <link>`, `720`, `480`, só link, `4k <link>` = sem opção, opção depois do link ignorada);
  `build_args` (cada altura, `best`, `--no-playlist`, `--max-filesize 500M`, `--` antes da URL, opção ignorada fora do YouTube); `classify` com stderrs reais do YouTube
  (age gate, live, "Video unavailable"); `cookies_key("youtube")`; teste do script falso (`fake`, padrão existente) com `YouTube`.
- Só [WA]: Shorts, vídeo 720p normal, `best` ≥ 1080p, 100–500 MB como documento, > 500 MB recusa, age-gate com e sem cookie, RAM do servidor, timeout.
