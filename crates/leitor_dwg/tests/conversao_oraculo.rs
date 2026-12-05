//! Oráculo: o mesmo desenho gravado em DWG e em DXF pela `acadrust` deve dar o mesmo
//! `Documento2D` pelo conversor (DWG) e pelo leitor de DXF do `cad2d`.

mod comum;

use comum::comparar::{diferencas, filtrar_formas, sem_grupos_de_impressao};
use comum::{VERSOES, documento_de_teste, gravar_dwg, gravar_dxf, opcoes_de_teste};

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
