//! O realce da borda da chapa livre (E2): a face de uma borda (C1, C2, L1 ou L2) das chapas selecionadas acende na 3D,
//! no azul do realce da conversão. Some ao mudar a seleção, o projeto ou o contexto. A conta sai da chapa e da posição
//! do móvel na obra (com a cota do piso do ambiente), e o realce não muda a malha da cena.

use modelo::{Borda, Chapa, Id, Medida, Movel};
use vista3d::Destaque3d;
use vista3d::matematica::V3;

use super::Sessao;
use super::edicao_livre::AZUL_DO_REALCE;

/// O que está realçado: a borda, e a seleção e a versão do projeto de quando foi posta.
pub(super) struct RealceDaBorda {
    borda: Borda,
    movel: Id<Movel>,
    chapas: Vec<Id<Chapa>>,
    versao: u64,
}

/// A face sai este tanto para fora da chapa, em mm: o realce vence a profundidade da face em vez de brigar com ela.
const AFASTAMENTO_MM: f64 = 0.5;

impl Sessao {
    /// Acende a face da `borda` nas chapas livres selecionadas (`None` tira o realce). Não muda o projeto nem o
    /// histórico. Sem chapa livre na seleção, nada acende.
    pub fn realcar_borda_da_chapa(&mut self, borda: Option<Borda>) {
        self.realce_da_borda = borda.and_then(|borda| {
            let (movel, chapas) = self.chapas_livres_selecionadas()?;
            Some(RealceDaBorda {
                borda,
                movel,
                chapas,
                versao: self.versao_do_projeto,
            })
        });
    }

    /// Os destaques da borda realçada, ou `None` se não há realce válido. Realce de outra seleção, de outro projeto
    /// ou de outro contexto é tirado aqui.
    pub(super) fn destaques_da_borda(&mut self) -> Option<Vec<Destaque3d>> {
        let realce = self.realce_da_borda.take()?;
        let vale = self.versao_do_projeto == realce.versao
            && self
                .chapas_livres_selecionadas()
                .is_some_and(|(movel, chapas)| movel == realce.movel && chapas == realce.chapas);
        if !vale {
            return None;
        }
        let lista = self.triangulos_da_borda(&realce);
        self.realce_da_borda = Some(realce);
        Some(lista)
    }

    /// Dois triângulos por chapa: a face da borda, na posição da obra. Ponto local da face, empurrado para fora
    /// da chapa, depois a posição da chapa no móvel e a do móvel na obra.
    fn triangulos_da_borda(&self, realce: &RealceDaBorda) -> Vec<Destaque3d> {
        let Some(movel) = self.projeto.obter(realce.movel) else {
            return Vec::new();
        };
        let obra = self.projeto.posicao_do_movel_na_obra(movel);
        let face = realce.borda.face();
        let fora = normal_para_fora(realce.borda);
        let mut out = Vec::new();
        for id in &realce.chapas {
            let Some(chapa) = self.projeto.obter(*id) else {
                continue;
            };
            let (tamanho_x, tamanho_y) = chapa.tamanho_face(face);
            let no_mundo = obra.compor(&chapa.posicao);
            let canto = |x: Medida, y: Medida| -> V3 {
                let [px, py, pz] = chapa.ponto_local(face, x, y, Medida::ZERO).em_mm();
                no_mundo.aplicar([
                    px + fora[0] * AFASTAMENTO_MM,
                    py + fora[1] * AFASTAMENTO_MM,
                    pz + fora[2] * AFASTAMENTO_MM,
                ])
            };
            let q = [
                canto(Medida::ZERO, Medida::ZERO),
                canto(tamanho_x, Medida::ZERO),
                canto(tamanho_x, tamanho_y),
                canto(Medida::ZERO, tamanho_y),
            ];
            for [a, b, c] in [[q[0], q[1], q[2]], [q[0], q[2], q[3]]] {
                out.push(Destaque3d {
                    a,
                    b,
                    c,
                    cor: AZUL_DO_REALCE,
                });
            }
        }
        out
    }
}

/// A normal da borda para fora da chapa, no sistema local: C1 em `y = 0`, C2 em `y = largura`, L1 em `x = 0`,
/// L2 em `x = comprimento` (ver a convenção de `modelo::usinagem`).
fn normal_para_fora(borda: Borda) -> [f64; 3] {
    match borda {
        Borda::C1 => [0.0, -1.0, 0.0],
        Borda::C2 => [0.0, 1.0, 0.0],
        Borda::L1 => [-1.0, 0.0, 0.0],
        Borda::L2 => [1.0, 0.0, 0.0],
    }
}
