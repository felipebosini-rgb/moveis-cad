//! Os eixos do item e a conta. Os pontos ficam em milímetros `f64`; arredonda-se só o resultado,
//! ao micrômetro (`um`).

use modelo::Transformacao;

/// Extensão de um objeto em cada eixo do item: (mínimo, máximo), em milímetros.
pub(crate) type Extensao = [(f64, f64); 3];

/// Um número em milímetros, arredondado ao micrômetro.
pub(crate) fn um(v: f64) -> i64 {
    (v * 1000.0).round() as i64
}

/// Um número em micrômetros, de volta a milímetros (zero fica zero, sem sinal).
pub(crate) fn mm(u: i64) -> f64 {
    u as f64 / 1000.0
}

/// Os eixos do item: `eixos[k]` é o vetor do eixo `k` (0 = X, 1 = Y, 2 = Z) na obra.
pub(crate) struct Quadro {
    eixos: [[f64; 3]; 3],
}

impl Quadro {
    /// Os eixos de uma posição na obra: as colunas da rotação (rotação por linhas,
    /// `rotacao[linha][coluna]`).
    pub(crate) fn de_posicao(posicao: &Transformacao) -> Self {
        let r = &posicao.rotacao;
        Quadro {
            eixos: [0, 1, 2].map(|k| [r[0][k], r[1][k], r[2][k]]),
        }
    }

    /// O ponto da obra nos eixos do item, em milímetros.
    pub(crate) fn ponto(&self, p: [f64; 3]) -> [f64; 3] {
        self.eixos.map(|u| u[0] * p[0] + u[1] * p[1] + u[2] * p[2])
    }
}

/// A extensão de um conjunto de pontos. `None` se não há ponto.
pub(crate) fn extensao<I>(pontos: I) -> Option<Extensao>
where
    I: IntoIterator<Item = [f64; 3]>,
{
    let mut it = pontos.into_iter();
    let primeiro = it.next()?;
    let mut e = primeiro.map(|v| (v, v));
    for p in it {
        for (k, v) in p.iter().enumerate() {
            e[k].0 = e[k].0.min(*v);
            e[k].1 = e[k].1.max(*v);
        }
    }
    Some(e)
}

/// A união das extensões (a caixa que envolve todas). `None` se a lista é vazia.
pub(crate) fn uniao(extensoes: &[Extensao]) -> Option<Extensao> {
    let mut it = extensoes.iter();
    let mut e = *it.next()?;
    for outra in it {
        for (k, (min, max)) in outra.iter().enumerate() {
            e[k].0 = e[k].0.min(*min);
            e[k].1 = e[k].1.max(*max);
        }
    }
    Some(e)
}

/// Medida e posição de um eixo, em micrômetros. `m` e `b` são (início, fim) dos móveis e dos
/// blocos, em mm. Medida = tamanho dos móveis menos o dos blocos. Posição: `a` = início dos móveis
/// menos o início dos blocos; `z` = fim dos móveis menos o fim dos blocos; zero se um é zero ou
/// se têm sinais opostos; senão o de menor módulo, com o sinal.
pub(crate) fn medida_e_posicao(m: (f64, f64), b: (f64, f64)) -> (i64, i64) {
    let medida = um(m.1 - m.0) - um(b.1 - b.0);
    let a = um(m.0 - b.0);
    let z = um(m.1 - b.1);
    let posicao = if a == 0 || z == 0 || (a > 0) != (z > 0) {
        0
    } else if a.abs() <= z.abs() {
        a
    } else {
        z
    };
    (medida, posicao)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn medida_e_posicao_seguem_os_exemplos_do_contrato() {
        let b = (0.0, 3600.0);
        assert_eq!(medida_e_posicao((0.0, 3560.0), b), (-40_000, 0));
        assert_eq!(medida_e_posicao((35.0, 3635.0), b), (0, 35_000));
        assert_eq!(medida_e_posicao((20.0, 3660.0), b), (40_000, 20_000));
        assert_eq!(medida_e_posicao((20.0, 3580.0), b), (-40_000, 0));
        assert_eq!(medida_e_posicao((-35.0, 3565.0), b), (0, -35_000));
    }

    #[test]
    fn um_arredonda_ao_micrometro() {
        assert_eq!(um(1.0004), 1000);
        assert_eq!(um(1.0006), 1001);
        assert_eq!(um(-0.0004), 0);
        assert_eq!(mm(0), 0.0);
    }

    #[test]
    fn extensao_de_lista_vazia_e_none() {
        assert_eq!(extensao(Vec::<[f64; 3]>::new()), None);
        assert_eq!(uniao(&[]), None);
    }
}
