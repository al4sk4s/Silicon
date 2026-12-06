# Plano 016 — Figurinhas bonitas e mais longas (COMO)

Spec: `spec.md` (aprovada 2026-12-06). Autor do plano: planner (opus) + leitura da lib (scout), revisado pelo principal.

## Decisões a confirmar
Nenhuma diverge da constituição (P1–P9 ok: um envio por comando, sem crate novo, painel local, só números no Debug). Ajustes de redação da própria spec, já aplicados: faixa válida do som = **1..=60** (RF4 dizia 1–30; padrão 30); "teto total" do RF6 vira constante `TOTAL_BUDGET_S = 300`, não chave de painel (Ponytail).

## Fatos da lib (pin `whatsapp-rust` rev `eeb24dab`, não muda)
- `AudioOptions` (`media.rs:63`, `non_exhaustive`): `mimetype`, `duration_seconds`, `ptt`, `waveform`, `context_info`; mimetype default já é `audio/ogg; codecs=opus`. `streaming_sidecar` vem do upload.
- `StickerMessage` campo 24 = **`premium`** (int32), não o "campo 24" do wrapper reverso do Baileys → **não setar às cegas**; só em experimento [WA] separado. `waveform` existe em `AudioMessage` (19); hoje não é setado.
- `Client::upload` sem limite/timeout explícito na lib; limite real é do servidor do WhatsApp (por isso o teto de KB configurável e calibração [WA]).
- ffmpeg precisa de `libwebp_anim`: `stickers/check.rs` já confere no boot.

## Módulos tocados
| Arquivo | O quê |
|---|---|
| `stickers/convert.rs` | encoder `libwebp_anim`+`yuv420p`; escada nova; intermediário x264; amostragem; timeout proporcional; áudio com `-vn -map 0:a:0` e fade |
| `stickers/mod.rs` | monta `AnimOpts` do config; teto de KB; `duration_seconds` = duração real do Ogg; remove o `shortcut` (~:581) |
| `config.rs` | 3 chaves novas, clamp 1..=60, modo `qualidade`, migração |
| `panel/pages/settings.rs`, `panel/tests.rs` | campos, salvar, testes |
| `specs/014`, `src/help.rs` | status; CMDS/NOVIDADES no fim |

## Tipos principais
```
enum Mode { Silicon, Malvin, Qualidade }          // substitui `malvin: bool`
enum Framing { Esticar, Cortar, Inteiro }
enum Priority { Nitidez, Fluidez }
struct AnimOpts { mode, framing, priority, max_bytes: usize, secs: u32 }
struct Rung { w: u16, fps: u8, q: u8 }             // log mostra w também
to_animated(bytes, &AnimOpts) -> Result<(Vec<u8>, Rung), ConvErr>
make(kind, bytes, &AnimOpts)
```
Modos `silicon` e `malvin` ficam **intactos** (escada, filtro, encoder atuais). Só `qualidade` usa o encoder novo. Sem som: `secs=10`, `max_bytes=500_000` fixos.

## Modo `qualidade`
- Encoder `libwebp_anim`, `-lossless 0`, `-compression_level 5`, `yuv420p` (`yuva420p` só em `inteiro`), lanczos.
- Filtro por degrau: enquadra (esticar `scale=512:512`; cortar `scale=…:increase,crop`; inteiro `scale…decrease,pad` transparente) → `scale=w:w` → `scale=512:512` (tela sempre 512×512).
- Escadas iniciais (w, fps, q), **a calibrar na bancada**:
  - Nitidez: (512,15,80) (512,12,75) (512,10,70) (512,8,65) (448,8,60) (384,8,55) (320,6,50) (256,6,40) (192,5,20)
  - Fluidez: (512,20,80) (448,20,75) (384,20,70) (320,15,65) (288,15,55) (256,12,50) (224,12,40) (192,10,30) (192,8,20)
  - Regra RF2: q≥40 até o antepenúltimo degrau; q20 só no último.
- Busca (evita 3 encodes completos de 60 s):
  1. Decodifica 1× para intermediário x264 crf10 (512 px, `-t secs`) em memfd.
  2. Amostra 3 janelas de 1 s (início/meio/fim) por degrau candidato, até 3 ffmpeg em paralelo.
  3. Estima `bytes ≈ amostra/3 × secs × 1,15` (margem; calibrar na bancada).
  4. Escolhe o 1º degrau com estimativa ≤ 0,85 × teto; encode completo.
  5. Estourou → desce 1 degrau; **no máx. 3 encodes completos**, depois `TooBig`.
  Clip ≤ 3 s: sem estimativa, encode direto.

## Tempo e memória
- Timeout por tentativa `max(25, 4×secs)` (120 s a 30 s; 240 s a 60 s). Orçamento total `TOTAL_BUDGET_S=300`: passou → devolve o melhor que coube ou `TooBig`. **Timeout deixa de contar como "não coube"**: erro distinto no Debug.
- `SEM` continua 1 vídeo por vez (`-j1` de build não muda). Fonte em memfd; intermediário (~20–60 MB, medir) liberado com `drop`; nunca frames crus em RAM (~470 MB p/ 60 s).

## Som (RF4/5/8)
- Com som: `secs = sticker_sound_max_s` direto (hoje `ANIM_SECS.min(..)` em `mod.rs:395` trava em 10).
- `extract_audio(bytes, secs)`: `-vn -map 0:a:0`, `afade` entrada 0,02 s e saída 0,12 s (início = `dur-0,12`, usa a duração do probe).
- `Sound::New(ogg, ceil(real_ms/1000))` com `real_ms` de `audio_level`/`probe_ogg` (já existem); probe falhou → `secs`. Log `som_duracao_diverge` fica. `Sound::Keep` não muda.

## Config e painel (padrões seguros)
| Chave | Faixa | Padrão |
|---|---|---|
| `sticker_sound_max_s` | 1..=60 | **30** |
| `video_sticker_mode` | silicon\|malvin\|qualidade | **qualidade** |
| `sticker_sound_max_kb` (novo) | 300..=1500 | 900 |
| `sticker_framing` (novo) | esticar\|cortar\|inteiro | esticar |
| `sticker_priority` (novo) | nitidez\|fluidez | nitidez |
- Todas: `get` filtrado com fallback ao padrão; `set` com `Err` fora da faixa (padrão de `config.rs:188`). Painel valida no servidor (P5); campos novos na aba Figurinhas; select do modo ganha `qualidade`.
- **Migração** em `migrate()`, idempotente, marcador `migr_016=1`: `video_sticker_mode` ausente/`silicon` → `qualidade` (`malvin` fica: escolha explícita); `sticker_sound_max_s`=`10` (padrão antigo gravado pelo painel) → `30`.
- Testes a ajustar: config (11 passa a valer, 61 vira erro, padrão 30), modo inválido → qualidade, migração (silicon→qualidade, malvin fica, roda 1×); painel `tests.rs` ~240–275 e ~786 (asserts 10→30, select, campos novos).

## Riscos e mitigação
- **Ban:** nada novo (1 envio/comando, mesmo fluxo). Payload maior → teto 900 KB padrão.
- **WA recusa/ficar mudo > ~950 KB:** teto configurável; calibração [WA] antes de subir o padrão.
- **Privacidade/sessão:** Debug só com números (P4); nada de `.db`/áudio no git.
- **iOS:** sem mudança de envio às cegas (campo 24 é `premium`); RF9 é diagnóstico com o amigo.
- **CPU/tempo 60 s no servidor:** orçamento + semáforo; bancada mede.
- **Estimativa errar em movimento alto:** máx. 3 encodes completos limita o estrago.

## Estratégia de teste
- `cargo test -j1` com fixtures geradas por ffmpeg na hora (`testsrc`+`sine`, estilo `ffmpeg_gen`; `#[ignore]` se precisar de ffmpeg/memfd): escada monotônica e q≥40; fórmula do timeout; estimativa (função pura); clip de 30 s com som cabe no teto, 512×512, ≥2 quadros, Ogg = ceil ±0,3 s; parse/defaults de `Framing`/`Priority`; migração.
- **Só com WhatsApp real:** toca 30/60 s no Android; calibração de KB; iPhone do amigo; aprovação visual do dono.

## Tarefas (detalhe no `tasks.md`)
T1 bancada ‖ T2 config → T3 tipos → T4 núcleo (+T1) ‖ T5 áudio ‖ T6 painel → T7 verificação → T8 [WA] → T9 help+deploy.

## Para o dono revisar
1. Faixa 1..=60 e orçamento total como constante (300 s).
2. Migração sobrescreve `silicon`/`10` gravados no banco — ok?
3. 60 s pode levar >3 min no servidor; talvez baixar o teto efetivo após a bancada.
4. Prioridade padrão `nitidez` (spec não definiu).
5. Números das escadas e o fator 1,15 são iniciais; os finais saem da bancada (T1).
