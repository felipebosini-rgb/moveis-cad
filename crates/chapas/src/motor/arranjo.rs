//! Quantas ferragens vão numa junção da caixa, e onde, conforme o comprimento dela.
//!
//! # Regra (proposta do programador)
//!
//! A especificação dá a regra da junção comprida: minifix pela tabela da regra (2 até 400 mm,
//! 3 acima), o primeiro e o último a `distancia_extremas` (50 mm) das pontas, e uma cavilha ao
//! lado de cada minifix, a `distancia_do_minifix` (32 mm) dele, do lado do meio. Ela não diz o
//! que fazer quando a junção é curta (a travessa de 80 mm, o encontro da divisória com a
//! travessa traseira). Aqui a junção escolhe o primeiro arranjo que cabe:
//!
//! 1. **Arranjo da regra**, como acima, se a junção passa de duas vezes `distancia_extremas`
//!    e todas as ferragens (minifix e cavilhas) ficam a pelo menos `distancia_do_minifix`
//!    umas das outras e dentro das margens;
//! 2. **Um par centralizado**: um minifix e uma cavilha a `distancia_do_minifix` dele, o par
//!    centrado na junção e empurrado para dentro das margens, se a junção comporta as duas
//!    margens mais a distância entre eles;
//! 3. **Só um minifix no meio**, se ele cabe nas margens;
//! 4. **Nada**: a junção é curta demais e o motor relata a pendência
//!    [`JuncaoCurta`](crate::CodigoPendencia::JuncaoCurta).
//!
//! Um arranjo que cabe pelas medidas pode ainda esbarrar em outra usinagem (o rasgo do
//! fundo corta a travessa traseira de 80 mm a 18 mm da traseira, e a cavilha do par cairia
//! nele). Por isso o motor tenta os arranjos que cabem, na ordem acima, e fica com o primeiro
//! em que todas as ferragens acham lugar (com o desvio de colisão); se nenhum acha, fica com
//! o primeiro e relata a colisão sem solução.
//!
//! A **margem** de uma ferragem é a distância mínima do centro dela à ponta da junção: a
//! distância mínima de furo à borda do padrão construtivo (8 mm, a mesma do aviso `CH010`)
//! mais o raio do maior furo da ferragem ao longo da junção (o tambor Ø15 do minifix, Ø8 da
//! cavilha). Com os valores de fábrica: 15,5 mm para o minifix e 12 mm para a cavilha, então
//! o par cabe a partir de 59,5 mm e o minifix sozinho a partir de 31 mm.
//!
//! Na junção só de cavilha ou só de parafuso, o mesmo, com a cavilha (ou o parafuso) no lugar
//! do minifix e a regra do minifix do padrão dando a quantidade e as extremas: 1. a regra; 2.
//! duas ferragens a `distancia_do_minifix` (32 mm) uma da outra, centradas; 3. uma no meio;
//! 4. nada.
//!
//! O desvio de colisão continua valendo, mas só nas posições que respeitam as margens.

use modelo::{Medida, RegraFuracao};

use crate::medidas::{arredondar, distribuir, metade};

/// A margem (distância mínima do centro à ponta da junção) de uma ferragem com o maior furo
/// de diâmetro `diametro`.
pub(crate) fn margem(distancia_minima: Medida, diametro: Medida) -> Medida {
    distancia_minima + metade(diametro)
}

/// O maior diâmetro de furo que a ferragem faz ao longo da junção.
pub(crate) fn maior_diametro(regra: &RegraFuracao) -> Medida {
    match regra {
        RegraFuracao::Minifix(r) => r.diametro_tambor.max(r.diametro_haste).max(r.diametro_pino),
        RegraFuracao::Cavilha(r) => r.diametro,
        RegraFuracao::ParafusoMontagem(r) => r.diametro_passante.max(r.diametro_guia),
        _ => Medida::ZERO,
    }
}

/// Se a posição respeita a margem nas duas pontas de uma junção de `comprimento`.
pub(crate) fn dentro_das_margens(p: Medida, comprimento: Medida, margem: Medida) -> bool {
    p >= margem && p <= comprimento - margem
}

/// Um minifix e, se houver, o sentido (+1 ou −1, ao longo da junção) em que fica a cavilha
/// dele.
pub(crate) type MinifixComCavilha = (Medida, Option<i32>);

/// Os arranjos de minifix e cavilha que cabem, na ordem de preferência (ver o
/// [módulo](self)). `quantidade` é a da tabela da regra do minifix para o comprimento;
/// `distancia` é a da cavilha ao minifix. Sem a cavilha no padrão, `margem_cavilha` é `None`
/// e só os minifix contam. Vazio: a junção é curta demais.
pub(crate) fn minifix_cavilha(
    comprimento: Medida,
    quantidade: u8,
    extremas: Medida,
    distancia: Medida,
    margem_minifix: Medida,
    margem_cavilha: Option<Medida>,
) -> Vec<Vec<MinifixComCavilha>> {
    let mut opcoes = Vec::new();
    if quantidade == 0 || comprimento <= Medida::ZERO {
        return opcoes;
    }
    // 1. O arranjo da regra.
    if comprimento > extremas * 2 {
        let arranjo: Vec<MinifixComCavilha> = distribuir(comprimento, quantidade, extremas)
            .into_iter()
            .map(|p| {
                let sinal = if p * 2 <= comprimento { 1 } else { -1 };
                (p, margem_cavilha.map(|_| sinal))
            })
            .collect();
        let mut todas: Vec<(Medida, Medida)> = Vec::new();
        for (p, sinal) in &arranjo {
            todas.push((*p, margem_minifix));
            if let (Some(s), Some(m)) = (sinal, margem_cavilha) {
                todas.push((*p + distancia * *s, m));
            }
        }
        if espacadas(&mut todas, comprimento, distancia) {
            opcoes.push(arranjo);
        }
    }
    // 2. Um par centralizado.
    if let Some(mc) = margem_cavilha
        && comprimento >= margem_minifix + distancia + mc
    {
        let centrado = arredondar(metade(comprimento - distancia));
        let p = centrado
            .max(margem_minifix)
            .min(comprimento - mc - distancia);
        opcoes.push(vec![(p, Some(1))]);
    }
    // 3. Só um minifix no meio.
    let meio = arredondar(metade(comprimento));
    if dentro_das_margens(meio, comprimento, margem_minifix) {
        opcoes.push(vec![(meio, None)]);
    }
    opcoes
}

/// Os arranjos da junção só de cavilha ou só de parafuso que cabem, na ordem de preferência
/// (ver o [módulo](self)).
pub(crate) fn uma_ferragem(
    comprimento: Medida,
    quantidade: u8,
    extremas: Medida,
    distancia: Medida,
    margem: Medida,
) -> Vec<Vec<Medida>> {
    let mut opcoes = Vec::new();
    if quantidade == 0 || comprimento <= Medida::ZERO {
        return opcoes;
    }
    if comprimento > extremas * 2 {
        let arranjo = distribuir(comprimento, quantidade, extremas);
        let mut todas: Vec<(Medida, Medida)> = arranjo.iter().map(|p| (*p, margem)).collect();
        if espacadas(&mut todas, comprimento, distancia) {
            opcoes.push(arranjo);
        }
    }
    if quantidade >= 2 && comprimento >= margem * 2 + distancia {
        let p = arredondar(metade(comprimento - distancia));
        opcoes.push(vec![p, p + distancia]);
    }
    let meio = arredondar(metade(comprimento));
    if dentro_das_margens(meio, comprimento, margem) {
        opcoes.push(vec![meio]);
    }
    opcoes
}

/// Se todas as posições respeitam a própria margem e ficam a pelo menos `distancia` umas das
/// outras.
fn espacadas(todas: &mut [(Medida, Medida)], comprimento: Medida, distancia: Medida) -> bool {
    todas.sort();
    todas
        .iter()
        .all(|(p, m)| dentro_das_margens(*p, comprimento, *m))
        && todas.windows(2).all(|w| match w {
            [(a, _), (b, _)] => *b - *a >= distancia,
            _ => true,
        })
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::medidas::{dmm, mm};

    fn opcoes(comprimento: i32) -> Vec<Vec<MinifixComCavilha>> {
        minifix_cavilha(
            mm(comprimento),
            if comprimento <= 400 { 2 } else { 3 },
            mm(50),
            mm(32),
            dmm(155),
            Some(mm(12)),
        )
    }

    /// O arranjo preferido.
    fn arranjo(comprimento: i32) -> Vec<MinifixComCavilha> {
        opcoes(comprimento).into_iter().next().unwrap_or_default()
    }

    #[test]
    fn juncao_comprida_segue_a_regra() {
        assert_eq!(
            arranjo(560),
            vec![(mm(50), Some(1)), (mm(280), Some(1)), (mm(510), Some(-1))]
        );
        assert_eq!(arranjo(300), vec![(mm(50), Some(1)), (mm(250), Some(-1))]);
        // 196 = 2 · 50 + 3 · 32: as duas cavilhas ficam a 32 uma da outra.
        assert_eq!(arranjo(196), vec![(mm(50), Some(1)), (mm(146), Some(-1))]);
        // As alternativas vêm depois, para o caso de colisão.
        assert_eq!(
            opcoes(300),
            vec![
                vec![(mm(50), Some(1)), (mm(250), Some(-1))],
                vec![(mm(134), Some(1))],
                vec![(mm(150), None)],
            ]
        );
    }

    #[test]
    fn juncao_curta_para_a_regra_leva_um_par_centralizado() {
        // A travessa de 80 mm: minifix a 24, cavilha a 56; ou só o minifix no meio.
        assert_eq!(
            opcoes(80),
            vec![vec![(mm(24), Some(1))], vec![(mm(40), None)]]
        );
        // Logo abaixo de 196 as cavilhas ficariam a menos de 32 uma da outra.
        assert_eq!(arranjo(195), vec![(dmm(815), Some(1))]);
        // O menor par: 15,5 + 32 + 12 = 59,5. Centrado, o minifix ficaria a 14 da ponta;
        // vai para a margem (15,5) e a cavilha fica a 12,5 da outra ponta.
        assert_eq!(arranjo(60), vec![(dmm(155), Some(1))]);
    }

    #[test]
    fn juncao_curta_para_o_par_leva_so_o_minifix() {
        assert_eq!(opcoes(56), vec![vec![(mm(28), None)]]);
        assert_eq!(opcoes(31), vec![vec![(dmm(155), None)]]);
        assert!(opcoes(30).is_empty());
        assert_eq!(
            minifix_cavilha(mm(80), 2, mm(50), mm(32), dmm(155), None),
            vec![vec![(mm(40), None)]]
        );
    }

    #[test]
    fn so_cavilha_ou_parafuso() {
        let f = |c: i32| {
            uma_ferragem(mm(c), 2, mm(50), mm(32), mm(12))
                .into_iter()
                .next()
                .unwrap_or_default()
        };
        assert_eq!(f(560), vec![mm(50), mm(510)]);
        assert_eq!(f(80), vec![mm(24), mm(56)]);
        assert_eq!(f(50), vec![mm(25)]);
        assert_eq!(f(20), vec![]);
    }

    #[test]
    fn margem_do_minifix_e_da_cavilha() {
        assert_eq!(
            margem(mm(8), maior_diametro(&RegraFuracao::minifix())),
            dmm(155)
        );
        assert_eq!(
            margem(mm(8), maior_diametro(&RegraFuracao::cavilha())),
            mm(12)
        );
    }
}
