//! Tipos de seta das cotas (DIMBLK 342, DIMBLK1 343, DIMBLK2 344 e DIMLDRBLK 341).
//!
//! O estilo e o ajuste da cota guardam o **nome** do bloco da seta (vazio = seta cheia, o
//! padrão). No DXF o nome vira o handle do `BLOCK_RECORD`. As 19 setas do AutoCAD são criadas aqui
//! quando o desenho não tem o bloco. O desenho de cada uma foi conferido com o que o AutoCAD 2020
//! grava (`tests/dxf/autocad-2020-setas-r2000.dxf`): ponta em (0, 0), seta apontando para +X,
//! tamanho 1; a cota insere o bloco com escala DIMASZ x DIMSCALE.

use crate::documento::Bloco;
use crate::documento::{
    Arco, COR_POR_BLOCO, Circulo, Documento2D, ESPESSURA_POR_BLOCO, Entidade2D, Forma2D, Linha,
    Polilinha, Propriedades, Solido, Vetor3D,
};

/// Nomes dos blocos das setas do AutoCAD, sem a seta cheia (que não é bloco).
pub const NOMES_DE_SETA: [&str; 19] = [
    "_ClosedBlank",
    "_Closed",
    "_Dot",
    "_ArchTick",
    "_Oblique",
    "_Open",
    "_Origin",
    "_Origin2",
    "_Open90",
    "_Open30",
    "_DotSmall",
    "_DotBlank",
    "_Small",
    "_BoxBlank",
    "_BoxFilled",
    "_DatumBlank",
    "_DatumFilled",
    "_Integral",
    "_None",
];

/// Nome como o AutoCAD grava o bloco: `_OPEN`, `Open` e `_open` viram `_Open`; vazio, `.` e
/// `ClosedFilled` viram `""` (seta cheia). Bloco do usuário fica como está (sem os espaços das
/// pontas).
pub fn nome_da_seta(nome: &str) -> String {
    let n = nome.trim();
    if n.is_empty()
        || n == "."
        || n.eq_ignore_ascii_case("ClosedFilled")
        || n.eq_ignore_ascii_case("_ClosedFilled")
    {
        return String::new();
    }
    let com_sublinhado = format!("_{n}");
    for padrao in NOMES_DE_SETA {
        if n.eq_ignore_ascii_case(padrao) || com_sublinhado.eq_ignore_ascii_case(padrao) {
            return padrao.to_owned();
        }
    }
    n.to_owned()
}

/// A linha de cota para antes da seta (encurta DIMASZ)? Os tiques, os pontos pequenos, a
/// integral e a sem seta não encurtam (conferido no AutoCAD 2020).
pub fn seta_encurta_linha(nome: &str) -> bool {
    !matches!(
        nome_da_seta(nome).as_str(),
        "_ArchTick" | "_Oblique" | "_DotSmall" | "_Small" | "_Integral" | "_None"
    )
}

/// Propriedades das entidades dos blocos de seta: camada 0, tudo por bloco.
fn por_bloco() -> Propriedades {
    Propriedades {
        camada: "0".into(),
        cor: COR_POR_BLOCO,
        tipo_linha: "ByBlock".into(),
        espessura: ESPESSURA_POR_BLOCO,
        ..Propriedades::default()
    }
}

fn v(x: f64, y: f64) -> Vetor3D {
    Vetor3D::novo(x, y, 0.0)
}

fn linha(ax: f64, ay: f64, bx: f64, by: f64) -> Forma2D {
    Forma2D::Linha(Linha {
        inicio: v(ax, ay),
        fim: v(bx, by),
    })
}

/// Cabo da seta: de (x, 0) até (-1, 0).
fn cabo(x: f64) -> Forma2D {
    linha(x, 0.0, -1.0, 0.0)
}

fn circulo(r: f64) -> Forma2D {
    Forma2D::Circulo(Circulo {
        centro: v(0.0, 0.0),
        raio: r,
    })
}

/// Ponto cheio: polilinha fechada de dois meios círculos, largura 0,5.
fn ponto(r: f64) -> Forma2D {
    let mut p = Polilinha::default();
    p.acrescentar(-r / 2.0, 0.0, 1.0);
    p.acrescentar(r / 2.0, 0.0, 1.0);
    p.fechada = true;
    p.largura_constante = 0.5;
    Forma2D::Polilinha(p)
}

fn solido(c: [(f64, f64); 4]) -> Forma2D {
    Forma2D::Solido(Solido {
        cantos: [
            v(c[0].0, c[0].1),
            v(c[1].0, c[1].1),
            v(c[2].0, c[2].1),
            v(c[3].0, c[3].1),
        ],
    })
}

fn arco(cx: f64, cy: f64, a1: f64, a2: f64) -> Forma2D {
    Forma2D::Arco(Arco {
        centro: v(cx, cy),
        raio: 0.45416667,
        angulo_inicio: a1,
        angulo_fim: a2,
    })
}

/// Monta o bloco de uma seta do AutoCAD pelo nome (já normalizado); `None` se o nome não é de
/// uma das 19.
fn bloco_da_seta(nome: &str) -> Option<Bloco> {
    // Tangente de 15 graus (seta de 30) e de 30 graus (datum), com os 8 algarismos do AutoCAD.
    const SEXTO: f64 = 1.0 / 6.0;
    const TG15: f64 = 0.26794919;
    const DATUM: f64 = 0.57735027;

    let nome = NOMES_DE_SETA.iter().find(|n| **n == nome)?;
    let formas: Vec<Forma2D> = match *nome {
        "_ClosedBlank" => vec![
            linha(-1.0, SEXTO, 0.0, 0.0),
            linha(0.0, 0.0, -1.0, -SEXTO),
            linha(-1.0, SEXTO, -1.0, -SEXTO),
        ],
        "_Closed" => vec![
            linha(-1.0, SEXTO, 0.0, 0.0),
            linha(0.0, 0.0, -1.0, -SEXTO),
            linha(-1.0, SEXTO, -1.0, -SEXTO),
            linha(0.0, 0.0, -1.0, 0.0),
        ],
        "_Dot" => vec![ponto(0.5), cabo(-0.5)],
        "_ArchTick" => {
            // Traço grosso: polilinha aberta de largura 0,15.
            let mut p = Polilinha::default();
            p.acrescentar(-0.5, -0.5, 0.0);
            p.acrescentar(0.5, 0.5, 0.0);
            p.largura_constante = 0.15;
            vec![Forma2D::Polilinha(p)]
        }
        "_Oblique" => vec![linha(-0.5, -0.5, 0.5, 0.5)],
        "_Open" => vec![
            linha(-1.0, SEXTO, 0.0, 0.0),
            linha(-1.0, -SEXTO, 0.0, 0.0),
            linha(0.0, 0.0, -1.0, 0.0),
        ],
        "_Origin" => vec![circulo(0.5), linha(0.0, 0.0, -1.0, 0.0)],
        "_Origin2" => vec![circulo(0.5), circulo(0.25), cabo(-0.5)],
        "_Open90" => vec![
            linha(-0.5, 0.5, 0.0, 0.0),
            linha(0.0, 0.0, -0.5, -0.5),
            linha(0.0, 0.0, -1.0, 0.0),
        ],
        "_Open30" => vec![
            linha(-1.0, TG15, 0.0, 0.0),
            linha(0.0, 0.0, -1.0, -TG15),
            linha(0.0, 0.0, -1.0, 0.0),
        ],
        "_DotSmall" => vec![ponto(0.125)],
        "_DotBlank" => vec![circulo(0.5), cabo(-0.5)],
        "_Small" => vec![circulo(0.25)],
        "_BoxBlank" => vec![
            linha(-0.5, -0.5, 0.5, -0.5),
            linha(0.5, -0.5, 0.5, 0.5),
            linha(0.5, 0.5, -0.5, 0.5),
            linha(-0.5, 0.5, -0.5, -0.5),
            cabo(-0.5),
        ],
        "_BoxFilled" => vec![
            solido([(-0.5, 0.5), (0.5, 0.5), (-0.5, -0.5), (0.5, -0.5)]),
            cabo(-0.5),
        ],
        "_DatumBlank" => vec![
            linha(0.0, DATUM, -1.0, 0.0),
            linha(-1.0, 0.0, 0.0, -DATUM),
            linha(0.0, -DATUM, 0.0, DATUM),
        ],
        "_DatumFilled" => vec![solido([
            (0.0, DATUM),
            (-1.0, 0.0),
            (0.0, -DATUM),
            (0.0, -DATUM),
        ])],
        "_Integral" => vec![
            arco(0.44488802, -0.09133463, 102.0, 168.0),
            arco(-0.44488802, 0.09133463, 282.0, 348.0),
        ],
        // "_None": bloco vazio.
        _ => Vec::new(),
    };
    let mut b = Bloco::novo(*nome);
    b.entidades = formas
        .into_iter()
        .map(|f| Entidade2D::com_propriedades(f, por_bloco()))
        .collect();
    Some(b)
}

/// Garante que o bloco da seta existe no desenho. Seta cheia: `true`, sem bloco. Seta do AutoCAD
/// que falta: cria o bloco e devolve `true`. Bloco do usuário que não existe: `false`.
pub fn garantir_bloco_de_seta(documento: &mut Documento2D, nome: &str) -> bool {
    let n = nome_da_seta(nome);
    if n.is_empty() || documento.bloco(&n).is_some() {
        return true;
    }
    match bloco_da_seta(&n) {
        Some(b) => {
            documento.blocos.push(b);
            true
        }
        None => false,
    }
}
