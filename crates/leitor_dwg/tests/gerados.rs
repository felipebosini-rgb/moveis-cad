//! Desenhos sintéticos montados com a API da `acadrust`, gravados em DWG (cada versão que o
//! gravador aceita) e em DXF, lidos de volta e comparados entre si.
//!
//! Um teste por versão. Versão que falha é um achado sobre a `acadrust`: o teste falha, não
//! se esconde nada. Nenhum arquivo de pessoa é usado aqui.

mod comum;

use acadrust::types::DxfVersion;
use comum::{documento_de_teste, documento_r12, gravar_dwg, gravar_dxf, ler_dxf, opcoes_de_teste};
use leitor_dwg::comparacao::comparar;
use leitor_dwg::ler_bytes;

/// No DWG R13 e R14 a medida de uma cota não é gravada (o campo existe só a partir do 2000;
/// confira `read_common_dimension` na `acadrust`, bloco `r2000_plus`), então ela volta como 0.
/// É limite do formato, não bug: só essa diferença, e só nessas versões, é tolerada.
fn sem_medida_de_cota(versao: DxfVersion, diferencas: Vec<String>) -> Vec<String> {
    if matches!(versao, DxfVersion::AC1012 | DxfVersion::AC1014) {
        diferencas
            .into_iter()
            .filter(|d| {
                !(d.starts_with("DIMENSION_") && d.contains(": medida: ") && !d.contains("; "))
            })
            .collect()
    } else {
        diferencas
    }
}

fn roda(versao: DxfVersion, codigo: &str, nome: &str) {
    let original = documento_de_teste(versao);
    let total_original = original.entities().count();

    let dwg = gravar_dwg(&original).unwrap_or_else(|e| panic!("DWG {nome} ({codigo}): {e}"));
    assert_eq!(&dwg[..6], codigo.as_bytes(), "cabeçalho gravado");
    let dxf = gravar_dxf(&original).unwrap_or_else(|e| panic!("DXF {nome} ({codigo}): {e}"));

    let leitura = ler_bytes(dwg, &opcoes_de_teste()).unwrap_or_else(|e| {
        panic!(
            "DWG {nome} ({codigo}) gravado não abre: {e} / {:?}",
            e.detalhe_tecnico()
        )
    });
    let relatorio = &leitura.relatorio;
    assert_eq!(relatorio.versao_codigo, codigo);
    assert!(
        relatorio.dados_utilizaveis,
        "DWG {nome}: sem dados utilizáveis"
    );
    println!(
        "DWG {nome} ({codigo}): {} entidades lidas (original {total_original}), {} avisos, {} erros recuperados, {} registros pulados",
        relatorio.total_entidades(),
        relatorio.avisos.len(),
        relatorio.erros_recuperados,
        relatorio.registros_pulados,
    );
    println!("  por tipo: {:?}", relatorio.entidades_por_tipo());

    let do_dxf = ler_dxf(dxf).unwrap_or_else(|e| panic!("DXF {nome} ({codigo}): {e}"));
    println!(
        "DXF {nome} ({codigo}): {} entidades lidas",
        do_dxf.entities().count()
    );

    let c = comparar(&leitura.documento, &do_dxf, true, 1000);
    println!(
        "DWG x DXF {nome}: comparadas {}, iguais {}, diferenças {}",
        c.total_comparado, c.iguais, c.total_diferencas
    );
    let dif = sem_medida_de_cota(versao, c.diferencas.clone());
    for d in &c.diferencas {
        println!("  - {d}");
    }
    assert!(
        dif.is_empty(),
        "DWG x DXF {nome} ({codigo}): {} diferenças, ver a saída (--nocapture)",
        dif.len()
    );

    // Contra o original: a leitura não pode perder nem inventar entidades.
    let c_orig = comparar(&original, &leitura.documento, true, 1000);
    for d in &c_orig.diferencas {
        println!("  (original x DWG) {d}");
    }
    let dif_orig = sem_medida_de_cota(versao, c_orig.diferencas);
    assert!(
        dif_orig.is_empty(),
        "original x DWG {nome} ({codigo}): {} diferenças",
        dif_orig.len()
    );
}

macro_rules! versao {
    ($fn:ident, $v:ident, $codigo:expr, $nome:expr) => {
        #[test]
        fn $fn() {
            roda(DxfVersion::$v, $codigo, $nome);
        }
    };
}

versao!(versao_r13, AC1012, "AC1012", "R13");
versao!(versao_r14, AC1014, "AC1014", "R14");
versao!(versao_2000, AC1015, "AC1015", "2000");
versao!(versao_2004, AC1018, "AC1018", "2004");
versao!(versao_2007, AC1021, "AC1021", "2007");
versao!(versao_2010, AC1024, "AC1024", "2010");
versao!(versao_2013, AC1027, "AC1027", "2013");
versao!(versao_2018, AC1032, "AC1032", "2018");

/// Um desenho sem nenhuma entidade é um desenho vazio válido, não "não abriu".
#[test]
fn desenho_vazio_abre_em_todas_as_versoes() {
    for &(versao, codigo, nome) in comum::VERSOES {
        let dwg = gravar_dwg(&acadrust::CadDocument::with_version(versao))
            .unwrap_or_else(|e| panic!("{nome}: {e}"));
        let leitura = ler_bytes(dwg, &opcoes_de_teste()).unwrap_or_else(|e| {
            panic!(
                "desenho vazio {nome} ({codigo}) não abre: {e} / {:?}",
                e.detalhe_tecnico()
            )
        });
        assert_eq!(leitura.relatorio.total_entidades(), 0, "{nome}");
    }
}

/// R12 (AC1009): o gravador só dá conta de linhas e círculos (ver `documento_r12`), então o
/// teste é menor que o das outras versões, mas confere o mesmo: abre, conta e as coordenadas
/// voltam iguais.
#[test]
fn dwg_r12_linhas_e_circulos() {
    let original = documento_r12(300);
    let dwg = gravar_dwg(&original).expect("gravar DWG R12");
    assert_eq!(&dwg[..6], b"AC1009");
    let leitura = ler_bytes(dwg, &opcoes_de_teste())
        .unwrap_or_else(|e| panic!("DWG R12 gravado não abre: {e} / {:?}", e.detalhe_tecnico()));
    assert_eq!(leitura.relatorio.versao_codigo, "AC1009");
    assert_eq!(leitura.relatorio.total_entidades(), 600);
    let por_tipo = leitura.relatorio.entidades_por_tipo();
    assert_eq!(por_tipo.get("LINE"), Some(&300), "{por_tipo:?}");
    assert_eq!(por_tipo.get("CIRCLE"), Some(&300), "{por_tipo:?}");
    let c = comparar(&original, &leitura.documento, true, 8);
    assert!(c.sao_iguais(), "{c:?}");
}
