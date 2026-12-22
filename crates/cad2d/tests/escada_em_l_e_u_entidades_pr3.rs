//! Escada em L e em U, entidade a entidade, na planta e no corte (PR 3, item 7 da revisão): a
//! contagem e as coordenadas de cada entidade da camada da escada. Cobre o que os testes por
//! medida não pegam: a ordem e a forma de cada contorno, de cada degrau e do patamar.

use cad2d::vistas::{Escopo, Olhar, ParametrosVista, gerar_corte, gerar_planta};
use modelo::{
    CaminhoDaEscada, Escada, Fase, Forma2D, Id, Nivel, PontoPlanta, Projeto, TipoDeEscada,
};

fn p(x: f64, y: f64) -> PontoPlanta {
    PontoPlanta::novo(x, y)
}

/// Os valores esperados, como texto, para comparar com `entidades`.
fn esperado(lista: &[&str]) -> Vec<String> {
    lista.iter().map(|s| s.to_string()).collect()
}

/// Uma escada de 18 espelhos (cota 2880) de 1000 de largura, no caminho dado. Devolve o nível térreo.
fn projeto(caminho: CaminhoDaEscada) -> (Projeto, Id<Nivel>) {
    let mut projeto = Projeto::novo("Escada entidades");
    let (terreo, _) = projeto
        .transacao("Montar", |tx| {
            let terreo = tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 2800.0,
                ordem: 0,
                etiquetas: vec![],
            });
            let superior = tx.inserir(Nivel {
                nome: "Superior".into(),
                elevacao: 2880.0,
                pe_direito: 2600.0,
                ordem: 1,
                etiquetas: vec![],
            });
            tx.inserir(Escada {
                nivel_saida: terreo,
                nivel_chegada: superior,
                caminho,
                largura: 1000.0,
                degraus: 18,
                tipo: TipoDeEscada::Escada,
                fase: Fase::Existente,
                etiquetas: vec![],
            });
            Ok(terreo)
        })
        .expect("montar");
    (projeto, terreo)
}

/// Uma linha por entidade da camada da escada, com as coordenadas arredondadas a 0,01 mm.
fn entidades(doc: &modelo::Documento2D) -> Vec<String> {
    let f = |v: f64| format!("{:.2}", v + 0.0);
    let ponto = |x: f64, y: f64| format!("({},{})", f(x), f(y));
    doc.modelo
        .iter()
        .filter(|e| e.comuns.camada == "AX-ESCADA")
        .map(|e| match &e.forma {
            Forma2D::Linha(l) => format!(
                "L {} {}",
                ponto(l.inicio.x, l.inicio.y),
                ponto(l.fim.x, l.fim.y)
            ),
            Forma2D::Polilinha(pl) => {
                let vs: Vec<String> = pl.vertices.iter().map(|v| ponto(v.x, v.y)).collect();
                format!("P{} {}", if pl.fechada { "F" } else { "A" }, vs.join(" "))
            }
            _ => "outra".to_owned(),
        })
        .collect()
}

const ESPERADO_PLANTA_L: &[&str] = &[
    "PA (2500.00,-500.00) (0.00,-500.00) (0.00,500.00) (2500.00,500.00)",
    "PA (2500.00,500.00) (2500.00,3000.00) (3500.00,3000.00) (3500.00,500.00)",
    "PF (2500.00,-500.00) (3500.00,-500.00) (3500.00,500.00) (2500.00,500.00)",
    "L (312.50,-500.00) (312.50,500.00)",
    "L (625.00,-500.00) (625.00,500.00)",
    "L (937.50,-500.00) (937.50,500.00)",
    "L (1250.00,-500.00) (1250.00,500.00)",
    "L (1562.50,-500.00) (1562.50,500.00)",
    "L (1875.00,-500.00) (1875.00,500.00)",
    "L (2187.50,-500.00) (2187.50,500.00)",
    "L (3500.00,812.50) (2500.00,812.50)",
    "L (3500.00,1125.00) (2500.00,1125.00)",
    "L (3500.00,1437.50) (2500.00,1437.50)",
    "L (3500.00,1750.00) (2500.00,1750.00)",
    "L (3500.00,2062.50) (2500.00,2062.50)",
    "L (3500.00,2375.00) (2500.00,2375.00)",
    "L (3500.00,2687.50) (2500.00,2687.50)",
    "L (3500.00,3000.00) (2500.00,3000.00)",
    "L (3000.00,3000.00) (2930.00,2860.00)",
    "L (3000.00,3000.00) (3070.00,2860.00)",
];

const ESPERADO_PLANTA_U: &[&str] = &[
    "PA (500.00,2500.00) (500.00,0.00) (-500.00,0.00) (-500.00,2500.00)",
    "PA (1500.00,2500.00) (1500.00,0.00) (500.00,0.00) (500.00,2500.00)",
    "PF (-500.00,2500.00) (1500.00,2500.00) (1500.00,3500.00) (-500.00,3500.00)",
    "L (500.00,312.50) (-500.00,312.50)",
    "L (500.00,625.00) (-500.00,625.00)",
    "L (500.00,937.50) (-500.00,937.50)",
    "L (500.00,1250.00) (-500.00,1250.00)",
    "L (500.00,1562.50) (-500.00,1562.50)",
    "L (500.00,1875.00) (-500.00,1875.00)",
    "L (500.00,2187.50) (-500.00,2187.50)",
    "L (500.00,2187.50) (1500.00,2187.50)",
    "L (500.00,1875.00) (1500.00,1875.00)",
    "L (500.00,1562.50) (1500.00,1562.50)",
    "L (500.00,1250.00) (1500.00,1250.00)",
    "L (500.00,937.50) (1500.00,937.50)",
    "L (500.00,625.00) (1500.00,625.00)",
    "L (500.00,312.50) (1500.00,312.50)",
    "L (500.00,0.00) (1500.00,0.00)",
    "L (1000.00,0.00) (1070.00,140.00)",
    "L (1000.00,0.00) (930.00,140.00)",
];

const ESPERADO_CORTE_L: &[&str] = &[
    "PA (5000.00,0.00) (5000.00,160.00) (5312.50,160.00) (5312.50,320.00) (5625.00,320.00) (5625.00,480.00) (5937.50,480.00) (5937.50,640.00) (6250.00,640.00) (6250.00,800.00) (6562.50,800.00) (6562.50,960.00) (6875.00,960.00) (6875.00,1120.00) (7187.50,1120.00) (7187.50,1280.00) (7500.00,1280.00) (7500.00,1440.00)",
    "PF (7500.00,1440.00) (8500.00,1440.00) (8500.00,2880.00) (7500.00,2880.00)",
    "L (7500.00,1600.00) (8500.00,1600.00)",
    "L (7500.00,1760.00) (8500.00,1760.00)",
    "L (7500.00,1920.00) (8500.00,1920.00)",
    "L (7500.00,2080.00) (8500.00,2080.00)",
    "L (7500.00,2240.00) (8500.00,2240.00)",
    "L (7500.00,2400.00) (8500.00,2400.00)",
    "L (7500.00,2560.00) (8500.00,2560.00)",
    "L (7500.00,2720.00) (8500.00,2720.00)",
    "L (7500.00,2880.00) (8500.00,2880.00)",
    "PF (7500.00,1290.00) (8500.00,1290.00) (8500.00,1440.00) (7500.00,1440.00)",
];

const ESPERADO_CORTE_U: &[&str] = &[
    "PF (4500.00,0.00) (5500.00,0.00) (5500.00,1440.00) (4500.00,1440.00)",
    "L (4500.00,160.00) (5500.00,160.00)",
    "L (4500.00,320.00) (5500.00,320.00)",
    "L (4500.00,480.00) (5500.00,480.00)",
    "L (4500.00,640.00) (5500.00,640.00)",
    "L (4500.00,800.00) (5500.00,800.00)",
    "L (4500.00,960.00) (5500.00,960.00)",
    "L (4500.00,1120.00) (5500.00,1120.00)",
    "L (4500.00,1280.00) (5500.00,1280.00)",
    "L (4500.00,1440.00) (5500.00,1440.00)",
    "PF (5500.00,1440.00) (6500.00,1440.00) (6500.00,2880.00) (5500.00,2880.00)",
    "L (5500.00,1600.00) (6500.00,1600.00)",
    "L (5500.00,1760.00) (6500.00,1760.00)",
    "L (5500.00,1920.00) (6500.00,1920.00)",
    "L (5500.00,2080.00) (6500.00,2080.00)",
    "L (5500.00,2240.00) (6500.00,2240.00)",
    "L (5500.00,2400.00) (6500.00,2400.00)",
    "L (5500.00,2560.00) (6500.00,2560.00)",
    "L (5500.00,2720.00) (6500.00,2720.00)",
    "L (5500.00,2880.00) (6500.00,2880.00)",
    "PF (4500.00,1290.00) (6500.00,1290.00) (6500.00,1440.00) (4500.00,1440.00)",
];

/// As entidades da escada em L (18 espelhos, patamar de 1000), na planta, na ordem em que saem: o contorno
/// aberto de cada lance (sem a aresta do patamar), o patamar, os degraus de cada lance e a seta. Conferido
/// à mão: o lance 1 tem 8 pisos de 312,5 (o último é a aresta do patamar, por isso 7 degraus), o lance 2
/// tem 8 pisos, e a seta desce do fim (3000, 3000) com 140 de tamanho e meia largura de 70.
#[test]
fn escada_em_l_na_planta_e_entidade_a_entidade() {
    let (projeto, terreo) = projeto(CaminhoDaEscada::EmL {
        inicio: p(0.0, 0.0),
        canto: p(3000.0, 0.0),
        fim: p(3000.0, 3000.0),
        patamar: 1000.0,
    });
    let planta = gerar_planta(
        &projeto,
        Escopo::Nivel(Some(terreo)),
        &ParametrosVista::default(),
    );
    assert_eq!(entidades(&planta.documento), esperado(ESPERADO_PLANTA_L));
}

/// As entidades da escada em U (começo e fim alinhados), na planta. Os lances sobem e descem em x = 0 e
/// x = 1000; o patamar é o retângulo de -500 a 1500 em y de 2500 a 3500.
#[test]
fn escada_em_u_na_planta_e_entidade_a_entidade() {
    let (projeto, terreo) = projeto(CaminhoDaEscada::EmU {
        inicio: p(0.0, 0.0),
        canto1: p(0.0, 3000.0),
        canto2: p(1000.0, 3000.0),
        fim: p(1000.0, 0.0),
        patamar: 1000.0,
    });
    let planta = gerar_planta(
        &projeto,
        Escopo::Nivel(Some(terreo)),
        &ParametrosVista::default(),
    );
    assert_eq!(entidades(&planta.documento), esperado(ESPERADO_PLANTA_U));
}

/// O corte de frente (de x = -5000 a 5000, pelo meio das escadas): no L, o lance 1 corre ao longo do corte
/// (perfil em degraus, com o último espelho em 1440), o lance 2 sai de frente (retângulo de 1000 centrado
/// em x = 8000) e o patamar é o retângulo de 150 em z de 1290 a 1440.
#[test]
fn escada_em_l_no_corte_e_entidade_a_entidade() {
    let (projeto, _) = projeto(CaminhoDaEscada::EmL {
        inicio: p(0.0, 0.0),
        canto: p(3000.0, 0.0),
        fim: p(3000.0, 3000.0),
        patamar: 1000.0,
    });
    let corte = gerar_corte(
        &projeto,
        Escopo::Predio,
        p(-5000.0, 0.0),
        p(5000.0, 0.0),
        Olhar::ParaEsquerda,
        &ParametrosVista::default(),
    );
    assert_eq!(entidades(&corte.documento), esperado(ESPERADO_CORTE_L));
}

/// O corte de frente no U: os dois lances saem de frente (centrados em x = 5000 e x = 6000, com 1000 de
/// largura), e o patamar é o retângulo de 150 em z de 1290 a 1440.
#[test]
fn escada_em_u_no_corte_e_entidade_a_entidade() {
    let (projeto, _) = projeto(CaminhoDaEscada::EmU {
        inicio: p(0.0, 0.0),
        canto1: p(0.0, 3000.0),
        canto2: p(1000.0, 3000.0),
        fim: p(1000.0, 0.0),
        patamar: 1000.0,
    });
    let corte = gerar_corte(
        &projeto,
        Escopo::Predio,
        p(-5000.0, 0.0),
        p(5000.0, 0.0),
        Olhar::ParaEsquerda,
        &ParametrosVista::default(),
    );
    assert_eq!(entidades(&corte.documento), esperado(ESPERADO_CORTE_U));
}
