# Plano 013 — `/audio` (o COMO)

Status: plano (2026-12-06) · Spec: `specs/013-audio/spec.md` · Constituição v1.1.0 · whatsapp-rust `eeb24da` (pin fixo).
**Ordem:** implementar depois da 011 (`docs::classify_doc`) e da 012 (`Platform::YouTube`, `MAX_TOTAL` 500 MB, timeout maior).

## Decisões a confirmar
1. **Módulo novo `src/audio.rs`** (parse, fluxo e envio), em vez de crescer `download/handle.rs` (744 linhas). Ele reaproveita de `download`: `url::validate`, `ytdlp`, `cookies_dir`, `DlError`.
2. **yt-dlp com `-x`:** para sair mp3 direto do yt-dlp seria `--audio-format mp3` (usa o ffmpeg dele), mas o spec manda ffmpeg do Silicon fazer a conversão final. Plano: `yt-dlp -f bestaudio/best -x` (sem `--audio-format`, mantém o codec original `m4a/opus`) e **o Silicon converte** com o mesmo `ffmpeg` (padrão do projeto, `-vn -c:a libmp3lame -b:a 128k`). Se o arquivo já for mp3, copia (`-c:a copy`). Confirmar.
3. **Limite de áudio do WhatsApp** (palpite ~100 MB; **a medir [WA]**): constante `MAX_AUDIO`. Acima → `documentMessage` `.mp3`.

## Fatos da lib (lidos em `src/media.rs`, `wacore/src/download.rs`)
- `whatsapp_rust::media::audio_message(upload, AudioOptions)`: `mimetype` (padrão `audio/ogg; codecs=opus`; aqui `audio/mpeg`), `duration_seconds`, `ptt = Some(false)`, `context_info`, `waveform` (só nota de voz). Já usado em `stickers/mod.rs` para o som da figurinha.
- `AudioMessage` e `DocumentMessage` implementam `Downloadable`; `ctx.client.download(dl, DownloadLimits)` serve para vídeo/áudio/nota de voz/documento citados.
- `document_message(upload, DocumentOptions{mimetype, file_name, caption, context_info})` para o caso > limite.

## Módulos tocados
- **`src/audio.rs` (novo):**
  - `pub fn parse_cmd(text) -> Option<&str>`: `/audio` (sem alias `/mp3`), mesmo estilo de `download::handle::parse_cmd`.
  - `enum Src { Link(Platform, String), Chat(Kind, wa::Message) }` e `fn pick(arg, quoted) -> Result<Src, AudioErr>` (pura): link do argumento ou do texto citado vence;
    senão mídia citada: `video_message`, `audio_message`, `document_message` com `classify_doc` ∈ `Video|Audio|Gif`; imagem/PDF/etc → `AudioErr::Unsupported`;
    nada → `AudioErr::Usage` ("Uso: /audio <link> ou responda a um vídeo/áudio").
  - `async fn from_link(...)`: `ytdlp::fetch_audio` (abaixo) → arquivo de áudio no tempdir → `to_mp3`.
  - `async fn from_chat(...)`: `download()` com `DownloadLimits` (teto 500 MB para áudio/vídeo/doc; confere `file_length` antes) → `to_mp3(bytes)` com **memfd** (vídeo nunca toca o disco).
  - `pub async fn to_mp3(...)` em **`src/stickers/convert.rs`**? Não: mover a mínima parte reutilizável (`run` do ffmpeg e `MemFile`) exigiria tornar públicos. Escolha: `audio.rs` chama o ffmpeg com seu
    próprio `Command` (padrão de `ensure_compatible`), entrada por `/proc/self/fd/N` (memfd, pub em `stickers::memfd`) ou por arquivo do tempdir, **saída para arquivo no tempdir** (mp3 precisa de seek para o cabeçalho Xing correto; pipe não),
    `-vn -map 0:a:0 -c:a libmp3lame -b:a 128k -id3v2_version 3`, timeout proporcional (`duração × 0,05` ou 10 min fixo; medir [WA]). Sem faixa de áudio (`-map 0:a:0` falha) → `AudioErr::NoAudio`.
  - **Semáforos/limite:** o mesmo `dl_limit` (por minuto) e `dl_sem` do `/baixar` (um download por vez), e um `Semaphore(1)` de ffmpeg de vídeo compartilhado (`stickers::convert::SEM` hoje privado): para não competir com figurinha, `audio.rs` usa o seu próprio `Semaphore(1)` e **nunca roda em paralelo com `/figurinha`** só pela ordem do despacho — `shortcut:` aceitar 2 ffmpeg simultâneos (figurinha + audio) no servidor de 6 pessoas; reavaliar se a CPU sofrer.
  - `async fn send(...)`: `upload(bytes, MediaType::Audio)` + `audio_message(up, AudioOptions{mimetype: "audio/mpeg", duration_seconds, ptt: Some(false), context_info: quote})`; se `bytes.len() > MAX_AUDIO` → `MediaType::Document` + `document_message` (`file_name: "audio.mp3"`, `caption` de 1 linha). Reação inicial e atraso P8 iguais ao `/baixar`.
  - Respostas: reaproveita `DlError::reply()` (link ruim, não achou, login, ocupado, tempo) + `AudioErr::{Usage, NoAudio, Unsupported, TooBig}` com 1 linha cada.
  - Debug `audio_ok` (origem link|chat, bytes, segundos) e `audio_recusa` (motivo); sem URL completa nem nome de arquivo.
- **`src/download/ytdlp.rs`:** `pub async fn fetch_audio(url, plat, cookies_dir, tmp, timeout) -> Result<Fetched, DlError>` e `build_audio_args(...)`: `-f bestaudio/best`, `-x`,
  `--no-playlist`, `--max-filesize 500M`, `--no-cache-dir`, `-o <tmp>/a.%(ext)s`, `--`. O cookie e a cópia 0600 são o mesmo código de `run`: **extrair a preparação (cookie→args→spawn→classify)** de `run`
  para uma fn comum que recebe os `args`; `fetch` e `fetch_audio` só diferem no `build_args*` e no filtro do arquivo (`v.*.mp4` × `a.*`). Mudança mínima: parametrizar `run` por `args_builder`, sem duplicar.
- **`src/wa.rs`:** despacho do `/audio` ao lado do `/baixar` (mesmo atraso `pick_delay`, `owner_only` inclui `/audio`), 6 linhas.
- **`src/download/mod.rs`:** nada além do que a 012 já fez; `DlError` compartilhado.
- **`src/docs.rs`:** `classify_doc` já tem `DocKind::Audio` (criado na 011).
- **`src/help.rs`:** `CMDS` ganha `audio` (curta + `/help audio` com exemplos, sem alias), `NOVIDADES` (bio ≤ 2048; `in_bio: true`). Avisar o dono para `/updatedc`.
- Sem tocar: `Cargo.toml` (**sem crate nova**; libmp3lame precisa estar no ffmpeg do servidor — checar no probe do boot), `state.rs`, painel, sessão.

## Riscos e mitigação
- **ffmpeg sem libmp3lame:** probe barato no boot (`ffmpeg -encoders | grep libmp3lame`), erro claro `Missing`. Plano B documentado: AAC em `.m4a` (decisão do dono, se faltar).
- **RAM/CPU:** mp3 128 kbps ≈ 1 MB/min; entrada de vídeo grande vai em memfd (pico = vídeo na RAM). Teto 500 MB na entrada e na saída; `file_length` conferido antes do download.
- **Direitos autorais/uso:** uso privado de 6 amigos; sem armazenamento (P4: tempdir apagado, memfd). Constituição ok.
- **Idade/login do YouTube:** igual 012 (cookie opcional). Mesma mensagem.
- **P8:** 1 mensagem por comando; upload longo sem rajada.

## Estratégia de teste
- `cargo test`: `parse_cmd` (`/audio`, `/AUDIO x`, `/audios` não casa); `pick` (link no argumento vence mídia; link no texto citado; vídeo/áudio/ptt/doc `.m4a`; imagem → Unsupported; nada → Usage);
  `build_audio_args` (`-x`, `--no-playlist`, `--` antes da URL); conversão com fixtures geradas por ffmpeg `lavfi` (padrão `ffmpeg_gen`): vídeo com áudio → mp3 ≈ duração; vídeo mudo → `NoAudio`;
  m4a e ogg → mp3; mp3 → cópia; `fetch_audio` com o script falso do `ytdlp` (padrão `fake`).
- Só [WA]: mp3 toca no chat (não como nota de voz); limite real de `audioMessage` e RAM; YouTube/TikTok/Instagram/Facebook; documento `.mp3` acima do limite.
