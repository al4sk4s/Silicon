# Constituição do Silicon

> Versão 1.6.0 · Ratificada em 2026-11-19 · Emenda 1.6.0 em 2026-12-19 · Autor: Al4sk4s
> 1.6.0: a pergunta `claude` que responde a uma mensagem leva o texto citado (≤300 caracteres, só como dado daquela chamada, nunca guardado); autor excluído no painel não é citado. Candidatos a meme passam a ficar no banco (termos e pids em hash, 7 dias), não na RAM.
> 1.5.0: P2 admite memória local por grupo `comando` (termos, apelidos e assuntos, sem texto bruto), ligada por padrão e gerida só no painel; P6 passa o consentimento ao dono (spec 021).
> 1.4.0: P1/P2 admitem o gatilho `claude pergunta` (sem barra) só em chat `comando` com IA ligada pelo dono; P4 cobre o login/token do Claude Code; a pergunta (só o texto) passa pelo Claude Code local, que a envia à Anthropic (spec 020). 1.3.0: "O que é o Silicon" passa a admitir até duas contas e grupos de até ~10 pessoas (spec 019). 1.2.0: P10 (diretrizes do WhatsApp). 1.1.0: P1/P2 ganham a exceção "mensagens do dono" (spec 004). 1.0.0: ratificada. (0.2.0: P1 ganha exceção do alerta ao dono; P2 ganha papéis; P5 libera LAN com senha.)
> Uma spec, plano ou código que contrarie a constituição está errado — quem muda é a
> spec/plano/código, não a regra. Mudar regra: discutir com o dono e subir a versão
> (MAJOR = remove/inverte · MINOR = adiciona · PATCH = só texto).

## O que é o Silicon
Bot de WhatsApp em Rust, de terminal, de uso pessoal, com até duas contas (uma por número do
dono), para grupos pequenos de conhecidos (até ~10 pessoas).
Comandos de figurinha primeiro; outros depois, via spec.

## Princípios

### P1 — Só responde, nunca inicia
O bot nunca manda mensagem por conta própria nem para quem não o chamou. Só responde a um
comando vindo de chat permitido. Reduz risco de ban e de incômodo.
**Exceções:** (a) o **alerta ao dono** (spec 003): o bot pode enviar mensagem por conta
própria **somente** para o chat de papel `alerta`, que é do dono. Nunca para terceiros,
nunca para o grupo monitorado. Ligações automáticas estão proibidas. (b) **Comando do dono
em qualquer chat** (spec 004): o bot responde a um comando vindo **do dono**, mesmo em chat
sem papel; continua sendo resposta a quem o chamou, nunca iniciativa.

### P2 — Whitelist primeiro
Todo chat tem um papel: `comando` (usa comandos e recebe resposta), `monitorado` (o bot só
**lê**, nunca responde) ou `alerta` (destino dos alertas ao dono). Mensagens de chats **sem
papel** são ignoradas **antes** de qualquer parse, download ou resposta. Padrão seguro:
nenhum papel atribuído = bot mudo.
**Exceção (1.1.0):** em chat **sem papel**, só uma mensagem **do dono** (P3) passa, e só se
começar com `/`; qualquer outra coisa é ignorada sem leitura. Chat `monitorado`/`alerta`
nunca recebe resposta, nem do dono. O comando do dono em chat sem papel **não libera
ninguém** além dele (só `/c allow` atribui papel).

**Exceção (1.4.0):** em chat `comando` com a IA da conta ligada pelo dono no painel (desligada por
padrão), uma mensagem iniciada por `claude` também é comando, sem barra. Sem papel,
`monitorado` ou `alerta`: nada é lido. Só o texto da pergunta sai do bot, para a Anthropic;
nunca autor, JID, citação ou dados do grupo, e nada disso é registrado.

**Exceção (1.5.0):** em **grupo** `comando` de conta com a IA ligada e a memória ligada (padrão; o dono desliga
por grupo no painel), o bot lê o texto próprio (nunca legenda, mídia ou mensagem com `/`; a citação só entra na pergunta, ver 1.6.0) de quem
não foi excluído pelo dono, **só para extrair localmente** termos curtos, apelidos e assuntos. Nunca guarda
texto bruto, JID ou número; dados por grupo, sem ligação entre grupos, com validade. À Anthropic vai só um
bloco curto de dados com a pergunta, mais o apelido de quem pergunta. `monitorado`, `alerta`, sem papel e
DM nunca alimentam memória. Sem comando de chat para a memória: gestão só no painel.

### P3 — Só o dono administra
Comandos de admin (permitir/bloquear chat, config) só valem se vierem do dono. Estar na
whitelist dá direito de usar comandos públicos, nunca de administrar.

### P4 — Segredos e sessão fora do repositório
A sessão do WhatsApp (`.db`), chaves e tokens nunca entram no git, em log ou em painel.
A sessão é credencial: trate como senha. Backup é responsabilidade do dono.

### P5 — Painel só na rede local, com senha
O painel de configuração é acessível **só na LAN** (nunca exposto à internet, sem
port-forward). Exige **senha** (guardada só como hash), com limite de tentativas. Padrão
ao subir sem senha configurada: escuta apenas em `127.0.0.1`.

### P6 — Respeito a quem usa o grupo
Nada que contrarie expectativa dos membros sem consentimento. Em especial, ler mídia de
visualização única só existe com aviso/consentimento do grupo e atrás de opção **desligada
por padrão** (ver pergunta em aberto em `docs/contexto.md`).
**Memória (1.5.0):** não há adesão individual; o consentimento é do dono, que deve avisar o grupo (o bot não
avisa: P1). O dono pode excluir qualquer pessoa, apagar a memória de um grupo e desligá-la a qualquer momento.

### P7 — Simples e enxuto
Terminal, poucas dependências, sem abstração que ninguém pediu. Dependência nova só com
motivo. Versão de `whatsapp-rust` fixada.

### P8 — Humano, não robô
Atraso aleatório antes de responder, numa faixa configurável pelo dono (piso de 1 s, teto
de 30 s; padrão 1–2,5 s), com "digitando…" enquanto espera; sem rajada de mensagens; sem
loop de reconexão; uma única instância usando a sessão. (Emenda 2026-12-08, spec 018:
antes era fixo em 1–2 s.)

### P9 — Licenças limpas
Não copiar código GPL/AGPL/LGPL de outros projetos; reescrever a ideia. Conferir a licença
de cada dependência nova.

### P10 — Diretrizes do WhatsApp
O Silicon é cliente não oficial e os termos do WhatsApp não o permitem; o risco (perder o número)
é aceito pelo dono. Fica proibido: mensagem em massa/difusão, mensagem iniciada a terceiros
(exceto o alerta ao dono), ligação automática, criação automática de contas, raspagem de
contatos e mais de uma instância por sessão. Detalhes e fontes em `docs/diretrizes-whatsapp.md`.

## Fluxo de trabalho
Ideia → spec → plano → tarefas → implementação. Sem spec aprovada, sem código de feature.
