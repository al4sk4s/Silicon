# Plano 019 — Multi-sessão

## Decisões técnicas
- `AppState` **já é "uma conta"**: ele continua assim. Compartilhado entre contas (via `Arc`):
  sessões do painel (`Sessions`), `RateLimiter`, store **global**, semáforo global de tarefas
  pesadas, lista de contas (metadados + `Weak<AppState>`) e um canal de comandos ao supervisor.
- Store global = `silicon.db` da raiz (senha, `bind`, `contas`, `heavy_max`). `AppState::pw_store()`
  devolve o global; sem global (testes) cai no próprio store. Cada conta tem seu `Store` em
  `contas/<id>/silicon.db` (mesmo esquema).
- Migração (`contas::migra_legado`): se não há `contas` no global, `VACUUM INTO` copia o
  `silicon.db` atual para `contas/principal/silicon.db` (sem a senha), move `session.db*`, grava
  `contas=principal`. `commands_on=1` na migrada. Idempotente.
- **Supervisor** (em `main.rs`): dono dos `Arc<AppState>`, das tasks `wa::run` e da tabela de
  roteadores. Recebe `Cmd::{Criar,Remover,Reiniciar,Abrir...}` do painel por mpsc. Fim de
  conta com `Err` → encerra o processo (systemd reinicia).
- Painel: um roteador por conta (o `router(st)` atual, sem mudar handlers). Um despachador de
  entrada pega `/c/<id>/*`, tira o prefixo, chama o roteador da conta e **reescreve** o HTML
  (`href="/…"`, `action="/…"`, `data-poll="/…"`) e o `Location` para manter o prefixo. `/contas*`
  e `/assets` ficam fora do prefixo. Qualquer outra rota → redireciona para `/contas`.
- Toggle `commands_on` (setting por conta): em `on_message`, desligado ⇒ só passa mensagem do dono
  (`Action::Owner`/`admin`); nenhum papel responde.
- `/JID self|chat|group` em `wa.rs`, `owner_only` na tabela `CMDS` (some do `/help` de comuns).
- Limite global: `dl_sem` vira `Arc<Semaphore>` compartilhado, capacidade `heavy_max` (padrão 2).

## Arquivos
`src/contas.rs` (novo), `state.rs`, `config.rs`, `main.rs`, `wa.rs`, `help.rs`,
`panel/{mod,auth,guard,layout}.rs`, `panel/pages/{contas,mod,settings}.rs`, `deploy/` (nota).

## Riscos
- Reescrita de HTML: só `href|action|data-poll`; teste cobre prefixo, `/assets`, `/contas`.
- Sessão de uma conta nunca apagada por outra: `session.db` por conta, caminhos distintos.
- P4: `contas/` 0700; nada de QR/código em log.
