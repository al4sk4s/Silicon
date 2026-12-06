# Tarefas 012 — `/baixar` com YouTube e opção de qualidade

Spec: `spec.md` · Plano: `plan.md`. Decisões do dono (06/12/2026): `MAX_TOTAL` 500 MB só no caminho do yt-dlp (gallery-dl segue 100 MB); timeout do YouTube = 5× `dl_timeout_s` (padrão 600 s); RAM com 500 MB medir no [WA]; live recusada pelo stderr do yt-dlp (sem pré-checagem); qualidade `best|1080|720|480`, padrão 720p, só vale no YouTube.

Contrato de nomes (para os workers em paralelo): `Platform::YouTube` (`name()` = `"youtube"`), `DlError::Live`, `pub enum Quality { Best, H(u32) }` em `src/download/mod.rs`, `build_args(url, out_dir, cookies, plat, q: Quality)`, `fetch(..., q: Quality)`.

Legenda: **S** = scout (haiku, só leitura) · **W** = worker (sonnet, edita; não compila nem commita) · **P** = principal (compila, integra, commita) · `∥` = pode rodar em paralelo (sem cargo) · `▣` = serializado (cargo `-j1`, um por vez) · `[WA]` = só valida com WhatsApp real.
Fechar com `cargo fmt`, `cargo clippy -j1 -- -D warnings`, `cargo test -j1`. Commit + push (fast-forward) ao fim.

## Onda 0 — Reconhecimento (∥)
- [x] **T1 (S ∥)** Ler `download/{mod,url,ytdlp,cookies}.rs`, `config.rs` (`cookies_key`, teste `cookies_status_roundtrip`) e `panel/pages/downloader.rs` (`PLATS`); listar assinaturas reais de `build_args`, `fetch`, `classify`, `validate`, os testes que citam as 3 plataformas ou `BAD_HOST`/`NO_URL` (contagem 5) e todos os chamadores de `build_args`/`fetch`/`MAX_TOTAL`/`--max-filesize`. Pronto: nota curta (assinaturas + linhas) ao principal. · dep: —

## Onda 1 — Peças independentes (W ∥ entre si; arquivos diferentes, sem build)
- [x] **T2 (W ∥)** `download/mod.rs` + `download/url.rs`: `Platform::YouTube`; `DlError::Live` ("Não baixo transmissão ao vivo."); `pub enum Quality { Best, H(u32) }` (+ `Default` = `H(720)`); `TooBig` ajustado; as 5 frases de `BAD_HOST`/`NO_URL` citam YouTube (teste das 5 variações segue válido). `validate`: `youtube.com`/`youtu.be` (cobre `m.`, `music.`, `/shorts/`). Testes: watch, youtu.be, shorts, music, `m.`; maus: `youtube.com.evil.io`, `notyoutube.com`, `youtu.be@evil.com`. Pronto: código + testes escritos. · dep: T1
- [x] **T3 (W ∥)** `download/ytdlp.rs`: `build_args(..., plat, q)` — YouTube troca o `-f` por `bv*[height<=N][vcodec^=avc1]+ba[acodec^=mp4a]/bv*[height<=N]+ba/b[height<=N]/b`; `Best` sem `height<=`, com `-S "res,vcodec:h264"`; `--max-filesize 500M` no yt-dlp (todas as plataformas), `--no-playlist` e `--` antes da URL mantidos; demais plataformas com o `-f` atual e `q` ignorado. `fetch(..., q)` repassa. `classify`: `live`/`is live`/`premiere`/`will begin` → `Live`; `sign in to confirm`/`age`/`not a bot` → `LoginRequired` (antes de `NotFound`). Testes: cada altura, `best`, opção ignorada fora do YouTube, stderrs reais do YouTube (age gate, live, "Video unavailable"), teste do script falso com `YouTube`. Pronto: código + testes escritos. · dep: T1
- [x] **T4 (W ∥)** Cookies e painel: `config.rs` `cookies_key` aceita `youtube` (teste `cookies_status_roundtrip` troca o `is_err()` de youtube por `ok`); `download/cookies.rs` `json_to_netscape` ramo `YouTube => "youtube.com"` + teste; `panel/pages/downloader.rs` `PLATS` ganha `(Platform::YouTube, "YouTube", "https://www.youtube.com/watch?v=...")` com aviso "a conta do cookie pode ser sinalizada pelo Google; use conta secundária" (sempre escapado; nunca exibir cookie). Pronto: código + testes escritos. · dep: T1

## Onda 2 — Fluxo do `/baixar` (principal)
- [x] **T5 (P)** `download/handle.rs`: `pub fn parse_opts(arg) -> (Quality, &str)` pura (primeiro token `best|1080|720|480` sem caixa; `4k` ou opção depois do link = sem opção; padrão `H(720)`), lida **antes** de `url::first_url`; `MAX_TOTAL` = 500 MB só no caminho do yt-dlp (gallery-dl segue 100 MB; foto > `MAX_IMAGE` como hoje); `MAX_VIDEO` ≈ 100 MB (acima = documento com aviso de 1 linha já existente); timeout do `fetch` do YouTube = `dl_timeout_s × 5`, demais plataformas igual; passa `q` ao `fetch`; Debug `baixar_yt_ok` (bytes, altura escolhida) e `baixar_yt_recusa` (motivo; só host). Nada de URL completa em log. Testes: `parse_opts` (`best <link>`, `1080 <link>`, `720`, `480`, só link, `4k <link>`, opção depois do link). Pronto: compila e integra T2–T4. · dep: T2, T3, T4

## Onda 3 — Build e teste (▣ serializado, `-j1`, um por vez)
- [x] **T6 (P ▣)** `cargo fmt`; `cargo clippy -j1 -- -D warnings`; `cargo test -j1`; corrigir o que quebrar (integração T2–T5). Pronto: três verdes. · dep: T5

## Onda 4 — Ajuda (∥ para escrever, ▣ para testar)
- [x] **T7 (W ∥)** `src/help.rs`: `CMDS` `baixar` com sintaxe `best|1080|720|480`, exemplos (`/baixar 1080 <link>`), "padrão 720p", "teto 500 MB, acima de 100 MB vai como arquivo"; `NOVIDADES` cita YouTube e qualidade. Pronto: texto escrito, bio ≤ 2048. · dep: T5 (comportamento final)
- [x] **T8 (P ▣)** `cargo fmt`, `clippy -j1 -D warnings`, `cargo test -j1` (inclui bio ≤ 2048). · dep: T6, T7

## Onda 5 — Fechamento (P)
- [x] **T9 (P)** Marcar `[x]`; spec → "implementada"; conferir `git diff` sem segredos (`*.db`, `session/`, `.env`, cookies; `ideias/` fora); commit + `git push` fast-forward. · dep: T8
- [x] **T10 (P ▣)** `cargo build --release -j1`; conferir que `target/release/silicon` é do código atual. Deploy: `../silicon-scratch/deploy.sh` (dono) ou, a pedido explícito, `scp` + ssh ao servidor (senha do sudo fornecida na hora, nunca gravada). Avisar "build pronto" e que o dono rode `/updatedc` no grupo. · dep: T9
- [x] **T11 (P)** Atualizar `projeto.md` e o diário do vault; `/gerar-prompt` (implementacao) para a [4/4], spec 013. · dep: T10

## Só no WhatsApp real `[WA]`
- [ ] **T12 [WA]** Short e vídeo normal: `/baixar <link>` sai em ≤ 720p; `/baixar best` ≥ 1080p quando couber; `/baixar 480` menor.
- [ ] **T13 [WA]** Vídeo de 100–500 MB sai como documento; > 500 MB recusa em 1 linha.
- [ ] **T14 [WA]** Restrito por idade: sem cookie → recusa clara; com cookie do painel (Testar) → baixa.
- [ ] **T15 [WA]** Live/estreia → "Não baixo transmissão ao vivo."; playlist (`?list=`) baixa só o vídeo do link.
- [ ] **T16 [WA]** Medir RAM do servidor e tempo com ~500 MB (se estourar, baixar `MAX_TOTAL`; se o timeout de 600 s não bastar, ajustar o fator).

## Paralelismo
- **Em paralelo (sem build):** T1; depois T2 ∥ T3 ∥ T4 (arquivos diferentes; contrato de nomes acima); T7 depois do T5.
- **Serializado (cargo `-j1`):** T6 → T8 → T10, um por vez; nenhum worker roda cargo.
- **Principal sozinho:** T5, T9, T11 (integração, git, vault).
