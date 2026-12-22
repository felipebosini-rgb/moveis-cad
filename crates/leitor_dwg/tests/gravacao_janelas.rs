//! Prova dos layouts e das janelas do DWG gravado pela ponte (`gravar_dwg_sem_protecao`), nas quatro
//! versões (2000, 2010, 2013 e 2018), com a amostra `prancha` (duas pranchas, A3 e A4) e com a amostra
//! `janelas` (margens e giro de plotagem do DXF de origem).
//!
//! Cada layout do DWG lido é comparado com o mesmo layout do documento da ponte e com valores
//! literais, e cada janela (VIEWPORT) também. Nas amostras `prancha` e `janelas`, cada folha e cada
//! janela do DWG são comparadas com o documento de origem (não com a ponte): folha pelo nome, janela
//! pelo número. O complemento da camada congelada tem um teste próprio, que mostra que, sem ele, a
//! camada congelada some na leitura do DXF.

mod comum;

use std::io::Cursor;

use acadrust::entities::{EntityType, Viewport};
use acadrust::objects::{Layout, ObjectType};
use acadrust::types::{DxfVersion, Handle};
use acadrust::{CadDocument, DxfReader};
use leitor_dwg::gravacao::{VersaoDwg, gravar_dwg_sem_protecao, montar_ponte};
use modelo::{Documento2D, Folha, Forma2D, Janela};

/// A versão da `acadrust` que o cabeçalho do DWG lido deve trazer.
fn versao_da_biblioteca(versao: VersaoDwg) -> DxfVersion {
    match versao {
        VersaoDwg::R2000 => DxfVersion::AC1015,
        VersaoDwg::R2010 => DxfVersion::AC1024,
        VersaoDwg::R2013 => DxfVersion::AC1027,
        VersaoDwg::R2018 => DxfVersion::AC1032,
    }
}

fn perto(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

/// Os layouts das pranchas (sem o layout do modelo), na ordem das abas.
fn layouts(doc: &CadDocument) -> Vec<&Layout> {
    let mut lista: Vec<&Layout> = doc
        .objects
        .values()
        .filter_map(|o| match o {
            ObjectType::Layout(l) if l.name != "Model" => Some(l),
            _ => None,
        })
        .collect();
    lista.sort_by_key(|l| l.tab_order);
    lista
}

/// As janelas (VIEWPORT) de um layout, pelo bloco do layout, sem a janela da própria folha (id 1),
/// na ordem do número.
fn janelas_do_layout(doc: &CadDocument, bloco: Handle) -> Vec<&Viewport> {
    let mut lista: Vec<&Viewport> = doc
        .entities()
        .filter_map(|e| match e {
            EntityType::Viewport(v) if v.common.owner_handle == bloco && v.id != 1 => {
                Some(v.as_ref())
            }
            _ => None,
        })
        .collect();
    lista.sort_by_key(|v| v.id);
    lista
}

/// O nome das camadas congeladas na janela, pelos handles, em ordem.
fn camadas_congeladas(doc: &CadDocument, janela: &Viewport) -> Vec<String> {
    let mut nomes: Vec<String> = janela
        .frozen_layers
        .iter()
        .filter_map(|h| {
            doc.layers
                .iter()
                .find(|c| c.handle == *h)
                .map(|c| c.name.clone())
        })
        .collect();
    nomes.sort();
    nomes
}

/// O círculo que recorta a janela, pelo handle do contorno (`None` se não há contorno circular).
fn circulo_do_recorte(doc: &CadDocument, janela: &Viewport) -> Option<(f64, f64, f64)> {
    let alvo = doc
        .entities()
        .find(|e| e.common().handle == janela.clip_boundary_handle)?;
    match alvo {
        EntityType::Circle(c) => Some((c.center.x, c.center.y, c.radius)),
        _ => None,
    }
}

/// As margens de plotagem do layout: esquerda, inferior, direita e superior.
fn margens(l: &Layout) -> [f64; 4] {
    [
        l.plot_margin_left,
        l.plot_margin_bottom,
        l.plot_margin_right,
        l.plot_margin_top,
    ]
}

/// Um layout da amostra `prancha` como deve sair: nome, ordem, papel em mm e nome do papel.
struct LayoutEsperado {
    nome: &'static str,
    ordem: i16,
    largura: f64,
    altura: f64,
    papel: &'static str,
}

const LAYOUTS_PRANCHA: [LayoutEsperado; 2] = [
    LayoutEsperado {
        nome: "1 - Planta e elevação",
        ordem: 1,
        largura: 420.0,
        altura: 297.0,
        papel: "ISO_A3_(420.00_x_297.00_MM)",
    },
    LayoutEsperado {
        nome: "2 - Detalhe",
        ordem: 2,
        largura: 297.0,
        altura: 210.0,
        papel: "ISO_A4_(297.00_x_210.00_MM)",
    },
];

/// Uma janela da amostra `prancha` como deve sair. `altura_vista` é o denominador da escala vezes a
/// altura da janela (None quando a janela não tem escala). `recorte` é o círculo do contorno.
struct JanelaEsperada {
    numero: i16,
    centro: (f64, f64),
    tamanho: (f64, f64),
    altura_vista: Option<f64>,
    giro_graus: f64,
    travada: bool,
    ligada: bool,
    congeladas: &'static [&'static str],
    recorte: Option<(f64, f64, f64)>,
}

/// A folha A3: a planta travada (2) e a elevação com `AX-PAREDE` congelada só nela (3).
const JANELAS_A3: [JanelaEsperada; 2] = [
    JanelaEsperada {
        numero: 2,
        centro: (95.0, 160.0),
        tamanho: (130.0, 120.0),
        altura_vista: Some(6000.0),
        giro_graus: 0.0,
        travada: true,
        ligada: true,
        congeladas: &[],
        recorte: None,
    },
    JanelaEsperada {
        numero: 3,
        centro: (290.0, 175.0),
        tamanho: (240.0, 130.0),
        altura_vista: Some(3250.0),
        giro_graus: 0.0,
        travada: false,
        ligada: true,
        congeladas: &["AX-PAREDE"],
        recorte: None,
    },
];

/// A folha A4: a planta girada 30 graus com contorno circular (2), a elevação (3) e a desligada (4).
const JANELAS_A4: [JanelaEsperada; 3] = [
    JanelaEsperada {
        numero: 2,
        centro: (80.0, 110.0),
        tamanho: (120.0, 100.0),
        altura_vista: Some(5000.0),
        giro_graus: 30.0,
        travada: false,
        ligada: true,
        congeladas: &[],
        recorte: Some((80.0, 110.0, 40.0)),
    },
    JanelaEsperada {
        numero: 3,
        centro: (200.0, 110.0),
        tamanho: (150.0, 80.0),
        altura_vista: Some(2000.0),
        giro_graus: 0.0,
        travada: false,
        ligada: true,
        congeladas: &[],
        recorte: None,
    },
    JanelaEsperada {
        numero: 4,
        centro: (60.0, 190.0),
        tamanho: (60.0, 30.0),
        altura_vista: None,
        giro_graus: 0.0,
        travada: false,
        ligada: false,
        congeladas: &[],
        recorte: None,
    },
];

/// Confere um layout contra os valores literais da folha (`grupos_do_layout`): nome, ordem, papel,
/// margens zeradas, escala 1:1, plotagem pela informação do layout (tipo 5), unidade mm, giro 0 e
/// limites iguais à folha.
fn conferir_layout_literal(versao: &str, l: &Layout, esperado: &LayoutEsperado) {
    let nome = esperado.nome;
    assert_eq!(l.name, esperado.nome, "{versao}: nome do layout");
    assert_eq!(
        l.tab_order, esperado.ordem,
        "{versao}: ordem do layout {nome}"
    );
    assert!(
        perto(l.paper_width, esperado.largura) && perto(l.paper_height, esperado.altura),
        "{versao}: papel do layout {nome} é {} x {}",
        l.paper_width,
        l.paper_height
    );
    assert_eq!(
        l.paper_size, esperado.papel,
        "{versao}: papel do layout {nome}"
    );
    assert_eq!(
        l.plot_rotation, 0,
        "{versao}: giro de plotagem do layout {nome}"
    );
    assert_eq!(
        l.plot_paper_units, 1,
        "{versao}: unidade do papel do layout {nome} (mm)"
    );
    assert_eq!(
        l.plot_type, 5,
        "{versao}: tipo de plotagem do layout {nome}"
    );
    assert_eq!(
        l.plot_scale_type, 16,
        "{versao}: tipo de escala do layout {nome}"
    );
    assert!(
        perto(l.plot_scale_numerator, 1.0) && perto(l.plot_scale_denominator, 1.0),
        "{versao}: escala de plotagem do layout {nome} é {}:{}",
        l.plot_scale_numerator,
        l.plot_scale_denominator
    );
    for (lado, valor) in [
        ("esquerda", l.plot_margin_left),
        ("inferior", l.plot_margin_bottom),
        ("direita", l.plot_margin_right),
        ("superior", l.plot_margin_top),
    ] {
        assert!(
            perto(valor, 0.0),
            "{versao}: margem {lado} do layout {nome} é {valor}"
        );
    }
    assert!(
        perto(l.min_limits.0, 0.0) && perto(l.min_limits.1, 0.0),
        "{versao}: limite mínimo do layout {nome}"
    );
    assert!(
        perto(l.max_limits.0, esperado.largura) && perto(l.max_limits.1, esperado.altura),
        "{versao}: limite máximo do layout {nome}"
    );
}

/// Confere um layout do DWG contra o mesmo layout do documento da ponte. Além da folha e do giro, confere
/// a impressão (nomes, bits, margens, janela de plotagem, escala e imagem do papel) e os limites e as
/// extensões, porque a ponte é o que o DWG deveria trazer e cada um desses campos pode se perder.
fn conferir_layout_contra_ponte(versao: &str, l: &Layout, p: &Layout) {
    let nome = &l.name;
    assert_eq!(l.name, p.name, "{versao}: nome do layout {nome} na ponte");
    assert_eq!(
        l.tab_order, p.tab_order,
        "{versao}: ordem do layout {nome} na ponte"
    );
    assert_eq!(
        l.paper_size, p.paper_size,
        "{versao}: papel do layout {nome} na ponte"
    );
    assert!(
        perto(l.paper_width, p.paper_width) && perto(l.paper_height, p.paper_height),
        "{versao}: papel do layout {nome} na ponte"
    );
    assert_eq!(
        l.plot_rotation, p.plot_rotation,
        "{versao}: giro do layout {nome} na ponte"
    );
    assert_eq!(
        l.plot_paper_units, p.plot_paper_units,
        "{versao}: unidade do layout {nome} na ponte"
    );
    assert_eq!(
        l.plot_type, p.plot_type,
        "{versao}: tipo de plotagem do layout {nome} na ponte"
    );
    assert_eq!(
        l.plot_scale_type, p.plot_scale_type,
        "{versao}: tipo de escala do layout {nome} na ponte"
    );
    assert!(
        perto(l.plot_scale_numerator, p.plot_scale_numerator)
            && perto(l.plot_scale_denominator, p.plot_scale_denominator),
        "{versao}: escala do layout {nome} na ponte"
    );
    for (a, b) in margens(l).iter().zip(margens(p).iter()) {
        assert!(perto(*a, *b), "{versao}: margem do layout {nome} na ponte");
    }
    assert!(
        perto(l.min_limits.0, p.min_limits.0) && perto(l.min_limits.1, p.min_limits.1),
        "{versao}: limite mínimo do layout {nome} na ponte"
    );
    assert!(
        perto(l.max_limits.0, p.max_limits.0) && perto(l.max_limits.1, p.max_limits.1),
        "{versao}: limite máximo do layout {nome} na ponte"
    );
    assert_eq!(
        l.plot_page_name, p.plot_page_name,
        "{versao}: página de plotagem do layout {nome} na ponte"
    );
    assert_eq!(
        l.plot_printer_name, p.plot_printer_name,
        "{versao}: impressora do layout {nome} na ponte"
    );
    assert_eq!(
        l.plot_view_name, p.plot_view_name,
        "{versao}: vista de plotagem do layout {nome} na ponte"
    );
    assert_eq!(
        l.plot_style_sheet, p.plot_style_sheet,
        "{versao}: tabela de estilos do layout {nome} na ponte"
    );
    assert_eq!(
        l.plot_flags.to_bits(),
        p.plot_flags.to_bits(),
        "{versao}: bits de plotagem do layout {nome} na ponte"
    );
    for (campo, a, b) in [
        ("origem x da plotagem", l.plot_origin_x, p.plot_origin_x),
        ("origem y da plotagem", l.plot_origin_y, p.plot_origin_y),
        ("janela mínima x", l.plot_window_min_x, p.plot_window_min_x),
        ("janela mínima y", l.plot_window_min_y, p.plot_window_min_y),
        ("janela máxima x", l.plot_window_max_x, p.plot_window_max_x),
        ("janela máxima y", l.plot_window_max_y, p.plot_window_max_y),
        ("fator de escala", l.plot_scale_factor, p.plot_scale_factor),
        (
            "origem x da imagem do papel",
            l.paper_image_origin_x,
            p.paper_image_origin_x,
        ),
        (
            "origem y da imagem do papel",
            l.paper_image_origin_y,
            p.paper_image_origin_y,
        ),
    ] {
        assert!(
            perto(a, b),
            "{versao}: {campo} do layout {nome} na ponte: {a}, ponte {b}"
        );
    }
    for (campo, a, b) in [
        ("extensão mínima", l.min_extents, p.min_extents),
        ("extensão máxima", l.max_extents, p.max_extents),
    ] {
        assert!(
            perto(a.0, b.0) && perto(a.1, b.1) && perto(a.2, b.2),
            "{versao}: {campo} do layout {nome} na ponte: {a:?}, ponte {b:?}"
        );
    }
}

/// Em que parte da folha de origem está o grupo: depois de `100 AcDbPlotSettings` ou de `100 AcDbLayout`.
/// Os códigos se repetem entre as duas partes (1, 70, 71...), por isso a separação é necessária.
#[derive(Clone, Copy)]
enum Secao {
    Nenhuma,
    PlotSettings,
    Layout,
}

/// O valor de um campo do layout, no mesmo formato em que a origem o grava (texto ou número).
enum Valor {
    Texto(String),
    Numero(f64),
}

impl Valor {
    fn como_texto(&self) -> String {
        match self {
            Valor::Texto(t) => format!("{t:?}"),
            Valor::Numero(n) => format!("{n}"),
        }
    }
}

fn txt(campo: &'static str, v: &str) -> Option<(&'static str, Valor)> {
    Some((campo, Valor::Texto(v.to_string())))
}

fn num(campo: &'static str, v: f64) -> Option<(&'static str, Valor)> {
    Some((campo, Valor::Numero(v)))
}

/// O campo do layout do DWG que corresponde ao grupo `codigo` da origem, com o nome para a mensagem.
/// `None` quando o código não é comparado (nome e ordem do layout, por exemplo).
fn campo_do_dwg(secao: Secao, l: &Layout, codigo: i32) -> Option<(&'static str, Valor)> {
    match (secao, codigo) {
        (Secao::PlotSettings, 1) => txt("página de plotagem", &l.plot_page_name),
        (Secao::PlotSettings, 2) => txt("impressora", &l.plot_printer_name),
        (Secao::PlotSettings, 4) => txt("papel", &l.paper_size),
        (Secao::PlotSettings, 6) => txt("vista de plotagem", &l.plot_view_name),
        (Secao::PlotSettings, 7) => txt("tabela de estilos", &l.plot_style_sheet),
        (Secao::PlotSettings, 40) => num("margem esquerda", l.plot_margin_left),
        (Secao::PlotSettings, 41) => num("margem inferior", l.plot_margin_bottom),
        (Secao::PlotSettings, 42) => num("margem direita", l.plot_margin_right),
        (Secao::PlotSettings, 43) => num("margem superior", l.plot_margin_top),
        (Secao::PlotSettings, 44) => num("largura do papel", l.paper_width),
        (Secao::PlotSettings, 45) => num("altura do papel", l.paper_height),
        (Secao::PlotSettings, 46) => num("origem x da plotagem", l.plot_origin_x),
        (Secao::PlotSettings, 47) => num("origem y da plotagem", l.plot_origin_y),
        (Secao::PlotSettings, 48) => num("janela mínima x", l.plot_window_min_x),
        (Secao::PlotSettings, 49) => num("janela mínima y", l.plot_window_min_y),
        (Secao::PlotSettings, 140) => num("janela máxima x", l.plot_window_max_x),
        (Secao::PlotSettings, 141) => num("janela máxima y", l.plot_window_max_y),
        (Secao::PlotSettings, 142) => num("numerador da escala", l.plot_scale_numerator),
        (Secao::PlotSettings, 143) => num("denominador da escala", l.plot_scale_denominator),
        (Secao::PlotSettings, 70) => num("bits de plotagem", f64::from(l.plot_flags.to_bits())),
        (Secao::PlotSettings, 72) => num("unidade do papel", f64::from(l.plot_paper_units)),
        (Secao::PlotSettings, 73) => num("giro de plotagem", f64::from(l.plot_rotation)),
        (Secao::PlotSettings, 74) => num("tipo de plotagem", f64::from(l.plot_type)),
        (Secao::PlotSettings, 75) => num("tipo de escala", f64::from(l.plot_scale_type)),
        (Secao::PlotSettings, 147) => num("fator de escala", l.plot_scale_factor),
        (Secao::PlotSettings, 148) => num("origem x da imagem do papel", l.paper_image_origin_x),
        (Secao::PlotSettings, 149) => num("origem y da imagem do papel", l.paper_image_origin_y),
        (Secao::Layout, 10) => num("limite mínimo x", l.min_limits.0),
        (Secao::Layout, 20) => num("limite mínimo y", l.min_limits.1),
        (Secao::Layout, 11) => num("limite máximo x", l.max_limits.0),
        (Secao::Layout, 21) => num("limite máximo y", l.max_limits.1),
        (Secao::Layout, 14) => num("extensão mínima x", l.min_extents.0),
        (Secao::Layout, 24) => num("extensão mínima y", l.min_extents.1),
        (Secao::Layout, 34) => num("extensão mínima z", l.min_extents.2),
        (Secao::Layout, 15) => num("extensão máxima x", l.max_extents.0),
        (Secao::Layout, 25) => num("extensão máxima y", l.max_extents.1),
        (Secao::Layout, 35) => num("extensão máxima z", l.max_extents.2),
        _ => None,
    }
}

/// Compara o layout do DWG com os grupos da folha de origem (`Folha.grupos`, como vieram do DXF).
/// Grupo ausente na origem não é comparado; grupo presente é. Devolve quantos grupos foram comparados
/// e as falhas, em texto (vazio quando tudo bate). Não dá `assert`, para o teste de sensibilidade poder
/// olhar a falha.
fn conferir_layout_contra_origem(rotulo: &str, l: &Layout, folha: &Folha) -> (usize, Vec<String>) {
    let mut comparados = 0;
    let mut falhas = Vec::new();
    let mut secao = Secao::Nenhuma;
    for g in &folha.grupos {
        if g.codigo == 100 {
            secao = match g.valor.as_str() {
                "AcDbPlotSettings" => Secao::PlotSettings,
                "AcDbLayout" => Secao::Layout,
                _ => Secao::Nenhuma,
            };
            continue;
        }
        let Some((campo, dwg)) = campo_do_dwg(secao, l, g.codigo) else {
            continue;
        };
        comparados += 1;
        let bate = match &dwg {
            Valor::Texto(t) => *t == g.valor,
            Valor::Numero(n) => g.valor.parse::<f64>().is_ok_and(|o| perto(*n, o)),
        };
        if !bate {
            falhas.push(format!(
                "{rotulo}: folha {}, layout {}: grupo {} ({campo}) é {}, origem {:?}",
                folha.nome,
                l.name,
                g.codigo,
                dwg.como_texto(),
                g.valor
            ));
        }
    }
    (comparados, falhas)
}

/// Confere uma janela contra os valores literais da amostra.
fn conferir_janela(versao: &str, janela: &Viewport, doc: &CadDocument, esperada: &JanelaEsperada) {
    let n = esperada.numero;
    assert_eq!(janela.id, n, "{versao}: número da janela");
    let (cx, cy) = esperada.centro;
    assert!(
        perto(janela.center.x, cx) && perto(janela.center.y, cy),
        "{versao}: centro da janela {n} é ({}, {})",
        janela.center.x,
        janela.center.y
    );
    let (largura, altura) = esperada.tamanho;
    assert!(
        perto(janela.width, largura) && perto(janela.height, altura),
        "{versao}: tamanho da janela {n} é {} x {}",
        janela.width,
        janela.height
    );
    if let Some(vista) = esperada.altura_vista {
        assert!(
            perto(janela.view_height, vista),
            "{versao}: altura da vista da janela {n} é {}, esperada {vista}",
            janela.view_height
        );
    }
    assert!(
        perto(janela.twist_angle, esperada.giro_graus.to_radians()),
        "{versao}: giro da janela {n} é {} rad, esperado {} graus",
        janela.twist_angle,
        esperada.giro_graus
    );
    assert_eq!(
        janela.status.locked, esperada.travada,
        "{versao}: janela {n} travada"
    );
    assert_eq!(
        janela.status.is_on, esperada.ligada,
        "{versao}: janela {n} ligada (bit 15 da situação)"
    );
    assert_eq!(
        camadas_congeladas(doc, janela),
        esperada.congeladas.to_vec(),
        "{versao}: camadas congeladas da janela {n}"
    );
    match esperada.recorte {
        Some((x, y, r)) => {
            assert!(
                janela.status.non_rectangular_clipping,
                "{versao}: janela {n} sem o bit de recorte por contorno"
            );
            match circulo_do_recorte(doc, janela) {
                Some((cx, cy, cr)) => assert!(
                    perto(cx, x) && perto(cy, y) && perto(cr, r),
                    "{versao}: contorno da janela {n} é o círculo ({cx}, {cy}) raio {cr}"
                ),
                None => panic!("{versao}: o contorno da janela {n} não é o círculo esperado"),
            }
        }
        None => assert!(
            !janela.status.non_rectangular_clipping,
            "{versao}: janela {n} sem contorno tem o bit de recorte"
        ),
    }
}

/// Confere uma janela do DWG contra a mesma janela da ponte (posição, vista, trava, camadas, recorte).
fn conferir_janela_contra_ponte(
    versao: &str,
    dwg: &Viewport,
    doc: &CadDocument,
    dxf: &Viewport,
    ponte: &CadDocument,
) {
    let n = dwg.id;
    assert_eq!(dwg.id, dxf.id, "{versao}: número da janela na ponte");
    assert!(
        perto(dwg.center.x, dxf.center.x) && perto(dwg.center.y, dxf.center.y),
        "{versao}: centro da janela {n} na ponte"
    );
    assert!(
        perto(dwg.width, dxf.width) && perto(dwg.height, dxf.height),
        "{versao}: tamanho da janela {n} na ponte"
    );
    assert!(
        perto(dwg.twist_angle, dxf.twist_angle),
        "{versao}: giro da janela {n} na ponte"
    );
    assert!(
        perto(dwg.view_height, dxf.view_height),
        "{versao}: altura da vista da janela {n} na ponte"
    );
    assert!(
        perto(dwg.view_center.x, dxf.view_center.x) && perto(dwg.view_center.y, dxf.view_center.y),
        "{versao}: centro da vista da janela {n} na ponte"
    );
    assert!(
        perto(dwg.view_target.x, dxf.view_target.x)
            && perto(dwg.view_target.y, dxf.view_target.y)
            && perto(dwg.view_target.z, dxf.view_target.z),
        "{versao}: alvo da vista da janela {n} na ponte"
    );
    assert_eq!(
        dwg.status.locked, dxf.status.locked,
        "{versao}: travada da janela {n} na ponte"
    );
    assert_eq!(
        dwg.status.non_rectangular_clipping, dxf.status.non_rectangular_clipping,
        "{versao}: recorte da janela {n} na ponte"
    );
    assert_eq!(
        dwg.status.is_on, dxf.status.is_on,
        "{versao}: janela {n} ligada na ponte"
    );
    assert_eq!(
        camadas_congeladas(doc, dwg),
        camadas_congeladas(ponte, dxf),
        "{versao}: camadas congeladas da janela {n} na ponte"
    );
    assert_eq!(
        circulo_do_recorte(doc, dwg),
        circulo_do_recorte(ponte, dxf),
        "{versao}: contorno da janela {n} na ponte"
    );
}

#[test]
fn layouts_e_janelas_nas_quatro_versoes() {
    let documento = comum::amostras::prancha();
    for versao in VersaoDwg::TODAS {
        let nome = versao.nome();
        let bytes = gravar_dwg_sem_protecao(&documento, versao)
            .expect("gravar o DWG")
            .bytes;
        let lido = leitor_dwg::ler_bytes(bytes, &comum::opcoes_de_teste())
            .expect("ler o DWG gravado")
            .documento;
        let ponte = montar_ponte(&documento, versao)
            .expect("montar a ponte")
            .documento;

        assert_eq!(
            lido.version,
            versao_da_biblioteca(versao),
            "{nome}: versão do cabeçalho"
        );

        let ls_lido = layouts(&lido);
        let ls_ponte = layouts(&ponte);
        assert_eq!(ls_lido.len(), 2, "{nome}: duas pranchas no DWG");
        assert_eq!(ls_ponte.len(), 2, "{nome}: duas pranchas na ponte");
        for (i, esperado) in LAYOUTS_PRANCHA.iter().enumerate() {
            conferir_layout_literal(nome, ls_lido[i], esperado);
            conferir_layout_contra_ponte(nome, ls_lido[i], ls_ponte[i]);
        }

        let janelas_a3 = janelas_do_layout(&lido, ls_lido[0].block_record);
        let janelas_a4 = janelas_do_layout(&lido, ls_lido[1].block_record);
        assert_eq!(janelas_a3.len(), JANELAS_A3.len(), "{nome}: janelas da A3");
        assert_eq!(janelas_a4.len(), JANELAS_A4.len(), "{nome}: janelas da A4");
        for (janela, esperada) in janelas_a3.iter().zip(JANELAS_A3.iter()) {
            conferir_janela(nome, janela, &lido, esperada);
        }
        for (janela, esperada) in janelas_a4.iter().zip(JANELAS_A4.iter()) {
            conferir_janela(nome, janela, &lido, esperada);
        }

        // A ponte tem as mesmas janelas, na mesma ordem, com os mesmos valores.
        let janelas_ponte_a3 = janelas_do_layout(&ponte, ls_ponte[0].block_record);
        let janelas_ponte_a4 = janelas_do_layout(&ponte, ls_ponte[1].block_record);
        assert_eq!(
            janelas_ponte_a3.len(),
            janelas_a3.len(),
            "{nome}: janelas da A3 na ponte"
        );
        assert_eq!(
            janelas_ponte_a4.len(),
            janelas_a4.len(),
            "{nome}: janelas da A4 na ponte"
        );
        for (dwg, dxf) in janelas_a3
            .iter()
            .zip(janelas_ponte_a3.iter())
            .chain(janelas_a4.iter().zip(janelas_ponte_a4.iter()))
        {
            conferir_janela_contra_ponte(nome, dwg, &lido, dxf, &ponte);
        }
    }
}

#[test]
fn amostra_janelas_do_cad2d_nas_quatro_versoes() {
    // O DXF de origem traz margens 7,5 e 20 e giro de plotagem 1: o DWG tem de trazer o mesmo que a
    // ponte, layout por layout e janela por janela.
    let documento = comum::amostras::dxf_do_cad2d("autocad-2020-cad17-r2018.dxf");
    for versao in VersaoDwg::TODAS {
        let nome = versao.nome();
        let bytes = gravar_dwg_sem_protecao(&documento, versao)
            .expect("gravar o DWG")
            .bytes;
        let lido = leitor_dwg::ler_bytes(bytes, &comum::opcoes_de_teste())
            .expect("ler o DWG gravado")
            .documento;
        let ponte = montar_ponte(&documento, versao)
            .expect("montar a ponte")
            .documento;

        let ls_lido = layouts(&lido);
        let ls_ponte = layouts(&ponte);
        assert_eq!(
            ls_lido.len(),
            ls_ponte.len(),
            "{nome}: layouts no DWG e na ponte"
        );
        for (dwg, dxf) in ls_lido.iter().zip(ls_ponte.iter()) {
            conferir_layout_contra_ponte(nome, dwg, dxf);
        }

        // No layout "Layout1" do DXF de origem: esquerda 7,5, inferior 20, direita 7,5, superior 20.
        let layout1 = ls_lido
            .iter()
            .find(|l| l.name == "Layout1")
            .expect("o layout Layout1 no DWG");
        let m = margens(layout1);
        assert!(
            perto(m[0], 7.5) && perto(m[1], 20.0) && perto(m[2], 7.5) && perto(m[3], 20.0),
            "{nome}: margens do Layout1 no DWG (esquerda, inferior, direita, superior): {m:?}"
        );
        assert!(
            ls_lido.iter().any(|l| l.plot_rotation == 1),
            "{nome}: giro de plotagem 1 no DWG"
        );

        for (l_dwg, l_ponte) in ls_lido.iter().zip(ls_ponte.iter()) {
            let janelas_dwg = janelas_do_layout(&lido, l_dwg.block_record);
            let janelas_dxf = janelas_do_layout(&ponte, l_ponte.block_record);
            assert_eq!(
                janelas_dwg.len(),
                janelas_dxf.len(),
                "{nome}: janelas do layout {} na ponte",
                l_dwg.name
            );
            for (dwg, dxf) in janelas_dwg.iter().zip(janelas_dxf.iter()) {
                conferir_janela_contra_ponte(nome, dwg, &lido, dxf, &ponte);
            }
        }
    }
}

#[test]
fn sem_o_complemento_a_camada_congelada_some() {
    // Prova de que o complemento faz diferença: o DXF lido direto pela `acadrust` (sem o 341
    // lido à mão) não traz a camada congelada da janela 3 da A3.
    let documento = comum::amostras::prancha();
    let ponte = montar_ponte(&documento, VersaoDwg::R2018).expect("montar a ponte");
    let cru = DxfReader::from_reader(Cursor::new(ponte.dxf.clone()))
        .expect("abrir o DXF")
        .read()
        .expect("ler o DXF");

    let sem: Vec<&Viewport> = janelas_com_numero(&cru, 3);
    assert_eq!(sem.len(), 2, "duas janelas de número 3 (uma por prancha)");
    assert!(
        sem.iter().all(|j| j.frozen_layers.is_empty()),
        "sem o complemento, nenhuma janela traz camada congelada"
    );

    let com: Vec<&Viewport> = janelas_com_numero(&ponte.documento, 3);
    assert!(
        com.iter()
            .any(|j| camadas_congeladas(&ponte.documento, j) == vec!["AX-PAREDE".to_string()]),
        "com o complemento, a janela 3 da A3 congela a camada das paredes"
    );
}

/// As janelas com o número `numero`, em todo o documento.
fn janelas_com_numero(doc: &CadDocument, numero: i16) -> Vec<&Viewport> {
    doc.entities()
        .filter_map(|e| match e {
            EntityType::Viewport(v) if v.id == numero => Some(v.as_ref()),
            _ => None,
        })
        .collect()
}

/// Se a camada tem alguma entidade no desenho: no modelo, num bloco ou numa folha.
fn contem_camada(d: &Documento2D, camada: &str) -> bool {
    let em = |es: &[modelo::Entidade2D]| es.iter().any(|e| e.comuns.camada == camada);
    em(&d.modelo)
        || d.blocos.iter().any(|b| em(&b.entidades))
        || d.folhas.iter().any(|f| em(&f.entidades))
}

#[test]
fn camada_congelada_da_janela_tem_entidades_no_desenho() {
    // A janela 3 da A3 congela `AX-PAREDE`: a prova só vale se a camada tem entidades para esconder.
    let documento = comum::amostras::prancha();
    assert!(
        contem_camada(&documento, "AX-PAREDE"),
        "a camada AX-PAREDE, congelada na janela 3 da A3, não tem entidades no desenho"
    );
}

/// As janelas de uma folha da origem, sem a de número 1 (a da própria folha), na ordem do número.
/// É o mesmo critério de `janelas_do_layout`, que deixa a janela 1 de fora do DWG.
fn janelas_da_folha(folha: &Folha) -> Vec<&Janela> {
    let mut lista: Vec<&Janela> = folha
        .entidades
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Janela(j) if j.numero != 1 => Some(j),
            _ => None,
        })
        .collect();
    lista.sort_by_key(|j| j.numero);
    lista
}

/// Confere uma janela do DWG contra a mesma janela do documento de origem: centro da vista (x e y, que
/// é o que o DXF grava nos grupos 12 e 22), alvo, direção, altura da vista e giro. O giro da origem
/// está em graus e o do DWG em radianos.
fn conferir_janela_contra_origem(versao: &str, folha: &str, dwg: &Viewport, origem: &Janela) {
    let n = origem.numero;
    assert_eq!(
        i32::from(dwg.id),
        n,
        "{versao}: folha {folha}: número da janela"
    );
    assert!(
        perto(dwg.view_center.x, origem.centro_vista.x)
            && perto(dwg.view_center.y, origem.centro_vista.y),
        "{versao}: folha {folha}, janela {n}: centro da vista é ({}, {}), origem ({}, {})",
        dwg.view_center.x,
        dwg.view_center.y,
        origem.centro_vista.x,
        origem.centro_vista.y
    );
    assert!(
        perto(dwg.view_target.x, origem.alvo.x)
            && perto(dwg.view_target.y, origem.alvo.y)
            && perto(dwg.view_target.z, origem.alvo.z),
        "{versao}: folha {folha}, janela {n}: alvo da vista é ({}, {}, {}), origem ({}, {}, {})",
        dwg.view_target.x,
        dwg.view_target.y,
        dwg.view_target.z,
        origem.alvo.x,
        origem.alvo.y,
        origem.alvo.z
    );
    assert!(
        perto(dwg.view_direction.x, origem.direcao.x)
            && perto(dwg.view_direction.y, origem.direcao.y)
            && perto(dwg.view_direction.z, origem.direcao.z),
        "{versao}: folha {folha}, janela {n}: direção da vista é ({}, {}, {}), origem ({}, {}, {})",
        dwg.view_direction.x,
        dwg.view_direction.y,
        dwg.view_direction.z,
        origem.direcao.x,
        origem.direcao.y,
        origem.direcao.z
    );
    assert!(
        perto(dwg.view_height, origem.altura_vista),
        "{versao}: folha {folha}, janela {n}: altura da vista é {}, origem {}",
        dwg.view_height,
        origem.altura_vista
    );
    assert!(
        perto(dwg.twist_angle, origem.giro.to_radians()),
        "{versao}: folha {folha}, janela {n}: giro é {} rad, origem {} graus",
        dwg.twist_angle,
        origem.giro
    );
}

/// Confere as folhas e as janelas do DWG lido contra o documento de origem. A folha casa pelo nome e
/// a janela pelo número. Devolve quantas janelas foram comparadas.
fn conferir_janelas_contra_origem(versao: &str, lido: &CadDocument, origem: &Documento2D) -> usize {
    let mut comparadas = 0;
    for folha in &origem.folhas {
        let nome = folha.nome.as_str();
        let Some(layout) = layouts(lido).into_iter().find(|l| l.name == nome) else {
            panic!("{versao}: a folha {nome} da origem não existe no DWG");
        };
        let no_dwg = janelas_do_layout(lido, layout.block_record);
        let da_origem = janelas_da_folha(folha);
        assert_eq!(
            no_dwg.len(),
            da_origem.len(),
            "{versao}: janelas da folha {nome}, DWG x origem"
        );
        for (dwg, orig) in no_dwg.iter().zip(da_origem.iter()) {
            conferir_janela_contra_origem(versao, nome, dwg, orig);
            comparadas += 1;
        }
    }
    comparadas
}

#[test]
fn folhas_e_janelas_contra_a_origem_nas_quatro_versoes() {
    // A origem é o documento que foi gravado (não a ponte). A prova só vale se a origem tem janelas e
    // se o DWG tem as mesmas folhas e as mesmas janelas.
    let amostras = [
        ("prancha", comum::amostras::prancha()),
        (
            "janelas",
            comum::amostras::dxf_do_cad2d("autocad-2020-cad17-r2018.dxf"),
        ),
    ];
    for (amostra, documento) in &amostras {
        let esperadas: usize = documento
            .folhas
            .iter()
            .map(|f| janelas_da_folha(f).len())
            .sum();
        assert!(
            esperadas > 0,
            "{amostra}: a origem não tem janelas para comparar"
        );
        for versao in VersaoDwg::TODAS {
            let rotulo = format!("{amostra} {}", versao.nome());
            let bytes = gravar_dwg_sem_protecao(documento, versao)
                .expect("gravar o DWG")
                .bytes;
            let lido = leitor_dwg::ler_bytes(bytes, &comum::opcoes_de_teste())
                .expect("ler o DWG gravado")
                .documento;

            assert_eq!(
                layouts(&lido).len(),
                documento.folhas.len(),
                "{rotulo}: folhas no DWG x origem"
            );
            let comparadas = conferir_janelas_contra_origem(&rotulo, &lido, documento);
            assert!(comparadas > 0, "{rotulo}: nenhuma janela comparada");
            assert_eq!(
                comparadas, esperadas,
                "{rotulo}: janelas comparadas x janelas da origem"
            );

            for folha in &documento.folhas {
                let layout = layouts(&lido)
                    .into_iter()
                    .find(|l| l.name == folha.nome)
                    .expect("o layout da folha no DWG");
                let (grupos, falhas) = conferir_layout_contra_origem(&rotulo, layout, folha);
                assert!(falhas.is_empty(), "{}", falhas.join("\n"));
                assert!(
                    grupos > 20,
                    "{rotulo}: folha {}: só {grupos} grupos do layout comparados",
                    folha.nome
                );
            }
        }
    }
}

#[test]
fn comparacao_do_layout_com_a_origem_acusa_margem_trocada() {
    // Prova de sensibilidade: com a margem esquerda (40) trocada pela inferior (41) na folha de origem,
    // a comparação tem de acusar. Sem isso, ela poderia passar sem olhar os valores.
    let documento = comum::amostras::dxf_do_cad2d("autocad-2020-cad17-r2018.dxf");
    let bytes = gravar_dwg_sem_protecao(&documento, VersaoDwg::R2018)
        .expect("gravar o DWG")
        .bytes;
    let lido = leitor_dwg::ler_bytes(bytes, &comum::opcoes_de_teste())
        .expect("ler o DWG gravado")
        .documento;
    let folha = documento
        .folhas
        .iter()
        .find(|f| f.nome == "Layout1")
        .expect("a folha Layout1 da origem");
    let layout = layouts(&lido)
        .into_iter()
        .find(|l| l.name == "Layout1")
        .expect("o layout Layout1 no DWG");

    let valor = |codigo: i32| -> String {
        folha
            .grupos
            .iter()
            .find(|g| g.codigo == codigo)
            .expect("grupo presente na origem")
            .valor
            .clone()
    };
    assert_ne!(
        valor(40),
        valor(41),
        "margens esquerda e inferior iguais: a prova não serviria"
    );

    let (_, falhas) = conferir_layout_contra_origem("janelas R2018", layout, folha);
    assert!(falhas.is_empty(), "{}", falhas.join("\n"));

    let mut trocada = folha.clone();
    for g in trocada.grupos.iter_mut().filter(|g| g.codigo == 40) {
        g.valor = valor(41);
    }
    let (_, falhas) = conferir_layout_contra_origem("janelas R2018", layout, &trocada);
    assert!(
        falhas.iter().any(|f| f.contains("grupo 40")),
        "a margem trocada na origem não foi acusada: {falhas:?}"
    );
}
