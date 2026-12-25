//! Lê o traço da caneta: reta (divisória ou prateleira) ou contorno (móvel). Dá também o palpite
//! do tipo de móvel que um contorno parece. Sem tela e sem gravar.

use chapas::pontos_de_partida::{self, FerragensPartida, MateriaisPartida};
use modelo::{Id, Receita};

use crate::pecas::MSG_RISCO;
use crate::{LIMITE_MODULO_MM, Retangulo, TipoDeMovel};

/// Fração do caminho que as pontas precisam cobrir para o traço ser reto (80%).
const FRACAO_RETA: f64 = 0.8;

/// O que o risco da caneta quer dizer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Risco {
    /// Quase reto: divisória ou prateleira (`por_peca` decide qual).
    Reta,
    /// Dá a volta: o contorno de um móvel, pelo retângulo que o envolve.
    Contorno(Retangulo),
}

/// Lê o traço (pontos em mm na face, na ordem em que a caneta passou). Reta quando a distância
/// entre as pontas é pelo menos 80% do caminho; senão, contorno pelo retângulo que envolve o traço.
/// Traço que não serve (menos de dois pontos, número inválido ou grande demais, caminho zero) sai
/// com a frase `MSG_RISCO`.
pub fn ler_risco(traco: &[[f64; 2]]) -> Result<Risco, String> {
    if traco.len() < 2
        || !traco
            .iter()
            .flatten()
            .all(|v| v.is_finite() && v.abs() <= LIMITE_MODULO_MM)
    {
        return Err(MSG_RISCO.into());
    }
    let caminho: f64 = traco.windows(2).map(|par| distancia(par[0], par[1])).sum();
    if caminho <= 0.0 {
        return Err(MSG_RISCO.into());
    }
    let pontas = distancia(traco[0], traco[traco.len() - 1]);
    if pontas >= FRACAO_RETA * caminho {
        return Ok(Risco::Reta);
    }
    let (x0, x1) = minmax(traco.iter().map(|p| p[0]));
    let (z0, z1) = minmax(traco.iter().map(|p| p[1]));
    Ok(Risco::Contorno(Retangulo { x0, x1, z0, z1 }))
}

/// O tipo que o contorno parece, pela posição (base e topo) e pela altura de fábrica do balcão e da
/// torre. Só o valor inicial: a pessoa escolhe na tela. Nicho nunca sai daqui.
pub fn palpite(retangulo: &Retangulo) -> TipoDeMovel {
    let base = retangulo.z0.min(retangulo.z1);
    let topo = retangulo.z0.max(retangulo.z1);
    let (balcao, torre) = alturas_de_fabrica();
    if base < balcao / 2.0 {
        if topo > (balcao + torre) / 2.0 {
            TipoDeMovel::Torre
        } else {
            TipoDeMovel::Base
        }
    } else {
        TipoDeMovel::Aereo
    }
}

/// Altura de fábrica do balcão e da torre, em mm: a caixa do ponto de partida mais a base (pés ou
/// rodapé). Monta-se como `criar_movel` monta o rascunho: ids novos e ferragens de fábrica.
fn alturas_de_fabrica() -> (f64, f64) {
    let materiais = MateriaisPartida {
        caixa: Id::novo(),
        fundo: Id::novo(),
        frente: Id::novo(),
        fita_caixa: None,
        fita_frente: None,
    };
    let ferragens = FerragensPartida::default();
    let altura = |r: Receita| {
        let caixa = &r.trechos[0].caixa;
        (caixa.altura + caixa.base.altura_da_base()).mm()
    };
    (
        altura(pontos_de_partida::balcao(&materiais, &ferragens)),
        altura(pontos_de_partida::torre(&materiais, &ferragens)),
    )
}

/// Distância entre dois pontos do traço, em mm.
fn distancia(a: [f64; 2], b: [f64; 2]) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    (dx * dx + dy * dy).sqrt()
}

/// Mínimo e máximo de uma sequência de valores.
fn minmax(valores: impl Iterator<Item = f64>) -> (f64, f64) {
    valores.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| {
        (a.min(v), b.max(v))
    })
}
