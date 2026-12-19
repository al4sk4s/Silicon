//! Estado compartilhado entre o painel e o bot (só metadados: nunca conteúdo, P4).
use crate::auth::{RateLimiter, Sessions};
use crate::config::Store;
use crate::contas::Conta;
use crate::roles::ChatRoles;
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, RwLock, Weak};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_EVENTS: usize = 200;
const MAX_DEBUG: usize = 300;
const MAX_RECENT: usize = 100;

/// Evento do log do painel: horário (unix s), tipo e JID. Sem texto de mensagem.
pub struct Event {
    pub at: u64,
    pub kind: String,
    pub jid: String,
}

/// Linha do painel Debug: categoria curta + mensagem (nunca link, texto ou cookie).
pub struct Dbg {
    pub at: u64,
    pub cat: String,
    pub msg: String,
}

#[derive(Default)]
pub struct Status {
    pub connected: bool,
    /// Número pareado, `None` antes do pareamento.
    pub number: Option<String>,
}

/// Pareamento em andamento (spec 005). Só memória: QR e código são credenciais temporárias.
#[derive(Default)]
pub struct Pairing {
    pub qr: Option<String>,
    /// Validade do QR atual (s) e quando chegou (unix s).
    pub ttl: u64,
    pub at: u64,
    pub code: Option<String>,
    /// A lib parou de emitir QRs; só "tentar de novo" resolve.
    pub exhausted: bool,
    /// WhatsApp encerrou a sessão (logout); `wa::run` precisa apagar o `session.db` antigo
    /// antes de reparear, senão o próximo `build()` reabre credenciais já mortas (spec 017).
    pub logged_out: bool,
}

/// Pedido do painel ao supervisor (`main.rs`), que sobe/derruba as tasks das contas.
#[derive(Debug)]
pub enum Pedido {
    Criar {
        nome: String,
        cor: String,
        resp: tokio::sync::oneshot::Sender<Result<(), String>>,
    },
    Remover {
        id: String,
        resp: tokio::sync::oneshot::Sender<Result<(), String>>,
    },
}

/// O que as contas dividem: login do painel, banco global, limite de tarefas pesadas e a lista de contas.
pub struct Shared {
    /// Senha, bind e lista de contas. `None` só nos testes (a senha fica no store da conta).
    pub global: Option<Store>,
    pub sessions: Sessions,
    pub limiter: RateLimiter,
    /// Downloads/áudio simultâneos no processo todo (spec 019, RF9).
    pub heavy: tokio::sync::Semaphore,
    pub contas: RwLock<Vec<(Conta, Weak<AppState>)>>,
    pub pedidos: Option<tokio::sync::mpsc::UnboundedSender<Pedido>>,
    /// Comandos já assumidos: id da mensagem -> (quando, conta). Evita 2 contas (ou uma reentrega)
    /// responderem o mesmo comando. shortcut: só em memória, zera ao reiniciar; basta para um processo só.
    claims: Mutex<HashMap<String, (std::time::Instant, String)>>,
}

const CLAIM_TTL: std::time::Duration = std::time::Duration::from_secs(30 * 60);

impl Shared {
    /// `Ok` se esta conta assume o comando; `Err((dona, segundos))` se outra (ou ela mesma antes) já assumiu.
    pub fn claim(&self, id: &str, conta: &str) -> Result<(), (String, u64)> {
        self.claim_at(id, conta, std::time::Instant::now())
    }

    fn claim_at(
        &self,
        id: &str,
        conta: &str,
        now: std::time::Instant,
    ) -> Result<(), (String, u64)> {
        let mut m = self.claims.lock().unwrap_or_else(|e| e.into_inner());
        m.retain(|_, (t, _)| now.duration_since(*t) < CLAIM_TTL);
        if let Some((t, c)) = m.get(id) {
            return Err((c.clone(), now.duration_since(*t).as_secs()));
        }
        m.insert(id.into(), (now, conta.into()));
        Ok(())
    }

    pub fn new(
        global: Option<Store>,
        heavy: usize,
        pedidos: Option<tokio::sync::mpsc::UnboundedSender<Pedido>>,
    ) -> Arc<Self> {
        Arc::new(Shared {
            global,
            sessions: Sessions::new(std::time::Duration::from_secs(12 * 3600)),
            limiter: RateLimiter::new(),
            heavy: tokio::sync::Semaphore::new(heavy),
            contas: Default::default(),
            pedidos,
            claims: Default::default(),
        })
    }

    /// Contas na ordem da lista, com o estado vivo (se ainda existir).
    pub fn lista(&self) -> Vec<(Conta, Option<Arc<AppState>>)> {
        let v = self.contas.read().unwrap_or_else(|e| e.into_inner());
        v.iter().map(|(c, w)| (c.clone(), w.upgrade())).collect()
    }
}

pub struct AppState {
    pub shared: Arc<Shared>,
    /// Esta conta (nome e cor para o painel).
    pub conta: Conta,
    pub pairing: Mutex<Pairing>,
    /// Painel pede para refazer a sessão de pareamento.
    pub restart: tokio::sync::Notify,
    pub store: Store,
    pub roles: ChatRoles,
    /// Limite de figurinhas por chat (spec 002).
    pub sticker_limit: crate::stickers::limit::Limiter,
    /// Limite de downloads por chat (spec 004).
    pub dl_limit: crate::stickers::limit::Limiter,
    /// Spec 020: limite de perguntas à IA por chat e uma chamada por vez nesta conta.
    pub ia_limit: crate::stickers::limit::Limiter,
    pub ia_busy: tokio::sync::Semaphore,
    /// Spec 021: memória por chat em RAM (segmentos e candidatos); perdida ao reiniciar de propósito.
    pub mem: Mutex<crate::memoria::Ram>,
    pub status: Mutex<Status>,
    pub events: Mutex<VecDeque<Event>>,
    /// Anel de diagnóstico mostrado em /debug (só memória).
    pub debug: Mutex<VecDeque<Dbg>>,
    /// Grupos (jid, assunto) vindos de `list_participating`; só rótulo (RF12).
    pub groups: Mutex<Vec<(String, String)>>,
    /// JIDs que mandaram mensagem recentemente (jid -> unix s). Só em memória.
    pub recent: Mutex<HashMap<String, u64>>,
    /// Cliente do WhatsApp enquanto a sessão está de pé (spec 007: consulta de números).
    pub client: Mutex<Option<std::sync::Arc<whatsapp_rust::Client>>>,
    /// Painel servido por HTTPS: cookie ganha `Secure`.
    pub https: bool,
    /// Última amostra de RAM/CPU (RF9 da spec 005) e o instante de início (uptime).
    pub metricas: crate::metrics::Slot,
    pub boot: std::time::Instant,
    /// Spec 003: detector compilado (trocado sem reiniciar), dedupe e limite por hora.
    pub detector: std::sync::RwLock<std::sync::Arc<crate::detector::Detector>>,
    pub dedupe: Mutex<crate::alerta::Dedupe>,
    pub limite: Mutex<crate::alerta::Limite>,
}

fn local_tm(secs: u64) -> libc::tm {
    let t = secs as libc::time_t;
    // SAFETY: `tm` é zerado e só preenchido por localtime_r (thread-safe) a partir de `t`.
    unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        tm
    }
}

/// Horário local "HH:MM:SS" de um instante unix (usa o fuso do sistema).
pub fn local_hms(secs: u64) -> String {
    let tm = local_tm(secs);
    format!("{:02}:{:02}:{:02}", tm.tm_hour, tm.tm_min, tm.tm_sec)
}

/// Relógio local nos logs do `tracing` (o feature `local-time` exigiria o crate `time`).
pub struct LocalClock;

impl tracing_subscriber::fmt::time::FormatTime for LocalClock {
    fn format_time(&self, w: &mut tracing_subscriber::fmt::format::Writer<'_>) -> std::fmt::Result {
        let tm = local_tm(now());
        write!(
            w,
            "{:04}-{:02}-{:02} {}",
            tm.tm_year + 1900,
            tm.tm_mon + 1,
            tm.tm_mday,
            local_hms(now())
        )
    }
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

impl AppState {
    /// Conta avulsa, com tudo próprio (testes).
    #[cfg(test)]
    pub fn new(store: Store, roles: ChatRoles, https: bool) -> Self {
        let c = Conta {
            id: "principal".into(),
            nome: "Principal".into(),
            cor: "azul".into(),
        };
        Self::com(Shared::new(None, 2, None), c, store, roles, https)
    }

    pub fn com(
        shared: Arc<Shared>,
        conta: Conta,
        store: Store,
        roles: ChatRoles,
        https: bool,
    ) -> Self {
        let st = AppState {
            shared,
            conta,
            store,
            roles,
            sticker_limit: Default::default(),
            pairing: Mutex::default(),
            restart: Default::default(),
            dl_limit: Default::default(),
            ia_limit: Default::default(),
            ia_busy: tokio::sync::Semaphore::new(1),
            mem: Mutex::default(),
            status: Mutex::default(),
            events: Mutex::default(),
            debug: Mutex::default(),
            groups: Mutex::default(),
            recent: Mutex::default(),
            client: Mutex::default(),
            https,
            metricas: Mutex::default(),
            boot: std::time::Instant::now(),
            detector: Default::default(),
            dedupe: Mutex::new(crate::alerta::Dedupe::novo()),
            limite: Mutex::default(),
        };
        // Regra salva inválida não derruba o boot: detector vazio e aviso no log.
        if let Err(e) = st.recarrega_detector() {
            tracing::warn!("detector vazio: {e}");
        }
        st
    }

    /// Recompila regras e ignorar do banco e troca o detector. Chamar após toda escrita no painel.
    pub fn recarrega_detector(&self) -> Result<(), String> {
        let regras: Vec<_> = self
            .store
            .rules()
            .map_err(|e| e.to_string())?
            .into_iter()
            .map(|(id, nome, padrao, ativa)| crate::detector::Regra {
                id,
                nome,
                padrao,
                ativa,
            })
            .collect();
        let ign: Vec<String> = self
            .store
            .ignores()
            .map_err(|e| e.to_string())?
            .into_iter()
            .map(|(_, p)| p)
            .collect();
        let d = crate::detector::Detector::novo(&regras, &ign)?;
        *self.detector.write().unwrap_or_else(|e| e.into_inner()) = std::sync::Arc::new(d);
        Ok(())
    }

    /// Onde está a senha do painel: o banco global (ou o da própria conta, nos testes).
    pub fn pw_store(&self) -> &Store {
        self.shared.global.as_ref().unwrap_or(&self.store)
    }

    pub fn lock_pairing(&self) -> std::sync::MutexGuard<'_, Pairing> {
        self.pairing.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Registra um passo/erro para a aba Debug e para o log.
    pub fn dbg(&self, cat: &str, msg: &str) {
        tracing::info!(cat, "debug: {msg}");
        let mut q = self.debug.lock().unwrap_or_else(|e| e.into_inner());
        if q.len() == MAX_DEBUG {
            q.pop_front();
        }
        q.push_back(Dbg {
            at: now(),
            cat: cat.into(),
            msg: msg.into(),
        });
    }

    pub fn push_event(&self, kind: &str, jid: &str) {
        let mut q = self.events.lock().unwrap_or_else(|e| e.into_inner());
        if q.len() == MAX_EVENTS {
            q.pop_front();
        }
        q.push_back(Event {
            at: now(),
            kind: kind.into(),
            jid: jid.into(),
        });
    }

    /// Guarda só o JID e o horário de quem falou (alimenta a lista do painel).
    pub fn note_recent(&self, jid: &str) {
        let mut m = self.recent.lock().unwrap_or_else(|e| e.into_inner());
        if m.len() >= MAX_RECENT
            && !m.contains_key(jid)
            && let Some(old) = m.iter().min_by_key(|(_, t)| **t).map(|(k, _)| k.clone())
        {
            m.remove(&old);
        }
        m.insert(jid.into(), now());
    }

    /// Relê a tabela `roles` para o cache. Chamar após toda escrita de papel.
    pub fn reload_roles(&self) -> crate::config::Result<()> {
        let fresh = self.store.roles()?;
        *self.roles.write().unwrap_or_else(|e| e.into_inner()) = fresh;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn claim_primeira_ganha_e_expira() {
        let sh = Shared::new(None, 1, None);
        let t0 = std::time::Instant::now();
        assert!(sh.claim_at("m1", "bot", t0).is_ok());
        assert_eq!(sh.claim_at("m1", "alt", t0).unwrap_err().0, "bot");
        assert!(sh.claim_at("m2", "alt", t0).is_ok());
        let tarde = t0 + CLAIM_TTL + std::time::Duration::from_secs(1);
        assert!(sh.claim_at("m1", "alt", tarde).is_ok());
    }

    use super::*;

    #[test]
    fn local_hms_format() {
        let h = local_hms(1_700_000_000);
        assert_eq!((h.len(), &h[2..3], &h[5..6]), (8, ":", ":"));
    }

    #[test]
    fn pairing_logged_out_default_false() {
        assert!(!Pairing::default().logged_out);
    }
}
