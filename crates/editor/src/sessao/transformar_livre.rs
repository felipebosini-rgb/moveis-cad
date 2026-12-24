//! Mover no modo de edição (2D, parte C): pega o que está escolhido (ou o que está sob o cursor), marca a partida e a
//! chegada, e move pela translação. A distância pode ser digitada, e cada movimento vira um passo de desfazer.
//! Só existe dentro do modo. Esqueleto do passo 3: o primeiro clique pega e marca a partida; o destino ainda não faz nada.

use std::collections::BTreeSet;
use std::sync::Arc;

use modelo_livre::transformar::Previa;
use modelo_livre::{AlvoRef, AlvosLivres, DVec3};
use vista3d::matematica::V3;

use super::Sessao;
use super::edicao_livre::Pecas;
use crate::escolha::{self, Escolha};
use crate::inferencia::Captura;
use crate::plano_de_desenho::ponto_do_desenho;

const MENSAGEM_SEM_ALVO: &str = "Clique em cima do que quer mover, ou escolha antes com Selecionar.";

/// O que o Mover guarda entre um clique e outro.
#[derive(Debug, Default)]
pub(crate) struct EstadoDeTransformar {
    /// Sem nada escolhido e antes do primeiro clique: o que o clique pegaria (o círculo vem inteiro).
    pub(crate) sob_o_cursor: BTreeSet<AlvoRef>,
    pub(crate) pegada: Option<Box<PegadaDeTransformar>>,
    /// A geometria em que o estado vale: malha nova larga tudo.
    pub(crate) alvos: Option<Arc<AlvosLivres>>,
}

#[derive(Debug)]
pub(crate) struct PegadaDeTransformar {
    pub(crate) alvos: Vec<AlvoRef>,
    /// Veio do cursor, e não da escolha: some ao gravar ou largar.
    pub(crate) temporaria: bool,
    pub(crate) partida: DVec3,    // metros, no objeto
    pub(crate) partida_mundo: V3, // mm, no mundo
    pub(crate) previa: Previa,    // calculada uma vez, no primeiro clique
}

/// O que o Mover pegaria sob o cursor sem escolha: a mesma conta do clique do Selecionar, com o círculo inteiro
/// (`arestas_do_mesmo_circulo`). Fora de alvo, vazio.
pub(crate) fn sob_o_cursor(pecas: &Pecas, pos: (f64, f64)) -> BTreeSet<AlvoRef> {
    match escolha::escolher_com_captura(&pecas.contexto(), pos).0 {
        Escolha::Alvo(alvo) => {
            super::desenho_livre::arestas_do_mesmo_circulo(&pecas.alvos, alvo)
                .into_iter()
                .collect()
        }
        Escolha::Outro(_) | Escolha::Nada => BTreeSet::new(),
    }
}

impl Sessao {
    /// O que o Mover pega no próximo clique e mostra destacado: a pegada temporária, ou o que está sob o cursor antes
    /// do primeiro clique. Com a escolha, vazio (a escolha já está destacada).
    pub fn pegos_para_mover(&self) -> BTreeSet<AlvoRef> {
        let Some(e) = self.edicao_livre.as_ref() else {
            return BTreeSet::new();
        };
        match e.transformar.pegada.as_deref() {
            Some(pegada) if pegada.temporaria => pegada.alvos.iter().copied().collect(),
            Some(_) => BTreeSet::new(),
            None if e.escolhidos.is_empty() => e.transformar.sob_o_cursor.clone(),
            None => BTreeSet::new(),
        }
    }

    /// Um clique com Mover: a captura é a do cursor.
    pub(crate) fn clicar_mover(&mut self, pos: (f64, f64)) {
        self.garantir_captura();
        let captura = self.edicao_livre.as_ref().and_then(|e| e.captura);
        self.clicar_mover_com(pos, captura);
    }

    /// O clique do Mover com a captura dada (a do cursor, ou a do aperto de um arrasto). Sem pegada, pega o escolhido
    /// ou o que está sob o cursor e marca a partida. Com pegada, o destino (ainda não feito).
    pub(crate) fn clicar_mover_com(&mut self, pos: (f64, f64), captura: Option<Captura>) {
        let Some(pecas) = self.pecas_da_edicao() else {
            return;
        };
        let Some(e) = self.edicao_livre.as_ref() else {
            return;
        };
        if e.transformar.pegada.is_some() {
            return;
        }
        let (alvos, temporaria): (Vec<AlvoRef>, bool) = if e.escolhidos.is_empty() {
            (sob_o_cursor(&pecas, pos).into_iter().collect(), true)
        } else {
            (e.escolhidos.iter().copied().collect(), false)
        };
        if alvos.is_empty() {
            self.mensagem = MENSAGEM_SEM_ALVO.to_owned();
            return;
        }
        // Sem captura, o clique não faz nada (como a Linha).
        let Some(captura) = captura else {
            return;
        };
        let Some(objeto) = self.editando_livre() else {
            return;
        };
        // O modelo pronto da malha (um Arc): nunca se abre o modelo por movimento.
        let Some(malha) = self.malhas_livres.get(&objeto) else {
            return;
        };
        let modelo = Arc::clone(&malha.modelo);
        let partida = ponto_do_desenho(None, &captura);
        let partida_mundo = captura.ponto;
        let previa = modelo_livre::transformar::previa(&modelo, &alvos);
        if let Some(e) = self.edicao_livre.as_mut() {
            e.transformar.pegada = Some(Box::new(PegadaDeTransformar {
                alvos,
                temporaria,
                partida,
                partida_mundo,
                previa,
            }));
            e.transformar.sob_o_cursor.clear();
            e.inferencia.ponto_inicial = Some(partida_mundo);
            e.caixa.limpar();
        }
        self.mensagem.clear();
        self.atualizar_previa_do_mover();
    }

    pub(crate) fn enter_mover(&mut self) {}

    pub(crate) fn atualizar_previa_do_mover(&mut self) {}
}
