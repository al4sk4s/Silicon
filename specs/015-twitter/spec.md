# Spec 015 — Twitter/X no `/baixar` e no `/audio`

Status: **aprovada pelo dono em 2026-12-06** · Depende de: 004-downloader, 009 (fotos/gallery-dl), 012 (cookie opcional, teto 500 MB), 013 (`/audio`), 008 (ajuda)

## Por quê
O pessoal cola link de tweet no grupo (vídeo, GIF, fotos) e hoje o bot recusa: `x.com`/`twitter.com` não estão na lista de domínios. Mesma coisa que já existe para TikTok, Instagram, Facebook e YouTube.

**Facebook fica de fora:** já funciona (spec 009: vídeo/Reel via yt-dlp, fotos via gallery-dl); decisão do dono em 2026-12-06 de não mexer. Validar fotos/álbum do Facebook segue como item `[WA]` da 009.

## Histórias
- `/baixar <link de tweet>` com vídeo → o bot manda o vídeo.
- Tweet com GIF → vai como vídeo em loop (no X o GIF é um mp4).
- Tweet com 1–4 fotos → vão como álbum (igual Instagram).
- **Respondo** uma mensagem com link de tweet usando `/baixar` → mesmo resultado.
- `/audio <link de tweet com vídeo>` → só o som, MP3 (herda da 013).
- Tweet protegido, sensível ou que exige login → recusa em 1 linha; com cookie no painel, baixa.
- Tweet só de texto, apagado ou privado → 1 linha com o motivo.

## Requisitos funcionais
- **RF1 Domínios:** `twitter.com` e `x.com` (e subdomínios reais, `mobile.`, `www.`) entram na lista única do `url::validate` como `Platform::Twitter` (`name()` = `"twitter"`). Valem para `/baixar` e `/audio` (a 013 usa a mesma lista).
- **RF2 Domínios de embed:** `fixupx.com`, `fxtwitter.com`, `vxtwitter.com` (e `fixvx.com`) são aceitos e **reescritos para `x.com`** mantendo só o caminho (`/<usuario>/status/<id>`); o bot nunca busca o host de embed.
- **RF3 `t.co`:** fora do escopo (decisão do dono, 2026-12-06): não há cliente HTTP no projeto; `t.co` cai em "link não suportado".
- **RF4 Vídeo e GIF:** yt-dlp (`-f` padrão das outras plataformas, `--no-playlist`, teto como TikTok/Instagram: 100 MB; acima de `MAX_VIDEO` vai como documento, como hoje). GIF do X (mp4 sem áudio, curto) enviado com `gif_playback`.
- **RF5 Fotos e carrossel:** tweet sem vídeo cai no gallery-dl (mesmo fluxo de fallback da 009: yt-dlp `NotFound` → gallery-dl), até 4 fotos como álbum; foto > 16 MB descartada e registrada, como hoje. Tweet misto (foto + vídeo) segue as regras de álbum da 009.
- **RF6 Só o tweet do link:** não segue tweet citado, resposta nem thread (`--no-playlist`; gallery-dl limitado ao tweet do link). Texto do tweet **não** vai como legenda.
- **RF7 Login opcional:** cookie `twitter` no painel (Downloader → Testar), igual ao do YouTube, com o aviso "a conta do cookie pode ser sinalizada; use conta secundária". Sem cookie: exige-login → `DlError::LoginRequired` (mensagem existente). O cookie nunca aparece em log, painel ou git; cópia 0600 no tempdir.
- **RF8 Falhas:** variações existentes (link ruim, não achou, login, ocupado, tempo esgotado) + tweet sem mídia → tweet sem mídia usa a mensagem de "não encontrado" já existente (sem variante nova). Sem nova tentativa.
- **RF9 Debug:** `baixar_tw_ok` (tipo vídeo/gif/fotos, bytes) e `baixar_tw_recusa` (motivo; só o host, sem URL completa, sem usuário).
- **RF10 Ajuda:** `/help baixar` e `/help audio` citam Twitter/X; `NOVIDADES` (bio ≤ 2048) em `src/help.rs`; avisar o dono para `/updatedc`.

## Não funcionais
- **P1/P2/P3:** só em chat `comando`, só responde a quem chamou, nunca inicia.
- **P7:** sem crate nova; yt-dlp e gallery-dl já instalados. A requisição do `t.co` usa o que o projeto já tem (sem dependência HTTP nova; se não houver, `t.co` sai do escopo e vai para "Perguntas em aberto").
- **P8:** mesmas travas do `/baixar` (limite/min, semáforo de 1 download, atraso 1–2 s).
- **Segurança:** SSRF — host validado antes de qualquer requisição; reescrita de embed e `t.co` nunca deixam o bot buscar domínio fora da lista.

## Fora do escopo
- Texto do tweet como legenda, thread, tweet citado, Spaces, transmissões ao vivo, perfis/listas, mídia de DMs.
- Baixar de contas protegidas sem cookie.
- Facebook (já existe; ver "Por quê").
- Alias novo (`/tw`).

## Critérios de aceite
1. `validate` testado: `x.com`, `twitter.com`, `mobile.twitter.com`, `fixupx.com`, `vxtwitter.com` (reescrito para `x.com`); maus: `x.com.evil.io`, `notx.com`, `twitter.com@evil.com`, `fakex.com`.
2. `classify` reconhece login exigido e tweet sem mídia nos stderrs reais do yt-dlp/gallery-dl (fixtures).
3. Teste do script falso do yt-dlp com `Platform::Twitter` e do cookie `twitter` (`config.rs`, `json_to_netscape`, `PLATS` do painel).
4. `[WA]`: vídeo; GIF (loop); 4 fotos (álbum); tweet só de texto (recusa); tweet sensível sem cookie (recusa) e com cookie (baixa); `/audio` de tweet com vídeo; link `fixupx.com`; link `t.co` (deve recusar).
5. `cargo fmt`, `clippy -D warnings`, `cargo test` verdes; bio ≤ 2048.

## Perguntas em aberto
- O gallery-dl instalado no servidor tem extrator `twitter` funcionando sem login? (medir antes do plano; X costuma pedir cookie para fotos.)
- Qual o formato real do stderr de login exigido do yt-dlp para X na versão do servidor (2026.12.06)? Capturar para a fixture.
