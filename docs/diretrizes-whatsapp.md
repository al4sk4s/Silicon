# Diretrizes do WhatsApp/Meta aplicadas ao Silicon

> Pesquisa de 2026-12-08. Citações literais em inglês vêm das páginas oficiais lidas nesse dia.
> Releia as páginas antes de mudar de rumo: os termos do app Business são de 2026-09-23.

## Veredito (leia primeiro)
O Silicon é um **cliente não oficial** (lib `whatsapp-rust`, aparelho conectado). Os termos do
WhatsApp **não permitem** isso, com número pessoal ou Business. Nenhum ajuste de comportamento
torna o uso "compliant": só reduz a chance de ser notado. O risco aceito pelo dono é **perder o
número** (suspensão/ban), sem aviso e sem garantia de recurso. Use um número que possa perder.

O único caminho permitido para automação é a **WhatsApp Business Platform** (Cloud API ou um
BSP). Ele é pago por conversa, exige verificação de empresa e templates aprovados, e não serve a
um bot de grupos como este. Fica registrado como alternativa, fora do escopo.

## O que os termos dizem (fontes oficiais)
Termos de Serviço do WhatsApp (https://www.whatsapp.com/legal/terms-of-service):
- Uso aceitável: proíbe "bulk messaging, auto-messaging, auto-dialing, and the like".
- Proíbe, "directly or through automated means", "reverse engineer, alter, modify, create
  derivative works from, decompile, or extract code from our Services" e "create accounts for
  our Services through unauthorized or automated means".
- Consequência: "we may take action with respect to your account, including disabling or
  suspending your account"; e "We may modify, suspend, or terminate your access to or use of our
  Services anytime for any reason".

Termos do app WhatsApp Business, vigentes desde 2026-09-23
(https://www.whatsapp.com/legal/WhatsApp-Terms-for-WhatsApp-Business-App):
- Seção 5: proíbe "develop or use any applications that interact with our Business App Services
  without our prior written consent" e "scrape or extract data".
- Seção 6: proíbe "spam, unsolicited electronic communications, chain letters"; o WhatsApp pode
  "limit, throttle, suspend, or terminate Company's account"; conta encerrada não pode ser
  recriada sem permissão escrita. Há formulário de recurso (https://www.whatsapp.com/contact).
- Seção 4: usuários podem bloquear, marcar como spam ou denunciar a empresa, o que pode levar à
  suspensão. Seção 12: encerramento por "excessive negative feedback".
- Nenhum número de limite de mensagens aparece nessas páginas.

Não lidas (não abriram na pesquisa): Central de Ajuda "Sobre apps não oficiais" e a Business
Messaging Policy (https://whatsappbusiness.com/policy/). Fontes de terceiros (blogs) afirmam que
a detecção usa taxa de mensagens, padrões de contatos e impressão digital do cliente, e que o
app Business mostra "This phone number can't use WhatsApp" com botão de revisão. **Isso não está
confirmado por fonte oficial.**

## O que o Silicon já faz certo (não mexer)
- P1: só responde a comando de chat permitido; nunca inicia conversa com terceiros.
- P2: chat sem papel é ignorado antes de qualquer leitura.
- P8: espera aleatória configurável (1–30 s), "digitando…", sem rajada, sem loop de reconexão,
  uma instância por sessão.
- Alerta ao dono: só para o chat `alerta`, nunca para terceiros; ligações automáticas proibidas.
- Mídia de visualização única é recusada, não lida.

## O que não deve existir (regra de projeto)
Nada disso está no código hoje; fica proibido adicionar:
1. Mensagem em massa, difusão, lista de transmissão ou envio a quem não chamou o bot.
2. Qualquer mensagem iniciada pelo bot a terceiros (exceto o alerta ao dono).
3. Ligações automáticas e criação automática de contas/números.
4. Raspagem de contatos, grupos ou status para fora do que o comando pedido exige.
5. Mais de uma instância ou cópia da mesma sessão.
6. Respostas sem limite de taxa (manter `sticker_per_min`, `dl_per_min`, `dedupe_min`).

## Práticas para reduzir o risco (não eliminam)
- Número só do bot, de chip novo, usado primeiro de forma humana por alguns dias, em grupos de
  gente que conhece o número (menos denúncias).
- Manter o número em poucos grupos e não adicionar desconhecidos.
- Se aparecer "Seu número não pode usar o WhatsApp": pedir a revisão pelo próprio app e **não**
  reparear em loop; criar outro número é violação adicional dos termos.
- Atualizar a lib (`whatsapp-rust`) quando houver correção de protocolo (ver spec 018).
