//! Acompanhamento de uma leitura longa: sinal de cancelar e progresso legível de outra thread.
//!
//! Quem lê um modelo grande (a interface, que deixa a leitura numa thread de trabalho) passa um
//! [`Acompanhamento`] às funções `*_acompanhado`. A thread de leitura confere
//! [`Acompanhamento::cancelado`] nos laços grandes e anuncia a etapa e o avanço com
//! [`Acompanhamento::etapa`] e [`Acompanhamento::avancar`]. Quem está na interface lê com
//! [`Acompanhamento::progresso`] e, para parar, chama [`Acompanhamento::cancelar`].
//!
//! Além da etapa, há o **rótulo** ([`Acompanhamento::rotulo`]) e o **trecho** ([`Acompanhamento::trecho`]).
//! O rótulo diz o que está sendo lido ("Lendo modelo 2 de 5: cozinha.skp") e não é apagado por
//! [`Acompanhamento::etapa`], que o leitor de cada formato chama sozinho. O trecho diz em que
//! parte do total a leitura atual cai (um modelo de cada vez), para a barra geral não voltar a
//! zero a cada modelo.
//!
//! `Acompanhamento::default()` nunca cancela e ninguém olha: é o que as funções sem `_acompanhado`
//! usam. Clonar é barato e os clones compartilham o estado.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

/// O progresso compartilhado entre os clones (e entre os de [`Acompanhamento::com_sinal`]).
#[derive(Debug, Default)]
struct Estado {
    feitos: AtomicU64,
    total: AtomicU64,
    etapa: Mutex<String>,
    rotulo: Mutex<String>,
    /// Quando definido: a fração da etapa vai de `inicio` a `fim` do total (de 0 a 1).
    trecho: Mutex<Option<(f64, f64)>>,
    /// Gancho de teste (ver `definir_gancho_de_consultas`); `tem_gancho` evita o lock no caminho comum.
    gancho: Mutex<Option<Gancho>>,
    tem_gancho: AtomicBool,
}

/// Função chamada a cada consulta de cancelamento, com o progresso atual. Só para teste.
#[derive(Clone)]
struct Gancho(Arc<dyn Fn(&Progresso) + Send + Sync>);

impl std::fmt::Debug for Gancho {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Gancho")
    }
}

/// Sinal de cancelar e progresso de uma leitura. Veja a doc do módulo.
#[derive(Debug, Clone, Default)]
pub struct Acompanhamento {
    cancelar: Arc<AtomicBool>,
    /// Sinais dos acompanhamentos ancestrais quando este é um filho com cancelamento local (por
    /// exemplo, para "Pular este modelo" sem desligar o "Cancelar" geral).
    pais: Vec<Arc<AtomicBool>>,
    estado: Arc<Estado>,
}

/// O que se vê do progresso num instante.
#[derive(Debug, Clone, PartialEq)]
pub struct Progresso {
    /// Etapa atual, em texto curto e em português (vazio antes da primeira etapa).
    pub etapa: String,
    /// O que está sendo lido, para quem vê de fora (vazio se ninguém pôs). Não muda com a etapa.
    pub rotulo: String,
    /// Fração de 0 a 1 do total (com o trecho, do total inteiro), quando se sabe; `None` se não.
    pub fracao: Option<f64>,
}

impl Acompanhamento {
    /// Um acompanhamento com o mesmo progresso deste e o `sinal` como cancelar: quem tem o sinal o
    /// liga (ou desliga) e a leitura vê. Serve a uma thread de trabalho que precisa cancelar por mais
    /// de uma causa (quem chamou, um prazo, outra thread): a espera de quem chamou junta as causas
    /// no `sinal`, e a leitura confere só o `sinal`. O progresso continua o do acompanhamento original.
    pub fn com_sinal(&self, sinal: Arc<AtomicBool>) -> Self {
        Self {
            cancelar: sinal,
            pais: Vec::new(),
            estado: Arc::clone(&self.estado),
        }
    }

    /// Um acompanhamento filho: compartilha o progresso deste e cancela quando `sinal_local`
    /// **ou** este acompanhamento pai (ou qualquer ancestral) é cancelado. Ligar `sinal_local`
    /// não cancela o pai.
    pub fn derivado(&self, sinal_local: Arc<AtomicBool>) -> Self {
        let mut pais = self.pais.clone();
        pais.push(Arc::clone(&self.cancelar));
        Self {
            cancelar: sinal_local,
            pais,
            estado: Arc::clone(&self.estado),
        }
    }

    /// Pede o cancelamento. A leitura para no próximo ponto de consulta.
    pub fn cancelar(&self) {
        self.cancelar.store(true, Ordering::SeqCst);
    }

    /// Se alguém pediu o cancelamento.
    pub fn cancelado(&self) -> bool {
        if self.estado.tem_gancho.load(Ordering::SeqCst) {
            let gancho = trava(&self.estado.gancho).clone();
            if let Some(Gancho(f)) = gancho {
                f(&self.progresso());
            }
        }
        self.cancelar.load(Ordering::SeqCst) || self.pais.iter().any(|p| p.load(Ordering::SeqCst))
    }

    /// Gancho de teste: chamado a cada consulta de cancelamento (`cancelado`), com o progresso atual.
    /// Deixa um teste pedir algo (como pular um modelo) no meio da leitura, sem depender do relógio:
    /// todo leitor consulta o cancelamento enquanto lê.
    ///
    /// **Só para teste; não use em produção.** O gancho roda na thread de leitura e vale para todos os
    /// clones e derivados (o estado é compartilhado). Não chame `cancelado` dentro dele (recursão
    /// infinita), e cada consulta passa a montar o progresso (duas `String`).
    #[doc(hidden)]
    pub fn definir_gancho_de_consultas(&self, gancho: impl Fn(&Progresso) + Send + Sync + 'static) {
        *trava(&self.estado.gancho) = Some(Gancho(Arc::new(gancho)));
        self.estado.tem_gancho.store(true, Ordering::SeqCst);
    }

    /// Começa uma etapa: põe o nome, o total de passos (0 se não se sabe) e zera o avanço.
    pub fn etapa(&self, nome: &str, total: u64) {
        *trava(&self.estado.etapa) = nome.to_string();
        self.estado.total.store(total, Ordering::SeqCst);
        self.estado.feitos.store(0, Ordering::SeqCst);
    }

    /// Diz quantos passos da etapa atual já foram feitos.
    pub fn avancar(&self, feitos: u64) {
        self.estado.feitos.store(feitos, Ordering::SeqCst);
    }

    /// Põe (ou troca) o rótulo: o que está sendo lido. A etapa não o mexe, e [`Acompanhamento::etapa`]
    /// não o apaga; só este método o troca. Vazio para tirar.
    pub fn rotulo(&self, texto: &str) {
        *trava(&self.estado.rotulo) = texto.to_string();
    }

    /// Diz que a leitura atual é a parte de `inicio` a `fim` do total (ambos de 0 a 1): a fração
    /// da etapa passa a ser a fração dessa parte. Quem lê vários itens chama isto antes de cada um,
    /// e a barra geral anda sem voltar a zero. Sem trecho, a fração é a da etapa.
    pub fn trecho(&self, inicio: f64, fim: f64) {
        *trava(&self.estado.trecho) = Some((inicio.clamp(0.0, 1.0), fim.clamp(0.0, 1.0)));
    }

    /// O progresso atual (etapa, rótulo e fração).
    pub fn progresso(&self) -> Progresso {
        let total = self.estado.total.load(Ordering::SeqCst);
        let feitos = self.estado.feitos.load(Ordering::SeqCst).min(total);
        let local = (total > 0).then(|| feitos as f64 / total as f64);
        let trecho = *trava(&self.estado.trecho);
        let fracao = match (trecho, local) {
            (Some((inicio, fim)), Some(f)) => Some(inicio + f * (fim - inicio)),
            // Sem fração da etapa, a barra fica no começo do trecho (não volta a zero).
            (Some((inicio, _)), None) => Some(inicio),
            (None, f) => f,
        };
        Progresso {
            etapa: trava(&self.estado.etapa).clone(),
            rotulo: trava(&self.estado.rotulo).clone(),
            fracao,
        }
    }
}

/// Trava de um campo de texto; um campo envenenado por um panic de outra thread ainda se lê.
fn trava<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

#[cfg(test)]
mod testes {
    use super::*;

    fn exige_send_e_sync<T: Send + Sync>() {}

    #[test]
    fn acompanhamento_e_send_e_sync() {
        exige_send_e_sync::<Acompanhamento>();
        exige_send_e_sync::<Progresso>();
    }

    #[test]
    fn padrao_nao_cancela_e_nao_tem_progresso() {
        let acomp = Acompanhamento::default();
        assert!(!acomp.cancelado());
        assert_eq!(
            acomp.progresso(),
            Progresso {
                etapa: String::new(),
                rotulo: String::new(),
                fracao: None,
            }
        );
    }

    #[test]
    fn o_rotulo_sobrevive_a_troca_de_etapa() {
        let acomp = Acompanhamento::default();
        acomp.rotulo("Lendo modelo 2 de 5: cozinha.skp");
        acomp.etapa("Lendo o .skp", 0);
        acomp.etapa("Analisando peças", 4);
        let progresso = acomp.progresso();
        assert_eq!(progresso.rotulo, "Lendo modelo 2 de 5: cozinha.skp");
        assert_eq!(progresso.etapa, "Analisando peças");
        acomp.rotulo("");
        assert_eq!(acomp.progresso().rotulo, "");
    }

    #[test]
    fn o_trecho_poe_a_fracao_da_etapa_dentro_do_total() {
        let acomp = Acompanhamento::default();
        // Segundo de três modelos: a etapa vai de 0 a 1, mas a barra geral vai de 1/3 a 2/3.
        acomp.trecho(1.0 / 3.0, 2.0 / 3.0);
        acomp.etapa("Analisando peças", 4);
        assert!((acomp.progresso().fracao.unwrap() - 1.0 / 3.0).abs() < 1e-9);
        acomp.avancar(2);
        assert!((acomp.progresso().fracao.unwrap() - 0.5).abs() < 1e-9);
        // Sem fração da etapa (total 0), a barra fica no começo do trecho, e não volta a zero.
        acomp.etapa("Lendo o .skp", 0);
        assert!((acomp.progresso().fracao.unwrap() - 1.0 / 3.0).abs() < 1e-9);
    }

    #[test]
    fn sem_trecho_a_fracao_e_a_da_etapa() {
        let acomp = Acompanhamento::default();
        acomp.etapa("Lendo o .skp", 0);
        assert_eq!(acomp.progresso().fracao, None);
        acomp.etapa("x", 4);
        acomp.avancar(1);
        assert_eq!(acomp.progresso().fracao, Some(0.25));
    }

    #[test]
    fn clones_compartilham_cancelar_e_progresso() {
        let acomp = Acompanhamento::default();
        let outro = acomp.clone();
        acomp.etapa("Analisando peças", 4);
        outro.avancar(1);
        let progresso = outro.progresso();
        assert_eq!(progresso.etapa, "Analisando peças");
        assert_eq!(progresso.fracao, Some(0.25));
        acomp.cancelar();
        assert!(outro.cancelado());
    }

    #[test]
    fn com_sinal_usa_o_sinal_para_cancelar_e_divide_o_progresso() {
        let acomp = Acompanhamento::default();
        let sinal = Arc::new(AtomicBool::new(false));
        let da_thread = acomp.com_sinal(Arc::clone(&sinal));
        acomp.etapa("Analisando peças", 4);
        da_thread.avancar(3);
        assert_eq!(acomp.progresso().fracao, Some(0.75));
        assert!(!da_thread.cancelado());
        // Cancelar pelo sinal chega à thread; cancelar pelo original não é o sinal dela.
        sinal.store(true, Ordering::SeqCst);
        assert!(da_thread.cancelado());
        assert!(!acomp.cancelado());
        acomp.cancelar();
        assert!(acomp.cancelado());
    }

    #[test]
    fn derivado_cancela_pelo_sinal_local_ou_pelo_pai() {
        let pai = Acompanhamento::default();
        let local = Arc::new(AtomicBool::new(false));
        let filho = pai.derivado(Arc::clone(&local));
        assert!(!filho.cancelado());
        local.store(true, Ordering::SeqCst);
        assert!(filho.cancelado());
        assert!(!pai.cancelado());

        let local2 = Arc::new(AtomicBool::new(false));
        let filho2 = pai.derivado(local2);
        assert!(!filho2.cancelado());
        pai.cancelar();
        assert!(filho2.cancelado());
    }

    #[test]
    fn avanco_passa_do_total_nao_passa_de_um() {
        let acomp = Acompanhamento::default();
        acomp.etapa("x", 2);
        acomp.avancar(9);
        assert_eq!(acomp.progresso().fracao, Some(1.0));
        acomp.etapa("sem total", 0);
        assert_eq!(acomp.progresso().fracao, None);
    }
}
