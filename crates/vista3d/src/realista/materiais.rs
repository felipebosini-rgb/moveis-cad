//! A tabela de aparências da cena como a GPU a lê.
//!
//! Cada aparência ([`crate::cena::Aparencia`]) vira 4 texels `Rgba32Float` de uma textura de
//! largura [`MATERIAIS_POR_LINHA`] × 4 texels (a GPU só faz `textureLoad`, sem filtro; `f32`
//! cheio não é filtrável e não precisa ser):
//!
//! | texel | conteúdo |
//! |---|---|
//! | 0 | cor base **linear** (rgb) e opacidade |
//! | 1 | rugosidade, metálico, reflexo (PR 2), transparência (PR 2) |
//! | 2 | emissão: cor linear × luminância em cd/m² |
//! | 3 | reservado ao PR 2: textura (índice + 1; 0 = sem), direção do veio, escala do veio, 0 |
//!
//! Cada **vértice** leva só o índice da aparência (`u32`, 0 = "só a cor do vértice"); os
//! índices acima da capacidade da textura viram 0.

use crate::cena::CenaVista;

/// Aparências por linha da textura.
pub const MATERIAIS_POR_LINHA: usize = 256;
/// Linhas máximas (o limite `max_texture_dimension_2d` do Slint é 2048).
pub const LINHAS_MAXIMAS: usize = 2048;
/// Capacidade da tabela.
pub const CAPACIDADE: usize = MATERIAIS_POR_LINHA * LINHAS_MAXIMAS;

/// sRGB (0..255) → linear.
pub fn srgb_para_linear(v: u8) -> f32 {
    let c = f32::from(v) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Dimensões `(largura, altura)` em texels da textura de materiais para `n` aparências.
pub fn dimensoes_da_textura(n: usize) -> (u32, u32) {
    let linhas = n.min(CAPACIDADE).div_ceil(MATERIAIS_POR_LINHA).max(1);
    ((MATERIAIS_POR_LINHA * 4) as u32, linhas as u32)
}

/// Os texels `Rgba32Float` da tabela (4 `f32` por texel), na ordem da textura.
pub fn texels_da_tabela(cena: &CenaVista) -> Vec<f32> {
    let (largura, altura) = dimensoes_da_textura(cena.aparencias.len());
    let mut v = vec![0.0f32; (largura * altura * 4) as usize];
    for (k, a) in cena.aparencias.iter().take(CAPACIDADE).enumerate() {
        let (x, y) = ((k % MATERIAIS_POR_LINHA) * 4, k / MATERIAIS_POR_LINHA);
        let base = (y * largura as usize + x) * 4;
        let t0 = [
            srgb_para_linear(a.cor_base[0]),
            srgb_para_linear(a.cor_base[1]),
            srgb_para_linear(a.cor_base[2]),
            f32::from(a.cor_base[3]) / 255.0,
        ];
        let t1 = [
            a.rugosidade.clamp(0.0, 1.0),
            a.metalico.clamp(0.0, 1.0),
            a.reflexo.clamp(0.0, 1.0),
            a.transparencia.clamp(0.0, 1.0),
        ];
        let lum = a.intensidade_emissao.max(0.0);
        let t2 = [
            a.emissao[0].max(0.0) * lum,
            a.emissao[1].max(0.0) * lum,
            a.emissao[2].max(0.0) * lum,
            0.0,
        ];
        let t3 = [
            a.textura_cor.map_or(0.0, |t| t as f32 + 1.0),
            a.veio.map_or(0.0, |v| v.direcao_graus),
            a.veio.map_or(0.0, |v| v.escala_mm),
            0.0,
        ];
        for (i, t) in [t0, t1, t2, t3].iter().enumerate() {
            v[base + i * 4..base + i * 4 + 4].copy_from_slice(t);
        }
    }
    v
}

/// O índice de aparência de cada vértice, na ordem de [`crate::montagem::montar_vertices`]
/// (objeto a objeto, triângulo a triângulo, três vértices por triângulo).
pub fn aparencia_por_vertice(cena: &CenaVista) -> Vec<u32> {
    let total: usize = cena.objetos.iter().map(|o| o.malha.triangulos.len()).sum();
    let mut v = Vec::with_capacity(total * 3);
    for o in &cena.objetos {
        for i in 0..o.malha.triangulos.len() {
            let id = o.malha.aparencia_do_triangulo(i);
            let id = if (id as usize) <= cena.aparencias.len().min(CAPACIDADE) {
                id
            } else {
                0
            };
            v.extend_from_slice(&[id; 3]);
        }
    }
    v
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::cena::{Aparencia, MalhaMundo, ReferenciaObjeto, VeioAparencia};
    use modelo::{Id, Transformacao};

    fn cena() -> CenaVista {
        let mut c = CenaVista::vazia();
        let mut inox = Aparencia::opaca("inox", [200, 200, 205], 0.3, 1.0);
        inox.emissao = [1.0, 0.5, 0.0];
        inox.intensidade_emissao = 100.0;
        inox.veio = Some(VeioAparencia {
            direcao_graus: 90.0,
            escala_mm: 300.0,
        });
        inox.textura_cor = Some(4);
        let a = c.adicionar_aparencia(inox);
        c.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            "a".into(),
            MalhaMundo::caixa_orientada(&Transformacao::identidade(), 1.0, 1.0, 1.0, [1; 4])
                .com_aparencia(a),
        );
        c.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            "b".into(),
            MalhaMundo::caixa_orientada(&Transformacao::identidade(), 1.0, 1.0, 1.0, [1; 4]),
        );
        c
    }

    #[test]
    fn a_tabela_guarda_cor_linear_rugosidade_emissao_e_os_campos_do_pr2() {
        let c = cena();
        let (l, a) = dimensoes_da_textura(c.aparencias.len());
        assert_eq!((l, a), (1024, 1));
        let t = texels_da_tabela(&c);
        assert_eq!(t.len(), 1024 * 4);
        // Cor base 200/255 em sRGB vale ~0,578 em linear.
        assert!((t[0] - 0.578).abs() < 0.002, "{}", t[0]);
        assert_eq!(t[3], 1.0);
        assert_eq!((t[4], t[5]), (0.3, 1.0));
        assert_eq!(&t[8..11], &[100.0, 50.0, 0.0]);
        assert_eq!(&t[12..15], &[5.0, 90.0, 300.0]);
        // As demais posições ficam zeradas.
        assert!(t[16..].iter().all(|v| *v == 0.0));
    }

    #[test]
    fn cada_vertice_leva_o_indice_da_aparencia_do_seu_triangulo() {
        let c = cena();
        let v = aparencia_por_vertice(&c);
        assert_eq!(v.len(), 2 * 12 * 3);
        assert!(v[..36].iter().all(|i| *i == 1));
        assert!(v[36..].iter().all(|i| *i == 0));
        // Mesma contagem que a montagem de vértices.
        assert_eq!(
            v.len(),
            crate::montagem::montar_vertices(&c, [0.0; 3]).len()
        );
    }

    #[test]
    fn indice_fora_da_tabela_vira_zero_e_tabela_grande_ganha_linhas() {
        let mut c = cena();
        c.objetos[0].malha = c.objetos[0].malha.clone().com_aparencia(99);
        assert!(aparencia_por_vertice(&c)[..36].iter().all(|i| *i == 0));
        assert_eq!(dimensoes_da_textura(0), (1024, 1));
        assert_eq!(dimensoes_da_textura(256), (1024, 1));
        assert_eq!(dimensoes_da_textura(257), (1024, 2));
        assert_eq!(
            dimensoes_da_textura(usize::MAX),
            (1024, LINHAS_MAXIMAS as u32)
        );
    }

    #[test]
    fn srgb_para_linear_confere() {
        assert_eq!(srgb_para_linear(0), 0.0);
        assert!((srgb_para_linear(255) - 1.0).abs() < 1e-6);
        assert!((srgb_para_linear(128) - 0.2159).abs() < 0.001);
    }
}
