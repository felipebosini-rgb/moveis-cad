//! Chapas do mesmo móvel que se atravessam (CH016).
//!
//! # Leituras escolhidas
//!
//! - Cada chapa vira uma caixa alinhada aos eixos no espaço do móvel **por parte retangular**
//!   (a chapa menos os recortes retangulares, ver `Chapa::partes_retangulares`). Assim a
//!   prateleira de canto em L, com o recorte do vão do canto, não acusa a porta nem o reforço
//!   de S, que ficam no recorte. Isso é exato para rotações de 90°; **chapa girada em outro
//!   ângulo fica de fora** (a caixa envolvente acusaria à toa).
//! - Duas chapas se atravessam se alguma caixa de uma atravessa alguma caixa da outra.
//!   Sobreposição de **0,05 mm nos três eixos** ou menos (encostar, ou sobrepor até 0,05 mm)
//!   não é achado.
//! - **Fundo no rasgo é esperado.** Entre uma chapa de papel `Fundo` ou `FundoGaveta` e uma
//!   chapa que tem rasgo da receita, a sobreposição não é achado quando a caixa comum às duas
//!   cabe (com 0,05 mm de tolerância) no sólido de um rasgo dessa chapa de origem `Receita`
//!   ou `Manual` (o rasgo feito à mão no móvel livre ou por ajuste `UsinagemExtra`), no espaço
//!   do móvel: é o fundo entrando no rasgo. O rasgo de ferragem não conta. Se o fundo entra mais fundo que o rasgo,
//!   ou fora dele (um fundo deslocado para onde a lateral não tem rasgo), é achado.
//! - Só compara chapas do mesmo móvel e com medidas válidas.

use modelo::{Chapa, Id, OrigemUsinagem, Papel, RefObjeto, Usinagem};

use super::achado::Codigo;
use super::espaco::{CaixaNoMovel, TOLERANCIA_MM, caixas_da_chapa, um_de_mm};
use super::saida::{Ocorrencias, Saida};
use super::sobreposicao::caixa_local;
use super::texto::{mm_um, rotulo};
use super::vista::{Conferencia, Vista, chapa_com_medidas_validas};

struct Peca<'a> {
    id: Id<Chapa>,
    chapa: &'a Chapa,
    /// Uma caixa por parte retangular da chapa (todas alinhadas, ou a chapa não entra).
    caixas: Vec<CaixaNoMovel>,
    /// Os rasgos da receita ou manuais da chapa, como caixas no espaço do móvel (mm).
    rasgos: Vec<([f64; 3], [f64; 3])>,
}

/// O sólido de um rasgo da receita ou manual no espaço do móvel, em milímetros.
fn rasgo_no_movel(chapa: &Chapa, u: &Usinagem) -> Option<([f64; 3], [f64; 3])> {
    if !matches!(u.origem(), OrigemUsinagem::Receita | OrigemUsinagem::Manual)
        || !matches!(u, Usinagem::Rasgo { .. })
    {
        return None;
    }
    let (min, max) = caixa_local(u, chapa.dimensoes())?;
    let mut a = [f64::INFINITY; 3];
    let mut b = [f64::NEG_INFINITY; 3];
    for canto in 0..8_u8 {
        let local = [0, 1, 2].map(|i| {
            let v = if canto & (1 << i) == 0 {
                min[i]
            } else {
                max[i]
            };
            v as f64 / 1000.0
        });
        let p = chapa.posicao.aplicar(local);
        for i in 0..3 {
            if !p[i].is_finite() {
                return None;
            }
            a[i] = a[i].min(p[i]);
            b[i] = b[i].max(p[i]);
        }
    }
    Some((a, b))
}

pub(super) fn conferir(_conf: &Conferencia<'_>, vista: &Vista<'_>, saida: &mut Saida<'_>) {
    let pecas: Vec<Peca<'_>> = vista
        .chapas
        .iter()
        .filter(|(_, c)| chapa_com_medidas_validas(c))
        .filter_map(|&(id, chapa)| {
            let caixas = caixas_da_chapa(chapa)?;
            if !caixas.iter().all(|c| c.alinhada) {
                return None;
            }
            let rasgos = chapa
                .usinagens
                .iter()
                .filter_map(|u| rasgo_no_movel(chapa, u))
                .collect();
            Some(Peca {
                id,
                chapa,
                caixas,
                rasgos,
            })
        })
        .collect();

    let mut ocorrencias = Ocorrencias::default();
    for (i, a) in pecas.iter().enumerate() {
        for b in pecas.iter().skip(i + 1) {
            // A menor penetração entre as caixas que se atravessam (fora a regra do fundo no
            // rasgo, que vale para o par de caixas).
            let mut menor: Option<f64> = None;
            for ca in &a.caixas {
                for cb in &b.caixas {
                    let Some((min, max, extensao)) = sobreposicao(ca, cb) else {
                        continue;
                    };
                    let comum = (min, max);
                    if fundo_no_rasgo(a, b, &comum) || fundo_no_rasgo(b, a, &comum) {
                        continue;
                    }
                    let penetracao = extensao.iter().copied().fold(f64::INFINITY, f64::min);
                    menor = Some(menor.map_or(penetracao, |m| m.min(penetracao)));
                }
            }
            let Some(menor) = menor else {
                continue;
            };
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

/// A sobreposição de duas caixas nos três eixos, se passa da tolerância em todos: a caixa
/// comum (mínimo e máximo) e a extensão dela em cada eixo.
fn sobreposicao(a: &CaixaNoMovel, b: &CaixaNoMovel) -> Option<([f64; 3], [f64; 3], [f64; 3])> {
    let mut min = [0.0; 3];
    let mut max = [0.0; 3];
    let mut s = [0.0; 3];
    for i in 0..3 {
        let (a0, a1) = (*a.min.get(i)?, *a.max.get(i)?);
        let (b0, b1) = (*b.min.get(i)?, *b.max.get(i)?);
        min[i] = a0.max(b0);
        max[i] = a1.min(b1);
        s[i] = max[i] - min[i];
        if !s[i].is_finite() || s[i] <= TOLERANCIA_MM {
            return None;
        }
    }
    Some((min, max, s))
}

/// Se `fundo` é um fundo e a caixa comum com `rasgada` cabe num rasgo (da receita ou manual)
/// dela.
fn fundo_no_rasgo(fundo: &Peca<'_>, rasgada: &Peca<'_>, comum: &([f64; 3], [f64; 3])) -> bool {
    matches!(fundo.chapa.papel, Papel::Fundo | Papel::FundoGaveta)
        && rasgada.rasgos.iter().any(|(r0, r1)| {
            (0..3)
                .all(|i| comum.0[i] >= r0[i] - TOLERANCIA_MM && comum.1[i] <= r1[i] + TOLERANCIA_MM)
        })
}
