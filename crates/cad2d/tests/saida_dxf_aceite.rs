//! Aceite do DXF da prancha (etapa 6D, parte 1), com a **prancha montada de verdade**: A3 com a
//! planta 1:50 e a elevação 1:25 de uma parede de 5000 mm. O DXF é gravado, **lido de volta com o
//! nosso leitor** e reexibido pelo caminho comum da folha (a regra de janela medida no AutoCAD):
//! a parede mede 100 mm na planta e 200 mm na elevação, como no PDF.

mod comum_dxf;
mod comum_prancha;
mod comum_vistas;

use cad2d::dxf::ler_dxf;
use cad2d::exibicao::{Exibicao, OpcoesExibicao};
use cad2d::saida::dxf::*;
use comum_dxf::*;
use comum_prancha::*;
use modelo::Forma2D;

const PLANTA: (f64, f64) = (30.0, 100.0);
const ELEVACAO: (f64, f64) = (170.0, 110.0);

fn opcoes() -> OpcoesDoDxf {
    OpcoesDoDxf {
        hoje: "2026-12-07".into(),
        ..OpcoesDoDxf::default()
    }
}

#[test]
fn a3_com_planta_e_elevacao_volta_pelo_nosso_leitor_com_folha_janelas_e_escala() {
    let (p, prancha) = projeto_a3();
    let s = gerar_dxf_das_pranchas(&p, &[prancha], &opcoes()).expect("gerar");
    assert!(
        s.avisos.is_empty(),
        "sem avisos: {:?}",
        s.avisos.iter().map(|a| &a.mensagem).collect::<Vec<_>>()
    );
    assert_eq!(s.layouts.len(), 1);
    assert_eq!(s.layouts[0].nome, "1 - Planta e elevação");

    let lido = ler_dxf(&s.bytes).expect("ler");
    assert!(lido.avisos.is_empty(), "{:?}", lido.avisos);
    let d = lido.documento;
    assert_eq!(d.folhas.len(), 1);
    assert_eq!(d.folhas[0].nome, "1 - Planta e elevação");
    // O papel: 420 x 297 mm, em mm (grupos 44, 45 e 72 do AcDbPlotSettings).
    let grupo = |c: i32| {
        d.folhas[0]
            .grupos
            .iter()
            .find(|g| g.codigo == c)
            .map(|g| g.valor.clone())
            .unwrap_or_default()
    };
    assert_eq!(grupo(44).parse::<f64>().unwrap(), 420.0);
    assert_eq!(grupo(45).parse::<f64>().unwrap(), 297.0);
    assert_eq!(grupo(72), "1");
    assert_eq!(grupo(142).parse::<f64>().unwrap(), 1.0);
    assert_eq!(grupo(143).parse::<f64>().unwrap(), 1.0);

    // Três janelas: a da folha (1), a planta (2) e a elevação (3).
    let js = janelas(&d, 0);
    assert_eq!(js.len(), 3);
    let j1 = js.iter().find(|j| j.numero == 1).unwrap();
    assert_eq!((j1.largura, j1.altura), (420.0, 297.0));
    let planta = js.iter().find(|j| j.numero == 2).unwrap();
    let elev = js.iter().find(|j| j.numero == 3).unwrap();
    // A altura da vista é a altura da janela vezes o denominador da VISTA.
    assert!((planta.altura_vista / planta.altura - 50.0).abs() < 1e-9);
    assert!((elev.altura_vista / elev.altura - 25.0).abs() < 1e-9);
    assert!((planta.escala() - 1.0 / 50.0).abs() < 1e-12);
    assert!((elev.escala() - 1.0 / 25.0).abs() < 1e-12);

    // O estilo de cota por escala e o `$LTSCALE`.
    assert_eq!(d.escala_tipos_linha, 1.0);
    let estilos: Vec<&str> = d.estilos_cota.iter().map(|e| e.nome.as_str()).collect();
    assert!(estilos.contains(&"AX-COTA-1-50"), "{estilos:?}");
    assert!(estilos.contains(&"AX-COTA-1-25"), "{estilos:?}");
    assert!(!estilos.contains(&"AX-COTA"), "{estilos:?}");

    // O carimbo é um INSERT do bloco com os atributos preenchidos.
    let carimbo = d.folhas[0]
        .entidades
        .iter()
        .find_map(|e| match &e.forma {
            Forma2D::Insercao(i) if i.nome_bloco == "AX-CARIMBO-PADRAO" => Some(i.clone()),
            _ => None,
        })
        .expect("o carimbo");
    let valor = |etiqueta: &str| carimbo.atributo(etiqueta).map(|a| a.texto.valor.clone());
    assert_eq!(valor("PROJETO").as_deref(), Some("Casa dos testes"));
    assert_eq!(valor("TITULO").as_deref(), Some("Planta e elevação"));
    assert_eq!(valor("DATA").as_deref(), Some("2026-12-07"));
    assert_eq!(valor("FOLHA").as_deref(), Some("1 de 1"));
    assert_eq!(valor("REVISAO").as_deref(), Some("R00"));
    assert_eq!(valor("ESCALA").as_deref(), Some("Indicadas"));
    assert!(
        d.bloco("AX-CARIMBO-PADRAO")
            .is_some_and(|b| b.tem_atributos())
    );
}

/// A caixa (papel) das primitivas da camada que **aparecem** na janela de recorte que começa em
/// `recorte_min` e mede `tamanho`: as primitivas do modelo inteiro levam o recorte da janela, mas só
/// as que cruzam o retângulo dela são vistas (o resto é cortado na hora de desenhar).
fn caixa_visivel(
    x: &Exibicao,
    camada: &str,
    recorte_min: (f64, f64),
    tamanho: (f64, f64),
) -> Option<(f64, f64, f64, f64)> {
    let (x1, y1) = (recorte_min.0 + tamanho.0, recorte_min.1 + tamanho.1);
    let mut caixa: Option<(f64, f64, f64, f64)> = None;
    for p in &x.primitivas {
        if &*p.camada != camada {
            continue;
        }
        let Some(r) = &p.recorte else { continue };
        if (r.min.x - recorte_min.0).abs() > 1e-6 || (r.min.y - recorte_min.1).abs() > 1e-6 {
            continue;
        }
        let pts = pontos(p);
        let (mx0, my0, mx1, my1) = pts.iter().fold(
            (f64::MAX, f64::MAX, f64::MIN, f64::MIN),
            |(a, b, c, d), &(px, py)| (a.min(px), b.min(py), c.max(px), d.max(py)),
        );
        if mx1 < recorte_min.0 || mx0 > x1 || my1 < recorte_min.1 || my0 > y1 {
            continue;
        }
        for (px, py) in pts {
            caixa = Some(match caixa {
                None => (px, py, px, py),
                Some((a, b, c, d)) => (a.min(px), b.min(py), c.max(px), d.max(py)),
            });
        }
    }
    caixa
}

#[test]
fn a_parede_mede_100_mm_na_planta_e_200_mm_na_elevacao_no_dxf_lido() {
    let (p, prancha) = projeto_a3();
    let s = gerar_dxf_das_pranchas(&p, &[prancha], &opcoes()).expect("gerar");
    let d = ler_dxf(&s.bytes).expect("ler").documento;
    let x = Exibicao::montar_folha(&d, &d.folhas[0], &OpcoesExibicao::default());
    let planta = caixa_visivel(&x, "AX-PAREDE", PLANTA, (130.0, 120.0)).expect("planta");
    let elev = caixa_visivel(&x, "AX-PAREDE", ELEVACAO, (240.0, 130.0)).expect("elevação");
    let (lp, le) = (planta.2 - planta.0, elev.2 - elev.0);
    assert!((lp - 100.0).abs() < 0.05, "planta 1:50: {lp} mm");
    assert!((le - 200.0).abs() < 0.05, "elevação 1:25: {le} mm");
    assert!(((elev.3 - elev.1) - 108.0).abs() < 0.05);
    assert!(((planta.3 - planta.1) - 63.0).abs() < 0.05);
    // O meio de cada janela.
    assert!((((elev.0 + elev.2) / 2.0) - 290.0).abs() < 0.05);
    assert!((((planta.0 + planta.2) / 2.0) - 95.0).abs() < 0.05);
}

#[test]
fn a_mesma_entrada_da_os_mesmos_bytes() {
    let (p, prancha) = projeto_a3();
    let a = gerar_dxf_das_pranchas(&p, &[prancha], &opcoes()).expect("gerar");
    let b = gerar_dxf_das_pranchas(&p, &[prancha], &opcoes()).expect("gerar");
    assert_eq!(a.bytes, b.bytes);
}

#[test]
fn o_ezdxf_audita_sem_erro_e_confere_escala_trava_e_atributos() {
    let (p, prancha) = projeto_a3();
    let s = gerar_dxf_das_pranchas(&p, &[prancha], &opcoes()).expect("gerar");
    let Some(f) = conferir_com_o_ezdxf(&s.bytes, "a3") else {
        return;
    };
    assert_eq!(f["versao"], "AC1015");
    assert_eq!(f["erros_do_audit"].as_array().unwrap().len(), 0, "{f}");
    assert_eq!(f["ltscale"].as_f64(), Some(1.0));
    assert_eq!(f["psltscale"].as_i64(), Some(1));
    let layouts = f["layouts"].as_array().unwrap();
    assert_eq!(layouts.len(), 1);
    let l = &layouts[0];
    assert_eq!(l["nome"], "1 - Planta e elevação");
    assert_eq!(l["papel"][0].as_f64(), Some(420.0));
    assert_eq!(l["papel"][1].as_f64(), Some(297.0));
    assert_eq!(l["unidades"].as_i64(), Some(1), "mm");
    let js = l["janelas"].as_array().unwrap();
    assert_eq!(js.len(), 3);
    for j in js {
        assert_eq!(j["camada"], "AX-JANELA");
    }
    // view_height / height == denominador da vista.
    let por_id = |id: i64| js.iter().find(|j| j["id"].as_i64() == Some(id)).unwrap();
    assert!((por_id(2)["razao"].as_f64().unwrap() - 50.0).abs() < 1e-9);
    assert!((por_id(3)["razao"].as_f64().unwrap() - 25.0).abs() < 1e-9);
    // Segmento de 5000 mm no modelo: 100 mm (1:50) e 200 mm (1:25) no papel, pela transformação da
    // janela.
    let papel = |id: i64| por_id(id)["parede"]["papel_mm"].as_f64().unwrap();
    assert!((papel(2) - 100.0).abs() < 0.05, "{}", papel(2));
    assert!((papel(3) - 200.0).abs() < 0.05, "{}", papel(3));
    // O carimbo: os valores dos atributos.
    let at = &l["atributos"][0];
    assert_eq!(at["bloco"], "AX-CARIMBO-PADRAO");
    let v = &at["valores"];
    assert_eq!(v["PROJETO"], "Casa dos testes");
    assert_eq!(v["DATA"], "2026-12-07");
    assert_eq!(v["FOLHA"], "1 de 1");
    assert_eq!(v["REVISAO"], "R00");
    let estilos: Vec<&str> = f["estilos_de_cota"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_str().unwrap())
        .collect();
    assert!(estilos.contains(&"AX-COTA-1-50") && estilos.contains(&"AX-COTA-1-25"));
}
