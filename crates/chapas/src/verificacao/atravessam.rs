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
//!   chapa que tem rasgo da receita, a sobreposição não é achado quando a caixa comum às duas
//!   cabe (com 0,05 mm de tolerância) no sólido de um rasgo dessa chapa de origem `Receita`
//!   ou `Manual` (o rasgo feito à mão no móvel livre ou por ajuste `UsinagemExtra`), no espaço
//!   do móvel: é o fundo entrando no rasgo. O rasgo de ferragem não conta. Se o fundo entra mais fundo que o rasgo,
//!   ou fora dele (um fundo deslocado para onde a lateral não tem rasgo), é achado.
//! - Só compara chapas do mesmo móvel e com medidas válidas.

use modelo::{Chapa, Id, OrigemUsinagem, Papel, RefObjeto, Usinagem};

use super::achado::Codigo;
use super::espaco::{CaixaNoMovel, TOLERANCIA_MM, caixa_da_chapa, um_de_mm};
use super::saida::{Ocorrencias, Saida};
use super::sobreposicao::caixa_local;
use super::texto::{mm_um, rotulo};
use super::vista::{Conferencia, Vista, chapa_com_medidas_validas};

struct Peca<'a> {
    id: Id<Chapa>,
    chapa: &'a Chapa,
    caixa: CaixaNoMovel,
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
            let caixa = caixa_da_chapa(chapa)?;
            if !caixa.alinhada {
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
                caixa,
                rasgos,
            })
        })
        .collect();

    let mut ocorrencias = Ocorrencias::default();
    for (i, a) in pecas.iter().enumerate() {
        for b in pecas.iter().skip(i + 1) {
            let Some((min, max, extensao)) = sobreposicao(a, b) else {
                continue;
            };
            let comum = (min, max);
            if fundo_no_rasgo(a, b, &comum) || fundo_no_rasgo(b, a, &comum) {
                continue;
            }
            let menor = extensao.iter().copied().fold(f64::INFINITY, f64::min);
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

/// A sobreposição nos três eixos, se passa da tolerância em todos: a caixa comum (mínimo e
/// máximo) e a extensão dela em cada eixo.
fn sobreposicao(a: &Peca<'_>, b: &Peca<'_>) -> Option<([f64; 3], [f64; 3], [f64; 3])> {
    let mut min = [0.0; 3];
    let mut max = [0.0; 3];
    let mut s = [0.0; 3];
    for i in 0..3 {
        let (a0, a1) = (*a.caixa.min.get(i)?, *a.caixa.max.get(i)?);
        let (b0, b1) = (*b.caixa.min.get(i)?, *b.caixa.max.get(i)?);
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
