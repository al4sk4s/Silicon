# Plano — Spec 017: Resiliência de sessão e de envio por chat

## API real confirmada (whatsapp-rust, rev `eeb24dab3`)
Lido no checkout local (`~/.cargo/git/checkouts/whatsapp-rust-*`):
- `RunCompletionReason` (`src/client/lifecycle.rs:90`, `#[non_exhaustive]`): `ShutdownRequested`,
  `AutoReconnectDisabled { connection, connect_error, protocol_error }`, `Stopped`,
  `AlreadyRunning`. **Não há variante dedicada de "logout"** — o caminho espontâneo depois de
  um logout do servidor é incerto (talvez `AutoReconnectDisabled` com
  `protocol_error: Some(ConnectFailureReason::LoggedOut)`, não confirmado lendo o corpo de
  `run()`).
- `Client::shutdown()` já é chamado hoje em `src/wa.rs:428` dentro do `tokio::select!` do loop
  de `wa::run`, no braço `_ = st.restart.notified()`. É o mecanismo **já testado em produção**
  para encerrar `bot.run()` de forma limpa e determinística (vira `ShutdownRequested`, que o
  loop já trata como "espera por novo pareamento").
- `SqliteStore` **não expõe** reset/remove de device publicamente (`reset_device`/
  `remove_device` existem em `SqliteDatabase`, mas são `pub(crate)`). Não dá pra limpar a
  sessão "por dentro" sem mexer na lib.
- `IqError::ServerError { code: u16, text: String, error_type: Option<String>, backoff:
  Option<u32> }` (`wacore/src/request.rs:93`) é a origem exata do log
  `received a server error response: code=…`. **Não carrega JID** — quem chama já sabe o
  destino (`chat`/`&chat` já estão em escopo nos 3 pontos de envio sem log de detalhe).
- `Client::resync_app_state(collections, mode)` existe, mas é **por coleção de app-state**
  (contatos, chats, etc.), não por JID/chat específico. Não serve para "ressincronizar só
  aquele grupo".
- Retry automático de envio: não encontrado na lib. É responsabilidade de quem chama.

## RF1–RF4 — logout sem derrubar o processo

### Decisão de arquitetura
Em vez de confiar no comportamento espontâneo da lib após `LoggedOut` (não confirmado), o
`on_logged_out` passa a **disparar o mesmo mecanismo já usado por "tentar de novo" no
painel**: marcar um flag e notificar `st.restart`, deixando o `tokio::select!` existente em
`wa::run` (`src/wa.rs:425-431`) chamar `client.shutdown()` e devolver `ended = None` — caminho
já exercitado hoje, sem depender de uma variante de `RunCompletionReason` não confirmada.

### Mudanças
- `src/state.rs`, struct `Pairing` (linha ~36): novo campo `pub logged_out: bool` (default
  `false`), separado de `exhausted` — mensagens diferentes no painel (RF4), estado mais claro
  para quem debugar.
- `src/wa.rs`, `on_logged_out` (hoje linha 556-559): em vez de `exit(2)`,
  ```rust
  .on_logged_out(move |_| {
      let st = s_lo.clone(); // clone adicional de Arc<AppState>, igual aos outros callbacks
      async move {
          eprintln!("Sessão encerrada pelo WhatsApp. Pareando de novo...");
          st.lock_pairing().logged_out = true;
          st.restart.notify_one();
      }
  })
  ```
- `src/wa.rs`, loop de `run()` (linha ~420-453): depois que o `select!` resolve pelo braço do
  `restart.notified()` (`ended = None`), antes de rodar `build()` de novo:
  ```rust
  if st.lock_pairing().logged_out {
      let _ = std::fs::remove_file(session_db); // mesmo efeito do que o dono fazia na mão
      st.lock_pairing().logged_out = false;
  }
  ```
  Sem isso, o próximo `build()` reabriria o `session.db` com credenciais já mortas e
  provavelmente deslogaria de novo na hora — o loop de reconexão que o P8 proíbe, só que mais
  rápido que o `exit(2)` de hoje. Apagar o arquivo é seguro no Linux mesmo que algum handle da
  lib ainda esteja "aberto": `unlink` não invalida um fd já aberto, só o próximo `open()` (do
  `build()` seguinte) já pega caminho novo.
- **RF2/RF3 saem de graça**: como não há mais `exit()` nem `return Err` nesse caminho, o
  `tokio::select!` do `main.rs` (`serve` vs `wa::run`) nunca derruba o lado do painel por causa
  de logout, e não há retry automático de conexão — só o humano escaneando QR de novo decide
  reconectar (igual ao fluxo de "QRs esgotados" já existente).
- **RF4**: `src/panel/pages/pair.rs` (`pair_fragment`, linha ~13) já troca de tela sozinho
  quando `p.qr` chega de novo (o novo `build()` reinicia o pareamento e emite QR em ~1s via
  `on_qr_code`). **Decisão mínima**: não adicionar mensagem nova — o painel volta a mostrar o
  QR naturalmente, sem janela de tela quebrada perceptível. Se o dono preferir um aviso
  explícito "sessão encerrada pelo WhatsApp" na janela entre o logout e o QR novo, dá pra
  renderizar `p.logged_out` em `pair_fragment` com 1 bloco de texto — fica como item opcional
  em `tasks.md`, não bloqueia o resto.

## RF5–RF7 — diagnóstico e mitigação de erro de envio

### RF5 — log com detalhe e chat (sempre)
Hoje só 2 dos 5 pontos de envio já logam o texto do erro (`download/handle.rs`, `audio.rs`,
usando `st.dbg("<cat>_erro_envio", &e.to_string())`); os outros 3 descartam com `Err(_)`:
`src/wa.rs:149`, `src/wa.rs:412`, `src/stickers/mod.rs:692`. Uniformizar os 3 para o mesmo
padrão dos outros:
```rust
Err(e) => {
    st.dbg("erro_envio", &e.to_string());
    st.push_event("erro_envio", chat); // já tem o JID em escopo
}
```
`SendError` (`src/send/mod.rs:48`, variantes `Client`/`Iq`/`NotLoggedIn`/
`InvalidRequest`/`NoRecipientDevice`/`PrimaryDeviceRejected`/`Internal`) já implementa
`Display` (os outros call sites já usam `.to_string()`), então não precisa de parsing manual
pra isso — só parar de descartar o erro.

### RF6 — qual mitigação automática, se alguma
Com a API confirmada, a conclusão é:
- **Resync de app-state**: não se aplica. É por coleção (contatos/chats/etc. da conta), não
  por chat. O sintoma relatado (WhatsApp Web também falhava **naquele grupo específico**)
  indica corrupção do lado do servidor do WhatsApp pra aquele grupo, não cache local — resync
  de app-state não teria efeito e arriscaria tocar em dados não relacionados. **Descartado.**
- **Retry com backoff**: o próprio `IqError::ServerError` carrega `backoff: Option<u32>` — o
  servidor do WhatsApp já informa quanto esperar. Implementar **um retry único**, só quando
  `backoff` vier preenchido, dormindo exatamente esse tempo antes de tentar de novo:
  ```rust
  fn espera_retry(backoff: Option<u32>) -> Option<Duration> {
      backoff.map(|s| Duration::from_secs(s as u64))
  }
  ```
  (função pura, testável sem precisar construir um `SendError` real). Se a 2ª tentativa também
  falhar, cai no log normal (RF5) — sem retry em cadeia, sem loop (P8).
- **Erro sem `backoff`** (como o do incidente: `backoff=None`): nenhuma mitigação automática
  cabe — vira RF7, log claro + aceitar que é limite do WhatsApp.

### RF7 — limite conhecido
Documentar (no `help.rs`/README ou comentário perto do log, a decidir em `tasks.md`): erro de
envio restrito a um chat específico, sem `backoff` do servidor, é fora do alcance do bot —
ação manual do dono (sair/entrar do grupo, esperar, ou re-parear) já é o remédio observado.

## Riscos e mitigação
- **P8 (sem loop de reconexão)**: respeitado — apagar `session.db` antes do próximo `build()`
  evita logout-reconnect imediato; retry de envio é único e só quando o servidor sinaliza
  `backoff`.
- **P4 (sessão fora de log)**: nada novo loga QR/código/sessão; `e.to_string()` do `SendError`
  é erro de protocolo (código/texto/backoff), não conteúdo de mensagem.
- **P7 (simples)**: zero dependência nova; reusa `tokio::sync::Notify` e `client.shutdown()`
  já existentes.

## Estratégia de teste
- `cargo test`: `Pairing.logged_out` default `false`; `espera_retry()` com `Some`/`None`;
  (se adicionada) a troca de texto em `pair_fragment` quando `logged_out = true`.
- Só com WhatsApp real: deslogar de propósito (celular → "encerrar sessão") e confirmar que o
  processo não cai, o painel continua respondendo, `session.db` é apagado e um QR novo aparece
  sem reiniciar o serviço. Bloqueado até o dono re-parear o celular (spec 017, pergunta aberta).
- O retry por `backoff` não dá pra testar contra o incidente real agora (`backoff=None` nesse
  caso) — só unitário na função pura.

## Riscos/dúvidas para o dono revisar
1. Não confirmei lendo o corpo completo de `Client::logout()`/`run()` da lib se, por conta
   própria (sem o `shutdown()` manual que estou adicionando), a lib tentaria reconectar com
   credenciais mortas antes do nosso `on_logged_out` disparar — o plano contorna isso forçando
   `shutdown()` nós mesmos, mas vale validar no teste real do item acima.
2. Apagar `session.db` via `std::fs::remove_file` direto do código (em vez de só o dono apagar
   na mão) é novo: teoricamente seguro no Linux mesmo com handle antigo aberto, mas é a 1ª vez
   que o bot manipula esse arquivo sozinho — peço atenção extra no teste real.
3. RF6 descarta resync de app-state e usa só retry guiado por `backoff`; é uma aposta — pode
   não resolver nada parecido com o incidente relatado (que tinha `backoff=None`), e nesse caso
   RF7 (log + limite conhecido) é o que realmente "resolve" o seu caso específico.
4. RF4 ficou minimalista (sem mensagem nova de "sessão encerrada", só o QR reaparecendo): diga
   se quer o aviso explícito antes de eu fechar `tasks.md`.
5. Teste real do logout e do erro 400 seguem bloqueados até você re-parear o celular — o
   `tasks.md` vai separar "código" de "validação com WhatsApp real" como já fizemos antes.
