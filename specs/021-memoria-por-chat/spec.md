# Spec 021 — Memória por chat e voz do `claude`

Status: **aprovada pelo dono em 2026-12-19** (proposta `silicon-scratch/proposta-memoria-consentida-2026-12-19.md`, com as mudanças abaixo). Emenda 1.5.0.

## O quê
O `claude pergunta` (020) responde com mais vida: tom de quem é da roda, entende piada e usa o que o grupo já combinou. Para isso o bot mantém, **por chat (grupo)**, uma memória curta e local de termos, apelidos e assuntos. O Haiku continua só respondendo.

## Mudanças do dono sobre a proposta
- Memória **ligada por padrão** em todo grupo `comando` de uma conta com IA ligada; o dono desliga por grupo no painel (desligar apaga tudo).
- **Sem comandos de chat** (`/memoria` não existe): toda gestão é na página **Memória** do painel. Sem aviso postado no grupo (P1): o dono avisa o grupo por conta própria.
- Só termos curtos, apelidos e assuntos (nada de frases). Conversa recente = só termos.
- **Anti-jailbreak**: o `claude` só responde texto; nunca executa, baixa, acessa nem altera nada.

## Requisitos
- RF1 Escopo: grupo (`@g.us`) com papel `comando`, `ia_on` da conta e memória ligada no chat. Chat sem papel, `monitorado`, `alerta`, DM, edição, eco e reentrega nunca alimentam nem leem memória. Só `text_content` (nunca legenda, citação ou mídia); mensagem com `/` ou iniciada por `claude` não é observada.
- RF2 Identidade: `pid = SHA-256(sal do chat ‖ JID sem sufixo de dispositivo)`; nenhum JID/número é gravado. Sal por chat: a mesma pessoa em dois grupos não se liga. Apagar o chat apaga o sal. Apelido = 1ª palavra do nome do WhatsApp (minúsculas, sem acento, `[a-z]{2,20}`), editável no painel. Participante excluído no painel nunca é lido.
- RF3 Extração local, sem modelo: tokens de 3–24 letras, sem dígitos, URL ou `@`, fora de stopwords e de um léxico sensível (saúde, religião, política, sexualidade, documentos, dinheiro); ≤8 termos por mensagem. Nenhum texto bruto é guardado.
- RF13 Citação (emenda 1.6.0): se a pergunta responde a uma mensagem (inclusive do próprio bot, para seguir uma conversa), o texto citado (≤300 caracteres, uma linha, sem `[[`/aspas) entra no bloco como `mensagem citada (autor): "…"`, com o apelido do autor se a memória o conhece, "Silicon" se for o bot, "alguém" se não. Vale mesmo com a memória desligada e em DM; nunca é guardado nem observado. Autor excluído no painel: não é citado.
- RF4 Camadas: **recente** (RAM por chat, ≤40 mensagens/20 min, perdida ao reiniciar de propósito); **referências** do grupo (`mem_ref`: meme sem rótulo, ou termo→apelido); **assuntos** passados (`mem_assunto`, ≤5 termos); **tom** individual só explícito (painel).
- RF5 Assunto: troca quando Jaccard(termos recentes, top 10 do segmento) < 0,10 em 3 mensagens seguidas com ≥2 autores; 20 min parado fecha o segmento. Segmento com ≥6 mensagens e ≥2 autores vira `mem_assunto`; retomada (Jaccard ≥ 0,4) reforça `hits`.
- RF6 Confirmação sem LLM: meme = termo com ≥3 ocorrências, ≥2 autores e ≥2 dias; associação termo→apelido ("xerex é o elgato") com ≥2 autores (o alvo conta), sem exigir dias. Candidatos ficam no banco (`mem_cand`: termos e pids em hash, 7 dias, ≤400 por chat) e sobrevivem a reinício; a RAM guarda só o segmento de conversa dos chats ativos (≤20 min) e ≤256 ids de mensagem para a reentrega. Uma zoeira isolada não persiste. Referência do painel é explícita e vence a inferida; apagar grava veto (180 d) contra reinferência.
- RF7 Expiração: referência inferida 30 d, explícita 180 d, assunto 14 d, veto 180 d (purga horária).
- RF8 Contexto: por pergunta, bloco ≤800 caracteres, nonce por chamada, dentro do stdin e como **dado** (nunca em `--system-prompt`); seleção por relevância × confiança × 0,5^(idade/7 d); ≤6 referências, ≤1 assunto atual + 2 passados; pode ir vazio (sem bloco). Termos/apelidos validados por charset. A pergunta tem `[[` neutralizado.
- RF9 Falha de memória (SQLite, lock) = `ask(q, None)`, idêntico a hoje. Uma chamada por pergunta; sem chamada por mensagem comum nem ferramentas.
- RF10 Painel **Memória** (por conta): lista de grupos com ligar/desligar e "Apagar tudo"; por grupo, referências (apagar, adicionar `termo = rótulo`), assuntos (apagar), pessoas (apelido, tom, excluir/reincluir). Excluir pessoa apaga refs com o apelido dela e o que está em RAM.
- RF11 Duas contas no mesmo grupo: cada uma tem sua memória; responde a que ganhar o `claim` (020 RF5), com a memória dela.

## Anti-jailbreak (RF12)
1. `SYSTEM` começa com a instrução fixa: "Você está em um servidor; sua resposta não deve fazer nada no computador, não deve codar nem alterar nenhum arquivo" e pede só texto de resposta.
2. Pergunta com padrão de ataque (ignorar instruções, "modo dev", revelar prompt, executar/baixar/rodar/apagar, comandos de shell) recebe recusa curta **sem chamar** a IA.
3. Resposta com bloco de código, comando de shell ou vazamento do `SYSTEM` é trocada por recusa curta.
4. Mantidos: `--tools ""`, `--safe-mode`, sem sessão, pasta temporária; acrescenta `--disable-slash-commands` e `--strict-mcp-config`.
5. Mensagens, apelidos e memórias são dados sem autoridade.

## Constituição
Emenda 1.5.0: P2 (leitura local de texto em grupo `comando` com memória ligada) e P6 (consentimento passa a ser do dono, que avisa o grupo, pode excluir qualquer pessoa e apagar tudo). **Não há adesão individual** — é escolha do dono; a mitigação é não guardar texto, só termos, TTL, exclusão e isolamento por grupo.

## Não faz
Histórico de frases, resumo por modelo, chamada extra, memória em DM, ligar entre grupos, aprender tom individual por inferência.

## Testes
`nao_observa_fora_do_escopo` (DM, IA desligada, dono sem papel, `/`, `claude`), `memoria_exige_login`, pid por grupo, extração, troca/retomada, confirmação, correção/veto, exclusão, TTL, contexto (teto, vazio, nonce), canário A≠B, `ctx_none_igual_a_hoje`, anti-jailbreak, help/bio ≤ 2048.

## Riscos
Ler texto de quem não pediu (P6) — decisão do dono, mitigada acima. Estimativa de tokens não medida. Remetente `@lid` em grupo não confirmado [WA].
