//! Spec 020: `claude pergunta`. Só texto da pergunta vai à Anthropic; nada é registrado.
use serde_json::{Value, json};
use std::time::Duration;

pub const MODEL: &str = "claude-haiku-5-5";
pub const MAX_Q: usize = 1000;
pub const MAX_A: usize = 500;
pub const PER_MIN: usize = 3;
const MAX_TOKENS: u32 = 2048;
const PRAZO: Duration = Duration::from_secs(20);
const URL: &str = "https://api.anthropic.com/v1/messages";

const SYSTEM: &str = "Você é o Silicon, o bot de um grupo de amigos. Responda em português brasileiro em uma a três frases curtas. Responda primeiro à pergunta e use uma piada leve se combinar com o assunto. Se for sério, seja direto e acolhedor. Sem humilhar ninguém, inventar fatos ou fingir acesso ao grupo ou à internet. Quando faltar contexto, peça só o detalhe que falta. Não comece com comandos nem com a palavra de ativação.";

pub const EXEMPLO: &str = "Escreva *claude* e a pergunta. Exemplo: _claude por que o céu é azul?_";
pub const AVISO_ON: &str = "IA ligada neste chat. Cada pergunta (só o texto, sem nome nem número) vai para a Anthropic e pode gerar custo. Evite dados sensíveis.";

#[derive(Debug, PartialEq)]
pub enum Trigger<'a> {
    None,
    Vazio,
    Pergunta(&'a str),
}

/// `claude` como 1ª palavra (sem caixa) + espaço em branco + pergunta. Só o texto da mensagem.
pub fn parse(text: &str) -> Trigger<'_> {
    let t = text.trim_start();
    let end = t.find(char::is_whitespace).unwrap_or(t.len());
    let (first, rest) = t.split_at(end);
    if !first.eq_ignore_ascii_case("claude") {
        return Trigger::None;
    }
    match rest.trim() {
        "" => Trigger::Vazio,
        q => Trigger::Pergunta(q),
    }
}

#[derive(Debug, PartialEq)]
pub enum IaCmd {
    On,
    Off,
    Status,
    Uso,
}

/// `/claude on|off|status` (dono). Outro argumento vira `Uso`.
pub fn parse_cmd(text: &str) -> Option<IaCmd> {
    let mut w = text.split_whitespace();
    if !w.next()?.eq_ignore_ascii_case("/claude") {
        return None;
    }
    Some(match w.next().map(str::to_lowercase).as_deref() {
        Some("on") => IaCmd::On,
        Some("off") => IaCmd::Off,
        Some("status") => IaCmd::Status,
        _ => IaCmd::Uso,
    })
}

#[derive(Debug, PartialEq)]
pub enum IaErr {
    SemChave,
    Falha,
}

impl IaErr {
    pub fn reply(&self) -> &'static str {
        match self {
            IaErr::SemChave => "A IA está sem chave neste servidor.",
            IaErr::Falha => "Não consegui responder agora. Tente de novo daqui a pouco.",
        }
    }
}

/// Corpo do pedido: instrução fixa em `system`, só a pergunta em `user`. Sem ferramentas.
pub fn build_body(q: &str) -> Value {
    json!({
        "model": MODEL,
        "max_tokens": MAX_TOKENS,
        "system": SYSTEM,
        "output_config": {"effort": "high"},
        "messages": [{"role": "user", "content": q}],
    })
}

/// Só blocos `text` da resposta final; truncada (`max_tokens`) ou sem texto = `None`.
pub fn extract(v: &Value) -> Option<String> {
    if v["stop_reason"] == "max_tokens" {
        return None;
    }
    let t: String = v["content"]
        .as_array()?
        .iter()
        .filter(|b| b["type"] == "text")
        .filter_map(|b| b["text"].as_str())
        .collect();
    let t = clip(t.trim(), MAX_A);
    (!t.is_empty()).then_some(t)
}

/// Corta em `max` caracteres (fronteira de char) e impede que a resposta vire comando.
pub fn clip(s: &str, max: usize) -> String {
    let c: String = s.chars().take(max).collect();
    if c.starts_with('/') {
        format!("\u{200b}{c}")
    } else {
        c
    }
}

/// Uma chamada, sem retry. A chave vem do ambiente só aqui e nunca é registrada.
pub async fn ask(q: &str) -> Result<String, IaErr> {
    let key = std::env::var("ANTHROPIC_API_KEY").map_err(|_| IaErr::SemChave)?;
    if key.trim().is_empty() {
        return Err(IaErr::SemChave);
    }
    let body = build_body(q);
    let call = tokio::task::spawn_blocking(move || {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(PRAZO))
            .http_status_as_error(true)
            .build()
            .into();
        let mut r = agent
            .post(URL)
            .header("x-api-key", key.trim())
            .header("anthropic-version", "2023-06-01")
            .send_json(body)
            .map_err(|_| IaErr::Falha)?;
        r.body_mut().read_json::<Value>().map_err(|_| IaErr::Falha)
    });
    let v = tokio::time::timeout(PRAZO + Duration::from_secs(2), call)
        .await
        .map_err(|_| IaErr::Falha)?
        .map_err(|_| IaErr::Falha)??;
    extract(&v).ok_or(IaErr::Falha)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gatilho() {
        assert_eq!(
            parse("Claude por que o céu é azul?"),
            Trigger::Pergunta("por que o céu é azul?")
        );
        assert_eq!(
            parse("  \nCLAUDE\n quanto é 2+2"),
            Trigger::Pergunta("quanto é 2+2")
        );
        assert_eq!(parse("claude"), Trigger::Vazio);
        assert_eq!(parse("claude   "), Trigger::Vazio);
        for n in [
            "claudete oi",
            "oi claude",
            "/claude oi",
            "claude,oi",
            "",
            "claudé x",
        ] {
            assert_eq!(parse(n), Trigger::None, "{n}");
        }
    }

    #[test]
    fn comando() {
        assert_eq!(parse_cmd("/claude on"), Some(IaCmd::On));
        assert_eq!(parse_cmd("/CLAUDE off"), Some(IaCmd::Off));
        assert_eq!(parse_cmd("/claude status"), Some(IaCmd::Status));
        assert_eq!(parse_cmd("/claude"), Some(IaCmd::Uso));
        assert_eq!(parse_cmd("claude on"), None);
        assert_eq!(parse_cmd("/claudex on"), None);
    }

    #[test]
    fn corpo_so_tem_a_pergunta() {
        let b = build_body("oi 😀");
        assert_eq!(b["model"], "claude-haiku-5-5");
        assert_eq!(b["output_config"]["effort"], "high");
        assert!(b.get("tools").is_none());
        assert_eq!(b["messages"].as_array().unwrap().len(), 1);
        assert_eq!(b["messages"][0]["content"], "oi 😀");
    }

    #[test]
    fn extrai_texto() {
        let ok = json!({"stop_reason":"end_turn","content":[
            {"type":"thinking","thinking":"segredo"},{"type":"text","text":"102. "},{"type":"text","text":"Pronto."}]});
        assert_eq!(extract(&ok).as_deref(), Some("102. Pronto."));
        assert_eq!(
            extract(&json!({"stop_reason":"max_tokens","content":[{"type":"text","text":"x"}]})),
            None
        );
        assert_eq!(
            extract(&json!({"content":[{"type":"thinking","thinking":"x"}]})),
            None
        );
        assert_eq!(extract(&json!({"error":{}})), None);
    }

    #[test]
    fn corta_unicode_e_barra() {
        let longa = "é".repeat(600);
        assert_eq!(clip(&longa, MAX_A).chars().count(), 500);
        assert!(!clip("/s agora", 500).starts_with('/'));
    }
}
