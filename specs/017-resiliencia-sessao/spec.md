# Spec 017 — Resiliência de sessão e de envio por chat

## Por quê
Incidente real (2026-12-07): o celular foi desconectado do WhatsApp Web no projeto. O
bot entrou em `on_logged_out` → `exit(2)`, e como a unit do systemd não tem `Restart=`,
o serviço ficou **failed** — painel (e bot) fora do ar até o dono notar e apagar
`session.db` na mão. Minutos antes, um envio de figurinha falhou com
`erro/recusa received a server error response: code=400, text=bad-request` **só** num
grupo específico; nem pelo WhatsApp Web o dono conseguia mandar mensagem nesse grupo —
nenhum comando funcionava ali, nos outros chats tudo normal.

Dois problemas distintos, uma spec:
1. **Logout trava o serviço inteiro.** O `exit(2)` foi proposital (comentário em
   `src/wa.rs:555`: evitar loop de reconexão, P8), mas o efeito colateral é o painel
   (que não depende do WhatsApp) morrer junto, e ninguém reinicia sozinho.
2. **Erro 400 isolado num chat.** Sintoma consistente com dessincronização do lado do
   WhatsApp para aquele grupo específico (afetava até o WhatsApp Web, não só o bot).
   Não se sabe ainda se há algo codável para mitigar — pode ser 100% do lado do
   WhatsApp.

## Histórias
- Como dono, quando o WhatsApp desloga a sessão (celular off, logout manual, etc.), eu
  quero que o painel continue respondendo e mostre "desconectado, escaneie o QR" — sem
  precisar entrar no servidor para apagar `session.db` e reiniciar o serviço na mão.
- Como dono, quando um envio falha com erro de servidor (ex.: 400 bad-request) eu quero
  um log claro (qual chat, código, texto) que me diga se é algo que o bot pode
  resolver ou se é dessincronização do lado do WhatsApp que exige ação manual (ex.:
  sair/entrar do grupo).

## Requisitos funcionais

### Logout (RF1–RF4)
- **RF1**: ao detectar logout (`on_logged_out` ou equivalente), o bot **não** derruba o
  processo. Ele limpa a sessão inválida, zera o estado de pareamento e volta ao mesmo
  fluxo de espera por QR já usado hoje quando os QRs se esgotam (`st.restart.notified()`
  — exige ação manual no painel/terminal para tentar de novo).
- **RF2**: enquanto estiver nesse estado, o painel e o servidor HTTP continuam no ar
  normalmente (não fazem parte do que quebra).
- **RF3**: nenhuma tentativa automática de reconectar com a sessão antiga depois do
  logout — isso seria o loop de reconexão que o P8 proíbe. A única saída é um novo QR
  escaneado (ou pair code), igual ao fluxo manual de hoje.
- **RF4**: o painel mostra visivelmente o estado "sessão encerrada, pareie de novo"
  (reaproveitando o que já existe para QR esgotado/desconectado), para o dono não
  precisar ler log de servidor para saber que precisa agir.

### Erro de envio por chat (RF5–RF7)
- **RF5**: todo erro de envio (sticker, mensagem, etc.) vindo do servidor do WhatsApp
  passa a logar, no mínimo: JID/chat de destino, código do erro, texto/classe retornada
  pela lib. Hoje o log genérico não deixa claro **em qual chat** aconteceu.
- **RF6**: investigar (na fase de plano/implementação) as três abordagens abaixo e
  implementar a(s) que a lib `whatsapp-rust` sustentar, na ordem de preferência; se
  nenhuma for viável, RF5 (log melhor) fica como entrega mínima:
  1. Resync de app-state do chat específico, se a lib expuser essa operação.
  2. Um retry único com backoff curto antes de desistir do envio.
  3. Só diagnóstico (RF5), sem tentativa de correção automática.
- **RF7**: se nenhuma correção automática for viável, documentar isso como limite
  conhecido (não é bug do bot) e deixar claro no log/painel que a ação é manual do lado
  do WhatsApp (ex.: sair/entrar do grupo, re-parear).

## Não funcionais
- Não pode introduzir loop de reconexão nem rajada de tentativas (P8).
- Sem dependência nova sem motivo (P7).
- Sem segredo novo em log (QR, código de pareamento, conteúdo de mensagem) — vale o que
  já vale hoje (P4).

## Fora do escopo
- Religar o serviço via systemd automaticamente (`Restart=`) — decidido que não é
  necessário se RF1–RF4 já resolvem (o processo não deve mais cair nesse caso).
- Qualquer tentativa de "forçar" sincronização do lado do servidor do WhatsApp fora do
  que a lib expõe (não vamos reimplementar protocolo).
- Alertar o dono *via WhatsApp* sobre o próprio logout — impossível por definição (o bot
  está desconectado quando isso acontece); a notificação é só painel/log.


## Critérios de aceite
- Simular logout (ex.: deslogar a sessão de teste) e confirmar: processo continua
  rodando, painel acessível, painel mostra estado de espera por QR, novo QR aparece e o
  pareamento funciona de novo sem reiniciar o serviço.
- Log de um erro de envio (ex.: 400 simulado ou real) mostra claramente o chat afetado.
- `cargo fmt && cargo clippy -- -D warnings && cargo test` verdes.

## Perguntas em aberto
- ~~RF6: qual abordagem a lib realmente sustenta~~ — **resolvido no `plan.md`**: resync de
  app-state é por coleção, não por chat (descartado); implementado retry único guiado
  pelo `backoff` que o próprio servidor do WhatsApp informa em
  `IqError::ServerError`. Sem `backoff` (como no incidente real relatado), cai em RF7
  (log + limite conhecido).
- Reprodução do erro 400 real: o dono vai re-parear o celular (estava desligado/
  carregando no momento desta spec) e deixar sincronizar; o grupo afetado ainda está
  quebrado. Até lá, RF1–RF7 estão implementados e testados (`cargo test`), mas a
  validação contra o incidente real (tarefas `[WA]` 10–11 de `tasks.md`) segue
  bloqueada.
- ~~RF4 (aviso explícito "sessão encerrada" no painel)~~ — **implementado** (tarefa 8 de
  `tasks.md`): `pair_fragment` mostra "O WhatsApp encerrou a sessão. Aguardando novo
  QR…" enquanto `Pairing.logged_out` estiver true; o flag é zerado quando o QR ou o
  pair code novo chega.
