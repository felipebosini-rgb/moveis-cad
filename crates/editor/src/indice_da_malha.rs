//! Índice de blocos da malha para a atração da fita (`fita::achar_snap_em`).
//!
//! Numa malha com milhões de triângulos, cada movimento do mouse testava todos os itens. Aqui os
//! itens (triângulos, vértices e arestas, na ordem da própria malha) são agrupados em blocos de
//! [`ITENS_POR_BLOCO`] seguidos, e os blocos em grupos de [`BLOCOS_POR_GRUPO`] seguidos. Cada bloco
//! e cada grupo guarda a caixa que cobre os pontos dos seus itens. Os filtros (raio e tela) só
//! podam: quem confere cada item continua sendo a fita, então o resultado é o mesmo.

use std::collections::BTreeMap;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use vista3d::matematica::{Caixa3, V3};
use vista3d::{MalhaMundo, Raio};

use crate::fita::{FOLGA_DA_BARRA, Projetor, raio_caixa};

/// Caixa alinhada aos eixos: (mínimo, máximo), em mm.
pub(crate) type Caixa = (V3, V3);

/// Índice de cada objeto grande da cena, pelo id do `ObjetoVista`.
pub(crate) type IndicesDaCena = BTreeMap<u32, Arc<IndiceDaMalha>>;

/// Itens por bloco (o último bloco pode ter menos).
pub(crate) const ITENS_POR_BLOCO: usize = 256;
/// Blocos por grupo.
pub(crate) const BLOCOS_POR_GRUPO: usize = 32;
/// Objetos com mais triângulos que isto ganham índice; os menores seguem a conta de sempre.
pub(crate) const TRIANGULOS_PARA_INDICE: usize = 20_000;
/// Folga absoluta, em mm, dos testes do raio e da tela: cobre o erro de ponto flutuante.
const FOLGA_EXTRA_MM: f64 = 0.01;

/// Os blocos de um tipo de item (triângulo, vértice ou aresta) de uma malha.
#[derive(Debug)]
pub(crate) struct Blocos {
    total: usize,
    blocos: Vec<Caixa>,
    grupos: Vec<Caixa>,
}

/// O índice de uma malha: um [`Blocos`] para cada tipo de item.
#[derive(Debug)]
pub(crate) struct IndiceDaMalha {
    triangulos: Blocos,
    posicoes: Blocos,
    arestas: Blocos,
}

impl IndiceDaMalha {
    /// Monta o índice da malha, em uma passada por cada tipo de item.
    pub(crate) fn montar(malha: &MalhaMundo) -> IndiceDaMalha {
        IndiceDaMalha {
            triangulos: Blocos::montar(malha.triangulos.len(), |i| {
                caixa_de(malha.vertices_do_triangulo(i))
            }),
            posicoes: Blocos::montar(malha.posicoes.len(), |i| {
                (malha.posicoes[i], malha.posicoes[i])
            }),
            arestas: Blocos::montar(malha.arestas.len(), |i| {
                let [a, b] = malha.arestas[i];
                caixa_de([malha.posicoes[a as usize], malha.posicoes[b as usize]])
            }),
        }
    }

    pub(crate) fn triangulos(&self) -> &Blocos {
        &self.triangulos
    }

    pub(crate) fn posicoes(&self) -> &Blocos {
        &self.posicoes
    }

    pub(crate) fn arestas(&self) -> &Blocos {
        &self.arestas
    }
}

impl Blocos {
    /// Agrupa `total` itens; `caixa_do_item(i)` é a caixa dos pontos do item `i`.
    fn montar(total: usize, caixa_do_item: impl Fn(usize) -> Caixa) -> Blocos {
        let blocos: Vec<Caixa> = (0..total)
            .step_by(ITENS_POR_BLOCO)
            .map(|inicio| {
                let fim = (inicio + ITENS_POR_BLOCO).min(total);
                caixa_de((inicio..fim).flat_map(|i| {
                    let (min, max) = caixa_do_item(i);
                    [min, max]
                }))
            })
            .collect();
        let grupos = blocos
            .chunks(BLOCOS_POR_GRUPO)
            .map(|g| g[1..].iter().fold(g[0], |a, b| uniao(a, *b)))
            .collect();
        Blocos {
            total,
            blocos,
            grupos,
        }
    }

    /// As faixas de itens (em ordem crescente) dos blocos que `passa` deixa. Testa-se o grupo antes
    /// dos blocos dele. Sem itens, nenhuma faixa.
    pub(crate) fn faixas<'a>(
        &'a self,
        passa: impl Fn(&Caixa) -> bool + 'a,
    ) -> impl Iterator<Item = Range<usize>> + 'a {
        let passa = Rc::new(passa);
        self.grupos
            .iter()
            .enumerate()
            .filter({
                let passa = Rc::clone(&passa);
                move |(_, g)| passa(g)
            })
            .flat_map(move |(gi, _)| {
                let passa = Rc::clone(&passa);
                let fim = ((gi + 1) * BLOCOS_POR_GRUPO).min(self.blocos.len());
                (gi * BLOCOS_POR_GRUPO..fim)
                    .filter(move |&bi| passa(&self.blocos[bi]))
                    .map(move |bi| self.faixa(bi))
            })
    }

    /// Os itens do bloco `bi`.
    fn faixa(&self, bi: usize) -> Range<usize> {
        let inicio = bi * ITENS_POR_BLOCO;
        inicio..(inicio + ITENS_POR_BLOCO).min(self.total)
    }
}

/// As faixas a testar: com índice, as dos blocos que `passa` deixa; sem, uma só, com os `total` itens.
pub(crate) fn faixas_de<'a>(
    blocos: Option<&'a Blocos>,
    total: usize,
    passa: impl Fn(&Caixa) -> bool + 'a,
) -> Box<dyn Iterator<Item = Range<usize>> + 'a> {
    match blocos {
        Some(b) => Box::new(b.faixas(passa)),
        None => Box::new(std::iter::once(0..total)),
    }
}

/// O índice do objeto `id`, se ele tem um.
pub(crate) fn indice_do_objeto(indices: &IndicesDaCena, id: u32) -> Option<&IndiceDaMalha> {
    indices.get(&id).map(|i| &**i)
}

/// A distância ao longo do raio em que ele entra na caixa, já com a folga do teste (`folga`, mais a da
/// barra da face sobre o maior lado da caixa e 0,01 mm). `None` se o raio não a atravessa.
pub(crate) fn entrada_do_raio(raio: &Raio, c: &Caixa, folga: f64) -> Option<f64> {
    let maior = (0..3).map(|i| c.1[i] - c.0[i]).fold(0.0, f64::max);
    let m = folga + 2.0 * FOLGA_DA_BARRA * maior + FOLGA_EXTRA_MM;
    raio_caixa(raio, c.0.map(|v| v - m), c.1.map(|v| v + m))
}

/// Os oito cantos da caixa.
pub(crate) fn cantos_da(c: &Caixa) -> [V3; 8] {
    Caixa3 { min: c.0, max: c.1 }.cantos()
}

/// Algum canto de `cantos` cai a `tol + 0,01` px do cursor. Se algum canto está atrás da câmera (não
/// tem pixel), não dá para podar e vale `true`.
pub(crate) fn cantos_perto_do_cursor(
    proj: &Projetor,
    cantos: [V3; 8],
    cursor: (f64, f64),
    tol: f64,
) -> bool {
    let mut r: Option<(f64, f64, f64, f64)> = None;
    let mut algum_atras = false;
    for c in cantos {
        match proj.px(c) {
            Some((x, y)) => {
                r = Some(match r {
                    None => (x, y, x, y),
                    Some((a, b, c2, d)) => (a.min(x), b.min(y), c2.max(x), d.max(y)),
                });
            }
            None => algum_atras = true,
        }
    }
    if algum_atras {
        // Caixa que cruza o plano da câmera: não dá para descartar.
        return true;
    }
    let tol = tol + FOLGA_EXTRA_MM;
    r.is_some_and(|(x0, y0, x1, y1)| {
        cursor.0 >= x0 - tol && cursor.0 <= x1 + tol && cursor.1 >= y0 - tol && cursor.1 <= y1 + tol
    })
}

/// A caixa que cobre os pontos.
fn caixa_de(pontos: impl IntoIterator<Item = V3>) -> Caixa {
    let c = Caixa3::de_pontos(pontos);
    (c.min, c.max)
}

/// A menor caixa que cobre as duas.
fn uniao(a: Caixa, b: Caixa) -> Caixa {
    let c = Caixa3 { min: a.0, max: a.1 }.uniao(Caixa3 { min: b.0, max: b.1 });
    (c.min, c.max)
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::fita::{ContextoSnap, TipoSnap, achar_snap_em};
    use modelo::{Id, Projecao};
    use std::time::Instant;
    use vista3d::matematica::distancia;
    use vista3d::{
        CameraVista, CenaVista, MalhaMundo, ObjetoVista, PlanoDeCorte, ReferenciaObjeto,
    };

    /// Sorteio de semente fixa (xorshift), como em `tests/grupo_fechado_escolha.rs`.
    struct Sorteio(u64);

    impl Sorteio {
        fn prox(&mut self) -> f64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 11) as f64 / (1u64 << 53) as f64
        }
    }

    const LARGURA: f64 = 1280.0;
    const ALTURA: f64 = 800.0;

    fn referencia() -> ReferenciaObjeto {
        ReferenciaObjeto::Decoracao { malha: Id::novo() }
    }

    /// Uma esfera de raio 100 mm com `n` fatias e `k` gomos por centro: `2 × n × k` triângulos cada.
    fn esferas_em(centros: &[V3], n: u32, k: u32) -> MalhaMundo {
        let mut m = MalhaMundo::default();
        for [cx, cy, cz] in centros.iter().copied() {
            let base = m.posicoes.len() as u32;
            for i in 0..=n {
                for j in 0..k {
                    let t = std::f64::consts::PI * i as f64 / n as f64;
                    let f = std::f64::consts::TAU * j as f64 / k as f64;
                    m.posicoes.push([
                        cx + 100.0 * t.sin() * f.cos(),
                        cy + 100.0 * t.sin() * f.sin(),
                        cz + 100.0 * t.cos(),
                    ]);
                }
            }
            for i in 0..n {
                for j in 0..k {
                    let a = base + i * k + j;
                    let c = base + i * k + (j + 1) % k;
                    m.triangulos.push([a, a + k, c]);
                    m.triangulos.push([c, a + k, c + k]);
                    if i % 4 == 0 {
                        m.arestas.push([a, c]);
                    }
                }
            }
        }
        m.cores = vec![[200, 200, 200, 255]; m.triangulos.len()];
        m
    }

    /// 40 esferas (20 480 triângulos), um chão de triângulos de 5 m com um degenerado, e uma placa
    /// que esconde parte da primeira fila de esferas.
    fn cena_de_teste() -> CenaVista {
        let centros: Vec<V3> = (0..40)
            .map(|b| [(b % 8) as f64 * 300.0, (b / 8) as f64 * 300.0, 0.0])
            .collect();
        let mut c = CenaVista::vazia();
        c.adicionar(referencia(), "esferas".into(), esferas_em(&centros, 16, 16));
        let chao = MalhaMundo {
            posicoes: vec![
                [-2500.0, -2500.0, -300.0],
                [2500.0, -2500.0, -300.0],
                [2500.0, 2500.0, -300.0],
                [-2500.0, 2500.0, -300.0],
            ],
            triangulos: vec![[0, 1, 2], [0, 2, 3], [0, 0, 0]],
            cores: vec![[120, 120, 120, 255]; 3],
            arestas: vec![[0, 1], [1, 2], [2, 3], [3, 0]],
            ..Default::default()
        };
        c.adicionar(referencia(), "chao".into(), chao);
        let placa = MalhaMundo {
            posicoes: vec![
                [-200.0, -150.0, -200.0],
                [2400.0, -150.0, -200.0],
                [2400.0, -150.0, 300.0],
                [-200.0, -150.0, 300.0],
            ],
            triangulos: vec![[0, 1, 2], [0, 2, 3]],
            cores: vec![[180, 60, 60, 255]; 2],
            arestas: vec![[0, 1], [1, 2], [2, 3], [3, 0]],
            ..Default::default()
        };
        c.adicionar(referencia(), "placa".into(), placa);
        c
    }

    /// Perspectiva de fora, paralela de fora e perspectiva de dentro da malha (olho no centro da
    /// primeira esfera, com canto da caixa atrás da câmera).
    fn cameras() -> Vec<CameraVista> {
        let perspectiva = |olho: V3| CameraVista {
            olho,
            alvo: [1000.0, 600.0, 0.0],
            cima: [0.0, 0.0, 1.0],
            projecao: Projecao::Perspectiva {
                campo_de_visao: 45.0,
            },
            perto: 10.0,
            longe: 100_000.0,
        };
        vec![
            perspectiva([-1000.0, -1500.0, 1200.0]),
            CameraVista {
                olho: [-1000.0, -1500.0, 1200.0],
                alvo: [1000.0, 600.0, 0.0],
                cima: [0.0, 0.0, 1.0],
                projecao: Projecao::Ortogonal { altura: 2000.0 },
                perto: -10_000.0,
                longe: 20_000.0,
            },
            perspectiva([0.0, 0.0, 0.0]),
        ]
    }

    fn px(cam: &CameraVista, p: V3) -> Option<(f64, f64)> {
        let vp = cam.matriz_visao_projecao(LARGURA / ALTURA);
        vista3d::projetar_com(&vp, p, LARGURA, ALTURA).map(|(x, y, _)| (x, y))
    }

    #[test]
    fn com_e_sem_indice_o_snap_e_igual() {
        let cena = cena_de_teste();
        let indices: IndicesDaCena = cena
            .objetos
            .iter()
            .map(|o| (o.id, Arc::new(IndiceDaMalha::montar(&o.malha))))
            .collect();
        let vazio = IndicesDaCena::new();
        let cams = cameras();
        let mut sorteio = Sorteio(0x9E37_79B9_7F4A_7C15);
        let (mut vertices, mut faces) = (0, 0);
        // 720 cursores: 30 em cada uma das 24 combinações (câmera × corte × filtro × origem).
        for i in 0..720usize {
            let cam = &cams[i % 3];
            let origem = if (i / 12) % 2 == 0 {
                None
            } else {
                Some([300.0, 300.0, 0.0])
            };
            let filtro: Option<u32> = if (i / 6) % 2 == 0 { None } else { Some(1) };
            let aceita = |o: &ObjetoVista| filtro.is_none_or(|id| o.id == id);
            let cursor = if i % 4 == 0 {
                (sorteio.prox() * LARGURA, sorteio.prox() * ALTURA)
            } else {
                let o = &cena.objetos[(sorteio.prox() * 3.0) as usize % 3];
                let n = o.malha.posicoes.len();
                let k = (sorteio.prox() * n as f64) as usize % n;
                match px(cam, o.malha.posicoes[k]) {
                    Some((x, y)) => (
                        x + sorteio.prox() * 6.0 - 3.0,
                        y + sorteio.prox() * 6.0 - 3.0,
                    ),
                    None => (sorteio.prox() * LARGURA, sorteio.prox() * ALTURA),
                }
            };
            let corte = if (i / 3) % 2 == 0 {
                None
            } else {
                Some(PlanoDeCorte::horizontal(50.0))
            };
            let ctx = ContextoSnap {
                cena: &cena,
                camera: cam,
                largura: LARGURA,
                altura: ALTURA,
                tolerancia_px: 12.0,
                origem_eixos: origem,
                corte,
            };
            let sem = achar_snap_em(&ctx, cursor, &aceita, &vazio);
            let com = achar_snap_em(&ctx, cursor, &aceita, &indices);
            assert_eq!(
                sem.map(|s| (s.ponto, s.tipo, s.distancia_px)),
                com.map(|s| (s.ponto, s.tipo, s.distancia_px)),
                "cursor {i} {cursor:?}: o índice mudou o resultado"
            );
            if let Some(s) = com {
                match s.tipo {
                    TipoSnap::PontoFinal | TipoSnap::PontoMedio | TipoSnap::Aresta => vertices += 1,
                    TipoSnap::Face => faces += 1,
                    _ => {}
                }
            }
        }
        assert!(
            vertices >= 30 && faces >= 30,
            "poucos acertos para a comparação provar algo: {vertices} vértice/aresta, {faces} face"
        );
    }

    #[test]
    fn faixas_cobrem_tudo_sem_repetir() {
        for total in [0usize, 1, 255, 256, 257, 8193] {
            let b = Blocos::montar(total, |i| ([i as f64; 3], [i as f64; 3]));
            let itens: Vec<usize> = b.faixas(|_| true).flatten().collect();
            assert_eq!(itens, (0..total).collect::<Vec<_>>(), "total {total}");
        }
    }

    #[test]
    #[cfg_attr(
        debug_assertions,
        ignore = "rodada diária: tempo da atração em malha grande, em release"
    )]
    fn malha_de_4_milhoes_de_triangulos_atrai_em_ate_50_ms() {
        let centros: Vec<V3> = (0..1000u32)
            .map(|b| {
                [
                    (b % 20) as f64 * 300.0,
                    ((b / 20) % 10) as f64 * 300.0,
                    (b / 200) as f64 * 300.0,
                ]
            })
            .collect();
        let malha = esferas_em(&centros, 32, 68);
        println!("triângulos {}", malha.triangulos.len());
        let mut cena = CenaVista::vazia();
        cena.adicionar(referencia(), "malha".into(), malha);
        let t = Instant::now();
        let indice = IndiceDaMalha::montar(&cena.objetos[0].malha);
        let montar = t.elapsed();
        println!("montar: {montar:?}");
        assert!(montar.as_secs_f64() <= 1.0, "montar {montar:?}");
        let indices: IndicesDaCena = [(1u32, Arc::new(indice))].into_iter().collect();
        let cam = CameraVista {
            olho: [-3000.0, -5000.0, 4000.0],
            alvo: [3000.0, 1500.0, 600.0],
            cima: [0.0, 0.0, 1.0],
            projecao: Projecao::Perspectiva {
                campo_de_visao: 45.0,
            },
            perto: 10.0,
            longe: 100_000.0,
        };
        let ctx = ContextoSnap {
            cena: &cena,
            camera: &cam,
            largura: LARGURA,
            altura: ALTURA,
            tolerancia_px: 12.0,
            origem_eixos: None,
            corte: None,
        };
        for c in [
            (640.0, 400.0),
            (500.0, 380.0),
            (760.0, 430.0),
            (700.0, 300.0),
            (20.0, 20.0),
        ] {
            let t = Instant::now();
            let s = achar_snap_em(&ctx, c, &|_| true, &indices);
            let dt = t.elapsed();
            println!("{c:?} {dt:?} {:?}", s.map(|s| s.tipo));
            assert!(dt.as_secs_f64() <= 0.05, "cursor {c:?} levou {dt:?}");
        }
    }

    #[test]
    fn a_caixa_de_cada_bloco_cobre_os_seus_itens() {
        let mut malha = esferas_em(&[[0.0, 0.0, 0.0], [300.0, 0.0, 0.0]], 16, 16);
        malha.triangulos.truncate(1000);
        // Um item isolado e longe no fim de cada tipo: a caixa do último bloco tem de cobri-lo.
        malha.posicoes.push([9000.0, 9000.0, 9000.0]);
        let fora = (malha.posicoes.len() - 1) as u32;
        malha.triangulos.push([fora, fora, fora]);
        malha.arestas.push([0, fora]);
        let idx = IndiceDaMalha::montar(&malha);
        let cobre = |c: &Caixa, p: &V3| (0..3).all(|k| c.0[k] <= p[k] && p[k] <= c.1[k]);
        for i in 0..malha.triangulos.len() {
            let c = &idx.triangulos.blocos[i / ITENS_POR_BLOCO];
            assert!(
                malha.vertices_do_triangulo(i).iter().all(|p| cobre(c, p)),
                "triângulo {i}"
            );
        }
        for (i, p) in malha.posicoes.iter().enumerate() {
            let c = &idx.posicoes.blocos[i / ITENS_POR_BLOCO];
            assert!(cobre(c, p), "vértice {i}");
        }
        for (i, [a, b]) in malha.arestas.iter().copied().enumerate() {
            let c = &idx.arestas.blocos[i / ITENS_POR_BLOCO];
            let (pa, pb) = (malha.posicoes[a as usize], malha.posicoes[b as usize]);
            assert!(cobre(c, &pa) && cobre(c, &pb), "aresta {i}");
        }
        // Cada grupo cobre os seus blocos.
        for (b, caixa) in idx.triangulos.blocos.iter().enumerate() {
            let g = &idx.triangulos.grupos[b / BLOCOS_POR_GRUPO];
            assert!(
                cobre(g, &caixa.0) && cobre(g, &caixa.1),
                "bloco {b} fora do grupo"
            );
        }
    }

    /// Uma grade plana de 101 × 101 quadrados (20 402 triângulos), em OBJ, com lado de 10 mm.
    fn grade_obj() -> String {
        let n = 102usize;
        let mut s = String::new();
        for j in 0..n {
            for i in 0..n {
                s += &format!("v {} {} 0\n", i * 10, j * 10);
            }
        }
        for j in 0..n - 1 {
            for i in 0..n - 1 {
                let a = j * n + i + 1;
                let (b, c) = (a + 1, a + n);
                let d = c + 1;
                s += &format!("f {a} {b} {d}\nf {a} {d} {c}\n");
            }
        }
        s
    }

    /// O primeiro vértice da decoração `d` que cai dentro do quadro: o índice, o ponto no mundo e o pixel.
    fn vertice_no_quadro(
        s: &mut crate::Sessao,
        d: Id<modelo::ObjetoMalha>,
    ) -> Option<(usize, V3, (f64, f64))> {
        let cena = s.cena();
        let o = cena
            .objetos
            .iter()
            .find(|o| o.referencia == ReferenciaObjeto::Decoracao { malha: d })?;
        let vp = s.camera_vista().matriz_visao_projecao(LARGURA / ALTURA);
        o.malha.posicoes.iter().enumerate().find_map(|(i, p)| {
            let (x, y, _) = vista3d::projetar_com(&vp, *p, LARGURA, ALTURA)?;
            ((0.0..LARGURA).contains(&x) && (0.0..ALTURA).contains(&y)).then_some((i, *p, (x, y)))
        })
    }

    /// Teste 3: a decoração (20 402 triângulos, acima do limite do índice) muda de lugar; a atração
    /// deixa de achar o vértice antigo e acha o novo.
    #[test]
    fn atracao_segue_a_decoracao_que_mudou_de_lugar() {
        let mut s = crate::Sessao::com_projeto(crate::exemplo::projeto_de_exemplo());
        s.definir_viewport(LARGURA, ALTURA);
        let d = s
            .importar_decoracao(
                grade_obj().as_bytes(),
                "grade.obj",
                &importador::recursos::SemRecursos,
            )
            .expect("importar a grade");
        s.definir_ferramenta(crate::sessao::Ferramenta::FitaMetrica);
        let (_, p0, c0) = vertice_no_quadro(&mut s, d).expect("vértice na tela");
        let snap = s.fita_mover(c0.0, c0.1).expect("acha o vértice");
        assert!(
            matches!(snap.tipo, TipoSnap::PontoFinal) && distancia(snap.ponto, p0) < 1e-6,
            "antes: {snap:?}"
        );
        // Move a grade 300 mm em Y: as caixas do índice antigo já não cobrem o lugar novo.
        let (x, y, z, rot) = s.posicao_da_decoracao(d).expect("posição");
        s.posicionar_decoracao(d, x, y + 300.0, z, rot)
            .expect("mover");
        let snap = s.fita_mover(c0.0, c0.1);
        assert!(
            !snap.is_some_and(
                |s| matches!(s.tipo, TipoSnap::PontoFinal) && distancia(s.ponto, p0) < 1e-6
            ),
            "o vértice antigo ainda atrai: {snap:?}"
        );
        let (_, p1, c1) = vertice_no_quadro(&mut s, d).expect("vértice novo na tela");
        let snap = s.fita_mover(c1.0, c1.1).expect("acha o vértice novo");
        assert!(
            matches!(snap.tipo, TipoSnap::PontoFinal) && distancia(snap.ponto, p1) < 1e-6,
            "depois: {snap:?}"
        );
    }
}
