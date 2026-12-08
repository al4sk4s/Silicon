//! Contas do WhatsApp (spec 019): até duas, cada uma com pasta, sessão e ajustes próprios.
use crate::config::{Result, Store};
use std::path::{Path, PathBuf};

pub const MAX: usize = 2;
/// Paleta fixa (chave, cor CSS): contraste legível e sem cores parecidas.
pub const PALETA: [(&str, &str); 6] = [
    ("azul", "#3b82f6"),
    ("verde", "#22c55e"),
    ("laranja", "#f97316"),
    ("roxo", "#a855f7"),
    ("rosa", "#ec4899"),
    ("ciano", "#06b6d4"),
];

#[derive(Clone, Debug, PartialEq)]
pub struct Conta {
    pub id: String,
    pub nome: String,
    /// Chave da `PALETA`.
    pub cor: String,
}

/// Pasta da conta dentro do diretório de dados.
pub fn pasta(dir: &Path, id: &str) -> PathBuf {
    dir.join("contas").join(id)
}

/// Id estável a partir do nome: minúsculas, letras/dígitos e `-`, até 24 caracteres.
pub fn slug(nome: &str) -> String {
    let mut o = String::new();
    for c in nome.trim().to_lowercase().chars() {
        let c = match c {
            'á' | 'à' | 'â' | 'ã' => 'a',
            'é' | 'ê' => 'e',
            'í' => 'i',
            'ó' | 'ô' | 'õ' => 'o',
            'ú' | 'ü' => 'u',
            'ç' => 'c',
            c => c,
        };
        if c.is_ascii_alphanumeric() {
            o.push(c);
        } else if !o.ends_with('-') && !o.is_empty() {
            o.push('-');
        }
    }
    o.trim_end_matches('-').chars().take(24).collect()
}

/// Nome de 1 a 30 caracteres, sem controle (vai para HTML e para a lista gravada).
pub fn nome_valido(n: &str) -> bool {
    let n = n.trim();
    (1..=30).contains(&n.chars().count()) && !n.chars().any(char::is_control)
}

pub fn cor_valida(c: &str) -> bool {
    PALETA.iter().any(|(k, _)| *k == c)
}

/// Formato: uma conta por linha, `id<TAB>cor<TAB>nome`.
pub fn parse(s: &str) -> Vec<Conta> {
    s.lines()
        .filter_map(|l| {
            let mut p = l.splitn(3, '\t');
            let (id, cor, nome) = (p.next()?, p.next()?, p.next()?);
            (!id.is_empty() && nome_valido(nome)).then(|| Conta {
                id: id.into(),
                cor: cor.into(),
                nome: nome.into(),
            })
        })
        .collect()
}

pub fn serialize(v: &[Conta]) -> String {
    v.iter()
        .map(|c| format!("{}\t{}\t{}", c.id, c.cor, c.nome))
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn lista(global: &Store) -> Result<Vec<Conta>> {
    Ok(parse(&global.get("contas")?.unwrap_or_default()))
}

pub fn salva(global: &Store, v: &[Conta]) -> Result<()> {
    global.set("contas", &serialize(v))
}

/// Cria a pasta da conta (0700) e devolve o caminho.
pub fn cria_pasta(dir: &Path, id: &str) -> Result<PathBuf> {
    let p = pasta(dir, id);
    let mut b = std::fs::DirBuilder::new();
    b.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut b, 0o700);
    b.create(&p)?;
    Ok(p)
}

/// Primeira subida com o layout antigo: o `silicon.db` e o `session.db` da raiz viram a conta
/// "principal" (sem repareamento). Idempotente: com `contas` já gravado não faz nada.
/// O `silicon.db` da raiz fica como banco global (senha, bind); a cópia da conta não leva a senha.
pub fn migra_legado(dir: &Path, global: &Store) -> Result<Vec<Conta>> {
    let v = lista(global)?;
    if !v.is_empty() {
        return Ok(v);
    }
    let conta = Conta {
        id: "principal".into(),
        nome: "Principal".into(),
        cor: "azul".into(),
    };
    let p = cria_pasta(dir, &conta.id)?;
    let destino = p.join("silicon.db");
    if !destino.exists() {
        global.copia_para(&destino)?;
        Store::open(&destino)?.remove("password_hash")?;
    }
    for sufixo in ["", "-wal", "-shm"] {
        let (de, para) = (
            dir.join(format!("session.db{sufixo}")),
            p.join(format!("session.db{sufixo}")),
        );
        if de.exists() && !para.exists() {
            std::fs::rename(de, para)?;
        }
    }
    Store::open(&destino)?.set("commands_on", "1")?;
    salva(global, std::slice::from_ref(&conta))?;
    Ok(vec![conta])
}

/// Chaves de ajuste que uma conta nova herda da outra (spec 019, RF8). Papéis, dono, regras,
/// sessão e status de cookies **não** são copiados.
const HERDA: &[&str] = &[
    "delay_min_ms",
    "delay_max_ms",
    "typing_on",
    "dl_timeout_s",
    "sticker_per_min",
    "sticker_sound",
    "sticker_sound_max_s",
    "sticker_sound_max_kb",
    "sticker_framing",
    "sticker_priority",
    "sticker_pack_name",
    "sticker_publisher",
    "video_sticker_mode",
    "dl_per_min",
    "dedupe_min",
    "alertas_hora",
];

/// Copia da `origem` os ajustes herdáveis para o `destino` e deixa os comandos **desligados**.
pub fn herda(origem: &Store, destino: &Store) -> Result<()> {
    for k in HERDA {
        if let Some(v) = origem.get(k)? {
            destino.set(k, &v)?;
        }
    }
    destino.set_commands_on(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slug_e_nome() {
        assert_eq!(slug(" Comunidade Ação! "), "comunidade-acao");
        assert_eq!(slug("!!!"), "");
        assert!(nome_valido("Principal") && !nome_valido("  ") && !nome_valido("a\tb"));
        assert!(!nome_valido(&"x".repeat(31)));
    }

    #[test]
    fn ida_e_volta() {
        let v = vec![
            Conta {
                id: "a".into(),
                nome: "Um".into(),
                cor: "azul".into(),
            },
            Conta {
                id: "b".into(),
                nome: "Dois e meio".into(),
                cor: "rosa".into(),
            },
        ];
        assert_eq!(parse(&serialize(&v)), v);
        assert!(cor_valida("verde") && !cor_valida("x"));
    }

    #[test]
    fn migra_uma_vez_e_tira_a_senha() {
        let dir = std::env::temp_dir().join(format!("silicon-mig-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let g = Store::open(&dir.join("silicon.db")).unwrap();
        g.set("password_hash", "h").unwrap();
        g.set("owner_jid", "x@s.whatsapp.net").unwrap();
        std::fs::write(dir.join("session.db"), b"sessao").unwrap();
        let v = migra_legado(&dir, &g).unwrap();
        assert_eq!(v.len(), 1);
        let p = pasta(&dir, "principal");
        assert_eq!(std::fs::read(p.join("session.db")).unwrap(), b"sessao");
        assert!(!dir.join("session.db").exists());
        let c = Store::open(&p.join("silicon.db")).unwrap();
        assert_eq!(c.password_hash().unwrap(), None);
        assert_eq!(c.owner_jid().unwrap().as_deref(), Some("x@s.whatsapp.net"));
        assert!(c.commands_on().unwrap());
        assert_eq!(g.password_hash().unwrap().as_deref(), Some("h"));
        assert_eq!(migra_legado(&dir, &g).unwrap(), v); // idempotente
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn nova_conta_herda_ajustes_sem_dono_e_sem_comandos() {
        let (a, b) = (Store::memory().unwrap(), Store::memory().unwrap());
        a.set("dl_per_min", "7").unwrap();
        a.set("owner_jid", "x@s.whatsapp.net").unwrap();
        herda(&a, &b).unwrap();
        assert_eq!(b.get("dl_per_min").unwrap().as_deref(), Some("7"));
        assert_eq!(b.owner_jid().unwrap(), None);
        assert!(!b.commands_on().unwrap());
    }
}
