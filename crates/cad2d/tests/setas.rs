//! Os blocos de seta das cotas (`cad2d::setas`). Portado de `TTesteDxf` do original em Pascal.

mod comum;

use cad2d::documento::{COR_POR_BLOCO, Documento2D, Forma2D, Vetor3D};
use cad2d::setas::{NOMES_DE_SETA, garantir_bloco_de_seta, nome_da_seta, seta_encurta_linha};
use comum::*;

fn conferir_ponto(onde: &str, a: Vetor3D, b: Vetor3D) {
    assert!((a.x - b.x).abs() <= 1e-6, "{onde} X: {} e {}", a.x, b.x);
    assert!((a.y - b.y).abs() <= 1e-6, "{onde} Y: {} e {}", a.y, b.y);
}

// Pascal: TTesteDxf.BlocosDeSetaIguaisAoAutoCad
// Os 19 blocos criados pelo programa são iguais aos que o AutoCAD 2020 grava.
#[test]
fn blocos_de_seta_iguais_ao_autocad() {
    let referencia = doc("autocad-2020-setas-r2000.dxf");
    for nome in NOMES_DE_SETA {
        let br = referencia
            .bloco(nome)
            .unwrap_or_else(|| panic!("o AutoCAD tem {nome}"));
        let mut novo = Documento2D::novo();
        assert!(garantir_bloco_de_seta(&mut novo, nome), "{nome}");
        let bn = novo.bloco(nome).unwrap_or_else(|| panic!("criado {nome}"));
        assert_eq!(
            br.entidades.len(),
            bn.entidades.len(),
            "{nome}: número de entidades"
        );
        for (j, (er, en)) in br.entidades.iter().zip(&bn.entidades).enumerate() {
            let onde = format!("{nome}[{j}]");
            assert_eq!(er.nome_dxf(), en.nome_dxf(), "{onde} tipo");
            assert_eq!(en.comuns.cor, COR_POR_BLOCO, "{onde} cor ByBlock");
            match (&er.forma, &en.forma) {
                (Forma2D::Linha(a), Forma2D::Linha(b)) => {
                    conferir_ponto(&format!("{onde} início"), a.inicio, b.inicio);
                    conferir_ponto(&format!("{onde} fim"), a.fim, b.fim);
                }
                (Forma2D::Arco(a), Forma2D::Arco(b)) => {
                    conferir_ponto(&format!("{onde} centro"), a.centro, b.centro);
                    perto(a.raio, b.raio, 1e-6);
                    perto(a.angulo_inicio, b.angulo_inicio, 1e-6);
                    perto(a.angulo_fim, b.angulo_fim, 1e-6);
                }
                (Forma2D::Circulo(a), Forma2D::Circulo(b)) => {
                    conferir_ponto(&format!("{onde} centro"), a.centro, b.centro);
                    perto(a.raio, b.raio, 1e-6);
                }
                (Forma2D::Solido(a), Forma2D::Solido(b)) => {
                    for v in 0..4 {
                        conferir_ponto(&format!("{onde} canto {v}"), a.cantos[v], b.cantos[v]);
                    }
                }
                (Forma2D::Polilinha(a), Forma2D::Polilinha(b)) => {
                    assert_eq!(a.fechada, b.fechada, "{onde} fechada");
                    perto(a.largura_constante, b.largura_constante, 1e-9);
                    assert_eq!(a.vertices.len(), b.vertices.len(), "{onde} vértices");
                    for (va, vb) in a.vertices.iter().zip(&b.vertices) {
                        perto(va.x, vb.x, 1e-9);
                        perto(va.y, vb.y, 1e-9);
                        perto(va.bojo, vb.bojo, 1e-9);
                    }
                }
                (a, b) => panic!("{onde}: {a:?} e {b:?}"),
            }
        }
    }
}

// Extra: o nome da seta como o AutoCAD grava.
#[test]
fn nome_da_seta_normaliza() {
    for n in ["_OPEN", "Open", "_open", " _Open "] {
        assert_eq!(nome_da_seta(n), "_Open", "{n}");
    }
    for n in ["", ".", "ClosedFilled", "_closedfilled", "  "] {
        assert_eq!(nome_da_seta(n), "", "{n:?} é a seta cheia");
    }
    assert_eq!(nome_da_seta("MINHA-SETA"), "MINHA-SETA");
    assert_eq!(nome_da_seta("none"), "_None");
    assert_eq!(nome_da_seta("ARCHTICK"), "_ArchTick");
}

// Extra (`CotaComSetasDoPrograma`, `SetaQueNaoExisteViraCheia`): quais setas encurtam a linha de
// cota e o que `garantir_bloco_de_seta` faz com nome cheio, de usuário e do AutoCAD.
#[test]
fn seta_encurta_linha_e_garante_o_bloco() {
    for n in [
        "",
        "_Open",
        "_Closed",
        "_Dot",
        "_BoxFilled",
        "_DatumBlank",
        "_Origin",
    ] {
        assert!(seta_encurta_linha(n), "{n} encurta");
    }
    for n in [
        "_ArchTick",
        "_Oblique",
        "_DotSmall",
        "_Small",
        "_Integral",
        "_None",
        "oblique",
    ] {
        assert!(!seta_encurta_linha(n), "{n} não encurta");
    }
    let mut d = Documento2D::novo();
    assert!(garantir_bloco_de_seta(&mut d, ""), "cheia não é bloco");
    assert!(d.blocos.is_empty());
    assert!(
        !garantir_bloco_de_seta(&mut d, "MINHA-SETA"),
        "do usuário que falta"
    );
    assert!(d.blocos.is_empty());
    assert!(garantir_bloco_de_seta(&mut d, "open"));
    assert_eq!(d.blocos.len(), 1);
    assert_eq!(d.blocos[0].nome, "_Open");
    assert!(!d.blocos[0].anonimo);
    assert!(garantir_bloco_de_seta(&mut d, "_OPEN"), "já existe");
    assert_eq!(d.blocos.len(), 1, "não duplica");
    // _None é um bloco vazio.
    assert!(garantir_bloco_de_seta(&mut d, "_None"));
    assert!(d.bloco("_None").unwrap().entidades.is_empty());
    // Bloco do usuário que existe vale.
    d.blocos.push(cad2d::documento::Bloco::novo("MINHA-SETA"));
    assert!(garantir_bloco_de_seta(&mut d, "MINHA-SETA"));
}
