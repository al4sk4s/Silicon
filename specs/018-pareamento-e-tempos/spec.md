# Spec 018 — Pareamento (QR ou número) e tempos humanos configuráveis

## Por quê
1. O login por número (pair code) já existe, mas é frágil: o número vem só de
   `SILICON_PAIR_PHONE` ou do formulário `/pair` (memória), e `on_connected` zera o estado
   de pareamento (`src/wa.rs:582`), apagando o número. Depois de um logout o bot volta
   para QR sozinho. Não há como o dono escolher o método de forma durável.
2. Os tempos que deixam o bot "humano" (P8) estão espalhados pelo painel, sem explicação,
   em ms, e o atraso aceita 0 (contradiz P8). Falta pausa de "digitando…" e `dl_timeout_s`
   não tem tela.
3. Dois bugs de sessão ligados à "desincronização" (achados no código, a confirmar):
   - **A**: `wa::run` faz `remove_file(session.db)` com o `bot` ainda vivo; com SQLite WAL
     sobram `-wal`/`-shm` com credencial.
   - **B**: se `bot.run()` termina com outro motivo que não `ShutdownRequested` (ex.:
     reconexão esgotada), `run` devolve `Err` antes de checar `logged_out`: o processo cai,
     a sessão morta não é apagada e o systemd reinicia em loop (proibido pelo P8 e pela 017).

## Histórias
- Como dono, quero escolher no painel **como parear**: QR (escanear) ou **número**
  (código de 8 dígitos digitado em Aparelhos conectados), com explicação clara de cada um.
- Como dono, quero que a escolha e o número **sobrevivam** a restart e a logout.
- Como dono, quero uma página **"Tempos"** com cada tempo em linguagem humana
  ("espera de 1 a 2 s antes de responder"), uma explicação de uma linha e limites seguros.
- Como dono, quero que o bot pareça humano: espera, "digitando…" proporcional à resposta e
  variação aleatória, sempre dentro do P8.

## Requisitos funcionais

### Pareamento (RF1–RF6)
- **RF1**: setting `pair_method` = `qr` | `phone` e `pair_phone` na tabela `settings`.
  Precedência: DB; `SILICON_PAIR_PHONE` só vale como valor inicial se o DB estiver vazio.
- **RF2**: `wa::run` lê método/número das settings a cada subida. `on_connected` deixa de
  apagar o número (só zera QR/código/flags). Logout + restart mantêm o método escolhido.
- **RF3**: `phone` exige método `phone` + número válido (`valid_phone`, 8–15 dígitos); caso
  contrário cai em QR e o painel avisa o motivo.
- **RF4**: `/pair` mostra as duas opções lado a lado, cada uma com passo a passo:
  QR = "WhatsApp > Aparelhos conectados > Conectar > escaneie"; Número = "digite o número
  com DDI, o painel mostra um código de 8 caracteres; no celular: Conectar com número de
  telefone". Mostra método ativo, estado atual e os prazos fixos da lib (QR 60 s/20 s,
  código 180 s) como somente leitura.
- **RF5**: trocar método/número reinicia a sessão de pareamento (reaproveita
  `st.restart`), só quando **não** conectado (como hoje: 409 se já pareado).
- **RF6**: QR e código continuam só em memória, nunca em log nem disco (P4). O número de
  telefone não é credencial de sessão; pode ficar no DB (mas nunca em log de evento).

### Correção de sessão (RF7–RF8) — primeiro, antes de qualquer UX
- **RF7** (bug A): apagar `session.db`, `-wal` e `-shm` só **depois** de o `bot` ser
  dropado/encerrado.
- **RF8** (bug B): motivo de fim inesperado de `bot.run()` não pode derrubar o processo
  nem reiniciar em loop: vira o mesmo estado de espera da 017 ("desconectado, aguardando
  ação"), com o motivo no log/painel. Se a sessão está logged_out, apaga como em RF7.

### Tempos (RF9–RF13)
- **RF9**: nova categoria **Tempos** em Ajustes. Valores em segundos (decimais), texto
  humano, uma linha de explicação por item, valor padrão visível.
- **RF10**: configuráveis **dentro do P8**: `delay_min`/`delay_max` com piso de 1 s e
  teto de 10 s, min ≤ max (rejeita 0; migra valores antigos < 1 s para 1 s). Ver pergunta 1.
- **RF11**: "digitando…": antes de responder, `chatstate().send_composing` pelo tempo
  proporcional ao tamanho da resposta, limitado ao delay máximo; `send_paused` depois.
  Liga/desliga em Tempos (`typing_on`, padrão ligado).
- **RF12**: entram também em Tempos (movidos/duplicados da tela atual, mesma chave):
  `sticker_per_min`, `dl_per_min`, `dedupe_min`, `alertas_hora`, e **`dl_timeout_s`** (ganha
  setter e tela, faixa 10–600). Cada um com explicação.
- **RF13**: valores internos da lib (backoff de reconexão 1 s→15 min, ±10 %, QR/código)
  aparecem **somente leitura**, explicados. Timeouts de subprocesso (ffmpeg/yt-dlp) ficam
  fora (não configuráveis).

## Não funcionais
- P8: nunca atraso < 1 s, sem rajada, sem loop de reconexão.
- P4/P5: nada de segredo novo no painel/log; painel segue só LAN com senha.
- P7: sem dependência nova. Código novo com teste pequeno.
- Atualizar `src/help.rs` (`NOVIDADES`) só se algo for visível aos amigos (RF11 não é).

## Fora do escopo
- Botão "desparear" (destrutivo; só se o dono pedir).
- Tornar `bind` ou timeouts de subprocesso configuráveis.
- Mudar a política de reconexão da lib.

## Critérios de aceite
- Escolher "número" no painel, reiniciar o serviço e fazer logout: continua em "número".
- Atraso aceita 1–10 s; 0 e 0,5 são rejeitados com mensagem clara.
- Após logout, não restam `session.db*`; `bot.run()` com fim inesperado não derruba o
  processo.
- Com `typing_on`, o chat mostra "digitando…" antes da resposta (validação `[WA]`).
- `cargo fmt && cargo clippy -j1 -- -D warnings && cargo test -j1` verdes.

## Perguntas em aberto (precisam do dono)
1. **P8 diz 1–2 s.** A spec deixa configurar de 1 a 10 s (nunca abaixo de 1). Emendar o P8
   para "≥ 1 s, padrão 1–2 s", ou travar o teto em 2 s?
2. Número no DB (RF6) ou só em env/memória? Padrão da spec: DB.
3. Confirmar bugs A/B com teste manual de logout antes de fechar RF7/RF8.
