//! Spec 021: página Memória. Toda a gestão da memória por chat fica aqui (sem comando de chat).
use crate::memoria::{cap, limpo};
use crate::panel::*;

fn hidden(g: &str, action: &str) -> String {
    format!(
        "<input type=\"hidden\" name=\"g\" value=\"{}\"><input type=\"hidden\" name=\"action\" value=\"{action}\">",
        esc(g)
    )
}

/// Grupos `comando` desta conta: (jid, rótulo).
fn grupos(st: &AppState) -> Vec<(String, String)> {
    let nomes: HashMap<String, String> = st
        .groups
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .cloned()
        .collect();
    let roles = st.roles.read().unwrap_or_else(|e| e.into_inner()).clone();
    let mut v: Vec<(String, String)> = roles
        .into_iter()
        .filter(|(j, r)| *r == Role::Comando && j.ends_with("@g.us"))
        .map(|(j, _)| {
            let n = nomes.get(&j).cloned().unwrap_or_default();
            (j, n)
        })
        .collect();
    v.sort();
    v
}

fn detalhe(st: &AppState, g: &str) -> String {
    let mut refs = String::new();
    for r in st.store.mem_refs(g).unwrap_or_default() {
        let txt = match &r.rotulo {
            Some(l) => format!("{} = {}", r.termo, cap(l)),
            None => format!("{} (recorrente)", r.termo),
        };
        refs += &format!(
            "<div class=\"list-row\"><span class=\"grow\">{}</span>{}{}</div>",
            esc(&txt),
            badge(
                if r.explicita { "do dono" } else { "inferida" },
                if r.explicita { "info" } else { "muted" }
            ),
            confirm_form(
                "/memoria",
                &[("g", g), ("action", "ref_del"), ("termo", &r.termo)],
                "Apagar",
                "Apagar esta referência? Ela não será inferida de novo por 180 dias.",
                "btn-sm btn-danger"
            ),
        );
    }
    if refs.is_empty() {
        refs = "<p class=\"muted\">Nenhuma referência ainda. Elas nascem de termos que 2 ou mais pessoas repetem em dias diferentes.</p>".into();
    }
    let mut ass = String::new();
    for (id, termos, hits, _) in st.store.mem_assuntos(g).unwrap_or_default() {
        ass += &format!(
            "<div class=\"list-row\"><span class=\"grow\">{}</span>{}{}</div>",
            esc(&termos.replace(' ', ", ")),
            badge(&format!("{hits}x"), "muted"),
            confirm_form(
                "/memoria",
                &[("g", g), ("action", "assunto_del"), ("id", &id.to_string())],
                "Apagar",
                "Apagar este assunto?",
                "btn-sm btn-danger"
            ),
        );
    }
    if ass.is_empty() {
        ass = "<p class=\"muted\">Nenhum assunto guardado (precisa de uma conversa de 6+ mensagens com 2+ pessoas).</p>".into();
    }
    let mut pes = String::new();
    for p in st.store.mem_pessoas(g).unwrap_or_default() {
        let tom = select(
            "tom",
            &[
                ("", "tom automático"),
                ("zoeira", "zoeira"),
                ("leve", "leve"),
                ("serio", "sério"),
            ],
            &p.tom,
            "aria-label=\"Tom\"",
        );
        let (acao, rot, msg) = if p.excl {
            ("pessoa_incl", "Reincluir", "")
        } else {
            (
                "pessoa_excl",
                "Excluir",
                "Excluir esta pessoa? O bot para de ler as mensagens dela e apaga o que a liga a referências.",
            )
        };
        pes += &format!(
            "<div class=\"card\"><form class=\"row\" method=\"post\" action=\"/memoria\">{}\
             <input type=\"hidden\" name=\"pid\" value=\"{}\">\
             <input class=\"input\" name=\"apelido\" value=\"{}\" placeholder=\"apelido\" aria-label=\"Apelido\">{tom}{}\
             <button class=\"btn btn-sm\">Salvar</button></form>\
             <div class=\"row\">{}</div></div>",
            hidden(g, "pessoa_set"),
            esc(&p.pid),
            esc(&p.apelido),
            if p.excl {
                badge("excluída", "bad")
            } else {
                String::new()
            },
            if msg.is_empty() {
                format!(
                    "<form class=\"inline\" method=\"post\" action=\"/memoria\">{}<input type=\"hidden\" name=\"pid\" value=\"{}\"><button class=\"btn btn-sm\">{rot}</button></form>",
                    hidden(g, acao),
                    esc(&p.pid)
                )
            } else {
                confirm_form(
                    "/memoria",
                    &[("g", g), ("action", acao), ("pid", &p.pid)],
                    rot,
                    msg,
                    "btn-sm btn-danger",
                )
            },
        );
    }
    if pes.is_empty() {
        pes = "<p class=\"muted\">Ninguém observado ainda. Quem falar no grupo aparece aqui (sem número).</p>".into();
    }
    format!(
        "{}<div class=\"stack\">{refs}</div>\
         <form class=\"row\" method=\"post\" action=\"/memoria\">{}{}{}{}</form>\
         {}<div class=\"stack\">{ass}</div>\
         {}<div class=\"stack\">{pes}</div>\
         <div class=\"row\">{}</div>",
        section_header("Referências do grupo"),
        hidden(g, "ref_add"),
        input(
            "termo",
            "",
            "placeholder=\"termo (ex.: xerex)\" aria-label=\"Termo\" required"
        ),
        input(
            "rotulo",
            "",
            "placeholder=\"significa (ex.: Elgato)\" aria-label=\"Rótulo\" required"
        ),
        btn("Adicionar", "primary", ""),
        section_header("Assuntos"),
        section_header("Pessoas"),
        confirm_form(
            "/memoria",
            &[("g", g), ("action", "wipe")],
            "Apagar toda a memória deste grupo",
            "Apagar referências, assuntos e pessoas deste grupo?",
            "btn-danger",
        ),
    )
}

pub(crate) fn memoria_page(st: &AppState, sel: &str, msg: &str) -> String {
    let mut rows = String::new();
    for (g, nome) in grupos(st) {
        let on = st.store.mem_on(&g);
        let rot = if nome.is_empty() { g.clone() } else { nome };
        rows += &format!(
            "<div class=\"list-row\"><span class=\"grow\">{}</span>{}\
             <form class=\"inline\" method=\"post\" action=\"/memoria\">{}<input type=\"hidden\" name=\"on\" value=\"{}\">\
             <button class=\"btn btn-sm\">{}</button></form>\
             <a class=\"btn btn-sm btn-primary\" href=\"/memoria?g={}\">Gerir</a></div>",
            esc(&rot),
            badge(
                if on { "ligada" } else { "desligada" },
                if on { "ok" } else { "muted" }
            ),
            hidden(&g, "toggle"),
            if on { "0" } else { "1" },
            if on { "Desligar e apagar" } else { "Ligar" },
            esc(&g),
        );
    }
    if rows.is_empty() {
        rows = empty("chat", "Nenhum grupo com papel comando.");
    }
    let aviso = if st.store.ia_on() {
        String::new()
    } else {
        "<p class=\"muted\">A IA desta conta está desligada (Contas): a memória não observa nada enquanto isso.</p>".into()
    };
    let det = if !sel.is_empty() && grupos(st).iter().any(|(g, _)| g == sel) {
        card("Detalhe do grupo", &detalhe(st, sel))
    } else {
        String::new()
    };
    page(
        st,
        "Memória",
        &format!(
            "{}{}{}{}{}{det}",
            flash(msg),
            page_header(
                "Memória",
                "O que o Silicon lembra de cada grupo para responder com mais jeito. Guarda só termos curtos, apelidos e assuntos (nunca frases, números ou JIDs), por grupo, com validade.",
                ""
            ),
            aviso,
            card(
                "Aviso ao grupo",
                "<p>Ligada por padrão nos grupos com papel comando. O bot lê o texto das mensagens só para extrair termos e não avisa o grupo sozinho: <b>avise você mesmo</b> que ele aprende o jeito do grupo. Você pode excluir pessoas, apagar tudo ou desligar quando quiser.</p>"
            ),
            card("Grupos", &format!("<div class=\"stack\">{rows}</div>")),
        ),
    )
}

pub(crate) async fn memoria_get(
    State(st): S,
    axum::extract::Query(q): axum::extract::Query<HashMap<String, String>>,
) -> Html<String> {
    Html(memoria_page(&st, q.get("g").map_or("", |s| s.as_str()), ""))
}

pub(crate) async fn memoria_post(State(st): S, Form(f): Fields) -> Response {
    let get = |k: &str| f.get(k).map_or("", |s| s.trim());
    let g = get("g");
    let page = |code: StatusCode, m: &str| (code, Html(memoria_page(&st, g, m))).into_response();
    if !grupos(&st).iter().any(|(j, _)| j == g) {
        return page(StatusCode::BAD_REQUEST, "Grupo inválido.");
    }
    let agora = crate::state::now() as i64;
    let res = match get("action") {
        "toggle" => {
            st.mem.lock().unwrap_or_else(|e| e.into_inner()).esquece(g);
            st.store.mem_set(g, get("on") == "1")
        }
        "wipe" => {
            st.mem.lock().unwrap_or_else(|e| e.into_inner()).esquece(g);
            st.store.mem_apaga(g)
        }
        "ref_add" => {
            let (Some(t), Some(r)) = (limpo(get("termo"), 24), limpo(get("rotulo"), 30)) else {
                return page(
                    StatusCode::BAD_REQUEST,
                    "Termo e significado: 2 a 24/30 letras ou números.",
                );
            };
            st.store.mem_ref_set(g, &t, Some(&r), true, agora)
        }
        "ref_del" => st.store.mem_ref_del(g, get("termo"), agora),
        "assunto_del" => st.store.mem_assunto_del(g, get("id").parse().unwrap_or(-1)),
        "pessoa_set" => st
            .store
            .mem_pessoa_set(g, get("pid"), get("apelido"), get("tom")),
        "pessoa_excl" | "pessoa_incl" => {
            let excl = get("action") == "pessoa_excl";
            if excl {
                crate::memoria::esquece_pessoa(
                    &mut st.mem.lock().unwrap_or_else(|e| e.into_inner()),
                    g,
                    get("pid"),
                );
            }
            st.store.mem_exclui(g, get("pid"), excl)
        }
        _ => return page(StatusCode::BAD_REQUEST, "Ação inválida."),
    };
    match res {
        Ok(()) => page(StatusCode::OK, "Salvo."),
        Err(_) => page(StatusCode::INTERNAL_SERVER_ERROR, "Não consegui salvar."),
    }
}
