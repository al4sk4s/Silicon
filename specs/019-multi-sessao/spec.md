# Spec 019 — Multi-sessão (2 contas WhatsApp) e comando /JID

## Por quê
1. Hoje o Silicon roda **uma** conta: um `silicon.db`, um `session.db`, um lock e um
   `AppState` globais. O dono quer duas: **Principal** (só contatos, o número pessoal) e
   **Comunidade** (atua no grupo de figurinha). Assim o volume e o risco de ban ficam no
   número secundário e o pessoal fica protegido (P10).
2. A config do painel é uma lista de chaves soltas; para duas contas precisa ficar
   **legível** e clara sobre *qual conta* está sendo editada.
3. Falta um jeito de o dono descobrir o JID de si, do chat e do grupo (necessário para
   `/c allow`, papéis e `owner_jid`).

## Histórias
- Como dono, quero **duas contas** pareadas ao mesmo tempo, cada uma com sua sessão,
  papéis, regras, tempos e limites, sem uma interferir na outra.
- Como dono, quero uma **tela de Contas** (cards: nome, número, status) e um **seletor
  fixo** no topo, com **cor por conta**, para nunca editar a conta errada.
- Como dono, quero **perfis customizáveis** por conta (presets só como ponto de partida).
- Como dono, quero que minha instalação atual vire a conta "Principal" **sem repareamento**.
- Como dono, quero `/JID self|chat|group` para pegar identificadores.
- Como membro comum, quero que o `/help` mostre só o que posso usar.

## Requisitos funcionais

### Contas e dados (RF1–RF6)
- **RF1**: **no máximo 2 contas**. Cada conta: `id` (slug estável), `nome`, `cor`, e
  pasta própria `data/contas/<id>/` com `session.db` e `silicon.db`. Isolamento por arquivo
  (sem coluna `conta_id`).
- **RF2**: lista de contas e dados **globais** (senha do painel, `bind`/HTTPS, limite da
  fila RF9) ficam num banco global; tudo o mais (papéis, regras, ignorados, alertas,
  tempos, limites, figurinha, `pair_*`, `owner_jid`) é **por conta**.
- **RF3**: cada conta roda como task própria (`wa::run` por conta) com `AppState` próprio.
  Logout, QR esgotado e "reiniciar conta" afetam **só** aquela conta. Fim inesperado de uma
  conta sem logout (ex.: reconexão esgotada) **encerra o processo com erro**, como na 018
  (o systemd reinicia as duas); o lock de instância única continua um só, na pasta de dados.
- **RF4** (migração): na primeira subida com o layout antigo, `silicon.db`/`session.db`
  atuais são **movidos** para `data/contas/principal/` sem repareamento e sem perda
  (idempotente; backup do original antes de mover).
- **RF5**: criar/renomear/recolorir/remover conta no painel. Remover pede confirmação que
  cita o nome da conta e apaga `session.db*` só depois de o bot dela encerrar (RF7 da 018).
- **RF6**: pareamento (QR ou número, spec 018) é **por conta**, dentro do card dela.

### Perfis (RF7–RF8)
- **RF7**: cada conta tem um perfil = conjunto dos ajustes dela (figurinhas, downloads,
  tempos, limites, monitor). Todos editáveis.
- **RF8**: conta nova **copia os ajustes da outra** (tempos, limites, figurinha, monitor;
  **não** copia papéis, dono, regras nem sessão), com opção "em branco". Por decisão do
  dono, os dois perfis começam iguais. Cada campo mostra o padrão e "voltar ao padrão".
- **RF8b** (toggle **"Liberar comandos"**): por conta, **desligado** em conta nova e
  **ligado** na migrada. Desligado, a conta ignora tudo, exceto mensagens do dono (para ele
  poder usar `/JID`, `/c` e configurar antes de "jogar para o ar"). O card e a página da
  conta mostram o estado em destaque.

### Fila global (RF9)
- **RF9**: downloads e extração de áudio (yt-dlp/ffmpeg do `/baixar` e `/audio`) passam por
  um **limite global de tarefas simultâneas** no processo (padrão 2, configurável 1–4,
  vale após reiniciar o serviço). Acima do limite, o bot responde "ocupado" como hoje (não
  há fila que segure o pedido por minutos). Os limites por minuto continuam por conta.
  A conversão de figurinha (ffmpeg) já é leve e fica fora do limite.

### Painel (RF10–RF13)
- **RF10**: painel **único** (um endereço, mesma senha/LAN, P5). Página inicial = **Contas**
  (`/contas`: cards com nome, número, status, "comandos liberados"; Abrir / Reiniciar).
- **RF11**: a conta vai **na URL** (`/c/<id>/...`), não em cookie: duas abas abertas em
  contas diferentes nunca se misturam. Seletor fixo no topo troca de conta **mantendo a
  mesma aba**. Nome e cor da conta sempre visíveis (barra colorida).
- **RF12**: ações destrutivas (desconectar, restaurar padrão, remover) citam o nome da
  conta na confirmação.
- **RF13**: textos de config em linguagem humana, com uma linha de ajuda e o padrão
  visível (mantém o estilo da 018).

### Dono e comandos (RF14–RF17)
- **RF14**: o dono é **o próprio usuário** em ambas as contas. Mensagem **da própria
  conta** (`is_from_me`) já conta como admin (comportamento atual de `dispatch::decide`,
  mantido). `owner_jid` é por conta.
- **RF15**: `/JID self|chat|group`, **só dono** (P3; vale em qualquer chat pela exceção
  do P1/P2): `self` = JID da conta que respondeu; `chat` = JID do chat atual; `group` =
  JID do grupo (erro claro se o chat não for grupo). Sem argumento, mostra o uso. Nome do
  comando case-insensitive. **Não** lista participantes.
- **RF16**: `/JID` é `owner_only` e **não aparece** no `/help` de membros comuns.
- **RF17**: `/help` (e `/comandos`) para não-dono **omite todos** os comandos de admin e
  nem cita que existem; só quando o dono pede aparecem. A bio (`/updatedc`) nunca lista
  comandos de dono. A tabela `CMDS.owner_only` já filtra hoje; a spec exige **conferir e
  cobrir com teste**, não reescrever.
- **RF18** (anti-duplicidade, emenda): um comando (mesmo id de mensagem) é respondido por **uma
  só conta**, mesmo que as duas estejam no chat ou que o servidor reentregue a mensagem. Vale a
  primeira que assume; a conta do dono (mensagem `is_from_me`) espera uma pausa antes, para o bot
  ter prioridade. Fica só em memória (30 min); reiniciar o serviço zera. O motivo aparece no log
  `comando_duplicado` (id, conta, dona, segundos).
- **RF19**: mensagem **editada** não dispara comando (chega com id novo; ignorada, log `edicao_ignorada`).
- **RF20**: a tela Chats avisa quando "Liberar comandos" está desligado e há chat com papel `comando`
  (o default de conta nova continua desligado, RF8b).

## Não funcionais
- P1/P2: papéis e whitelist valem **por conta**; chat sem papel numa conta continua mudo
  nela, mesmo que tenha papel na outra.
- P4: `session.db` de cada conta nunca em git, log ou painel; `data/contas/` no
  `.gitignore`.
- P8: cada conta com seus atrasos/"digitando…"; sem rajada; sem loop de reconexão; **uma
  instância por sessão** (lock por conta).
- P10: sem mensagem iniciada a terceiros; queda de conta **não** notifica ninguém
  (decisão do dono).
- P7: sem dependência nova. Código novo com teste pequeno.

## Fora do escopo
- Histórico de versões de perfil.
- Aba "comparar contas".
- Modo simples/avançado.
- Mais de 2 contas; uma URL por conta.
- Aviso automático de queda de conta.
- Compartilhar regras entre contas (só "copiar" manual, RF8).

## Critérios de aceite
- Atualizar uma instalação existente: sobe com a conta "Principal" **conectada**, sem QR;
  `data/contas/principal/` contém `session.db` e `silicon.db`.
- Parear a Comunidade e mudar o atraso nela: a Principal não muda.
- Logout na Comunidade: Principal segue respondendo; o painel mostra a Comunidade
  desconectada.
- Chat com papel `comando` só na Comunidade: mensagem nesse chat recebida pela Principal
  é ignorada.
- 3 downloads simultâneos com limite 2: o terceiro espera e termina sem erro.
- Dono manda `/JID group` no grupo: recebe o JID do grupo; `/JID group` em DM: erro claro;
  membro comum mandando `/JID`: sem resposta que revele o comando.
- `/help` de membro: sem comandos de admin; de dono: com eles.
- `cargo fmt && cargo clippy -j1 -- -D warnings && cargo test -j1` verdes.
- Validação manual `[WA]`: duas contas reais lado a lado por um dia sem desconexão.

## Perguntas em aberto
## Decisões do dono (2026-12-08)
1. Dados no **mesmo diretório** de hoje (`SILICON_DATA_DIR`, no servidor `/var/lib/silicon`
   via systemd); as contas ficam em `contas/<id>/` dentro dele.
2. Conta nova **copia os ajustes da outra**, com o toggle "Liberar comandos" **desligado**
   até o dono ligar (RF8/RF8b).
3. Cores: **paleta fixa de 6**.
4. **Reiniciar só uma conta** pelo painel: sim.
5. `/JID self` com `owner_jid` vazio: só responde o JID da conta, **sem gravar nada**.

## Perguntas em aberto
- (nenhuma)

## Conferência com a constituição (v1.2.0)
- **Conflito de texto, não de regra (emenda 1.3.0 aplicada)**: "O que é o Silicon" diz "grupo pequeno de
  conhecidos" (uma conta). A comunidade tem **até 10 pessoas e não vai crescer** (dono,
  2026-12-08). Proposta de **emenda MINOR 1.3.0** (só texto): "…de uso pessoal, **com até
  duas contas**, para grupos pequenos (até ~10 pessoas)". O dono autorizou emendar; fazer
  junto da implementação.
- **P8** ("uma única instância usando a sessão") e **P10** ("mais de uma instância por
  sessão" proibido): compatíveis — são **duas sessões**, uma instância cada, lock por
  conta (RF3).
- **P1/P2/P3**: papéis e dono por conta (RF14); `/JID` entra na exceção "comando do dono
  em qualquer chat" (RF15).
- **P5**: painel segue único, LAN, com senha (RF10).
- **P10 — criação automática de contas**: proibida; aqui o dono cria a conta e ele mesmo
  pareia (RF5/RF6). Não há criação automática.
