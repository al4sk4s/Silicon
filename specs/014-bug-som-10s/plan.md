# Plano 014 — Bug: som que não toca na figurinha de ~10 s (o COMO)

Status: plano (2026-12-06) · Spec: `specs/014-bug-som-10s/spec.md` · Constituição v1.1.0 · whatsapp-rust `eeb24da` (pin fixo).

## Decisão a confirmar
Nenhuma contra a constituição. **Só a fase A é planejada em detalhe**; a fase B é um esboço que só
vira tarefa depois do log real e do OK do dono (spec, critério 3).

## Fatos do código (lidos, não supostos)
- `stickers/mod.rs:336-380`: `extract_audio(&bytes, cap)` → `Sound::New(ogg, cap)`; `send_webp` declara
  `AudioOptions.duration_seconds = Some(cap)` (o **teto**, com `shortcut:` já avisando) e `ptt = Some(false)`.
- `convert.rs::extract_audio`: sondagem `-map 0:a:0 -t 0.1` e, **se qualquer falha**, devolve `Ok(None)`
  ("sem faixa") — hoje falha de sondagem e ausência de faixa são indistinguíveis (hipótese 4).
  Ogg sai por `pipe:1` (`-f ogg`), sem cabeçalho final corrigido (hipótese 2).
- `convert.rs::audio_level` decodifica o Ogg com ffmpeg (`-ar 8000`, s16le) e devolve duração **inteira truncada**
  (`s.len() / 8000`): serve para "som mudo?", **não** para comparar com ±0,3 s. Precisa de ms.
- `memfd.rs::MemFile::path()` = `/proc/self/fd/N`; serve também para `ffprobe` (herda o fd).

## Módulos tocados
- **`src/stickers/convert.rs`** (única lógica nova):
  - `audio_level` passa a devolver `(pico, rms, dur_ms)`; único chamador é `mod.rs` (formata em s com 1 casa).
    Teste atual do tipo `audio_level` ajusta.
  - `pub fn diverge(declared_s: u32, real_ms: u32) -> bool` — pura: `|declared*1000 − real| > 300`. RF2/RF3.
  - `pub async fn probe_ogg(ogg:&[u8]) -> Option<u32>` — `ffprobe -i pipe:0 -show_entries format=duration`
    (duração do **container**, ms). Divergência entre ela e `dur_ms` decodificado = hipótese 2.
  - `pub struct SrcInfo { video_ms: Option<u32>, a_codec: Option<String>, a_rate: Option<u32>, has_audio: bool }` e
    `pub async fn probe_source(bytes:&[u8]) -> Option<SrcInfo>`: `ffprobe` no memfd
    (`-show_entries stream=codec_type,codec_name,sample_rate:format=duration`). `None` = ffprobe falhou
    (≠ `has_audio=false`). Parser puro `parse_src(&str) -> SrcInfo`, testado com texto fixo.
  - `extract_audio` **não muda de comportamento**. O diagnóstico "sem faixa × falha" vem de `probe_source`,
    chamado em `mod.rs` antes da extração.
- **`src/stickers/mod.rs`** (bloco `if Kind::Video && sticker_sound`): monta uma linha Debug única
  `figurinha_som`: `vídeo X,X s; ogg decodificado Y,Y s; container Z,Z s; cap C; declarado C; N bytes;
  origem a_codec/a_rate; faixa sim|não|sondagem-falhou`. Se `diverge(cap, dur_ms)` → segunda linha
  `som_duracao_diverge` com os mesmos números. **Só números** (P4). O envio fica idêntico.
- Sem tocar: `Cargo.toml`, `state.rs`, painel, `help.rs` (bug interno, nada visível ao usuário → sem bio/`/updatedc`).

## Fase B (esboço — NÃO implementar antes do log)
1. Declarar `duration_seconds = round(dur_ms/1000)` (RF4) — uma linha em `send_webp`; `Sound::New(ogg, secs)` passa a
   receber os segundos reais, calculados em `mod.rs`.
2. Se o log mostrar container ≠ decodificado (hipótese 2): gerar o Ogg em memfd/arquivo com `-flush_packets 1` ou
   `-page_duration`, revalidar com `probe_ogg`+`audio_level`; falhou → `Sound::None` + aviso `NO_SOUND` (já existe).
3. Fixtures 9,0/10,0/10,8 s geradas com ffmpeg `lavfi` (padrão de `ffmpeg_gen` em `convert.rs`), como os testes atuais.

## Riscos e mitigação
- ffprobe extra (~50 ms) por figurinha com som: irrelevante frente à conversão (segundos); roda fora do `SEM`.
- Log não reproduzir o caso: critério 2 depende do dono mandar o vídeo de novo; o log fica ligado para sempre (barato).
- `audio_level` muda de assinatura → chamadores/testes: só `mod.rs` e testes de `convert.rs` (grep antes).

## Estratégia de teste
- `cargo test` (puro, sem WhatsApp): `diverge` (9,0→9000 ok; 10→9000 diverge; 10→10100 ok; fronteira 300 ms);
  `parse_src` com saídas ffprobe fixas (com áudio, sem áudio, vazio); `probe_ogg`/`audio_level` com Ogg gerado
  por ffmpeg `lavfi` se o ffmpeg existir (padrão dos testes atuais, que já dependem dele).
- Só com WhatsApp real [WA]: o dono reproduz um vídeo de 9–11 s e lê o Debug (critério 2).
