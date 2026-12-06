# Tarefas 011 — Mídia enviada como documento

Spec: `spec.md` · Plano: `plan.md`. Decisões (06/12/2026): `src/docs.rs` com `classify_doc` compartilhado com a 013; áudio como documento fica para a 013 (a 011 recusa); `/baixar` de documento reenvia como mídia normal (GIF → vídeo `gif_playback`); link vence documento.

Legenda: **S** = scout (haiku, só leitura) · **W** = worker (sonnet, edita; não compila nem commita) · **P** = principal (compila, integra, commita) · `∥` = pode rodar em paralelo (sem cargo) · `▣` = serializado (cargo `-j1`, um por vez) · `[WA]` = só valida com WhatsApp real.
Fechar com `cargo fmt`, `cargo clippy -j1 -- -D warnings`, `cargo test -j1`. Commit + push (fast-forward) ao fim.

## Onda 0 — Reconhecimento (∥)
- [x] **T1 (S ∥)** Ler `stickers/mod.rs` (`Source`, `SrcErr`, `pick_source`, `handle`, testes `quoted_image`/`quoted_video_and_gif`) e `download/handle.rs` (`handle`, `ensure_compatible`, `build_video`, `build_image`, `send_items`, `Fetched`, `Item`); conferir no checkout `whatsapp-rust eeb24da` que `DocumentMessage` é `Downloadable` e `VideoMessage.gif_playback` existe. Pronto: nota curta (assinaturas reais + linhas) devolvida ao principal. · dep: —

## Onda 1 — Base pura (∥ entre si; sem build)
- [x] **T2 (W ∥)** `src/docs.rs` + `mod docs;`: `enum DocKind { Gif, Image, Video, Audio }` e `fn classify_doc(mime, file_name) -> Option<DocKind>` conforme o plano (mime específico manda; vazio/`octet-stream` cai para extensão case-insensitive). Testes: gif/jpg/jfif/png/webp/mp4/mov/webm/mkv; `octet-stream` + `x.JFIF`; vazio + `x.mp4`; `application/pdf` → None; `image/jpeg` + `.exe` → Image; áudio → Audio. Comentário `shortcut:` de `image/*`/`video/*` genéricos. Pronto: arquivo escrito (compila na T6). · dep: —
- [x] **T3 (W ∥)** `stickers/mod.rs`: `Source.doc: bool`; `SrcErr::Unsupported`; `pick_source` tenta `document_message` depois de imagem/vídeo (Image → `Kind::Image`; Gif/Video → `Kind::Video`; Audio/None → `Unsupported`); `handle` com ramo `src.doc` (mesmos tetos `MAX_IMG`/`MAX_VID`, checa `file_length` antes) e `Unsupported` → `reply("Esse tipo de arquivo não vira figurinha")`; Debug `doc_aceito` (mime, só sufixo da extensão, bytes) e `doc_recusado` (motivo), sem nome inteiro. Testes de `pick_source` com fixture `DocumentMessage`: doc png, doc mp4, doc pdf, doc em `document_with_caption`. Pronto: código + testes escritos. · dep: T1, T2 (nome/assinatura)
- [x] **T4 (W ∥)** `download/handle.rs`: `fn doc_target(&wa::Message) -> Option<DocKind>` pura (só Gif/Image/Video) + teste; extrair montagem do `VideoMessage` em fn pura com `gif: bool` (`gif_playback = Some(true)`), usada por `build_video`, + teste. Ainda sem o fluxo `doc(...)`. Pronto: código + testes escritos. · dep: T1, T2

## Onda 2 — Fluxo do `/baixar` (principal)
- [x] **T5 (P)** `download/handle.rs`: no `handle`, quando `url::validate` falha com `NoUrl` e há documento citado → `doc(ctx, st, sent, &chat, d)`; documento não suportado (Audio/None) → linha "tipo não suportado" (só quando havia documento; sem documento mantém a mensagem de "cadê o link"). `doc(...)`: mesmos filtros do link (limite/min, `dl_sem`, tempdir, reação), checa `file_length` ≤ teto e foto ≤ `MAX_IMAGE` antes de baixar, baixa com `DownloadLimits`, grava `tmp/d.<ext>`; Image → `gallery::Item` → `send_items`; Video → `Fetched` → `ensure_compatible` → `send`; Gif → igual a Video com transcode forçado e `gif: true`. Debug `doc_aceito`/`doc_recusado`. `shortcut:` GIF grande pode estourar o timeout de 120 s do `ensure_compatible`. Pronto: compila; link continua vencendo documento. · dep: T4

## Onda 3 — Build e teste (▣ serializado, `-j1`, um por vez)
- [x] **T6 (P ▣)** `cargo fmt`; `cargo clippy -j1 -- -D warnings`; `cargo test -j1`; corrigir o que quebrar (integração de T2–T5). Pronto: três verdes. · dep: T2, T3, T4, T5
- [x] **T7 (P ▣)** Fumaça manual com ffmpeg local: GIF 101x75 → H.264 100x74 yuv420p sem áudio (exigiu `-vf scale=trunc(iw/2)*2:trunc(ih/2)*2` no `ensure_compatible`).

## Onda 4 — Ajuda (∥ para escrever, ▣ para testar)
- [x] **T8 (W ∥)** `src/help.rs`: `CMDS` (`figurinha` e `baixar` citam documentos GIF/foto/vídeo) e `NOVIDADES` (bio). Pronto: texto escrito, bio ≤ 2048. · dep: T5 (comportamento final)
- [x] **T9 (P ▣)** `cargo fmt`, `clippy -j1 -D warnings`, `cargo test -j1` (inclui teste de bio ≤ 2048). · dep: T7, T8

## Onda 5 — Fechamento (P)
- [x] **T10 (P)** Marcar `[x]`; atualizar a spec se o comportamento mudou (status → implementada); conferir `git diff` sem segredos (`*.db`, `session/`, `.env`, cookies; `ideias/` fora); commit + `git push` fast-forward. · dep: T9
- [x] **T11 (P ▣)** `cargo build --release -j1` no repo principal; conferir que `target/release/silicon` é do código atual. Avisar "build pronto" e que o dono deve rodar `/updatedc` no grupo após o deploy. · dep: T10
- [x] **T12 (P)** Atualizar `projeto.md` e o diário do vault; rodar `/gerar-prompt` (implementacao) para a [3/4], spec 012. · dep: T11

## Só no WhatsApp real `[WA]`
- [ ] **T13 [WA]** `/figurinha` em documento `.gif`, `.mp4` e `.jfif` reais (estática e animada, som ok).
- [ ] **T14 [WA]** `/baixar` em documento `.gif` → vídeo com loop; `.mp4` e `.jpg` → mídia normal; `.pdf` → recusa de uma linha.
- [ ] **T15 [WA]** Teto de documento para `/figurinha` (vídeo grande em memfd) — pergunta em aberto da spec.

## Paralelismo
- **Em paralelo (sem build):** T1; depois T2 ∥ (T3, T4 já com a assinatura do plano) ∥ T8 depois do T5.
- **Serializado (cargo `-j1`):** T6 → T7 → T9 → T11, um por vez; nenhum worker roda cargo.
- **Principal sozinho:** T5, T10, T12 (integração, git, vault).
