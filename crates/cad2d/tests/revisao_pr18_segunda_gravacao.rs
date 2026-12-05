//! Regressões da gravação dos achados da segunda passada da revisão do PR 18 (M-N1, M-N2,
//! M-N5, M-N6, M-N7). Cada teste traz o código do achado e parte da sonda que o reproduziu.
//! Sem equivalente no Pascal.

mod comum;

use cad2d::documento::{Documento2D, Entidade2D, Forma2D, GrupoDxf};
use cad2d::{gravar_dxf, ler_dxf};
use comum::*;

fn texto_de(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn dxf(corpo: &str) -> Vec<u8> {
    let mut s = corpo
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    s.push('\n');
    s.into_bytes()
}

// ---------------------------------------------------------------------------------------
// M-N1: DIMLFAC minúsculo na ida e volta
// ---------------------------------------------------------------------------------------

fn cota_com_dimlfac(fator: &str, medida: &str) -> Vec<u8> {
    dxf(&format!(
        "0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nDIMSTYLE\n0\nDIMSTYLE\n2\nStandard\n70\n0\n144\n{fator}\n\
         0\nENDTAB\n0\nENDSEC\n\
         0\nSECTION\n2\nBLOCKS\n0\nBLOCK\n2\n*D1\n70\n1\n10\n0\n20\n0\n30\n0\n0\nENDBLK\n0\nENDSEC\n\
         0\nSECTION\n2\nENTITIES\n0\nDIMENSION\n2\n*D1\n3\nStandard\n70\n32\n42\n{medida}\n0\nENDSEC\n0\nEOF"
    ))
}

/// O valor do grupo 42 da DIMENSION no arquivo gravado.
fn medida_gravada(bytes: &[u8]) -> String {
    let t = texto_de(bytes);
    let depois = t.split("AcDbDimension").nth(1).expect("tem a cota");
    let resto = depois.split("\r\n 42\r\n").nth(1).expect("tem o 42");
    resto.split("\r\n").next().unwrap().to_owned()
}

// Sonda s3: a medida lida crua (1e10) voltava 0.0, sem aviso.
#[test]
fn m_n1_medida_crua_por_dimlfac_minusculo_volta_igual_e_a_gravacao_avisa() {
    let l = ler_dxf(&cota_com_dimlfac("1e-300", "1e10")).unwrap();
    perto(1e10, cota(&l.documento.modelo[0]).medida, 1.0);
    let g = gravar_dxf(&l.documento).unwrap();
    assert!(
        g.avisos
            .iter()
            .any(|a| a.contains("DIMLFAC") && a.contains("sem a multiplicação")),
        "{:?}",
        g.avisos
    );
    let volta = ler_dxf(&g.bytes).unwrap();
    perto(1e10, cota(&volta.documento.modelo[0]).medida, 1.0);
}

#[test]
fn m_n1_medida_posta_pela_api_que_viraria_zero_e_gravada_sem_o_fator_com_aviso() {
    let mut l = ler_dxf(&cota_com_dimlfac("1e-300", "1e10")).unwrap();
    if let Forma2D::Cota(c) = &mut l.documento.modelo[0].forma {
        c.medida = 100.0;
    }
    let g = gravar_dxf(&l.documento).unwrap();
    assert!(g.avisos.iter().any(|a| a.contains("DIMLFAC")));
    assert_eq!(medida_gravada(&g.bytes), "100.0");
}

#[test]
fn m_n1_dimlfac_normal_continua_multiplicando() {
    let l = ler_dxf(&cota_com_dimlfac("0.5", "50")).unwrap();
    perto(100.0, cota(&l.documento.modelo[0]).medida, 1e-9);
    let g = gravar_dxf(&l.documento).unwrap();
    assert!(g.avisos.iter().all(|a| !a.contains("DIMLFAC")));
    assert_eq!(medida_gravada(&g.bytes), "50.0");
}
