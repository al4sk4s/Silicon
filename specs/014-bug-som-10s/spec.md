# Spec 014 — Bug: figurinha de ~10 s com ícone de som que não toca

Status: **escopo aprovado pelo dono em 2026-12-06 (fase A só diagnóstico; fase B só depois do log); falta aprovar o texto** · Depende de: 005-figurinhas-som, 004-figurinhas-animadas · **Fase B (RF4/RF5/RF6) absorvida e implementada pela spec 016** (duração real do Ogg; falta só o teste [WA] do caso 9–11 s).

## Sintoma (relato do dono)
Às vezes a figurinha animada sai **com o ícone de som**, mas ao tocar o WhatsApp diz que não foi possível reproduzir o áudio (parece corrompido). Notado sobretudo em vídeos de **9 a 11 s**. Não é "sem ícone": o áudio é anexado, só não toca.

## Hipóteses (do código, `src/stickers/mod.rs` ~336–380 e `convert.rs::extract_audio`)
1. **Duração declarada ≠ real:** `AudioOptions.duration_seconds` recebe o **teto** (`cap` = 10), não a duração do Ogg. Vídeo de 9 s → áudio de ~9 s declarado como 10; vídeo de 11 s é cortado em 10. O app pode rejeitar quando o campo não bate. *(mais provável; já há um `shortcut:` no código avisando isso)*
2. **Ogg/Opus gravado em pipe** (`-f ogg pipe:1`): sem cabeçalho final/granule corrigido, alguns players recusam arquivos cortados por `-t`.
3. **Áudio de origem curto ou diferente** (encaminhado, começa depois, taxa estranha).
4. Falha na sondagem tratada como "sem faixa" (muda silenciosa) — **não** explica o sintoma (aqui o ícone aparece), fica só como ponto de log.

## Requisitos funcionais
### Fase A — diagnóstico (sem mudar comportamento)
- **RF1** No Debug (`figurinha_som`), registrar por figurinha: duração do **vídeo** (ffprobe), duração real do **Ogg** (já há `audio_level`), `cap`, `duration_seconds` declarado, bytes do Ogg, codec/taxa da faixa de origem, e se `Ok(None)` veio de "sem faixa" ou de falha do ffmpeg (hoje não se distingue).
- **RF2** Marcar no Debug quando `declarado ≠ real` (tolerância ±0,3 s) com a palavra-chave `som_duracao_diverge`.
- **RF3** Teste puro para a função que compara duração declarada e real.

### Fase B — correção (**só depois** de a fase A confirmar a causa em casos reais; o dono aprova antes)
- **RF4** Declarar `duration_seconds` = duração **real** do Ogg (arredondada), não o teto.
- **RF5** Se a hipótese 2 se confirmar: gerar o Ogg em arquivo temporário em memória (memfd) com `-f ogg` + `-flush_packets`, ou `-c:a libopus -page_duration`, e validar re-lendo com ffprobe antes de enviar; se não decodificar, enviar **sem** som e avisar (hoje avisa só em erro de upload).
- **RF6** Teste com fixtures de 9,0 s / 10,0 s / 10,8 s: Ogg decodifica e a duração declarada bate.

## Não funcionais
- **P4:** o Debug não guarda áudio nem nome de arquivo, só números.
- Fase A não altera o que é enviado ao WhatsApp.

## Fora do escopo
- Retry automático da extração (dono escolheu só log por ora).
- Formato "sound sticker" novo do WhatsApp (spec 005 já trata).

## Critérios de aceite
1. Fase A: em cada figurinha com som, o Debug mostra vídeo/Ogg/declarado e o aviso de divergência, sem mudar o envio.
2. O dono reproduz um caso (vídeo 9–11 s) e o log aponta a causa.
3. Fase B (depois): o mesmo vídeo toca no WhatsApp; testes verdes (`fmt`, `clippy -D warnings`, `test`).

## Perguntas em aberto
- Confirmar a causa pelo log real antes da fase B ([WA]).
