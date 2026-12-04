//! Chapas do mesmo móvel que se atravessam (CH016).
//!
//! # Leituras escolhidas
//!
//! - Cada chapa vira a caixa envolvente alinhada aos eixos no espaço do móvel. Isso é exato
//!   para rotações de 90°; **chapa girada em outro ângulo fica de fora** (a caixa envolvente
//!   acusaria à toa).
//! - Duas chapas se atravessam se a sobreposição passa de **0,05 mm nos três eixos**. Encostar
//!   (sobreposição zero) ou sobrepor até 0,05 mm não é achado.
//! - **Fundo no rasgo é esperado.** Entre uma chapa de papel `Fundo` ou `FundoGaveta` e uma
//!   chapa que tem rasgo, a sobreposição no eixo da espessura da chapa rasgada que não passa
//!   da maior profundidade de rasgo dela (mais 0,05 mm) é o fundo entrando no rasgo, e não é
//!   achado. Se o fundo entra mais fundo que o rasgo, é achado.
//! - Só compara chapas do mesmo móvel e com medidas válidas.

use modelo::{Chapa, Id, Papel, RefObjeto, Usinagem};

use super::achado::Codigo;
use super::espaco::{
    CaixaNoMovel, TOLERANCIA_MM, caixa_da_chapa, direcao_no_movel, eixo_dominante, um_de_mm,
};
use super::saida::{Ocorrencias, Saida};
use super::texto::{mm_um, rotulo};
use super::vista::{Conferencia, Vista, chapa_com_medidas_validas};

struct Peca<'a> {
    id: Id<Chapa>,
    chapa: &'a Chapa,
    caixa: CaixaNoMovel,
    /// Maior profundidade de rasgo da chapa, em milímetros (zero sem rasgo).
    rasgo_mm: f64,
    /// Eixo do móvel ao longo do qual corre a espessura da chapa.
    eixo_da_espessura: usize,
}

pub(super) fn conferir(_conf: &Conferencia<'_>, vista: &Vista<'_>, saida: &mut Saida<'_>) {
    let pecas: Vec<Peca<'_>> = vista
        .chapas
        .iter()
        .filter(|(_, c)| chapa_com_medidas_validas(c))
        .filter_map(|&(id, chapa)| {
            let caixa = caixa_da_chapa(chapa)?;
            if !caixa.alinhada {
                return None;
            }
            let rasgo_mm = chapa
                .usinagens
                .iter()
                .filter_map(|u| match u {
                    Usinagem::Rasgo { profundidade, .. } => Some(profundidade.mm()),
                    _ => None,
                })
                .fold(0.0, f64::max);
            Some(Peca {
                id,
                chapa,
                caixa,
                rasgo_mm,
                eixo_da_espessura: eixo_dominante(direcao_no_movel(chapa, [0.0, 0.0, 1.0])),
            })
        })
        .collect();

    let mut ocorrencias = Ocorrencias::default();
    for (i, a) in pecas.iter().enumerate() {
        for b in pecas.iter().skip(i + 1) {
            let Some(sobreposicao) = sobreposicao(a, b) else {
                continue;
            };
            if fundo_no_rasgo(a, b, &sobreposicao) || fundo_no_rasgo(b, a, &sobreposicao) {
                continue;
            }
            let menor = sobreposicao.iter().copied().fold(f64::INFINITY, f64::min);
            ocorrencias.adicionar(
                vec![RefObjeto::Chapa(a.id), RefObjeto::Chapa(b.id)],
                format!(
                    "{} e {} se atravessam (penetração mínima de {})",
                    rotulo(a.chapa),
                    rotulo(b.chapa),
                    mm_um(um_de_mm(menor)),
                ),
            );
        }
    }
    ocorrencias.emitir(
        saida,
        Codigo::ChapasSeAtravessam,
        vista.id,
        "Afaste ou reduza uma das chapas, ou aceite o aviso.",
    );
}

/// A sobreposição nos três eixos, se passa da tolerância em todos.
fn sobreposicao(a: &Peca<'_>, b: &Peca<'_>) -> Option<[f64; 3]> {
    let mut s = [0.0; 3];
    for (i, valor) in s.iter_mut().enumerate() {
        let (a0, a1) = (*a.caixa.min.get(i)?, *a.caixa.max.get(i)?);
        let (b0, b1) = (*b.caixa.min.get(i)?, *b.caixa.max.get(i)?);
        *valor = a1.min(b1) - a0.max(b0);
        if !valor.is_finite() || *valor <= TOLERANCIA_MM {
            return None;
        }
    }
    Some(s)
}

/// Se `fundo` é um fundo e a sobreposição com `rasgada` é ele entrando no rasgo dela.
fn fundo_no_rasgo(fundo: &Peca<'_>, rasgada: &Peca<'_>, sobreposicao: &[f64; 3]) -> bool {
    matches!(fundo.chapa.papel, Papel::Fundo | Papel::FundoGaveta)
        && rasgada.rasgo_mm > 0.0
        && sobreposicao
            .get(rasgada.eixo_da_espessura)
            .is_some_and(|p| *p <= rasgada.rasgo_mm + TOLERANCIA_MM)
}
