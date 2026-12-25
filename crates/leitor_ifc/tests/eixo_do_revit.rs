//! `OpcoesDoRevit::eixo_pela_espessura`: a parede que o arquivo grava com a espessura no X sai com o
//! comprimento e a espessura certos, e tudo o que depende do eixo acompanha.
//!
//! O oráculo é a **mesma parede escrita de outro jeito**: com o placement um quarto de volta adiante
//! (`ParedeTeste::com_um_quarto_de_volta`), o comprimento cai no X, e a conversão de sempre, com a
//! opção desligada, já a lê certo. As duas têm de dar o mesmo resultado.

mod comum;

use comum::eixo::{Folha, ParedeTeste, Uso, VaoTeste, guid_da_parede, ifc_de_paredes};
use comum::{aplicar_e_validar, aplicar_em_memoria, exportar_exemplo, opcoes};
use leitor_ifc::{Conversao, MotivoReferencia, OpcoesConversao, OpcoesDoRevit, converter_bytes};
use modelo::{Abertura, LadoPorta, LadoReferencia, Parede, Projeto, SentidoAbertura, TipoAbertura};

fn converter_com(ifc: Vec<u8>, revit: OpcoesDoRevit) -> Conversao {
    let oc = OpcoesConversao {
        leituras_simultaneas_maximas: usize::MAX,
        revit,
        ..OpcoesConversao::default()
    };
    let c = converter_bytes(ifc, &opcoes(false), &oc).expect("converter");
    aplicar_e_validar("parede sintética", &c).expect("aplicar e validar");
    c
}

/// Só a opção deste arquivo de testes: as outras regras do Revit têm os testes delas.
fn so_o_eixo() -> OpcoesDoRevit {
    OpcoesDoRevit {
        eixo_pela_espessura: true,
    }
}

fn ligada(p: &ParedeTeste) -> Conversao {
    converter_com(ifc_de_paredes(std::slice::from_ref(p)), so_o_eixo())
}

fn desligada(p: &ParedeTeste) -> Conversao {
    converter_com(
        ifc_de_paredes(std::slice::from_ref(p)),
        OpcoesDoRevit::default(),
    )
}

/// A única parede nativa da conversão.
fn unica(c: &Conversao) -> &Parede {
    assert_eq!(c.paredes.len(), 1, "{:?}", c.avisos);
    &c.paredes[0].1
}

fn comprimento(p: &Parede) -> f64 {
    (p.fim.x - p.inicio.x).hypot(p.fim.y - p.inicio.y)
}

fn perto(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-5
}

fn avisos(c: &Conversao, codigo: &str) -> usize {
    c.avisos.iter().filter(|a| a.codigo == codigo).count()
}

/// Os quatro cantos da parede do modelo, no mundo.
fn cantos(p: &Parede) -> Vec<[f64; 2]> {
    let l = comprimento(p);
    let u = [(p.fim.x - p.inicio.x) / l, (p.fim.y - p.inicio.y) / l];
    let e = p.espessura;
    let (lo, hi) = match p.lado_referencia {
        LadoReferencia::Centro => (-e / 2.0, e / 2.0),
        LadoReferencia::Esquerdo => (-e, 0.0),
        LadoReferencia::Direito => (0.0, e),
    };
    [(0.0, lo), (l, lo), (l, hi), (0.0, hi)]
        .iter()
        .map(|(s, n)| {
            [
                p.inicio.x + s * u[0] - n * u[1],
                p.inicio.y + s * u[1] + n * u[0],
            ]
        })
        .collect()
}

/// Se a parede lida ocupa o mesmo retângulo que o arquivo desenha.
fn mesmo_retangulo(lida: &Parede, do_arquivo: &ParedeTeste) -> bool {
    let (a, b) = (cantos(lida), do_arquivo.cantos_no_mundo());
    a.len() == b.len()
        && a.iter()
            .all(|p| b.iter().any(|q| perto(p[0], q[0]) && perto(p[1], q[1])))
}

/// Compara as paredes e as aberturas de duas conversões, campo a campo.
fn mesma_conversao(a: &Conversao, b: &Conversao, caso: &str) {
    assert_eq!(a.paredes.len(), b.paredes.len(), "{caso}: paredes");
    for ((ia, p), (ib, q)) in a.paredes.iter().zip(&b.paredes) {
        assert_eq!(ia, ib, "{caso}");
        assert!(
            perto(p.inicio.x, q.inicio.x)
                && perto(p.inicio.y, q.inicio.y)
                && perto(p.fim.x, q.fim.x)
                && perto(p.fim.y, q.fim.y)
                && perto(p.espessura, q.espessura)
                && perto(p.altura, q.altura)
                && p.lado_referencia == q.lado_referencia,
            "{caso}:\n{p:?}\n{q:?}"
        );
    }
    assert_eq!(a.aberturas.len(), b.aberturas.len(), "{caso}: aberturas");
    for ((ia, p), (ib, q)) in a.aberturas.iter().zip(&b.aberturas) {
        assert_eq!((ia, p.parede, p.tipo), (ib, q.parede, q.tipo), "{caso}");
        assert!(
            perto(p.posicao, q.posicao)
                && perto(p.largura, q.largura)
                && perto(p.altura, q.altura)
                && perto(p.peitoril, q.peitoril)
                && p.sentido == q.sentido
                && p.detalhe == q.detalhe,
            "{caso}:\n{p:?}\n{q:?}"
        );
    }
    assert_eq!(a.avisos, b.avisos, "{caso}: avisos");
    assert_eq!(a.relatorio.contagens, b.relatorio.contagens, "{caso}");
}

/// A parede do defeito: 160 mm de espessura no X e 2.370 mm de comprimento no Y.
fn trocada() -> ParedeTeste {
    ParedeTeste::caixa(-80.0, 80.0, 0.0, 2370.0).com_uso(Uso::NaParede("AXIS1"))
}

#[test]
fn vem_desligada_e_desligada_o_x_continua_sendo_o_comprimento() {
    assert_eq!(OpcoesConversao::default().revit, OpcoesDoRevit::default());
    assert!(!OpcoesDoRevit::default().eixo_pela_espessura);
    let c = desligada(&trocada());
    let p = unica(&c);
    assert!(
        perto(comprimento(p), 160.0) && perto(p.espessura, 2370.0),
        "{p:?}"
    );
    assert_eq!(avisos(&c, "IR029"), 0);
}

#[test]
fn axis1_poe_a_espessura_no_x_e_o_sentido_no_y_positivo() {
    let c = ligada(&trocada());
    let p = unica(&c);
    assert!(
        perto(comprimento(p), 2370.0) && perto(p.espessura, 160.0),
        "{p:?}"
    );
    // Início em y = 0 e fim em y = 2.370: o Y positivo do placement.
    assert!(perto(p.inicio.x, 0.0) && perto(p.inicio.y, 0.0), "{p:?}");
    assert!(perto(p.fim.x, 0.0) && perto(p.fim.y, 2370.0), "{p:?}");
    assert_eq!(p.lado_referencia, LadoReferencia::Centro);
    assert!(mesmo_retangulo(p, &trocada()));
    assert_eq!(avisos(&c, "IR029"), 0, "o arquivo diz o eixo: sem aviso");
}

#[test]
fn axis2_da_o_mesmo_que_a_opcao_desligada() {
    let p = ParedeTeste::caixa(0.0, 3000.0, 0.0, 150.0)
        .com_uso(Uso::NaParede("AXIS2"))
        .com_vao(porta((1000.0, 75.0), (800.0, 200.0), 0.0));
    mesma_conversao(&ligada(&p), &desligada(&p), "AXIS2");
}

#[test]
fn sem_o_uso_vale_o_lado_maior_com_aviso() {
    // AXIS3 é a direção de laje: numa parede, não diz qual lado é a espessura.
    for uso in [Uso::Nenhum, Uso::SoAsCamadas, Uso::NaParede("AXIS3")] {
        let no_y = ParedeTeste::caixa(-80.0, 80.0, 0.0, 2370.0).com_uso(uso);
        let no_x = ParedeTeste::caixa(0.0, 2370.0, -80.0, 80.0).com_uso(uso);
        for teste in [no_y, no_x] {
            let c = ligada(&teste);
            let p = unica(&c);
            assert!(
                perto(comprimento(p), 2370.0) && perto(p.espessura, 160.0),
                "{uso:?} {p:?}"
            );
            assert!(mesmo_retangulo(p, &teste));
            let a: Vec<_> = c.avisos.iter().filter(|a| a.codigo == "IR029").collect();
            assert_eq!(a.len(), 1, "{uso:?}");
            assert_eq!(a[0].global_id.as_deref(), Some(&*guid_da_parede(0)));
            assert!(a[0].texto.contains("lado maior"), "{}", a[0].texto);
        }
    }
}

/// Um trecho de parede mais curto que grosso existe, e nele o Revit confirma o uso: 100 mm de
/// comprimento por 200 mm de espessura.
#[test]
fn o_uso_vence_o_lado_maior() {
    let curta = ParedeTeste::caixa(-50.0, 50.0, -100.0, 100.0).com_uso(Uso::NaParede("AXIS2"));
    let c = ligada(&curta);
    let p = unica(&c);
    assert!(
        perto(comprimento(p), 100.0) && perto(p.espessura, 200.0),
        "{p:?}"
    );
    assert_eq!(avisos(&c, "IR029"), 0);

    let curta_no_y = ParedeTeste::caixa(-100.0, 100.0, -50.0, 50.0).com_uso(Uso::NaParede("AXIS1"));
    let c = ligada(&curta_no_y);
    let p = unica(&c);
    assert!(
        perto(comprimento(p), 100.0) && perto(p.espessura, 200.0),
        "{p:?}"
    );
    assert!(perto(p.inicio.y, -50.0) && perto(p.fim.y, 50.0), "{p:?}");
    assert!(mesmo_retangulo(p, &curta_no_y));
}

#[test]
fn quadrada_sem_o_uso_fica_no_x_com_aviso() {
    // A segunda tem o Y 0,05 mm maior: dentro da tolerância de 0,1 mm, ainda é quadrada.
    for y1 in [200.0, 200.05] {
        let c = ligada(&ParedeTeste::caixa(0.0, 200.0, 0.0, y1));
        let p = unica(&c);
        assert!(
            perto(p.fim.x - p.inicio.x, 200.0) && perto(p.fim.y, p.inicio.y),
            "{p:?}"
        );
        let a: Vec<_> = c.avisos.iter().filter(|a| a.codigo == "IR029").collect();
        assert_eq!(a.len(), 1);
        assert!(a[0].texto.contains("iguais"), "{}", a[0].texto);
    }
    // Passou da tolerância: vale o lado maior.
    let c = ligada(&ParedeTeste::caixa(0.0, 200.0, 0.0, 200.2));
    assert!(perto(comprimento(unica(&c)), 200.2));
    // Com o uso, vale o uso, sem aviso.
    let c = ligada(&ParedeTeste::caixa(0.0, 200.0, 0.0, 200.0).com_uso(Uso::NaParede("AXIS1")));
    let p = unica(&c);
    assert!(perto(p.fim.y - p.inicio.y, 200.0), "{p:?}");
    assert_eq!(avisos(&c, "IR029"), 0);
}

#[test]
fn uso_no_tipo_da_parede_vale_e_o_da_parede_vence() {
    for uso in [
        Uso::NoTipo("AXIS1"),
        Uso::NoTipoComMaterialNaParede("AXIS1"),
    ] {
        let c = ligada(&trocada().com_uso(uso));
        let p = unica(&c);
        assert!(perto(comprimento(p), 2370.0), "{uso:?} {p:?}");
        assert_eq!(avisos(&c, "IR029"), 0, "{uso:?}");
    }
    // Uma parede curta, para o lado maior não acertar por acaso.
    let curta = ParedeTeste::caixa(-50.0, 50.0, -100.0, 100.0);
    let c = ligada(&curta.clone().com_uso(Uso::NoTipo("AXIS2")));
    assert!(perto(comprimento(unica(&c)), 100.0));
    let c = ligada(&curta.com_uso(Uso::NaParedeENoTipo("AXIS2", "AXIS1")));
    assert!(perto(comprimento(unica(&c)), 100.0));
}

fn porta(centro: (f64, f64), medidas: (f64, f64), graus: f64) -> VaoTeste {
    VaoTeste {
        centro,
        medidas,
        z: 0.0,
        altura: 2100.0,
        folha: Folha::Porta("SINGLE_SWING_LEFT", graus),
    }
}

/// Uma parede trocada de 3.000 mm com porta, janela e vão sem folha.
fn trocada_com_vaos(x0: f64, x1: f64) -> ParedeTeste {
    let meio = (x0 + x1) / 2.0;
    ParedeTeste::caixa(x0, x1, 0.0, 3000.0)
        .com_uso(Uso::NaParede("AXIS1"))
        .com_vao(porta((meio, 700.0), (400.0, 800.0), 90.0))
        .com_vao(VaoTeste {
            centro: (meio, 1900.0),
            medidas: (400.0, 1000.0),
            z: 900.0,
            altura: 1200.0,
            folha: Folha::Janela,
        })
        .com_vao(VaoTeste {
            centro: (meio, 2700.0),
            medidas: (400.0, 300.0),
            z: 100.0,
            altura: 500.0,
            folha: Folha::Nenhuma,
        })
}

#[test]
fn porta_janela_e_vao_acompanham_a_parede_trocada() {
    let teste = trocada_com_vaos(-75.0, 75.0);
    let c = ligada(&teste);
    assert_eq!(unica(&c).espessura.round(), 150.0);
    let de = |t: TipoAbertura| -> &Abertura {
        &c.aberturas
            .iter()
            .find(|a| a.1.tipo == t)
            .unwrap_or_else(|| panic!("{t:?}: {:?}", c.avisos))
            .1
    };
    let medidas = |a: &Abertura| {
        [a.posicao, a.largura, a.peitoril, a.altura].map(|v| (v * 1000.0).round() / 1000.0)
    };
    // Posição medida do início, que é o y = 0 da parede.
    assert_eq!(
        medidas(de(TipoAbertura::Porta)),
        [300.0, 800.0, 0.0, 2100.0]
    );
    assert_eq!(
        medidas(de(TipoAbertura::Janela)),
        [1400.0, 1000.0, 900.0, 1200.0]
    );
    assert_eq!(
        medidas(de(TipoAbertura::Vao)),
        [2550.0, 300.0, 100.0, 500.0]
    );
    // A porta tem o Y local no X negativo da parede, que é a esquerda de quem vai do início ao fim: o
    // lado de referência da parede de eixo no centro. A dobradiça segue a regra de hoje, que tem defeito
    // conhecido quando a porta abre para a referência (docs/leitor-ifc-conversao.md, pendência 4).
    assert_eq!(
        de(TipoAbertura::Porta).sentido,
        Some(SentidoAbertura {
            dobradica: LadoPorta::Esquerda,
            abre_para_referencia: true,
        })
    );
    // Desligada, os vãos atravessam o que se lia como comprimento, e a parede vai para referência.
    let antes = desligada(&teste);
    assert!(antes.paredes.is_empty() && antes.aberturas.is_empty());
}

/// Trocada, girada no plano, com o placement de Z para baixo, com o eixo na face esquerda, na direita,
/// no meio ou fora da parede, e a porta abrindo para um lado e para o outro: em todas, o mesmo que a
/// parede escrita com o comprimento no X.
#[test]
fn trocada_da_o_mesmo_que_a_parede_escrita_com_o_comprimento_no_x() {
    for invertida in [false, true] {
        for graus in [0.0, 30.0, 90.0, 137.5, 200.0, -45.0] {
            for (x0, x1) in [(-75.0, 75.0), (0.0, 150.0), (-150.0, 0.0), (40.0, 190.0)] {
                for giro_da_porta in [90.0, -90.0] {
                    let mut p = trocada_com_vaos(x0, x1).em(1234.5, -987.25, graus);
                    p.invertida = invertida;
                    p.vaos[0] = porta(p.vaos[0].centro, p.vaos[0].medidas, giro_da_porta);
                    p.axis = Some([((x0 + x1) / 2.0, 0.0), ((x0 + x1) / 2.0, 3000.0)]);
                    let caso = format!("invertida {invertida}, {graus}°, {x0}..{x1}");
                    let c = ligada(&p);
                    assert_eq!(c.aberturas.len(), 3, "{caso}: {:?}", c.avisos);
                    assert!(mesmo_retangulo(unica(&c), &p), "{caso}");
                    assert!(perto(comprimento(unica(&c)), 3000.0), "{caso}");
                    mesma_conversao(&c, &desligada(&p.com_um_quarto_de_volta()), &caso);
                }
            }
        }
    }
}

/// Troca um trecho que tem de aparecer uma vez só no arquivo.
fn trocar(ifc: String, de: &str, para: &str) -> String {
    assert_eq!(ifc.matches(de).count(), 1, "{de}");
    ifc.replacen(de, para, 1)
}

/// A mesma parede trocada, escrita com `IfcRectangleProfileDef` e o sólido girado 90° no `Position`:
/// o comprimento está no X do perfil, mas no Y da parede.
#[test]
fn perfil_retangular_com_o_solido_girado_da_o_mesmo() {
    let teste = trocada();
    let ifc = String::from_utf8(ifc_de_paredes(std::slice::from_ref(&teste))).expect("texto");
    let ifc = trocar(
        ifc,
        "#1006=IFCARBITRARYCLOSEDPROFILEDEF(.AREA.,$,#1005);",
        "#900=IFCCARTESIANPOINT((0.,1185.,0.));\n#901=IFCDIRECTION((0.,1.,0.));\n\
#902=IFCAXIS2PLACEMENT3D(#900,#7,#901);\n#1006=IFCRECTANGLEPROFILEDEF(.AREA.,$,$,2370.,160.);",
    );
    let ifc = trocar(
        ifc,
        "IFCEXTRUDEDAREASOLID(#1006,#5,",
        "IFCEXTRUDEDAREASOLID(#1006,#902,",
    );
    let c = converter_com(ifc.into_bytes(), so_o_eixo());
    assert!(mesmo_retangulo(unica(&c), &teste));
    mesma_conversao(&c, &ligada(&teste), "perfil retangular girado");
}

/// O vão desenhado de frente (perfil no plano da parede) e extrudado ao longo da espessura dá o mesmo
/// que o desenhado em planta.
#[test]
fn vao_extrudado_na_espessura_da_parede_trocada_da_o_mesmo() {
    let teste = trocada().com_vao(porta((0.0, 700.0), (400.0, 800.0), 90.0));
    let ifc = String::from_utf8(ifc_de_paredes(std::slice::from_ref(&teste))).expect("texto");
    let ifc = trocar(
        ifc,
        "#1109=IFCARBITRARYCLOSEDPROFILEDEF(.AREA.,$,#1108);",
        "#900=IFCCARTESIANPOINT((-200.,0.,1050.));\n#901=IFCDIRECTION((0.,1.,0.));\n\
#902=IFCDIRECTION((1.,0.,0.));\n#903=IFCAXIS2PLACEMENT3D(#900,#902,#901);\n\
#1109=IFCRECTANGLEPROFILEDEF(.AREA.,$,$,800.,2100.);",
    );
    let ifc = trocar(
        ifc,
        "IFCEXTRUDEDAREASOLID(#1109,#5,#7,2100.000000000)",
        "IFCEXTRUDEDAREASOLID(#1109,#903,#7,400.)",
    );
    let c = converter_com(ifc.into_bytes(), so_o_eixo());
    assert_eq!(c.aberturas.len(), 1, "{:?}", c.avisos);
    mesma_conversao(&c, &ligada(&teste), "vão de frente");
}

#[test]
fn pontas_em_angulo_acompanham_a_troca() {
    // Trapézio e paralelogramo com as faces em x = -100 e x = 100.
    let trapezio = vec![
        (-100.0, 0.0),
        (100.0, 200.0),
        (100.0, 2800.0),
        (-100.0, 3000.0),
    ];
    let paralelogramo = vec![
        (-100.0, 0.0),
        (100.0, 200.0),
        (100.0, 3200.0),
        (-100.0, 3000.0),
    ];
    for (contorno, y0, y1) in [(trapezio, 100.0, 2900.0), (paralelogramo, 100.0, 3100.0)] {
        for uso in [Uso::NaParede("AXIS1"), Uso::Nenhum] {
            for invertida in [false, true] {
                let teste = ParedeTeste {
                    contorno: contorno.clone(),
                    invertida,
                    // De canto a canto da face, como o ArchiCAD grava: confere pela reta.
                    axis: Some([(-100.0, 0.0), (-100.0, 3000.0)]),
                    ..ParedeTeste::caixa(0.0, 0.0, 0.0, 0.0).com_uso(uso)
                };
                let c = ligada(&teste);
                let p = unica(&c);
                assert!(perto(comprimento(p), y1 - y0) && perto(p.espessura, 200.0));
                assert_eq!(p.lado_referencia, LadoReferencia::Centro);
                assert_eq!(avisos(&c, "IR005"), 0);
                if uso != Uso::Nenhum {
                    mesma_conversao(&c, &desligada(&teste.com_um_quarto_de_volta()), "ângulo");
                }
                // Desligada, o contorno não é uma parede ao longo do X.
                assert!(desligada(&teste).paredes.is_empty());
            }
        }
    }
}

#[test]
fn a_conferencia_do_axis_usa_o_eixo_trocado() {
    let com_axis = |a, b| {
        let mut p = trocada();
        p.axis = Some([a, b]);
        avisos(&ligada(&p), "IR005")
    };
    assert_eq!(com_axis((0.0, 0.0), (0.0, 2370.0)), 0);
    assert_eq!(com_axis((0.0, 2370.0), (0.0, 0.0)), 0);
    assert_eq!(com_axis((-80.0, 0.0), (80.0, 0.0)), 1);
}

/// O teto de 10 m é da espessura: a parede de 12 m no Y não é mais recusada por ele, e a de 12 m de
/// espessura declarada continua recusada.
#[test]
fn o_teto_de_espessura_vale_para_a_espessura_certa() {
    let longa = ParedeTeste::caixa(-80.0, 80.0, 0.0, 12000.0);
    let recusada = |c: &Conversao| {
        c.paredes.is_empty()
            && c.pendentes_de_referencia
                .iter()
                .any(|p| p.motivo == MotivoReferencia::MedidaAcimaDoTeto)
    };
    assert!(recusada(&desligada(&longa)));
    let c = ligada(&longa.clone().com_uso(Uso::NaParede("AXIS1")));
    assert!(perto(comprimento(unica(&c)), 12000.0));
    assert!(recusada(&ligada(&longa.com_uso(Uso::NaParede("AXIS2")))));
}

/// Como o IR005, o IR029 é só da parede que fica nativa: a que vai para referência não tem eixo.
#[test]
fn parede_que_vai_para_referencia_nao_leva_o_aviso() {
    let recesso = ParedeTeste::caixa(-80.0, 80.0, 0.0, 2370.0).com_vao(VaoTeste {
        centro: (80.0, 1000.0),
        medidas: (100.0, 800.0),
        z: 0.0,
        altura: 2100.0,
        folha: Folha::Nenhuma,
    });
    let c = ligada(&recesso);
    assert!(c.paredes.is_empty());
    assert_eq!((avisos(&c, "IR018"), avisos(&c, "IR029")), (1, 0));
}

fn importar(c: &Conversao) -> Projeto {
    let mut projeto = Projeto::novo("teste");
    projeto
        .transacao("importar", |tx| aplicar_em_memoria(c, tx))
        .expect("importar");
    projeto
}

fn reimportar(projeto: &mut Projeto, c: &Conversao) {
    projeto
        .transacao("reimportar", |tx| {
            c.aplicar_reimportacao(tx, &mut comum::registrar_em_memoria)
                .map_err(|e| match e {
                    leitor_ifc::ErroAplicacao::Modelo(m) => m,
                    leitor_ifc::ErroAplicacao::Registro(nunca) => match nunca {},
                })
        })
        .expect("reimportar");
    projeto.validar().expect("projeto válido");
}

#[test]
fn trazer_de_novo_nao_muda_nada_e_corrige_a_parede_que_entrou_trocada() {
    let teste = trocada_com_vaos(-75.0, 75.0);
    let c = ligada(&teste);
    let mut projeto = importar(&c);
    assert!(c.comparar(&projeto).nada_a_aplicar());
    reimportar(&mut projeto, &c);
    assert_eq!((projeto.paredes().len(), projeto.aberturas().len()), (1, 3));

    // A parede sem vãos que entrou trocada é corrigida no lugar, com o mesmo Id.
    let (errada, certa) = (desligada(&trocada()), ligada(&trocada()));
    let mut projeto = importar(&errada);
    let comparacao = certa.comparar(&projeto);
    assert_eq!(
        (comparacao.total_entram(), comparacao.total_mudam()),
        (0, 1)
    );
    reimportar(&mut projeto, &certa);
    assert_eq!(projeto.paredes().len(), 1);
    let p = projeto.obter(certa.paredes[0].0).expect("mesmo Id");
    assert!(perto(comprimento(p), 2370.0) && perto(p.espessura, 160.0));
}

/// O que a opção muda num IFC comum, se alguém a ligar: o do Axiordos não diz o eixo e tem todas as
/// paredes mais compridas que grossas, então os objetos saem iguais e cada parede ganha um IR029.
#[test]
fn ligada_num_ifc_do_axiordos_so_acrescenta_o_aviso() {
    let (ifc, _, _, _) = exportar_exemplo(0);
    let antes = converter_com(ifc.clone(), OpcoesDoRevit::default());
    let mut depois = converter_com(ifc, so_o_eixo());
    assert_eq!(avisos(&depois, "IR029"), depois.paredes.len());
    depois.avisos.retain(|a| a.codigo != "IR029");
    depois.relatorio.tempo = antes.relatorio.tempo;
    assert!(antes == depois);
}
