//! Estilos de cota (DIMSTYLE) do DWG convertidos para `EstiloCota`, em memória (sem arquivo).

use acadrust::tables::{DimStyle, TextStyle};
use acadrust::types::{DxfVersion, Handle};
use acadrust::{BlockRecord, CadDocument};

fn documento(versao: DxfVersion) -> CadDocument {
    let mut doc = CadDocument::with_version(versao);
    let mut texto = TextStyle::new("Tecnico");
    texto.handle = Handle::new(0x7001);
    doc.text_styles.add_or_replace(texto);
    let mut seta = BlockRecord::new("_ARCHTICK");
    seta.handle = Handle::new(0x7002);
    doc.block_records.add_or_replace(seta);
    doc
}

fn valor(e: &modelo::EstiloCota, codigo: i32) -> Option<&str> {
    e.valor(codigo)
}

#[test]
fn estilo_com_valores_conhecidos() {
    let mut doc = documento(DxfVersion::AC1032);
    let mut ds = DimStyle::new("Standard");
    ds.dimtxt = 3.5;
    ds.dimtxsty_handle = Handle::new(0x7001);
    ds.dimblk = Handle::new(0x7002);
    ds.dimtol = true;
    ds.dimdec = 3;
    ds.dimpost = "<> mm".to_owned();
    doc.dim_styles.add_or_replace(ds);

    let c = leitor_dwg::converter(&doc);
    let e = c
        .documento
        .estilo_cota("standard")
        .expect("estilo Standard");
    assert_eq!(e.nome, "Standard");
    assert_eq!(e.estilo_texto, "Tecnico");
    assert_eq!(valor(e, 140), Some("3.5"));
    assert_eq!(valor(e, 342), Some("_ARCHTICK"));
    assert_eq!(valor(e, 341), None);
    assert_eq!(valor(e, 71), Some("1"));
    assert_eq!(valor(e, 271), Some("3"));
    assert_eq!(valor(e, 3), Some("<> mm"));
    // Substituiu inteiro o Standard do programa (sem duplicar) e não tem variável repetida.
    assert_eq!(
        c.documento
            .estilos_cota
            .iter()
            .filter(|x| x.nome.eq_ignore_ascii_case("Standard"))
            .count(),
        1
    );
    let mut codigos: Vec<i32> = e.variaveis.iter().map(|v| v.codigo).collect();
    let n = codigos.len();
    codigos.sort_unstable();
    codigos.dedup();
    assert_eq!(codigos.len(), n);
    assert!(c.avisos.is_empty(), "avisos: {:?}", c.avisos);
}

#[test]
fn referencias_que_faltam_avisam_e_nao_definem() {
    let mut doc = documento(DxfVersion::AC1032);
    let mut ds = DimStyle::new("Sem Ref");
    ds.dimtxsty_handle = Handle::new(0x9999);
    ds.dimblk1 = Handle::new(0x9998);
    ds.dimtxt = f64::NAN;
    doc.dim_styles.add_or_replace(ds);

    let c = leitor_dwg::converter(&doc);
    let e = c.documento.estilo_cota("Sem Ref").expect("estilo");
    assert_eq!(e.estilo_texto, "Standard");
    assert_eq!(valor(e, 343), None);
    assert_eq!(valor(e, 140), None);
    assert!(c.avisos.contains(
        &"Estilo de cota Sem Ref: estilo de texto não encontrado; usado Standard.".to_owned()
    ));
    assert!(c.avisos.contains(
        &"Estilo de cota Sem Ref: bloco de seta não encontrado; usada a seta cheia.".to_owned()
    ));
}

#[test]
fn estilo_dependente_de_xref_e_ignorado() {
    let mut doc = documento(DxfVersion::AC1032);
    let mut ds = DimStyle::new("Externo|Cota");
    ds.xref_dependent = true;
    doc.dim_styles.add_or_replace(ds);
    let c = leitor_dwg::converter(&doc);
    assert!(c.documento.estilo_cota("Externo|Cota").is_none());
}
