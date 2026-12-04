//! Aritmética de medidas da geração: divisão de vão com arredondamento em 0,1 mm e
//! distribuição de ferragens ao longo de uma junção.
//!
//! **Arredondamento na geração.** Toda medida gerada pelo motor é múltiplo de 0,1 mm. Numa
//! divisão, cada parte proporcional é arredondada para o décimo mais próximo e a sobra vai
//! para a última parte proporcional, de modo que as partes somam exatamente o total (800 em 3
//! = 266,7 + 266,7 + 266,6). Parte `Fixo` fica fixa.

use modelo::{Medida, Tamanho};

/// Micrômetros em 0,1 mm.
const DECIMO: i64 = 100;

/// Medida a partir de milímetros inteiros.
pub const fn mm(v: i32) -> Medida {
    Medida::de_decimos(v.saturating_mul(10))
}

/// Medida a partir de décimos de milímetro.
pub const fn dmm(decimos: i32) -> Medida {
    Medida::de_decimos(decimos)
}

/// Converte micrômetros em `i64` para medida, saturando nos limites do `i32`.
pub fn de_i64(um: i64) -> Medida {
    Medida::de_um(i32::try_from(um).unwrap_or(if um < 0 { i32::MIN } else { i32::MAX }))
}

/// Metade da medida (em micrômetros, para baixo se ímpar).
pub fn metade(m: Medida) -> Medida {
    Medida::de_um(m.um() / 2)
}

/// Ponto médio entre duas medidas.
pub fn meio(a: Medida, b: Medida) -> Medida {
    de_i64((i64::from(a.um()) + i64::from(b.um())).div_euclid(2))
}

/// Arredonda para o múltiplo de 0,1 mm mais próximo.
pub fn arredondar(m: Medida) -> Medida {
    m.arredondar_decimo()
}

/// `total · peso / soma`, arredondado para o décimo mais próximo (em micrômetros).
fn parte_arredondada(total: i64, peso: i64, soma: i64) -> i64 {
    if soma == 0 {
        return 0;
    }
    let num = total * peso;
    let den = soma * DECIMO;
    // Arredonda num/den para o inteiro mais próximo (metade para longe do zero).
    let q = (2 * num + den * num.signum()) / (2 * den);
    q * DECIMO
}

/// Divide `total` nas partes pedidas. Partes `Fixo` ficam fixas (arredondadas a 0,1 mm); a
/// sobra é repartida entre as `Proporcao` pelo peso de cada uma, arredondada a 0,1 mm, e o
/// resto do arredondamento vai para a última parte proporcional. Sem parte proporcional, a
/// diferença entre `total` e a soma das fixas vai para a última parte. Se todas as
/// proporções forem zero, todas valem 1 (decisão do programador).
///
/// As partes somam exatamente `total`. Uma parte pode sair zero ou negativa: quem chama
/// confere e relata a pendência.
pub fn dividir(total: Medida, tamanhos: &[Tamanho]) -> Vec<Medida> {
    let total_um = i64::from(total.um());
    let fixas: i64 = tamanhos
        .iter()
        .map(|t| match t {
            Tamanho::Fixo(m) => i64::from(arredondar(*m).um()),
            Tamanho::Proporcao(_) => 0,
        })
        .sum();
    let sobra = total_um - fixas;
    let proporcionais: Vec<usize> = tamanhos
        .iter()
        .enumerate()
        .filter(|(_, t)| matches!(t, Tamanho::Proporcao(_)))
        .map(|(i, _)| i)
        .collect();
    let soma_pesos: i64 = tamanhos
        .iter()
        .map(|t| match t {
            Tamanho::Proporcao(p) => i64::from(*p),
            Tamanho::Fixo(_) => 0,
        })
        .sum();
    let peso = |t: &Tamanho| match t {
        Tamanho::Proporcao(p) if soma_pesos > 0 => i64::from(*p),
        Tamanho::Proporcao(_) => 1,
        Tamanho::Fixo(_) => 0,
    };
    let soma_efetiva = if soma_pesos > 0 {
        soma_pesos
    } else {
        i64::try_from(proporcionais.len()).unwrap_or(i64::MAX)
    };

    let mut partes: Vec<i64> = tamanhos
        .iter()
        .map(|t| match t {
            Tamanho::Fixo(m) => i64::from(arredondar(*m).um()),
            Tamanho::Proporcao(_) => parte_arredondada(sobra, peso(t), soma_efetiva),
        })
        .collect();
    let ultima = proporcionais
        .last()
        .copied()
        .or_else(|| tamanhos.len().checked_sub(1));
    if let Some(u) = ultima {
        let soma_outras: i64 = partes
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != u)
            .map(|(_, v)| *v)
            .sum();
        if let Some(p) = partes.get_mut(u) {
            *p = total_um - soma_outras;
        }
    }
    partes.into_iter().map(de_i64).collect()
}

/// Divide `total` em `n` partes iguais (com a sobra na última).
pub fn dividir_igual(total: Medida, n: usize) -> Vec<Medida> {
    dividir(total, &vec![Tamanho::Proporcao(1); n])
}

/// Posições de `quantidade` ferragens ao longo de uma junção de `comprimento`: a primeira e a
/// última a `extremas` das pontas, as demais distribuídas por igual (arredondadas a 0,1 mm).
/// Uma só, ou junção curta demais para duas (menor que `2 · extremas`): uma no meio.
pub fn distribuir(comprimento: Medida, quantidade: u8, extremas: Medida) -> Vec<Medida> {
    if quantidade == 0 || comprimento <= Medida::ZERO {
        return Vec::new();
    }
    let curta = comprimento < extremas * 2;
    if quantidade == 1 || curta {
        return vec![arredondar(metade(comprimento))];
    }
    let util = i64::from((comprimento - extremas * 2).um());
    let n = i64::from(quantidade) - 1;
    (0..=n)
        .map(|i| {
            let desloc = if i == n {
                util
            } else {
                parte_arredondada(util, i, n)
            };
            extremas + de_i64(desloc)
        })
        .collect()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn oitocentos_em_tres() {
        let p = dividir_igual(mm(800), 3);
        assert_eq!(p, vec![dmm(2667), dmm(2667), dmm(2666)]);
    }

    #[test]
    fn fixa_fica_fixa_e_sobra_vai_para_proporcional() {
        let p = dividir(mm(1155), &[Tamanho::Fixo(mm(400)), Tamanho::Proporcao(1)]);
        assert_eq!(p, vec![mm(400), mm(755)]);
        let p = dividir(
            mm(1000),
            &[
                Tamanho::Proporcao(1),
                Tamanho::Fixo(mm(100)),
                Tamanho::Proporcao(2),
            ],
        );
        assert_eq!(p, vec![mm(300), mm(100), mm(600)]);
    }

    #[test]
    fn so_fixas_sobra_na_ultima() {
        let p = dividir(mm(500), &[Tamanho::Fixo(mm(100)), Tamanho::Fixo(mm(100))]);
        assert_eq!(p, vec![mm(100), mm(400)]);
    }

    #[test]
    fn distribuicao() {
        assert_eq!(
            distribuir(mm(560), 3, mm(50)),
            vec![mm(50), mm(280), mm(510)]
        );
        assert_eq!(distribuir(mm(400), 2, mm(50)), vec![mm(50), mm(350)]);
        assert_eq!(distribuir(mm(80), 2, mm(50)), vec![mm(40)]);
        assert_eq!(
            distribuir(mm(1000), 4, mm(100)),
            vec![mm(100), mm(366) + dmm(7), mm(633) + dmm(3), mm(900)]
        );
    }
}
