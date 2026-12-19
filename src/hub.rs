//! Supervisor das contas (spec 019): sobe a task de cada uma, e cria/remove contas a pedido do painel.
use crate::config::Store;
use crate::contas::{self, Conta, MAX};
use crate::panel::{self, Rotas};
use crate::state::{AppState, Pedido, Shared, now};
use crate::wa;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};
use tokio::task::JoinHandle;

type Viva = (Arc<AppState>, JoinHandle<()>);

pub struct Hub {
    dir: PathBuf,
    shared: Arc<Shared>,
    rotas: Rotas,
    https: bool,
    /// `SILICON_PAIR_PHONE`: só semeia a conta "principal" que nunca escolheu método.
    seed_phone: Option<String>,
    /// Fim inesperado de uma conta: o processo sai com erro e o systemd reinicia (como na 018).
    fatal: UnboundedSender<String>,
    tasks: Mutex<HashMap<String, Viva>>,
}

impl Hub {
    pub fn new(
        dir: PathBuf,
        shared: Arc<Shared>,
        rotas: Rotas,
        https: bool,
        seed_phone: Option<String>,
        fatal: UnboundedSender<String>,
    ) -> Arc<Self> {
        Arc::new(Hub {
            dir,
            shared,
            rotas,
            https,
            seed_phone,
            fatal,
            tasks: Mutex::default(),
        })
    }

    fn global(&self) -> &Store {
        self.shared.global.as_ref().expect("banco global")
    }

    /// Abre a conta (pasta, banco, estado, rota do painel) e inicia a task do WhatsApp.
    pub fn sobe(&self, conta: Conta) -> Result<(), Box<dyn std::error::Error>> {
        let pasta = contas::cria_pasta(&self.dir, &conta.id)?;
        let store = Store::open(&pasta.join("silicon.db"))?;
        if conta.id == "principal"
            && let Some(p) = &self.seed_phone
            && store.get("pair_method")?.is_none()
        {
            store.set_pair("phone", p)?;
        }
        let st = Arc::new(AppState::com(
            self.shared.clone(),
            conta.clone(),
            store,
            Arc::new(RwLock::new(Default::default())),
            self.https,
        ));
        st.reload_roles()?;
        self.shared
            .contas
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .push((conta.clone(), Arc::downgrade(&st)));
        self.rotas
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .push((conta.id.clone(), panel::router(st.clone())));
        // Retenção do histórico de alertas (spec 003, RF6): na partida e a cada hora; para sozinha
        // quando a conta é removida (o `Weak` não sobe mais).
        let purga = Arc::downgrade(&st);
        tokio::spawn(async move {
            let mut t = tokio::time::interval(std::time::Duration::from_secs(3600));
            loop {
                t.tick().await; // o 1º tick é imediato: cobre a partida
                let Some(st) = purga.upgrade() else { break };
                let dias = st.store.retencao_dias().unwrap_or(7);
                let _ = st.store.purge_alerts(dias, now());
                let _ = st.store.mem_purga(now() as i64);
            }
        });
        let session = pasta
            .join("session.db")
            .to_str()
            .ok_or("caminho da sessão não é UTF-8")?
            .to_string();
        let (s2, fatal, id) = (st.clone(), self.fatal.clone(), conta.id.clone());
        let h = tokio::spawn(async move {
            if let Err(e) = wa::run(s2, &session).await {
                let _ = fatal.send(format!("conta {id}: {e}"));
            }
        });
        self.tasks
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(conta.id, (st, h));
        Ok(())
    }

    fn vivas(&self) -> Vec<Conta> {
        self.shared.lista().into_iter().map(|(c, _)| c).collect()
    }

    /// Cria a conta: copia os ajustes da primeira, nasce com os comandos desligados.
    pub async fn criar(&self, nome: &str, cor: &str) -> Result<(), String> {
        let nome = nome.trim();
        let atuais = self.vivas();
        if atuais.len() >= MAX {
            return Err(format!("Limite de {MAX} contas."));
        }
        if !contas::nome_valido(nome) || !contas::cor_valida(cor) {
            return Err("Nome ou cor inválidos.".into());
        }
        let base = match contas::slug(nome) {
            s if s.is_empty() => "conta".to_string(),
            s => s,
        };
        let mut id = base.clone();
        let mut n = 2;
        while atuais.iter().any(|c| c.id == id) {
            id = format!("{base}-{n}");
            n += 1;
        }
        let conta = Conta {
            id,
            nome: nome.into(),
            cor: cor.into(),
        };
        let origem = self.shared.lista().into_iter().find_map(|(_, l)| l);
        let pasta = contas::cria_pasta(&self.dir, &conta.id).map_err(|e| e.to_string())?;
        let novo = Store::open(&pasta.join("silicon.db")).map_err(|e| e.to_string())?;
        match origem {
            Some(o) => contas::herda(&o.store, &novo).map_err(|e| e.to_string())?,
            None => novo.set_commands_on(false).map_err(|e| e.to_string())?,
        }
        drop(novo);
        let mut lista = atuais;
        lista.push(conta.clone());
        contas::salva(self.global(), &lista).map_err(|e| e.to_string())?;
        self.sobe(conta).map_err(|e| e.to_string())
    }

    /// Encerra a conta (cliente e task), tira do painel e apaga a pasta dela (sessão incluída).
    pub async fn remover(&self, id: &str) -> Result<(), String> {
        let atuais = self.vivas();
        if atuais.len() <= 1 {
            return Err("Precisa ficar pelo menos uma conta.".into());
        }
        if !atuais.iter().any(|c| c.id == id) {
            return Err("Conta não encontrada.".into());
        }
        let entrada = self
            .tasks
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(id);
        if let Some((st, h)) = entrada {
            let client = st.client.lock().unwrap_or_else(|e| e.into_inner()).take();
            if let Some(c) = client {
                let _ = c.shutdown().await;
            }
            h.abort();
            let _ = h.await;
        }
        self.rotas
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|(i, _)| i != id);
        self.shared
            .contas
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|(c, _)| c.id != id);
        let resto: Vec<Conta> = atuais.into_iter().filter(|c| c.id != id).collect();
        contas::salva(self.global(), &resto).map_err(|e| e.to_string())?;
        std::fs::remove_dir_all(contas::pasta(&self.dir, id)).map_err(|e| e.to_string())
    }

    /// Atende os pedidos do painel até o canal fechar.
    pub async fn atende(self: Arc<Self>, mut rx: UnboundedReceiver<Pedido>) {
        while let Some(p) = rx.recv().await {
            match p {
                Pedido::Criar { nome, cor, resp } => {
                    let _ = resp.send(self.criar(&nome, &cor).await);
                }
                Pedido::Remover { id, resp } => {
                    let _ = resp.send(self.remover(&id).await);
                }
            }
        }
    }
}
