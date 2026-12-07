//! O papel de cada layout do DXF: o nome (limpo e único), os grupos de impressão e de limites do
//! LAYOUT (tamanho da folha, mm, escala 1:1) e a janela (VIEWPORT) de cada vista.

use std::collections::HashSet;

use modelo::{FormatoDaPrancha, GrupoDxf, Janela, Prancha};

/// Os caracteres que o AutoCAD recusa no nome de um layout (e a crase, que ele também recusa).
const PROIBIDOS: &str = "<>/\\\":;?*|=,`";

/// O teto de caracteres do nome de um layout no AutoCAD.
pub const MAX_CARACTERES_DO_LAYOUT: usize = 255;

/// O nome do layout de uma prancha: `número - nome`, sem os caracteres que o AutoCAD recusa nem
/// os de controle (viram `-`), sem espaços nas pontas, com no máximo
/// [`MAX_CARACTERES_DO_LAYOUT`] caracteres, e **diferente** de `usados` (sem diferença de
/// maiúsculas; repetido ganha ` (2)`, ` (3)`...) e de `Model`. O nome escolhido entra em `usados`.
pub fn nome_do_layout(numero: u32, nome: &str, usados: &mut HashSet<String>) -> String {
    let limpo: String = format!("{numero} - {nome}")
        .chars()
        .map(|c| {
            if c.is_control() || PROIBIDOS.contains(c) {
                '-'
            } else {
                c
            }
        })
        .collect();
    let base: String = limpo
        .trim()
        .chars()
        .take(MAX_CARACTERES_DO_LAYOUT)
        .collect();
    let base = if base.is_empty() {
        format!("{numero}")
    } else {
        base
    };
    let mut candidato = base.clone();
    let mut k = 2;
    while usados.contains(&candidato.to_lowercase()) || candidato.eq_ignore_ascii_case("Model") {
        let sufixo = format!(" ({k})");
        let corte = MAX_CARACTERES_DO_LAYOUT.saturating_sub(sufixo.chars().count());
        let curto: String = base.chars().take(corte).collect();
        candidato = format!("{curto}{sufixo}");
        k += 1;
    }
    usados.insert(candidato.to_lowercase());
    candidato
}

fn numero(c: i32, v: f64) -> GrupoDxf {
    GrupoDxf::novo(c, format!("{v:?}"))
}

fn inteiro(c: i32, v: i32) -> GrupoDxf {
    GrupoDxf::novo(c, v.to_string())
}

/// O nome de papel ISO que o AutoCAD dá à folha da série A (`ISO_A3_(420.00_x_297.00_MM)`), ou
/// vazio para folha personalizada.
fn nome_do_papel(prancha: &Prancha) -> String {
    let (l, a) = prancha.formato.dimensoes();
    match prancha.formato {
        FormatoDaPrancha::Normalizado { serie, .. } => {
            format!("ISO_{}_({l:.2}_x_{a:.2}_MM)", serie.nome())
        }
        FormatoDaPrancha::Personalizado { .. } => String::new(),
    }
}

/// Os grupos do LAYOUT (AcDbPlotSettings e AcDbLayout) de uma folha do tamanho da prancha:
/// papel de `largura x altura` mm, em mm, rotação 0, plotagem pela **informação do layout**
/// (tipo 5) na escala 1:1 (142 = 143 = 1), sem margem não imprimível (0: quem imprime tem a sua), origem
/// em (0, 0) e limites e extensão iguais à folha.
pub fn grupos_do_layout(nome: &str, ordem: i32, prancha: &Prancha) -> Vec<GrupoDxf> {
    let (l, a) = prancha.formato.dimensoes();
    let mut g = vec![
        GrupoDxf::novo(100, "AcDbPlotSettings"),
        GrupoDxf::novo(1, ""),
        GrupoDxf::novo(2, "None"),
        GrupoDxf::novo(4, nome_do_papel(prancha)),
        GrupoDxf::novo(6, ""),
    ];
    for c in [40, 41, 42, 43] {
        g.push(numero(c, 0.0));
    }
    g.push(numero(44, l));
    g.push(numero(45, a));
    for c in [46, 47, 48, 49, 140, 141] {
        g.push(numero(c, 0.0));
    }
    g.push(numero(142, 1.0));
    g.push(numero(143, 1.0));
    g.push(inteiro(70, 688));
    // Unidades do papel: 1 = mm.
    g.push(inteiro(72, 1));
    g.push(inteiro(73, 0));
    g.push(inteiro(74, 5));
    g.push(GrupoDxf::novo(7, ""));
    // Escala padrão 1:1.
    g.push(inteiro(75, 16));
    g.push(numero(147, 1.0));
    g.push(numero(148, 0.0));
    g.push(numero(149, 0.0));
    g.push(GrupoDxf::novo(100, "AcDbLayout"));
    g.push(GrupoDxf::novo(1, nome));
    g.push(inteiro(70, 1));
    g.push(inteiro(71, ordem));
    g.push(numero(10, 0.0));
    g.push(numero(20, 0.0));
    g.push(numero(11, l));
    g.push(numero(21, a));
    for c in [12, 22, 32, 14, 24, 34] {
        g.push(numero(c, 0.0));
    }
    g.push(numero(15, l));
    g.push(numero(25, a));
    g.push(numero(35, 0.0));
    g.push(numero(146, 0.0));
    for c in [13, 23, 33] {
        g.push(numero(c, 0.0));
    }
    g.push(numero(16, 1.0));
    g.push(numero(26, 0.0));
    g.push(numero(36, 0.0));
    g.push(numero(17, 0.0));
    g.push(numero(27, 1.0));
    g.push(numero(37, 0.0));
    g.push(inteiro(76, 0));
    g
}

/// A janela da própria folha (a de número 1): cobre o papel inteiro e não mostra o modelo.
pub fn janela_da_folha(largura: f64, altura: f64) -> Janela {
    let centro = modelo::Vetor3D::novo(largura / 2.0, altura / 2.0, 0.0);
    Janela {
        centro,
        largura,
        altura,
        numero: 1,
        estado: 1,
        centro_vista: centro,
        altura_vista: altura,
        ..Janela::default()
    }
}

/// O ponto `centro_vista` (grupos 12 e 22) de uma janela cuja vista foi deslocada `(ox, oy)` no
/// modelo do composto: `centro_vista + R(giro) · (ox, oy)`. O `centro_vista` é o ponto **já
/// girado** do modelo que fica no meio da janela (`Centro + S · (R(giro) · (P - alvo) -
/// centro_vista)`, ver `exibicao::janelas`), então o deslocamento entra girado.
pub fn centro_da_vista_deslocada(j: &Janela, ox: f64, oy: f64) -> modelo::Vetor3D {
    let (si, co) = j.giro.to_radians().sin_cos();
    modelo::Vetor3D::novo(
        j.centro_vista.x + co * ox - si * oy,
        j.centro_vista.y + si * ox + co * oy,
        j.centro_vista.z,
    )
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn nome_do_layout_limpa_os_caracteres_proibidos_e_fica_unico() {
        let mut usados = HashSet::new();
        assert_eq!(
            nome_do_layout(1, "Planta <baixa>: 1/50 | sala?", &mut usados),
            "1 - Planta -baixa-- 1-50 - sala-"
        );
        assert_eq!(nome_do_layout(1, "Planta", &mut usados), "1 - Planta");
        assert_eq!(nome_do_layout(1, "planta", &mut usados), "1 - planta (2)");
        assert_eq!(nome_do_layout(1, "PLANTA", &mut usados), "1 - PLANTA (3)");
        let nome = nome_do_layout(2, &"x".repeat(400), &mut usados);
        assert_eq!(nome.chars().count(), MAX_CARACTERES_DO_LAYOUT);
        for c in PROIBIDOS.chars() {
            assert!(!nome.contains(c));
        }
    }

    #[test]
    fn o_papel_da_serie_a_tem_nome_iso() {
        let p = Prancha::nova("X", 1, FormatoDaPrancha::A3_PAISAGEM);
        assert_eq!(nome_do_papel(&p), "ISO_A3_(420.00_x_297.00_MM)");
        let p = Prancha::nova(
            "X",
            1,
            FormatoDaPrancha::Personalizado {
                largura: 500.0,
                altura: 300.0,
            },
        );
        assert_eq!(nome_do_papel(&p), "");
    }

    #[test]
    fn centro_da_vista_gira_o_deslocamento() {
        let j = Janela {
            giro: 90.0,
            centro_vista: modelo::Vetor3D::novo(10.0, 20.0, 0.0),
            ..Janela::default()
        };
        let c = centro_da_vista_deslocada(&j, 1000.0, 0.0);
        assert!((c.x - 10.0).abs() < 1e-9 && (c.y - 1020.0).abs() < 1e-9);
    }
}
