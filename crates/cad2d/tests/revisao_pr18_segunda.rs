//! Regressões dos achados da segunda passada da revisão do PR 18 (I-N1, M-N1 a M-N7). Cada
//! teste traz o código do achado e parte da sonda que o reproduziu. Sem equivalente no Pascal.

mod comum;

use cad2d::documento::{Documento2D, Entidade2D, Forma2D, GrupoDxf};
use cad2d::{OpcoesLeitura, gravar_dxf, ler_dxf, ler_dxf_com};
use comum::*;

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
// I-N1: inteiro escrito como real numa entidade guardada
// ---------------------------------------------------------------------------------------

const SPLINE_70_REAL: &str = "0\nSECTION\n2\nENTITIES\n0\nSPLINE\n8\n0\n100\nAcDbEntity\n100\nAcDbSpline\n\
    70\n8.0\n71\n3\n72\n8\n73\n4\n74\n0\n42\n0.0000000001\n43\n0.0000000001\n\
    40\n0\n40\n0\n40\n0\n40\n0\n40\n1\n40\n1\n40\n1\n40\n1\n\
    10\n0\n20\n0\n30\n0\n10\n1\n20\n1\n30\n0\n10\n2\n20\n0\n30\n0\n10\n3\n20\n1\n30\n0\n\
    0\nENDSEC\n0\nEOF\n";

fn grupos_da_guardada(e: &Entidade2D) -> &[GrupoDxf] {
    let Forma2D::Guardada { grupos, .. } = &e.forma else {
        panic!("não é guardada")
    };
    grupos
}

// Sonda n1: SPLINE com `70 / 8.0` abria antes do I2 e voltou a abrir; o valor guardado é o
// inteiro, que é o que o gravador aceita.
#[test]
fn i_n1_spline_com_70_escrito_como_real_abre_no_modo_estrito() {
    let l = ler_dxf(SPLINE_70_REAL.as_bytes()).expect("lê no modo estrito");
    assert_eq!(contar(&l.documento.modelo, "SPLINE"), 1);
    let g = grupos_da_guardada(&l.documento.modelo[0]);
    let flags = g.iter().find(|g| g.codigo == 70).expect("tem o grupo 70");
    assert_eq!(flags.valor, "8");
    // O valor normalizado passa pela conferência da gravação sem aviso de grupo.
    let gr = gravar_dxf(&l.documento).unwrap();
    assert!(
        gr.avisos.iter().all(|a| !a.contains("Grupo 70")),
        "{:?}",
        gr.avisos
    );
    let volta = ler_dxf(&gr.bytes).unwrap();
    let g2 = grupos_da_guardada(&volta.documento.modelo[0]);
    assert_eq!(g2.iter().find(|g| g.codigo == 70).unwrap().valor, "8");
}

#[test]
fn i_n1_inteiro_com_expoente_ou_espacos_tambem_e_aceito_e_o_que_nao_e_numero_continua_recusado() {
    for (escrito, esperado) in [("1e1", "10"), (" 3.0 ", "3"), ("2.5", "2"), ("-4.0", "-4")] {
        let b = SPLINE_70_REAL.replace("70\n8.0\n", &format!("70\n{escrito}\n"));
        let l = ler_dxf(b.as_bytes()).unwrap_or_else(|e| panic!("{escrito}: {e}"));
        let g = grupos_da_guardada(&l.documento.modelo[0]);
        assert_eq!(g.iter().find(|g| g.codigo == 70).unwrap().valor, esperado);
    }
    let ruim = SPLINE_70_REAL.replace("70\n8.0\n", "70\nabc\n");
    assert!(ler_dxf(ruim.as_bytes()).is_err());
    let l = ler_dxf_com(ruim.as_bytes(), &OpcoesLeitura { recuperar: true }).unwrap();
    assert_eq!(contar(&l.documento.modelo, "SPLINE"), 0);
}

// ---------------------------------------------------------------------------------------
// M-N3: variáveis de estilo de cota
// ---------------------------------------------------------------------------------------

fn dimstyle_com(extra: &str) -> Vec<u8> {
    dxf(&format!(
        "0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nDIMSTYLE\n0\nDIMSTYLE\n2\nStandard\n70\n0\n{extra}\n\
         0\nENDTAB\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nENDSEC\n0\nEOF"
    ))
}

fn variavel(d: &Documento2D, codigo: i32) -> Option<String> {
    d.estilo_cota("Standard")
        .and_then(|e| e.valor(codigo).map(str::to_owned))
}

// Sonda n1: `271 2.0` num DIMSTYLE se perdia na gravação (DIMDEC).
#[test]
fn m_n3_variavel_de_estilo_com_inteiro_escrito_como_real_e_normalizada() {
    let l = ler_dxf(&dimstyle_com("271\n2.0")).unwrap();
    assert_eq!(variavel(&l.documento, 271).as_deref(), Some("2"));
    assert!(l.avisos.is_empty(), "{:?}", l.avisos);
    let g = gravar_dxf(&l.documento).unwrap();
    assert!(
        g.avisos.iter().all(|a| !a.contains("271")),
        "{:?}",
        g.avisos
    );
    let volta = ler_dxf(&g.bytes).unwrap();
    assert_eq!(variavel(&volta.documento, 271).as_deref(), Some("2"));
}

#[test]
fn m_n3_variavel_de_estilo_ilegivel_e_ignorada_com_aviso_na_leitura() {
    for extra in ["41\nabc", "271\nxyz"] {
        let codigo: i32 = extra.split('\n').next().unwrap().parse().unwrap();
        let l = ler_dxf(&dimstyle_com(extra)).unwrap();
        assert_eq!(variavel(&l.documento, codigo), None, "{extra}");
        assert!(
            l.avisos
                .iter()
                .any(|a| a.contains("Estilo de cota Standard") && a.contains(&codigo.to_string())),
            "{extra}: {:?}",
            l.avisos
        );
        // Daí para frente nada se perde calado: a gravação não tem o que descartar.
        let g = gravar_dxf(&l.documento).unwrap();
        assert!(
            g.avisos.iter().all(|a| !a.contains("não gravado")),
            "{:?}",
            g.avisos
        );
    }
}
