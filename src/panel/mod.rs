//! Painel local (T7, spec 005): HTML server-side, CSS embutido e JS mínimo próprio. Só metadados; nunca conteúdo de mensagem nem hash (P4/P5).
use crate::auth::verify_password;
use crate::download::{Platform, cookies, cookies_dir, ytdlp};
use crate::roles::Role;
use crate::state::AppState;
use axum::{
    Router,
    extract::{ConnectInfo, DefaultBodyLimit, Form, Multipart, Path, Request, State},
    http::{HeaderMap, HeaderValue, Method, StatusCode, header},
    middleware::{self, Next},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
};
use std::collections::{BTreeMap, HashMap};
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Instant;

type S = State<Arc<AppState>>;
type Fields = Form<HashMap<String, String>>;

/// Escapa texto dinâmico antes de entrar no HTML.
pub fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&#39;"),
            c => o.push(c),
        }
    }
    o
}

pub fn is_loopback(addr: &str) -> bool {
    addr.parse::<SocketAddr>()
        .is_ok_and(|a| a.ip().is_loopback())
}

/// Sem senha configurada o painel só pode escutar em loopback (P5).
pub fn effective_bind(configured: &str, has_password: bool) -> String {
    if has_password {
        return configured.to_string();
    }
    let port = configured
        .rsplit(':')
        .next()
        .and_then(|p| p.parse::<u16>().ok())
        .unwrap_or(8787);
    format!("127.0.0.1:{port}")
}

pub fn router(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/login", get(login_get).post(login_post))
        .route("/logout", axum::routing::post(logout))
        .route("/", get(index))
        .route("/contas", get(contas_get))
        .route("/contas/nova", post(contas_nova))
        .route("/contas/pesadas", post(contas_pesadas))
        .route("/contas/{id}/{acao}", post(contas_acao))
        .route("/chats", get(chats_get).post(chats_post))
        .route("/contacts", get(contacts_get).post(contacts_post))
        .route("/settings", get(settings_get).post(settings_post))
        .route(
            "/settings/{cat}",
            get(settings_cat_get).post(settings_cat_post),
        )
        .route("/appearance", get(appearance_get))
        .route("/w/{name}", get(widget_get))
        .route("/pair", get(pair_get).post(pair_post))
        .route("/pair/state", get(pair_state))
        .route("/metrics", get(metrics_get))
        .route("/memoria", get(memoria_get).post(memoria_post))
        .route("/rules", get(rules_get).post(rules_post))
        .route("/alerts", get(alerts_get))
        .route("/debug", get(debug_get))
        .route("/downloader", get(dl_get))
        .route("/downloader/limit", post(dl_limit))
        .route(
            "/downloader/{plat}/save",
            post(dl_save).layer(DefaultBodyLimit::max(1 << 20)),
        )
        .route("/downloader/{plat}/test", post(dl_test))
        .route("/downloader/{plat}/remove", post(dl_remove))
        .layer(middleware::from_fn_with_state(state.clone(), guard))
        .with_state(state)
        // estáticos públicos (o login precisa deles): ficam fora do guard e não tocam no AppState
        .merge(Router::new().route("/assets/{v}/{name}", get(assets::asset)))
}

/// Roteadores por conta, na ordem da lista (o primeiro atende login e `/contas`).
pub type Rotas = Arc<std::sync::RwLock<Vec<(String, Router)>>>;

/// Caminhos que ficam fora do prefixo `/c/<id>` (globais ou já prefixados).
fn fica_fora(depois_da_barra: &str) -> bool {
    depois_da_barra.starts_with('/')
        || ["assets/", "contas", "c/", "login", "logout"]
            .iter()
            .any(|p| depois_da_barra.starts_with(p))
}

/// Põe `prefixo` nos caminhos absolutos de `href`, `action`, `data-poll` e `formaction`.
fn reescreve(html: &str, prefixo: &str) -> String {
    const ATTRS: [&str; 4] = ["href=\"/", "action=\"/", "data-poll=\"/", "formaction=\"/"];
    let mut out = String::with_capacity(html.len() + 256);
    let mut rest = html;
    loop {
        let achado = ATTRS
            .iter()
            .filter_map(|a| rest.find(a).map(|i| (i + a.len(), i)))
            .min_by_key(|(_, i)| *i);
        let Some((fim, _)) = achado else {
            out.push_str(rest);
            return out;
        };
        let (cabeca, cauda) = rest.split_at(fim);
        out.push_str(&cabeca[..cabeca.len() - 1]);
        if !fica_fora(cauda) {
            out.push_str(prefixo);
        }
        out.push('/');
        rest = cauda;
    }
}

fn prefixa_local(loc: &str, prefixo: &str) -> String {
    match loc.strip_prefix('/') {
        Some(r) if !fica_fora(r) => format!("{prefixo}{loc}"),
        _ => loc.to_string(),
    }
}

/// Porta de entrada do painel: `/c/<id>/...` vai para o roteador da conta (sem o prefixo, que é
/// recolocado nos links da resposta); `/login`, `/logout` e `/contas*` vão ao primeiro; o resto
/// leva à tela de Contas. A conta na URL (e não em cookie) impede duas abas de se misturarem.
pub fn entrada(rotas: Rotas) -> Router {
    use tower::ServiceExt;
    async fn trata(State(rotas): State<Rotas>, mut req: Request) -> Response {
        let path = req.uri().path().to_string();
        let (router, prefixo) = if let Some(r) = path.strip_prefix("/c/") {
            let (id, cauda) = r.split_once('/').unwrap_or((r, ""));
            let achada = rotas
                .read()
                .unwrap_or_else(|e| e.into_inner())
                .iter()
                .find(|(i, _)| i == id)
                .map(|(_, r)| r.clone());
            let Some(router) = achada else {
                return redirect("/contas");
            };
            let pq = match req.uri().query() {
                Some(q) => format!("/{cauda}?{q}"),
                None => format!("/{cauda}"),
            };
            let mut parts = req.uri().clone().into_parts();
            let Ok(novo) = pq.parse() else {
                return StatusCode::BAD_REQUEST.into_response();
            };
            parts.path_and_query = Some(novo);
            let Ok(uri) = axum::http::Uri::from_parts(parts) else {
                return StatusCode::BAD_REQUEST.into_response();
            };
            *req.uri_mut() = uri;
            (router, Some(format!("/c/{id}")))
        } else if path == "/login" || path == "/logout" || path.starts_with("/contas") {
            let primeiro = rotas
                .read()
                .unwrap_or_else(|e| e.into_inner())
                .first()
                .map(|(_, r)| r.clone());
            match primeiro {
                Some(r) => (r, None),
                None => return StatusCode::SERVICE_UNAVAILABLE.into_response(),
            }
        } else {
            return redirect("/contas");
        };
        let Ok(resp) = router.oneshot(req).await;
        let Some(prefixo) = prefixo else { return resp };
        let (mut parts, body) = resp.into_parts();
        if let Some(loc) = parts
            .headers
            .get(header::LOCATION)
            .and_then(|v| v.to_str().ok())
            && let Ok(v) = HeaderValue::from_str(&prefixa_local(loc, &prefixo))
        {
            parts.headers.insert(header::LOCATION, v);
        }
        let html = parts
            .headers
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|t| t.starts_with("text/html"));
        if !html {
            return Response::from_parts(parts, body);
        }
        let Ok(bytes) = axum::body::to_bytes(body, 16 << 20).await else {
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        };
        let novo = reescreve(&String::from_utf8_lossy(&bytes), &prefixo);
        parts.headers.remove(header::CONTENT_LENGTH);
        Response::from_parts(parts, axum::body::Body::from(novo))
    }
    Router::new()
        .route("/assets/{v}/{name}", get(assets::asset))
        .fallback(trata)
        .with_state(rotas)
}

mod assets;
mod auth;
mod components;
mod guard;
mod layout;
mod pages;
#[cfg(test)]
mod tests;

use auth::*;
use components::*;
use guard::*;
use layout::*;
use pages::*;
