//! Acompanhamento de uma leitura longa: sinal de cancelar e progresso legível de outra thread.
//!
//! Quem lê um modelo grande (a interface, que deixa a leitura numa thread de trabalho) passa um
//! [`Acompanhamento`] às funções `*_acompanhado`. A thread de leitura confere
//! [`Acompanhamento::cancelado`] nos laços grandes e anuncia a etapa e o avanço com
//! [`Acompanhamento::etapa`] e [`Acompanhamento::avancar`]. Quem está na interface lê com
//! [`Acompanhamento::progresso`] e, para parar, chama [`Acompanhamento::cancelar`].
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
}

/// Sinal de cancelar e progresso de uma leitura. Veja a doc do módulo.
#[derive(Debug, Clone, Default)]
pub struct Acompanhamento {
    cancelar: Arc<AtomicBool>,
    estado: Arc<Estado>,
}

/// O que se vê do progresso num instante.
#[derive(Debug, Clone, PartialEq)]
pub struct Progresso {
    /// Etapa atual, em texto curto e em português (vazio antes da primeira etapa).
    pub etapa: String,
    /// Fração de 0 a 1 da etapa, quando o total é conhecido; `None` se não é.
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
            estado: Arc::clone(&self.estado),
        }
    }

    /// Pede o cancelamento. A leitura para no próximo ponto de consulta.
    pub fn cancelar(&self) {
        self.cancelar.store(true, Ordering::SeqCst);
    }

    /// Se alguém pediu o cancelamento.
    pub fn cancelado(&self) -> bool {
        self.cancelar.load(Ordering::SeqCst)
    }

    /// Começa uma etapa: põe o nome, o total de passos (0 se não se sabe) e zera o avanço.
    pub fn etapa(&self, nome: &str, total: u64) {
        *self.etapa_guardada() = nome.to_string();
        self.estado.total.store(total, Ordering::SeqCst);
        self.estado.feitos.store(0, Ordering::SeqCst);
    }

    /// Diz quantos passos da etapa atual já foram feitos.
    pub fn avancar(&self, feitos: u64) {
        self.estado.feitos.store(feitos, Ordering::SeqCst);
    }

    /// O progresso atual (etapa e fração).
    pub fn progresso(&self) -> Progresso {
        let total = self.estado.total.load(Ordering::SeqCst);
        let feitos = self.estado.feitos.load(Ordering::SeqCst).min(total);
        Progresso {
            etapa: self.etapa_guardada().clone(),
            fracao: (total > 0).then(|| feitos as f64 / total as f64),
        }
    }

    fn etapa_guardada(&self) -> MutexGuard<'_, String> {
        self.estado.etapa.lock().unwrap_or_else(|p| p.into_inner())
    }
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
                fracao: None,
            }
        );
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
    fn avanco_passa_do_total_nao_passa_de_um() {
        let acomp = Acompanhamento::default();
        acomp.etapa("x", 2);
        acomp.avancar(9);
        assert_eq!(acomp.progresso().fracao, Some(1.0));
        acomp.etapa("sem total", 0);
        assert_eq!(acomp.progresso().fracao, None);
    }
}
