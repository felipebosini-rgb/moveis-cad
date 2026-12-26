//! Testes da BVH e do caminho de luz que não precisam das cenas de exemplo (as da cozinha estão em
//! `tests/indireta.rs`).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use modelo::{Id, Transformacao};

use super::bvh::*;
use super::vetor::{V, comprimento, normalizar, subtrair};
use crate::camera::CameraVista;
use crate::cena::{Aparencia, CenaVista, MalhaMundo, ReferenciaObjeto};

/// Gerador congruencial simples e fixo (os testes não podem depender de sorte).
struct Lcg(u64);

impl Lcg {
    fn proximo(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 11) as f64) / ((1u64 << 53) as f64)
    }

    fn entre(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.proximo()
    }

    fn ponto(&mut self, lado: f64) -> [f64; 3] {
        [
            self.entre(0.0, lado),
            self.entre(0.0, lado),
            self.entre(0.0, lado),
        ]
    }
}

/// Uma cena de `n` triângulos aleatórios (pequenos, médios e alguns enormes) num cubo de 6 m, com
/// uma aparência por objeto, e um objeto de vidro.
pub(crate) fn cena_aleatoria(n: usize, semente: u64) -> CenaVista {
    let mut r = Lcg(semente);
    let mut cena = CenaVista::vazia();
    let a1 = cena.adicionar_aparencia(Aparencia::opaca("a", [200, 50, 50], 0.5, 0.0));
    let a2 = cena.adicionar_aparencia(Aparencia::opaca("b", [50, 200, 50], 0.2, 1.0));
    for objeto in 0..3 {
        let mut sopa = Vec::new();
        for _ in 0..n / 3 {
            let c = r.ponto(6000.0);
            let tamanho = if r.proximo() < 0.02 {
                3000.0
            } else {
                80.0 + 400.0 * r.proximo()
            };
            let mut v = [c; 3];
            for p in &mut v {
                for e in p.iter_mut() {
                    *e += r.entre(-tamanho, tamanho);
                }
            }
            sopa.push((v, [128, 128, 128, 255], [0, a1, a2][objeto % 3]));
        }
        let malha = MalhaMundo::de_sopa_com_aparencia(sopa);
        cena.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            format!("objeto {objeto}"),
            malha,
        );
    }
    cena
}

fn raio_aleatorio(r: &mut Lcg, bvh: &BvhPlana) -> (V, V) {
    let o = r.ponto(6000.0);
    let o = bvh.para_a_bvh(o);
    let d = normalizar([
        r.entre(-1.0, 1.0) as f32,
        r.entre(-1.0, 1.0) as f32,
        r.entre(-1.0, 1.0) as f32,
    ]);
    (o, d)
}

#[test]
fn o_layout_plano_tem_os_tamanhos_do_std430() {
    assert_eq!(size_of::<NoBvh>(), 32);
    assert_eq!(size_of::<TrianguloBvh>(), 48);
    assert_eq!(size_of::<MaterialPlano>(), 48);
    // Os deslocamentos que o WGSL assume.
    let n = NoBvh {
        minimo: [1.0, 2.0, 3.0],
        contagem: 4,
        maximo: [5.0, 6.0, 7.0],
        primeiro: 8,
    };
    let b: &[u32; 8] = bytemuck::cast_ref(&n);
    assert_eq!(b[3], 4);
    assert_eq!(b[7], 8);
    assert_eq!(f32::from_bits(b[4]), 5.0);
    let t = TrianguloBvh {
        v0: [1.0, 2.0, 3.0],
        aparencia: 9,
        e1: [4.0, 5.0, 6.0],
        cor: 10,
        e2: [7.0, 8.0, 9.0],
        objeto: 11,
    };
    let b: &[u32; 12] = bytemuck::cast_ref(&t);
    assert_eq!((b[3], b[7], b[11]), (9, 10, 11));
    assert_eq!(f32::from_bits(b[8]), 7.0);
}

#[test]
fn a_bvh_confere_com_a_forca_bruta_em_raios_aleatorios() {
    let cena = cena_aleatoria(3000, 7);
    for qualidade in [QualidadeBvh::Rapida, QualidadeBvh::Media] {
        for folha in [1, 4, 8] {
            let bvh = montar(
                &cena,
                None,
                &OpcoesBvh {
                    qualidade,
                    triangulos_por_folha: folha,
                    tolerancia_de_nivel_mm: None,
                    profundidade_maxima: None,
                },
            )
            .expect("monta");
            bvh.validar().expect("estrutura");
            assert_eq!(bvh.estatisticas.triangulos, bvh.triangulos.len());
            let mut r = Lcg(99);
            let (mut acertos, mut ocluidos) = (0, 0);
            for _ in 0..4000 {
                let (o, d) = raio_aleatorio(&mut r, &bvh);
                let t_max = if r.proximo() < 0.5 {
                    1e30
                } else {
                    r.entre(100.0, 4000.0) as f32
                };
                let a = bvh.interseccao(o, d, t_max);
                let b = bvh.forca_bruta(o, d, t_max);
                match (a, b) {
                    (None, None) => {}
                    (Some(a), Some(b)) => {
                        acertos += 1;
                        // Empate de distância (aresta compartilhada): pode ser o outro triângulo.
                        assert!(
                            (a.t - b.t).abs() <= 1e-4 * b.t.max(1.0),
                            "{qualidade:?}/{folha}: {a:?} {b:?}"
                        );
                    }
                    (a, b) => panic!("{qualidade:?}/{folha}: bvh {a:?} força bruta {b:?}"),
                }
                // O raio de sombra concorda com a travessia completa.
                let oc = bvh.ocluido(o, d, t_max);
                assert_eq!(oc, b.is_some(), "{qualidade:?}/{folha}: oclusão");
                ocluidos += usize::from(oc);
            }
            assert!(
                acertos > 500,
                "{acertos} acertos em 4000 raios: cena rala demais"
            );
            assert!(ocluidos == acertos);
        }
    }
}

/// A profundidade máxima da montagem (a pilha de 32 níveis da GPU): a árvore é limitada, nenhum
/// triângulo se perde nem se repete e os acertos são os mesmos da árvore sem limite.
#[test]
fn a_bvh_limitada_em_profundidade_acha_os_mesmos_acertos_com_folhas_maiores() {
    let cena = cena_aleatoria(3000, 11);
    let opcoes = |profundidade_maxima| OpcoesBvh {
        triangulos_por_folha: 2,
        tolerancia_de_nivel_mm: None,
        profundidade_maxima,
        ..OpcoesBvh::default()
    };
    let livre = montar(&cena, None, &opcoes(None)).expect("monta");
    let fundura = livre.estatisticas.profundidade;
    assert!(
        fundura > 8,
        "a árvore livre tem {fundura} níveis: rasa demais para o teste"
    );
    for limite in [1, 4, 8] {
        let curta = montar(&cena, None, &opcoes(Some(limite))).expect("monta");
        curta.validar().expect("estrutura");
        assert_eq!(curta.estatisticas.profundidade, limite, "limite {limite}");
        assert_eq!(curta.triangulos.len(), livre.triangulos.len());
        assert_eq!(
            curta.estatisticas.triangulos_nas_folhas,
            curta.estatisticas.triangulos
        );
        // Os mesmos triângulos (a ordem muda: cada folha continua contígua).
        let ordenado = |b: &BvhPlana| {
            let mut v: Vec<[u32; 12]> = b.triangulos.iter().map(|t| bytemuck::cast(*t)).collect();
            v.sort_unstable();
            v
        };
        assert_eq!(ordenado(&curta), ordenado(&livre), "limite {limite}");
        // Folhas maiores onde a árvore foi cortada.
        let maior = curta.nos.iter().map(|n| n.contagem).max().unwrap_or(0);
        assert!(maior > 2, "limite {limite}: maior folha {maior}");
        let mut r = Lcg(31);
        let mut acertos = 0;
        for _ in 0..3000 {
            let (o, d) = raio_aleatorio(&mut r, &livre);
            let (a, b) = (livre.interseccao(o, d, 1e30), curta.interseccao(o, d, 1e30));
            match (a, b) {
                (None, None) => {}
                (Some(a), Some(b)) => {
                    acertos += 1;
                    assert!((a.t - b.t).abs() <= 1e-4 * a.t.max(1.0), "{a:?} {b:?}");
                }
                (a, b) => panic!("limite {limite}: livre {a:?}, limitada {b:?}"),
            }
        }
        assert!(acertos > 300, "{acertos} acertos");
    }
    // Um limite acima da profundidade da árvore não muda nada.
    let folgado = montar(&cena, None, &opcoes(Some(fundura + 5))).expect("monta");
    assert_eq!(folgado.nos, livre.nos);
    assert_eq!(folgado.triangulos, livre.triangulos);
}

#[test]
fn a_qualidade_lenta_tambem_confere_e_nao_divide_triangulos() {
    let cena = cena_aleatoria(1500, 3);
    let bvh = montar(
        &cena,
        None,
        &OpcoesBvh {
            qualidade: QualidadeBvh::Lenta,
            triangulos_por_folha: 4,
            tolerancia_de_nivel_mm: None,
            profundidade_maxima: None,
        },
    )
    .expect("monta");
    bvh.validar().expect("estrutura");
    // O `obvhs` não divide triângulos: cada um está em uma folha só, em qualquer qualidade.
    assert_eq!(
        bvh.estatisticas.triangulos_nas_folhas,
        bvh.estatisticas.triangulos
    );
    let mut r = Lcg(5);
    for _ in 0..2000 {
        let (o, d) = raio_aleatorio(&mut r, &bvh);
        let a = bvh.interseccao(o, d, 1e30);
        let b = bvh.forca_bruta(o, d, 1e30);
        assert_eq!(a.is_some(), b.is_some());
        if let (Some(a), Some(b)) = (a, b) {
            assert!((a.t - b.t).abs() <= 1e-4 * b.t.max(1.0));
        }
    }
}

#[test]
fn raios_paralelos_aos_eixos_e_com_origem_na_caixa_nao_dao_nan() {
    // Uma parede em x = 100 e um raio paralelo ao plano dela, e outro que a atravessa.
    let mut cena = CenaVista::vazia();
    let malha = MalhaMundo::de_sopa([
        (
            [
                [100.0, 0.0, 0.0],
                [100.0, 1000.0, 0.0],
                [100.0, 0.0, 1000.0],
            ],
            [9, 9, 9, 255],
        ),
        (
            [
                [100.0, 1000.0, 0.0],
                [100.0, 1000.0, 1000.0],
                [100.0, 0.0, 1000.0],
            ],
            [9, 9, 9, 255],
        ),
    ]);
    cena.adicionar(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        "p".into(),
        malha,
    );
    let bvh = montar(&cena, None, &OpcoesBvh::default()).expect("monta");
    let o = bvh.para_a_bvh([0.0, 300.0, 300.0]);
    let a = bvh
        .interseccao(o, [1.0, 0.0, 0.0], 1e30)
        .expect("acerta a parede");
    assert!((a.t - 100.0).abs() < 1e-3, "{a:?}");
    assert!(bvh.interseccao(o, [0.0, 1.0, 0.0], 1e30).is_none());
    assert!(bvh.interseccao(o, [-1.0, 0.0, 0.0], 1e30).is_none());
    // A de trás para a frente (as duas faces valem).
    let o2 = bvh.para_a_bvh([500.0, 300.0, 300.0]);
    assert!(bvh.interseccao(o2, [-1.0, 0.0, 0.0], 1e30).is_some());
}

#[test]
fn a_origem_no_plano_da_caixa_com_direcao_paralela_acerta_o_triangulo_da_emenda() {
    // O defeito que a revisão do PR 39 achou (O1): com a caixa justa do nó e a origem **exatamente**
    // no plano dela (aqui `y = 1000`, a aresta de cima do quadrado), com a direção paralela ao
    // plano (`dy = ±0`), a lâmina dava saída em `t = 0` e o nó inteiro era descartado: o raio
    // atravessava a emenda. Um quadrado de dois triângulos, raios que descem sobre as arestas
    // alinhadas aos eixos, nas duas orientações do zero.
    let mut cena = CenaVista::vazia();
    let malha = MalhaMundo::de_sopa([
        (
            [[0.0, 0.0, 0.0], [1000.0, 0.0, 0.0], [1000.0, 1000.0, 0.0]],
            [9, 9, 9, 255],
        ),
        (
            [[0.0, 0.0, 0.0], [1000.0, 1000.0, 0.0], [0.0, 1000.0, 0.0]],
            [9, 9, 9, 255],
        ),
    ]);
    cena.adicionar(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        "quadrado".into(),
        malha,
    );
    for folha in [1, 4] {
        let bvh = montar(
            &cena,
            None,
            &OpcoesBvh {
                triangulos_por_folha: folha,
                ..OpcoesBvh::default()
            },
        )
        .expect("monta");
        // (origem no mundo, direção): nas quatro arestas do quadrado e na diagonal.
        let casos: [([f64; 3], V); 10] = [
            ([500.0, 1000.0, 500.0], [0.0, 0.0, -1.0]),
            ([500.0, 1000.0, 500.0], [0.0, -0.0, -1.0]),
            ([500.0, 0.0, 500.0], [0.0, 0.0, -1.0]),
            ([500.0, 0.0, 500.0], [-0.0, -0.0, -1.0]),
            ([0.0, 500.0, 500.0], [0.0, 0.0, -1.0]),
            ([1000.0, 500.0, 500.0], [-0.0, 0.0, -1.0]),
            ([500.0, 500.0, 500.0], [0.0, 0.0, -1.0]),
            ([1000.0, 1000.0, 500.0], [0.0, 0.0, -1.0]),
            ([500.0, 1000.0, -500.0], [0.0, -0.0, 1.0]),
            ([500.0, 1000.0, 500.0], [1e-20, 0.0, -1.0]),
        ];
        for (o, d) in casos {
            let o = bvh.para_a_bvh(o);
            let a = bvh
                .interseccao(o, d, 1e30)
                .unwrap_or_else(|| panic!("folha {folha}: o raio {o:?} {d:?} atravessou a emenda"));
            assert!((a.t - 500.0).abs() < 1e-2, "{a:?}");
            assert!(
                bvh.ocluido(o, d, 1e30),
                "folha {folha}: oclusão {o:?} {d:?}"
            );
        }
    }
}

#[test]
fn degenerados_e_aparencias_invalidas_ficam_de_fora_e_o_vidro_entra_marcado() {
    let mut cena = CenaVista::vazia();
    let opaco = cena.adicionar_aparencia(Aparencia::opaca("opaco", [200, 200, 200], 0.5, 0.0));
    let mut v = Aparencia::opaca("vidro", [200, 200, 220], 0.05, 0.0);
    v.transparencia = 0.9;
    let vidro = cena.adicionar_aparencia(v);
    let tri = |z: f64| [[0.0, 0.0, z], [100.0, 0.0, z], [0.0, 100.0, z]];
    let mut malha = MalhaMundo::de_sopa_com_aparencia([
        (tri(0.0), [1, 1, 1, 255], opaco),
        (tri(10.0), [1, 1, 1, 255], vidro),
        (tri(20.0), [1, 1, 1, 255], 99), // fora da tabela: vale como "sem aparência"
    ]);
    // Um triângulo degenerado (três vértices alinhados) escapou da soldagem.
    malha.posicoes.push([0.0, 0.0, 30.0]);
    malha.posicoes.push([50.0, 0.0, 30.0]);
    malha.posicoes.push([100.0, 0.0, 30.0]);
    let n = malha.posicoes.len() as u32;
    malha.triangulos.push([n - 3, n - 2, n - 1]);
    malha.cores.push([1, 1, 1, 255]);
    malha.aparencias.push(opaco);
    cena.adicionar(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        "m".into(),
        malha,
    );
    let bvh = montar(&cena, None, &OpcoesBvh::default()).expect("monta");
    // B3b: o vidro está na BVH (3 triângulos: o opaco, o vidro e o sem aparência), marcado.
    assert_eq!(bvh.estatisticas.triangulos, 3);
    assert_eq!(bvh.estatisticas.triangulos_de_vidro, 1);
    assert_eq!(bvh.estatisticas.triangulos_degenerados, 1);
    let o = bvh.para_a_bvh([20.0, 20.0, 50.0]);
    let a = bvh
        .interseccao(o, [0.0, 0.0, -1.0], 1e30)
        .expect("acerta o de 20");
    assert_eq!(
        bvh.triangulos[a.triangulo as usize].aparencia, 0,
        "99 vale como sem aparência"
    );
    // De z = 15 para baixo o primeiro acerto é a vidraça (z = 10), e `atravessar` a cruza e acerta o
    // opaco (z = 0), com a transmissão dela: (1 − F) · 0,9 · cor. O raio primário não multiplica.
    let o = bvh.para_a_bvh([20.0, 20.0, 15.0]);
    let a = bvh.interseccao(o, [0.0, 0.0, -1.0], 1e30).expect("vidraça");
    assert!(bvh.e_vidro(a.triangulo));
    let (a, t) = bvh.atravessar(o, [0.0, 0.0, -1.0], 1e30, true);
    let a = a.expect("o opaco depois do vidro");
    assert!(
        !bvh.e_vidro(a.triangulo) && (a.t - 15.0).abs() < 1e-3,
        "{a:?}"
    );
    let f = 0.04f32;
    let cor = |c: u8| crate::realista::materiais::srgb_para_linear(c);
    assert!((t[0] - 0.9 * cor(200) * (1.0 - f)).abs() < 1e-5, "{t:?}");
    assert!((t[2] - 0.9 * cor(220) * (1.0 - f)).abs() < 1e-5, "{t:?}");
    assert_eq!(bvh.atravessar(o, [0.0, 0.0, -1.0], 1e30, false).1, [1.0; 3]);
    // A sombra: o vidro só atenua; o opaco (z = 20) apaga.
    let ate_o_ceu = bvh.sombra(o, [0.0, 0.0, 1.0], 1e30);
    assert_eq!(ate_o_ceu, [0.0; 3], "o opaco de z = 20 está acima");
    let sob_o_vidro = bvh.sombra(bvh.para_a_bvh([20.0, 20.0, 5.0]), [0.0, 0.0, 1.0], 8.0);
    assert!(
        (sob_o_vidro[0] - t[0]).abs() < 1e-5,
        "{sob_o_vidro:?} contra {t:?}"
    );
    assert_eq!(
        bvh.sombra(o, [0.0, 0.0, -1.0], 3.0),
        [1.0; 3],
        "nada no caminho"
    );
    // Os materiais: o 0 é o padrão e os outros seguem a tabela da cena.
    assert_eq!(bvh.materiais.len(), 3);
    assert_eq!(bvh.materiais[vidro as usize].vidro, 1.0);
    assert_eq!(bvh.materiais[opaco as usize].vidro, 0.0);
    assert_eq!(bvh.materiais[0].rugosidade, 0.6);
    assert!((bvh.materiais[opaco as usize].base[0] - 0.578).abs() < 0.01);
}

#[test]
fn espelho_vira_metal_liso_e_a_emissao_vira_cd_por_m2() {
    let mut a = Aparencia::opaca("espelho", [220, 220, 220], 0.5, 0.0);
    a.reflexo = 1.0;
    let mut e = Aparencia::opaca("lampada", [255, 255, 255], 0.5, 0.0);
    e.emissao = [1.0, 0.5, 0.0];
    e.intensidade_emissao = 300.0;
    let m = materiais_da_cena(&[a, e], &[]);
    assert_eq!(m[1].metalico, 1.0);
    assert!(m[1].rugosidade <= 0.08 + 1e-6);
    assert_eq!(m[2].emissao, [300.0, 150.0, 0.0]);
}

#[test]
fn cena_vazia_da_bvh_vazia_e_nenhum_raio_acerta() {
    let bvh = montar(&CenaVista::vazia(), None, &OpcoesBvh::default()).expect("monta");
    assert!(bvh.nos.is_empty() && bvh.triangulos.is_empty());
    bvh.validar().expect("vazia é válida");
    assert!(bvh.interseccao([0.0; 3], [0.0, 0.0, 1.0], 1e30).is_none());
    assert!(!bvh.ocluido([0.0; 3], [0.0, 0.0, 1.0], 1e30));
}

#[test]
fn um_triangulo_so_vira_uma_folha() {
    let mut cena = CenaVista::vazia();
    let malha = MalhaMundo::de_sopa([(
        [[0.0, 0.0, 0.0], [100.0, 0.0, 0.0], [0.0, 100.0, 0.0]],
        [1, 1, 1, 255],
    )]);
    cena.adicionar(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        "t".into(),
        malha,
    );
    let bvh = montar(&cena, None, &OpcoesBvh::default()).expect("monta");
    assert_eq!(bvh.nos.len(), 1);
    assert_eq!(bvh.nos[0].contagem, 1);
    assert_eq!(bvh.estatisticas.profundidade, 1);
    let o = bvh.para_a_bvh([10.0, 10.0, 50.0]);
    assert!(bvh.interseccao(o, [0.0, 0.0, -1.0], 1e30).is_some());
}

#[test]
fn a_origem_relativa_guarda_a_precisao_longe_da_origem_do_mundo() {
    // Uma sala a 5 km da origem: com `f32` absoluto o milímetro já se perde (ulp de 0,5 mm).
    let mut cena = CenaVista::vazia();
    let t = Transformacao::translacao(5_000_000.0, 7_000_000.0, 0.0);
    let malha = MalhaMundo::caixa_orientada(&t, 4000.0, 3000.0, 2500.0, [200, 200, 200, 255]);
    cena.adicionar(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        "sala".into(),
        malha,
    );
    let bvh = montar(&cena, None, &OpcoesBvh::default()).expect("monta");
    // Raio de dentro da caixa para a parede x = 5 004 000, a 1 m do canto.
    let o = bvh.para_a_bvh([5_002_000.0, 7_001_500.0, 1250.0]);
    let a = bvh.interseccao(o, [1.0, 0.0, 0.0], 1e30).expect("acerta");
    assert!((a.t - 2000.0).abs() < 0.01, "{a:?}");
}

#[test]
fn montar_cancelavel_para_quando_pedem() {
    let cena = cena_aleatoria(3000, 1);
    let r = montar_cancelavel(&cena, None, &OpcoesBvh::default(), &|| true);
    assert_eq!(r.err(), Some(ErroBvh::Cancelada));
    // Cancelando só depois da conversão (a terceira conferência), também.
    let chamadas = AtomicUsize::new(0);
    let r = montar_cancelavel(&cena, None, &OpcoesBvh::default(), &|| {
        chamadas.fetch_add(1, Ordering::SeqCst) >= 2
    });
    assert_eq!(r.err(), Some(ErroBvh::Cancelada));
    assert!(chamadas.load(Ordering::SeqCst) >= 3);
}

#[test]
fn o_reconstrutor_entrega_so_o_pedido_mais_novo() {
    let avisos = Arc::new(AtomicUsize::new(0));
    let a = Arc::clone(&avisos);
    let r = ReconstrutorDaBvh::novo(move || {
        a.fetch_add(1, Ordering::SeqCst);
    });
    let (grande, pequena) = (
        Arc::new(cena_aleatoria(30_000, 4)),
        Arc::new(cena_aleatoria(300, 5)),
    );
    r.pedir(Arc::clone(&grande), None, OpcoesBvh::default());
    // Pedido novo logo em seguida: o primeiro deixa de valer.
    r.pedir(Arc::clone(&pequena), None, OpcoesBvh::default());
    let inicio = Instant::now();
    while r.ocupado() && inicio.elapsed() < Duration::from_secs(120) {
        std::thread::sleep(Duration::from_millis(5));
    }
    let bvh = r.receber().expect("entregou");
    assert_eq!(
        bvh.estatisticas.triangulos,
        pequena
            .objetos
            .iter()
            .map(|o| o.malha.triangulos.len())
            .sum::<usize>()
    );
    assert!(r.receber().is_none(), "só uma entrega por pedido");
    assert_eq!(avisos.load(Ordering::SeqCst), 1);
    // Cancelar descarta o que vier.
    r.pedir(pequena, None, OpcoesBvh::default());
    r.cancelar();
    while r.ocupado() {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(r.receber().is_none());
}

/// Espera `condicao` por até 60 s.
fn esperar(mut condicao: impl FnMut() -> bool) -> bool {
    let inicio = Instant::now();
    while !condicao() {
        if inicio.elapsed() > Duration::from_secs(60) {
            return false;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    true
}

#[test]
fn a_montagem_vencida_depois_de_montar_nao_e_entregue() {
    // O descarte **depois de montar**: o pedido grande já está em curso (a thread o pegou) quando o
    // pequeno chega; ao terminar, a grande vê que a época passou e não entrega nem avisa.
    let avisos = Arc::new(AtomicUsize::new(0));
    let a = Arc::clone(&avisos);
    let r = ReconstrutorDaBvh::novo(move || {
        a.fetch_add(1, Ordering::SeqCst);
    });
    let grande = Arc::new(cena_aleatoria(90_000, 4));
    let pequena = Arc::new(cena_aleatoria(300, 5));
    let n_pequena: usize = pequena
        .objetos
        .iter()
        .map(|o| o.malha.triangulos.len())
        .sum();
    r.pedir(Arc::clone(&grande), None, OpcoesBvh::default());
    assert!(
        esperar(|| !r.em_espera()),
        "a thread não pegou o pedido grande"
    );
    r.pedir(Arc::clone(&pequena), None, OpcoesBvh::default());
    let mut entregues = Vec::new();
    assert!(esperar(|| {
        if let Some(b) = r.receber() {
            entregues.push(b);
        }
        !r.ocupado()
    }));
    entregues.extend(r.receber());
    assert_eq!(entregues.len(), 1, "só a do pedido mais novo");
    assert_eq!(entregues[0].estatisticas.triangulos, n_pequena);
    assert_eq!(avisos.load(Ordering::SeqCst), 1);
}

#[test]
fn um_aviso_que_entra_em_panico_nao_trava_o_reconstrutor() {
    let chamadas = Arc::new(AtomicUsize::new(0));
    let c = Arc::clone(&chamadas);
    let r = ReconstrutorDaBvh::novo(move || {
        c.fetch_add(1, Ordering::SeqCst);
        panic!("o aviso da interface falhou (de propósito, no teste)");
    });
    let cena = Arc::new(cena_aleatoria(300, 5));
    for rodada in 1..=3 {
        r.pedir(Arc::clone(&cena), None, OpcoesBvh::default());
        assert!(
            esperar(|| !r.ocupado()),
            "rodada {rodada}: o reconstrutor travou"
        );
        assert!(r.receber().is_some(), "rodada {rodada}: sem entrega");
    }
    assert_eq!(chamadas.load(Ordering::SeqCst), 3);
}

/// `n` triângulos um dentro do outro, cada um 20% maior: a árvore vira uma corrente, como nas cenas
/// reais com peças minúsculas (folhas, talheres) dentro de um ambiente grande.
fn cena_em_corrente(n: i32) -> CenaVista {
    let sopa: Vec<_> = (0..n)
        .map(|i| {
            let s = 0.01 * 1.2f64.powi(i);
            let v = [[-s, -s, -s], [s, -s, 0.0], [0.0, s, s]];
            (v, [128, 128, 128, 255], 0)
        })
        .collect();
    let mut cena = CenaVista::vazia();
    cena.adicionar(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        "corrente".to_string(),
        MalhaMundo::de_sopa_com_aparencia(sopa),
    );
    cena
}

#[test]
fn a_cena_funda_demais_monta_com_o_limite_da_placa_e_sem_ele_diz_o_motivo() {
    let cena = cena_em_corrente(200);
    let opcoes = |profundidade_maxima| OpcoesBvh {
        profundidade_maxima,
        ..OpcoesBvh::default()
    };
    let e = montar(&cena, None, &opcoes(None)).expect_err("sem limite não cabe na pilha");
    assert!(matches!(e, ErroBvh::ProfundidadeExcessiva { .. }), "{e:?}");
    // Cabe ao lado do botão da luz indireta (até 40 caracteres) e não usa termos técnicos.
    assert_eq!(e.to_string(), "a cena é complexa demais");
    let folha = OpcoesBvh::default().triangulos_por_folha;
    for limite in [64, 32] {
        let bvh = montar(&cena, None, &opcoes(Some(limite))).expect("com limite monta");
        bvh.validar().expect("estrutura");
        assert!(bvh.estatisticas.profundidade <= limite);
        assert_eq!(bvh.estatisticas.triangulos_nas_folhas, 200);
        let maior = bvh.nos.iter().map(|n| n.contagem).max().unwrap_or(0);
        assert!(maior <= folha.max(1), "limite {limite}: folha de {maior}");
    }
}

#[test]
fn o_reconstrutor_diz_por_que_a_montagem_falhou() {
    let avisos = Arc::new(AtomicUsize::new(0));
    let a = Arc::clone(&avisos);
    let r = ReconstrutorDaBvh::novo(move || {
        a.fetch_add(1, Ordering::SeqCst);
    });
    let sem_limite = OpcoesBvh {
        profundidade_maxima: None,
        ..OpcoesBvh::default()
    };
    r.pedir(Arc::new(cena_em_corrente(200)), None, sem_limite);
    assert!(esperar(|| !r.ocupado()));
    assert!(r.receber().is_none());
    assert!(matches!(
        r.falha(),
        Some(ErroBvh::ProfundidadeExcessiva { .. })
    ));
    assert_eq!(avisos.load(Ordering::SeqCst), 1, "a interface é acordada");
    // Um pedido novo limpa a falha.
    r.pedir(Arc::new(cena_aleatoria(300, 5)), None, OpcoesBvh::default());
    assert!(esperar(|| !r.ocupado()));
    assert!(r.receber().is_some());
    assert_eq!(r.falha(), None);
}

#[test]
fn fechar_o_reconstrutor_cancela_a_montagem_em_curso() {
    // `Drop` cancela: a montagem órfã termina sem entregar e solta a cena (a thread guardava um
    // `Arc` dela) em vez de segurar a memória até o fim.
    let avisos = Arc::new(AtomicUsize::new(0));
    let a = Arc::clone(&avisos);
    let r = ReconstrutorDaBvh::novo(move || {
        a.fetch_add(1, Ordering::SeqCst);
    });
    let cena = Arc::new(cena_aleatoria(90_000, 4));
    r.pedir(Arc::clone(&cena), None, OpcoesBvh::default());
    assert!(esperar(|| !r.em_espera()));
    drop(r);
    assert!(
        esperar(|| Arc::strong_count(&cena) == 1),
        "a montagem órfã não terminou"
    );
    assert_eq!(avisos.load(Ordering::SeqCst), 0, "ninguém deve ser avisado");
}

#[test]
fn o_gerador_de_raios_confere_com_raio_do_pixel_da_camera() {
    let camera = CameraVista {
        olho: [2000.0, -3000.0, 1500.0],
        alvo: [2100.0, 1000.0, 900.0],
        cima: [0.0, 0.0, 1.0],
        projecao: crate::Projecao::Perspectiva {
            campo_de_visao: 52.0,
        },
        perto: 100.0,
        longe: 50_000.0,
    };
    let origem = [1000.0, 500.0, 800.0];
    let g = super::caminho::GeradorDeRaios::novo(&camera, 320, 180, origem).expect("inversa");
    for (x, y) in [(0.0, 0.0), (160.0, 90.0), (319.5, 179.5), (10.25, 170.75)] {
        let (o, d) = g.raio(x, y).expect("raio");
        let esperado = camera.raio_do_pixel(x, y, 320.0, 180.0).expect("raio");
        let eo = [
            (esperado.origem[0] - origem[0]) as f32,
            (esperado.origem[1] - origem[1]) as f32,
            (esperado.origem[2] - origem[2]) as f32,
        ];
        assert!(comprimento(subtrair(o, eo)) < 1e-2, "{o:?} {eo:?}");
        let ed = [
            esperado.direcao[0] as f32,
            esperado.direcao[1] as f32,
            esperado.direcao[2] as f32,
        ];
        assert!(comprimento(subtrair(d, ed)) < 1e-5);
    }
    let _ = AtomicBool::new(false);
}

// ---------------------------------------------------------------------------------------------
// B3b: a cor média das texturas no material do rebatimento
// ---------------------------------------------------------------------------------------------

mod cor_media_das_texturas {
    use super::*;
    use crate::realista::indireta::cor_media::{
        CacheDeCores, calcular, cor_media, cor_media_em, media_de_rgba8,
    };
    use crate::realista::texturas::{TexturaCena, gerar};
    use modelo::PadraoMaterial;

    /// Uma imagem PNG de `l x a` pixels com a cor de cada um dada por `cor(x, y)`.
    fn png(l: u32, a: u32, cor: impl Fn(u32, u32) -> [u8; 3]) -> Vec<u8> {
        let mut img = image::RgbaImage::new(l, a);
        for (x, y, p) in img.enumerate_pixels_mut() {
            let c = cor(x, y);
            *p = image::Rgba([c[0], c[1], c[2], 255]);
        }
        let mut bytes = std::io::Cursor::new(Vec::new());
        img.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
        bytes.into_inner()
    }

    fn aparencia_com_textura(cor_base: [u8; 3]) -> Aparencia {
        let mut a = Aparencia::opaca("textura", cor_base, 0.6, 0.0);
        a.textura_cor = Some(0);
        a
    }

    #[test]
    fn o_xadrez_preto_e_branco_da_meio_em_luz_linear_e_nao_em_srgb() {
        // Média em sRGB (127/128) dá 0,21 linear; a luz que bate no xadrez é a média em luz linear:
        // metade dos texels reflete tudo e metade nada, 0,5.
        let bytes = png(
            8,
            8,
            |x, y| if (x + y) % 2 == 0 { [0; 3] } else { [255; 3] },
        );
        let t = TexturaCena::foto(bytes, [200.0, 200.0]);
        // A cor de reserva é bem diferente de propósito: não pode aparecer.
        let m = materiais_da_cena(&[aparencia_com_textura([200, 30, 30])], &[t]);
        for c in 0..3 {
            assert!((m[1].base[c] - 0.5).abs() < 1e-3, "{:?}", m[1].base);
        }
        // O erro que a média em sRGB cometeria: o byte 128 vale 0,2159 linear.
        assert!((m[1].base[0] - 0.2159).abs() > 0.25);
    }

    #[test]
    fn a_media_da_foto_confere_com_a_conta_a_mao() {
        // 2 x 2 pixels: (255, 0, 0), (255, 0, 0), (0, 0, 0), (0, 128, 255).
        // R: (1 + 1 + 0 + 0) / 4 = 0,5. G: (0 + 0 + 0 + 0,215861) / 4 = 0,053965 (o byte 128 vale
        // ((128/255 + 0,055) / 1,055)^2,4 = 0,215861 linear). B: (0 + 0 + 0 + 1) / 4 = 0,25.
        let bytes = png(2, 2, |x, y| match (x, y) {
            (0, 0) | (1, 0) => [255, 0, 0],
            (0, 1) => [0, 0, 0],
            _ => [0, 128, 255],
        });
        let t = TexturaCena::foto(bytes, [100.0, 100.0]);
        let m = cor_media(&t).expect("lê");
        assert!((m.base[0] - 0.5).abs() < 1e-4, "{:?}", m.base);
        assert!((m.base[1] - 0.053_965).abs() < 1e-4, "{:?}", m.base);
        assert!((m.base[2] - 0.25).abs() < 1e-4, "{:?}", m.base);
        // A fase A grava 128 no alfa de toda foto (a rugosidade do material).
        assert_eq!(m.fator_de_rugosidade, 1.0);
    }

    #[test]
    fn a_textura_gerada_vale_a_media_linear_da_grade_e_nao_a_cor_de_reserva() {
        let padrao = PadraoMaterial::Madeira {
            cor_clara: [218, 185, 143],
            cor_escura: [138, 98, 56],
            espacamento_mm: 6.0,
            semente: 1,
        };
        let t = TexturaCena::gerada(padrao.clone());
        let reserva = [90, 90, 90];
        let m = materiais_da_cena(&[aparencia_com_textura(reserva)], std::slice::from_ref(&t));
        // O resultado confere com a média linear de uma grade independente (de outra resolução).
        let g = gerar(&padrao, 128);
        let esperado = media_de_rgba8(&g.cor);
        for c in 0..3 {
            assert!(
                (m[1].base[c] / esperado.base[c] - 1.0).abs() < 0.02,
                "canal {c}: {} contra {}",
                m[1].base[c],
                esperado.base[c]
            );
        }
        // E é uma madeira (mais clara que a reserva cinza-escura de 90/255 = 0,10 linear).
        assert!(m[1].base[0] > 0.2 && m[1].base[0] != srgb_para_linear_teste(reserva[0]));
    }

    fn srgb_para_linear_teste(v: u8) -> f32 {
        crate::realista::materiais::srgb_para_linear(v)
    }

    #[test]
    fn o_resultado_vai_para_o_cache_e_nao_se_recalcula() {
        use std::sync::atomic::{AtomicU32, Ordering};
        let t = TexturaCena::foto(png(4, 4, |x, _| [x as u8 * 60, 10, 10]), [100.0, 100.0]);
        let ruim = TexturaCena::foto(b"lixo".to_vec(), [100.0, 100.0]);
        let cache = CacheDeCores::default();
        let contas = AtomicU32::new(0);
        let conta = |f: &crate::realista::texturas::FonteTextura| {
            contas.fetch_add(1, Ordering::SeqCst);
            calcular(f)
        };
        let a = cor_media_em(&cache, &t, &conta).expect("lê");
        assert_eq!(cor_media_em(&cache, &t, &conta), Some(a));
        assert_eq!(
            contas.load(Ordering::SeqCst),
            1,
            "a segunda vez vem do cache"
        );
        // A foto ruim também fica guardada (como `None`): não se decodifica de novo a cada reinício.
        assert_eq!(cor_media_em(&cache, &ruim, &conta), None);
        assert_eq!(cor_media_em(&cache, &ruim, &conta), None);
        assert_eq!(contas.load(Ordering::SeqCst), 2);
        // E o cache do processo devolve o mesmo valor que a conta direta.
        assert_eq!(cor_media(&t), Some(a));
    }

    #[test]
    fn a_foto_ilegivel_cai_na_cor_de_reserva_como_a_fase_a() {
        let ruim = TexturaCena::foto(b"isto nao e uma imagem".to_vec(), [100.0, 100.0]);
        let m = materiais_da_cena(&[aparencia_com_textura([188, 188, 188])], &[ruim]);
        assert!((m[1].base[0] - 0.5029).abs() < 1e-3, "{:?}", m[1].base);
    }

    #[test]
    fn a_rugosidade_leva_o_fator_medio_da_textura() {
        // Textura gerada: o alfa guarda o fator de rugosidade (128 = o do material).
        let padrao = PadraoMaterial::Madeira {
            cor_clara: [218, 185, 143],
            cor_escura: [138, 98, 56],
            espacamento_mm: 6.0,
            semente: 1,
        };
        let t = TexturaCena::gerada(padrao.clone());
        let fator = media_de_rgba8(&gerar(&padrao, 128).cor).fator_de_rugosidade;
        let m = materiais_da_cena(&[aparencia_com_textura([90; 3])], &[t]);
        assert!(
            (m[1].rugosidade - 0.6 * fator).abs() < 0.02,
            "{} {fator}",
            m[1].rugosidade
        );
    }
}
