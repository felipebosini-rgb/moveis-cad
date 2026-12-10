//! Conversão com tempo esgotado: o chamador recebe `TempoEsgotado` e a thread que ficou para trás
//! não segura a vaga única de leitura por muito tempo. Fica num binário com um único teste porque
//! a vaga é do processo.

mod comum;

use std::time::Duration;

use comum::opcoes;
use leitor_ifc::{Erro, Opcoes, OpcoesConversao};

/// Arquivo com `n` pavimentos de mesma elevação: a conversão (com ler_niveis) fica longa.
fn texto_com_pavimentos(n: usize) -> Vec<u8> {
    let mut t = String::from(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('ViewDefinition [CoordinationView]'),'2;1');\n\
FILE_NAME('s.ifc','2026-01-01T00:00:00',(''),(''),'','Teste','');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n",
    );
    t += "#1=IFCPROJECT('0000000000000000000001',$,'p',$,$,$,$,(#3),#2);\n";
    t += "#2=IFCUNITASSIGNMENT((#4));\n";
    t += "#3=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-5,#5,$);\n";
    t += "#4=IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.);\n";
    t += "#5=IFCAXIS2PLACEMENT3D(#6,$,$);\n";
    t += "#6=IFCCARTESIANPOINT((0.,0.,0.));\n";
    t += "#7=IFCAXIS2PLACEMENT3D(#6,$,$);\n";
    t += "#8=IFCLOCALPLACEMENT($,#7);\n";
    for i in 0..n {
        t += &format!(
            "#{}=IFCBUILDINGSTOREY('{:022}',$,'N',$,$,#8,$,$,.ELEMENT.,0.);\n",
            9 + i,
            i + 1
        );
    }
    t += "ENDSEC;\nEND-ISO-10303-21;\n";
    t.into_bytes()
}

#[test]
fn tempo_esgotado_libera_a_vaga_logo() {
    let leitura = leitor_ifc::ler_bytes(texto_com_pavimentos(60_000), &opcoes(false)).expect("ler");
    let curto = OpcoesConversao {
        tempo_maximo: Duration::from_millis(1),
        leituras_simultaneas_maximas: 1,
        ..OpcoesConversao::default()
    };
    let r = leitor_ifc::converter(&leitura, &curto);
    assert!(
        matches!(r, Err(Erro::TempoEsgotado { .. })),
        "{:?}",
        r.err()
    );
    std::thread::sleep(Duration::from_millis(500));
    let seguinte = leitor_ifc::ler_bytes(
        comum::ifc_minimo(),
        &Opcoes {
            gerar_geometria: false,
            leituras_simultaneas_maximas: 1,
            ..Opcoes::default()
        },
    );
    assert!(
        !matches!(seguinte, Err(Erro::Ocupado)),
        "a thread da conversão ainda segura a vaga 0,5 s depois do TempoEsgotado"
    );
}
