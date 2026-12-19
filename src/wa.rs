//! Ligação com o WhatsApp (T8): sessão, QR/pair code, handler de mensagens.
//! Nunca registra nem guarda texto de mensagem (P4); só tipo, JID e horário.
use crate::dispatch::{Action, decide};
use crate::roles::Role;
use crate::state::AppState;
use rand::Rng;
use std::collections::HashSet;
use std::io::IsTerminal;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use whatsapp_rust::pair_code::PairCodeOptions;
use whatsapp_rust::prelude::*;
use whatsapp_rust::{GroupDescription, GroupError, PreviousDescription};

/// IDs de mensagens enviadas por nós (anti-loop: o dono comanda do mesmo número).
/// shortcut: zera ao passar de 500 IDs; basta para o ritmo de um grupo de amigos.
#[derive(Default)]
pub struct Sent(Mutex<HashSet<String>>);

impl Sent {
    pub fn add(&self, id: &str) {
        let mut s = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if s.len() >= 500 {
            s.clear();
        }
        s.insert(id.to_string());
    }

    pub fn contains(&self, id: &str) -> bool {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains(id)
    }
}

/// Gancho dos comandos (spec 002 pluga aqui). Na 001 não há comando: não responde.
fn command_reply(_text: &str, _admin: bool) -> Option<String> {
    None
}

use crate::stickers::variante;
const SALVAR: &[&str] = &[
    "Não consegui salvar.",
    "Deu erro ao salvar, tenta de novo.",
    "Falhou ao gravar, tenta mais uma vez.",
    "Não rolou salvar isso agora.",
    "Travei na hora de salvar, repete o comando.",
];
const OUTRO_PAPEL: &[&str] = &[
    "Este chat tem outro papel; use o painel.",
    "Esse chat já tem outro papel, muda pelo painel.",
    "Aqui o papel é outro; ajusta pelo painel.",
    "Não mexo nesse chat por aqui, ele tem outro papel: use o painel.",
    "Chat com outro papel (alerta/monitorado): resolve no painel.",
];
const STATUS: &[&str] = &[
    "Papel deste chat: {}.",
    "Aqui o papel é: {}.",
    "Este chat está como: {}.",
    "O papel desse chat é {}.",
    "Situação deste chat: {}.",
];
const USO_C: &[&str] = &[
    "Uso: /c allow | deny | status",
    "Use assim: /c allow, /c deny ou /c status",
    "Faltou o argumento: /c allow | deny | status",
    "Não entendi. Tenta /c allow, /c deny ou /c status",
    "Comando certo: /c allow | deny | status",
];

#[derive(Debug, PartialEq)]
enum ChatCmd {
    Allow,
    Deny,
    Status,
    Usage,
}

/// `/c` ou `/comandos` + `allow|deny|status` (spec 004). Qualquer outro argumento vira `Usage`.
fn parse_chat_cmd(text: &str) -> Option<ChatCmd> {
    let mut w = text.split_whitespace();
    let cmd = w.next()?.to_lowercase();
    if cmd != "/c" && cmd != "/comandos" {
        return None;
    }
    let sub = w.next().map(str::to_lowercase);
    Some(match sub.as_deref() {
        Some("allow") => ChatCmd::Allow,
        Some("deny") => ChatCmd::Deny,
        Some("status") => ChatCmd::Status,
        // `/comandos` sem subcomando é a ajuda (spec 008); só `/c` mostra o uso do admin.
        _ if cmd == "/comandos" => return None,
        _ => ChatCmd::Usage,
    })
}

/// Executa `/c` do dono: muda o papel do chat atual e reage ✅ (ou responde uma linha).
async fn handle_chat_cmd(
    ctx: &MessageContext,
    st: &AppState,
    sent: &Sent,
    chat: &str,
    cmd: ChatCmd,
) {
    let role = st
        .roles
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .get(chat)
        .copied();
    let text = match (cmd, role) {
        (ChatCmd::Allow, None | Some(Role::Comando)) => {
            let ok = role.is_some()
                || st
                    .store
                    .set_role(chat, Role::Comando, None)
                    .and_then(|_| st.reload_roles())
                    .is_ok();
            if ok {
                st.push_event("comando_dono_allow", chat);
            }
            (!ok).then(|| variante(SALVAR).to_string())
        }
        (ChatCmd::Deny, Some(Role::Comando)) => {
            let ok = st
                .store
                .clear_role(chat)
                .and_then(|_| st.reload_roles())
                .is_ok();
            if ok {
                st.push_event("comando_dono_deny", chat);
            }
            (!ok).then(|| variante(SALVAR).to_string())
        }
        (ChatCmd::Deny, None) => None,
        (ChatCmd::Allow | ChatCmd::Deny, Some(_)) => Some(variante(OUTRO_PAPEL).into()),
        (ChatCmd::Status, r) => {
            Some(variante(STATUS).replace("{}", r.map_or("nenhum", |r| r.as_str())))
        }
        (ChatCmd::Usage, _) => Some(variante(USO_C).into()),
    };
    let res = send_retry(|| async {
        match &text {
            None => ctx.react("✅").await,
            Some(t) => ctx.reply(t.clone()).await,
        }
    })
    .await;
    match res {
        Ok(r) => sent.add(r.message_id.as_str()),
        Err(e) => {
            st.dbg("erro_envio", &e.to_string());
            st.push_event("erro_envio", chat);
        }
    }
}

/// Quanto esperar antes de tentar de novo, segundo o backoff que o próprio servidor do
/// WhatsApp informou (spec 017, RF6). Sem backoff, nenhuma mitigação automática cabe.
fn espera_retry(backoff: Option<u32>) -> Option<Duration> {
    backoff.map(|s| Duration::from_secs(s as u64))
}

/// `backoff` do servidor, se o erro foi um `IqError::ServerError` (único caso com esse dado).
fn send_backoff(e: &SendError) -> Option<u32> {
    match e {
        SendError::Iq(IqError::ServerError { backoff, .. }) => *backoff,
        _ => None,
    }
}

/// Envia com `send`; se falhar com `backoff` do servidor, espera esse tempo e tenta **uma
/// única vez** de novo (sem retry em cadeia — P8). Sem `backoff`, não tenta de novo (RF7).
pub(crate) async fn send_retry<F, Fut>(mut send: F) -> Result<SendResult, SendError>
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Result<SendResult, SendError>>,
{
    let res = send().await;
    if let Err(e) = &res
        && let Some(wait) = espera_retry(send_backoff(e))
    {
        tokio::time::sleep(wait).await;
        return send().await;
    }
    res
}

/// Atraso configurado antes de responder (P8).
pub(crate) async fn pause(st: &AppState) {
    let min = st.store.delay_min_ms().unwrap_or(1000);
    let max = st.store.delay_max_ms().unwrap_or(2500);
    tokio::time::sleep(pick_delay(min, max)).await;
}

/// Como `pause`, mas mostrando "digitando…" no chat enquanto espera (best-effort).
pub(crate) async fn pause_for(st: &AppState, ctx: &MessageContext) {
    if st.store.typing_on().unwrap_or(true) {
        let _ = ctx
            .client
            .chatstate()
            .send_composing(&ctx.info.source.chat)
            .await;
    }
    pause(st).await;
}

async fn say(ctx: &MessageContext, sent: &Sent, t: &str) {
    if let Ok(r) = ctx.reply_quoting(t).await {
        sent.add(r.message_id.as_str());
    }
}

const BIO_NAO_DONO: &[&str] = &[
    "Esse comando é só do dono.",
    "Só o dono pode usar esse.",
    "Isso aqui é coisa do dono, desculpa.",
    "Esse eu só atendo se vier do dono.",
    "Comando restrito ao dono.",
];
const BIO_NAO_GRUPO: &[&str] = &[
    "Esse comando só funciona dentro de um grupo.",
    "Preciso estar num grupo pra isso.",
    "Aqui não é grupo, tenta lá.",
    "Só rola em grupo, esse comando.",
    "Manda isso dentro do grupo que eu atualizo.",
];
const BIO_SEM_PERM: &[&str] = &[
    "Não tenho permissão pra editar a descrição desse grupo.",
    "O grupo não me deixa mudar a descrição.",
    "Sem permissão pra mexer na descrição aqui.",
    "Não consegui: só admins podem editar a descrição e eu não sou.",
    "Descrição travada pra mim nesse grupo.",
];
const BIO_ERRO: &[&str] = &[
    "Não consegui atualizar a descrição agora.",
    "Deu erro ao mudar a descrição, tenta de novo daqui a pouco.",
    "Falhou na hora de gravar a descrição.",
    "A descrição não quis mudar, tenta mais tarde.",
    "Travei ao atualizar a descrição, repete depois.",
];

#[derive(Debug, PartialEq)]
enum BioErr {
    Conflito,
    SemPerm,
    Servidor,
}

fn classify_bio_err(e: &GroupError) -> BioErr {
    if matches!(e, GroupError::DescriptionConflict) {
        return BioErr::Conflito;
    }
    let s = e.to_string().to_lowercase();
    if ["403", "not-authorized", "forbidden"]
        .iter()
        .any(|k| s.contains(k))
    {
        BioErr::SemPerm
    } else {
        BioErr::Servidor
    }
}

/// `/updatedc`: só o dono, só em grupo. Grava a bio gerada por `help::bio_text` (spec 008).
async fn handle_updatedc(ctx: &MessageContext, st: &AppState, sent: &Sent, owner: bool) {
    if !owner {
        st.dbg("bio_recusa", "nao dono");
        return say(ctx, sent, variante(BIO_NAO_DONO)).await;
    }
    let jid = ctx.info.source.chat.clone();
    if !jid.to_string().ends_with("@g.us") {
        st.dbg("bio_recusa", "nao e grupo");
        return say(ctx, sent, variante(BIO_NAO_GRUPO)).await;
    }
    let bio = crate::help::bio_text();
    let Ok(desc) = GroupDescription::new(bio.clone()) else {
        st.dbg("bio_erro_servidor", "texto invalido");
        return say(ctx, sent, variante(BIO_ERRO)).await;
    };
    let groups = ctx.client.groups();
    let mut conflito = false;
    for _ in 0..2 {
        let meta = match groups.fetch_metadata(&jid).await {
            Ok(m) => m,
            Err(e) => {
                st.dbg(
                    "bio_erro_servidor",
                    &format!("leitura: {}", classify_name(&e)),
                );
                return say(ctx, sent, variante(BIO_ERRO)).await;
            }
        };
        if meta.description.as_deref() == Some(bio.as_str()) {
            st.dbg("bio_atualizada", "ja estava igual");
            return react_ok(ctx, sent).await;
        }
        let prev = PreviousDescription::from(meta.description_id.as_deref());
        match groups
            .set_description(jid.clone(), Some(desc.clone()), prev)
            .await
        {
            Ok(()) => {
                st.dbg(
                    "bio_atualizada",
                    &format!("{} caracteres", bio.chars().count()),
                );
                return react_ok(ctx, sent).await;
            }
            Err(e) => match classify_bio_err(&e) {
                BioErr::Conflito if !conflito => {
                    conflito = true;
                    st.dbg("bio_erro_conflito", "relendo");
                }
                BioErr::SemPerm => {
                    st.dbg("bio_erro_permissao", "sem permissao");
                    return say(ctx, sent, variante(BIO_SEM_PERM)).await;
                }
                k => {
                    st.dbg("bio_erro_servidor", &format!("{k:?}"));
                    return say(ctx, sent, variante(BIO_ERRO)).await;
                }
            },
        }
    }
}

fn classify_name(e: &GroupError) -> String {
    format!("{:?}", classify_bio_err(e))
}

async fn react_ok(ctx: &MessageContext, sent: &Sent) {
    if let Ok(r) = ctx.react("✅").await {
        sent.add(r.message_id.as_str());
    }
}

/// Atraso aleatório na faixa configurada (P8). Média de dois sorteios: concentra perto do
/// meio da faixa, como gente, sem nunca sair dela. Mínimo maior que máximo vira o mínimo.
pub fn pick_delay(min: u64, max: u64) -> Duration {
    let max = max.max(min);
    let mut r = rand::rng();
    Duration::from_millis((r.random_range(min..=max) + r.random_range(min..=max)) / 2)
}

const USO_JID: &str = "Uso: /JID self (esta conta) | chat (este chat) | group (este grupo)";

/// Texto do `/JID self|chat|group`. Só devolve identificadores; nunca lista participantes.
fn jid_reply(ctx: &MessageContext, arg: &str) -> String {
    let chat = ctx.info.source.chat.to_string();
    match arg.to_lowercase().as_str() {
        "self" => match ctx.client.pn() {
            Some(j) => format!("JID desta conta: {j}"),
            None => "Não sei o JID desta conta agora.".into(),
        },
        "chat" => format!("JID deste chat: {chat}"),
        "group" if chat.ends_with("@g.us") => format!("JID do grupo: {chat}"),
        "group" => "Aqui não é um grupo; use /JID chat.".into(),
        _ => USO_JID.into(),
    }
}

/// Registra (só JID, conta e motivo, nunca o texto) um comando `/...` ignorado. Em grupo só quando
/// o motivo é o toggle: grupo sem papel é o normal e não vira log.
fn diag_cmd(st: &AppState, ctx: &MessageContext, chat: &str, motivo: &str) {
    let cmd = ctx
        .message
        .text_content()
        .or_else(|| ctx.message.get_caption())
        .is_some_and(|t| t.starts_with('/'));
    if cmd
        && !ctx.info.source.is_from_me
        && (!chat.ends_with("@g.us") || motivo.starts_with("liberar"))
    {
        st.dbg(
            "comando_ignorado",
            &format!("{chat} conta={} motivo={motivo}", st.conta.id),
        );
    }
}

fn is_edit(m: &whatsapp_rust::waproto::whatsapp::Message) -> bool {
    m.edited_message.is_set()
        || m.protocol_message
            .as_option()
            .is_some_and(|p| p.edited_message.is_set())
}

/// Assume o comando (id da mensagem) para esta conta; `false` = outra conta ou reentrega já cuidou.
async fn assume(st: &AppState, ctx: &MessageContext) -> bool {
    // O número do dono (alt) espera um pouco para o bot, se estiver no chat, assumir primeiro.
    // shortcut: se o bot atrasar mais que o `pause`, as duas respondem; aumente a espera se ocorrer.
    if ctx.info.source.is_from_me {
        pause(st).await;
    }
    let id = ctx.info.id.as_str();
    match st.shared.claim(id, &st.conta.id) {
        Ok(()) => {
            st.dbg(
                "comando_assumido",
                &format!(
                    "{id} conta={} from_me={}",
                    st.conta.id, ctx.info.source.is_from_me
                ),
            );
            true
        }
        Err((dona, seg)) => {
            st.dbg(
                "comando_duplicado",
                &format!("{id} conta={} dona={dona} +{seg}s", st.conta.id),
            );
            false
        }
    }
}

/// Spec 020: gatilho `claude ...`. Silêncio se não for o gatilho ou a IA estiver desligada no chat.
async fn ia_flow(
    st: &AppState,
    sent: &Sent,
    ctx: &MessageContext,
    chat: &str,
    text: &str,
    who: &str,
) {
    use crate::ia::{MAX_Q, PER_MIN, Trigger};
    use crate::stickers::limit::Verdict;
    let trig = crate::ia::parse(text);
    if trig == Trigger::None || !st.store.ia_on() {
        return;
    }
    if !assume(st, ctx).await {
        return;
    }
    st.push_event("claude", chat);
    let q = match trig {
        Trigger::Pergunta(q) if q.chars().count() <= MAX_Q => q,
        Trigger::Pergunta(_) => {
            pause_for(st, ctx).await;
            return say(ctx, sent, "Pergunta grande demais (máx. 1.000 caracteres).").await;
        }
        _ => {
            pause_for(st, ctx).await;
            return say(ctx, sent, crate::ia::EXEMPLO).await;
        }
    };
    // Spec 021, anti-jailbreak: pergunta com cara de ataque é recusada aqui, sem chamar a IA.
    if crate::ia::suspeita(q) {
        pause_for(st, ctx).await;
        return say(ctx, sent, crate::ia::RECUSA).await;
    }
    match st.ia_limit.check(chat, std::time::Instant::now(), PER_MIN) {
        Verdict::Allow => {}
        Verdict::DenyFirst => {
            return say(ctx, sent, "Calma, muitas perguntas. Tente daqui a pouco.").await;
        }
        Verdict::DenySilent => return,
    }
    let Ok(_vez) = st.ia_busy.try_acquire() else {
        return say(
            ctx,
            sent,
            "Ainda respondendo outra pergunta. Tente daqui a pouco.",
        )
        .await;
    };
    pause_for(st, ctx).await;
    // Sem registrar pergunta, resposta ou erro (spec 020 RF8).
    // Spec 021: contexto da memória do grupo; qualquer falha = pergunta pura, como antes.
    // Mensagem a que a pergunta responde (só o texto, só para esta chamada, nada é guardado).
    let ci = ctx.message.context_info();
    let texto = ci
        .and_then(|c| c.quoted_message.as_option())
        .map(|m| m.get_base_message())
        .and_then(|b| b.text_content().or_else(|| b.get_caption()));
    let meu = ci
        .and_then(|c| c.stanza_id.as_deref())
        .is_some_and(|id| sent.contains(id));
    let autor = if meu {
        crate::memoria::Autor::Nome("Silicon".into())
    } else {
        match ci.and_then(|c| c.participant.as_deref()) {
            Some(p) => crate::memoria::autor_citado(&st.store, chat, &crate::dispatch::bare(p)),
            None => crate::memoria::Autor::Anonimo,
        }
    };
    let citada = match (&autor, texto) {
        (crate::memoria::Autor::Excluido, _) | (_, None) => None,
        (crate::memoria::Autor::Nome(n), Some(t)) => Some((n.as_str(), t)),
        (crate::memoria::Autor::Anonimo, Some(t)) => Some(("alguém", t)),
    };
    let mem = {
        let ram = st.mem.lock().unwrap_or_else(|e| e.into_inner());
        crate::memoria::contexto(&st.store, &ram, chat, who, q, citada, crate::state::now())
    };
    let q = crate::memoria::sanea_pergunta(q);
    let r = crate::ia::ask(&q, mem.as_deref())
        .await
        .unwrap_or_else(|e| e.reply().to_string());
    say(ctx, sent, &r).await;
}

async fn on_message(st: Arc<AppState>, sent: Arc<Sent>, ctx: MessageContext) {
    let src = &ctx.info.source;
    let chat = src.chat.to_string();
    let sender = src.sender.to_string();
    let alt = src.sender_alt.as_ref().map(|j| j.to_string());
    // Só o JID e o horário, para a lista do painel (não é parse).
    st.note_recent(&chat);
    // Mensagem editada chega com id novo e `text_content` a desembrulha: sem isso, editar a
    // legenda de um `/figurinha` dispararia o comando de novo.
    if is_edit(&ctx.message) {
        st.dbg("edicao_ignorada", &format!("{chat} conta={}", st.conta.id));
        return;
    }
    let owner = st.store.owner_jid().ok().flatten();
    let action = decide(
        &st.roles,
        &chat,
        &sender,
        alt.as_deref(),
        src.is_from_me,
        owner.as_deref(),
    );
    // `owner_only`: dono em chat sem papel (spec 004) só dispara figurinha e `/c`.
    let (admin, owner_only) = match action {
        Action::Drop => {
            diag_cmd(&st, &ctx, &chat, "sem_papel_ou_alerta");
            return;
        }
        Action::Monitor => {
            // Spec 003: lê em silêncio; só o monitor envia, e só ao chat `alerta`.
            // Mensagem nossa (is_from_me/eco) nunca vira alerta.
            if !src.is_from_me && !sent.contains(ctx.info.id.as_str()) {
                tokio::spawn(crate::monitor::trata(st, sent, ctx));
            }
            return;
        }
        Action::Command { admin } => {
            // Spec 019: conta com "Liberar comandos" desligado só atende o dono.
            if !admin && !st.store.commands_on().unwrap_or(true) {
                diag_cmd(&st, &ctx, &chat, "liberar_comandos_desligado");
                return;
            }
            (admin, false)
        }
        Action::Owner => (true, true),
    };
    // Eco das nossas próprias respostas.
    if src.is_from_me && sent.contains(ctx.info.id.as_str()) {
        return;
    }
    // Legenda de imagem/vídeo também vale (RF2: comando na própria mídia).
    let Some(text) = ctx
        .message
        .text_content()
        .or_else(|| ctx.message.get_caption())
    else {
        return;
    };
    if !text.starts_with('/') {
        // Spec 020: `claude pergunta` sem barra; só texto da própria mensagem, só em chat `comando`.
        if !owner_only && let Some(t) = ctx.message.text_content() {
            // Spec 021: identidade só pelo JID sem sufixo de dispositivo; prefere o `@lid`.
            let who = crate::dispatch::bare(
                alt.as_deref()
                    .filter(|a| a.ends_with("@lid") && !sender.ends_with("@lid"))
                    .unwrap_or(&sender),
            );
            // Observa (RF1): grupo `comando`, IA ligada, sem ser pergunta ao bot. O texto só é lido aqui.
            if crate::memoria::pode_observar(&chat, st.store.ia_on(), owner_only, t) {
                let mut ram = st.mem.lock().unwrap_or_else(|e| e.into_inner());
                // Erro de banco = silêncio: a memória nunca atrapalha o bot.
                let _ = crate::memoria::observa(
                    &st.store,
                    &mut ram,
                    &chat,
                    ctx.info.id.as_str(),
                    &who,
                    &ctx.info.push_name,
                    t,
                    crate::state::now(),
                );
            }
            ia_flow(&st, &sent, &ctx, &chat, t, &who).await;
        }
        return;
    }
    if admin && let Some(c) = parse_chat_cmd(text) {
        if !assume(&st, &ctx).await {
            return;
        }
        pause_for(&st, &ctx).await;
        handle_chat_cmd(&ctx, &st, &sent, &chat, c).await;
        return;
    }
    // `/JID` (spec 019): só o dono; de qualquer outro, silêncio (não revela que o comando existe).
    if let Some(arg) = crate::help::parse_jid(text) {
        if admin && assume(&st, &ctx).await {
            pause_for(&st, &ctx).await;
            say(&ctx, &sent, &jid_reply(&ctx, arg)).await;
        }
        return;
    }
    if owner_only
        && !crate::stickers::parse_cmd(text)
        && crate::stickers::parse_rename(text).is_none()
        && crate::download::handle::parse_cmd(text).is_none()
        && crate::audio::parse_cmd(text).is_none()
    {
        return;
    }
    // Antes de qualquer pausa/"digitando": a conta que perde fica calada. Comando desconhecido
    // também assume, mas ninguém responde mesmo.
    if !assume(&st, &ctx).await {
        return;
    }
    st.push_event("comando", &chat);
    if crate::stickers::parse_cmd(text) {
        pause_for(&st, &ctx).await;
        crate::stickers::handle(&ctx, &st, &sent).await;
        return;
    }
    if let Some(arg) = crate::download::handle::parse_cmd(text) {
        st.dbg("baixar_comando", "chegou ao despacho");
        pause_for(&st, &ctx).await;
        crate::download::handle::handle(&ctx, &st, &sent, arg).await;
        return;
    }
    if let Some(arg) = crate::audio::parse_cmd(text) {
        pause_for(&st, &ctx).await;
        crate::audio::handle(&ctx, &st, &sent, arg).await;
        return;
    }
    if let Some(arg) = crate::help::parse_cmd(text) {
        pause_for(&st, &ctx).await;
        let txt = crate::help::help_text(arg, admin);
        say(&ctx, &sent, &txt).await;
        st.dbg(
            "ajuda_enviada",
            if arg.is_empty() { "resumo" } else { "detalhe" },
        );
        return;
    }
    if crate::help::parse_updatedc(text) {
        pause_for(&st, &ctx).await;
        handle_updatedc(&ctx, &st, &sent, admin).await;
        return;
    }
    if let Some(args) = crate::stickers::parse_rename(text) {
        pause_for(&st, &ctx).await;
        crate::stickers::handle_rename(&ctx, &st, &sent, args).await;
        return;
    }
    let Some(reply) = command_reply(text, admin) else {
        return;
    };
    // Resposta que começa com `/` seria lida como comando pelo próprio bot.
    if reply.starts_with('/') {
        return;
    }
    pause_for(&st, &ctx).await;
    match send_retry(|| ctx.reply(reply.clone())).await {
        Ok(r) => sent.add(r.message_id.as_str()),
        Err(e) => {
            st.dbg("erro_envio", &e.to_string());
            st.push_event("erro_envio", &chat);
        }
    }
}

/// Sobe o bot e bloqueia até o fim da sessão. O número do pair code vem das settings (`pair_target`);
/// o painel pode pedir `st.restart` (tentar de novo / trocar número) e a sessão sobe de novo.
pub async fn run(st: Arc<AppState>, session_db: &str) -> Result<(), Box<dyn std::error::Error>> {
    let sent = Arc::new(Sent::default());
    loop {
        let phone = st.store.pair_target().ok().flatten();
        let bot = build(&st, &sent, session_db, phone).await?;
        let client = bot.client();
        *st.client.lock().unwrap_or_else(|e| e.into_inner()) = Some(client.clone());
        let ended = tokio::select! {
            reason = bot.run() => Some(reason),
            _ = st.restart.notified() => {
                let _ = client.shutdown().await;
                None
            }
        };
        if let Some(reason) = ended {
            // QRs esgotados: a lib encerra a sessão sozinha (ShutdownRequested) e o evento pode chegar
            // depois do fim do run, então a flag sozinha não basta. Nada no processo chama shutdown
            // fora do "tentar de novo", logo esse motivo também espera o botão do painel.
            let shutdown = matches!(
                reason,
                whatsapp_rust::RunCompletionReason::ShutdownRequested
            );
            // Logout por outro motivo de fim também espera: sair aqui deixaria a sessão morta no
            // disco e o systemd a reabriria em loop (P8).
            // O evento de logout roda em outra task e pode chegar depois do fim do run (corrida que
            // derrubava o processo): o motivo do término já diz se a sessão morreu.
            let dead = is_dead_session(&reason);
            if dead {
                st.lock_pairing().logged_out = true;
            }
            let logged_out = dead || st.lock_pairing().logged_out;
            if shutdown || logged_out || st.lock_pairing().exhausted {
                st.restart.notified().await;
            } else {
                // Fim sem pedido de shutdown (ex.: reconexão esgotada): erro, para o systemd reiniciar.
                return Err(format!("bot terminou sem pedido de shutdown: {reason:?}").into());
            }
        }
        *st.client.lock().unwrap_or_else(|e| e.into_inner()) = None;
        // `bot.run()` consome o bot; soltando também o client, o SQLite fecha antes de apagar
        // (aberto em WAL, sobrariam -wal/-shm com credencial).
        drop(client);
        if st.lock_pairing().logged_out {
            // Sessão morta: sem isso o próximo build() reabriria o mesmo session.db e
            // deslogaria de novo na hora (loop de reconexão que o P8 proíbe). O flag só é
            // zerado quando o QR/código novo chega (on_qr_code/on_pair_code), pra o painel
            // poder mostrar "sessão encerrada" durante a espera (spec 017, RF4).
            for f in session_files(session_db) {
                let _ = std::fs::remove_file(f);
            }
        }
        let mut p = st.lock_pairing();
        p.qr = None;
        p.code = None;
        p.exhausted = false;
    }
}

/// Arquivo da sessão e os auxiliares do SQLite em modo WAL.
fn session_files(db: &str) -> [String; 3] {
    [db.to_string(), format!("{db}-wal"), format!("{db}-shm")]
}

async fn build(
    st: &Arc<AppState>,
    sent: &Arc<Sent>,
    session_db: &str,
    pair_phone: Option<String>,
) -> Result<Bot, Box<dyn std::error::Error>> {
    let backend = SqliteStore::open(session_db).await?;
    // A sessão é segredo: só o dono do arquivo lê (P4).
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(session_db, std::fs::Permissions::from_mode(0o600))?;
    }
    let (s_msg, s_con, s_evt, s_qr, s_pc, s_ex, s_lo) = (
        st.clone(),
        st.clone(),
        st.clone(),
        st.clone(),
        st.clone(),
        st.clone(),
        st.clone(),
    );
    let sent = sent.clone();

    let mut b = Bot::builder()
        .with_backend(backend)
        // Nome que aparece em "Aparelhos conectados"; vale só no 1º pareamento.
        .with_device_props(
            whatsapp_rust::wacore::store::DevicePropsOverride::new().with_os("Silicon™"),
        )
        .on_qr_code(move |code, ttl| {
            let st = s_qr.clone();
            async move {
                // Só no terminal: sob o systemd o stdout vai para o journald (P4).
                if std::io::stdout().is_terminal() {
                    match qrcode::QrCode::new(code.as_bytes()) {
                        Ok(q) => println!(
                            "Escaneie o QR no WhatsApp (Aparelhos conectados):\n{}",
                            q.render::<qrcode::render::unicode::Dense1x2>().build()
                        ),
                        Err(_) => eprintln!("Não consegui desenhar o QR."),
                    }
                }
                // QR/código são credenciais temporárias: só em memória, nunca no log (P4).
                let mut p = st.lock_pairing();
                p.qr = Some(code);
                p.ttl = ttl.as_secs();
                p.at = crate::state::now();
                p.exhausted = false;
                p.logged_out = false;
            }
        })
        .on_pair_code(move |code, _ttl| {
            let st = s_pc.clone();
            async move {
                if std::io::stdout().is_terminal() {
                    println!("Código de pareamento: {code}");
                }
                let mut p = st.lock_pairing();
                p.code = Some(code);
                p.logged_out = false;
            }
        })
        .on_event_for(&[EventKind::PairingQrCodesExhausted], move |_ev, _c| {
            let st = s_ex.clone();
            async move {
                let mut p = st.lock_pairing();
                p.qr = None;
                p.exhausted = true;
            }
        })
        .on_message(move |ctx| on_message(s_msg.clone(), sent.clone(), ctx))
        .on_connected(move |client| {
            let st = s_con.clone();
            async move {
                {
                    let mut s = st.status.lock().unwrap_or_else(|e| e.into_inner());
                    s.connected = true;
                    s.number = client.pn().map(|j| j.to_string());
                }
                *st.lock_pairing() = Default::default();
                st.push_event("conectado", "");
                match client.groups().list_participating().await {
                    Ok(list) => {
                        *st.groups.lock().unwrap_or_else(|e| e.into_inner()) = list
                            .into_iter()
                            .map(|g| (g.id.to_string(), g.subject.unwrap_or_default()))
                            .collect();
                    }
                    Err(_) => st.push_event("erro_grupos", ""),
                }
            }
        })
        .on_event_for(&[EventKind::Disconnected], move |_ev, _c| {
            let st = s_evt.clone();
            async move {
                st.status
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .connected = false;
                st.push_event("desconectado", "");
            }
        })
        // Logout pelo celular: cai para o mesmo fluxo de "QRs esgotados" (sem derrubar o
        // processo nem o painel); `wa::run` apaga a sessão velha e espera novo QR (spec 017).
        .on_logged_out(move |_| {
            let st = s_lo.clone();
            async move {
                eprintln!("Sessão encerrada pelo WhatsApp. Pareando de novo...");
                st.lock_pairing().logged_out = true;
                st.restart.notify_one();
            }
        });
    if let Some(phone) = pair_phone {
        b = b.with_pair_code(PairCodeOptions {
            phone_number: phone,
            ..Default::default()
        });
    }
    Ok(b.build().await?)
}

/// Término por logout/remoção do aparelho (o mesmo que `on_logged_out` sinaliza, mas sem corrida).
fn is_dead_session(r: &whatsapp_rust::RunCompletionReason) -> bool {
    use whatsapp_rust::types::events::ConnectFailureReason as F;
    use whatsapp_rust::{ConflictKind, ProtocolTerminalReason as P, RunCompletionReason as R};
    matches!(
        r,
        R::AutoReconnectDisabled {
            protocol_error: Some(
                P::Conflict(ConflictKind::DeviceRemoved) | P::ConnectFailure(F::LoggedOut)
            ),
            ..
        }
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn edicao_e_detectada() {
        use whatsapp_rust::waproto::whatsapp as wa;
        let mut m = wa::Message::default();
        assert!(!is_edit(&m));
        m.edited_message = whatsapp_rust::waproto::protobuf::MessageField::some(
            wa::message::FutureProofMessage::default(),
        );
        assert!(is_edit(&m));
    }

    #[test]
    fn comandos_e_ajuda_ou_c() {
        assert_eq!(parse_chat_cmd("/comandos allow"), Some(ChatCmd::Allow));
        assert_eq!(parse_chat_cmd("/comandos status"), Some(ChatCmd::Status));
        assert_eq!(parse_chat_cmd("/comandos"), None);
        assert_eq!(parse_chat_cmd("/c"), Some(ChatCmd::Usage));
    }

    #[test]
    fn classifica_erro_da_bio() {
        assert_eq!(
            classify_bio_err(&GroupError::DescriptionConflict),
            BioErr::Conflito
        );
        let perm = GroupError::InvalidRequest("403 forbidden".into());
        assert_eq!(classify_bio_err(&perm), BioErr::SemPerm);
        let outro = GroupError::InvalidRequest("timeout".into());
        assert_eq!(classify_bio_err(&outro), BioErr::Servidor);
    }

    #[test]
    fn mensagens_do_c_tem_5_variantes() {
        for g in [
            BIO_NAO_DONO,
            BIO_NAO_GRUPO,
            BIO_SEM_PERM,
            BIO_ERRO,
            SALVAR,
            OUTRO_PAPEL,
            STATUS,
            USO_C,
        ] {
            assert!(g.len() >= 5);
        }
        assert!(STATUS.iter().all(|t| t.contains("{}")));
    }

    use super::*;

    #[test]
    fn espera_retry_so_com_backoff() {
        assert_eq!(espera_retry(Some(3)), Some(Duration::from_secs(3)));
        assert_eq!(espera_retry(None), None);
    }

    #[test]
    fn send_backoff_sem_iq_error_e_none() {
        // `IqError::ServerError` carrega um `RejectionStanza` (stanza XML verbatim) que não
        // dá para construir fora da lib; testamos só o caminho sem backoff (RF7).
        assert_eq!(send_backoff(&SendError::NotLoggedIn), None);
    }

    #[test]
    fn chat_cmd_parser() {
        assert_eq!(parse_chat_cmd("/c allow"), Some(ChatCmd::Allow));
        assert_eq!(parse_chat_cmd("/COMANDOS Deny"), Some(ChatCmd::Deny));
        assert_eq!(parse_chat_cmd("/c status x"), Some(ChatCmd::Status));
        assert_eq!(parse_chat_cmd("/c"), Some(ChatCmd::Usage));
        assert_eq!(parse_chat_cmd("/c foo"), Some(ChatCmd::Usage));
        assert_eq!(parse_chat_cmd("/cx allow"), None);
        assert_eq!(parse_chat_cmd("/s"), None);
    }

    #[test]
    fn fim_por_logout_ou_device_removed_e_sessao_morta() {
        use whatsapp_rust::{ConflictKind, ProtocolTerminalReason as P, RunCompletionReason as R};
        let fim = |p| R::AutoReconnectDisabled {
            connection: None,
            connect_error: None,
            protocol_error: p,
        };
        assert!(is_dead_session(&fim(Some(P::Conflict(
            ConflictKind::DeviceRemoved
        )))));
        assert!(!is_dead_session(&fim(None)));
        assert!(!is_dead_session(&R::Stopped));
    }

    #[test]
    fn session_files_inclui_wal_e_shm() {
        assert_eq!(
            super::session_files("/d/session.db"),
            ["/d/session.db", "/d/session.db-wal", "/d/session.db-shm"]
        );
    }

    #[test]
    fn sent_set_and_delay() {
        let s = Sent::default();
        assert!(!s.contains("A"));
        s.add("A");
        assert!(s.contains("A"));
        for i in 0..600 {
            s.add(&i.to_string());
        }
        assert!(s.0.lock().unwrap().len() <= 500);
        for _ in 0..50 {
            let d = pick_delay(1000, 2000);
            assert!((1000..=2000).contains(&(d.as_millis() as u64)));
        }
        assert_eq!(pick_delay(3000, 1000), Duration::from_millis(3000));
    }
}
