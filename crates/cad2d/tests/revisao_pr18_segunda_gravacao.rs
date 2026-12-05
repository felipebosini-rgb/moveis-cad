//! Regressões da gravação dos achados da segunda passada da revisão do PR 18 (M-N1, M-N2,
//! M-N5, M-N6, M-N7). Cada teste traz o código do achado e parte da sonda que o reproduziu.
//! Sem equivalente no Pascal.

mod comum;

use cad2d::documento::{
    Bloco, Documento2D, Entidade2D, Forma2D, GrupoDxf, Insercao, Linha, VariavelCota, Vetor3D,
    blocos_com_referencia_circular,
};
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

// ---------------------------------------------------------------------------------------
// M-N2: entidade guardada com grupo inválido sai inteira
// ---------------------------------------------------------------------------------------

fn elipse_com_10(valor: &str) -> Entidade2D {
    let g = |c: i32, v: &str| GrupoDxf::novo(c, v);
    Entidade2D::nova(Forma2D::Guardada {
        tipo: "ELLIPSE".into(),
        grupos: vec![
            g(100, "AcDbEllipse"),
            g(10, valor),
            g(20, "0"),
            g(30, "0"),
            g(11, "2"),
            g(21, "0"),
            g(31, "0"),
            g(40, "0.5"),
            g(41, "0"),
            g(42, "6.283185307179586"),
        ],
    })
}

// Sonda n7: ELLIPSE com `10 abc` saía sem o centro (malformada).
#[test]
fn m_n2_guardada_com_grupo_ruim_sai_inteira_com_aviso() {
    let mut d = Documento2D::novo();
    d.modelo.push(elipse_com_10("abc"));
    d.modelo.push(elipse_com_10("1"));
    let g = gravar_dxf(&d).unwrap();
    assert!(
        g.avisos
            .iter()
            .any(|a| a.contains("ELLIPSE") && a.contains("não gravada") && a.contains("grupo 10")),
        "{:?}",
        g.avisos
    );
    let volta = ler_dxf(&g.bytes).unwrap();
    // A boa fica, a ruim sai: nenhuma ELLIPSE sem o centro.
    assert_eq!(contar(&volta.documento.modelo, "ELLIPSE"), 1);
    let Forma2D::Guardada { grupos, .. } = &volta.documento.modelo[0].forma else {
        panic!()
    };
    assert!(grupos.iter().any(|g| g.codigo == 10 && g.valor == "1"));
}

#[test]
fn m_n2_grupo_de_estrutura_ainda_sai_sozinho_e_a_entidade_fica() {
    let mut d = Documento2D::novo();
    let mut e = elipse_com_10("1");
    if let Forma2D::Guardada { grupos, .. } = &mut e.forma {
        grupos.push(GrupoDxf::novo(5, "FFFF"));
        grupos.push(GrupoDxf::novo(330, "1F"));
    }
    d.modelo.push(e);
    let g = gravar_dxf(&d).unwrap();
    assert_eq!(
        contar(&ler_dxf(&g.bytes).unwrap().documento.modelo, "ELLIPSE"),
        1
    );
    assert!(g.avisos.iter().any(|a| a.contains("Grupo 5 ")));
}

// ---------------------------------------------------------------------------------------
// M-N6: inserção que fecha ciclo de blocos não é gravada
// ---------------------------------------------------------------------------------------

fn insercao_de(bloco: &str, x: f64) -> Entidade2D {
    Entidade2D::nova(Forma2D::Insercao(Insercao {
        nome_bloco: bloco.into(),
        posicao: Vetor3D::novo(x, 0.0, 0.0),
        ..Insercao::default()
    }))
}

fn linha_unitaria() -> Entidade2D {
    Entidade2D::nova(Forma2D::Linha(Linha {
        inicio: Vetor3D::novo(0.0, 0.0, 0.0),
        fim: Vetor3D::novo(1.0, 1.0, 0.0),
    }))
}

// Sonda n6: o bloco que se insere era gravado, e o ezdxf acusava `104 Invalid block reference
// cycle`.
#[test]
fn m_n6_bloco_que_se_insere_a_si_mesmo_e_gravado_sem_a_insercao_circular() {
    let mut d = Documento2D::novo();
    let mut a = Bloco::novo("A");
    a.entidades.push(linha_unitaria());
    a.entidades.push(insercao_de("A", 1.0));
    a.entidades.push(insercao_de("A", 2.0));
    d.blocos.push(a);
    d.modelo.push(insercao_de("A", 0.0));
    let g = gravar_dxf(&d).unwrap();
    let avisos_de_ciclo = g
        .avisos
        .iter()
        .filter(|a| a.contains("ciclo de blocos"))
        .count();
    // Os avisos iguais são juntados num só.
    assert_eq!(avisos_de_ciclo, 1, "{:?}", g.avisos);
    let volta = ler_dxf(&g.bytes).unwrap();
    assert!(blocos_com_referencia_circular(&volta.documento).is_empty());
    assert!(
        volta
            .avisos
            .iter()
            .all(|a| !a.contains("se insere a si mesmo")),
        "{:?}",
        volta.avisos
    );
    // O que não fecha ciclo fica: a LINE do bloco e a inserção do modelo.
    let a = volta.documento.bloco("A").unwrap();
    assert_eq!(contar(&a.entidades, "LINE"), 1);
    assert_eq!(contar(&a.entidades, "INSERT"), 0);
    assert_eq!(contar(&volta.documento.modelo, "INSERT"), 1);
    // O documento do chamador não muda.
    assert_eq!(d.blocos[0].entidades.len(), 3);
}

#[test]
fn m_n6_ciclo_indireto_perde_so_a_insercao_de_volta() {
    let mut d = Documento2D::novo();
    for (nome, destino) in [("A", "B"), ("B", "C"), ("C", "A")] {
        let mut b = Bloco::novo(nome);
        b.entidades.push(linha_unitaria());
        b.entidades.push(insercao_de(destino, 1.0));
        d.blocos.push(b);
    }
    d.modelo.push(insercao_de("A", 0.0));
    let g = gravar_dxf(&d).unwrap();
    let volta = ler_dxf(&g.bytes).unwrap().documento;
    assert!(blocos_com_referencia_circular(&volta).is_empty());
    // A -> B -> C ficam; C -> A (a que fecha) sai.
    assert_eq!(contar(&volta.bloco("A").unwrap().entidades, "INSERT"), 1);
    assert_eq!(contar(&volta.bloco("B").unwrap().entidades, "INSERT"), 1);
    assert_eq!(contar(&volta.bloco("C").unwrap().entidades, "INSERT"), 0);
}

#[test]
fn m_n6_cadeia_longa_sem_ciclo_nao_perde_nada_e_nao_estoura_a_pilha() {
    let mut d = Documento2D::novo();
    let n = 3000;
    for k in 0..n {
        let mut b = Bloco::novo(format!("N{k}"));
        b.entidades.push(linha_unitaria());
        if k + 1 < n {
            b.entidades.push(insercao_de(&format!("N{}", k + 1), 1.0));
        }
        d.blocos.push(b);
    }
    d.modelo.push(insercao_de("N0", 0.0));
    let g = gravar_dxf(&d).unwrap();
    assert!(
        g.avisos.iter().all(|a| !a.contains("ciclo")),
        "{:?}",
        &g.avisos[..g.avisos.len().min(3)]
    );
}

#[test]
fn m_n6_diamante_nao_e_ciclo() {
    // A insere B e C; os dois inserem D: sem ciclo, nada sai.
    let mut d = Documento2D::novo();
    for (nome, destinos) in [
        ("A", vec!["B", "C"]),
        ("B", vec!["D"]),
        ("C", vec!["D"]),
        ("D", vec![]),
    ] {
        let mut b = Bloco::novo(nome);
        b.entidades.push(linha_unitaria());
        for dest in destinos {
            b.entidades.push(insercao_de(dest, 1.0));
        }
        d.blocos.push(b);
    }
    d.modelo.push(insercao_de("A", 0.0));
    let g = gravar_dxf(&d).unwrap();
    assert!(
        g.avisos.iter().all(|a| !a.contains("ciclo")),
        "{:?}",
        g.avisos
    );
    let volta = ler_dxf(&g.bytes).unwrap().documento;
    assert_eq!(contar(&volta.bloco("A").unwrap().entidades, "INSERT"), 2);
}

// ---------------------------------------------------------------------------------------
// M-N7: ajuste de cota inválido
// ---------------------------------------------------------------------------------------

// Sonda n5: ajuste `41 = "abc"` sumia do arquivo com `avisos = []`.
#[test]
fn m_n7_ajuste_de_cota_invalido_e_descartado_com_aviso() {
    let mut l = ler_dxf(&bytes_de("autocad-2020-cad4-r2000.dxf")).unwrap();
    let mut alterou = false;
    for e in &mut l.documento.modelo {
        if let Forma2D::Cota(c) = &mut e.forma {
            c.ajustes.push(VariavelCota {
                codigo: 41,
                valor: "abc".into(),
            });
            c.ajustes.push(VariavelCota {
                codigo: 3,
                valor: "a\r\n  0\r\nLINE".into(),
            });
            c.ajustes.push(VariavelCota {
                codigo: 271,
                valor: "2.0".into(),
            });
            alterou = true;
            break;
        }
    }
    assert!(alterou);
    let g = gravar_dxf(&l.documento).unwrap();
    for trecho in ["Grupo 41 de ajuste de cota", "Grupo 3 de ajuste de cota"] {
        assert!(
            g.avisos.iter().any(|a| a.contains(trecho)),
            "{trecho}: {:?}",
            g.avisos
        );
    }
    // O ajuste inteiro escrito como real é gravado (o gravador arredonda), sem aviso.
    assert!(g.avisos.iter().all(|a| !a.contains("Grupo 271")));
    assert!(!texto_de(&g.bytes).contains("LINE\r\n  0\r\nLINE"));
    let volta = ler_dxf(&g.bytes).unwrap();
    let c = volta
        .documento
        .modelo
        .iter()
        .find_map(|e| match &e.forma {
            Forma2D::Cota(c) if c.ajuste(271).is_some() => Some(c),
            _ => None,
        })
        .expect("a cota com o ajuste 271 volta");
    assert_eq!(c.ajuste(271), Some("2"));
    assert!(c.ajuste(41).is_none() || c.ajuste(41) != Some("abc"));
}

// O DXF de `tests/dxf/casos` (auditado pelo ezdxf no CI): o ezdxf acusava `104 Invalid block
// reference cycle` no arquivo gravado a partir dele.
#[test]
fn m_n6_dxf_do_bloco_que_se_insere_grava_sem_ciclo() {
    let l = ler_dxf(&std::fs::read(pasta().join("casos").join("bloco-que-se-insere.dxf")).unwrap())
        .unwrap();
    assert!(l.avisos.iter().any(|a| a.contains("se insere a si mesmo")));
    let g = gravar_dxf(&l.documento).unwrap();
    let volta = ler_dxf(&g.bytes).unwrap();
    assert!(volta.avisos.is_empty(), "{:?}", volta.avisos);
    assert!(blocos_com_referencia_circular(&volta.documento).is_empty());
}
