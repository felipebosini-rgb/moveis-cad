//! `OpcoesDoRevit::aceitar_pontas_em_degrau`: a parede em que cada camada termina num ponto diferente do
//! canto entra nativa, reta até o ponto mais distante de cada ponta. As regras do contorno estão nos testes
//! de `src/conversao/degrau.rs`; aqui, o que sai na conversão e como duas paredes se encontram no canto.

mod comum;

use comum::eixo::{
    Folha, ParedeTeste, Uso, VaoTeste, avisos, cantos, comprimento, converter_com, guid_da_parede,
    ifc_de_paredes, mesma_conversao, perto, trocar, unica,
};
use comum::{aplicar_em_memoria, arquivos_publicos, opcoes};
use leitor_ifc::{
    Conversao, DEGRAU_GRANDE_MM, MotivoReferencia, OpcoesConversao, OpcoesDoRevit, PontaDaParede,
    converter_bytes,
};
use modelo::{LadoReferencia, Parede, PontoPlanta, Projeto, TipoAbertura};

fn ligada(paredes: &[ParedeTeste]) -> Conversao {
    converter_com(ifc_de_paredes(paredes), OpcoesDoRevit::ligadas())
}

/// O que fica ligado sem a opção deste arquivo de testes.
fn sem_o_degrau() -> OpcoesDoRevit {
    OpcoesDoRevit {
        aceitar_pontas_em_degrau: false,
        ..OpcoesDoRevit::ligadas()
    }
}

fn com_contorno(contorno: &[(f64, f64)], uso: &'static str) -> ParedeTeste {
    ParedeTeste {
        contorno: contorno.to_vec(),
        ..ParedeTeste::caixa(0.0, 0.0, 0.0, 0.0).com_uso(Uso::NaParede(uso))
    }
}

/// Faces em y = -100 e y = 100, comprimento no X de 0 a 3.000 mm. No início, a camada da face de baixo
/// começa 60 mm depois; no fim, a do meio passa 150 mm das outras.
fn em_degrau() -> ParedeTeste {
    com_contorno(
        &[
            (60.0, -100.0),
            (2850.0, -100.0),
            (2850.0, -80.0),
            (3000.0, -80.0),
            (3000.0, 80.0),
            (2850.0, 80.0),
            (2850.0, 100.0),
            (0.0, 100.0),
            (0.0, -80.0),
            (60.0, -80.0),
        ],
        "AXIS2",
    )
}

fn motivos(c: &Conversao) -> Vec<MotivoReferencia> {
    c.pendentes_de_referencia
        .iter()
        .map(|p| p.motivo.clone())
        .collect()
}

#[test]
fn vem_desligada_e_desligada_a_parede_continua_referencia() {
    assert!(!OpcoesConversao::default().revit.aceitar_pontas_em_degrau);
    assert!(OpcoesDoRevit::ligadas().aceitar_pontas_em_degrau);
    for revit in [OpcoesDoRevit::default(), sem_o_degrau()] {
        let c = converter_com(ifc_de_paredes(&[em_degrau()]), revit);
        assert!(c.paredes.is_empty() && c.paredes_simplificadas.is_empty());
        assert_eq!(motivos(&c), [MotivoReferencia::PerfilNaoRetangular]);
        assert_eq!(avisos(&c, "IR030"), 0);
    }
}

#[test]
fn entra_reta_ate_o_ponto_mais_distante_com_o_degrau_de_cada_ponta() {
    let c = ligada(&[em_degrau()]);
    let p = unica(&c);
    assert!(perto(p.inicio.x, 0.0) && perto(p.fim.x, 3000.0), "{p:?}");
    // A linha X do placement passa no meio da parede: o eixo é ela, e as faces não saem do lugar.
    assert!(perto(p.inicio.y, 0.0) && perto(p.fim.y, 0.0), "{p:?}");
    assert_eq!(p.lado_referencia, LadoReferencia::Centro);
    assert!(perto(p.espessura, 200.0) && perto(p.altura, 2700.0));

    let [s] = &c.paredes_simplificadas[..] else {
        panic!("{:?}", c.paredes_simplificadas);
    };
    assert_eq!(s.parede, c.paredes[0].0);
    assert_eq!(s.global_id, guid_da_parede(0));
    assert!(perto(s.inicio.degrau_mm(), 60.0) && perto(s.fim.degrau_mm(), 150.0));
    assert!(perto(s.maior_degrau_mm(), 150.0));
    assert!(perto(s.trecho_cheio_mm, 2790.0) && perto(s.espessura_mm, 200.0));
    assert!(!s.tem_degrau_e_corte_obliquo());
    assert!(!s.trecho_cheio_menor_que_a_espessura() && !s.tem_degrau_grande());

    let a: Vec<_> = c.avisos.iter().filter(|a| a.codigo == "IR030").collect();
    assert_eq!(a.len(), 1);
    assert_eq!(a[0].global_id.as_deref(), Some(&*guid_da_parede(0)));
    assert!(
        a[0].texto.contains("60 mm no início") && a[0].texto.contains("150 mm no fim"),
        "{}",
        a[0].texto
    );
}

/// Início em corte oblíquo de 45°, fim com a camada de baixo 120 mm mais curta, faces em y = 0 e y = 200. A
/// linha X do placement é a face de baixo.
fn mista() -> ParedeTeste {
    com_contorno(
        &[
            (0.0, 0.0),
            (2880.0, 0.0),
            (2880.0, 50.0),
            (3000.0, 50.0),
            (3000.0, 200.0),
            (200.0, 200.0),
        ],
        "AXIS2",
    )
}

/// A `mista` espelhada: o degrau no início e o corte oblíquo no fim, como nas paredes reais medidas.
fn mista_espelhada() -> ParedeTeste {
    com_contorno(
        &[
            (0.0, 50.0),
            (120.0, 50.0),
            (120.0, 0.0),
            (3000.0, 0.0),
            (2800.0, 200.0),
            (0.0, 200.0),
        ],
        "AXIS2",
    )
}

#[test]
fn degrau_no_inicio_e_corte_obliquo_no_fim() {
    let c = ligada(&[mista_espelhada()]);
    let p = unica(&c);
    assert_eq!(p.lado_referencia, LadoReferencia::Centro);
    assert!(perto(p.inicio.x, 0.0) && perto(p.fim.x, 2900.0), "{p:?}");
    assert!(perto(p.inicio.y, 100.0) && perto(p.fim.y, 100.0), "{p:?}");
    let s = &c.paredes_simplificadas[0];
    assert!(matches!(s.inicio, PontaDaParede::Degrau(d) if perto(d, 120.0)));
    assert_eq!(s.fim, PontaDaParede::CorteObliquo);
    assert!(s.tem_degrau_e_corte_obliquo() && perto(s.trecho_cheio_mm, 2680.0));
}

/// O corte oblíquo leva o eixo para a linha do meio, mesmo com o placement na face; as faces ficam.
#[test]
fn corte_obliquo_de_um_lado_e_degrau_do_outro() {
    let porta = Folha::Porta("SINGLE_SWING_LEFT", 0.0);
    let mut teste = mista().com_vao(vao(1500.0, 800.0, (-50.0, 250.0), porta));
    // O `Axis` do Revit na linha do placement, que é uma face.
    teste.axis = Some([(0.0, 0.0), (2900.0, 0.0)]);
    let c = ligada(std::slice::from_ref(&teste));
    let p = unica(&c);
    assert_eq!(p.lado_referencia, LadoReferencia::Centro);
    // O corte vai até o meio dele (100), o degrau até o ponto mais distante (3.000).
    assert!(perto(p.inicio.x, 100.0) && perto(p.fim.x, 3000.0), "{p:?}");
    assert!(perto(p.inicio.y, 100.0) && perto(p.fim.y, 100.0), "{p:?}");
    let ys: Vec<f64> = cantos(p).iter().map(|c| c[1]).collect();
    assert!(ys.iter().all(|y| perto(*y, 0.0) || perto(*y, 200.0)));
    assert!(perto(p.espessura, 200.0));

    // A porta vai de 1.100 a 1.900 no arquivo: a posição conta do início da parede, que é 100.
    assert_eq!(c.aberturas.len(), 1, "{:?}", c.avisos);
    let a = &c.aberturas[0].1;
    assert_eq!(a.tipo, TipoAbertura::Porta);
    assert!(perto(a.posicao, 1000.0) && perto(a.largura, 800.0), "{a:?}");

    let s = &c.paredes_simplificadas[0];
    assert_eq!(s.inicio, PontaDaParede::CorteObliquo);
    assert!(matches!(s.fim, PontaDaParede::Degrau(d) if perto(d, 120.0)));
    assert!(s.tem_degrau_e_corte_obliquo() && perto(s.trecho_cheio_mm, 2680.0));
    let a: Vec<_> = c.avisos.iter().filter(|a| a.codigo == "IR030").collect();
    assert_eq!(a.len(), 1);
    assert!(
        a[0].texto
            .contains("corte oblíquo no início e degrau de 120 mm no fim"),
        "{}",
        a[0].texto
    );

    // O `Axis` numa face ou na linha do meio confere; fora delas, sai o aviso.
    for (y, esperado) in [(0.0, 0), (100.0, 0), (200.0, 0), (50.0, 1), (-30.0, 1)] {
        teste.axis = Some([(0.0, y), (2900.0, y)]);
        let c = ligada(std::slice::from_ref(&teste));
        assert_eq!(avisos(&c, "IR005"), esperado, "Axis em y = {y}");
    }
}

/// As três condições que quem mostra a parede usa para marcar "a conferir", no limite de cada uma.
#[test]
fn cada_condicao_a_conferir_tem_o_seu_metodo() {
    // Faces em y = 0 e y = `e`; a camada de baixo termina `degrau` antes do fim.
    let ler = |l: f64, e: f64, degrau: f64| {
        let contorno = [
            (0.0, 0.0),
            (l - degrau, 0.0),
            (l - degrau, 50.0),
            (l, 50.0),
            (l, e),
            (0.0, e),
        ];
        let c = ligada(&[com_contorno(&contorno, "AXIS2")]);
        let s = c.paredes_simplificadas[0].clone();
        assert!(!s.tem_degrau_e_corte_obliquo());
        assert!(perto(s.trecho_cheio_mm, l - degrau) && perto(s.espessura_mm, e));
        (
            s.trecho_cheio_menor_que_a_espessura(),
            s.tem_degrau_grande(),
        )
    };
    assert_eq!(DEGRAU_GRANDE_MM, 300.0);
    // Trecho cheio de uma espessura exata, e 1 mm menos.
    assert_eq!(ler(300.0, 200.0, 100.0), (false, false));
    assert_eq!(ler(299.0, 200.0, 100.0), (true, false));
    // Degrau de 300 mm exatos, e 1 mm mais.
    assert_eq!(ler(3000.0, 400.0, 300.0), (false, false));
    assert_eq!(ler(3000.0, 400.0, 301.0), (false, true));
}

/// Com `aceitar_pontas_em_angulo` desligada, a opção do degrau não traz o corte oblíquo de volta.
#[test]
fn sem_pontas_em_angulo_o_corte_obliquo_continua_referencia() {
    let converter = |teste: ParedeTeste| {
        let oc = OpcoesConversao {
            leituras_simultaneas_maximas: usize::MAX,
            aceitar_pontas_em_angulo: false,
            revit: OpcoesDoRevit::ligadas(),
            ..OpcoesConversao::default()
        };
        converter_bytes(ifc_de_paredes(&[teste]), &opcoes(false), &oc).expect("converter")
    };
    let trapezio = [(0.0, 0.0), (3000.0, 0.0), (2800.0, 200.0), (200.0, 200.0)];
    // O mesmo, com um ponto no meio de uma ponta: passa pela leitura do degrau.
    let com_ponto_a_mais = [
        (0.0, 0.0),
        (3000.0, 0.0),
        (2900.0, 100.0),
        (2800.0, 200.0),
        (200.0, 200.0),
    ];
    for (caso, teste) in [
        ("mista", mista()),
        ("mista espelhada", mista_espelhada()),
        ("trapézio", com_contorno(&trapezio, "AXIS2")),
        (
            "trapézio de cinco pontos",
            com_contorno(&com_ponto_a_mais, "AXIS2"),
        ),
    ] {
        assert_eq!(
            ligada(std::slice::from_ref(&teste)).paredes.len(),
            1,
            "{caso}"
        );
        let c = converter(teste);
        assert!(c.paredes.is_empty(), "{caso}");
        assert!(c.paredes_simplificadas.is_empty(), "{caso}");
        assert_eq!(
            motivos(&c),
            [MotivoReferencia::PerfilNaoRetangular],
            "{caso}"
        );
        assert_eq!(avisos(&c, "IR030"), 0, "{caso}");
    }
    // O degrau sem corte oblíquo não depende dela.
    assert_eq!(converter(em_degrau()).paredes_simplificadas.len(), 1);
}

/// Retângulo girado dentro do placement: a opção não troca o motivo, que diz melhor o que houve.
#[test]
fn retangulo_girado_no_placement_mantem_o_motivo() {
    let (s, c) = 10f64.to_radians().sin_cos();
    let girado = [(0.0, 0.0), (3000.0, 0.0), (3000.0, 200.0), (0.0, 200.0)]
        .map(|(x, y)| (x * c - y * s, x * s + y * c));
    for revit in [sem_o_degrau(), OpcoesDoRevit::ligadas()] {
        let c = converter_com(ifc_de_paredes(&[com_contorno(&girado, "AXIS2")]), revit);
        assert!(c.paredes.is_empty());
        assert_eq!(motivos(&c), [MotivoReferencia::RetanguloGiradoNoPlacement]);
    }
}

/// O eixo continua o da linha X do placement quando ela é uma face, como na parede retangular.
#[test]
fn o_lado_de_referencia_segue_a_regra_da_parede_retangular() {
    for (dy, lado) in [
        (100.0, LadoReferencia::Direito),
        (-100.0, LadoReferencia::Esquerdo),
        (37.0, LadoReferencia::Centro),
    ] {
        let mut teste = em_degrau();
        for p in &mut teste.contorno {
            p.1 += dy;
        }
        let c = ligada(&[teste]);
        let p = unica(&c);
        assert_eq!(p.lado_referencia, lado, "{dy}");
        let ys: Vec<f64> = cantos(p).iter().map(|c| c[1]).collect();
        assert!(
            ys.iter()
                .all(|y| perto(*y, dy - 100.0) || perto(*y, dy + 100.0))
        );
    }
}

fn vao(x: f64, largura: f64, y: (f64, f64), folha: Folha) -> VaoTeste {
    VaoTeste {
        centro: (x, (y.0 + y.1) / 2.0),
        medidas: (largura, y.1 - y.0),
        z: 0.0,
        altura: 2100.0,
        folha,
    }
}

/// Com o comprimento no Y, girada, com o placement de Z para baixo e com uma porta: o mesmo que a parede
/// escrita com o comprimento no X. O contorno não é simétrico, então espelho ou ponta trocada aparecem.
#[test]
fn trocada_girada_e_invertida_da_o_mesmo() {
    let porta = Folha::Porta("SINGLE_SWING_LEFT", 0.0);
    let mut direta = em_degrau().com_vao(vao(1000.0, 800.0, (-150.0, 150.0), porta));
    direta.axis = Some([(30.0, 0.0), (2900.0, 0.0)]);
    for invertida in [false, true] {
        for graus in [0.0, 30.0, 137.5, -45.0] {
            let mut teste = direta.clone().em(1234.5, -987.25, graus);
            teste.invertida = invertida;
            let caso = format!("invertida {invertida}, {graus}°");
            // Três quartos de volta: a que tem o comprimento no Y, no mesmo sentido.
            let trocada = teste
                .com_um_quarto_de_volta()
                .com_um_quarto_de_volta()
                .com_um_quarto_de_volta();
            let (c, d) = (
                ligada(std::slice::from_ref(&teste)),
                ligada(std::slice::from_ref(&trocada)),
            );
            assert_eq!((c.paredes.len(), c.aberturas.len()), (1, 1), "{caso}");
            mesma_conversao(&c, &d, &caso);
            for c in [&c, &d] {
                let s = &c.paredes_simplificadas[0];
                assert!(perto(s.inicio.degrau_mm(), 60.0), "{caso}: {s:?}");
                assert!(perto(s.fim.degrau_mm(), 150.0), "{caso}: {s:?}");
                // O `Axis` do Revit para antes do ponto mais distante: conferido pela reta.
                assert_eq!(avisos(c, "IR005"), 0, "{caso}");
            }
        }
    }
    // Fora da reta da parede, o aviso sai.
    direta.axis = Some([(30.0, 20.0), (2900.0, 20.0)]);
    assert_eq!(avisos(&ligada(&[direta]), "IR005"), 1);
}

#[test]
fn sem_o_uso_vale_o_lado_maior_e_os_dois_avisos_saem() {
    let teste = em_degrau().com_uso(Uso::Nenhum);
    let c = ligada(&[teste]);
    assert!(perto(comprimento(unica(&c)), 3000.0));
    assert_eq!((avisos(&c, "IR029"), avisos(&c, "IR030")), (1, 1));
}

/// A posição do vão conta do ponto mais distante, que é o início da parede.
#[test]
fn vao_no_meio_da_parede_fica_no_lugar() {
    let teste = em_degrau().com_vao(vao(1500.0, 1000.0, (-100.0, 100.0), Folha::Janela));
    let c = ligada(&[teste]);
    assert_eq!(c.aberturas.len(), 1, "{:?}", c.avisos);
    let a = &c.aberturas[0].1;
    assert_eq!(a.tipo, TipoAbertura::Janela);
    assert!(perto(a.posicao, 1000.0) && perto(a.largura, 1000.0));
}

/// Vão no trecho do degrau (x de 2.850 a 3.000, onde só existe a camada do meio, de y -80 a 80).
#[test]
fn vao_no_trecho_do_degrau_so_e_nativo_se_atravessa_a_espessura_cheia() {
    // Atravessa a espessura cheia: o furo é o mesmo na parede reta.
    let inteiro = em_degrau().com_vao(vao(2900.0, 80.0, (-100.0, 100.0), Folha::Nenhuma));
    let c = ligada(&[inteiro]);
    assert_eq!((c.paredes.len(), c.aberturas.len()), (1, 1));
    let a = &c.aberturas[0].1;
    assert!(perto(a.posicao, 2860.0) && perto(a.largura, 80.0));

    // Só atravessa a camada que existe ali: na parede reta seria um rebaixo, e não um furo. A parede vai
    // inteira para referência, com aviso, e não conta como simplificada.
    let so_a_camada = em_degrau().com_vao(vao(2900.0, 80.0, (-80.0, 80.0), Folha::Nenhuma));
    let c = ligada(&[so_a_camada]);
    assert!(c.paredes.is_empty() && c.aberturas.is_empty());
    assert!(c.paredes_simplificadas.is_empty());
    assert_eq!(
        ["IR007", "IR018", "IR030"].map(|k| avisos(&c, k)),
        [1, 1, 0]
    );
    assert_eq!(motivos(&c), [MotivoReferencia::VaoNaoNativoNaParede]);
}

#[test]
fn cada_contorno_recusado_sai_com_o_motivo_certo() {
    use MotivoReferencia::*;
    let um = |contorno: &[(f64, f64)]| {
        let c = ligada(&[com_contorno(contorno, "AXIS2")]);
        assert!(c.paredes.is_empty() && c.paredes_simplificadas.is_empty());
        assert_eq!(avisos(&c, "IR030"), 0);
        motivos(&c).remove(0)
    };
    let recorte = [
        (0.0, 0.0),
        (1000.0, 0.0),
        (1000.0, 50.0),
        (1200.0, 50.0),
        (1200.0, 0.0),
        (3000.0, 0.0),
        (3000.0, 200.0),
        (0.0, 200.0),
    ];
    assert_eq!(um(&recorte), RecorteForaDasPontas);
    let comprido = [
        (0.0, 0.0),
        (2700.0, 0.0),
        (2700.0, 50.0),
        (3000.0, 50.0),
        (3000.0, 200.0),
        (0.0, 200.0),
    ];
    assert_eq!(um(&comprido), DegrauMaiorQueAEspessura);
    let cunha = [(0.0, 0.0), (3000.0, 0.0), (3000.0, 200.0), (0.0, 150.0)];
    assert_eq!(um(&cunha), FacesNaoParalelas);
    let cruzado = [
        (0.0, 0.0),
        (3000.0, 200.0),
        (3000.0, 0.0),
        (1500.0, 0.0),
        (0.0, 200.0),
    ];
    assert!(matches!(um(&cruzado), ContornoNaoSimples(_)));

    // Furo no perfil e contorno curvo: o tipo do perfil já diz.
    let com = |de: &str, para: &str| {
        let ifc = String::from_utf8(ifc_de_paredes(&[em_degrau()])).expect("texto");
        let ifc = trocar(ifc, de, para);
        let c = converter_com(ifc.into_bytes(), OpcoesDoRevit::ligadas());
        assert!(c.paredes.is_empty());
        motivos(&c).remove(0)
    };
    let furo = com(
        "#1006=IFCARBITRARYCLOSEDPROFILEDEF(.AREA.,$,#1005);",
        "#900=IFCCARTESIANPOINT((500.,-20.));\n#901=IFCCARTESIANPOINT((600.,-20.));\n\
#902=IFCCARTESIANPOINT((600.,20.));\n#903=IFCPOLYLINE((#900,#901,#902,#900));\n\
#1006=IFCARBITRARYPROFILEDEFWITHVOIDS(.AREA.,$,#1005,(#903));",
    );
    assert_eq!(
        furo,
        PerfilNaoSuportado("IFCARBITRARYPROFILEDEFWITHVOIDS".into())
    );
    let arco = com(
        "#1006=IFCARBITRARYCLOSEDPROFILEDEF(.AREA.,$,#1005);",
        "#900=IFCCOMPOSITECURVESEGMENT(.CONTINUOUS.,.T.,#1005);\n#901=IFCCOMPOSITECURVE((#900),.F.);\n\
#1006=IFCARBITRARYCLOSEDPROFILEDEF(.AREA.,$,#901);",
    );
    assert_eq!(arco, PerfilNaoSuportado("IFCCOMPOSITECURVE".into()));
}

/// Vinte paredes que usam o mesmo contorno de 5.000 pontos, dentro de uma espessura: conferir cada uma
/// custaria milhões de pares de arestas.
#[test]
fn contorno_hostil_nao_prende_a_conversao() {
    let ifc = String::from_utf8(ifc_de_paredes(&vec![em_degrau(); 20])).expect("texto");
    let mut extra = String::from("#9000000=IFCPOLYLINE((");
    let mut pontos = String::new();
    for k in 0..4900 {
        let (x, y) = if k < 2 {
            (0.0, 100.0 - 200.0 * f64::from(k))
        } else {
            let (degrau, sobe) = ((k - 2) / 2, (k - 2) % 2);
            (
                2850.0 + 0.02 * f64::from(degrau),
                -100.0 + 0.08 * f64::from(degrau + sobe),
            )
        };
        extra.push_str(&format!("#{},", 9_000_001 + k));
        pontos.push_str(&format!(
            "#{}=IFCCARTESIANPOINT(({x:.4},{y:.4}));\n",
            9_000_001 + k
        ));
    }
    extra.push_str("#9000001));\n");
    let mut ifc = ifc;
    for i in 0..20 {
        let b = 1000 * (i + 1);
        ifc = ifc.replacen(
            &format!("PROFILEDEF(.AREA.,$,#{});", b + 5),
            "PROFILEDEF(.AREA.,$,#9000000);",
            1,
        );
    }
    let fim = ifc.rfind("ENDSEC;").expect("fim dos dados");
    ifc.insert_str(fim, &format!("{extra}{pontos}"));
    let antes = std::time::Instant::now();
    let c = converter_com(ifc.into_bytes(), OpcoesDoRevit::ligadas());
    let tempo = antes.elapsed();
    assert_eq!(c.paredes.len(), 0);
    let demais = MotivoReferencia::PolilinhaComPontosDemais;
    assert_eq!(motivos(&c).iter().filter(|m| **m == demais).count(), 20);
    assert!(tempo < std::time::Duration::from_secs(60), "{tempo:?}");
}

// O encontro de duas paredes em degrau.

fn dentro(poligono: &[[f64; 2]], p: [f64; 2]) -> bool {
    let n = poligono.len();
    (0..n).fold(false, |dentro, i| {
        let (a, b) = (poligono[i], poligono[(i + 1) % n]);
        let cruza = (a[1] > p[1]) != (b[1] > p[1])
            && p[0] < a[0] + (p[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1]);
        dentro != cruza
    })
}

/// Percorre a caixa dada de `passo` em `passo` mm e devolve a área (mm²) da obra real que as paredes
/// retas deixaram de fora, e os pontos que elas ocupam e a obra real não.
fn comparar_na_planta(
    testes: &[ParedeTeste],
    c: &Conversao,
    caixa: [f64; 4],
    passo: f64,
) -> (f64, Vec<[f64; 2]>) {
    let reais: Vec<_> = testes.iter().map(ParedeTeste::cantos_no_mundo).collect();
    let retas: Vec<_> = c.paredes.iter().map(|(_, p)| cantos(p)).collect();
    let (mut falta, mut sobra) = (0.0, Vec::new());
    let passos = |a: f64, b: f64| ((b - a) / passo).round() as usize;
    for i in 0..passos(caixa[0], caixa[1]) {
        for j in 0..passos(caixa[2], caixa[3]) {
            let p = [
                caixa[0] + (i as f64 + 0.5) * passo,
                caixa[2] + (j as f64 + 0.5) * passo,
            ];
            let em = |lista: &[Vec<[f64; 2]>]| lista.iter().any(|q| dentro(q, p));
            match (em(&reais), em(&retas)) {
                (true, false) => falta += passo * passo,
                (false, true) => sobra.push(p),
                _ => {}
            }
        }
    }
    (falta, sobra)
}

/// Uma sala de 4.000 x 3.000 mm por fora com quatro cantos em L, paredes de 200 mm (20 + 160 + 20). A
/// camada do meio e a de fora das paredes deitadas passam na frente; as paredes em pé param nelas. A linha do
/// placement passa no meio da parede, como a biblioteca grava.
fn sala() -> Vec<ParedeTeste> {
    let deitada = com_contorno(
        &[
            (0.0, -100.0),
            (4000.0, -100.0),
            (4000.0, -80.0),
            (3980.0, -80.0),
            (3980.0, 80.0),
            (3820.0, 80.0),
            (3820.0, 100.0),
            (180.0, 100.0),
            (180.0, 80.0),
            (20.0, 80.0),
            (20.0, -80.0),
            (0.0, -80.0),
        ],
        "AXIS2",
    );
    // Comprimento no Y, espessura no X: é como a biblioteca grava metade delas.
    let em_pe = com_contorno(
        &[
            (-100.0, 20.0),
            (-80.0, 20.0),
            (-80.0, 180.0),
            (80.0, 180.0),
            (80.0, 200.0),
            (100.0, 200.0),
            (100.0, 2800.0),
            (80.0, 2800.0),
            (80.0, 2820.0),
            (-80.0, 2820.0),
            (-80.0, 2980.0),
            (-100.0, 2980.0),
        ],
        "AXIS1",
    );
    vec![
        deitada.clone().em(0.0, 100.0, 0.0),
        em_pe.clone().em(100.0, 0.0, 0.0),
        deitada.em(4000.0, 2900.0, 180.0),
        em_pe.em(3900.0, 3000.0, 180.0),
    ]
}

#[test]
fn canto_em_l_fecha_sem_mudar_a_largura_livre() {
    let testes = sala();
    let c = ligada(&testes);
    assert_eq!(c.paredes.len(), 4, "{:?}", c.avisos);
    // O contorno das paredes na planta é o mesmo, com os quatro cantos fechados.
    let (falta, sobra) = comparar_na_planta(&testes, &c, [-50.0, 4050.0, -50.0, 3050.0], 10.0);
    assert_eq!(falta, 0.0);
    assert!(sobra.is_empty(), "{} pontos a mais", sobra.len());

    // Comprimento de cada parede, de que sai a área: a deitada passa na frente, a em pé vai de 20 a 2.980.
    let comprimentos: Vec<f64> = c
        .paredes
        .iter()
        .map(|(_, p)| comprimento(p).round())
        .collect();
    assert_eq!(comprimentos, [4000.0, 2960.0, 4000.0, 2960.0]);

    // Largura livre: 3.600 x 2.600 mm entre as faces de dentro. Um móvel encostado nas duas faces do
    // canto não entra em parede nenhuma, e 1 mm para lá entra.
    let retas: Vec<_> = c.paredes.iter().map(|(_, p)| cantos(p)).collect();
    let bate = |x: (f64, f64), y: (f64, f64)| {
        [(x.0, y.0), (x.1, y.0), (x.1, y.1), (x.0, y.1)]
            .iter()
            .any(|&(x, y)| retas.iter().any(|q| dentro(q, [x, y])))
    };
    let f = 1e-3;
    assert!(!bate((200.0 + f, 3800.0 - f), (200.0 + f, 2800.0 - f)));
    assert!(bate((199.0, 800.0), (200.0 + f, 800.0)));
    assert!(bate((200.0 + f, 800.0), (199.0, 800.0)));
    assert!(bate((3000.0, 3801.0), (2000.0, 2800.0 - f)));

    // Os eixos se cruzam nos quatro cantos, e o cômodo é achado entre eles.
    let eixos: Vec<(PontoPlanta, PontoPlanta)> =
        c.paredes.iter().map(|(_, p)| (p.inicio, p.fim)).collect();
    let comodos = modelo::detectar_contornos_de_paredes(&eixos);
    assert_eq!(comodos.len(), 1, "{eixos:?}");
    let area = modelo::area_poligono(&comodos[0]);
    assert!((area - 3800.0 * 2800.0).abs() < 1.0, "{area}");
}

/// Os contornos que `modelo::detectar_contornos_de_paredes` acha entre os eixos: a área de cada um, em mm².
fn areas_dos_comodos(c: &Conversao) -> Vec<f64> {
    let eixos: Vec<(PontoPlanta, PontoPlanta)> =
        c.paredes.iter().map(|(_, p)| (p.inicio, p.fim)).collect();
    modelo::detectar_contornos_de_paredes(&eixos)
        .iter()
        .map(|contorno| modelo::area_poligono(contorno).round())
        .collect()
}

/// **Limitação registrada**, e não o comportamento desejado: a detecção exige que os eixos se toquem, e a
/// parede que para antes do eixo da outra não fecha o cômodo, embora as paredes fechem o canto. Se um dia
/// passar a fechar, atualize "Cômodo a partir das paredes" em `docs/leitor-ifc-conversao.md`.
#[test]
fn limitacao_comodo_so_e_achado_se_os_eixos_se_tocam() {
    // A mesma sala, com a linha do placement em outro lugar da espessura. As faces não mudam.
    let com_a_linha_em = |dy: f64| {
        let mut testes = sala();
        for (i, t) in testes.iter_mut().enumerate() {
            // A deitada tem a espessura no Y, a em pé no X; a origem anda ao contrário do contorno.
            let (s, c) = t.graus.to_radians().sin_cos();
            let d = if i % 2 == 0 { (0.0, dy) } else { (dy, 0.0) };
            for p in &mut t.contorno {
                *p = (p.0 + d.0, p.1 + d.1);
            }
            t.origem.0 -= d.0 * c - d.1 * s;
            t.origem.1 -= d.0 * s + d.1 * c;
        }
        let c = ligada(&testes);
        assert_eq!(c.paredes.len(), 4, "{:?}", c.avisos);
        let (falta, sobra) = comparar_na_planta(&sala(), &c, [-50.0, 4050.0, -50.0, 3050.0], 10.0);
        assert_eq!(
            (falta, sobra.len()),
            (0.0, 0),
            "os cantos continuam fechados"
        );
        areas_dos_comodos(&c)
    };
    // Canto em L: no meio e na face de dentro os eixos se cruzam.
    assert_eq!(com_a_linha_em(0.0), [3800.0 * 2800.0]);
    assert_eq!(com_a_linha_em(-100.0), [3600.0 * 2600.0]);
    // Na face de fora, a parede em pé começa 20 mm depois do eixo da deitada: nenhum cômodo.
    assert!(com_a_linha_em(100.0).is_empty());

    // Em T: a divisória para na camada do meio da outra (y = 180 e 2.820), a 80 mm do eixo do meio. As duas
    // salas saem como uma só.
    let mut testes = sala();
    testes.push(
        com_contorno(
            &[
                (-50.0, 200.0),
                (-30.0, 200.0),
                (-30.0, 180.0),
                (30.0, 180.0),
                (30.0, 200.0),
                (50.0, 200.0),
                (50.0, 2800.0),
                (30.0, 2800.0),
                (30.0, 2820.0),
                (-30.0, 2820.0),
                (-30.0, 2800.0),
                (-50.0, 2800.0),
            ],
            "AXIS1",
        )
        .em(2000.0, 0.0, 0.0),
    );
    let c = ligada(&testes);
    assert_eq!(c.paredes.len(), 5, "{:?}", c.avisos);
    assert_eq!(areas_dos_comodos(&c), [3800.0 * 2800.0]);
}

/// A parede que chega em T entra na camada de fora da outra: a ponta reta fica dentro da parede que passa.
#[test]
fn canto_em_t_fecha_sem_sobra() {
    let passa = com_contorno(
        &[
            (-3000.0, 0.0),
            (3000.0, 0.0),
            (3000.0, 180.0),
            (2900.0, 180.0),
            (2900.0, 200.0),
            (-3000.0, 200.0),
        ],
        "AXIS2",
    );
    let chega = com_contorno(
        &[
            (-75.0, 200.0),
            (-60.0, 200.0),
            (-60.0, 180.0),
            (60.0, 180.0),
            (60.0, 200.0),
            (75.0, 200.0),
            (75.0, 3000.0),
            (60.0, 3000.0),
            (60.0, 3040.0),
            (-75.0, 3040.0),
        ],
        "AXIS1",
    );
    let testes = [passa, chega];
    let c = ligada(&testes);
    assert_eq!(c.paredes_simplificadas.len(), 2, "{:?}", c.avisos);
    let (falta, sobra) = comparar_na_planta(&testes, &c, [-400.0, 400.0, -50.0, 800.0], 5.0);
    assert_eq!((falta, sobra.len()), (0.0, 0));
    // De cada lado, a largura livre até a face da parede que chega é a mesma.
    let xs: Vec<f64> = cantos(&c.paredes[1].1).iter().map(|p| p[0]).collect();
    assert!(xs.iter().all(|x| perto(x.abs(), 75.0)), "{xs:?}");
    assert!(perto(comprimento(&c.paredes[1].1), 2860.0));
}

/// Canto a 45°: a camada do meio da primeira passa 20 mm da linha da esquadria, e a da segunda recua 20.
#[test]
fn canto_a_45_graus_fecha_e_nada_entra_no_comodo() {
    // A linha da esquadria sai do canto de dentro (0, 0) e chega ao de fora (82,8; 200).
    let em = |y: f64, mais: f64| (y * 22.5f64.to_radians().tan() + mais, y);
    let primeira = com_contorno(
        &[
            (-3000.0, 0.0),
            em(0.0, 0.0),
            em(20.0, 0.0),
            em(20.0, 20.0),
            em(180.0, 20.0),
            em(180.0, 0.0),
            em(200.0, 0.0),
            (-3000.0, 200.0),
        ],
        "AXIS2",
    );
    // No referencial da segunda, girada -45°, a esquadria é a mesma linha espelhada.
    let em = |y: f64, mais: f64| (-y * 22.5f64.to_radians().tan() + mais, y);
    let segunda = com_contorno(
        &[
            (3000.0, 0.0),
            em(0.0, 0.0),
            em(20.0, 0.0),
            em(20.0, 20.0),
            em(180.0, 20.0),
            em(180.0, 0.0),
            em(200.0, 0.0),
            (3000.0, 200.0),
        ],
        "AXIS2",
    )
    .em(0.0, 0.0, -45.0);
    let testes = [primeira, segunda];
    let c = ligada(&testes);
    assert_eq!(c.paredes_simplificadas.len(), 2, "{:?}", c.avisos);
    // A malha sai 0,3 mm do lugar, para nenhum ponto dela cair em cima das faces a 45°.
    let (falta, sobra) = comparar_na_planta(&testes, &c, [-300.3, 499.7, -400.0, 300.0], 1.0);
    assert_eq!(falta, 0.0, "o canto ficou aberto");
    // O que sobra são dois triângulos: o bico que passa da face de fora da outra parede, de catetos
    // 94,56 - 82,84 = 11,72 mm, e a fresta que as duas camadas do meio deixam entre si perto do canto de
    // dentro, de lados 20 e 20 a 45°.
    let conta = 11.72f64.powi(2) / 2.0 + 20.0 * 20.0 * 45f64.to_radians().sin() / 2.0;
    assert!(
        (sobra.len() as f64 - conta).abs() < 10.0,
        "{} mm², conta {conta}",
        sobra.len()
    );
    // Nada entra no cômodo: as faces de dentro são as retas y = 0 e x + y = 0.
    let no_comodo = |p: &&[f64; 2]| p[1] < 0.0 || p[0] + p[1] < 0.0;
    assert_eq!(sobra.iter().filter(no_comodo).count(), 0);
    for (i, (_, p)) in c.paredes.iter().enumerate() {
        assert!(perto(p.espessura, 200.0), "{i}");
    }
}

/// A área que a ponta reta acrescenta quando não há outra parede ali: é o que `paredes_simplificadas`
/// permite marcar.
#[test]
fn ponta_solta_avanca_no_maximo_o_degrau_informado() {
    let teste = em_degrau();
    let c = ligada(std::slice::from_ref(&teste));
    let (falta, sobra) = comparar_na_planta(
        std::slice::from_ref(&teste),
        &c,
        [-50.0, 3050.0, -150.0, 150.0],
        10.0,
    );
    assert_eq!(falta, 0.0);
    let s = &c.paredes_simplificadas[0];
    // 60 x 20 no início, e 150 x 20 de cada lado no fim.
    assert_eq!(sobra.len() * 100, 60 * 20 + 2 * 150 * 20);
    assert!(
        sobra
            .iter()
            .all(|p| p[0] < s.inicio.degrau_mm() || p[0] > 3000.0 - s.fim.degrau_mm())
    );
}

#[test]
fn trazer_de_novo_nao_muda_nada() {
    let c = ligada(&sala());
    let mut projeto = Projeto::novo("teste");
    projeto
        .transacao("importar", |tx| aplicar_em_memoria(&c, tx))
        .expect("importar");
    assert!(c.comparar(&projeto).nada_a_aplicar());
}

/// Num IFC comum, se alguém ligar: nos arquivos do corpus público nenhuma parede muda.
#[test]
fn ligada_no_corpus_publico_nao_muda_parede_nenhuma() {
    let paredes =
        |c: &Conversao| -> Vec<Parede> { c.paredes.iter().map(|p| p.1.clone()).collect() };
    for caminho in arquivos_publicos() {
        let ifc = std::fs::read(&caminho).expect("ler");
        let com = converter_com(ifc.clone(), OpcoesDoRevit::ligadas());
        let sem = converter_com(ifc, sem_o_degrau());
        assert_eq!(paredes(&com), paredes(&sem), "{caminho:?}");
        assert!(com.paredes_simplificadas.is_empty(), "{caminho:?}");
    }
}
