//! Prateleira com vão livre acima do limite do material (CH011) e suporte de prateleira fora
//! da prateleira (CH025).
//!
//! # Leituras escolhidas
//!
//! - **Vão livre** = comprimento da prateleira no eixo X do **trecho** dela (a largura do
//!   trecho), isto é, o vão entre as laterais ou divisórias que a seguram. Esse eixo, no espaço
//!   do móvel, é o X do trecho levado pela transformação dele (`Receita::transformacao_do_trecho`):
//!   o X do móvel para um trecho sem rotação (móvel de um trecho, o trecho que passa) e para
//!   chapa sem chave (manual). Vale a caixa envolvente da chapa no espaço do móvel, então não
//!   importa como a chapa está girada.
//! - **Limite** = `Limites::vao_maximo_para(espessura)`: o da maior espessura listada que não
//!   passa da espessura da prateleira. Espessura menor que todas as listadas: sem limite,
//!   não avalia.
//! - Papéis avaliados: `PrateleiraFixa` e `PrateleiraRegulavel`. Vão igual ao limite não é
//!   aviso.
//! - **CH025 (erro)**: cada ferragem de regra de suporte de prateleira une uma lateral (ou
//!   divisória) e uma prateleira; o centro de cada furo dela na lateral precisa cair dentro da
//!   projeção da prateleira na profundidade (o eixo da lateral que não é a altura nem a
//!   espessura). Um pino à frente ou atrás da prateleira não a apoia: a prateleira tomba.
//!   Erro, e não aviso, porque a peça montada não fica de pé e a correção é simples (mover o
//!   suporte). Só chapas do mesmo móvel a 90°.

use modelo::{Chapa, OrigemUsinagem, Papel, RefObjeto, RegraFuracao, Usinagem};

use crate::geometria::{ChapaNoEspaco, Eixo};

use super::achado::Codigo;
use super::espaco::{caixa_da_chapa, eixo_dominante, um_de_mm};
use super::saida::{Ocorrencias, Saida};
use super::texto::{mm, mm_um, rotulo};
use super::vista::{Conferencia, Vista, chapa_com_medidas_validas};

pub(super) fn conferir(conf: &Conferencia<'_>, vista: &Vista<'_>, saida: &mut Saida<'_>) {
    vao_grande(vista, saida);
    suportes(conf, vista, saida);
}

fn suportes(conf: &Conferencia<'_>, vista: &Vista<'_>, saida: &mut Saida<'_>) {
    let mut ocorrencias = Ocorrencias::default();
    for &(id, ferragem) in &vista.ferragens {
        if !conf
            .item(ferragem)
            .is_some_and(|it| matches!(it.regra, RegraFuracao::SuportePrateleira(_)))
        {
            continue;
        }
        let chapas: Vec<_> = ferragem
            .chapas
            .iter()
            .filter_map(|c| conf.projeto.chapas().obter(*c).map(|ch| (*c, ch)))
            .collect();
        let e_prateleira =
            |p: &Papel| matches!(p, Papel::PrateleiraFixa | Papel::PrateleiraRegulavel);
        let (Some((lid, lateral)), Some((pid, prateleira))) = (
            chapas.iter().find(|(_, c)| !e_prateleira(&c.papel)),
            chapas.iter().find(|(_, c)| e_prateleira(&c.papel)),
        ) else {
            continue;
        };
        if lateral.movel != prateleira.movel {
            continue;
        }
        let (Ok(gl), Ok(gp)) = (
            ChapaNoEspaco::de_chapa(lateral),
            ChapaNoEspaco::de_chapa(prateleira),
        ) else {
            continue;
        };
        let Some(u) = Eixo::terceiro(gl.normal_principal().eixo, Eixo::Z) else {
            continue;
        };
        let (frente, tras) = gp.caixa().faixa(u);
        let fora = lateral.usinagens.iter().find_map(|us| match us {
            Usinagem::Furo { face, x, y, .. } if us.origem() == OrigemUsinagem::Ferragem(id) => {
                let c = gl.ponto_da_face(*face, *x, *y)[u.indice()];
                (c < frente || c > tras).then_some(c)
            }
            _ => None,
        });
        if let Some(c) = fora {
            ocorrencias.adicionar(
                vec![
                    RefObjeto::Ferragem(id),
                    RefObjeto::Chapa(*lid),
                    RefObjeto::Chapa(*pid),
                ],
                format!(
                    "O suporte de «{}» fica em {} na profundidade, fora de «{}», que vai de {} a {}",
                    rotulo(lateral),
                    mm(c),
                    rotulo(prateleira),
                    mm(frente),
                    mm(tras)
                ),
            );
        }
    }
    ocorrencias.emitir(
        saida,
        Codigo::SuporteForaDaPrateleira,
        vista.id,
        "Mova o suporte para baixo da prateleira (ou recalcule o móvel); o pino fora dela não a \
         apoia.",
    );
}

fn vao_grande(vista: &Vista<'_>, saida: &mut Saida<'_>) {
    let mut ocorrencias = Ocorrencias::default();
    for &(id, chapa) in &vista.chapas {
        if !matches!(
            chapa.papel,
            Papel::PrateleiraFixa | Papel::PrateleiraRegulavel
        ) || !chapa_com_medidas_validas(chapa)
        {
            continue;
        }
        let Some(limite) = vista.padrao.limites.vao_maximo_para(chapa.espessura) else {
            continue;
        };
        let Some(caixa) = caixa_da_chapa(chapa) else {
            continue;
        };
        let vao = um_de_mm(caixa.extensao(eixo_do_vao(vista, chapa)));
        if vao > i64::from(limite.um()) {
            ocorrencias.adicionar(
                vec![RefObjeto::Chapa(id)],
                format!(
                    "{}: vão livre de {} em chapa de {}, e o limite é {}",
                    rotulo(chapa),
                    mm_um(vao),
                    mm(chapa.espessura),
                    mm(limite)
                ),
            );
        }
    }
    ocorrencias.emitir(
        saida,
        Codigo::PrateleiraComVaoGrande,
        vista.id,
        "Reduza o vão com uma divisória, use chapa mais grossa ou aceite o aviso.",
    );
}

/// O eixo do móvel (0 = X, 1 = Y, 2 = Z) em que fica o vão da prateleira: o X do trecho dela,
/// levado ao móvel. Sem receita ou sem chave, o X do móvel.
fn eixo_do_vao(vista: &Vista<'_>, chapa: &Chapa) -> usize {
    match (vista.receita, chapa.chave()) {
        (Some(receita), Some(k)) => eixo_dominante(
            receita
                .transformacao_do_trecho(usize::from(k.trecho))
                .aplicar_vetor([1.0, 0.0, 0.0]),
        ),
        _ => 0,
    }
}
