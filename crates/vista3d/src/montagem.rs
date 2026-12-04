//! Montagem dos vértices que vão para a GPU, sem tocar na GPU (por isso é testável sempre).
//!
//! Tudo é convertido de `f64` do mundo para `f32` **relativo a uma origem** (ver
//! [`crate::matematica::relativo_f32`]). Os triângulos saem sem índice (três vértices por
//! triângulo, com a normal da face), o que dá sombreado por face e um id por vértice.

use crate::cena::CenaVista;
use crate::matematica::{V3, distancia, relativo_f32};

/// Vértice de triângulo: posição relativa, normal da face, cor RGBA (sRGB, 0..255) e id.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertice {
    pub posicao: [f32; 3],
    pub normal: [f32; 3],
    pub cor: [u8; 4],
    pub id: u32,
}

/// Vértice de linha: posição relativa e cor RGBA.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct VerticeLinha {
    pub posicao: [f32; 3],
    pub cor: [u8; 4],
}

/// Cor padrão das arestas da cena.
pub const COR_ARESTA: [u8; 4] = [38, 38, 46, 255];

/// Uma linha de anotação (medida, guia) em coordenadas do mundo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Linha3d {
    pub a: V3,
    pub b: V3,
    pub cor: [u8; 4],
}

/// Triângulos da cena, relativos a `origem`.
pub fn montar_vertices(cena: &CenaVista, origem: V3) -> Vec<Vertice> {
    let total: usize = cena.objetos.iter().map(|o| o.malha.triangulos.len()).sum();
    let mut v = Vec::with_capacity(total * 3);
    for o in &cena.objetos {
        for (i, t) in o.malha.triangulos.iter().enumerate() {
            let n = o.malha.normal_do_triangulo(i);
            let normal = [n[0] as f32, n[1] as f32, n[2] as f32];
            for k in t {
                v.push(Vertice {
                    posicao: relativo_f32(o.malha.posicoes[*k as usize], origem),
                    normal,
                    cor: o.malha.cores[i],
                    id: o.id,
                });
            }
        }
    }
    v
}

/// Arestas da cena como pares de vértices (lista de linhas), relativas a `origem`.
pub fn montar_arestas(cena: &CenaVista, origem: V3) -> Vec<VerticeLinha> {
    let total: usize = cena.objetos.iter().map(|o| o.malha.arestas.len()).sum();
    let mut v = Vec::with_capacity(total * 2);
    for o in &cena.objetos {
        for a in &o.malha.arestas {
            for k in a {
                v.push(VerticeLinha {
                    posicao: relativo_f32(o.malha.posicoes[*k as usize], origem),
                    cor: COR_ARESTA,
                });
            }
        }
    }
    v
}

/// Linhas de anotação como pares de vértices, relativas a `origem`.
pub fn montar_anotacoes(linhas: &[Linha3d], origem: V3) -> Vec<VerticeLinha> {
    let mut v = Vec::with_capacity(linhas.len() * 2);
    for l in linhas {
        for p in [l.a, l.b] {
            v.push(VerticeLinha {
                posicao: relativo_f32(p, origem),
                cor: l.cor,
            });
        }
    }
    v
}

/// Distância (mm) da câmera à origem da malha a partir da qual a malha é refeita com uma
/// origem nova. Em `f32` com valores até alguns metros o erro fica abaixo de 0,001 mm.
pub const DISTANCIA_MAXIMA_ORIGEM: f64 = 5_000.0;

/// Se a origem atual já está longe demais do olho para a precisão em `f32`.
pub fn origem_precisa_mudar(origem: V3, olho: V3) -> bool {
    distancia(origem, olho) > DISTANCIA_MAXIMA_ORIGEM
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::cena::{MalhaMundo, ReferenciaObjeto};
    use modelo::{Id, Transformacao};

    fn cena_com_caixa(deslocamento: V3) -> CenaVista {
        let t = Transformacao::translacao(deslocamento[0], deslocamento[1], deslocamento[2]);
        let mut c = CenaVista::vazia();
        c.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            "caixa".into(),
            MalhaMundo::caixa_orientada(&t, 100.0, 50.0, 18.0, [10, 20, 30, 255]),
        );
        c
    }

    #[test]
    fn vertices_e_arestas_tem_as_contagens_certas() {
        let c = cena_com_caixa([0.0; 3]);
        assert_eq!(montar_vertices(&c, [0.0; 3]).len(), 36);
        assert_eq!(montar_arestas(&c, [0.0; 3]).len(), 24);
        let v = montar_vertices(&c, [0.0; 3]);
        assert!(v.iter().all(|x| x.id == 1 && x.cor == [10, 20, 30, 255]));
    }

    #[test]
    fn vertices_longe_da_origem_ficam_precisos_quando_relativos() {
        let longe = [40_000_000.0, 25_000_000.0, 0.0];
        let c = cena_com_caixa(longe);
        let v = montar_vertices(&c, longe);
        let max = v
            .iter()
            .flat_map(|x| x.posicao)
            .fold(0.0f32, |a, b| a.max(b.abs()));
        assert!(max <= 100.0 + 1e-3);
        // Medida exata: a diferença entre dois vértices de x = 0 e x = 100.
        let xs: Vec<f32> = v.iter().map(|x| x.posicao[0]).collect();
        let (mn, mx) = xs
            .iter()
            .fold((f32::MAX, f32::MIN), |(a, b), x| (a.min(*x), b.max(*x)));
        assert_eq!(mx - mn, 100.0);
    }

    #[test]
    fn normais_sao_unitarias() {
        let c = cena_com_caixa([0.0; 3]);
        for v in montar_vertices(&c, [0.0; 3]) {
            let n = v.normal;
            let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            assert!((len - 1.0).abs() < 1e-5);
        }
    }

    #[test]
    fn anotacoes_viram_pares() {
        let l = Linha3d {
            a: [0.0; 3],
            b: [10.0, 0.0, 0.0],
            cor: [1, 2, 3, 4],
        };
        let v = montar_anotacoes(&[l, l], [1.0, 0.0, 0.0]);
        assert_eq!(v.len(), 4);
        assert_eq!(v[0].posicao, [-1.0, 0.0, 0.0]);
        assert_eq!(v[1].cor, [1, 2, 3, 4]);
    }

    #[test]
    fn origem_muda_quando_a_camera_se_afasta() {
        assert!(!origem_precisa_mudar([0.0; 3], [1000.0, 0.0, 0.0]));
        assert!(origem_precisa_mudar([0.0; 3], [6000.0, 0.0, 0.0]));
    }
}
