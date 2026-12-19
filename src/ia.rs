//! Spec 020: `claude pergunta`. Só texto da pergunta vai à Anthropic; nada é registrado.
use serde_json::Value;
use std::time::Duration;

pub const MODEL: &str = "claude-haiku-5-5";
pub const MAX_Q: usize = 1000;
pub const MAX_A: usize = 500;
pub const PER_MIN: usize = 3;
const PRAZO: Duration = Duration::from_secs(30);

const SYSTEM: &str = "Você é o Silicon, o bot de um grupo de amigos. Responda em português brasileiro em uma a três frases curtas. Responda primeiro à pergunta e use uma piada leve se combinar com o assunto. Se for sério, seja direto e acolhedor. Sem humilhar ninguém, inventar fatos ou fingir acesso ao grupo ou à internet. Quando faltar contexto, peça só o detalhe que falta. Não comece com comandos nem com a palavra de ativação.";

pub const EXEMPLO: &str = "Escreva *claude* e a pergunta. Exemplo: _claude por que o céu é azul?_";
pub const AVISO_ON: &str = "IA ligada neste chat. Cada pergunta (só o texto, sem nome nem número) vai para a Anthropic e gasta do limite da assinatura do dono. Evite dados sensíveis.";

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
            IaErr::SemChave => {
                "A IA não está disponível neste servidor (Claude Code não instalado ou sem login)."
            }
            IaErr::Falha => "Não consegui responder agora. Tente de novo daqui a pouco.",
        }
    }
}

/// Saída de `claude -p --output-format json`: só o `result` final; erro, truncada ou vazia = `None`.
pub fn extract(v: &Value) -> Option<String> {
    if v["is_error"] != false || v["stop_reason"] != "end_turn" {
        return None;
    }
    let t = clip(v["result"].as_str()?.trim(), MAX_A);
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

fn claude_cmd() -> tokio::process::Command {
    let mut c =
        tokio::process::Command::new(std::env::var("CLAUDE_BIN").unwrap_or("claude".into()));
    // Assinatura do Claude Code logado: sem chave de API; sem tráfego/cache extra que gasta do plano.
    c.env_remove("ANTHROPIC_API_KEY")
        .env_remove("ANTHROPIC_AUTH_TOKEN")
        .env("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1")
        .env("CLAUDE_CODE_DISABLE_ATTACHMENTS", "1")
        .env("DISABLE_PROMPT_CACHING", "1")
        // Pasta vazia: nenhum CLAUDE.md, memória ou repositório ao alcance do modelo.
        .current_dir(std::env::temp_dir())
        .kill_on_drop(true)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null());
    c
}

/// `true` se o Claude Code está instalado e logado (`claude auth status`).
pub async fn pronto() -> bool {
    let mut c = claude_cmd();
    c.args(["auth", "status"]);
    let Ok(Ok(out)) = tokio::time::timeout(Duration::from_secs(10), c.output()).await else {
        return false;
    };
    serde_json::from_slice::<Value>(&out.stdout).is_ok_and(|v| v["loggedIn"] == true)
}

/// Uma chamada ao `claude -p`, sem ferramentas, sessão ou retry. A pergunta vai por stdin
/// (não aparece no `ps`) e nada dela é registrado.
pub async fn ask(q: &str) -> Result<String, IaErr> {
    use tokio::io::AsyncWriteExt;
    let mut c = claude_cmd();
    c.args([
        "-p",
        "--tools",
        "",
        "--safe-mode",
        "--no-session-persistence",
        "--name",
        "silicon",
        "--output-format",
        "json",
        "--model",
        MODEL,
        "--effort",
        "high",
        "--system-prompt",
        SYSTEM,
    ]);
    let mut child = c.spawn().map_err(|_| IaErr::SemChave)?;
    let mut stdin = child.stdin.take().ok_or(IaErr::Falha)?;
    let q = q.to_owned();
    tokio::spawn(async move {
        let _ = stdin.write_all(q.as_bytes()).await;
    });
    let out = tokio::time::timeout(PRAZO, child.wait_with_output())
        .await
        .map_err(|_| IaErr::Falha)? // timeout: o filho morre ao cair (kill_on_drop)
        .map_err(|_| IaErr::Falha)?;
    let v: Value = serde_json::from_slice(&out.stdout).map_err(|_| IaErr::Falha)?;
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
    fn extrai_resultado_do_cli() {
        let ok = serde_json::json!({"is_error":false,"stop_reason":"end_turn","result":" 102. Pronto. "});
        assert_eq!(extract(&ok).as_deref(), Some("102. Pronto."));
        for ruim in [
            serde_json::json!({"is_error":true,"stop_reason":"end_turn","result":"x"}),
            serde_json::json!({"is_error":false,"stop_reason":"max_tokens","result":"x"}),
            serde_json::json!({"is_error":false,"stop_reason":"end_turn","result":"  "}),
            serde_json::json!({"is_error":false,"stop_reason":"end_turn"}),
            serde_json::json!({}),
        ] {
            assert_eq!(extract(&ruim), None);
        }
    }

    #[test]
    fn corta_unicode_e_barra() {
        let longa = "é".repeat(600);
        assert_eq!(clip(&longa, MAX_A).chars().count(), 500);
        assert!(!clip("/s agora", 500).starts_with('/'));
    }

    /// Usa o Claude Code real (custo mínimo no plano): `cargo test -- --ignored ia_real`.
    #[tokio::test]
    #[ignore]
    async fn ia_real() {
        assert!(pronto().await);
        let r = ask("quanto é 17 vezes 6?").await.unwrap();
        assert!(r.contains("102") && r.chars().count() <= MAX_A, "{r}");
    }
}
