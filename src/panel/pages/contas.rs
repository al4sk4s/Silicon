//! Tela de Contas (spec 019): cards das contas, criar, reiniciar, liberar comandos, remover.
use crate::contas::{self, MAX, PALETA};
use crate::panel::*;
use crate::state::Pedido;

fn card_conta(c: &contas::Conta, live: Option<&Arc<AppState>>, total: usize) -> String {
    let (dot, number, on, ia) = match live {
        Some(st) => {
            let s = st.status.lock().unwrap_or_else(|e| e.into_inner());
            let dot = if s.connected {
                status_dot("ok", "Conectada")
            } else {
                status_dot("bad", "Desconectada")
            };
            (
                dot,
                s.number.clone().unwrap_or_else(|| "sem número".into()),
                st.store.commands_on().unwrap_or(true),
                st.store.ia_on(),
            )
        }
        None => (
            status_dot("bad", "Parada"),
            "sem número".into(),
            false,
            false,
        ),
    };
    let id = esc(&c.id);
    let tom = if on {
        badge("Comandos liberados", "ok")
    } else {
        badge("Comandos desligados", "warn")
    };
    let (valor, rotulo) = if on {
        ("0", "Desligar comandos")
    } else {
        ("1", "Liberar comandos")
    };
    let toggle = format!(
        "<form class=\"inline\" method=\"post\" action=\"/contas/{id}/comandos\">\
         <input type=\"hidden\" name=\"on\" value=\"{valor}\"><button class=\"btn\">{rotulo}</button></form>"
    );
    let (iv, ir, itom) = if ia {
        ("0", "Desligar IA", badge("IA ligada", "ok"))
    } else {
        ("1", "Ligar IA", badge("IA desligada", "warn"))
    };
    let ia_toggle = format!(
        "<form class=\"inline\" method=\"post\" action=\"/contas/{id}/ia\">\
         <input type=\"hidden\" name=\"on\" value=\"{iv}\"><button class=\"btn\">{ir}</button></form>"
    );
    let remover = if total > 1 {
        confirm_form(
            &format!("/contas/{id}/remover"),
            &[],
            "Remover",
            &format!(
                "Remover a conta {}? A sessão e os ajustes dela serão apagados.",
                c.nome
            ),
            "btn-danger",
        )
    } else {
        String::new()
    };
    format!(
        "<section class=\"card acct-card acct-{cor}\"><div class=\"acct-stripe\"></div>\
         <h3 class=\"card-title\">{nome}</h3>\
         <div class=\"row\">{dot}<span class=\"muted mono\">{number}</span>{tom}{itom}</div>\
         <div class=\"row\"><a class=\"btn btn-primary\" href=\"/c/{id}/\">Abrir</a>{toggle}{ia_toggle}\
         <form class=\"inline\" method=\"post\" action=\"/contas/{id}/reiniciar\"><button class=\"btn\">Reiniciar</button></form>{remover}</div></section>",
        cor = esc(&c.cor),
        nome = esc(&c.nome),
        number = esc(&number),
    )
}

pub(crate) fn contas_page(st: &AppState, msg: &str) -> String {
    let lista = st.shared.lista();
    let mut cards = String::new();
    for (c, live) in &lista {
        cards += &card_conta(c, live.as_ref(), lista.len());
    }
    let cores: Vec<(&str, &str)> = PALETA.iter().map(|(k, _)| (*k, *k)).collect();
    let nova = if lista.len() < MAX {
        format!(
            "<form method=\"post\" action=\"/contas/nova\" class=\"stack\">{}{}{}{}</form>",
            field(
                "Nome da conta",
                "nome",
                &input("nome", "", "maxlength=\"30\" required"),
                "Ex.: Comunidade. Copia os ajustes da outra conta e nasce com os comandos desligados."
            ),
            field("Cor", "cor", &select("cor", &cores, "verde", ""), ""),
            btn("Criar conta", "primary", ""),
            ""
        )
    } else {
        format!("<p class=\"muted\">Limite de {MAX} contas.</p>")
    };
    let heavy = st.pw_store().heavy_max().unwrap_or(2).to_string();
    let pesadas = format!(
        "<form method=\"post\" action=\"/contas/pesadas\" class=\"stack\">{}{}</form>",
        field(
            "Tarefas pesadas ao mesmo tempo (1 a 4)",
            "heavy_max",
            &number_input("heavy_max", &heavy, "1", "4"),
            "Downloads e extração de áudio de todas as contas somadas. Vale depois de reiniciar o serviço."
        ),
        btn("Salvar", "", "")
    );
    page_contas(&format!(
        "{}{}<div class=\"grid\">{cards}</div>{}{}{}{}",
        page_header(
            "Contas",
            "Cada conta é um número de WhatsApp, com sessão e ajustes separados.",
            ""
        ),
        flash(msg),
        section_header("Nova conta"),
        card("", &nova),
        section_header("Geral"),
        card("", &pesadas),
    ))
}

pub(crate) async fn contas_get(State(st): S) -> Html<String> {
    Html(contas_page(&st, ""))
}

fn resp(st: &AppState, code: StatusCode, msg: &str) -> Response {
    (code, Html(contas_page(st, msg))).into_response()
}

pub(crate) async fn contas_nova(State(st): S, Form(f): Fields) -> Response {
    let nome = f.get("nome").map_or("", |s| s.trim()).to_string();
    let cor = f.get("cor").cloned().unwrap_or_default();
    if !contas::nome_valido(&nome) || !contas::cor_valida(&cor) {
        return resp(&st, StatusCode::BAD_REQUEST, "Nome ou cor inválidos.");
    }
    let Some(tx) = &st.shared.pedidos else {
        return resp(
            &st,
            StatusCode::INTERNAL_SERVER_ERROR,
            "Não consegui criar.",
        );
    };
    let (resp_tx, resp_rx) = tokio::sync::oneshot::channel();
    let _ = tx.send(Pedido::Criar {
        nome,
        cor,
        resp: resp_tx,
    });
    match resp_rx.await {
        Ok(Ok(())) => resp(
            &st,
            StatusCode::OK,
            "Conta criada. Ela nasce com os comandos desligados: pareie e depois libere.",
        ),
        Ok(Err(e)) => resp(&st, StatusCode::BAD_REQUEST, &e),
        Err(_) => resp(
            &st,
            StatusCode::INTERNAL_SERVER_ERROR,
            "Não consegui criar.",
        ),
    }
}

pub(crate) async fn contas_acao(
    State(st): S,
    Path((id, acao)): Path<(String, String)>,
    Form(f): Fields,
) -> Response {
    let live = st
        .shared
        .lista()
        .into_iter()
        .find(|(c, _)| c.id == id)
        .and_then(|(_, l)| l);
    let Some(alvo) = live else {
        return resp(&st, StatusCode::NOT_FOUND, "Conta não encontrada.");
    };
    match acao.as_str() {
        "comandos" => {
            let on = f.get("on").is_some_and(|v| v == "1");
            match alvo.store.set_commands_on(on) {
                Ok(()) => resp(
                    &st,
                    StatusCode::OK,
                    if on {
                        "Comandos liberados."
                    } else {
                        "Comandos desligados: só o dono é atendido."
                    },
                ),
                Err(_) => resp(
                    &st,
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Não consegui salvar.",
                ),
            }
        }
        "ia" => {
            let on = f.get("on").is_some_and(|v| v == "1");
            if on && !crate::ia::pronto().await {
                return resp(&st, StatusCode::OK, crate::ia::IaErr::SemChave.reply());
            }
            match alvo.store.set_ia_on(on) {
                Ok(()) => resp(
                    &st,
                    StatusCode::OK,
                    if on {
                        crate::ia::AVISO_ON
                    } else {
                        "IA desligada nesta conta."
                    },
                ),
                Err(_) => resp(
                    &st,
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Não consegui salvar.",
                ),
            }
        }
        "reiniciar" => {
            alvo.restart.notify_one();
            resp(&st, StatusCode::OK, "Reiniciando a conta.")
        }
        "remover" => {
            let Some(tx) = &st.shared.pedidos else {
                return resp(
                    &st,
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Não consegui remover.",
                );
            };
            let (resp_tx, resp_rx) = tokio::sync::oneshot::channel();
            let _ = tx.send(Pedido::Remover { id, resp: resp_tx });
            match resp_rx.await {
                Ok(Ok(())) => resp(&st, StatusCode::OK, "Conta removida."),
                Ok(Err(e)) => resp(&st, StatusCode::BAD_REQUEST, &e),
                Err(_) => resp(
                    &st,
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Não consegui remover.",
                ),
            }
        }
        _ => resp(&st, StatusCode::NOT_FOUND, "Ação desconhecida."),
    }
}

pub(crate) async fn contas_pesadas(State(st): S, Form(f): Fields) -> Response {
    let n: Option<u64> = f.get("heavy_max").and_then(|v| v.trim().parse().ok());
    match n {
        Some(n) if (1..=4).contains(&n) => match st.pw_store().set("heavy_max", &n.to_string()) {
            Ok(()) => resp(
                &st,
                StatusCode::OK,
                "Salvo. Vale depois de reiniciar o serviço.",
            ),
            Err(_) => resp(
                &st,
                StatusCode::INTERNAL_SERVER_ERROR,
                "Não consegui salvar.",
            ),
        },
        _ => resp(&st, StatusCode::BAD_REQUEST, "Use um número de 1 a 4."),
    }
}
