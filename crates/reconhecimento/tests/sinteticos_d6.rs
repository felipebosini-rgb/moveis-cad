//! Testes sintéticos da etapa D6:
//! 1. Escada reta de 16 degraus (ESC-01)
//! 2. Escada em L com patamar (ESC-01 + EscadaComPatamar)
//! 3. 5 pontos de instalação (3 com altura, 2 sem altura -> PON-01)
//! 4. 2 pavimentos lado a lado separados por >5 m (PAV-01)
//! 5. Lote/terreno envolvendo uma casa (TER-01 + aplicação em AX-REF-TERRENO)

use modelo::{
    Atributo, Camada, CaminhoDaEscada, Documento2D, Entidade2D, Forma2D, Id, Insercao, Linha,
    Polilinha, Projeto, Propriedades, Texto, TipoDePonto, Vetor3D,
};
use reconhecimento::{
    CAMADA_REFERENCIA_TERRENO, Certeza, CodigoDeMotivo, EstadoConferenciaPlanta,
    PerfilDeReconhecimento, TipoApoioProposto, reconhecer,
};

fn doc_mm() -> Documento2D {
    let mut doc = Documento2D::novo();
    doc.unidade = 4; // mm
    doc
}

fn add_camada(doc: &mut Documento2D, nome: &str) {
    let mut c = Camada::nova(nome);
    c.ligada = true;
    doc.camadas.push(c);
}

fn add_linha(doc: &mut Documento2D, camada: &str, a: (f64, f64), b: (f64, f64)) {
    doc.modelo.push(Entidade2D {
        id: Id::novo(),
        comuns: Propriedades {
            camada: camada.to_string(),
            ..Propriedades::default()
        },
        forma: Forma2D::Linha(Linha {
            inicio: Vetor3D::novo(a.0, a.1, 0.0),
            fim: Vetor3D::novo(b.0, b.1, 0.0),
        }),
    });
}

fn add_texto(doc: &mut Documento2D, camada: &str, pos: (f64, f64), altura: f64, valor: &str) {
    doc.modelo.push(Entidade2D {
        id: Id::novo(),
        comuns: Propriedades {
            camada: camada.to_string(),
            ..Propriedades::default()
        },
        forma: Forma2D::Texto(Texto {
            posicao: Vetor3D::novo(pos.0, pos.1, 0.0),
            altura,
            valor: valor.to_string(),
            ..Texto::default()
        }),
    });
}

fn add_parede_dupla(doc: &mut Documento2D, camada: &str, a: (f64, f64), b: (f64, f64), esp: f64) {
    let dx = b.0 - a.0;
    let dy = b.1 - a.1;
    let len = dx.hypot(dy).max(1.0);
    let nx = -dy / len * (esp * 0.5);
    let ny = dx / len * (esp * 0.5);
    add_linha(doc, camada, (a.0 + nx, a.1 + ny), (b.0 + nx, b.1 + ny));
    add_linha(doc, camada, (a.0 - nx, a.1 - ny), (b.0 - nx, b.1 - ny));
}

fn add_caixa_casa(doc: &mut Documento2D, ox: f64, oy: f64, larg: f64, prof: f64) {
    let e = 150.0;
    add_parede_dupla(doc, "ARQ-PAREDE", (ox, oy), (ox + larg, oy), e);
    add_parede_dupla(
        doc,
        "ARQ-PAREDE",
        (ox + larg, oy),
        (ox + larg, oy + prof),
        e,
    );
    add_parede_dupla(
        doc,
        "ARQ-PAREDE",
        (ox + larg, oy + prof),
        (ox, oy + prof),
        e,
    );
    add_parede_dupla(doc, "ARQ-PAREDE", (ox, oy + prof), (ox, oy), e);
}

#[test]
fn d6_sintetico_1_escada_reta_16_degraus() {
    let mut doc = doc_mm();
    add_camada(&mut doc, "ESCADA");
    // 15 linhas paralelas de 1200 mm espaçadas em 280 mm -> 16 degraus
    for k in 0..15 {
        let x = 1000.0 + (k as f64) * 280.0;
        add_linha(&mut doc, "ESCADA", (x, 500.0), (x, 1700.0));
    }
    // Pista: seta longitudinal + texto SOBE
    add_linha(&mut doc, "ESCADA", (1000.0, 1100.0), (4920.0, 1100.0));
    add_texto(&mut doc, "ESCADA", (2500.0, 1100.0), 150.0, "SOBE");

    let prop = reconhecer(&doc, &PerfilDeReconhecimento::padrao());
    assert_eq!(prop.escadas.len(), 1, "deve reconhecer 1 escada reta");
    let esc = &prop.escadas[0];
    assert_eq!(esc.degraus, 16);
    assert!((esc.largura - 1200.0).abs() <= 5.0);
    assert!(matches!(esc.caminho, CaminhoDaEscada::Reta { .. }));
    assert_eq!(esc.certeza, Certeza::Duvida);
    assert!(
        esc.motivos
            .contains(&CodigoDeMotivo::NivelDeChegadaDesconhecido)
    );
}

#[test]
fn d6_sintetico_2_escada_em_l_com_patamar() {
    let mut doc = doc_mm();
    add_camada(&mut doc, "ESCADA");
    // Lance 1: 6 linhas verticais (largura 1000 mm, piso 280 mm)
    for k in 0..6 {
        let x = 1000.0 + (k as f64) * 280.0;
        add_linha(&mut doc, "ESCADA", (x, 1000.0), (x, 2000.0));
    }
    add_texto(&mut doc, "ESCADA", (1700.0, 1500.0), 150.0, "SOBE");

    // Patamar de 1000x1000 em x=[2400..3400], y=[1000..2000]
    // Lance 2: 6 linhas horizontais subindo em +Y (largura 1000 mm, piso 280 mm)
    for k in 0..6 {
        let y = 2000.0 + (k as f64) * 280.0;
        add_linha(&mut doc, "ESCADA", (2400.0, y), (3400.0, y));
    }
    add_linha(&mut doc, "ESCADA", (2900.0, 2000.0), (2900.0, 3400.0));

    let prop = reconhecer(&doc, &PerfilDeReconhecimento::padrao());
    assert_eq!(
        prop.escadas.len(),
        1,
        "deve unir os 2 lances em 1 escada em L"
    );
    let esc = &prop.escadas[0];
    assert!(matches!(esc.caminho, CaminhoDaEscada::EmL { .. }));
    assert!(esc.motivos.contains(&CodigoDeMotivo::EscadaComPatamar));
    assert_eq!(esc.certeza, Certeza::Duvida);
}

#[test]
fn d6_sintetico_3_cinco_pontos_com_e_sem_altura() {
    let mut doc = doc_mm();
    add_camada(&mut doc, "ARQ-PAREDE");
    add_camada(&mut doc, "ELETRICA");
    add_camada(&mut doc, "HIDRAULICA");
    add_caixa_casa(&mut doc, 0.0, 0.0, 4000.0, 3000.0);
    add_texto(&mut doc, "ARQ-PAREDE", (2000.0, 1500.0), 200.0, "COZINHA");

    let inserir_bloco = |doc: &mut Documento2D,
                         nome: &str,
                         camada: &str,
                         pos: (f64, f64),
                         atr_alt: Option<&str>| {
        let mut atributos = Vec::new();
        if let Some(v) = atr_alt {
            atributos.push(Atributo {
                comuns: Propriedades::default(),
                etiqueta: "ALTURA".to_string(),
                texto: Texto {
                    posicao: Vetor3D::novo(pos.0, pos.1, 0.0),
                    altura: 100.0,
                    valor: v.to_string(),
                    ..Texto::default()
                },
                opcoes: 0,
            });
        }
        doc.modelo.push(Entidade2D {
            id: Id::novo(),
            comuns: Propriedades {
                camada: camada.to_string(),
                ..Propriedades::default()
            },
            forma: Forma2D::Insercao(Insercao {
                nome_bloco: nome.to_string(),
                posicao: Vetor3D::novo(pos.0, pos.1, 0.0),
                escala: Vetor3D::novo(1.0, 1.0, 1.0),
                rotacao: 0.0,
                atributos,
            }),
        });
    };

    // 1. Tomada baixa com altura por atributo (30cm -> 300 mm)
    inserir_bloco(
        &mut doc,
        "TOMADA_BAIXA",
        "ELETRICA",
        (800.0, 80.0),
        Some("30cm"),
    );
    // 2. Interruptor com altura por texto próximo (1,10m -> 1100 mm)
    inserir_bloco(
        &mut doc,
        "INTERRUPT_SIMPLES",
        "ELETRICA",
        (1600.0, 80.0),
        None,
    );
    add_texto(&mut doc, "ELETRICA", (1650.0, 180.0), 100.0, "h=1,10m");
    // 3. Água fria com altura por texto (h=60 -> 600 mm)
    inserir_bloco(&mut doc, "PONTO_AF", "HIDRAULICA", (2400.0, 80.0), None);
    add_texto(&mut doc, "HIDRAULICA", (2450.0, 180.0), 100.0, "h=60");
    // 4. Esgoto sem altura -> None
    inserir_bloco(&mut doc, "PONTO_ESG", "HIDRAULICA", (3000.0, 80.0), None);
    // 5. Luminária no teto sem altura -> None (apoio Forro)
    inserir_bloco(
        &mut doc,
        "LUMINARIA_TETO",
        "ELETRICA",
        (2000.0, 1500.0),
        None,
    );

    let prop = reconhecer(&doc, &PerfilDeReconhecimento::padrao());
    assert_eq!(prop.pontos.len(), 5, "deve reconhecer os 5 pontos");

    let com_altura = prop.pontos.iter().filter(|p| p.altura.is_some()).count();
    let sem_altura = prop.pontos.iter().filter(|p| p.altura.is_none()).count();
    assert_eq!(com_altura, 3);
    assert_eq!(sem_altura, 2);

    let tb = prop
        .pontos
        .iter()
        .find(|p| p.tipo == TipoDePonto::TomadaBaixa)
        .unwrap();
    assert_eq!(tb.altura, Some(300.0));
    assert_eq!(tb.apoio, TipoApoioProposto::Parede);

    let int = prop
        .pontos
        .iter()
        .find(|p| p.tipo == TipoDePonto::Interruptor)
        .unwrap();
    assert_eq!(int.altura, Some(1100.0));

    let af = prop
        .pontos
        .iter()
        .find(|p| p.tipo == TipoDePonto::AguaFria)
        .unwrap();
    assert_eq!(af.altura, Some(600.0));

    let lum = prop
        .pontos
        .iter()
        .find(|p| p.tipo == TipoDePonto::LuzDeTeto)
        .unwrap();
    assert_eq!(lum.altura, None);
    assert_eq!(lum.apoio, TipoApoioProposto::Forro);
}

#[test]
fn d6_sintetico_4_dois_pavimentos_lado_a_lado() {
    let mut doc = doc_mm();
    add_camada(&mut doc, "ARQ-PAREDE");
    add_camada(&mut doc, "TEXTO");

    // Pavimento Térreo em x=[0..6000], y=[0..5000]
    add_caixa_casa(&mut doc, 0.0, 0.0, 6000.0, 5000.0);
    add_texto(
        &mut doc,
        "TEXTO",
        (3000.0, -800.0),
        400.0,
        "PLANTA PAVIMENTO TERREO",
    );

    // Pavimento Superior em x=[14000..20000], y=[0..5000] (gap = 8000 mm > 5000 mm, 100% sobreposição)
    add_caixa_casa(&mut doc, 14000.0, 0.0, 6000.0, 5000.0);
    add_texto(
        &mut doc,
        "TEXTO",
        (17000.0, -800.0),
        400.0,
        "PLANTA PAVIMENTO SUPERIOR",
    );

    let prop = reconhecer(&doc, &PerfilDeReconhecimento::padrao());
    assert_eq!(prop.pavimentos.len(), 2, "deve reconhecer 2 pavimentos");
    assert_eq!(prop.pavimentos[0].ordem, 0);
    assert!(prop.pavimentos[0].nome.to_uppercase().contains("TERREO"));
    // O Térreo não ganha elevação 0 sem texto: fica como "A DEFINIR" (I9).
    assert_eq!(prop.pavimentos[0].elevacao, None);
    assert_eq!(prop.pavimentos[1].ordem, 1);
    assert!(prop.pavimentos[1].nome.to_uppercase().contains("SUPERIOR"));
    assert_eq!(
        prop.pavimentos[1].elevacao, None,
        "não inventa elevação do superior"
    );
    assert!((prop.pavimentos[1].deslocamento_alinhamento.x + 14000.0).abs() <= 200.0);
}

#[test]
fn d6_sintetico_5_terreno_com_casa_e_aplicacao_ax_ref_terreno() {
    let mut doc = doc_mm();
    add_camada(&mut doc, "ARQ-PAREDE");
    add_camada(&mut doc, "TERRENO");

    // Casa 6000x5000 centrada dentro do lote 12000x20000
    add_caixa_casa(&mut doc, 3000.0, 5000.0, 6000.0, 5000.0);

    let mut poli = Polilinha {
        fechada: true,
        ..Polilinha::default()
    };
    for (x, y) in [
        (0.0, 0.0),
        (12000.0, 0.0),
        (12000.0, 20000.0),
        (0.0, 20000.0),
    ] {
        poli.acrescentar(x, y, 0.0);
    }
    doc.modelo.push(Entidade2D {
        id: Id::novo(),
        comuns: Propriedades {
            camada: "TERRENO".to_string(),
            ..Propriedades::default()
        },
        forma: Forma2D::Polilinha(poli),
    });
    add_texto(
        &mut doc,
        "TERRENO",
        (6000.0, -500.0),
        300.0,
        "RUA DAS PALMEIRAS",
    );

    let prop = reconhecer(&doc, &PerfilDeReconhecimento::padrao());
    let ter = prop.terreno.as_ref().expect("deve reconhecer terreno");
    assert_eq!(ter.contorno.len(), 4);
    assert!(
        ter.textos_confrontacao
            .iter()
            .any(|(_, s)| s.contains("RUA DAS PALMEIRAS"))
    );

    // Aplicar no projeto e verificar desenho em AX-REF-TERRENO
    let conf = EstadoConferenciaPlanta::novo(doc, PerfilDeReconhecimento::padrao(), "Casa Lote");
    let mut proj = Projeto::novo("Teste Terreno D6");
    let (res, _) = conf
        .aplicar_no_projeto(&mut proj)
        .expect("aplicação válida");
    let id_ter = res.desenho_terreno.expect("deve criar desenho de terreno");
    let des = proj.obter(id_ter).expect("desenho existe");
    assert!(
        des.documento
            .camadas
            .iter()
            .any(|c| c.nome == CAMADA_REFERENCIA_TERRENO && c.travada)
    );
}

/// R8 (I9): a elevação do pavimento vem do texto de nível (COM-04) dentro da ilha, quando há um
/// único valor. Sem texto continua `None` ("A DEFINIR"), e o Térreo segue igual.
#[test]
fn d6_i9_elevacao_do_pavimento_vem_do_texto_de_nivel() {
    let mut doc = doc_mm();
    add_camada(&mut doc, "ARQ-PAREDE");
    add_camada(&mut doc, "TEXTO");

    add_caixa_casa(&mut doc, 0.0, 0.0, 6000.0, 5000.0);
    add_texto(
        &mut doc,
        "TEXTO",
        (3000.0, -800.0),
        400.0,
        "PLANTA PAVIMENTO TERREO",
    );

    add_caixa_casa(&mut doc, 14000.0, 0.0, 6000.0, 5000.0);
    add_texto(
        &mut doc,
        "TEXTO",
        (17000.0, -800.0),
        400.0,
        "PLANTA PAVIMENTO SUPERIOR",
    );
    // Nível do piso do superior, dentro da planta dele (COM-04).
    add_texto(&mut doc, "TEXTO", (17000.0, 2500.0), 150.0, "N.A. +2,80");

    let prop = reconhecer(&doc, &PerfilDeReconhecimento::padrao());
    assert_eq!(prop.pavimentos.len(), 2, "deve reconhecer 2 pavimentos");
    assert_eq!(
        prop.pavimentos[0].elevacao, None,
        "Térreo sem texto segue A DEFINIR"
    );
    assert_eq!(
        prop.pavimentos[1].elevacao,
        Some(2800.0),
        "o superior leva a cota do texto N.A. +2,80"
    );
}

/// R8 (M12): o pavimento do gabarito com paredes casa quando as paredes casam, e não pelo nome.
/// Um gabarito com as paredes de outro lugar não casa.
#[test]
fn d6_m12_pavimento_casa_pelas_paredes_do_gabarito() {
    use reconhecimento::{Gabarito, ParedeGabarito, PavimentoGabarito, comparar_proposta};

    let mut doc = doc_mm();
    add_camada(&mut doc, "ARQ-PAREDE");
    add_camada(&mut doc, "TEXTO");
    add_caixa_casa(&mut doc, 0.0, 0.0, 6000.0, 5000.0);
    add_texto(
        &mut doc,
        "TEXTO",
        (3000.0, -800.0),
        400.0,
        "PLANTA PAVIMENTO TERREO",
    );
    add_caixa_casa(&mut doc, 14000.0, 0.0, 6000.0, 5000.0);
    add_texto(
        &mut doc,
        "TEXTO",
        (17000.0, -800.0),
        400.0,
        "PLANTA PAVIMENTO SUPERIOR",
    );
    let prop = reconhecer(&doc, &PerfilDeReconhecimento::padrao());

    let parede = |a: (f64, f64), b: (f64, f64)| ParedeGabarito {
        inicio: modelo::PontoPlanta::novo(a.0, a.1),
        fim: modelo::PontoPlanta::novo(b.0, b.1),
        espessura: 150.0,
    };
    let caixa = |ox: f64| {
        vec![
            parede((ox, 0.0), (ox + 6000.0, 0.0)),
            parede((ox + 6000.0, 0.0), (ox + 6000.0, 5000.0)),
            parede((ox + 6000.0, 5000.0), (ox, 5000.0)),
            parede((ox, 5000.0), (ox, 0.0)),
        ]
    };

    let gab_certo = Gabarito {
        pavimentos: vec![PavimentoGabarito {
            nome: "Outro nome".into(),
            ordem: 9,
            paredes: caixa(14000.0),
        }],
        ..Gabarito::default()
    };
    let res = comparar_proposta(&prop, &gab_certo);
    assert_eq!(res.pavimentos.gabarito, 1);
    assert_eq!(res.pavimentos.propostos, 2);
    assert_eq!(
        res.pavimentos.casados, 1,
        "casa pelas paredes, não pelo nome"
    );

    let gab_errado = Gabarito {
        pavimentos: vec![PavimentoGabarito {
            nome: "SUPERIOR".into(),
            ordem: 1,
            paredes: caixa(40000.0),
        }],
        ..Gabarito::default()
    };
    let res = comparar_proposta(&prop, &gab_errado);
    assert_eq!(
        res.pavimentos.casados, 0,
        "paredes em outro lugar não casam"
    );
}

/// Escada de 16 degraus (linhas verticais, corrida horizontal) para os testes de pista (M8).
fn escada_16_degraus(doc: &mut Documento2D, camada: &str) {
    for k in 0..15 {
        let x = 1000.0 + (k as f64) * 280.0;
        add_linha(doc, camada, (x, 500.0), (x, 1700.0));
    }
}

/// R8 (M8): uma parede que passa ao lado da escada, paralela à corrida, não é pista. Antes ela
/// virava escada; a pista agora é texto ou linha de corte que cruza os degraus.
#[test]
fn d6_m8_parede_ao_lado_da_escada_nao_e_pista() {
    let mut doc = doc_mm();
    add_camada(&mut doc, "ESCADA");
    add_camada(&mut doc, "ARQ-PAREDE");
    escada_16_degraus(&mut doc, "ESCADA");
    add_linha(&mut doc, "ARQ-PAREDE", (1000.0, 1100.0), (4920.0, 1100.0));

    let prop = reconhecer(&doc, &PerfilDeReconhecimento::padrao());
    assert!(prop.escadas.is_empty(), "parede não é pista de escada");
}

/// R8 (M8): linha de corte inclinada que cruza os degraus, na camada de escada, é pista.
#[test]
fn d6_m8_linha_de_corte_que_cruza_os_degraus_e_pista() {
    let mut doc = doc_mm();
    add_camada(&mut doc, "ESCADA");
    escada_16_degraus(&mut doc, "ESCADA");
    add_linha(&mut doc, "ESCADA", (2000.0, 300.0), (3000.0, 1900.0));

    let prop = reconhecer(&doc, &PerfilDeReconhecimento::padrao());
    assert_eq!(prop.escadas.len(), 1, "a linha de corte é a pista");
}

/// R8 (M8): a mesma linha de corte na camada de parede ou na camada ignorada não é pista.
#[test]
fn d6_m8_linha_de_corte_em_parede_ou_ignorada_nao_e_pista() {
    for camada in ["ARQ-PAREDE", "HACH"] {
        let mut doc = doc_mm();
        add_camada(&mut doc, "ESCADA");
        add_camada(&mut doc, camada);
        escada_16_degraus(&mut doc, "ESCADA");
        add_linha(&mut doc, camada, (2000.0, 300.0), (3000.0, 1900.0));
        let prop = reconhecer(&doc, &PerfilDeReconhecimento::padrao());
        assert!(prop.escadas.is_empty(), "camada {camada} não dá pista");
    }
}

/// M8 (revisão das reais): a linha de seta no eixo da escada (longitudinal, sobre a corrida, na
/// camada de escada) é pista. Os DWG reais #6 e #7 têm só essa pista.
#[test]
fn d6_m8_seta_no_eixo_da_escada_e_pista() {
    let mut doc = doc_mm();
    add_camada(&mut doc, "ESCADA");
    escada_16_degraus(&mut doc, "ESCADA");
    add_linha(&mut doc, "ESCADA", (1000.0, 1100.0), (4920.0, 1100.0));

    let prop = reconhecer(&doc, &PerfilDeReconhecimento::padrao());
    assert_eq!(prop.escadas.len(), 1, "a seta no eixo é a pista");
}
