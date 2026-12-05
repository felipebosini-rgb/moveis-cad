//! Oráculo: o mesmo desenho gravado em DWG e em DXF pela `acadrust` deve dar o mesmo
//! `Documento2D` pelo conversor (DWG) e pelo leitor de DXF do `cad2d`.

mod comum;

use comum::comparar::{diferencas, filtrar_formas, sem_grupos_de_impressao};
use comum::rico::documento_rico;
use comum::{VERSOES, documento_de_teste, gravar_dwg, gravar_dxf, opcoes_de_teste};
use modelo::Forma2D;

#[test]
fn oraculo_dwg_x_dxf_em_todas_as_versoes() {
    let mut todas = Vec::new();
    for (versao, codigo, nome) in VERSOES {
        let doc = documento_de_teste(*versao);
        let dwg = gravar_dwg(&doc).expect("gravar dwg");
        let dxf = gravar_dxf(&doc).expect("gravar dxf");
        let desenho = leitor_dwg::ler_desenho_bytes(dwg, &opcoes_de_teste()).expect("ler dwg");
        let lido = cad2d::ler_dxf(&dxf).expect("ler dxf");
        let mut a = serde_json::to_value(&desenho.documento).unwrap();
        let mut b = serde_json::to_value(&lido.documento).unwrap();
        // Durante o desenvolvimento: `CONVERSAO_FILTRO=hachura,cota` compara só essas formas.
        if let Ok(filtro) = std::env::var("CONVERSAO_FILTRO") {
            let formas: Vec<&str> = filtro.split(',').collect();
            filtrar_formas(&mut a, &formas);
            filtrar_formas(&mut b, &formas);
        }
        sem_grupos_de_impressao(&mut a);
        sem_grupos_de_impressao(&mut b);
        let dif = diferencas(&a, &b, &[]);
        for d in dif {
            todas.push(format!("[{codigo} {nome}] {d}"));
        }
    }
    assert!(todas.is_empty(), "diferenças:\n{}", todas.join("\n"));
}

/// O desenho "rico" (texto girado, inclinado e espelhado, alinhamentos, atributos, camadas
/// desligada e congelada, hachura com elipse, POLYLINE antiga, janelas com giro): pega o que o
/// desenho básico deixa passar (mudança de sentido, de unidade ou de campo).
#[test]
fn oraculo_dwg_x_dxf_no_desenho_rico() {
    let mut todas = Vec::new();
    for versao in [
        acadrust::types::DxfVersion::AC1015,
        acadrust::types::DxfVersion::AC1018,
        acadrust::types::DxfVersion::AC1024,
        acadrust::types::DxfVersion::AC1032,
    ] {
        let doc = documento_rico(versao);
        let dwg = gravar_dwg(&doc).expect("gravar dwg");
        let dxf = gravar_dxf(&doc).expect("gravar dxf");
        let desenho = leitor_dwg::ler_desenho_bytes(dwg, &opcoes_de_teste()).expect("ler dwg");
        let lido = cad2d::ler_dxf(&dxf).expect("ler dxf");
        let mut a = serde_json::to_value(&desenho.documento).unwrap();
        let mut b = serde_json::to_value(&lido.documento).unwrap();
        sem_grupos_de_impressao(&mut a);
        sem_grupos_de_impressao(&mut b);
        for d in diferencas(&a, &b, &[]) {
            todas.push(format!("[{versao:?}] {d}"));
        }
        // O comparador troca os Ids por "#": o alvo do contorno de cada janela é conferido
        // pela posição na folha.
        let alvos = |d: &modelo::Documento2D| -> Vec<Option<usize>> {
            d.folhas
                .iter()
                .flat_map(|f| {
                    f.entidades.iter().filter_map(|e| match &e.forma {
                        Forma2D::Janela(j) => Some(
                            j.contorno
                                .and_then(|id| f.entidades.iter().position(|x| x.id == id)),
                        ),
                        _ => None,
                    })
                })
                .collect()
        };
        assert_eq!(
            alvos(&desenho.documento),
            alvos(&lido.documento),
            "[{versao:?}] alvo do contorno"
        );
    }
    assert!(todas.is_empty(), "diferenças:\n{}", todas.join("\n"));
}
