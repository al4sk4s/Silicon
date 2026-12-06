# Spec 012 — `/baixar` com YouTube (vídeo e Shorts) e opção de qualidade

Status: **decisões aprovadas pelo dono em 2026-12-06; falta aprovar o texto** · Depende de: 004-downloader, 009, 008 (ajuda) · Constituição 1.1.0 (sem emenda: nenhum acesso de rede novo)

## Por quê
O grupo quer salvar vídeos do YouTube (normais e Shorts) sem sites cheios de anúncio. Hoje `validate` só aceita TikTok, Instagram e Facebook.

## Histórias
- `/baixar <link youtube>` (watch, youtu.be, shorts, `m.`/`music.`) → o bot manda o vídeo em até 720p.
- `/baixar best <link>` → maior qualidade que caiba no teto. `/baixar 1080|720|480 <link>` → altura máxima pedida.
- Vídeo com restrição de idade/login e **sem cookie** → 1 linha explicando; **com cookie** do YouTube anexado no painel → tenta.
- Link de playlist (`?list=`) → baixa só o vídeo apontado. Live ou estreia ao vivo → recusa em 1 linha.
- `/help baixar` explica as opções de forma curta e com exemplos.

## Requisitos funcionais
- **RF1 Plataforma:** `youtube.com`, `m.youtube.com`, `music.youtube.com`, `youtu.be`, `youtube.com/shorts/…` entram em `validate`/`classify` como `Platform::YouTube`. Um vídeo por comando.
- **RF2 Opção de qualidade:** `/baixar [best|1080|720|480] <link|resposta>`. **Só vale no YouTube** (nas outras plataformas a opção é aceita e ignorada, sem erro). Padrão (sem opção) = **720p**. `best` = maior formato que caiba no teto de tamanho (RF4). A altura vira filtro `-f bv*[height<=N]+ba/b[height<=N]` no `build_args` (parse puro e testado).
- **RF3 Sem limite de duração.** Quem manda é o teto de tamanho (RF4). Live/estreia (`is_live`) → recusa; playlist → só o vídeo do link (`--no-playlist`).
- **RF4 Teto de tamanho (todas as plataformas):** `MAX_TOTAL` sobe de 100 MB para **500 MB** (`--max-filesize 500M`). Até 100 MB (limite do WhatsApp para vídeo normal) vai como vídeo; acima, como **documento** (aviso de 1 linha), como já é hoje para o que passa de `MAX_VIDEO`. Em `best`, se nada couber, o bot desce de altura até caber; se mesmo o menor não couber, recusa em 1 linha.
- **RF5 Restrição de idade / login:** sem cookie → mensagem própria ("precisa de login"; já existe a variação). Com cookie em `data/cookies/youtube.txt` (mesmo fluxo do painel: anexar, **Testar**) → usado, em cópia 0600 no tempdir apagada ao fim. Sem tentar contornar de outro jeito. Aviso no painel: conta do cookie pode ser sinalizada pelo Google; usar conta secundária.
- **RF6 Recodificação:** mesmo pipeline do vídeo (H.264/AAC, ffprobe, recodifica se preciso). Vídeo longo/grande: recodificação só se o codec não for aceito (YouTube costuma vir VP9/AV1 + Opus → pede `-f` com `vcodec^=avc1` e `acodec^=mp4a` quando houver, antes de recodificar).
- **RF7 Falhas:** as 5 variações atuais; mais "ao vivo" e "grande demais". Sem laço, sem nova tentativa.
- **RF8 Limites:** mesmo limite por minuto, semáforo e timeout do `/baixar`; o **timeout sobe** proporcional ao teto (a medir no [WA]). Tempdir sempre apagado; `--` antes da URL; sem shell.
- **RF9 Debug:** `baixar_yt_ok` (bytes, altura escolhida), `baixar_yt_recusa` (motivo); sem URL completa, só host.
- **RF10 Ajuda:** `src/help.rs` — `/help baixar` com sintaxe de qualidade e exemplos; `NOVIDADES` (bio ≤ 2048).
- **RF11 Painel:** cartão de cookies ganha a plataforma **YouTube** (reaproveita o componente das outras).

## Não funcionais
- **P1/P2/P3:** só responde a quem chamou, em chat `comando`; nunca inicia.
- **P7:** sem crate novo; usa o `yt-dlp` já sondado no boot. Atualizar o yt-dlp é manutenção do dono (YouTube quebra com frequência).
- **RAM:** `upload(bytes)` do whatsapp-rust carrega o arquivo na memória; 500 MB precisa de medição no servidor ([WA]); se estourar, baixar o teto.

## Fora do escopo
- Fotos/posts da aba Comunidade, playlists, canais, legendas, transmissões ao vivo.
- **Link temporário em mrrow.com.br (15 min)** para arquivos acima do teto: ideia futura, é servidor exposto à rede (precisa de emenda na constituição e spec própria).
- Contornar restrição de idade sem cookie.
- Áudio do YouTube: spec do `/audio`.

## Critérios de aceite
1. Testes: `classify`/`validate` para watch, youtu.be, shorts, music; `parse_cmd` para `best|1080|720|480` com link e sem; `build_args` com cada altura e `--no-playlist`; opção ignorada fora do YouTube.
2. `/baixar <link>` padrão sai em ≤ 720p; `/baixar best` ≥ 1080p quando couber.
3. Vídeo de 100–500 MB sai como documento; > 500 MB recusa.
4. Restrito por idade: sem cookie → recusa clara; com cookie válido → baixa.
5. `cargo fmt`, `clippy -D warnings`, `cargo test` verdes; bio ≤ 2048.

## Perguntas em aberto
- RAM com 500 MB e timeout do upload: medir no [WA] (RF4/RF8).
