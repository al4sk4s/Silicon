# Spec 011 — Mídia enviada como documento (`/figurinha` e `/baixar`)

Status: **decisões aprovadas pelo dono em 2026-12-06; falta aprovar o texto** · Depende de: 002, 004-figurinhas-animadas, 004-downloader, 009

## Por quê
Quem manda "sem compressão" no WhatsApp envia foto, vídeo e GIF como **documento**. Hoje
`/figurinha` e `/baixar` só olham `imageMessage`/`videoMessage`, então esses arquivos são ignorados.

## Histórias
- Respondo um **documento** GIF, imagem (JPG/JFIF/PNG/WebP) ou vídeo (mp4/mov/webm/mkv) com `/figurinha` → recebo a figurinha (estática ou animada), igual a mídia normal.
- Respondo um documento de vídeo/foto/GIF com `/baixar` → o bot reenvia como **mídia normal** (vídeo, foto ou GIF com preview e reprodução no chat).
- Respondo um documento de outro tipo (pdf, zip, áudio...) → uma linha dizendo que o tipo não é suportado (áudio fica para a spec do `/audio`).

## Requisitos funcionais
- **RF1 Fonte:** além de imagem/vídeo, aceita `documentMessage` citado (ou a própria mensagem, se o comando vier na legenda), também dentro de envelopes (view-once/ephemeral já tratados).
- **RF2 Detecção:** pelo `mimetype`; se vier genérico (`application/octet-stream`) ou vazio, cai para a **extensão** do `fileName` (case-insensitive). Lista: `gif`; `jpg jpeg jfif png webp`; `mp4 mov webm mkv`.
- **RF3 `/figurinha`:** mesmo pipeline de hoje (estática WebP 512x512 ≤ 100 KB; animada 10 s, 512x512, som da spec 005). GIF e vídeo em documento são tratados como vídeo. Só muda de onde vem o arquivo.
- **RF4 `/baixar` com documento:** sem link na mensagem, mas com documento aceito citado → baixa o arquivo e reenvia como `videoMessage`/`imageMessage`. GIF vira vídeo com `gif_playback` (conversão ffmpeg para mp4 H.264/AAC, igual ao pipeline do downloader). Se a mensagem citada tiver link **e** documento, o link vence (comportamento atual).
- **RF5 Tamanho:** mesmo teto do `/baixar` (`MAX_VIDEO`/limites atuais). Acima: recusa com 1 linha. Foto > 16 MB: recusa.
- **RF6 Falhas:** tipo não suportado, grande demais ou download/decifra falhou → 1 linha curta. Sem nova tentativa.
- **RF7 Ajuda:** `/help figurinha` e `/help baixar` e `NOVIDADES` (bio) citam documentos.
- **RF8 Debug:** `doc_aceito` (mime/ext, bytes) e `doc_recusado` (motivo); sem nome do arquivo nem conteúdo (P4).

## Não funcionais
- **P1/P2/P3:** só responde a quem chamou, em chat `comando`; nunca inicia.
- **P4:** nada da mídia vai a disco além do tempdir já usado pelo `/baixar`; vídeo p/ ffmpeg continua em memfd.
- **P7:** sem crate nem binário novo (ffmpeg/ffprobe já existem).

## Fora do escopo
- Áudio como documento (vai para a spec do `/audio`).
- Documentos de PDF/zip/office; imagem animada APNG/AVIF; envio de documento de volta.

## Critérios de aceite
1. `/figurinha` em doc `.gif`, `.jfif`, `.png`, `.mp4` → figurinha correta (teste com fixtures por mimetype e por extensão).
2. `/baixar` em doc `.mp4` e `.jpg` → mídia normal; em `.gif` → vídeo gif; em `.pdf` → recusa.
3. Doc com mimetype `application/octet-stream` e nome `x.JFIF` é aceito.
4. Doc acima do teto → recusa em 1 linha, nada baixado além do necessário.
5. `cargo fmt`, `clippy -D warnings`, `cargo test` verdes; `/help` e bio ≤ 2048.

## Perguntas em aberto
- Teto exato de documento para `/figurinha` (vídeo de 100 MB em memfd): medir no [WA].
