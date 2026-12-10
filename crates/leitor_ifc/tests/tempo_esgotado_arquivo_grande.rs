//! Conversão de arquivo grande com tempo esgotado: a vaga única de leitura tem de sair logo depois
//! do `TempoEsgotado`. Antes, a indexação e o cachê do decodificador da ifc-lite seguravam a thread
//! por 0,25 a 1 s depois do prazo (D3 da segunda revisão). Fica num binário próprio, com um único
//! teste, porque a vaga é do processo. `#[ignore]`: o arquivo tem ~40 MB e a conversão inteira leva
//! cerca de 2 s em release. Rodar com:
//!   cargo test --release -p leitor_ifc --test tempo_esgotado_arquivo_grande -- --ignored --nocapture

mod comum;

use std::time::{Duration, Instant};

use comum::opcoes;
use leitor_ifc::{Erro, Opcoes, OpcoesConversao};

/// Arquivo com `n` pavimentos (IFC4, milímetro), ~40 MB com `n` = 400 mil.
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
            "#{}=IFCBUILDINGSTOREY('{:022}',$,'Pavimento {}',$,$,#8,$,$,.ELEMENT.,{}.);\n",
            9 + i,
            i + 1,
            i,
            i % 7
        );
    }
    t += "ENDSEC;\nEND-ISO-10303-21;\n";
    t.into_bytes()
}

#[test]
#[ignore = "arquivo de ~40 MB: rodar em release (ver o cabeçalho deste arquivo)"]
fn tempo_esgotado_no_arquivo_grande_libera_a_vaga_em_200_ms() {
    let leitura =
        leitor_ifc::ler_bytes(texto_com_pavimentos(400_000), &opcoes(false)).expect("ler");
    // Conversão inteira, sem limite, para o limite de teste ficar na metade dela: o teste não
    // depende da velocidade da máquina.
    let inteira = OpcoesConversao {
        leituras_simultaneas_maximas: 1,
        ..OpcoesConversao::default()
    };
    let t0 = Instant::now();
    leitor_ifc::converter(&leitura, &inteira).expect("conversão inteira");
    let metade = t0.elapsed() / 2;

    let curto = OpcoesConversao {
        tempo_maximo: metade,
        leituras_simultaneas_maximas: 1,
        ..OpcoesConversao::default()
    };
    let r = leitor_ifc::converter(&leitura, &curto);
    let devolvida = Instant::now();
    assert!(
        matches!(r, Err(Erro::TempoEsgotado { .. })),
        "com limite de {metade:?}: {:?}",
        r.as_ref().err()
    );
    // A vaga tem de sair em até 200 ms depois da devolução do TempoEsgotado.
    while leitor_ifc::leituras_em_andamento() != 0 && devolvida.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(5));
    }
    let livre_depois = devolvida.elapsed();
    println!("limite {metade:?}: TempoEsgotado; vaga livre {livre_depois:?} depois da devolução");
    assert_eq!(
        leitor_ifc::leituras_em_andamento(),
        0,
        "a thread da conversão segurou a vaga por mais de 5 s"
    );
    assert!(
        livre_depois <= Duration::from_millis(200),
        "a vaga ficou presa {livre_depois:?} depois do TempoEsgotado (limite de {metade:?})"
    );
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
        "leitura seguinte recusada por vaga ocupada"
    );
}
