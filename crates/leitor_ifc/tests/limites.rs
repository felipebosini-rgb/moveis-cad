//! Limites próprios: tamanho do arquivo, entidades, profundidade de referências, triângulos por
//! objeto e no total, e referências cíclicas (que não podem prender nem derrubar a leitura).

mod comum;

use comum::{exportar_exemplo, ifc_minimo, mapeado, opcoes};
use leitor_ifc::{Erro, Limite, Opcoes, ler_arquivo, ler_bytes};

fn limite_de(erro: &Erro) -> Option<Limite> {
    match erro {
        Erro::LimiteExcedido { qual, .. } => Some(*qual),
        _ => None,
    }
}

#[test]
fn arquivo_maior_que_o_limite_e_recusado_antes_de_ler_o_conteudo() {
    let caminho =
        std::env::temp_dir().join(format!("leitor_ifc_grande_{}.ifc", std::process::id()));
    std::fs::write(&caminho, ifc_minimo()).unwrap();
    let pequeno = Opcoes {
        tamanho_maximo_arquivo: 100,
        ..opcoes(false)
    };
    let erro = ler_arquivo(&caminho, &pequeno).unwrap_err();
    assert!(
        matches!(erro, Erro::ArquivoGrande { limite: 100, .. }),
        "{erro:?}"
    );
    let erro = ler_bytes(ifc_minimo(), &pequeno).unwrap_err();
    assert!(
        matches!(erro, Erro::ArquivoGrande { limite: 100, .. }),
        "{erro:?}"
    );
    let _ = std::fs::remove_file(&caminho);
}

#[test]
fn pasta_no_lugar_de_arquivo_e_recusada() {
    let erro = ler_arquivo(std::env::temp_dir(), &opcoes(false)).unwrap_err();
    assert_eq!(erro, Erro::NaoEArquivo);
}

#[test]
fn entidades_demais_param_antes_da_geometria() {
    let (bytes, _, _, _) = exportar_exemplo(0);
    let poucas = Opcoes {
        entidades_maximas: 10,
        ..opcoes(true)
    };
    let erro = ler_bytes(bytes, &poucas).unwrap_err();
    assert_eq!(limite_de(&erro), Some(Limite::Entidades), "{erro:?}");
}

fn cadeia(comprimento: u32) -> Vec<u8> {
    let mut texto =
        String::from("ISO-10303-21;\nHEADER;\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n");
    for i in 1..comprimento {
        texto.push_str(&format!("#{i}=IFCX(#{});\n", i + 1));
    }
    texto.push_str(&format!(
        "#{comprimento}=IFCX($);\nENDSEC;\nEND-ISO-10303-21;\n"
    ));
    texto.into_bytes()
}

#[test]
fn cadeia_de_referencias_longa_demais_e_recusada() {
    let erro = ler_bytes(cadeia(100), &opcoes(false)).unwrap_err();
    assert_eq!(
        limite_de(&erro),
        Some(Limite::ProfundidadeReferencias),
        "{erro:?}"
    );
    let leitura = ler_bytes(cadeia(30), &opcoes(false)).expect("cadeia curta passa");
    assert_eq!(leitura.relatorio.profundidade_referencias, 30);
}

#[test]
fn referencias_circulares_nao_prendem_a_leitura() {
    let texto = b"ISO-10303-21;\nHEADER;\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n#1=IFCX(#2);\n#2=IFCX(#1);\n#3=IFCX(#3);\nENDSEC;\nEND-ISO-10303-21;\n".to_vec();
    let inicio = std::time::Instant::now();
    let leitura = ler_bytes(texto, &opcoes(true)).expect("ciclo não é erro: é aviso");
    assert!(
        leitura.relatorio.ciclos_referencias >= 2,
        "{:?}",
        leitura.relatorio.ciclos_referencias
    );
    assert!(
        leitura
            .relatorio
            .avisos
            .iter()
            .any(|a| a.contains("circular"))
    );
    assert!(inicio.elapsed() < std::time::Duration::from_secs(5));
}

/// Um `.ifc` com um único elemento cujo corpo é um `IFCTRIANGULATEDFACESET` direto de `triangulos`
/// triângulos (três vértices próprios cada). Texto STEP gerado aqui.
fn faceset_direto(triangulos: usize) -> Vec<u8> {
    use std::fmt::Write as _;
    let mut pontos = String::new();
    let mut faces = String::new();
    for t in 0..triangulos {
        let (x, y) = ((t % 1000) as f64, (t / 1000) as f64);
        if t > 0 {
            pontos.push(',');
            faces.push(',');
        }
        let _ = write!(pontos, "({x}.,{y}.,0.),({x}.5,{y}.,1.),({x}.,{y}.5,2.)");
        let a = 3 * t + 1;
        let _ = write!(faces, "({a},{},{})", a + 1, a + 2);
    }
    format!(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('ViewDefinition [X]'),'2;1');\nFILE_NAME('f.ifc','2026-01-01T00:00:00',(''),(''),'','Teste','');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
#100=IFCPROJECT('0xScRe4drECQ4DMSqUjd6d',$,'p',$,$,$,$,(#201),#301);\n\
#201=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.0E-5,#210,$);\n\
#202=IFCGEOMETRICREPRESENTATIONSUBCONTEXT('Body','Model',*,*,*,*,#201,$,.MODEL_VIEW.,$);\n\
#210=IFCAXIS2PLACEMENT3D(#901,$,$);\n\
#301=IFCUNITASSIGNMENT((#311));\n\
#311=IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.);\n\
#901=IFCCARTESIANPOINT((0.,0.,0.));\n\
#511=IFCLOCALPLACEMENT($,#512);\n#512=IFCAXIS2PLACEMENT3D(#901,$,$);\n\
#2000=IFCCARTESIANPOINTLIST3D(({pontos}));\n\
#2001=IFCTRIANGULATEDFACESET(#2000,$,.F.,({faces}),$);\n\
#1020=IFCSHAPEREPRESENTATION(#202,'Body','Tessellation',(#2001));\n\
#1010=IFCPRODUCTDEFINITIONSHAPE($,$,(#1020));\n\
#1000=IFCBUILDINGELEMENTPROXY('1kTvXnbbzCWw8lcMd1dR4o',$,'P',$,$,#511,#1010,$,$);\n\
ENDSEC;\nEND-ISO-10303-21;\n"
    )
    .into_bytes()
}

#[test]
fn triangulos_demais_por_objeto_viram_falha_do_objeto_e_o_arquivo_segue() {
    // Revisão do PR 85, M-b: o teto de triângulos por objeto é conferido depois de montado. Um
    // objeto de 120.000 triângulos com teto de 110.000 não entra na malha: vira falha dele (com
    // GlobalId e motivo), e o arquivo continua. Cada objeto de `mapeado(6, 100)` tem 120.000. Aqui
    // o ramo é o de triângulos, e não o de memória: a conta de saída desse objeto dá ~182 bytes por
    // triângulo (menos que os 252 do teto de memória), então o de triângulos é que pega.
    let por_objeto = Opcoes {
        triangulos_maximos_por_objeto: 110_000,
        ..opcoes(true)
    };
    let leitura = ler_bytes(mapeado(6, 100), &por_objeto).expect("o arquivo segue");
    assert!(leitura.malhas.is_empty());
    assert_eq!(leitura.relatorio.elementos_com_falha, 1);
    let falha = &leitura.relatorio.falhas_de_elementos[0];
    assert_eq!(falha.tipo, "IFCBUILDINGELEMENTPROXY");
    assert_eq!(falha.global_id, "1kTvXnbbzCWw8lcMd1dR4o");
    assert!(
        falha.motivo.contains("120000 triângulos"),
        "{}",
        falha.motivo
    );
}

#[test]
fn faceset_direto_acima_do_teto_de_triangulos_vira_falha_por_triangulos() {
    // Revisão do PR 85, M-b: o ramo de triângulos também é alcançável sem itens mapeados. Um
    // faceset direto de 1.000 triângulos sai com ~168 bytes de saída por triângulo (168.000 no
    // total), abaixo do teto de memória de 900 × 252 bytes. Com teto de 900 triângulos, o objeto é
    // recusado pelo número de triângulos; com teto de 1.000, passa (o teto é "maior que").
    let apertado = Opcoes {
        triangulos_maximos_por_objeto: 900,
        ..opcoes(true)
    };
    let leitura = ler_bytes(faceset_direto(1000), &apertado).expect("o arquivo segue");
    assert!(leitura.malhas.is_empty());
    let falha = &leitura.relatorio.falhas_de_elementos[0];
    assert!(falha.motivo.contains("1000 triângulos"), "{}", falha.motivo);
    assert!(
        tem_falha_na_categoria(&leitura.relatorio, "triângulos por objeto"),
        "{:?}",
        leitura.relatorio.falhas
    );

    let no_teto = Opcoes {
        triangulos_maximos_por_objeto: 1000,
        ..opcoes(true)
    };
    let leitura = ler_bytes(faceset_direto(1000), &no_teto).expect("ler");
    assert_eq!(leitura.relatorio.elementos_com_falha, 0);
    assert_eq!(leitura.malhas[0].triangulos(), 1000);
}

/// `true` se alguma falha de elemento tem esta categoria no resumo.
fn tem_falha_na_categoria(relatorio: &leitor_ifc::Relatorio, categoria: &str) -> bool {
    relatorio.falhas.keys().any(|k| k.ends_with(categoria))
}

#[test]
fn bytes_demais_nas_malhas_recusam_o_arquivo() {
    // O teto total é em bytes guardados (posições, normais e índices), não em triângulos. Com 1.000
    // bytes de teto, as malhas de 100.000 triângulos (8,4 MB) passam do teto: o arquivo inteiro falha.
    let total = Opcoes {
        bytes_maximos_malhas: 1000,
        ..opcoes(true)
    };
    let erro = ler_bytes(mapeado(5, 100), &total).unwrap_err();
    assert_eq!(limite_de(&erro), Some(Limite::MemoriaDasMalhas), "{erro:?}");
}

#[test]
fn memoria_estimada_passa_do_aviso_e_fica_no_relatorio() {
    let (bytes, _, _, _) = exportar_exemplo(0);
    let aviso = Opcoes {
        memoria_aviso: 1,
        ..opcoes(true)
    };
    let leitura = ler_bytes(bytes, &aviso).expect("ler");
    assert!(leitura.relatorio.memoria_estimada > 1);
    assert!(
        leitura
            .relatorio
            .avisos
            .iter()
            .any(|a| a.contains("memória estimada"))
    );
}
