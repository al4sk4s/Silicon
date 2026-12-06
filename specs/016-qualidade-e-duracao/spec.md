# Spec 016 — Figurinhas bonitas e mais longas (qualidade, duração, iOS)

Status: **implementada (código) em 2026-12-06; faltam os testes [WA] (T15–T19)** · aprovada pelo dono (decisões abaixo) · Depende de: 004 (animadas), 005 (som), 014 (bug som 9–11 s)
Origem: comparação com o bot `coelhobugado/whatsapp-figurinhas-com-som` (2026-12-06) + queixa do dono: "figurinhas muito feias" e amigo no iPhone sem áudio.
**Fora do escopo (decisão do dono): escolha de trecho (`/s 0:42-1:05`).** Fica para outra spec.

## Por quê
1. **Qualidade:** o encoder atual gasta bytes à toa e a escada desce a q0/fps baixo para caber em 500 KB.
2. **Duração:** o som está limitado a 10 s por escolha nossa; o WhatsApp aceita mais (ver abaixo).
3. **iOS:** amigo recebe a figurinha sem áudio. Causa não confirmada; há suspeitas verificáveis.

## Medições (2026-12-06, clip real 1080p de 10 s, ffmpeg local, mesmo `-q:v`)
| Variante | Tamanho | Quadros no WebP |
|---|---|---|
| **Atual** (`libwebp`, `format=rgba`, q40) | **2.398 KB** | 150 |
| `libwebp_anim`, rgba, q40 | 201 KB | 75 |
| `libwebp_anim`, yuv420p, q40 | 200 KB | 75 |
| `libwebp_anim`, yuv420p, q80 | 454 KB | 97 |
| `libwebp_anim`, yuv420p, q90 | 664 KB | — |
| crop+lanczos, `libwebp_anim`, q80 | 439 KB | — |

- Duração preservada (≈10 s) nas duas; o `libwebp_anim` funde quadros quase iguais (otimização entre quadros).
- **Conclusão:** o encoder `libwebp` (usado em `convert.rs::attempt`) não otimiza entre quadros; com o `libwebp_anim` (já usado em `exif.rs` e pelo autor) cabem **q≈80 em 500 KB** onde hoje a escada cai para q0–25. Este é o provável maior ganho de "beleza".
- **Ressalva:** 1 clip, conteúdo parado em boa parte; o ganho varia com o vídeo. Validar com 3–4 clips (movimento alto, GIF, vertical) na fase 1.

## Comparação do método de compressão
| Ponto | Silicon hoje | Autor | Proposta |
|---|---|---|---|
| Encoder | `libwebp` | `libwebp_anim` | **`libwebp_anim`** |
| Formato de pixel | `rgba` | `yuv420p` (`yuva420p` se `inteiro`) | `yuv420p` |
| Enquadramento | estica p/ 512×512 (decisão spec 002, distorce) | `cortar` (cover) ou `inteiro` (transparente), lanczos | **opção no painel**; padrão = esticar (decisão do dono mantida) |
| Escada | 512 px fixo, desce q até 0 e depois fps | baixa resolução de trabalho (512→192) e mantém q≥20 | opção "prioridade": nitidez×fluidez |
| Decodificação | 1 ffmpeg por degrau, direto da fonte | decodifica 1×, intermediário x264 crf10 yuv444 | intermediário (acelera 30 s) |
| Estimativa | 3 sondas em paralelo, clip inteiro | amostra 3 janelas de 0,5 s | amostragem (obrigatória em 30 s) |
| Teto c/ som | 500 KB | 1 MB (relato: tocou 1,36 MB; falha ~1,4 MB) | **configurável**, padrão 900 KB |
| Timeout por tentativa | 25 s fixo, estouro = "não coube" | 120 s | **proporcional à duração** (armadilha: a 30 s colapsa para o degrau pior) |

## Requisitos funcionais
- **RF1 Encoder:** trocar `libwebp` por `libwebp_anim` e `format=rgba` por `yuv420p` na escada animada; manter `compression_level 5`. Teste: saída ainda é WebP animado 512×512, ≤ teto, com N quadros ≥ 2.
- **RF2 Escada nova:** pelo menos q≥40 no primeiro degrau; só chegar a q<20 em último recurso. Substitui `ANIM_LADDER` (`convert.rs:28`). Recalibrar com os clips da fase 1.
- **RF3 Teto de bytes por som:** com som, teto padrão **900 KB**, até 1500 (painel); sem som, 500 KB (limite oficial do WhatsApp, não mudar). Reserva para EXIF/metadados.
- **RF4 Duração com som:** `sticker_sound_max_s` passa de 1..=10 para **1..=60** (padrão **30**, teto **60**); o ffmpeg usa `-t` = esse valor; sem som continua 10 s. O áudio acompanha a duração real.
- **RF5 `duration_seconds` real:** declarar a duração real do Ogg (`ceil`), não o teto. **Absorve a fase B/RF4 da spec 014** (atualizar o status da 014 no mesmo commit). Manter a fase A (log `som_duracao_diverge`).
- **RF6 Timeout proporcional:** `secs = max(25, 4 × duração)` por tentativa; teto total por pedido configurável. Semáforo continua `-j1`/um vídeo por vez.
- **RF7 Painel (aba Figurinhas), reaproveitando chaves existentes:**
  - `sticker_sound_max_s`: 1–60, padrão 30 (alarga o clamp em `config.rs`, o teste que hoje exige erro em 11, e o rótulo em `settings.rs`).
  - `video_sticker_mode`: ganha 3º valor **`qualidade`** (encoder novo + escada nova), além de `silicon` e `malvin`. **Padrão: `qualidade`.**
  - `sticker_sound_max_kb` (novo, 300–1500, padrão 900; subir conforme o teste [WA] de calibração; "o melhor que couber").
  - `sticker_framing`: `esticar` (padrão) | `cortar` | `inteiro`.
  - `sticker_priority`: `nitidez` (baixa fps antes de resolução) | `fluidez` (baixa resolução de trabalho antes do fps).
  - Todas com validação e fallback ao padrão (como `sticker_sound_max_s` hoje).
- **RF8 Fade do áudio:** fade-in 20 ms e fade-out 120 ms no Ogg (evita estalo no loop); extração de áudio com `-vn -map 0:a:0` (evita stream de capa/Theora, que quebra a reprodução).
- **RF9 Diagnóstico iOS (ver abaixo).**

## iOS — o que se sabe
**Fatos (fontes: WABetaInfo 25/11 e 29/11/2026; Baileys issue #2932; issue #6 do repo do autor):**
- O recurso chegou ao iOS (beta 26.46.10.70) com **liberação gradual**; o som vem **mudo por padrão** (precisa tocar no ícone). **Hipótese principal: o iPhone do amigo ainda não tem o recurso** (app desatualizado/fora do rollout) e só mostra a figurinha — não é bug nosso.
- Formato exige `mimetype = audio/ogg; codecs=opus` (com `audio/ogg` puro a figurinha aparece sem som). **A lib já usa esse padrão** (`media.rs:319`).
- O limite parece ser de **tamanho** (~950 KB tocou, ~983 KB falhou no Android), não de duração; 25 s e 240 s tocaram quando pequenos.
- Amostras recebidas trazem `StickerMessage.24 = 0`, `AudioMessage.waveform` (64 B) e `contextInfo` campo 74; **obrigatoriedade não testada**.
- Fix do autor (v0.2.2, issue #6): áudio começar em t=0 sem deslocamento.

**Não confirmado:** versão mínima do iOS, se o iOS rejeita campos ausentes, diferença Android×iOS.

**Plano de diagnóstico (RF9, sem mudar envio na primeira etapa):**
1. Pedir ao amigo: versão do WhatsApp, se aparece o **ícone de som** e se tocou nele; atualizar pela App Store e reabrir.
2. Comparar campo a campo o `StickerMessage` que o Silicon monta (`stickers/mod.rs` ~548–610) com o checklist: campo 24, `waveform`, `seconds`, `ptt`, `mimetype`, `streamingSidecar`, tamanho do WebP < ~950 KB.
3. Se ícone aparece e não toca → testar acrescentar campo 24=0 e waveform (experimento [WA] com o amigo). Se o ícone não aparece → é versão do app; documentar no `/help`.

## Não funcionais
- P1/P8 ok (mesmo fluxo, um envio por comando). P7: sem crate novo. Painel só local com senha (P5): novos campos validados no servidor.
- Nada de áudio/nomes no Debug (P4), só números.
- `cargo fmt`, `clippy -D warnings`, `test`; sempre `-j1`.

## Fora do escopo
- Escolha de trecho; receber figurinha com som de terceiros; `/video` de volta; corte de áudio manual.
- Sem som: não passa de 10 s / 500 KB.

## Critérios de aceite
1. Mesmo clip, modo `qualidade`: maior q médio e menos degraus baixos que hoje, medido no Debug (`figurinha_peso` + (fps,q)); visualmente melhor (dono aprova).
2. Vídeo de 30 s (e de 60 s no limite) com áudio sai ≤ teto, toca no Android, sem estourar timeout.
3. Duração declarada = duração real (±0,3 s); some o caso 9–11 s mudo (014).
4. Painel altera cada opção e o próximo pedido usa o valor; valor inválido cai no padrão (testes de `config.rs`).
5. Relatório do teste do iPhone do amigo registrado (versão, ícone, toca ou não).

## Decisões do dono (2026-12-06)
1. Duração com som: **30 s padrão, teto 60 s** (painel). 2. `qualidade` **é o padrão**. 3. Enquadramento padrão **esticar** ("quadradinha"). 4. Teto de KB: o maior que tocar; configurável no painel, pode subir se precisar. Sem som segue 10 s / 500 KB.

## Pendências (não bloqueiam)
- Calibrar o teto de KB e os 60 s no WhatsApp real (Android e, se possível, iOS): relatos conflitantes (952 KB tocou / 983 KB falhou vs 1,36 MB tocou).

## Fases (resumo; detalhe vai no plan/tasks)
1. **Bancada** (sem mexer no bot): script com 3–4 clips reais comparando encoder/escada/teto; calibra RF1–RF3.
2. **Núcleo**: RF1, RF2, RF3, RF6, RF8 em `convert.rs`/`mod.rs`.
3. **Duração + som real**: RF4, RF5 (fecha 014).
4. **Painel**: RF7.
5. **iOS**: RF9 com o amigo.
6. **Fechar**: `src/help.rs` (CMDS/NOVIDADES), commit, push, `/updatedc`.

## Como ficou (implementação)
- Escada `qualidade` calibrada na bancada (3 clips reais): estimativa por amostra = (encode de 3 s − de 1 s)/2 por segundo × duração × 1,10; o encode de 1 s sozinho superestimava 4–5× (quadro-chave). Real/estimado 0,7–1,1.
- Se nem o último degrau cabe, encurta a duração (60→30→10, o som acompanha) em vez de falhar. `Rung.secs` = duração usada.
- Clip de muito movimento (1080p vertical) cai nos degraus de baixo (160–192 px) mesmo com 900 KB: é o limite do WebP, não da escada.
- Migração `migr_016` (silicon→qualidade, `10`→`30`) roda uma vez.
- **Ajuste pós-teste (06/12, dono: "pouco fps")**: padrão de prioridade virou `fluidez` (15 fps, q cai antes de resolução/fps; topo q80→q40 a 512 px). Ladder fluidez com 15 degraus. Antes do último estágio de duração só vale 2/3 da escada: prefere encurtar (30→15→10 s) a cair para 160 px/6 fps. Migração `migr_016b` troca `nitidez` gravado por `fluidez`. Referência do dono (`figurinha exemplo.webp`, feita pelo bot do coelhobugado e renomeada no Silicon): 512 px, 107 quadros em 11 s (~10 fps médio, delays variáveis), 286 KB, quadros parciais — clip leve; clip de muito movimento não chega nisso em nenhum encoder.
- **Ajuste 2 ("figurinha testada": clip de 32 s saiu 10 s/10 fps/812 KB)**: a escada tinha buraco entre 192 px/8 fps e 160 px/6 fps e o 2º estágio era metade da duração. Agora: degraus de fluidez 17; o 2º estágio é a duração que cabe no pior degrau ≥256 px (medida pela amostra), então o clip pesado fica mais longo (11–24 s nos testes) em 256 px/8 fps/q20. Quem prefere qualidade a duração baixa `sticker_sound_max_s` no painel.
