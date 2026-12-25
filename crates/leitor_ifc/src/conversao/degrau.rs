//! Contorno de parede com a ponta em degrau (só com `OpcoesDoRevit::aceitar_pontas_em_degrau`).
//!
//! No Revit cada camada da parede (reboco, tijolo, gesso) termina num ponto diferente do canto, e o
//! contorno do corpo ganha uma escadinha na ponta. A parede do programa é um retângulo, então ela entra
//! **reta até o ponto mais distante** de cada ponta, para o canto ficar fechado. As faces não mudam.
//!
//! O contorno é aceito quando é feito, em volta, de quatro trechos: uma face, uma ponta, a outra face e a
//! outra ponta. As faces são as linhas extremas em Y (paralelas ao comprimento, que aqui já é o X). A
//! ponta atravessa a espessura de uma face à outra **sem voltar**: cada camada termina num ponto só. Com
//! isso, entre as duas pontas a parede tem a espessura cheia, sem recorte escondido.

use modelo::{PontoPlanta, poligono_simples};

use super::forma::{ANGULO_MAXIMO_DA_PONTA_GRAUS, Retangulo, retangulo_de_pontas_em_angulo};
use super::geom::{TOLERANCIA_MM, proximo};
use super::tipos::{MotivoReferencia, PontaDaParede};

/// Pontos do contorno de uma parede (sem os repetidos) até os quais ele é analisado. Conferir que o
/// contorno não se cruza custa o quadrado dos pontos, e a conversão não para no meio de uma parede. O
/// maior contorno dos projetos medidos está em `docs/leitor-ifc-conversao.md`.
const PONTOS_MAXIMOS_DO_CONTORNO: usize = 256;

/// O que o contorno da parede dá.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct PontasLidas {
    /// O retângulo da parede. Cada ponta vai até o ponto mais distante; a que é um corte oblíquo
    /// simples, até o meio dela, como em `retangulo_de_pontas_em_angulo`.
    pub retangulo: Retangulo,
    /// Alguma ponta é um corte oblíquo simples: o eixo é o da linha do meio.
    pub em_angulo: bool,
    /// `None` se nenhuma ponta tem degrau.
    pub simplificada: Option<PontasSimplificadas>,
}

/// As pontas de uma parede em que ao menos uma tem degrau.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct PontasSimplificadas {
    /// A ponta de menor X e a de maior X.
    pub pontas: [PontaDaParede; 2],
    /// Comprimento do trecho entre as duas pontas em que a parede tem a espessura cheia, em mm.
    pub trecho_cheio: f64,
}

/// Uma ponta do contorno, de uma face à outra.
struct Ponta {
    /// Ponto mais distante do meio da parede.
    fora: f64,
    /// Onde a espessura cheia começa.
    dentro: f64,
    /// X em que a ponta encontra cada face: a de menor Y e a de maior Y.
    nas_faces: [f64; 2],
    /// Os dois cantos, se a ponta é uma linha só de uma face à outra.
    cantos: Option<([f64; 3], [f64; 3])>,
}

/// Lê o contorno (no referencial em que o comprimento é o X) de uma parede de faces paralelas, com degrau,
/// corte ou ponto a mais. Quem chama já tentou o retângulo e o trapézio de quatro pontos.
pub(super) fn ler_pontas(contorno: &[[f64; 3]]) -> Result<PontasLidas, MotivoReferencia> {
    let pontos = sem_repetidos(contorno)?;
    let extremo = |k: usize| {
        pontos
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
                (lo.min(p[k]), hi.max(p[k]))
            })
    };
    let ((z0, z1), (y0, y1)) = (extremo(2), extremo(1));
    if !proximo(z0, z1) {
        return Err(MotivoReferencia::PlanoDoPerfilInclinado);
    }
    let planta: Vec<PontoPlanta> = pontos
        .iter()
        .map(|p| PontoPlanta::novo(p[0], p[1]))
        .collect();
    if let Err(defeito) = poligono_simples(&planta) {
        return Err(MotivoReferencia::ContornoNaoSimples(format!("{defeito:?}")));
    }
    let espessura = y1 - y0;
    // Abaixo disso um ponto estaria nas duas faces ao mesmo tempo.
    if espessura <= 2.0 * TOLERANCIA_MM {
        return Err(MotivoReferencia::DimensaoNula);
    }
    let (esquerda, direita) = pontas(&pontos, y0, y1)?;
    // As duas pontas em linha: é o retângulo ou o trapézio de sempre, com pontos a mais no meio das
    // arestas. Vale a regra de sempre, com os limites dela.
    if let (Some((a, b)), Some((c, d))) = (esquerda.cantos, direita.cantos) {
        let reta = |p: &Ponta| (p.fora - p.dentro).abs() <= TOLERANCIA_MM;
        if reta(&esquerda) && reta(&direita) {
            return Ok(PontasLidas {
                retangulo: Retangulo {
                    x0: esquerda.fora,
                    x1: direita.fora,
                    y0,
                    y1,
                },
                em_angulo: false,
                simplificada: None,
            });
        }
        return retangulo_de_pontas_em_angulo(&[a, b, c, d])
            .map(|retangulo| PontasLidas {
                retangulo,
                em_angulo: true,
                simplificada: None,
            })
            .ok_or(MotivoReferencia::PerfilNaoRetangular);
    }
    // Sem um trecho do meio com a espessura cheia, não há parede reta a que o degrau pertença.
    let trecho_cheio = direita.dentro - esquerda.dentro;
    if trecho_cheio <= TOLERANCIA_MM {
        return Err(MotivoReferencia::RecorteForaDasPontas);
    }
    let limite_do_corte = espessura * ANGULO_MAXIMO_DA_PONTA_GRAUS.to_radians().tan();
    // Fim da parede naquela ponta e a forma dela.
    let ler = |p: &Ponta| -> Result<(f64, PontaDaParede), MotivoReferencia> {
        let tamanho = (p.fora - p.dentro).abs();
        if tamanho <= TOLERANCIA_MM {
            return Ok((p.fora, PontaDaParede::Reta));
        }
        match p.cantos {
            Some(_) if tamanho <= limite_do_corte => {
                Ok(((p.fora + p.dentro) / 2.0, PontaDaParede::CorteObliquo))
            }
            Some(_) => Err(MotivoReferencia::PerfilNaoRetangular),
            None if tamanho <= espessura + TOLERANCIA_MM => {
                Ok((p.fora, PontaDaParede::Degrau(tamanho)))
            }
            None => Err(MotivoReferencia::DegrauMaiorQueAEspessura),
        }
    };
    // Com um corte oblíquo, vale também a regra do trapézio: cada face tem pelo menos a espessura. O
    // comprimento não precisa de conta própria, porque nunca é menor que a média das duas faces.
    let face_curta = (0..2).any(|f| direita.nas_faces[f] - esquerda.nas_faces[f] < espessura);
    match (ler(&esquerda), ler(&direita)) {
        (Ok((_, inicio)), Ok((_, fim)))
            if face_curta && [inicio, fim].contains(&PontaDaParede::CorteObliquo) =>
        {
            Err(MotivoReferencia::PerfilNaoRetangular)
        }
        (Ok((x0, inicio)), Ok((x1, fim))) => Ok(PontasLidas {
            retangulo: Retangulo { x0, x1, y0, y1 },
            em_angulo: [inicio, fim].contains(&PontaDaParede::CorteObliquo),
            simplificada: Some(PontasSimplificadas {
                pontas: [inicio, fim],
                trecho_cheio,
            }),
        }),
        // Passa da espessura dos dois lados: a espessura cheia é só um ressalto no meio da parede.
        (
            Err(MotivoReferencia::DegrauMaiorQueAEspessura),
            Err(MotivoReferencia::DegrauMaiorQueAEspessura),
        ) => Err(MotivoReferencia::RecorteForaDasPontas),
        (Err(motivo), _) | (_, Err(motivo)) => Err(motivo),
    }
}

/// O contorno sem ponto repetido em seguida (0,1 mm do último que ficou), até o teto de pontos.
fn sem_repetidos(contorno: &[[f64; 3]]) -> Result<Vec<[f64; 3]>, MotivoReferencia> {
    let repetido = |a: &[f64; 3], b: &[f64; 3]| proximo(a[0], b[0]) && proximo(a[1], b[1]);
    let mut pontos: Vec<[f64; 3]> = Vec::new();
    for p in contorno {
        if pontos.last().is_some_and(|u| repetido(u, p)) {
            continue;
        }
        if pontos.len() == PONTOS_MAXIMOS_DO_CONTORNO {
            return Err(MotivoReferencia::PolilinhaComPontosDemais);
        }
        pontos.push(*p);
    }
    while pontos.len() > 1 && repetido(&pontos[0], &pontos[pontos.len() - 1]) {
        pontos.pop();
    }
    Ok(pontos)
}

/// As duas pontas de um contorno simples de faces em `y0` e `y1`: a de menor X e a de maior X.
fn pontas(pontos: &[[f64; 3]], y0: f64, y1: f64) -> Result<(Ponta, Ponta), MotivoReferencia> {
    let n = pontos.len();
    // Em qual face o ponto está, se em alguma.
    let face = |i: usize| {
        let y = pontos[i % n][1];
        if proximo(y, y0) {
            Some(0)
        } else if proximo(y, y1) {
            Some(1)
        } else {
            None
        }
    };
    // Cada passagem do contorno por uma face: o primeiro e o último ponto seguidos nela.
    let passagens: Vec<(usize, usize)> = (0..n)
        .filter(|&i| face(i).is_some() && face(i) != face(i + n - 1))
        .map(|i| (i, (i..).find(|&j| face(j + 1) != face(i)).unwrap_or(i)))
        .collect();
    let x = |i: usize| pontos[i % n][0];
    let tem_a_face = |f| {
        passagens
            .iter()
            .any(|&(de, ate)| face(de) == Some(f) && !proximo(x(de), x(ate)))
    };
    if !(tem_a_face(0) && tem_a_face(1)) {
        return Err(MotivoReferencia::FacesNaoParalelas);
    }
    // Volta a uma face depois de sair dela: há um recorte nessa face.
    let [(a, fim_a), (b, fim_b)] = passagens[..] else {
        return Err(MotivoReferencia::RecorteForaDasPontas);
    };
    // Do fim de uma face ao começo da outra.
    let p = ponta(pontos, fim_a, b, x(fim_a) > x(a))?;
    let q = ponta(pontos, fim_b, a + n, x(fim_a) < x(a))?;
    Ok(if x(fim_a) > x(a) { (q, p) } else { (p, q) })
}

/// A ponta que vai do ponto `de` ao ponto `ate` do contorno (`ate` pode passar da última posição).
/// `direita`: é a ponta de maior X.
fn ponta(
    pontos: &[[f64; 3]],
    de: usize,
    ate: usize,
    direita: bool,
) -> Result<Ponta, MotivoReferencia> {
    let n = pontos.len();
    let (a, b) = (pontos[de % n], pontos[ate % n]);
    let sobe = if b[1] > a[1] { 1.0 } else { -1.0 };
    let (mut menor, mut maior) = (f64::INFINITY, f64::NEG_INFINITY);
    // O quanto já se atravessou da espessura: a ponta não pode voltar.
    let mut avanco = f64::NEG_INFINITY;
    let mut em_linha = true;
    for i in de..=ate {
        let p = pontos[i % n];
        let y = p[1] * sobe;
        if y < avanco - TOLERANCIA_MM {
            return Err(MotivoReferencia::RecorteForaDasPontas);
        }
        avanco = avanco.max(y);
        (menor, maior) = (menor.min(p[0]), maior.max(p[0]));
        em_linha &= proximo(p[0], a[0] + (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]));
    }
    let (fora, dentro) = if direita {
        (maior, menor)
    } else {
        (menor, maior)
    };
    Ok(Ponta {
        fora,
        dentro,
        nas_faces: if sobe > 0.0 {
            [a[0], b[0]]
        } else {
            [b[0], a[0]]
        },
        cantos: em_linha.then_some((a, b)),
    })
}

#[cfg(test)]
mod testes {
    use super::*;
    use MotivoReferencia::*;
    use PontaDaParede::*;

    fn ler(pontos: &[(f64, f64)]) -> Result<PontasLidas, MotivoReferencia> {
        let pontos: Vec<[f64; 3]> = pontos.iter().map(|&(x, y)| [x, y, 0.0]).collect();
        // A volta e o ponto de partida não importam: o arquivo escolhe os dois.
        let ler_pontas = |p: &[[f64; 3]]| {
            ler_pontas(p).map_err(|motivo| match motivo {
                // O texto do defeito numera as arestas.
                ContornoNaoSimples(_) => ContornoNaoSimples(String::new()),
                outro => outro,
            })
        };
        let resultado = ler_pontas(&pontos);
        for k in 0..pontos.len() {
            let mut outra = pontos.clone();
            outra.rotate_left(k);
            assert_eq!(ler_pontas(&outra), resultado, "a partir do ponto {k}");
            outra.reverse();
            assert_eq!(ler_pontas(&outra), resultado, "ao contrário, ponto {k}");
        }
        // A mesma parede espelhada (x vira -x): as regras valem igual nas duas pontas.
        let espelho: Vec<[f64; 3]> = pontos.iter().map(|p| [-p[0], p[1], p[2]]).collect();
        let esperado = resultado.as_ref().ok().map(|p| PontasLidas {
            retangulo: Retangulo {
                x0: -p.retangulo.x1,
                x1: -p.retangulo.x0,
                y0: p.retangulo.y0,
                y1: p.retangulo.y1,
            },
            em_angulo: p.em_angulo,
            simplificada: p.simplificada.as_ref().map(|s| PontasSimplificadas {
                pontas: [s.pontas[1], s.pontas[0]],
                trecho_cheio: s.trecho_cheio,
            }),
        });
        assert_eq!(ler_pontas(&espelho).ok(), esperado, "espelhada");
        resultado
    }

    /// `(x0, x1, degraus)` de uma parede de faces em y = 0 e y = 200.
    fn aceita(pontos: &[(f64, f64)]) -> (f64, f64, Option<[f64; 2]>) {
        let p = ler(pontos).expect("aceita");
        assert_eq!((p.retangulo.y0, p.retangulo.y1), (0.0, 200.0));
        let degraus = p
            .simplificada
            .map(|s| s.pontas.map(PontaDaParede::degrau_mm));
        (p.retangulo.x0, p.retangulo.x1, degraus)
    }

    /// Parede de 0 a 3.000 mm com a camada de baixo (50 mm) `degrau` mais curta no fim.
    fn um_degrau(degrau: f64) -> [(f64, f64); 6] {
        [
            (0.0, 0.0),
            (3000.0 - degrau, 0.0),
            (3000.0 - degrau, 50.0),
            (3000.0, 50.0),
            (3000.0, 200.0),
            (0.0, 200.0),
        ]
    }

    #[test]
    fn vai_ate_o_ponto_mais_distante_da_ponta() {
        assert_eq!(aceita(&um_degrau(120.0)), (0.0, 3000.0, Some([0.0, 120.0])));
        // As duas pontas, com degraus diferentes.
        let duas = [
            (30.0, 0.0),
            (2880.0, 0.0),
            (2880.0, 50.0),
            (3000.0, 50.0),
            (3000.0, 200.0),
            (0.0, 200.0),
            (0.0, 50.0),
            (30.0, 50.0),
        ];
        assert_eq!(aceita(&duas), (0.0, 3000.0, Some([30.0, 120.0])));
    }

    #[test]
    fn a_camada_do_meio_pode_ser_a_mais_comprida_ou_a_mais_curta() {
        let meio = |x: f64| {
            [
                (0.0, 0.0),
                (3000.0, 0.0),
                (3000.0, 50.0),
                (x, 50.0),
                (x, 150.0),
                (3000.0, 150.0),
                (3000.0, 200.0),
                (0.0, 200.0),
            ]
        };
        assert_eq!(aceita(&meio(3090.0)), (0.0, 3090.0, Some([0.0, 90.0])));
        // Mais curta: as faces já vão até o fim, e o degrau é o fundo do rebaixo.
        assert_eq!(aceita(&meio(2910.0)), (0.0, 3000.0, Some([0.0, 90.0])));
    }

    #[test]
    fn o_limite_e_uma_espessura() {
        assert_eq!(aceita(&um_degrau(200.0)), (0.0, 3000.0, Some([0.0, 200.0])));
        assert_eq!(ler(&um_degrau(200.2)), Err(DegrauMaiorQueAEspessura));
        assert_eq!(ler(&um_degrau(1500.0)), Err(DegrauMaiorQueAEspessura));
    }

    #[test]
    fn precisa_de_um_trecho_do_meio_com_a_espessura_cheia() {
        let curta = |inicio_da_face: f64| {
            [
                (0.0, 0.0),
                (150.0, 0.0),
                (150.0, 100.0),
                (300.0, 100.0),
                (300.0, 200.0),
                (inicio_da_face, 200.0),
                (inicio_da_face, 100.0),
                (0.0, 100.0),
            ]
        };
        assert_eq!(aceita(&curta(140.0)), (0.0, 300.0, Some([140.0, 150.0])));
        // As metades só se encostam, ou nem isso: não há espessura cheia em lugar nenhum.
        assert_eq!(ler(&curta(149.95)), Err(RecorteForaDasPontas));
        let em_z = [
            (0.0, 0.0),
            (150.0, 0.0),
            (150.0, 80.0),
            (300.0, 80.0),
            (300.0, 200.0),
            (160.0, 200.0),
            (160.0, 120.0),
            (0.0, 120.0),
        ];
        assert_eq!(ler(&em_z), Err(RecorteForaDasPontas));
    }

    #[test]
    fn recorte_no_meio_ou_perto_da_ponta_e_recusado() {
        // Reentrância numa face, no meio e a 50 mm da ponta.
        for x in [1000.0, 50.0] {
            let r = [
                (0.0, 0.0),
                (x, 0.0),
                (x, 30.0),
                (x + 100.0, 30.0),
                (x + 100.0, 0.0),
                (3000.0, 0.0),
                (3000.0, 200.0),
                (0.0, 200.0),
            ];
            assert_eq!(ler(&r), Err(RecorteForaDasPontas), "{x}");
        }
        // Ressalto no meio de uma face.
        let ressalto = [
            (0.0, 50.0),
            (1000.0, 50.0),
            (1000.0, 0.0),
            (1400.0, 0.0),
            (1400.0, 50.0),
            (3000.0, 50.0),
            (3000.0, 200.0),
            (0.0, 200.0),
        ];
        assert_eq!(ler(&ressalto), Err(RecorteForaDasPontas));
        // Rebaixo que entra por trás de uma camada, dentro da ponta: a camada termina em dois lugares.
        let gancho = [
            (0.0, 0.0),
            (3000.0, 0.0),
            (3000.0, 150.0),
            (2950.0, 150.0),
            (2950.0, 50.0),
            (2900.0, 50.0),
            (2900.0, 200.0),
            (0.0, 200.0),
        ];
        assert_eq!(ler(&gancho), Err(RecorteForaDasPontas));
    }

    #[test]
    fn faces_que_nao_sao_paralelas_sao_recusadas() {
        // Uma face 1 mm inclinada em 3 m.
        let cunha = [
            (0.0, 0.0),
            (2900.0, 0.0),
            (2900.0, 50.0),
            (3000.0, 50.0),
            (3000.0, 200.0),
            (0.0, 199.0),
        ];
        assert_eq!(ler(&cunha), Err(FacesNaoParalelas));
        // Arco facetado: 40 segmentos por lado.
        let mut arco: Vec<(f64, f64)> = Vec::new();
        for (raio, volta) in [(5000.0, false), (4800.0, true)] {
            for k in 0..=40 {
                let k = if volta { 40 - k } else { k };
                let a = (f64::from(k) - 20.0) * 0.01;
                arco.push((raio * a.sin(), raio * a.cos()));
            }
        }
        assert_eq!(ler(&arco), Err(FacesNaoParalelas));
    }

    #[test]
    fn contorno_que_se_cruza_ou_volta_sobre_si_e_recusado() {
        let cruzado = [
            (0.0, 0.0),
            (3000.0, 0.0),
            (3000.0, 50.0),
            (0.0, 200.0),
            (2900.0, 200.0),
            (0.0, 50.0),
        ];
        assert!(matches!(ler(&cruzado), Err(ContornoNaoSimples(_))));
        // Risco sem espessura que avança 100 mm além da ponta.
        let risco = [
            (0.0, 0.0),
            (3000.0, 0.0),
            (3000.0, 100.0),
            (3100.0, 100.0),
            (3000.0, 100.0),
            (3000.0, 200.0),
            (0.0, 200.0),
        ];
        assert!(matches!(ler(&risco), Err(ContornoNaoSimples(_))));
    }

    #[test]
    fn ponto_repetido_ou_no_meio_da_aresta_nao_muda_nada() {
        let limpo = aceita(&um_degrau(120.0));
        let sujo = [
            (0.0, 0.0),
            (0.0, 0.0),
            (1000.0, 0.0),
            (1000.05, 0.0),
            (2880.0, 0.0),
            (2880.0, 25.0),
            (2880.0, 50.0),
            (2950.0, 50.0),
            (3000.0, 50.0),
            (3000.0, 50.0),
            (3000.0, 120.0),
            (3000.0, 200.0),
            (1500.0, 200.0),
            (0.0, 200.0),
            (0.0, 90.0),
        ];
        assert_eq!(aceita(&sujo), limpo);
        // Retângulo com pontos no meio das arestas: não há degrau a relatar.
        let retangulo = [
            (0.0, 0.0),
            (1500.0, 0.0),
            (3000.0, 0.0),
            (3000.0, 100.0),
            (3000.0, 200.0),
            (0.0, 200.0),
        ];
        assert_eq!(aceita(&retangulo), (0.0, 3000.0, None));
    }

    #[test]
    fn corte_obliquo_simples_segue_a_regra_do_meio_da_ponta() {
        // Trapézio com um ponto no meio de uma ponta: o mesmo que o de quatro pontos.
        let trapezio = [
            (0.0, 0.0),
            (3000.0, 0.0),
            (2900.0, 100.0),
            (2800.0, 200.0),
            (200.0, 200.0),
        ];
        let p = ler(&trapezio).expect("trapézio");
        assert!(p.em_angulo && p.simplificada.is_none());
        assert_eq!((p.retangulo.x0, p.retangulo.x1), (100.0, 2900.0));
        // Uma ponta de cada: o corte vai até o meio dele, o degrau até o ponto mais distante.
        let mista = |corte: f64| {
            [
                (0.0, 0.0),
                (2880.0, 0.0),
                (2880.0, 50.0),
                (3000.0, 50.0),
                (3000.0, 200.0),
                (corte, 200.0),
            ]
        };
        let p = ler(&mista(300.0)).expect("mista");
        assert!(p.em_angulo);
        assert_eq!((p.retangulo.x0, p.retangulo.x1), (150.0, 3000.0));
        let pontas = [CorteObliquo, Degrau(120.0)];
        let trecho_cheio = 2580.0; // De 300 a 2.880.
        assert_eq!(
            p.simplificada,
            Some(PontasSimplificadas {
                pontas,
                trecho_cheio
            })
        );
        // Acima de 60° com a normal (346 mm), como no trapézio.
        assert_eq!(ler(&mista(347.0)), Err(PerfilNaoRetangular));
        // Cada face com pelo menos uma espessura, como no trapézio.
        let curta = |fim_da_face: f64| {
            [
                (0.0, 0.0),
                (fim_da_face, 0.0),
                (fim_da_face, 50.0),
                (390.0, 50.0),
                (390.0, 200.0),
                (100.0, 200.0),
            ]
        };
        assert_eq!(aceita(&curta(200.0)), (50.0, 390.0, Some([0.0, 190.0])));
        assert_eq!(ler(&curta(199.8)), Err(PerfilNaoRetangular));
        let curta_em_cima = |comeco_da_face: f64| {
            [
                (0.0, 0.0),
                (340.0, 0.0),
                (340.0, 50.0),
                (400.0, 50.0),
                (400.0, 200.0),
                (comeco_da_face, 200.0),
            ]
        };
        let (x0, x1, _) = aceita(&curta_em_cima(200.0));
        assert_eq!((x0, x1), (100.0, 400.0));
        assert_eq!(ler(&curta_em_cima(200.2)), Err(PerfilNaoRetangular));
        // Dois cortes paralelos sem trecho cheio nenhum: também é da regra do trapézio.
        let faixa = [(0.0, 0.0), (300.0, 0.0), (610.0, 200.0), (310.0, 200.0)];
        assert_eq!(ler(&faixa), Err(PerfilNaoRetangular));
    }

    /// Decisão registrada em `docs/leitor-ifc-conversao.md`: a ponta arredondada (facetada) e a em bico são
    /// degrau como os outros, e a parede vai reta até o ponto mais distante.
    #[test]
    fn ponta_arredondada_ou_em_bico_entra_como_degrau() {
        // Meia-volta de raio 100 mm em 16 segmentos.
        let mut redonda = vec![(0.0, 200.0), (0.0, 0.0)];
        for k in 0..=16 {
            let a = (f64::from(k) / 16.0 - 0.5) * std::f64::consts::PI;
            redonda.push((2900.0 + 100.0 * a.cos(), 100.0 + 100.0 * a.sin()));
        }
        let p = ler(&redonda).expect("redonda");
        assert!((p.retangulo.x1 - 3000.0).abs() < 1e-9 && !p.em_angulo);
        let s = p.simplificada.expect("simplificada");
        assert_eq!(s.pontas[0], Reta);
        assert!((s.pontas[1].degrau_mm() - 100.0).abs() < 1e-9, "{s:?}");
        assert!((s.trecho_cheio - 2900.0).abs() < 1e-9);

        let bico = |x: f64| {
            [
                (0.0, 0.0),
                (2900.0, 0.0),
                (x, 100.0),
                (2900.0, 200.0),
                (0.0, 200.0),
            ]
        };
        assert_eq!(aceita(&bico(3000.0)), (0.0, 3000.0, Some([0.0, 100.0])));
        // Vale o mesmo limite de uma espessura.
        assert_eq!(aceita(&bico(3100.0)), (0.0, 3100.0, Some([0.0, 200.0])));
        assert_eq!(ler(&bico(3100.2)), Err(DegrauMaiorQueAEspessura));
    }

    #[test]
    fn contorno_com_pontos_demais_para_antes_da_conta_cara() {
        // Escadinha de milhares de degraus dentro de uma espessura.
        let escada = |degraus: usize| {
            let mut v = vec![[0.0, 200.0, 0.0], [0.0, 0.0, 0.0]];
            for k in 0..degraus {
                let (x, y) = (2900.0 + 0.2 * k as f64, 200.0 * k as f64 / degraus as f64);
                v.push([x, y, 0.0]);
                v.push([x, y + 200.0 / degraus as f64, 0.0]);
            }
            v
        };
        assert!(ler_pontas(&escada(100)).is_ok());
        assert_eq!(ler_pontas(&escada(2400)), Err(PolilinhaComPontosDemais));
        // Milhares de pontos repetidos não contam.
        let mut repetido = vec![[0.0, 0.0, 0.0]; 5000];
        repetido.extend(um_degrau(120.0).map(|(x, y)| [x, y, 0.0]));
        assert!(ler_pontas(&repetido).is_ok());
    }

    #[test]
    fn vazio_fino_e_inclinado_sao_recusados() {
        assert!(ler_pontas(&[]).is_err());
        assert!(ler_pontas(&[[0.0; 3]; 7]).is_err());
        let fina: Vec<[f64; 3]> = um_degrau(0.05)
            .iter()
            .map(|&(x, y)| [x, y / 1000.0, 0.0])
            .collect();
        assert_eq!(ler_pontas(&fina), Err(DimensaoNula));
        let mut inclinado: Vec<[f64; 3]> =
            um_degrau(100.0).iter().map(|&(x, y)| [x, y, 0.0]).collect();
        inclinado[0][2] = 5.0;
        assert_eq!(ler_pontas(&inclinado), Err(PlanoDoPerfilInclinado));
    }
}
