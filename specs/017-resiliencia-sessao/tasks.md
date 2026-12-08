# Tarefas — Spec 017: Resiliência de sessão e de envio por chat

Convenção: `[P]` = pode rodar em paralelo com outras `[P]` (não toca build). Serializado
(`-j1`) = qualquer tarefa que rode `cargo build/test/clippy`. `[WA]` = só valida com
WhatsApp real.

## 1. `Pairing.logged_out` (estado)
- **Entrega**: `src/state.rs`, struct `Pairing` (linha 36) ganha `pub logged_out: bool`
  (default `false`, igual aos outros campos via `#[derive(Default)]` já presente).
- **Pronto**: campo existe, `cargo build` compila, nenhum outro código quebra.
- **Depende de**: nada.
- **Quem**: `worker`.
- **Paralelo**: `[P]` com a tarefa 3 (não toca os mesmos arquivos).

## 2. `on_logged_out` não derruba o processo (RF1, RF3)
- **Entrega**: `src/wa.rs:556-559`, troca o `.on_logged_out(|_| async move { exit(2) })`
  por marcar `st.lock_pairing().logged_out = true;` e `st.restart.notify_one();` (sem
  `exit`), igual ao padrão de `plan.md`. Precisa clonar `Arc<AppState>` para dentro do
  closure (como os outros `.on_*` já fazem com `s_*.clone()` antes de `build()`).
- **Pronto**: `cargo build` compila; `exit(2)` não existe mais em `wa.rs`.
- **Depende de**: tarefa 1 (campo precisa existir antes de setar).
- **Quem**: `worker`.
- **Serializado**: sim (toca `wa.rs`, que a tarefa 3 também toca — rodar depois da 1,
  antes ou junto da 3 sem conflito de arquivo simultâneo).

## 3. Apagar sessão inválida antes de reconectar (RF1, RF2)
- **Entrega**: `src/wa.rs`, loop de `run()` (hoje linha ~418-454), depois que o
  `tokio::select!` resolve pelo braço `_ = st.restart.notified()` (`ended = None`) e
  antes do próximo `build(...)` no topo do `loop`: se `st.lock_pairing().logged_out`,
  `let _ = std::fs::remove_file(session_db);` e zera o flag. Remove também o comentário
  obsoleto na linha 444 ("Logout já saiu com código 2...").
- **Pronto**: `cargo build` compila; lógica cobre o caminho `logged_out` sem afetar o
  caminho existente de "QRs esgotados"/"tentar de novo" manual (que não deve apagar
  `session.db` à toa).
- **Depende de**: tarefa 1.
- **Quem**: `worker`.
- **Serializado**: mesma leva da tarefa 2 (mesmo arquivo).

## 4. Teste unitário: `Pairing.logged_out` default e ciclo
- **Entrega**: teste em `src/state.rs` (ou módulo de teste já existente) confirmando
  `Pairing::default().logged_out == false`.
- **Pronto**: `cargo test` verde.
- **Depende de**: tarefa 1.
- **Quem**: `worker`.
- **Paralelo**: `[P]` com tarefa 5/6 (arquivos diferentes), mas serializado com qualquer
  outra tarefa que rode `cargo test` ao mesmo tempo.

## 5. RF5 — log de erro de envio com chat e detalhe (3 pontos)
- **Entrega**: uniformizar `src/wa.rs:149`, `src/wa.rs:412` e `src/stickers/mod.rs:692`
  — troca `Err(_) => st.push_event("erro_envio", chat)` por:
  ```rust
  Err(e) => {
      st.dbg("erro_envio", &e.to_string());
      st.push_event("erro_envio", chat);
  }
  ```
  (ajustar `chat`/`&chat` conforme o escopo de cada ponto, como já está hoje).
- **Pronto**: os 3 pontos logam `e.to_string()` via `st.dbg`; `cargo clippy -- -D
  warnings` sem warning de variável não usada.
- **Depende de**: nada (independente do bloco de logout).
- **Quem**: `worker`.
- **Paralelo**: `[P]` com tarefas 1/4/6 (arquivos distintos: `wa.rs` compartilhado com
  2/3, então serializar build com elas; `stickers/mod.rs` é isolado).

## 6. RF6 — retry único guiado por `backoff` (função pura)
- **Entrega**: função nova `fn espera_retry(backoff: Option<u32>) -> Option<Duration>`
  (local ao módulo de envio mais próximo, ex. `src/wa.rs` ou `src/send` se existir tipo
  próprio) retornando `backoff.map(|s| Duration::from_secs(s as u64))`. Uso: nos 3 pontos
  da tarefa 5, ao receber `SendError`/`IqError::ServerError { backoff, .. }` com
  `backoff: Some(_)`, dormir o tempo indicado e tentar o envio **uma única vez de novo**
  antes de cair no log de erro; sem `backoff`, vai direto pro log (RF7, sem mitigação).
  Precisa extrair o `backoff` do erro — como os 3 pontos hoje descartam `_`, checar qual
  variante concreta cada chamada de envio retorna (`SendError` vs `IqError`) antes de
  escrever o `match`; se a extração do campo não for direta num dos 3 pontos, documentar
  como `shortcut` e aplicar só onde for direto.
- **Pronto**: `cargo test` cobre `espera_retry(Some(3))  == Some(Duration::from_secs(3))`
  e `espera_retry(None) == None`; `cargo clippy -- -D warnings` limpo; retry não entra em
  cadeia (no máximo 1 nova tentativa por envio).
- **Depende de**: tarefa 5 (reusa os mesmos 3 pontos já com log/estrutura prontos).
- **Quem**: `worker` (lógica isolada, mas tocar 3 call sites existentes exige cuidado —
  revisão final pelo principal antes de fechar).
- **Serializado**: com qualquer outra tarefa tocando `wa.rs`/`stickers/mod.rs`.

## 7. RF7 — documentar limite conhecido
- **Entrega**: comentário curto perto dos 3 pontos de log (tarefa 5/6) ou entrada em
  `src/help.rs`/README explicando: erro de envio restrito a um chat específico sem
  `backoff` do servidor é limite do WhatsApp, sem correção automática — ação manual
  (sair/entrar do grupo, re-parear) é o remédio observado.
- **Pronto**: texto existe, revisado pelo principal, PT-BR.
- **Depende de**: tarefa 6.
- **Quem**: principal.
- **Paralelo**: `[P]` com qualquer tarefa que não edite o mesmo arquivo de destino.

## 8. RF4 — aviso explícito "sessão encerrada" no painel — feito
- **Entrega**: `src/panel/pages/pair.rs`, `pair_fragment` ganhou o ramo
  `None if p.logged_out => {...}` ("O WhatsApp encerrou a sessão. Aguardando novo QR…").
  `p.logged_out` só é zerado em `on_qr_code`/`on_pair_code` (não mais logo após apagar
  `session.db`), para a mensagem ficar visível durante toda a espera.
- **Pronto**: `cargo test` cobre o novo texto (`pair_fragment_shows_logged_out_until_new_qr`).
- **Depende de**: tarefas 1-3.
- **Quem**: principal.

## 9. `cargo fmt && cargo clippy -- -D warnings && cargo test` (gate final)
- **Entrega**: build limpo com todas as tarefas de código (1-7, e 8 se aprovada)
  aplicadas.
- **Pronto**: os 3 comandos verdes.
- **Depende de**: todas as tarefas de código acima.
- **Quem**: principal.
- **Serializado**: sim, `-j1`, sozinho (nenhum outro build/subagente compilando junto).

## 10. `[WA]` Validação com WhatsApp real — logout gracioso
- **Entrega**: deslogar de propósito uma sessão de teste (celular → "encerrar sessão") e
  confirmar: processo não cai, painel continua respondendo, `session.db` é apagado, novo
  QR aparece, pareamento funciona de novo sem reiniciar o serviço (systemd).
- **Depende de**: tarefa 9.
- **Quem**: dono (bloqueado até re-parear o celular — ver `spec.md`, perguntas em
  aberto).

## 11. `[WA]` Validação com WhatsApp real — erro 400 por chat
- **Entrega**: confirmar, no grupo originalmente afetado (ou reprodução equivalente),
  que o log agora mostra chat + código + texto do erro; se `backoff` vier preenchido em
  algum caso real, confirmar que o retry único ocorre e loga o resultado final.
- **Depende de**: tarefa 9.
- **Quem**: dono (mesmo bloqueio da tarefa 10).

## 12. Atualizar `src/help.rs` e spec (se comportamento visível mudar)
- **Entrega**: se RF4 opcional (tarefa 8) for implementada, ou se RF7 virar texto visível
  em `/help`, atualizar `CMDS`/`NOVIDADES` em `src/help.rs` (regra permanente do
  `CLAUDE.md`) e rodar os testes de tamanho da bio.
- **Pronto**: `cargo test` verde; bio ≤ 2048.
- **Depende de**: tarefa 8 (se aplicável) e 9.
- **Quem**: principal.

## 13. Commit e push
- **Entrega**: commit único (ou poucos, por área) com build/test verdes, sem segredo no
  diff (`*.db`, `session/`), push para `origin` (fast-forward).
- **Depende de**: tarefa 9 (código) — **não** precisa esperar 10/11 (`[WA]`), que são
  validação manual contínua e podem ficar registradas como pendência no commit/PR se
  ainda não confirmadas.
- **Quem**: principal.

## Ordem de execução sugerida
1. `[P]` Tarefa 1.
2. Tarefas 2 e 3 em sequência (mesmo arquivo, dependem da 1).
3. `[P]` Tarefas 4, 5 em paralelo com 2/3 (arquivos distintos; serializar só o build).
4. Tarefa 6 (depende de 5).
5. `[P]` Tarefa 7 (depende de 6).
6. Tarefa 8 (feita).
7. Tarefa 9 (gate final, sozinha).
8. Tarefa 13 (commit/push).
9. Tarefas 10, 11 e 12 continuam como pendência `[WA]`/dono, sem bloquear o push do
   código.
