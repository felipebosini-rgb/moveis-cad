//! Montagem dos vértices que vão para a GPU, sem tocar na GPU (por isso é testável sempre).
//!
//! Tudo é convertido de `f64` do mundo para `f32` **relativo a uma origem** (ver
//! [`crate::matematica::relativo_f32`]). Os triângulos saem sem índice (três vértices por
//! triângulo, com a normal da face), o que dá sombreado por face e um id por vértice.

use std::ops::Range;

use crate::cena::{CenaVista, ObjetoVista};
use crate::matematica::{V3, distancia, relativo_f32};
use crate::simplificacao::NiveisDaCena;

/// Vértice de triângulo: posição relativa, normal da face, cor RGBA (sRGB, 0..255) e id.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertice {
    pub posicao: [f32; 3],
    pub normal: [f32; 3],
    pub cor: [u8; 4],
    pub id: u32,
}

/// Vértice de linha: posição relativa, cor RGBA e a cor da face vizinha.
///
/// `cor_face` só serve ao modo Maquete (o traço acompanha a cor da face). Linhas de anotação
/// levam alfa 0 nela, e o shader as deixa como estão.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct VerticeLinha {
    pub posicao: [f32; 3],
    pub cor: [u8; 4],
    pub cor_face: [u8; 4],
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

/// Chama `f(objeto, triângulo do objeto, triângulo global)` para cada triângulo de `tris`, na sequência
/// da cena (objeto a objeto, triângulo a triângulo: a ordem de [`montar_vertices`] e dos blocos de
/// [`crate::blocos`]). Os objetos fora do intervalo não são tocados: montar um bloco custa o que ele
/// tem, não a cena inteira.
pub fn para_cada_triangulo_no_intervalo(
    cena: &CenaVista,
    tris: Range<u32>,
    mut f: impl FnMut(&ObjetoVista, usize, u32),
) {
    let mut inicio = 0u32;
    for o in &cena.objetos {
        if inicio >= tris.end {
            break;
        }
        let fim = inicio + o.malha.triangulos.len() as u32;
        for t in tris.start.max(inicio)..tris.end.min(fim) {
            f(o, (t - inicio) as usize, t);
        }
        inicio = fim;
    }
}

/// Chama `f` com os vértices (3 por triângulo, na ordem de [`montar_vertices`]) dos triângulos `tris` da
/// cena, relativos a `origem`: a faixa que um bloco de GPU ocupa. Sem `Vec`: o renderizador escreve os
/// vértices direto no buffer do bloco, e a cena inteira nunca fica montada na RAM.
pub fn para_cada_vertice_do_intervalo(
    cena: &CenaVista,
    origem: V3,
    tris: Range<u32>,
    mut f: impl FnMut(Vertice),
) {
    para_cada_triangulo_no_intervalo(cena, tris, |o, i, _| {
        let n = o.malha.normal_do_triangulo(i);
        let normal = [n[0] as f32, n[1] as f32, n[2] as f32];
        for k in o.malha.triangulos[i] {
            f(Vertice {
                posicao: relativo_f32(o.malha.posicoes[k as usize], origem),
                normal,
                cor: o.malha.cores[i],
                id: o.id,
            });
        }
    });
}

/// Triângulos da cena inteira, relativos a `origem` (o renderizador monta bloco a bloco, com
/// [`para_cada_vertice_do_intervalo`]).
pub fn montar_vertices(cena: &CenaVista, origem: V3) -> Vec<Vertice> {
    let total = cena
        .objetos
        .iter()
        .map(|o| o.malha.triangulos.len() as u32)
        .sum();
    let mut v = Vec::new();
    para_cada_vertice_do_intervalo(cena, origem, 0..total, |x| v.push(x));
    v
}

/// Chama `f` com os vértices dos níveis simplificados nos triângulos `tris` da sequência dos níveis,
/// relativos a `origem` (a faixa de um bloco dos níveis; ver
/// [`NiveisDaCena::para_cada_nivel_no_intervalo`], na ordem do [`crate::desenho::LayoutDeMalhas`]). Os
/// `niveis` já devem ter passado por [`NiveisDaCena::validar`].
pub fn para_cada_vertice_dos_niveis_do_intervalo(
    cena: &CenaVista,
    niveis: &NiveisDaCena,
    origem: V3,
    tris: Range<u32>,
    mut f: impl FnMut(Vertice),
) {
    niveis.para_cada_nivel_no_intervalo(cena, tris, |i, malha, dentro| {
        let id = cena.objetos[i].id;
        for t in dentro {
            let n = malha.normal_do_triangulo(t);
            let normal = [n[0] as f32, n[1] as f32, n[2] as f32];
            for k in malha.triangulos[t] {
                f(Vertice {
                    posicao: relativo_f32(malha.posicoes[k as usize], origem),
                    normal,
                    cor: malha.cores[t],
                    id,
                });
            }
        }
    });
}

#[inline]
fn chave_aresta(a: u32, b: u32) -> u64 {
    ((a.min(b) as u64) << 32) | (a.max(b) as u64)
}

/// Emite os vértices de aresta de um intervalo de arestas (`intervalo`, índices globais em
/// `0..total_arestas`) sem alocar `Vec<VerticeLinha>` para a cena inteira nem tabelas hash: usa
/// um vetor ordenado de chaves `u64`, um vetor paralelo de cores e um bitset de preenchimento.
pub(crate) fn para_cada_vertice_de_aresta_no_intervalo(
    cena: &CenaVista,
    origem: V3,
    intervalo: Range<usize>,
    mut f: impl FnMut(VerticeLinha),
) {
    let mut base = 0usize;
    for o in &cena.objetos {
        let n = o.malha.arestas.len();
        let fim = base + n;
        if n == 0 || fim <= intervalo.start {
            base = fim;
            continue;
        }
        if base >= intervalo.end {
            break;
        }
        let ini_local = intervalo.start.saturating_sub(base);
        let fim_local = (intervalo.end - base).min(n);

        // Tabela compacta restrita à fatia deste bloco: chaves u64 ordenadas + cores paralelas +
        // bitset de preenchimento.
        let mut chaves: Vec<u64> = o.malha.arestas[ini_local..fim_local]
            .iter()
            .map(|a| chave_aresta(a[0], a[1]))
            .collect();
        chaves.sort_unstable();
        chaves.dedup();
        let mut cores = vec![[0u8; 4]; chaves.len()];
        let mut achou = vec![0u8; chaves.len().div_ceil(8)];

        for (i, t) in o.malha.triangulos.iter().enumerate() {
            let cor = o.malha.cores[i];
            for k in 0..3 {
                let chave = chave_aresta(t[k], t[(k + 1) % 3]);
                if let Ok(idx) = chaves.binary_search(&chave) {
                    let byte = idx >> 3;
                    let mascara = 1u8 << (idx & 7);
                    if (achou[byte] & mascara) == 0 {
                        achou[byte] |= mascara;
                        cores[idx] = cor;
                    }
                }
            }
        }

        for a in &o.malha.arestas[ini_local..fim_local] {
            let chave = chave_aresta(a[0], a[1]);
            let cor = match chaves.binary_search(&chave) {
                Ok(idx) if (achou[idx >> 3] & (1u8 << (idx & 7))) != 0 => cores[idx],
                _ => COR_ARESTA,
            };
            for k in a {
                f(VerticeLinha {
                    posicao: relativo_f32(o.malha.posicoes[*k as usize], origem),
                    cor: COR_ARESTA,
                    cor_face: [cor[0], cor[1], cor[2], 255],
                });
            }
        }
        base = fim;
    }
}

/// Arestas da cena como pares de vértices (lista de linhas), relativas a `origem`. Cada
/// vértice leva a cor da face (o primeiro triângulo que usa a aresta), para o modo Maquete.
pub fn montar_arestas(cena: &CenaVista, origem: V3) -> Vec<VerticeLinha> {
    let total: usize = cena.objetos.iter().map(|o| o.malha.arestas.len()).sum();
    let mut v = Vec::with_capacity(total * 2);
    para_cada_vertice_de_aresta_no_intervalo(cena, origem, 0..total, |vertice| v.push(vertice));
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
                cor_face: [0; 4],
            });
        }
    }
    v
}

/// Distância mínima (mm) do alvo à origem da malha a partir da qual a malha pode ser refeita.
/// O limite real é `max(DISTANCIA_MAXIMA_ORIGEM, 0,5 · distância olho-alvo)`: a precisão em
/// `f32` que importa é **relativa à distância de visão**, e com a câmera a 30 m do alvo a
/// órbita desloca o olho vários metros a cada poucos graus (refazer a malha a cada passo
/// travaria com decorações grandes). Com valores até alguns metros o erro fica abaixo de
/// 0,001 mm.
pub const DISTANCIA_MAXIMA_ORIGEM: f64 = 5_000.0;

/// A origem preferida para uma câmera: o **alvo** (o que se olha), não o olho: o olho anda
/// muito mais que o alvo ao orbitar.
pub fn origem_para(camera: &crate::CameraVista) -> V3 {
    camera.alvo
}

/// Se a origem atual já está longe demais do alvo para a precisão em `f32`: mais que
/// `max(5 m, 0,5 · distância olho-alvo)`.
pub fn origem_precisa_mudar(origem: V3, camera: &crate::CameraVista) -> bool {
    let limite = DISTANCIA_MAXIMA_ORIGEM.max(0.5 * distancia(camera.olho, camera.alvo));
    distancia(origem, camera.alvo) > limite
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
    fn arestas_levam_a_cor_da_face_e_anotacoes_nao() {
        let c = cena_com_caixa([0.0; 3]);
        let a = montar_arestas(&c, [0.0; 3]);
        assert!(a.iter().all(|x| x.cor == COR_ARESTA));
        assert!(a.iter().all(|x| x.cor_face == [10, 20, 30, 255]));
        let l = Linha3d {
            a: [0.0; 3],
            b: [1.0, 0.0, 0.0],
            cor: [9, 9, 9, 255],
        };
        assert!(
            montar_anotacoes(&[l], [0.0; 3])
                .iter()
                .all(|x| x.cor_face[3] == 0)
        );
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

    fn camera_a(distancia_olho_alvo: f64, alvo: V3) -> crate::CameraVista {
        crate::CameraVista {
            olho: [alvo[0], alvo[1] - distancia_olho_alvo, alvo[2]],
            alvo,
            ..crate::CameraVista::default()
        }
    }

    #[test]
    fn origem_muda_quando_o_alvo_se_afasta() {
        assert_eq!(
            origem_para(&camera_a(1000.0, [7.0, 8.0, 9.0])),
            [7.0, 8.0, 9.0]
        );
        assert!(!origem_precisa_mudar(
            [0.0; 3],
            &camera_a(1000.0, [4000.0, 0.0, 0.0])
        ));
        assert!(origem_precisa_mudar(
            [0.0; 3],
            &camera_a(1000.0, [6000.0, 0.0, 0.0])
        ));
    }

    #[test]
    fn limiar_cresce_com_a_distancia_de_visao() {
        // Olho a 40 m do alvo: o limite é 20 m. Um alvo a 15 m da origem não refaz; a 25 m sim.
        assert!(!origem_precisa_mudar(
            [0.0; 3],
            &camera_a(40_000.0, [15_000.0, 0.0, 0.0])
        ));
        assert!(origem_precisa_mudar(
            [0.0; 3],
            &camera_a(40_000.0, [25_000.0, 0.0, 0.0])
        ));
        // E o olho andar muito (órbita) com o alvo parado nunca muda a origem.
        let mut c = camera_a(40_000.0, [0.0; 3]);
        c.olho = [30_000.0, 0.0, 10_000.0];
        assert!(!origem_precisa_mudar([0.0; 3], &c));
    }

    #[test]
    fn arestas_por_intervalo_batem_com_montar_arestas() {
        let mut c = cena_com_caixa([0.0; 3]);
        c.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            "caixa 2".into(),
            MalhaMundo::caixa_orientada(
                &Transformacao::identidade(),
                50.0,
                40.0,
                30.0,
                [5, 6, 7, 255],
            ),
        );
        let tudo = montar_arestas(&c, [0.0; 3]);
        let total_arestas: usize = c.objetos.iter().map(|o| o.malha.arestas.len()).sum();
        let mut fatiado = Vec::new();
        let meio = total_arestas / 2;
        para_cada_vertice_de_aresta_no_intervalo(&c, [0.0; 3], 0..meio, |v| fatiado.push(v));
        para_cada_vertice_de_aresta_no_intervalo(&c, [0.0; 3], meio..total_arestas, |v| {
            fatiado.push(v)
        });
        assert_eq!(fatiado, tudo);
    }
}
