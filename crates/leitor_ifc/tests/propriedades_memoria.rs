//! Memória das propriedades (B3): a conversão indexa os conjuntos por referência e lê só o que
//! usa, então o pico cresce com objetos e propriedades somados, não com o produto dos dois (antes
//! cada objeto recebia uma cópia do conjunto inteiro). Fica num binário com um único teste: o pico
//! (VmHWM) é do processo.
//!
//! Só Linux: a medida vem de `/proc/self/status`, que Windows e macOS não têm. Fora do Linux o
//! binário fica vazio (o `cfg` do crate tira também o `mod comum`, sem aviso de código morto).

#![cfg(target_os = "linux")]

mod comum;

use comum::opcoes;
use leitor_ifc::OpcoesConversao;

/// Zera o pico de RSS (Linux): a próxima leitura de `VmHWM` mede só o que vier depois.
fn zerar_pico() {
    let _ = std::fs::write("/proc/self/clear_refs", "5");
}

fn pico_mb() -> Option<f64> {
    let texto = std::fs::read_to_string("/proc/self/status").ok()?;
    let linha = texto.lines().find(|l| l.starts_with("VmHWM:"))?;
    let kb: f64 = linha.split_whitespace().nth(1)?.parse().ok()?;
    Some(kb / 1024.0)
}

fn guid(n: usize) -> String {
    format!("{n:022}")
}

/// Arquivo com `objetos` paredes ligadas por um único IfcRelDefinesByProperties a um conjunto de
/// `props` propriedades: o caso que a cópia por objeto multiplicava.
fn arquivo(objetos: usize, props: usize) -> Vec<u8> {
    let mut l: Vec<String> = vec![
        "IFCPROJECT('0000000000000000000001',$,'p',$,$,$,$,(#3),#2)".into(), // #1
        "IFCUNITASSIGNMENT((#4))".into(),                                    // #2
        "IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-5,#5,$)".into(),  // #3
        "IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.)".into(),                  // #4
        "IFCAXIS2PLACEMENT3D(#6,$,$)".into(),                                // #5
        "IFCCARTESIANPOINT((0.,0.,0.))".into(),                              // #6
    ];
    let mut prop_ids = Vec::with_capacity(props);
    for i in 0..props {
        l.push(format!("IFCPROPERTYSINGLEVALUE('P{i}',$,IFCLABEL('x'),$)"));
        prop_ids.push(l.len());
    }
    let lista = |ids: &[usize]| {
        ids.iter()
            .map(|i| format!("#{i}"))
            .collect::<Vec<_>>()
            .join(",")
    };
    l.push(format!(
        "IFCPROPERTYSET('{}',$,'Pset_X',$,({}))",
        guid(1),
        lista(&prop_ids)
    ));
    let pset = l.len();
    let mut objs = Vec::with_capacity(objetos);
    for i in 0..objetos {
        l.push(format!(
            "IFCWALL('{}',$,'E',$,$,$,$,$,.STANDARD.)",
            guid(i + 2)
        ));
        objs.push(l.len());
    }
    l.push(format!(
        "IFCRELDEFINESBYPROPERTIES('{}',$,$,$,({}),#{pset})",
        guid(objetos + 2),
        lista(&objs)
    ));
    let mut t = String::from(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('ViewDefinition [CoordinationView]'),'2;1');\n\
FILE_NAME('p.ifc','2026-01-01T00:00:00',(''),(''),'','Teste','');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n",
    );
    for (i, linha) in l.iter().enumerate() {
        t += &format!("#{}={linha};\n", i + 1);
    }
    t += "ENDSEC;\nEND-ISO-10303-21;\n";
    t.into_bytes()
}

#[test]
fn propriedades_compartilhadas_nao_multiplicam_a_memoria() {
    let oc = OpcoesConversao {
        leituras_simultaneas_maximas: usize::MAX,
        ..OpcoesConversao::default()
    };
    let mut picos = Vec::new();
    for (objetos, props) in [(500usize, 500usize), (2000, 2000)] {
        let leitura = leitor_ifc::ler_bytes(arquivo(objetos, props), &opcoes(false)).expect("ler");
        zerar_pico();
        let antes = pico_mb().expect("VmHWM");
        let c = leitor_ifc::converter(&leitura, &oc).expect("converter");
        let depois = pico_mb().expect("VmHWM");
        assert_eq!(
            c.relatorio.contagens.get("IFCWALL").map(|k| k.lidos),
            Some(objetos),
            "todas as paredes lidas"
        );
        let crescimento = depois - antes;
        println!("{objetos} objetos x {props} propriedades: pico cresceu {crescimento:.1} MB");
        picos.push(crescimento);
    }
    // 16 vezes mais pares objeto x propriedade: o pico não pode acompanhar esse produto.
    assert!(
        picos[1] < 50.0,
        "pico de {:.1} MB com 2000 objetos x 2000 propriedades",
        picos[1]
    );
}
