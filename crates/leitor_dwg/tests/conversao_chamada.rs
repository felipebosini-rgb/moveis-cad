//! LEADER (chamada): o conversor de DWG lê a chamada como o leitor de DXF do `cad2d` (pendência M4
//! da etapa 2: antes o DWG descartava a LEADER e DXF e DWG davam documentos diferentes).

mod comum;

use acadrust::CadDocument;
use acadrust::entities::{EntityType, Leader, Line, Text};
use acadrust::types::{DxfVersion, Vector3};
use comum::comparar::{diferencas, sem_grupos_de_impressao};
use comum::{VERSOES, gravar_dwg, gravar_dxf, opcoes_de_teste};
use leitor_dwg::converter;
use modelo::{Chamada, Documento2D, Entidade2D, Forma2D};

fn chamada_com_texto(doc: &mut CadDocument) -> acadrust::Handle {
    let texto = doc
        .add_entity(EntityType::Text(Text::with_value(
            "nota",
            Vector3::new(40.0, 40.0, 0.0),
        )))
        .unwrap();
    let mut chamada = Leader::from_vertices(vec![
        Vector3::new(0.0, 0.0, 0.0),
        Vector3::new(20.0, 20.0, 0.0),
        Vector3::new(35.0, 20.0, 0.0),
    ]);
    chamada.annotation_handle = texto;
    chamada.horizontal_direction = Vector3::new(1.0, 0.0, 0.0);
    chamada.block_offset = Vector3::new(1.5, 2.5, 0.0);
    chamada.annotation_offset = Vector3::new(3.5, 4.5, 0.0);
    chamada.text_height = 3.0;
    chamada.text_width = 12.0;
    doc.add_entity(EntityType::Leader(chamada)).unwrap();
    texto
}

fn chamadas(d: &Documento2D) -> Vec<&Chamada> {
    d.modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Chamada(c) => Some(c),
            _ => None,
        })
        .collect()
}

fn id_do_texto(d: &Documento2D) -> modelo::Id<Entidade2D> {
    d.modelo
        .iter()
        .find(|e| matches!(e.forma, Forma2D::Texto(_)))
        .expect("o texto")
        .id
}

#[test]
fn leader_vira_chamada_com_a_anotacao_ligada() {
    let mut doc = CadDocument::new();
    chamada_com_texto(&mut doc);
    let c = converter(&doc);
    assert!(c.avisos.is_empty(), "{:?}", c.avisos);
    let d = &c.documento;
    let v = chamadas(d);
    assert_eq!(v.len(), 1, "a LEADER não é mais descartada");
    let ch = v[0];
    assert_eq!(ch.vertices.len(), 3);
    assert_eq!((ch.vertices[1].x, ch.vertices[1].y), (20.0, 20.0));
    assert!(ch.seta);
    assert_eq!(ch.tipo_anotacao, 0, "com texto");
    assert_eq!((ch.altura_anotacao, ch.largura_anotacao), (3.0, 12.0));
    assert_eq!(ch.direcao_horizontal.x, 1.0);
    assert_eq!(
        (ch.deslocamento_do_bloco.x, ch.deslocamento_do_bloco.y),
        (1.5, 2.5)
    );
    assert_eq!(
        (ch.deslocamento_da_anotacao.x, ch.deslocamento_da_anotacao.y),
        (3.5, 4.5)
    );
    assert_eq!(ch.anotacao, Some(id_do_texto(d)), "ligada ao texto");
    assert!(!d.modelo.is_empty() && d.modelo.iter().all(|e| e.numeros_finitos()));
}

#[test]
fn leader_sem_anotacao_ou_com_anotacao_de_outro_tipo_fica_sem_ligacao() {
    let mut doc = CadDocument::new();
    // Anotação que o documento não representa como entidade da lista (handle que não existe).
    let mut a = Leader::from_vertices(vec![
        Vector3::new(0.0, 0.0, 0.0),
        Vector3::new(5.0, 5.0, 0.0),
    ]);
    a.annotation_handle = acadrust::Handle::new(0xFFFF);
    doc.add_entity(EntityType::Leader(a)).unwrap();
    // Sem anotação nenhuma: nada a avisar.
    let b = Leader::from_vertices(vec![
        Vector3::new(0.0, 0.0, 0.0),
        Vector3::new(9.0, 9.0, 0.0),
    ]);
    doc.add_entity(EntityType::Leader(b)).unwrap();
    let c = converter(&doc);
    let v = chamadas(&c.documento);
    assert_eq!(v.len(), 2);
    assert!(v.iter().all(|c| c.anotacao.is_none()));
    assert_eq!(
        c.avisos
            .iter()
            .filter(|a| a.contains("ficaram sem a anotação ligada"))
            .count(),
        1,
        "{:?}",
        c.avisos
    );
    assert!(c.avisos.iter().any(|a| a.starts_with("1 chamada(s)")));
}

#[test]
fn leader_com_menos_de_dois_vertices_e_lida_com_o_aviso_do_dxf() {
    let mut doc = CadDocument::new();
    doc.add_entity(EntityType::Line(Line::from_coords(
        0.0, 0.0, 0.0, 1.0, 1.0, 0.0,
    )))
    .unwrap();
    doc.add_entity(EntityType::Leader(Leader::from_vertices(vec![
        Vector3::new(1.0, 1.0, 0.0),
    ])))
    .unwrap();
    let c = converter(&doc);
    assert_eq!(chamadas(&c.documento).len(), 1, "guardada, como no DXF");
    assert!(
        c.avisos
            .iter()
            .any(|a| a.contains("LEADER com 1 vértice(s)")),
        "{:?}",
        c.avisos
    );
}

/// O mesmo desenho em DWG e em DXF dá o mesmo documento (a chamada com a ligação ao texto).
#[test]
fn oraculo_dwg_x_dxf_da_chamada() {
    let mut todas = Vec::new();
    for (versao, codigo, nome) in VERSOES {
        // R13 e R14 não têm a LEADER nos dois formatos do mesmo jeito; o resto sim.
        if matches!(*versao, DxfVersion::AC1012 | DxfVersion::AC1014) {
            continue;
        }
        let mut doc = CadDocument::with_version(*versao);
        chamada_com_texto(&mut doc);
        let dwg = gravar_dwg(&doc).expect("gravar dwg");
        let dxf = gravar_dxf(&doc).expect("gravar dxf");
        let desenho = leitor_dwg::ler_desenho_bytes(dwg, &opcoes_de_teste()).expect("ler dwg");
        let lido = cad2d::ler_dxf(&dxf).expect("ler dxf");
        assert_eq!(
            chamadas(&desenho.documento).len(),
            1,
            "{codigo} {nome}: DWG"
        );
        assert_eq!(chamadas(&lido.documento).len(), 1, "{codigo} {nome}: DXF");
        let mut a = serde_json::to_value(&desenho.documento).unwrap();
        let mut b = serde_json::to_value(&lido.documento).unwrap();
        sem_grupos_de_impressao(&mut a);
        sem_grupos_de_impressao(&mut b);
        // A linha de gancho (75) o DWG de 2000 em diante não guarda: a `acadrust` a deriva da
        // geometria (último trecho a mais de 15 graus do horizontal); aqui o trecho é horizontal.
        // O DWG 2010 ou mais novo não grava a altura e a largura da caixa de texto da chamada
        // (campos só até o 2007; ver `a5_leader_volta_*` em `especificacao.rs`).
        for d in diferencas(&a, &b, &[]) {
            if (d.contains("altura_anotacao") || d.contains("largura_anotacao"))
                && !matches!(
                    *versao,
                    DxfVersion::AC1015 | DxfVersion::AC1018 | DxfVersion::AC1021
                )
            {
                continue;
            }
            todas.push(format!("[{codigo} {nome}] {d}"));
        }
    }
    assert!(todas.is_empty(), "diferenças:\n{}", todas.join("\n"));
}
