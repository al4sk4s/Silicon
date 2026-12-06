# Spec 013 — `/audio`: só o áudio de links, vídeos e áudios

Status: **implementada (2026-12-06); falta validar no [WA]** · Depende de: 004-downloader, 009, 011 (documentos), 012 (YouTube), 008 (ajuda)

## Por quê
Pegar só o som (música de um Reel/TikTok/YouTube, fala de um vídeo) sem baixar o vídeo inteiro e sem app de terceiros.

## Histórias
- `/audio <link>` de YouTube, TikTok, Instagram ou Facebook → o bot manda **só o áudio**, tocável no chat.
- **Respondo** uma mensagem com link usando `/audio` → mesmo resultado.
- Respondo um **vídeo** do chat com `/audio` → extrai o áudio dele.
- Respondo um **áudio, nota de voz ou documento** (mp3/m4a/ogg/wav/mp4...) com `/audio` → reenvia convertido como áudio tocável.
- Fonte sem áudio, tipo não suportado ou grande demais → 1 linha com o motivo.

## Requisitos funcionais
- **RF1 Entrada:** `/audio <link>` ou resposta (citação) a mensagem com link ou mídia (vídeo, áudio, nota de voz, documento). Prioridade: link na mensagem vence mídia (igual ao `/baixar`). "Menção" = responder à mensagem.
- **RF2 Fontes de link:** todas as plataformas do `validate` do `/baixar` (YouTube, TikTok, Instagram, Facebook) **e qualquer plataforma nova que entrar na lista no futuro** (uma só lista de domínios, compartilhada). Link só de foto/carrossel sem vídeo → recusa "sem áudio".
- **RF3 Download:** `yt-dlp -f bestaudio/best -x` quando possível (não baixa o vídeo); cookies/idade/login como no `/baixar` (YouTube: RF5 da spec 012). Teto 500 MB, sem limite de duração; mesmas travas (limite/min, semáforo, timeout, tempdir 0600, `--`, sem shell).
- **RF4 Conversão:** saída **MP3 128 kbps** via ffmpeg (sempre reencoda, mesmo se já for mp3: simples; trocar por `-c:a copy` se pesar). Tag do título/artista só se o yt-dlp fornecer; sem capa embutida.
- **RF5 Mídia do chat:** vídeo/áudio/nota de voz/documento citado: baixa do WhatsApp (decifra), ffmpeg `-vn` → mp3. Detecção de documento: mimetype com extensão de reserva (mesma função da spec 011, `mp3 m4a aac ogg opus wav flac mp4 mov webm mkv`). Vídeo para ffmpeg em memfd, sem tocar o disco.
- **RF6 Envio:** `audioMessage` normal (**não** PTT/nota de voz), mimetype `audio/mpeg`. Se passar do limite de áudio do WhatsApp (valor a medir no [WA], palpite ~100 MB), vai como **documento** `.mp3` com 1 linha avisando.
- **RF7 Falhas:** variações já existentes (link ruim, não encontrado, login necessário, ocupado, tempo esgotado) + "sem áudio", "tipo não suportado", "grande demais". Sem nova tentativa.
- **RF8 Debug:** `audio_ok` (origem link/chat, bytes, segundos), `audio_recusa` (motivo); sem URL completa, sem nome de arquivo.
- **RF9 Ajuda:** `/help audio` com exemplos curtos; `CMDS` e `NOVIDADES` (bio ≤ 2048) em `src/help.rs`; alias `/mp3`? **não** (nada que ninguém pediu).

## Não funcionais
- **P1/P2/P3:** só em chat `comando`, só responde a quem chamou, nunca inicia.
- **P7:** sem crate nem binário novo (yt-dlp, ffmpeg, ffprobe já existem).
- **RAM:** arquivo entra em memória no upload (como o `/baixar`); mp3 de 2 h ≈ 115 MB é tranquilo.

## Fora do escopo
- Reconhecer música (Shazam), cortar trechos, escolher bitrate/formato, legenda/letra.
- Entregar link temporário (mrrow.com.br) para arquivos enormes (fase futura, ver spec 012).
- Nota de voz (PTT) como saída.

## Critérios de aceite
1. `parse_cmd` testado: `/audio <link>`, `/audio` sozinho respondendo, `/audio` sem nada (orienta em 1 linha).
2. Link de YouTube/TikTok/Instagram → mp3 tocável; vídeo citado → mp3; doc `.m4a`/`.mp4` → mp3; nota de voz → mp3.
3. Vídeo mudo → "sem áudio"; PDF → "tipo não suportado".
4. Acima do limite de áudio → documento `.mp3`; > 500 MB recusa.
5. `cargo fmt`, `clippy -D warnings`, `cargo test` verdes; bio ≤ 2048.

## Perguntas em aberto
- Limite real de `audioMessage` no WhatsApp e RAM: medir no [WA].
