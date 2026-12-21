//! DXF por chapa (arranjo livre): as peças lidas de volta da chapa inteira, com o leitor de testes.
//! A chapa sai do mesmo plano que `planejar` devolve, então cada furo se confere contra o DXF da
//! própria peça (coordenadas de corte) levado para a posição dela na chapa.

mod comum;

use std::collections::BTreeSet;

use comum::leitor_dxf::{Dxf, ler};
use fabricacao::para_testes::dxf_da_peca;
use fabricacao::verificacao::Nivel;
use fabricacao::{
    ConfigNesting, Exportacao, Perfil, chave_do_aviso, exportar, pecas_do_projeto,
    perfis_de_fabrica, planejar, verificar_exportacao,
};

const DATA: &str = "2026-12-04";

fn perfil_de_chapas() -> Perfil {
    let mut p = perfis_de_fabrica().remove(2);
    p.plano.nesting = Some(ConfigNesting {
        diametro_da_fresa: Some(comum::mm(6.0)),
        folga: comum::mm(0.5),
    });
    p.identificacao.saidas.chapas = true;
    p
}

/// Exporta o exemplo dando ciência a todos os avisos: o teste mede a saída, não as travas.
fn exportar_com_ciencia(p: &Perfil) -> Exportacao {
    let e = comum::exemplo();
    let aceitos: BTreeSet<String> = verificar_exportacao(&e.projeto, p)
        .iter()
        .filter(|v| v.nivel == Nivel::Aviso)
        .map(chave_do_aviso)
        .collect();
    exportar(&e.projeto, p, DATA, &aceitos).expect("exporta")
}

fn circulos(d: &Dxf) -> Vec<(f64, f64)> {
    d.de_tipo("CIRCLE")
        .into_iter()
        .map(|e| (e.num(10), e.num(20)))
        .collect()
}

fn perto(a: (f64, f64), b: (f64, f64)) -> bool {
    (a.0 - b.0).abs() < 1e-6 && (a.1 - b.1).abs() < 1e-6
}

#[test]
fn um_dxf_por_chapa_do_plano_na_ordem() {
    let p = perfil_de_chapas();
    let x = exportar_com_ciencia(&p);
    assert!(x.geradas.chapas);
    let e = comum::exemplo();
    let plano = planejar(&e.projeto, &p, &pecas_do_projeto(&e.projeto, &p)).expect("plano");
    let chapas: Vec<&String> = x
        .arquivos
        .keys()
        .filter(|k| k.starts_with("chapas/"))
        .collect();
    assert_eq!(chapas.len(), plano.chapas.len(), "{chapas:?}");
    for i in 0..plano.chapas.len() {
        assert!(
            x.arquivos
                .contains_key(&format!("chapas/chapa-{:02}.dxf", i + 1))
        );
    }
}

#[test]
fn furos_de_cada_peca_caem_na_posicao_dela_na_chapa() {
    let p = perfil_de_chapas();
    let e = comum::exemplo();
    let pecas = pecas_do_projeto(&e.projeto, &p);
    let plano = planejar(&e.projeto, &p, &pecas).expect("plano");
    let x = exportar_com_ciencia(&p);
    let mut conferidos = 0;
    for (i, chapa) in plano.chapas.iter().enumerate() {
        let na_chapa = ler(&x.arquivos[&format!("chapas/chapa-{:02}.dxf", i + 1)]);
        let furos = circulos(&na_chapa);
        let (r_x, r_y) = (chapa.refilo.mm(), chapa.refilo.mm());
        for pos in &chapa.pecas {
            let peca = &pecas[pos.indice];
            // A peça sozinha, no DXF por peça: furos em coordenadas de corte (a origem é o canto
            // da peça), e a largura de corte pela caixa do contorno.
            let da_peca = ler(&dxf_da_peca(&p, peca).expect("dxf").principal);
            let (_, _, _, larg) = da_peca.caixa("CONTORNO");
            let (px, py) = (pos.x.mm() + r_x, pos.y.mm() + r_y);
            for (cx, cy) in circulos(&da_peca) {
                let esperado = if pos.girada {
                    (larg - cy + px, cx + py)
                } else {
                    (cx + px, cy + py)
                };
                assert!(
                    furos.iter().any(|f| perto(*f, esperado)),
                    "{}: furo {esperado:?} não está na chapa {} ({furos:?})",
                    pos.numero,
                    i + 1
                );
                conferidos += 1;
            }
        }
    }
    assert!(conferidos > 0, "o exemplo tem furos de face");
}

#[test]
fn contornos_dentro_da_chapa_sem_sobreposicao_e_extremos() {
    let p = perfil_de_chapas();
    let e = comum::exemplo();
    let plano = planejar(&e.projeto, &p, &pecas_do_projeto(&e.projeto, &p)).expect("plano");
    let x = exportar_com_ciencia(&p);
    for (i, chapa) in plano.chapas.iter().enumerate() {
        let d = ler(&x.arquivos[&format!("chapas/chapa-{:02}.dxf", i + 1)]);
        let (comp, larg) = (chapa.comprimento.mm(), chapa.largura.mm());
        assert_eq!(d.extmin, (0.0, 0.0));
        assert_eq!(d.extmax, (comp, larg));
        let caixas: Vec<(f64, f64, f64, f64)> = d
            .da_camada("CONTORNO")
            .into_iter()
            .filter(|c| c.tipo == "POLYLINE")
            .map(|c| {
                let xs = c.vertices.iter().map(|v| v.0);
                let ys = c.vertices.iter().map(|v| v.1);
                (
                    xs.clone().fold(f64::INFINITY, f64::min),
                    ys.clone().fold(f64::INFINITY, f64::min),
                    xs.fold(f64::NEG_INFINITY, f64::max),
                    ys.fold(f64::NEG_INFINITY, f64::max),
                )
            })
            .collect();
        assert_eq!(caixas.len(), chapa.pecas.len(), "um contorno por peça");
        for &(x0, y0, x1, y1) in &caixas {
            assert!(x0 >= -1e-9 && y0 >= -1e-9, "{x0} {y0}");
            assert!(x1 <= comp + 1e-9 && y1 <= larg + 1e-9, "{x1} {y1}");
        }
        for (k, a) in caixas.iter().enumerate() {
            for b in &caixas[k + 1..] {
                let sobrepoe =
                    a.2.min(b.2) - a.0.max(b.0) > 1e-9 && a.3.min(b.3) - a.1.max(b.1) > 1e-9;
                assert!(!sobrepoe, "{a:?} sobrepõe {b:?}");
            }
        }
    }
}

#[test]
fn chapa_sai_sozinha_sem_o_dxf_por_peca() {
    let mut p = perfil_de_chapas();
    p.identificacao.saidas.dxf = false;
    let x = exportar_com_ciencia(&p);
    assert!(x.arquivos.keys().all(|k| !k.starts_with("dxf/")));
    assert!(x.arquivos.keys().any(|k| k.starts_with("chapas/")));
    assert!(x.geradas.chapas);
    assert!(x.erro_chapas.is_none());
}

#[test]
fn chapas_sem_nesting_nao_passam_na_validacao() {
    let mut p = perfil_de_chapas();
    p.plano.nesting = None;
    let e = comum::exemplo();
    assert!(exportar(&e.projeto, &p, DATA, &BTreeSet::new()).is_err());
}

#[test]
fn resumo_lista_cada_chapa_com_arquivo_material_e_pecas() {
    let p = perfil_de_chapas();
    let x = exportar_com_ciencia(&p);
    let resumo = String::from_utf8(x.arquivos["resumo.txt"].clone()).expect("texto");
    assert!(resumo.contains("arquivo(s) em chapas/"), "{resumo}");
    assert!(
        resumo.contains("- chapas/chapa-01.dxf: material "),
        "{resumo}"
    );
    assert!(x.arquivos.contains_key("plano.pdf"));
}
