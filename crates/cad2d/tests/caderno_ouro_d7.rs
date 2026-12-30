//! Teste de ouro do caderno D7 sobre a casa-teste do briefing (`tests/comum/casa_d7.rs`).
//!
//! O ouro grava a saída do caderno (pranchas, folhas, escalas, cotas e pendências). Mudança
//! deliberada de regra atualiza o ouro no mesmo commit, com o motivo no commit.

#[path = "comum/casa_d7.rs"]
mod casa_d7;

use cad2d::caderno::{OpcoesDoCaderno, TipoDePendencia, aplicar, gerar, pendencias};
use cad2d::prancha::gerar_documentos_da_vista;
use cad2d::vistas::LimitesDaVista;
use modelo::{Forma2D, FormatoDaPrancha, Projeto, TipoDaVista};

/// A casa-teste tem o que o briefing D7 pede: 2 níveis, 6 cômodos, 8 aberturas, escada, laje,
/// cobertura de 4 águas (uma sem caimento), 12 pontos (3 sem altura) e o terreno.
#[test]
fn casa_teste_tem_o_que_o_briefing_pede() {
    let casa = casa_d7::montar_casa_d7();
    let p: &Projeto = &casa.projeto;
    assert_eq!(p.niveis().iter().count(), 2, "2 níveis");
    assert_eq!(p.comodos().iter().count(), 6, "6 cômodos");
    assert_eq!(p.aberturas().iter().count(), 8, "8 aberturas");
    assert_eq!(p.escadas().iter().count(), 1, "1 escada");
    assert_eq!(p.lajes().iter().count(), 2, "lajes");
    let coberturas: Vec<_> = p.coberturas().iter().collect();
    assert_eq!(coberturas.len(), 1, "1 cobertura");
    assert_eq!(coberturas[0].1.aguas.len(), 4, "cobertura de 4 águas");
    assert_eq!(
        coberturas[0]
            .1
            .aguas
            .iter()
            .filter(|a| a.caimento.is_none())
            .count(),
        1,
        "uma água sem caimento"
    );
    assert_eq!(p.pontos().iter().count(), 12, "12 pontos");
    assert_eq!(
        p.pontos()
            .iter()
            .filter(|(_, pt)| pt.altura.is_none())
            .count(),
        3,
        "3 pontos sem altura"
    );
    assert!(
        p.desenhos().iter().any(|(_, d)| d.nome == "Terreno"),
        "terreno (AX-REF-TERRENO)"
    );
}

/// Ouro da saída do caderno na casa-teste, regra "escala primeiro" (revisão do PR 142, decisão
/// provisória). Valores lidos da própria geração e conferidos contra a regra: cada vista leva a maior
/// escala da faixa do tipo dela que cabe em A0 (S4 da 2ª revisão do PR 142: planta, corte, fachada,
/// cobertura e forro de 1:50 a 1:100; situação de 1:100 a 1:500). Plantas, cortes, fachadas, cobertura
/// e forro na escala comum, 1:50 (a maior da faixa que cabe); a situação em 1:100. Uma vista principal
/// por prancha, mais os quadros. A folha é a menor que comporta tudo nessas escalas: A3 (antes, a
/// situação em 1:20 obrigava A0 e 1:20 para todas). As cotas por vista não mudam com a escala (as
/// linhas de cota são fixas em mm de papel). Pendências: 1 caimento + 3 alturas de ponto + piso e forro
/// do Banheiro Superior (sem módulo de piso, R1). Antes desta regra: A3, 1:50 e situação 1:75 (a regra
/// antiga continua em `RegraDeEscala::MenorFolhaPrimeiro`).
///
/// T1 da 3ª revisão do PR 142: o BB de cada nível passa a ser horizontal, pelo meio do lance da escada
/// (a casa não tem janela numa parede paralela à escada). Corta as três paredes de divisa do nível
/// (espessura de cada uma), o comprimento total e a altura: 5 cotas (antes, 2, pelo corte vertical que
/// passava pela janela sul).
#[test]
fn ouro_pranchas_escalas_cotas_e_pendencias_da_casa() {
    let mut casa = casa_d7::montar_casa_d7_completa();
    let plano = gerar(&casa.projeto, &OpcoesDoCaderno::default());

    let nomes_pranchas: Vec<(&str, u32, FormatoDaPrancha)> = plano
        .pranchas
        .iter()
        .map(|pp| (pp.nome.as_str(), pp.numero, pp.formato))
        .collect();
    // R1 (revisão do PR 144): o carimbo de arquitetura tem 90 mm; as plantas de 1:50 saem em A2.
    let a2 = FormatoDaPrancha::Normalizado {
        serie: modelo::SerieDePapel::A2,
        orientacao: modelo::Orientacao::Paisagem,
    };
    // Ordem da regra do D7 (lista de pranchas): situação, plantas, layout, demolir e construir,
    // cobertura, cortes, fachadas, piso, forro, pontos, elevações dos molhados e quadros.
    assert_eq!(
        nomes_pranchas,
        vec![
            ("Planta de Situação", 1, a2),
            ("Planta - Térreo", 2, a2),
            ("Planta - Superior", 3, a2),
            ("Layout - Térreo", 4, a2),
            ("Layout - Superior", 5, a2),
            ("Demolir e construir - Térreo", 6, a2),
            ("Planta de Cobertura", 7, a2),
            ("Corte AA", 8, a2),
            ("Corte BB", 9, a2),
            ("Fachada Norte", 10, a2),
            ("Fachada Sul", 11, a2),
            ("Fachada Leste", 12, a2),
            ("Fachada Oeste", 13, a2),
            ("Planta de piso - Térreo", 14, a2),
            ("Planta de piso - Superior", 15, a2),
            ("Forro - Térreo", 16, a2),
            ("Forro - Superior", 17, a2),
            ("Luz - Térreo", 18, a2),
            ("Força - Térreo", 19, a2),
            ("Hidráulica - Térreo", 20, a2),
            ("Força - Superior", 21, a2),
            ("Elevações dos molhados 1/2", 22, a2),
            ("Elevações dos molhados 2/2", 23, a2),
            ("Quadros", 24, a2),
        ]
    );

    let res = aplicar(&mut casa.projeto, &plano).expect("aplicar caderno");
    let mut vistas: Vec<(String, u32, usize)> = Vec::new();
    for id in &res.vistas_criadas {
        let def = casa.projeto.obter(*id).expect("vista criada").clone();
        let doc = gerar_documentos_da_vista(&casa.projeto, *id, LimitesDaVista::default()).gerada;
        let cotas = doc
            .modelo
            .iter()
            .filter(|e| matches!(e.forma, Forma2D::Cota(_)))
            .count();
        vistas.push((def.nome.clone(), def.escala.denominador(), cotas));
    }
    // Situação (D7 item 8): 4 lados do terreno, 4 recuos (cada divisa, da face externa à divisa,
    // perpendicular) e 2 medidas do prédio (largura e profundidade): antes eram só os 4 recuos.
    let esperado: Vec<(&str, u32, usize)> = vec![
        ("Planta de Situação", 100, 10),
        ("Planta - Térreo", 50, 34),
        ("Planta - Superior", 50, 30),
        ("Layout - Térreo", 50, 38),
        ("Layout - Superior", 50, 32),
        ("Demolir e construir - Térreo", 50, 34),
        ("Planta de Cobertura", 50, 2),
        // A2b: cada andar é uma cadeia. Corte AA (dois andares iguais, uma cadeia): 2 larguras + 1 vão
        // + 1 total + 5 de altura = 9 (antes, 2 + 1 de comprimento do plano + 5 = 8). Corte BB: a cadeia
        // de cima tem 3 paredes (0, 4000, 8000): 3 + 2 vãos = 5; a do térreo, 3 (0, 4500, 8000): 5; 1
        // total; 5 de altura = 16 (antes, 4 larguras + plano + 5 = 10).
        ("Corte AA", 50, 9),
        ("Corte BB", 50, 16),
        ("Fachada Norte", 50, 2),
        ("Fachada Sul", 50, 2),
        ("Fachada Leste", 50, 2),
        ("Fachada Oeste", 50, 2),
        // A planta de piso sai sem móveis, como a planta baixa do caderno (P4 da revisão do PR 143).
        ("Planta de piso - Térreo", 50, 34),
        ("Planta de piso - Superior", 50, 30),
        ("Forro - Térreo", 50, 0),
        ("Forro - Superior", 50, 0),
        // E3: as folhas de instalação do Térreo (luz, força e hidráulica) e a de força do Superior
        // (a TUE e os dados, com a opção desligada). Cotas da planta do nível, como a de pontos.
        ("Luz - Térreo", 50, 34),
        ("Força - Térreo", 50, 34),
        ("Hidráulica - Térreo", 50, 34),
        ("Força - Superior", 50, 30),
        ("Elevação - Banheiro Térreo - parede 1", 50, 7),
        ("Elevação - Banheiro Térreo - parede 2", 50, 7),
        ("Elevação - Banheiro Térreo - parede 3", 50, 2),
        ("Elevação - Banheiro Térreo - parede 4", 50, 8),
        ("Elevação - Cozinha - parede 1", 50, 12),
        ("Elevação - Cozinha - parede 2", 50, 7),
        ("Elevação - Cozinha - parede 3", 50, 7),
        ("Elevação - Cozinha - parede 4", 50, 2),
        ("Elevação - Banheiro Superior - parede 1", 50, 7),
        ("Elevação - Banheiro Superior - parede 2", 50, 2),
        ("Elevação - Banheiro Superior - parede 3", 50, 2),
        ("Elevação - Banheiro Superior - parede 4", 50, 8),
    ];
    let obtido: Vec<(&str, u32, usize)> = vistas
        .iter()
        .map(|(n, e, c)| (n.as_str(), *e, *c))
        .collect();
    assert_eq!(obtido, esperado, "escalas e cotas por vista");

    // Pendências: 1 caimento + 3 alturas de ponto + piso e forro do Banheiro Superior. Sem
    // pendência de módulo de piso (R1: o modelo não guarda o módulo, e a paginação sai como aviso).
    // Sem pendência de detalhe da esquadria (R1 e P2 da revisão do PR 143: a folha fica em branco).
    let pends = pendencias(&casa.projeto);
    assert!(pends.iter().all(|p| p.tipo == TipoDePendencia::CampoVazio));
    let mut campos: Vec<&str> = pends.iter().map(|p| p.campo.as_str()).collect();
    campos.sort_unstable();
    assert_eq!(
        campos,
        vec![
            "aguas[3].caimento",
            "altura",
            "altura",
            "altura",
            "forro",
            "piso"
        ]
    );

    // Tipos de vista do plano (conferência do que o caderno monta).
    let tipos: Vec<&str> = plano
        .vistas
        .iter()
        .map(|v| match v.definicao.tipo {
            TipoDaVista::Planta { .. } | TipoDaVista::PlantaDoCaderno { .. } => "planta",
            TipoDaVista::Corte { .. } => "corte",
            TipoDaVista::Fachada { .. } => "fachada",
            TipoDaVista::Cobertura => "cobertura",
            TipoDaVista::Situacao => "situacao",
            TipoDaVista::PlantaDeForro { .. } => "forro",
            TipoDaVista::Elevacao { .. } => "elevacao",
            _ => "outro",
        })
        .collect();
    // (A planta de piso, o layout, a de demolir e construir e a de pontos são plantas: mesmo tipo,
    // outra etiqueta ou outro conteúdo.)
    assert_eq!(
        tipos,
        vec![
            "situacao",
            "planta",
            "planta",
            "planta",
            "planta",
            "planta",
            "cobertura",
            "corte",
            "corte",
            "fachada",
            "fachada",
            "fachada",
            "fachada",
            "planta",
            "planta",
            "forro",
            "forro",
            "planta",
            "planta",
            "planta",
            "planta",
            "elevacao",
            "elevacao",
            "elevacao",
            "elevacao",
            "elevacao",
            "elevacao",
            "elevacao",
            "elevacao",
            "elevacao",
            "elevacao",
            "elevacao",
            "elevacao",
        ]
    );
}

/// A casa-teste completa (D7, item 10) tem o que o ouro confere: móveis nos dois níveis, uma parede a
/// demolir e o terreno com a divisa norte inclinada (o vértice do canto noroeste sai da reta).
#[test]
fn casa_completa_tem_moveis_demolir_e_divisa_inclinada() {
    let casa = casa_d7::montar_casa_d7_completa();
    let p: &Projeto = &casa.projeto;
    assert_eq!(
        p.moveis().iter().count(),
        3,
        "3 móveis (2 no Térreo, 1 no Superior)"
    );
    assert_eq!(
        p.paredes()
            .iter()
            .filter(|(_, w)| w.fase == modelo::Fase::Demolir)
            .count(),
        1,
        "uma parede a demolir"
    );
    let terreno = p
        .desenhos()
        .iter()
        .find(|(_, d)| d.nome == "Terreno")
        .expect("terreno");
    let Forma2D::Polilinha(pl) = &terreno.1.documento.modelo[0].forma else {
        panic!("o terreno é uma polilinha");
    };
    let canto_nw = pl
        .vertices
        .iter()
        .find(|v| v.x == -3000.0 && v.y > 0.0)
        .expect("canto noroeste");
    assert_eq!(canto_nw.y, 7500.0, "divisa norte inclinada");
    // Os 12 pontos e as 8 aberturas são os da base.
    assert_eq!(p.pontos().iter().count(), 12);
    assert_eq!(p.aberturas().iter().count(), 8);
}
