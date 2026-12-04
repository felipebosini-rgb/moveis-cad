//! Regressões dos achados da revisão do PR 18 (etapa 1 do CAD 2D). Cada teste traz o código
//! do achado (B1, B2, I1...) e parte da sonda que o reproduziu. Sem equivalente no Pascal.

mod comum;

use cad2d::documento::{Forma2D, Hachura};
use cad2d::ler_dxf;
use comum::*;

// ---------------------------------------------------------------------------------------
// B1: contagens da HATCH não multiplicam memória
// ---------------------------------------------------------------------------------------

fn hachura_do(bytes: &[u8]) -> (Hachura, Vec<String>) {
    let l = ler_dxf(bytes).expect("lê");
    let Forma2D::Hachura(h) = &l.documento.modelo[0].forma else {
        panic!("não é hachura")
    };
    (h.clone(), l.avisos)
}

/// Total de itens criados (contornos, vértices, bordas, nós, controles, linhas, traços, sementes).
fn itens(h: &Hachura) -> usize {
    use cad2d::documento::BordaHachura;
    let mut n = h.contornos.len() + h.linhas.len() + h.sementes.len();
    for c in &h.contornos {
        n += c.vertices.len() + c.bordas.len();
        for b in &c.bordas {
            if let BordaHachura::Spline { nos, controle, .. } = b {
                n += nos.len() + controle.len();
            }
        }
    }
    for l in &h.linhas {
        n += l.tracos.len();
    }
    n
}

// Sonda s1: `78 n` seguido de n pares `79 n`.
// Pascal: sem equivalente (o Pascal tinha o mesmo padrão, sem limite).
#[test]
fn b1_linhas_de_padrao_nao_multiplicam_tracos() {
    for n in [1000usize, 4000, 40_000] {
        let mut s =
            String::from("0\nSECTION\n2\nENTITIES\n0\nHATCH\n100\nAcDbHatch\n70\n0\n91\n0\n78\n");
        s.push_str(&format!("{n}\n"));
        for _ in 0..n {
            s.push_str(&format!("79\n{n}\n"));
        }
        s.push_str("0\nENDSEC\n0\nEOF\n");
        let pares = s.lines().count() / 2;
        let (h, avisos) = hachura_do(s.as_bytes());
        assert!(
            itens(&h) <= pares,
            "n={n}: {} itens para {pares} pares",
            itens(&h)
        );
        assert!(
            avisos.iter().any(|a| a.contains("Hachura com contagens")),
            "avisa: {avisos:?}"
        );
    }
}

// Sonda s1b: `91 n` e depois n vezes `92 2` / `93 2n`.
#[test]
fn b1_contornos_nao_multiplicam_vertices() {
    for n in [3000usize, 40_000] {
        let mut s = format!("0\nSECTION\n2\nENTITIES\n0\nHATCH\n100\nAcDbHatch\n91\n{n}\n");
        for _ in 0..n {
            s.push_str(&format!("92\n2\n93\n{}\n", 2 * n));
        }
        s.push_str("0\nENDSEC\n0\nEOF\n");
        let pares = s.lines().count() / 2;
        let (h, avisos) = hachura_do(s.as_bytes());
        assert!(
            itens(&h) <= pares,
            "n={n}: {} itens para {pares} pares",
            itens(&h)
        );
        assert!(!avisos.is_empty());
    }
}

#[test]
fn b1_bordas_com_spline_nao_multiplicam_nos_e_controles() {
    // Contorno com n bordas `72 4` cada uma dizendo ter n nós e n pontos de controle.
    let n = 20_000usize;
    let mut s =
        String::from("0\nSECTION\n2\nENTITIES\n0\nHATCH\n100\nAcDbHatch\n91\n1\n92\n0\n93\n");
    s.push_str(&format!("{n}\n"));
    for _ in 0..n {
        s.push_str(&format!("72\n4\n94\n3\n73\n0\n74\n0\n95\n{n}\n96\n{n}\n"));
    }
    s.push_str("0\nENDSEC\n0\nEOF\n");
    let pares = s.lines().count() / 2;
    let (h, _) = hachura_do(s.as_bytes());
    assert!(itens(&h) <= pares, "{} itens para {pares} pares", itens(&h));
}

// A sonda s7: o teste antigo não tinha `100 AcDbHatch`; aqui as contagens enormes valem.
#[test]
fn b1_contagem_enorme_com_marcador_e_limitada() {
    let texto = "  0\r\nSECTION\r\n  2\r\nENTITIES\r\n  0\r\nHATCH\r\n100\r\nAcDbHatch\r\n 91\r\n2000000000\r\n 92\r\n2\r\n 93\r\n2000000000\r\n 78\r\n2000000000\r\n 98\r\n2000000000\r\n  0\r\nENDSEC\r\n  0\r\nEOF\r\n";
    let pares = texto.lines().count() / 2;
    let (h, _) = hachura_do(texto.as_bytes());
    assert!(itens(&h) <= pares);
}

#[test]
fn b1_hachura_legitima_nao_perde_nada_nem_avisa() {
    // Todas as hachuras dos arquivos de referência passam sem o aviso de contagem.
    for nome in [
        "autocad-2020-cad14-r2018.dxf",
        "autocad-2020-cad3-r2018.dxf",
    ] {
        let l = ler(nome);
        assert!(
            !l.avisos.iter().any(|a| a.contains("Hachura com contagens")),
            "{nome}: {:?}",
            l.avisos
        );
    }
}
