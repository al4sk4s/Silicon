# Plano — Spec 018

## Decisões
- Reaproveitar a tabela `settings` (`config.rs` `get`/`set`) e o padrão de
  `settings_cat_post` + `apply_settings`; nada de storage novo.
- "Tempos" = nova categoria em `settings.rs` (lista de categorias em `settings.rs:4-30`).
  Chaves existentes ficam (mesma chave, sem migração) exceto `delay_*` (clamp ≥ 1 s).
- Pareamento: `pair_method`/`pair_phone` em `config.rs` (getters/setters com validação);
  `main.rs:180-185` só semeia do env se vazio. `Pairing.phone` deixa de ser fonte da
  verdade: `wa::run` lê `config` a cada iteração do loop (wa.rs:461).
- "Digitando…": `client.chatstate().send_composing/send_paused` (lib rev eeb24da,
  `src/features/chatstate.rs`). Fica num helper único junto de `pause` (wa.rs:191) para
  todo envio passar por ele.
- Bugs A/B no loop de `wa::run` (wa.rs:458-500): dropar `bot`/`client` antes de apagar,
  remover `session.db{,-wal,-shm}`; ramo `else` (wa.rs:482-485) vira espera + log em vez de
  `Err`.

## Passos (ordem)
1. RF7/RF8 em `wa.rs` + teste (função pura `session_files(path) -> [PathBuf;3]`).
2. `config.rs`: `pair_method`, `pair_phone`, `dl_timeout_s` setter, clamp de delay ≥ 1 s;
   testes.
3. `wa.rs`/`main.rs`: ler método/número do config; `on_connected` não zera `phone`.
4. Painel `/pair`: duas opções, textos, método ativo, prazos read-only; POST grava config.
5. Painel Tempos: categoria, textos humanos, validação P8, read-only da lib.
6. Digitando…: helper + setting `typing_on`.
7. `/gerar-prompt`, projeto.md no cofre, diário.

## Delegação
- Passos 1–3: eu/worker sequencial (compilam; `-j1`, um build por vez).
- Passo 4 e 5: worker (sonnet) cada, em série; textos em PT-BR revisados por mim.
- Passo 6: eu, após confirmar API real na lib.
- Pesquisa em lib: scout.

## Riscos
- Remover `-wal` com conexão aberta: dropar `bot` primeiro; verificar em teste manual.
- `send_composing` em chat inexistente pode falhar: ignorar erro (best-effort).
- Mudar clamp pode alterar comportamento atual: migração suave (valores < 1 s → 1 s).
