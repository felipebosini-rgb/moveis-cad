//! Girar no modo de edição (2D, parte E), em três cliques: o centro, a direção de onde o giro começa e a direção final
//! (ou o ângulo digitado). O que é pego, a prévia, a gravação, a cópia e o Esc são os do Mover (`transformar_livre.rs`).
//! Só dentro do modo.

use super::Sessao;
use super::desenho_livre::{PlanoDoClique, direcao_para_o_observador, plano_do_clique};
use super::edicao_livre::Pecas;
use super::transformar_livre::{com_o_ctrl, linha_no_mundo};
use crate::inferencia::{Captura, TipoCaptura};
use crate::plano_de_desenho::normal_do_plano;

/// O plano do giro no primeiro clique, sem a trava. Numa ponta, numa aresta ou na origem há mais de uma face, e a que
/// está sob o cursor é acaso do arredondamento: vale a regra da vista (o plano XY do objeto, ou o vertical mais de frente
/// se a vista é de lado). No meio de uma face, vale a face, como no Círculo.
pub(crate) fn plano_do_giro(pecas: &Pecas, pos: (f64, f64), captura: &Captura) -> PlanoDoClique {
    let plano = plano_do_clique(pecas, pos, captura);
    if !matches!(
        captura.tipo,
        TipoCaptura::Ponta | TipoCaptura::Origem | TipoCaptura::Meio | TipoCaptura::Aresta
    ) {
        return plano;
    }
    let vista = direcao_para_o_observador(&pecas.camera, &pecas.transformacao, plano.origem);
    PlanoDoClique {
        normal: normal_do_plano(None, None, vista),
        da_face: false,
        ..plano
    }
}

impl Sessao {
    /// Um clique com Girar: a captura é a do cursor.
    pub(crate) fn clicar_girar(&mut self, pos: (f64, f64)) {
        self.garantir_captura();
        let captura = self.edicao_livre.as_ref().and_then(|e| e.captura);
        self.clicar_girar_com(pos, captura);
    }

    /// O clique do Girar com a captura dada: por ora, só o primeiro (o centro, que pega o que está escolhido).
    pub(crate) fn clicar_girar_com(&mut self, pos: (f64, f64), captura: Option<Captura>) {
        if !self.mover_tem_pegada() && self.pegar_o_alvo(pos, captura) {
            self.atualizar_previa_do_girar();
        }
    }

    /// O Enter do Girar: sem o centro marcado, pede o clique antes.
    pub(crate) fn enter_girar(&mut self) {
        self.garantir_captura();
        if !self.mover_tem_pegada() {
            self.mensagem = "Clique no centro do giro antes de digitar o ângulo.".to_owned();
        }
    }

    /// A prévia do Girar: depois do centro, a linha do centro até o cursor.
    pub(crate) fn atualizar_previa_do_girar(&mut self) {
        let Some(pecas) = self.pecas_da_edicao() else {
            return;
        };
        let Some(e) = self.edicao_livre.as_ref() else {
            return;
        };
        let linhas = match e.transformar.pegada.as_deref() {
            Some(p) if p.segundo.is_none() => e
                .captura
                .as_ref()
                .map(|c| linha_no_mundo(&pecas.transformacao, p.partida, c.ponto_objeto))
                .into_iter()
                .collect(),
            _ => Vec::new(),
        };
        if let Some(e) = self.edicao_livre.as_mut() {
            e.desenho.previa = linhas;
            e.desenho.medidas = None;
        }
    }

    /// O rodapé do Girar.
    pub(crate) fn texto_do_passo_do_girar(&self) -> String {
        let Some(e) = self.edicao_livre.as_ref() else {
            return String::new();
        };
        let copia = e.transformar.copia;
        let texto = match e.transformar.pegada.as_deref() {
            None if e.escolhidos.is_empty() && copia => {
                "Copiar: clique no que quer copiar. O ponto do clique é o centro do giro. Esc sai."
                    .to_owned()
            }
            None if e.escolhidos.is_empty() => {
                "Clique no que quer girar: o ponto do clique é o centro. Esc sai.".to_owned()
            }
            None if copia => "Copiar: clique no centro do giro. Esc sai.".to_owned(),
            None => "Clique no centro do giro. Esc sai.".to_owned(),
            Some(p) if p.segundo.is_none() => {
                "Clique na direção de onde o giro começa. Setas escolhem o eixo. Esc cancela."
                    .to_owned()
            }
            Some(_) => self.medidas_e_proximo(
                e.desenho.medidas.as_deref(),
                "Clique na direção final, ou digite o ângulo e tecle Enter. Esc cancela.",
            ),
        };
        com_o_ctrl(&texto, copia, "girar")
    }
}
