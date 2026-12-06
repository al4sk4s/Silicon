# Plano 011 — Mídia enviada como documento (o COMO)

Status: plano (2026-12-06) · Spec: `specs/011-documentos/spec.md` · Constituição v1.1.0 · whatsapp-rust `eeb24da` (pin fixo).

## Decisão a confirmar
Nenhuma contra a constituição (sem rede nova, sem crate, sem binário novo).

## Fatos da lib (lidos em `wacore/src/download.rs`, `src/media.rs`)
- `wa::message::DocumentMessage` **já implementa `Downloadable`** (`impl_downloadable!`, `MediaType::Document`): o mesmo
  `ctx.client.download(&dyn Downloadable, DownloadLimits)` do vídeo/imagem serve. Campos: `mimetype`, `file_name`, `file_length`.
- Upload/envio de imagem e vídeo do `/baixar` já existem (`build_image`, `build_video`); `VideoMessage.gif_playback` existe no proto.
- `get_base_message()` já desembrulha ephemeral/view-once/**`document_with_caption`** (RF1 de graça).

## Módulos tocados
- **`src/docs.rs` (novo, ~40 linhas, compartilhado com a spec 013):**
  ```rust
  pub enum DocKind { Gif, Image, Video, Audio }
  pub fn classify_doc(mime: &str, file_name: &str) -> Option<DocKind>
  ```
  Ordem: `mime` conhecido (`image/gif`, `image/*`, `video/*`, `audio/*`) → tipo; se `mime` vazio ou
  `application/octet-stream` → extensão do `file_name` em minúsculas (`gif`; `jpg jpeg jfif png webp`; `mp4 mov webm mkv`;
  áudio `mp3 m4a aac ogg opus wav flac` já entra no enum para a 013, mas a 011 o recusa). `mime` conhecido-mas-fora-da-lista
  (`application/pdf`) → `None` (não cai para a extensão: mime manda quando é específico). Pura e testada.
  `shortcut:` `image/*` e `video/*` genéricos aceitos sem lista fechada; ffmpeg decide se decodifica.
- **`src/stickers/mod.rs`:**
  - `pick_source`: depois de `image_message`/`video_message`, tenta `base.document_message`; `classify_doc` → `Kind::Image`
    (Image) ou `Kind::Video` (Gif, Video); Audio/None → novo `SrcErr::Unsupported`. `Source` ganha `doc: bool`
    (para escolher o `Downloadable` e o teto).
  - `handle`: o `match src.kind` que escolhe `(max_plain, file_len, dl)` ganha o ramo `src.doc` →
    `src.media.document_message` com os **mesmos tetos** (`MAX_IMG` 10 MB / `MAX_VID` 32 MB). `SrcErr::Unsupported` →
    `reply("Esse tipo de arquivo não vira figurinha")` (1 linha); `NoMedia` segue com `USO_S`. Resto do pipeline
    (`make`, som, EXIF, `send_webp`) **intacto**: só muda de onde vem o `Downloadable`.
  - Debug `doc_aceito` (`mime`, `ext` de `file_name` só o sufixo, bytes) e `doc_recusado` (motivo). Nunca o nome inteiro (P4).
- **`src/download/handle.rs` (`/baixar` com documento):**
  - Em `handle`, onde hoje `url::validate(text)` falha com `NoUrl`: se a mensagem citada tem `document_message` aceito
    (`classify_doc` ∈ Gif/Image/Video) → `doc(ctx, st, sent, &chat, d)`; link **vence** (só entra aqui sem link). Audio/None → `fail(DlError::NoUrl)`
    mantém a mensagem atual de "cadê o link" **ou** nova linha "tipo não suportado" (áudio = spec 013): usar a nova linha só
    quando havia documento citado.
  - `doc(...)`: mesmos filtros do fluxo de link (limite/min, `ytdlp::ok()` **não** exigido, semáforo `dl_sem`, tempdir, reação).
    Baixa com `DownloadLimits` até `MAX_TOTAL` (teto do `/baixar`; foto > `MAX_IMAGE` → recusa 1 linha), grava em `tmp/d.<ext>`
    e reaproveita o que existe:
    - Image → `gallery::Item{ kind: Image }` → `send_items` (já cuida de foto única, thumbnail e `MAX_IMAGE`).
    - Video → `ytdlp::Fetched` → `ensure_compatible` → `send` (igual ao vídeo de link).
    - Gif → como Video, mas `ensure_compatible` é forçado (`needs_transcode` já vê `gif` ≠ h264) e o `VideoMessage` sai
      com `gif_playback = Some(true)`: `build_video` ganha um parâmetro `gif: bool` (único ponto novo no envio). GIF → mp4 sem áudio: aceito
      (`-an` implícito pelo codec ausente; teste com fixture).
  - `shortcut:` GIF grande recodificado pode passar do timeout de 120 s do `ensure_compatible`; mantém o limite (registrar no Debug se estourar).
- **`src/help.rs`:** `CMDS` (`figurinha` e `baixar`: citam documentos) e `NOVIDADES` (bio ≤ 2048, teste já existe). Avisar o dono para `/updatedc`.
- Sem tocar: `Cargo.toml`, `wa.rs` (o despacho de `/figurinha` e `/baixar` já existe), `state.rs`, painel.

## Riscos e mitigação
- **RAM:** `download()` carrega o documento inteiro (até 100 MB no `/baixar`); mesmo risco do vídeo de hoje. Teto checado por
  `file_length` **antes** de baixar (como a figurinha já faz) e por `DownloadLimits` durante.
- **MIME mentiroso:** ffmpeg é quem decide; falha vira "Formato não suportado" (já existe). Nada é executado.
- **Privacidade (P4):** documento só em RAM (figurinha) ou no tempdir apagado (baixar); log sem nome de arquivo.
- **Rajada (P8):** 1 resposta por comando; `/baixar` doc usa o mesmo limitador/semáforo.

## Estratégia de teste
- `cargo test`: `classify_doc` (tabela: gif/jpg/jfif/png/webp/mp4/mov/webm/mkv; `octet-stream` + `x.JFIF`; vazio + `x.mp4`;
  `application/pdf` → None; mime `image/jpeg` com nome `.exe` → Image); `pick_source` com `DocumentMessage` fixture (padrão
  `quoted_image`/`quoted_video_and_gif`: doc png, doc mp4, doc pdf, doc dentro de `document_with_caption`); parse de qual ramo o
  `/baixar` escolhe (função pura `doc_target(&wa::Message) -> Option<DocKind>`); `build_video(gif)` sets `gif_playback`
  (se testável sem `MessageContext`: extrair a montagem do `VideoMessage` em fn pura, como `album_e_pai`).
- Só [WA]: figurinha de doc `.gif`/`.mp4`/`.jfif` reais; `/baixar` em doc `.gif` vira vídeo com loop; teto de documento para figurinha (pergunta em aberto da spec).
