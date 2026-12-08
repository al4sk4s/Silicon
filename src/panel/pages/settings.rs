use crate::panel::*;

/// Categorias de Ajustes: (id na URL, título, campos do formulário).
const CATS: [(&str, &str, &[&str]); 4] = [
    ("geral", "Geral", &["owner_jid"]),
    (
        "tempos",
        "Tempos",
        &["delay_min_s", "delay_max_s", "typing_on", "dl_timeout_s"],
    ),
    (
        "figurinhas",
        "Figurinhas",
        &[
            "sticker_per_min",
            "sticker_pack_name",
            "sticker_publisher",
            "sticker_sound",
            "sticker_sound_max_s",
            "sticker_sound_max_kb",
            "video_sticker_mode",
            "sticker_framing",
            "sticker_priority",
        ],
    ),
    (
        "monitor",
        "Monitoramento",
        &[
            "dedupe_min",
            "alertas_hora",
            "retencao_dias",
            "silencio_ini",
            "silencio_fim",
        ],
    ),
];

fn cat_of(id: &str) -> Option<&'static (&'static str, &'static str, &'static [&'static str])> {
    CATS.iter().find(|c| c.0 == id)
}

/// Valores gravados hoje, no formato do formulário completo (base do POST por categoria).
fn current_fields(st: &AppState) -> HashMap<String, String> {
    let s = &st.store;
    let mut m = HashMap::new();
    let mut put = |k: &str, v: String| {
        m.insert(k.to_string(), v);
    };
    put("delay_min_ms", s.delay_min_ms().unwrap_or(1000).to_string());
    put("delay_max_ms", s.delay_max_ms().unwrap_or(2500).to_string());
    if s.typing_on().unwrap_or(true) {
        put("typing_on", "1".into());
    }
    put("dl_timeout_s", s.dl_timeout_s().unwrap_or(120).to_string());
    put(
        "owner_jid",
        s.owner_jid().ok().flatten().unwrap_or_default(),
    );
    put(
        "sticker_per_min",
        s.sticker_per_min().unwrap_or(3).to_string(),
    );
    put(
        "sticker_pack_name",
        s.sticker_pack_name().unwrap_or_default(),
    );
    put(
        "sticker_publisher",
        s.sticker_publisher().unwrap_or_default(),
    );
    if s.sticker_sound().unwrap_or(true) {
        put("sticker_sound", "1".into());
    }
    put(
        "sticker_sound_max_s",
        s.sticker_sound_max_s().unwrap_or(30).to_string(),
    );
    put(
        "sticker_sound_max_kb",
        s.sticker_sound_max_kb().unwrap_or(900).to_string(),
    );
    put(
        "video_sticker_mode",
        s.video_sticker_mode().unwrap_or_default(),
    );
    put("sticker_framing", s.sticker_framing().unwrap_or_default());
    put("sticker_priority", s.sticker_priority().unwrap_or_default());
    put("dedupe_min", s.dedupe_min().unwrap_or(30).to_string());
    put("alertas_hora", s.alertas_hora().unwrap_or(10).to_string());
    put("retencao_dias", s.retencao_dias().unwrap_or(7).to_string());
    put("silencio_ini", s.silencio_ini().unwrap_or_default());
    put("silencio_fim", s.silencio_fim().unwrap_or_default());
    m
}

fn tabs(cur: &str) -> String {
    let mut t = String::from("<nav class=\"tabs\" aria-label=\"Categorias de ajustes\">");
    for (id, name, _) in CATS {
        t += &format!(
            "<a class=\"tab{}\" href=\"/settings/{id}\"{}>{name}</a>",
            if id == cur { " active" } else { "" },
            if id == cur {
                " aria-current=\"page\""
            } else {
                ""
            },
        );
    }
    t + "</nav>"
}

pub(crate) fn settings_page(st: &AppState, cat: &str, msg: &str) -> String {
    let Some((id, name, _)) = cat_of(cat) else {
        return settings_page(st, "geral", msg);
    };
    let s = &st.store;
    let (desc, fields) = match *id {
        "geral" => (
            "Quem administra o bot.",
            field(
                "JID do dono (opcional)",
                "owner_jid",
                &input(
                    "owner_jid",
                    &s.owner_jid().ok().flatten().unwrap_or_default(),
                    "placeholder=\"5511999998888@s.whatsapp.net\"",
                ),
                "Só o dono pode usar comandos de administração.",
            ),
        ),
        "tempos" => {
            let (mn, mx) = (
                s.delay_min_ms().unwrap_or(1000),
                s.delay_max_ms().unwrap_or(2500),
            );
            let secs = |ms: u64| format!("{:.1}", ms as f64 / 1000.0);
            let hint = format!(
                "<p class=\"hint\">A cada comando o bot sorteia uma espera entre {} e {} s; \
                         na prática fica quase sempre perto de {} s, e varia de um comando para outro.</p>",
                secs(mn),
                secs(mx),
                secs((mn + mx) / 2)
            );
            (
                "Quanto tempo o bot espera antes de agir, para parecer gente e não robô.",
                format!(
                    "<div class=\"form-grid\">{}{}</div>{}{}{}{}",
                    field(
                        "Espera mínima antes de responder (segundos)",
                        "delay_min_s",
                        &input(
                            "delay_min_s",
                            &secs(mn),
                            "type=\"number\" min=\"1\" max=\"30\" step=\"0.5\" required"
                        ),
                        "Nunca responde mais rápido que isso (mínimo 1 s)."
                    ),
                    field(
                        "Espera máxima antes de responder (segundos)",
                        "delay_max_s",
                        &input(
                            "delay_max_s",
                            &secs(mx),
                            "type=\"number\" min=\"1\" max=\"30\" step=\"0.5\" required"
                        ),
                        "Teto da espera (até 30 s)."
                    ),
                    hint,
                    switch(
                        "typing_on",
                        "Mostrar \"digitando…\" enquanto espera",
                        s.typing_on().unwrap_or(true)
                    ),
                    field(
                        "Tempo limite de um download (segundos)",
                        "dl_timeout_s",
                        &number_input(
                            "dl_timeout_s",
                            &s.dl_timeout_s().unwrap_or(120).to_string(),
                            "10",
                            "600"
                        ),
                        "Passou disso, o /baixar desiste. YouTube aceita 5× esse valor."
                    ),
                    card(
                        "Outros tempos (só leitura)",
                        "<ul class=\"stack\">\
                     <li><b>Reconexão:</b> se a internet cair, a biblioteca tenta de novo sozinha, esperando 1 s, \
                     depois mais, até no máximo 15 min entre tentativas (com variação). Não dá para mudar.</li>\
                     <li><b>QR de pareamento:</b> 60 s o primeiro e 20 s os seguintes. <b>Código por número:</b> 180 s.</li>\
                     <li><b>Limites por minuto</b> (figurinhas, downloads) e <b>alertas</b> ficam nas abas \
                     Figurinhas, Downloader e Monitoramento.</li></ul>",
                    ),
                ),
            )
        }
        "figurinhas" => {
            let mode = s.video_sticker_mode().unwrap_or_default();
            (
                "Limites e aparência das figurinhas.",
                format!(
                    "<div class=\"form-grid\">{}{}{}{}{}</div>{}{}{}{}",
                    field(
                        "Figurinhas por minuto (1–30)",
                        "sticker_per_min",
                        &number_input(
                            "sticker_per_min",
                            &s.sticker_per_min().unwrap_or(3).to_string(),
                            "1",
                            "30"
                        ),
                        ""
                    ),
                    field(
                        "Segundos máximos de som (1–60)",
                        "sticker_sound_max_s",
                        &number_input(
                            "sticker_sound_max_s",
                            &s.sticker_sound_max_s().unwrap_or(30).to_string(),
                            "1",
                            "60"
                        ),
                        ""
                    ),
                    field(
                        "Teto da figurinha com som (KB, 300–1500)",
                        "sticker_sound_max_kb",
                        &number_input(
                            "sticker_sound_max_kb",
                            &s.sticker_sound_max_kb().unwrap_or(900).to_string(),
                            "300",
                            "1500"
                        ),
                        "Acima de uns 950 KB o WhatsApp pode entregar sem som: suba aos poucos e teste."
                    ),
                    field(
                        "Nome do pacote (até 64)",
                        "sticker_pack_name",
                        &input(
                            "sticker_pack_name",
                            &s.sticker_pack_name().unwrap_or_default(),
                            "maxlength=\"64\""
                        ),
                        ""
                    ),
                    field(
                        "Autor (até 64)",
                        "sticker_publisher",
                        &input(
                            "sticker_publisher",
                            &s.sticker_publisher().unwrap_or_default(),
                            "maxlength=\"64\""
                        ),
                        ""
                    ),
                    switch(
                        "sticker_sound",
                        "Figurinha com som (vídeo com áudio)",
                        s.sticker_sound().unwrap_or(true)
                    ),
                    field(
                        "Qualidade do vídeo",
                        "video_sticker_mode",
                        &select(
                            "video_sticker_mode",
                            &[
                                (
                                    "qualidade",
                                    "qualidade: encoder novo, mais nítido, som até 60 s"
                                ),
                                ("silicon", "silicon: o antigo (512 nítido, 10 s, 500 KB)"),
                                ("malvin", "malvin: mais leve"),
                            ],
                            &mode,
                            "",
                        ),
                        "Só o modo qualidade usa as opções de som longo, enquadramento e prioridade.",
                    ),
                    field(
                        "Enquadramento",
                        "sticker_framing",
                        &select(
                            "sticker_framing",
                            &[
                                ("esticar", "esticar: preenche o quadrado (distorce)"),
                                ("cortar", "cortar: preenche sem distorcer (corta as bordas)"),
                                ("inteiro", "inteiro: sem cortar (bordas transparentes)"),
                            ],
                            &s.sticker_framing().unwrap_or_default(),
                            "",
                        ),
                        "",
                    ),
                    field(
                        "Prioridade quando não cabe",
                        "sticker_priority",
                        &select(
                            "sticker_priority",
                            &[
                                (
                                    "fluidez",
                                    "fluidez: segura 15 fps, perde qualidade/resolução antes"
                                ),
                                ("nitidez", "nitidez: segura a resolução, perde fps antes"),
                            ],
                            &s.sticker_priority().unwrap_or_default(),
                            "",
                        ),
                        "",
                    ),
                ),
            )
        }
        _ => (
            "Quando e quanto o bot avisa você.",
            format!(
                "<div class=\"form-grid\">{}{}{}</div><div class=\"form-grid\">{}{}</div>",
                field(
                    "Repetido ignorado por (min, 1–1440)",
                    "dedupe_min",
                    &number_input(
                        "dedupe_min",
                        &s.dedupe_min().unwrap_or(30).to_string(),
                        "1",
                        "1440"
                    ),
                    ""
                ),
                field(
                    "Alertas por hora (1–1000)",
                    "alertas_hora",
                    &number_input(
                        "alertas_hora",
                        &s.alertas_hora().unwrap_or(10).to_string(),
                        "1",
                        "1000"
                    ),
                    ""
                ),
                field(
                    "Guardar histórico por (dias, 1–365)",
                    "retencao_dias",
                    &number_input(
                        "retencao_dias",
                        &s.retencao_dias().unwrap_or(7).to_string(),
                        "1",
                        "365"
                    ),
                    ""
                ),
                field(
                    "Silêncio de",
                    "silencio_ini",
                    &input(
                        "silencio_ini",
                        &s.silencio_ini().unwrap_or_default(),
                        "type=\"time\""
                    ),
                    "Vazio nos dois = desligado."
                ),
                field(
                    "Silêncio até",
                    "silencio_fim",
                    &input(
                        "silencio_fim",
                        &s.silencio_fim().unwrap_or_default(),
                        "type=\"time\""
                    ),
                    ""
                ),
            ),
        ),
    };
    page(
        st,
        "Ajustes",
        &format!(
            "{}{}{}<form class=\"stack settings-form\" method=\"post\" action=\"/settings/{id}\" data-dirty>{fields}\
             <div class=\"row\">{}</div></form>",
            flash(msg),
            page_header(name, desc, ""),
            tabs(id),
            btn("Salvar", "primary", "data-save"),
        ),
    )
}

pub(crate) async fn settings_get(State(st): S) -> Html<String> {
    Html(settings_page(&st, "geral", ""))
}

pub(crate) async fn settings_cat_get(State(st): S, Path(cat): Path<String>) -> Response {
    match cat_of(&cat) {
        Some(_) => Html(settings_page(&st, &cat, "")).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

/// POST por categoria: só os campos dela vêm do formulário; o resto fica como está gravado.
/// A validação e a gravação são as mesmas do formulário completo (`apply_settings`).
pub(crate) async fn settings_cat_post(
    State(st): S,
    Path(cat): Path<String>,
    Form(f): Fields,
) -> Response {
    let Some((_, _, keys)) = cat_of(&cat) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let mut full = current_fields(&st);
    for k in *keys {
        full.remove(*k);
        if let Some(v) = f.get(*k) {
            full.insert((*k).to_string(), v.clone());
        }
    }
    apply_settings(&st, &full, &cat)
}

/// Formulário completo (legado, sem JS): mesmo comportamento de antes.
pub(crate) async fn settings_post(State(st): S, Form(f): Fields) -> Response {
    apply_settings(&st, &f, "geral")
}

fn apply_settings(st: &AppState, f: &HashMap<String, String>, cat: &str) -> Response {
    let num = |k: &str| f.get(k).and_then(|v| v.trim().parse::<u64>().ok());
    // o formulário novo manda segundos (aceita vírgula); sem ele vale o valor em ms
    let ms = |ks: &str, kms: &str| match f.get(ks) {
        Some(v) => v
            .trim()
            .replace(',', ".")
            .parse::<f64>()
            .ok()
            .filter(|x| x.is_finite() && *x >= 0.0)
            .map(|x| (x * 1000.0).round() as u64),
        None => num(kms),
    };
    let (Some(min), Some(max)) = (
        ms("delay_min_s", "delay_min_ms"),
        ms("delay_max_s", "delay_max_ms"),
    ) else {
        return (
            StatusCode::BAD_REQUEST,
            Html(settings_page(
                st,
                cat,
                "A espera deve ser um número de segundos.",
            )),
        )
            .into_response();
    };
    if !(crate::config::DELAY_MIN_MS..=crate::config::DELAY_MAX_MS).contains(&min)
        || !(crate::config::DELAY_MIN_MS..=crate::config::DELAY_MAX_MS).contains(&max)
    {
        return (
            StatusCode::BAD_REQUEST,
            Html(settings_page(
                st,
                cat,
                "A espera deve ficar entre 1 e 30 segundos.",
            )),
        )
            .into_response();
    }
    if min > max {
        return (
            StatusCode::BAD_REQUEST,
            Html(settings_page(
                st,
                cat,
                "O mínimo não pode ser maior que o máximo.",
            )),
        )
            .into_response();
    }
    let dl_timeout = match f.get("dl_timeout_s") {
        None => st.store.dl_timeout_s().unwrap_or(120),
        Some(v) => match v.trim().parse::<u64>() {
            Ok(n) if (10..=600).contains(&n) => n,
            _ => {
                return (
                    StatusCode::BAD_REQUEST,
                    Html(settings_page(
                        st,
                        cat,
                        "Tempo limite do download: 10 a 600 s.",
                    )),
                )
                    .into_response();
            }
        },
    };
    let Some(per_min) = f
        .get("sticker_per_min")
        .and_then(|v| v.trim().parse::<usize>().ok())
        .filter(|n| (1..=30).contains(n))
    else {
        return (
            StatusCode::BAD_REQUEST,
            Html(settings_page(
                st,
                cat,
                "Figurinhas por minuto deve ser um inteiro de 1 a 30.",
            )),
        )
            .into_response();
    };
    // ausente = mantém o valor atual (formulários antigos); presente e inválido = 400 sem gravar
    let sound_max = match f.get("sticker_sound_max_s") {
        None => st.store.sticker_sound_max_s().unwrap_or(30),
        Some(v) => match v
            .trim()
            .parse::<u32>()
            .ok()
            .filter(|n| (1..=60).contains(n))
        {
            Some(n) => n,
            None => {
                return (
                    StatusCode::BAD_REQUEST,
                    Html(settings_page(
                        st,
                        cat,
                        "Segundos de som deve ser um inteiro de 1 a 60.",
                    )),
                )
                    .into_response();
            }
        },
    };
    let sound_kb = match f.get("sticker_sound_max_kb") {
        None => st.store.sticker_sound_max_kb().unwrap_or(900),
        Some(v) => match v
            .trim()
            .parse::<u32>()
            .ok()
            .filter(|n| (300..=1500).contains(n))
        {
            Some(n) => n,
            None => {
                return (
                    StatusCode::BAD_REQUEST,
                    Html(settings_page(
                        st,
                        cat,
                        "Teto com som deve ser um inteiro de 300 a 1500 KB.",
                    )),
                )
                    .into_response();
            }
        },
    };
    // selects: ausente mantém; valor fora da lista = 400 sem gravar nada
    for (k, ok) in [
        (
            "video_sticker_mode",
            &["qualidade", "silicon", "malvin"][..],
        ),
        ("sticker_framing", &["esticar", "cortar", "inteiro"][..]),
        ("sticker_priority", &["nitidez", "fluidez"][..]),
    ] {
        if f.get(k).is_some_and(|v| !ok.contains(&v.trim())) {
            return (
                StatusCode::BAD_REQUEST,
                Html(settings_page(st, cat, &format!("Valor inválido em {k}."))),
            )
                .into_response();
        }
    }
    let sound_on = f.contains_key("sticker_sound");
    let owner = f.get("owner_jid").map_or("", |s| s.trim());
    let field = |k: &str| f.get(k).map_or("", |s| s.trim()).to_string();
    let (pack, publisher) = (field("sticker_pack_name"), field("sticker_publisher"));
    if pack.chars().count() > crate::stickers::MAX_FIELD
        || publisher.chars().count() > crate::stickers::MAX_FIELD
    {
        return (
            StatusCode::BAD_REQUEST,
            Html(settings_page(
                st,
                cat,
                "Nome e autor aceitam até 64 caracteres.",
            )),
        )
            .into_response();
    }
    // monitor: campo ausente mantém o valor atual; tudo é validado antes de gravar qualquer coisa
    let bad = |m: &str| (StatusCode::BAD_REQUEST, Html(settings_page(st, cat, m))).into_response();
    let mut mon = [0u64; 3];
    for (i, (k, atual, max)) in [
        ("dedupe_min", st.store.dedupe_min().unwrap_or(30), 1440),
        ("alertas_hora", st.store.alertas_hora().unwrap_or(10), 1000),
        ("retencao_dias", st.store.retencao_dias().unwrap_or(7), 365),
    ]
    .into_iter()
    .enumerate()
    {
        mon[i] = match f.get(k) {
            None => atual,
            Some(v) => match v.trim().parse::<u64>() {
                Ok(n) if (1..=max).contains(&n) => n,
                _ => return bad(&format!("{k} deve ser um inteiro de 1 a {max}.")),
            },
        };
    }
    // `set_silencio` valida as duas pontas antes de gravar
    if (f.contains_key("silencio_ini") || f.contains_key("silencio_fim"))
        && let Err(e) = st.store.set_silencio(
            field("silencio_ini").as_str(),
            field("silencio_fim").as_str(),
        )
    {
        return bad(&e.to_string());
    }
    let res = st
        .store
        .set_dedupe_min(mon[0])
        .and_then(|_| st.store.set_alertas_hora(mon[1]))
        .and_then(|_| st.store.set_retencao_dias(mon[2]))
        .and_then(|_| st.store.set_sticker_meta(&pack, &publisher))
        .and_then(|_| st.store.set_sticker_per_min(per_min))
        .and_then(|_| st.store.set_sticker_sound(sound_on))
        .and_then(|_| st.store.set_sticker_sound_max_s(sound_max))
        .and_then(|_| st.store.set_sticker_sound_max_kb(sound_kb))
        .and_then(|_| match f.get("video_sticker_mode") {
            Some(m) => st.store.set_video_sticker_mode(m.trim()),
            None => Ok(()),
        })
        .and_then(|_| match f.get("sticker_framing") {
            Some(m) => st.store.set_sticker_framing(m.trim()),
            None => Ok(()),
        })
        .and_then(|_| match f.get("sticker_priority") {
            Some(m) => st.store.set_sticker_priority(m.trim()),
            None => Ok(()),
        })
        .and_then(|_| st.store.set_delay(min, max))
        .and_then(|_| st.store.set_typing_on(f.contains_key("typing_on")))
        .and_then(|_| st.store.set_dl_timeout_s(dl_timeout))
        .and_then(|_| st.store.set("owner_jid", owner));
    match res {
        Ok(()) => Html(settings_page(st, cat, "Salvo.")).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Html(settings_page(st, cat, &format!("Erro ao salvar: {e}"))),
        )
            .into_response(),
    }
}
