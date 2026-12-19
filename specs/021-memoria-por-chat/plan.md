# Plano 021
- `config.rs`: `SCHEMA_V3` (`mem_chat, mem_pessoa, mem_ref, mem_assunto, mem_veto`), `conn()` pub(crate).
- `memoria.rs` (novo): termos, RAM por chat (`Ram`), segmentos, `observa`, `contexto`, SQL via `impl Store`.
- `ia.rs`: novo `SYSTEM`, `suspeita()`, `filtra()`, `ask(q, ctx)`, flags extras.
- `wa.rs`: observa antes do `ia_flow`; passa o contexto.
- `state.rs`: `mem: Mutex<memoria::Ram>`. `hub.rs`: purga horária.
- `panel/pages/memoria.rs` + rota `/memoria` + item no NAV.
- `help.rs`: bio/ajuda. Spec 020 e constituição 1.5.0.
