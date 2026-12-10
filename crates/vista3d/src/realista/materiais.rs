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
//! | 2 | emissão: cor linear × luminância em cd/m², e a rotação extra do padrão (rad) em `w` |
//! | 3 | textura: camada de cor + 1 (0 = sem textura), tamanho U e V em mm, camada de normal + 1 (0 = sem) |
//!
//! Cada **vértice** leva o índice da aparência (`u32`, 0 = "só a cor do vértice") e o UV em mm
//! ([`DadosVertice`], 12 bytes); os índices acima da capacidade da textura viram 0.

use std::ops::Range;

use crate::cena::CenaVista;

/// Onde uma textura da cena ficou nos arrays da GPU (camadas), ou `None` se não pôde ser usada
/// (imagem ruim, fora do orçamento): a aparência cai na cor do material.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CamadasDaTextura {
    pub cor: u32,
    pub normal: Option<u32>,
}

/// Dados por vértice do Realista (buffer próprio, 12 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct DadosVertice {
    pub aparencia: u32,
    /// UV em mm (`u` ao longo do veio), no sistema local da peça.
    pub uv: [f32; 2],
}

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

/// Os texels `Rgba32Float` da tabela (4 `f32` por texel), na ordem da textura. `camadas[i]` diz
/// onde ficou a textura `i` da cena (`None` = sem textura).
pub fn texels_da_tabela(cena: &CenaVista, camadas: &[Option<CamadasDaTextura>]) -> Vec<f32> {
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
            a.veio.map_or(0.0, |v| v.direcao_graus.to_radians()),
        ];
        let textura = a.textura_cor.and_then(|i| {
            let c = (*camadas.get(i as usize)?)?;
            let t = cena.texturas.get(i as usize)?;
            Some((c, t))
        });
        let t3 = match textura {
            Some((c, t)) => {
                let (u, v) = (t.tamanho_mm[0], t.tamanho_mm[1]);
                let escala = a.veio.map_or(0.0, |v| v.escala_mm);
                [
                    c.cor as f32 + 1.0,
                    if escala > 0.0 { escala } else { u.max(1.0) },
                    v.max(1.0),
                    c.normal.map_or(0.0, |n| n as f32 + 1.0),
                ]
            }
            None => [0.0; 4],
        };
        for (i, t) in [t0, t1, t2, t3].iter().enumerate() {
            v[base + i * 4..base + i * 4 + 4].copy_from_slice(t);
        }
    }
    v
}

/// Os dados de cada vértice (índice de aparência e UV em mm), na ordem de
/// [`crate::montagem::montar_vertices`] (objeto a objeto, triângulo a triângulo, três vértices por
/// triângulo).
pub fn dados_por_vertice(cena: &CenaVista) -> Vec<DadosVertice> {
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
            let uv = o.malha.uv_do_triangulo(i, o.caixa.min);
            for u in uv {
                v.push(DadosVertice {
                    aparencia: id,
                    uv: u,
                });
            }
        }
    }
    v
}

/// Os dados por vértice dos níveis simplificados, na ordem de
/// [`crate::montagem::montar_vertices_dos_niveis`]. O UV por projeção de caixa usa a origem da
/// caixa do objeto **completo**, como a malha completa, para a textura não mudar de um nível a
/// outro.
pub fn dados_por_vertice_dos_niveis(
    cena: &CenaVista,
    niveis: &crate::simplificacao::NiveisDaCena,
) -> Vec<DadosVertice> {
    let mut v = Vec::new();
    niveis.para_cada_nivel(cena, |i, _, malha| {
        let origem_uv = cena.objetos[i].caixa.min;
        for t in 0..malha.triangulos.len() {
            let id = malha.aparencia_do_triangulo(t);
            let id = if (id as usize) <= cena.aparencias.len().min(CAPACIDADE) {
                id
            } else {
                0
            };
            for uv in malha.uv_do_triangulo(t, origem_uv) {
                v.push(DadosVertice { aparencia: id, uv });
            }
        }
    });
    v
}

/// Transparência a partir da qual um triângulo vai para o passe de vidro.
pub const LIMIAR_VIDRO: f32 = 0.02;
/// Reflexo a partir do qual uma superfície plana é espelho.
pub const LIMIAR_ESPELHO: f32 = 0.5;

/// O triângulo (de aparência `id`) é de vidro? Mesmo critério de [`indices_opacos_e_vidro`].
fn vidro_do_triangulo(cena: &CenaVista, id: u32) -> bool {
    let id = id as usize;
    id > 0
        && id <= cena.aparencias.len().min(CAPACIDADE)
        && cena.aparencias[id - 1].transparencia > LIMIAR_VIDRO
}

/// Os índices (de vértice, na ordem de [`dados_por_vertice`]) dos triângulos opacos e dos de
/// vidro (`transparencia` > [`LIMIAR_VIDRO`]). O vidro não entra nos passes de profundidade nem de
/// sombra: não esconde o que está atrás e não projeta sombra (aproximação documentada).
pub fn indices_opacos_e_vidro(cena: &CenaVista) -> (Vec<u32>, Vec<u32>) {
    let (mut opacos, mut vidro) = (Vec::new(), Vec::new());
    let mut base = 0u32;
    for o in &cena.objetos {
        for i in 0..o.malha.triangulos.len() {
            let destino = if vidro_do_triangulo(cena, o.malha.aparencia_do_triangulo(i)) {
                &mut vidro
            } else {
                &mut opacos
            };
            destino.extend_from_slice(&[base, base + 1, base + 2]);
            base += 3;
        }
    }
    (opacos, vidro)
}

/// Os índices opacos e de vidro de cada bloco (ver [`crate::blocos`]), na mesma ordem de
/// [`indices_opacos_e_vidro`], mas **locais ao bloco**: o vértice `v` da cena vira `v` menos o primeiro
/// vértice do bloco (cada triângulo está inteiro num bloco). `blocos` são intervalos de triângulos
/// contíguos cobrindo a cena.
pub fn indices_por_bloco(cena: &CenaVista, blocos: &[Range<u32>]) -> Vec<(Vec<u32>, Vec<u32>)> {
    let mut saida: Vec<(Vec<u32>, Vec<u32>)> = vec![(Vec::new(), Vec::new()); blocos.len()];
    let mut t = 0u32;
    for o in &cena.objetos {
        for i in 0..o.malha.triangulos.len() {
            let k = crate::blocos::bloco_de(blocos, t);
            let base = 3 * (t - blocos[k].start);
            let destino = if vidro_do_triangulo(cena, o.malha.aparencia_do_triangulo(i)) {
                &mut saida[k].1
            } else {
                &mut saida[k].0
            };
            destino.extend_from_slice(&[base, base + 1, base + 2]);
            t += 1;
        }
    }
    saida
}

/// Quantos triângulos da cena são de vidro.
pub fn triangulos_de_vidro(cena: &CenaVista) -> usize {
    indices_opacos_e_vidro(cena).1.len() / 3
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::cena::{Aparencia, MalhaMundo, ReferenciaObjeto, VeioAparencia};
    use crate::realista::texturas::TexturaCena;
    use modelo::{Id, PadraoMaterial, Transformacao};

    fn cena() -> CenaVista {
        let mut c = CenaVista::vazia();
        let mut inox = Aparencia::opaca("inox", [200, 200, 205], 0.3, 1.0);
        inox.emissao = [1.0, 0.5, 0.0];
        inox.intensidade_emissao = 100.0;
        inox.veio = Some(VeioAparencia {
            direcao_graus: 90.0,
            escala_mm: 300.0,
        });
        inox.textura_cor = Some(0);
        c.adicionar_textura(TexturaCena::gerada(PadraoMaterial::MetalEscovado {
            cor: [200; 3],
            semente: 0,
        }));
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
        let camadas = [Some(CamadasDaTextura {
            cor: 4,
            normal: Some(2),
        })];
        let t = texels_da_tabela(&c, &camadas);
        assert_eq!(t.len(), 1024 * 4);
        // Cor base 200/255 em sRGB vale ~0,578 em linear.
        assert!((t[0] - 0.578).abs() < 0.002, "{}", t[0]);
        assert_eq!(t[3], 1.0);
        assert_eq!((t[4], t[5]), (0.3, 1.0));
        assert_eq!(&t[8..11], &[100.0, 50.0, 0.0]);
        // Rotação extra do veio (90 graus) em t2.w; textura: camada de cor + 1, tamanho em mm
        // (o `escala_mm` do veio troca o U) e camada de normal + 1.
        assert!((t[11] - std::f32::consts::FRAC_PI_2).abs() < 1e-6);
        assert_eq!(&t[12..16], &[5.0, 300.0, 600.0, 3.0]);
        // As demais posições ficam zeradas.
        assert!(t[16..].iter().all(|v| *v == 0.0));
        // Textura que não coube na GPU: a aparência fica sem textura.
        let t = texels_da_tabela(&c, &[None]);
        assert_eq!(&t[12..16], &[0.0; 4]);
    }

    #[test]
    fn cada_vertice_leva_o_indice_da_aparencia_do_seu_triangulo() {
        let c = cena();
        let v = dados_por_vertice(&c);
        assert_eq!(v.len(), 2 * 12 * 3);
        assert!(v[..36].iter().all(|d| d.aparencia == 1));
        assert!(v[36..].iter().all(|d| d.aparencia == 0));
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
        assert!(dados_por_vertice(&c)[..36].iter().all(|d| d.aparencia == 0));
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

    #[test]
    fn o_vidro_vai_para_a_lista_dele_e_o_resto_fica_opaco() {
        let mut c = CenaVista::vazia();
        let mut vidro = Aparencia::opaca("vidro", [255; 3], 0.05, 0.0);
        vidro.transparencia = 0.9;
        let v = c.adicionar_aparencia(vidro);
        let o = c.adicionar_aparencia(Aparencia::opaca("madeira", [150, 100, 50], 0.7, 0.0));
        for (nome, id) in [("a", o), ("b", v), ("c", 0)] {
            let m =
                MalhaMundo::caixa_orientada(&Transformacao::identidade(), 1.0, 1.0, 1.0, [1; 4]);
            let m = if id == 0 { m } else { m.com_aparencia(id) };
            c.adicionar(
                ReferenciaObjeto::Decoracao { malha: Id::novo() },
                nome.into(),
                m,
            );
        }
        let (opacos, vidro) = indices_opacos_e_vidro(&c);
        // Uma caixa tem 12 triângulos: 36 vértices.
        assert_eq!(vidro.len(), 36);
        assert_eq!(opacos.len(), 72);
        assert_eq!(triangulos_de_vidro(&c), 12);
        // O vidro é o segundo objeto: vértices 36..72; cada triângulo usa 3 vértices seguidos.
        assert_eq!(vidro[0], 36);
        assert_eq!(*vidro.last().expect("vidro"), 71);
        assert_eq!(opacos[36], 72);
        // Nenhum índice repetido nem perdido.
        let mut todos: Vec<u32> = opacos.iter().chain(&vidro).copied().collect();
        todos.sort_unstable();
        assert_eq!(todos, (0..108).collect::<Vec<u32>>());
        // Sem vidro, a lista dele é vazia.
        assert_eq!(triangulos_de_vidro(&cena()), 0);
    }
}
