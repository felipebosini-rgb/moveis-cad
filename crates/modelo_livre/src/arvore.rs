//! Árvore de caixas sobre os triângulos do objeto em edição (etapa 2A, I1). Só **poda** candidatos: quem usa leva o
//! raio e confere cada triângulo que a árvore devolve com a própria conta. Por isso a resposta é a mesma da varredura
//! linear, e a árvore só deixa de visitar os triângulos que o raio não toca.
//!
//! Feita uma vez por geometria, no sistema do objeto (metros), então mover ou girar o objeto não a refaz: o raio entra
//! convertido para o sistema do objeto. As caixas saem com uma folga de 1 µm, para o arredondamento da transformação
//! não tirar um triângulo que o raio atinge. O parâmetro `t` do raio é o mesmo nos dois sistemas.

use glam::DVec3;

/// Folga das caixas, em metros: cobre o erro de arredondamento da transformação. Nunca tira um triângulo que o raio toca.
const FOLGA_M: f64 = 1e-6;

/// Triângulos por folha, no máximo.
const TAMANHO_DA_FOLHA: usize = 8;

/// Árvore de caixas. O índice de cada triângulo é a posição dele na lista que se passou a `construir`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ArvoreDeTriangulos {
    nos: Vec<No>,
    /// Os índices dos triângulos, agrupados por folha (cada folha guarda um intervalo deste vetor).
    ordem: Vec<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct No {
    min: DVec3,
    max: DVec3,
    corpo: Corpo,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Corpo {
    /// Intervalo `[inicio, fim)` de `ordem`.
    Folha(u32, u32),
    /// Índices dos dois filhos em `nos`.
    Interno(u32, u32),
}

impl ArvoreDeTriangulos {
    /// A árvore dos triângulos `tris` (metros, no sistema do objeto). Lista vazia dá árvore vazia.
    pub fn construir(tris: &[[DVec3; 3]]) -> Self {
        let mut arvore = ArvoreDeTriangulos {
            nos: Vec::new(),
            ordem: (0..tris.len() as u32).collect(),
        };
        if !tris.is_empty() {
            arvore.construir_no(tris, 0, tris.len());
        }
        arvore
    }

    fn construir_no(&mut self, tris: &[[DVec3; 3]], ini: usize, fim: usize) -> u32 {
        let (min, max) = caixa_dos(&self.ordem[ini..fim], tris);
        let indice = self.nos.len() as u32;
        self.nos.push(No {
            min,
            max,
            corpo: Corpo::Folha(ini as u32, fim as u32),
        });
        if fim - ini <= TAMANHO_DA_FOLHA {
            return indice;
        }
        // Corta pelo meio, no eixo mais comprido da caixa dos centros.
        let eixo = eixo_mais_longo(max - min);
        let meio = (ini + fim) / 2;
        self.ordem[ini..fim].select_nth_unstable_by(meio - ini, |a, b| {
            centro(&tris[*a as usize])[eixo].total_cmp(&centro(&tris[*b as usize])[eixo])
        });
        let esq = self.construir_no(tris, ini, meio);
        let dir = self.construir_no(tris, meio, fim);
        self.nos[indice as usize].corpo = Corpo::Interno(esq, dir);
        indice
    }

    /// Número de nós (para o teste e para a medida do custo).
    pub fn nos(&self) -> usize {
        self.nos.len()
    }

    /// `true` se algum triângulo que o raio `origem + t·dir` (com `0 < t <= t_max`) pode atingir satisfaz `pred`. Para
    /// na primeira resposta. `pred` recebe o índice do triângulo e confere a conta dele.
    pub fn algum(
        &self,
        origem: DVec3,
        dir: DVec3,
        t_max: f64,
        pred: &mut impl FnMut(usize) -> bool,
    ) -> bool {
        !self.nos.is_empty() && self.algum_no(0, origem, dir, t_max, pred)
    }

    fn algum_no(
        &self,
        i: u32,
        origem: DVec3,
        dir: DVec3,
        t_max: f64,
        pred: &mut impl FnMut(usize) -> bool,
    ) -> bool {
        let no = self.nos[i as usize];
        if entrada_no_raio(&no, origem, dir, t_max).is_none() {
            return false;
        }
        match no.corpo {
            Corpo::Folha(a, b) => self.ordem[a as usize..b as usize]
                .iter()
                .any(|t| pred(*t as usize)),
            Corpo::Interno(e, d) => {
                self.algum_no(e, origem, dir, t_max, pred)
                    || self.algum_no(d, origem, dir, t_max, pred)
            }
        }
    }

    /// O acerto mais perto do raio `origem + t·dir` entre os triângulos que `pred` aceita (`pred` devolve o parâmetro
    /// do acerto, ou `None`). Empate de parâmetro vai para o menor índice, como a varredura em ordem faz.
    pub fn mais_perto(
        &self,
        origem: DVec3,
        dir: DVec3,
        pred: &mut impl FnMut(usize) -> Option<f64>,
    ) -> Option<(f64, usize)> {
        let mut melhor = None;
        if !self.nos.is_empty() {
            self.perto_no(0, origem, dir, pred, &mut melhor);
        }
        melhor
    }

    fn perto_no(
        &self,
        i: u32,
        origem: DVec3,
        dir: DVec3,
        pred: &mut impl FnMut(usize) -> Option<f64>,
        melhor: &mut Option<(f64, usize)>,
    ) {
        let no = self.nos[i as usize];
        // Só vale olhar a caixa se ela pode ter um acerto que vença o melhor até agora (com folga para o empate).
        let limite = melhor.map_or(f64::INFINITY, |(s, _)| s * (1.0 + 1e-9) + 1e-9);
        if entrada_no_raio(&no, origem, dir, limite).is_none() {
            return;
        }
        match no.corpo {
            Corpo::Folha(a, b) => {
                for t in &self.ordem[a as usize..b as usize] {
                    let idx = *t as usize;
                    if let Some(s) = pred(idx) {
                        let vence = match *melhor {
                            None => true,
                            Some((m, j)) => s < m || (s == m && idx < j),
                        };
                        if vence {
                            *melhor = Some((s, idx));
                        }
                    }
                }
            }
            Corpo::Interno(e, d) => {
                // O filho que a caixa entra primeiro vai antes: o melhor aparece cedo e poda o resto.
                let te = entrada_no_raio(&self.nos[e as usize], origem, dir, limite);
                let td = entrada_no_raio(&self.nos[d as usize], origem, dir, limite);
                let (primeiro, segundo) = match (te, td) {
                    (Some(a), Some(b)) if b < a => (d, e),
                    _ => (e, d),
                };
                self.perto_no(primeiro, origem, dir, pred, melhor);
                self.perto_no(segundo, origem, dir, pred, melhor);
            }
        }
    }
}

/// Parâmetro em que o raio entra na caixa (com a folga), se ele a toca com `0 <= t <= t_max`. Método das lâminas.
fn entrada_no_raio(no: &No, origem: DVec3, dir: DVec3, t_max: f64) -> Option<f64> {
    let folga = DVec3::splat(FOLGA_M);
    let (min, max) = (no.min - folga, no.max + folga);
    let (mut lo, mut hi) = (0.0f64, t_max);
    for k in 0..3 {
        if dir[k].abs() < 1e-300 {
            if origem[k] < min[k] || origem[k] > max[k] {
                return None;
            }
            continue;
        }
        let inv = 1.0 / dir[k];
        let (mut a, mut b) = ((min[k] - origem[k]) * inv, (max[k] - origem[k]) * inv);
        if a > b {
            std::mem::swap(&mut a, &mut b);
        }
        lo = lo.max(a);
        hi = hi.min(b);
        if lo > hi {
            return None;
        }
    }
    Some(lo)
}

fn caixa_dos(ids: &[u32], tris: &[[DVec3; 3]]) -> (DVec3, DVec3) {
    ids.iter().flat_map(|i| tris[*i as usize]).fold(
        (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN)),
        |(lo, hi), p| (lo.min(p), hi.max(p)),
    )
}

fn centro(t: &[DVec3; 3]) -> DVec3 {
    (t[0] + t[1] + t[2]) / 3.0
}

fn eixo_mais_longo(v: DVec3) -> usize {
    if v.x >= v.y && v.x >= v.z {
        0
    } else if v.y >= v.z {
        1
    } else {
        2
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn tri(x: f64, y: f64, z: f64) -> [DVec3; 3] {
        [
            DVec3::new(x, y, z),
            DVec3::new(x + 0.1, y, z),
            DVec3::new(x, y + 0.1, z),
        ]
    }

    #[test]
    fn lista_vazia_nao_acha_nada() {
        let a = ArvoreDeTriangulos::construir(&[]);
        assert!(!a.algum(DVec3::ZERO, DVec3::X, 10.0, &mut |_| true));
        assert!(
            a.mais_perto(DVec3::ZERO, DVec3::X, &mut |_| Some(1.0))
                .is_none()
        );
    }

    #[test]
    fn acha_o_triangulo_do_raio_e_nao_o_que_esta_fora() {
        let tris: Vec<[DVec3; 3]> = (0..100).map(|i| tri(i as f64, 0.0, 0.0)).collect();
        let a = ArvoreDeTriangulos::construir(&tris);
        assert!(a.nos() > 1, "com 100 triângulos a árvore divide");
        // Um raio de cima, passando pelo triângulo 42 (x de 42 a 42,1; y de 0 a 0,1).
        let origem = DVec3::new(42.02, 0.02, 5.0);
        let dir = DVec3::new(0.0, 0.0, -1.0);
        assert!(a.algum(origem, dir, 10.0, &mut |i| i == 42));
        let (s, idx) = a
            .mais_perto(origem, dir, &mut |i| (i == 42).then_some(5.0))
            .unwrap();
        assert_eq!((idx, s), (42, 5.0));
        assert!(
            !a.algum(origem, dir, 4.0, &mut |_| true),
            "o limite de t corta"
        );
    }

    #[test]
    fn empate_de_parametro_vai_para_o_menor_indice() {
        let tris: Vec<[DVec3; 3]> = (0..50).map(|_| tri(0.0, 0.0, 0.0)).collect();
        let a = ArvoreDeTriangulos::construir(&tris);
        // O parâmetro do acerto é a distância real (3, da origem até o plano z = 0): todos empatam.
        let r = a.mais_perto(
            DVec3::new(0.02, 0.02, 3.0),
            DVec3::new(0.0, 0.0, -1.0),
            &mut |_| Some(3.0),
        );
        assert_eq!(r, Some((3.0, 0)));
    }

    #[test]
    fn raio_paralelo_a_um_eixo_nao_quebra() {
        let tris: Vec<[DVec3; 3]> = (0..30).map(|i| tri(0.0, 0.0, i as f64)).collect();
        let a = ArvoreDeTriangulos::construir(&tris);
        // Direção com zero em X e Y: não há divisão por zero nem NaN.
        assert!(
            a.algum(DVec3::new(0.02, 0.02, -1.0), DVec3::Z, 100.0, &mut |i| i
                == 7)
        );
        assert!(!a.algum(DVec3::new(5.0, 0.02, -1.0), DVec3::Z, 100.0, &mut |_| true));
    }
}
