use crate::panel::*;

pub(crate) fn qr_svg(code: &str) -> Option<String> {
    let q = qrcode::QrCode::new(code.as_bytes()).ok()?;
    Some(
        q.render::<qrcode::render::svg::Color>()
            .min_dimensions(260, 260)
            .build(),
    )
}

/// Fragmento do estado do pareamento (atualizado por polling na página).
pub(crate) fn pair_fragment(st: &AppState) -> String {
    let (connected, number) = {
        let s = st.status.lock().unwrap_or_else(|e| e.into_inner());
        (s.connected, s.number.clone())
    };
    if connected {
        return format!(
            "<div class=\"card row\">{}<span>Conectado como <b>{}</b>.</span></div>",
            status_dot("ok", "Conectado"),
            esc(number.as_deref().unwrap_or("?"))
        );
    }
    let p = st.lock_pairing();
    let mut o = String::new();
    if let Some(code) = &p.code {
        o += &format!(
            "<div class=\"card\"><p class=\"muted\">Código de pareamento (WhatsApp &gt; Aparelhos conectados &gt; Conectar com número):</p><div class=\"code-big mono\">{}</div></div>",
            esc(code)
        );
    }
    match p.qr.as_deref().and_then(qr_svg) {
        None if p.logged_out => {
            o += &format!(
                "<div class=\"card row\">{}<span>O WhatsApp encerrou a sessão. Aguardando novo QR…</span></div>",
                badge("sessão encerrada", "warn")
            )
        }
        Some(svg) => {
            let left = (p.at + p.ttl).saturating_sub(crate::state::now());
            o += &format!(
                "<div class=\"card\"><p class=\"muted\">Escaneie no WhatsApp (Aparelhos conectados). Este QR vale ~{left}s e troca sozinho.</p><div class=\"qr\">{svg}</div></div>"
            );
        }
        None if p.exhausted => {
            o += &format!(
                "<div class=\"card row\">{}<span>O QR expirou ou a conexão parou. Use <b>Tentar de novo</b>.</span></div>",
                badge("expirou", "warn")
            )
        }
        None if p.code.is_none() => {
            o += &format!(
                "<div class=\"card row\">{}<span>Aguardando o WhatsApp gerar o QR ou o código…</span></div>",
                badge("aguardando", "info")
            )
        }
        None => {}
    }
    o
}

pub(crate) async fn pair_state(State(st): S) -> Html<String> {
    Html(pair_fragment(&st))
}

pub(crate) fn pair_page(st: &AppState, msg: &str) -> String {
    let method = st.store.pair_method().unwrap_or_else(|_| "qr".into());
    let phone = st.store.pair_phone().ok().flatten().unwrap_or_default();
    let connected = st
        .status
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .connected;
    let active = |m: &str| {
        if method == m {
            badge("em uso", "ok")
        } else {
            String::new()
        }
    };
    // conectado: só o estado; os controles de pareamento saem da tela
    let form = if connected {
        String::new()
    } else {
        let qr = card(
            "Por QR code",
            &format!(
                "<form class=\"stack\" method=\"post\" action=\"/pair\">{}\
                 <p>Um QR aparece nesta página. No celular: <b>WhatsApp &gt; Aparelhos conectados &gt; \
                 Conectar um aparelho</b> e aponte a câmera.</p>\
                 <p class=\"hint\">O QR vale 60 s no primeiro e 20 s nos seguintes, e troca sozinho. \
                 Bom quando você está com o celular perto da tela.</p>\
                 <button class=\"btn btn-primary\" name=\"method\" value=\"qr\">Usar QR</button></form>",
                active("qr")
            ),
        );
        let num = card(
            "Direto por número",
            &format!(
                "<form class=\"stack\" method=\"post\" action=\"/pair\">{}\
                 <p>Informe o número do celular. A página mostra um <b>código de 8 caracteres</b>. \
                 No celular: <b>WhatsApp &gt; Aparelhos conectados &gt; Conectar um aparelho &gt; \
                 Conectar com número de telefone</b> e digite o código.</p>{}\
                 <p class=\"hint\">O código vale 180 s. Não precisa de câmera, então serve quando o \
                 celular não está perto. O número fica salvo e é usado de novo se a sessão cair.</p>\
                 <button class=\"btn btn-primary\" name=\"method\" value=\"phone\">Usar número</button></form>",
                active("phone"),
                field(
                    "Número do celular",
                    "phone",
                    &input(
                        "phone",
                        &phone,
                        "placeholder=\"5511999998888\" inputmode=\"numeric\""
                    ),
                    "Só dígitos: DDI 55 + DDD + número, sem +, espaço ou traço."
                )
            ),
        );
        format!(
            "<div class=\"form-grid\">{qr}{num}</div>{}",
            card(
                "Travou ou expirou?",
                "<form method=\"post\" action=\"/pair\"><button class=\"btn\" name=\"action\" value=\"retry\">Tentar de novo</button> \
                 <span class=\"hint\">Reinicia o pareamento com o método em uso.</span></form>"
            )
        )
    };
    page(
        st,
        "Pareamento",
        &format!(
            "{}{}<div id=\"s\" data-poll=\"/pair/state\" data-interval=\"5000\">{}</div>{form}",
            flash(msg),
            page_header(
                "Pareamento",
                "Conecte o bot ao WhatsApp por QR code ou direto pelo número.",
                ""
            ),
            pair_fragment(st),
        ),
    )
}

pub(crate) async fn pair_get(State(st): S) -> Html<String> {
    Html(pair_page(&st, ""))
}

pub(crate) async fn pair_post(State(st): S, Form(f): Fields) -> Response {
    let connected = st
        .status
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .connected;
    if connected {
        return (
            StatusCode::CONFLICT,
            Html(pair_page(&st, "Já está pareado.")),
        )
            .into_response();
    }
    if f.get("action").map(String::as_str) != Some("retry") {
        let method = f.get("method").map_or("qr", |s| s.trim());
        let phone = f.get("phone").map_or("", |s| s.trim());
        // QR sem número no formulário mantém o número já salvo
        let phone = if phone.is_empty() && method == "qr" {
            st.store.pair_phone().ok().flatten().unwrap_or_default()
        } else {
            phone.to_string()
        };
        if let Err(e) = st.store.set_pair(method, &phone) {
            return (
                StatusCode::BAD_REQUEST,
                Html(pair_page(&st, &format!("Não salvei: {e}."))),
            )
                .into_response();
        }
    }
    st.restart.notify_one();
    Html(pair_page(&st, "Reiniciando o pareamento…")).into_response()
}
