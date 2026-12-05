//! Associação geométrica de abertura a cômodo.
//!
//! Parede e abertura não apontam para cômodo: a ligação é geométrica e recalculada a cada
//! exportação. Funções puras, sem acesso ao projeto, para serem testadas com números na mão.
//! Especificação: `docs/especificacoes/2026-12-04-quantitativos.md`, "Associação de abertura
//! a cômodo".

use modelo::{LadoReferencia, Parede, PontoPlanta, TOLERANCIA_POLIGONO};

/// Maior seno do ângulo entre a aresta do cômodo e o eixo da parede para as duas contarem
/// como paralelas.
pub const SENO_MAXIMO_PARALELISMO: f64 = 1e-3;

/// O que a associação precisa da parede: eixo, espessura e de que lado a espessura cresce.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EixoDeParede {
    pub inicio: PontoPlanta,
    pub fim: PontoPlanta,
    pub espessura: f64,
    pub lado_referencia: LadoReferencia,
}

impl EixoDeParede {
    /// O eixo de uma parede do modelo.
    pub fn de(parede: &Parede) -> Self {
        EixoDeParede {
            inicio: parede.inicio,
            fim: parede.fim,
            espessura: parede.espessura,
            lado_referencia: parede.lado_referencia,
        }
    }

    /// Comprimento do eixo, em mm.
    pub fn comprimento(&self) -> f64 {
        (self.fim.x - self.inicio.x).hypot(self.fim.y - self.inicio.y)
    }

    /// Distâncias assinadas das duas faces ao eixo, ao longo da normal à esquerda
    /// `n = (-u.y, u.x)`: `(menor, maior)`.
    ///
    /// - `centro`: `-e/2` e `+e/2`;
    /// - `esquerdo` (o eixo é a face esquerda, a parede cresce para a direita): `-e` e `0`;
    /// - `direito` (o eixo é a face direita, a parede cresce para a esquerda): `0` e `+e`.
    pub fn faixa(&self) -> (f64, f64) {
        let e = self.espessura;
        match self.lado_referencia {
            LadoReferencia::Centro => (-e / 2.0, e / 2.0),
            LadoReferencia::Esquerdo => (-e, 0.0),
            LadoReferencia::Direito => (0.0, e),
        }
    }
}

/// O trecho `[s0, s1]` do eixo que a abertura ocupa: `[posicao, min(posicao + largura, L)]`.
/// `None` se não sobra trecho (parede de comprimento zero, abertura começando depois do fim
/// ou de largura zero).
pub fn trecho_da_abertura(comprimento: f64, posicao: f64, largura: f64) -> Option<(f64, f64)> {
    let s0 = posicao;
    let s1 = (posicao + largura).min(comprimento);
    if s1 <= s0 || comprimento <= TOLERANCIA_POLIGONO {
        return None;
    }
    Some((s0, s1))
}

/// Largura da abertura (mm) que o cômodo de `contorno` recebe.
///
/// Uma aresta `p_i -> p_{i+1}` do contorno recebe a abertura quando:
///
/// - é paralela ao eixo (`|u × e_unit| <= 1e-3`, seno do ângulo);
/// - a distância assinada da reta da aresta ao eixo, ao longo de `n`, está em
///   `[min(faces) - tolerancia_mm, max(faces) + tolerancia_mm]` (vale contorno desenhado na
///   face da parede e no eixo); a distância é medida no ponto médio da aresta, para não
///   depender do sentido do desenho;
/// - a projeção de `[s0, s1]` sobre a aresta se sobrepõe a ela em mais de
///   [`TOLERANCIA_POLIGONO`].
///
/// A largura é a soma das sobreposições em todas as arestas que recebem, limitada a
/// `s1 - s0`. Arestas e paredes de comprimento zero são ignoradas. Devolve 0 se nada
/// encosta.
pub fn largura_recebida(
    eixo: &EixoDeParede,
    posicao: f64,
    largura: f64,
    contorno: &[PontoPlanta],
    tolerancia_mm: f64,
) -> f64 {
    let comprimento = eixo.comprimento();
    let Some((s0, s1)) = trecho_da_abertura(comprimento, posicao, largura) else {
        return 0.0;
    };
    let u = (
        (eixo.fim.x - eixo.inicio.x) / comprimento,
        (eixo.fim.y - eixo.inicio.y) / comprimento,
    );
    let n = (-u.1, u.0);
    let (face_min, face_max) = eixo.faixa();
    let (faixa_min, faixa_max) = (face_min - tolerancia_mm, face_max + tolerancia_mm);

    let mut soma = 0.0;
    for (i, p) in contorno.iter().enumerate() {
        let q = &contorno[(i + 1) % contorno.len()];
        let (dx, dy) = (q.x - p.x, q.y - p.y);
        let le = dx.hypot(dy);
        if le <= TOLERANCIA_POLIGONO {
            continue;
        }
        let e_unit = (dx / le, dy / le);
        let seno = u.0 * e_unit.1 - u.1 * e_unit.0;
        if seno.abs() > SENO_MAXIMO_PARALELISMO {
            continue;
        }
        let (mx, my) = (
            (p.x + q.x) / 2.0 - eixo.inicio.x,
            (p.y + q.y) / 2.0 - eixo.inicio.y,
        );
        let distancia = mx * n.0 + my * n.1;
        if !(distancia >= faixa_min && distancia <= faixa_max) {
            continue;
        }
        let tp = (p.x - eixo.inicio.x) * u.0 + (p.y - eixo.inicio.y) * u.1;
        let tq = (q.x - eixo.inicio.x) * u.0 + (q.y - eixo.inicio.y) * u.1;
        let (t0, t1) = if tp <= tq { (tp, tq) } else { (tq, tp) };
        let sobreposicao = t1.min(s1) - t0.max(s0);
        if sobreposicao > TOLERANCIA_POLIGONO {
            soma += sobreposicao;
        }
    }
    soma.min(s1 - s0)
}

#[cfg(test)]
mod testes {
    use super::*;

    fn p(x: f64, y: f64) -> PontoPlanta {
        PontoPlanta::novo(x, y)
    }

    /// Parede do eixo x de 0 a 4000, 150 mm de espessura.
    fn eixo(lado: LadoReferencia) -> EixoDeParede {
        EixoDeParede {
            inicio: p(0.0, 0.0),
            fim: p(4000.0, 0.0),
            espessura: 150.0,
            lado_referencia: lado,
        }
    }

    /// Cômodo cuja aresta de baixo fica em `y = baixo`: retângulo 4000 x 3000 acima dela.
    fn sala(baixo: f64) -> Vec<PontoPlanta> {
        vec![
            p(0.0, baixo),
            p(4000.0, baixo),
            p(4000.0, baixo + 3000.0),
            p(0.0, baixo + 3000.0),
        ]
    }

    const TOL: f64 = 20.0;

    #[test]
    fn faixas_por_lado_de_referencia() {
        assert_eq!(eixo(LadoReferencia::Centro).faixa(), (-75.0, 75.0));
        assert_eq!(eixo(LadoReferencia::Esquerdo).faixa(), (-150.0, 0.0));
        assert_eq!(eixo(LadoReferencia::Direito).faixa(), (0.0, 150.0));
    }

    #[test]
    fn trecho_e_cortado_no_fim_da_parede() {
        assert_eq!(
            trecho_da_abertura(4000.0, 1000.0, 800.0),
            Some((1000.0, 1800.0))
        );
        assert_eq!(
            trecho_da_abertura(4000.0, 3600.0, 800.0),
            Some((3600.0, 4000.0))
        );
        assert_eq!(trecho_da_abertura(4000.0, 4000.0, 800.0), None);
        assert_eq!(trecho_da_abertura(4000.0, 4500.0, 800.0), None);
        assert_eq!(trecho_da_abertura(4000.0, 100.0, 0.0), None);
        assert_eq!(trecho_da_abertura(0.0, 0.0, 800.0), None);
    }

    #[test]
    fn contorno_no_eixo_e_na_face_recebe_no_centro() {
        let e = eixo(LadoReferencia::Centro);
        // Contorno no eixo, nas duas faces (±75) e dentro da tolerância (75 + 20).
        for baixo in [0.0, 75.0, -75.0, 94.0, -94.0] {
            let w = largura_recebida(&e, 1000.0, 800.0, &sala(baixo), TOL);
            assert!((w - 800.0).abs() < 1e-9, "baixo = {baixo}: {w}");
        }
        // Passou da tolerância.
        for baixo in [96.0, -96.0, 500.0] {
            assert_eq!(largura_recebida(&e, 1000.0, 800.0, &sala(baixo), TOL), 0.0);
        }
    }

    #[test]
    fn faixa_do_lado_esquerdo_fica_a_direita_do_eixo() {
        // Esquerdo: faces em 0 e -150 (a parede está abaixo do eixo, a normal aponta para cima).
        let e = eixo(LadoReferencia::Esquerdo);
        for baixo in [0.0, -150.0, 19.0, -169.0] {
            let w = largura_recebida(&e, 1000.0, 800.0, &sala(baixo), TOL);
            assert!((w - 800.0).abs() < 1e-9, "baixo = {baixo}: {w}");
        }
        for baixo in [21.0, -171.0, 150.0] {
            assert_eq!(largura_recebida(&e, 1000.0, 800.0, &sala(baixo), TOL), 0.0);
        }
    }

    #[test]
    fn faixa_do_lado_direito_fica_a_esquerda_do_eixo() {
        // Direito: faces em 0 e +150 (a parede está acima do eixo).
        let e = eixo(LadoReferencia::Direito);
        for baixo in [0.0, 150.0, -19.0, 169.0] {
            let w = largura_recebida(&e, 1000.0, 800.0, &sala(baixo), TOL);
            assert!((w - 800.0).abs() < 1e-9, "baixo = {baixo}: {w}");
        }
        for baixo in [-21.0, 171.0, -150.0] {
            assert_eq!(largura_recebida(&e, 1000.0, 800.0, &sala(baixo), TOL), 0.0);
        }
    }

    #[test]
    fn tolerancia_zero_exige_estar_entre_as_faces() {
        let e = eixo(LadoReferencia::Centro);
        assert!(largura_recebida(&e, 1000.0, 800.0, &sala(75.0), 0.0) > 0.0);
        assert_eq!(largura_recebida(&e, 1000.0, 800.0, &sala(76.0), 0.0), 0.0);
    }

    #[test]
    fn sentido_do_desenho_do_contorno_nao_importa() {
        let e = eixo(LadoReferencia::Centro);
        let mut s = sala(0.0);
        let horario = largura_recebida(&e, 1000.0, 800.0, &s, TOL);
        s.reverse();
        let anti = largura_recebida(&e, 1000.0, 800.0, &s, TOL);
        assert_eq!(horario, anti);
        assert!((horario - 800.0).abs() < 1e-9);
    }

    #[test]
    fn aresta_nao_paralela_nao_recebe() {
        let e = eixo(LadoReferencia::Centro);
        // Inclinada 0,01 rad (seno 0,01 > 1e-3): fora.
        let inclinada = vec![
            p(0.0, 0.0),
            p(4000.0, 40.0),
            p(4000.0, 3000.0),
            p(0.0, 3000.0),
        ];
        assert_eq!(largura_recebida(&e, 1000.0, 800.0, &inclinada, TOL), 0.0);
        // Inclinada 0,0005 rad (seno 5e-4 <= 1e-3): vale, no ponto médio (a 1 mm do eixo).
        let quase = vec![
            p(0.0, 0.0),
            p(4000.0, 2.0),
            p(4000.0, 3000.0),
            p(0.0, 3000.0),
        ];
        let w = largura_recebida(&e, 1000.0, 800.0, &quase, TOL);
        assert!((w - 800.0).abs() < 1e-9, "{w}");
        // Perpendicular: fora.
        let perpendicular = vec![p(0.0, -100.0), p(0.0, 100.0), p(-3000.0, 100.0)];
        assert_eq!(largura_recebida(&e, 100.0, 50.0, &perpendicular, TOL), 0.0);
    }

    #[test]
    fn sobreposicao_parcial_e_encosto_no_vertice() {
        let e = eixo(LadoReferencia::Centro);
        // Aresta de x = 0 a 1300: a abertura [1000, 1800] sobrepõe 300.
        let curta = vec![
            p(0.0, 0.0),
            p(1300.0, 0.0),
            p(1300.0, 2000.0),
            p(0.0, 2000.0),
        ];
        let w = largura_recebida(&e, 1000.0, 800.0, &curta, TOL);
        assert!((w - 300.0).abs() < 1e-9, "{w}");
        // Aresta que só encosta no começo da abertura: sobreposição zero.
        let encosta = vec![
            p(0.0, 0.0),
            p(1000.0, 0.0),
            p(1000.0, 2000.0),
            p(0.0, 2000.0),
        ];
        assert_eq!(largura_recebida(&e, 1000.0, 800.0, &encosta, TOL), 0.0);
        // Sobreposição de 0,0005 mm (abaixo de 0,001): não conta.
        let migalha = vec![
            p(0.0, 0.0),
            p(1000.0005, 0.0),
            p(1000.0005, 2000.0),
            p(0.0, 2000.0),
        ];
        assert_eq!(largura_recebida(&e, 1000.0, 800.0, &migalha, TOL), 0.0);
    }

    #[test]
    fn soma_de_arestas_no_canto_em_l() {
        // Cômodo em L com duas arestas colineares em y = 0 (de 0 a 2000 e de 2000 a 4000,
        // com um vértice colinear no meio): a abertura [1500, 2500] recebe 500 + 500.
        let l = vec![
            p(0.0, 0.0),
            p(2000.0, 0.0),
            p(4000.0, 0.0),
            p(4000.0, 3000.0),
            p(0.0, 3000.0),
        ];
        let e = eixo(LadoReferencia::Centro);
        let w = largura_recebida(&e, 1500.0, 1000.0, &l, TOL);
        assert!((w - 1000.0).abs() < 1e-9, "{w}");
    }

    #[test]
    fn soma_e_limitada_a_largura_da_abertura() {
        // Cômodo estreito (140 mm) com as duas arestas compridas dentro da faixa do eixo
        // com tolerância 1000: cada uma recebe 800, a soma (1600) é limitada a 800.
        let estreito = vec![
            p(0.0, -70.0),
            p(4000.0, -70.0),
            p(4000.0, 70.0),
            p(0.0, 70.0),
        ];
        let e = eixo(LadoReferencia::Centro);
        let w = largura_recebida(&e, 1000.0, 800.0, &estreito, 1000.0);
        assert!((w - 800.0).abs() < 1e-9, "{w}");
    }

    #[test]
    fn abertura_que_passa_do_fim_e_cortada() {
        let e = eixo(LadoReferencia::Centro);
        let w = largura_recebida(&e, 3600.0, 800.0, &sala(0.0), TOL);
        assert!((w - 400.0).abs() < 1e-9, "{w}");
        assert_eq!(largura_recebida(&e, 4200.0, 800.0, &sala(0.0), TOL), 0.0);
    }

    #[test]
    fn parede_e_aresta_de_comprimento_zero_sao_ignoradas() {
        let ponto = EixoDeParede {
            inicio: p(10.0, 10.0),
            fim: p(10.0, 10.0),
            espessura: 150.0,
            lado_referencia: LadoReferencia::Centro,
        };
        assert_eq!(largura_recebida(&ponto, 0.0, 800.0, &sala(10.0), TOL), 0.0);
        // Aresta repetida (comprimento zero) no contorno não atrapalha as outras.
        let e = eixo(LadoReferencia::Centro);
        let mut s = sala(0.0);
        s.insert(1, p(0.0, 0.0));
        let w = largura_recebida(&e, 1000.0, 800.0, &s, TOL);
        assert!((w - 800.0).abs() < 1e-9, "{w}");
        // Contorno vazio ou de um ponto: nada.
        assert_eq!(largura_recebida(&e, 1000.0, 800.0, &[], TOL), 0.0);
        assert_eq!(
            largura_recebida(&e, 1000.0, 800.0, &[p(0.0, 0.0)], TOL),
            0.0
        );
    }

    #[test]
    fn parede_em_qualquer_direcao() {
        // Parede vertical de baixo para cima em x = 4000 (normal à esquerda aponta para -x).
        let e = EixoDeParede {
            inicio: p(4000.0, 0.0),
            fim: p(4000.0, 3000.0),
            espessura: 150.0,
            lado_referencia: LadoReferencia::Esquerdo,
        };
        // Esquerdo: faces em 0 e -150 ao longo de n = (-1, 0): a parede ocupa x de 4000 a 4150.
        // A sala de 0 a 4000 tem a aresta direita em x = 4000 (d = 0): recebe.
        let w = largura_recebida(&e, 500.0, 900.0, &sala(0.0), TOL);
        assert!((w - 900.0).abs() < 1e-9, "{w}");
        // Um cômodo do outro lado (arestas em x = 4150 + 4000...) não recebe.
        let fora = vec![
            p(4300.0, 0.0),
            p(8000.0, 0.0),
            p(8000.0, 3000.0),
            p(4300.0, 3000.0),
        ];
        assert_eq!(largura_recebida(&e, 500.0, 900.0, &fora, TOL), 0.0);
        // E um que encosta na face externa (x = 4150, d = -150) recebe.
        let vizinho = vec![
            p(4150.0, 0.0),
            p(8000.0, 0.0),
            p(8000.0, 3000.0),
            p(4150.0, 3000.0),
        ];
        let w = largura_recebida(&e, 500.0, 900.0, &vizinho, TOL);
        assert!((w - 900.0).abs() < 1e-9, "{w}");
    }
}
