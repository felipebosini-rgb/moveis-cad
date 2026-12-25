//! Dobradiça da porta importada de IFC: a ponta em que ela fica é a que o IFC diz
//! (`IfcDoorTypeOperationEnum`), e é a mesma que o desenho do `cad2d` usa.
//!
//! O oráculo é o próprio IFC: `SINGLE_SWING_LEFT` põe a dobradiça no X local negativo da porta, e
//! `SINGLE_SWING_RIGHT` no positivo. O X da porta no mundo sai do ângulo que o arquivo de teste dá,
//! não do código do leitor. O desenho (`desenhar_porta_de_giro`) põe a dobradiça no fim do vão quando
//! `(dobradica == Esquerda) == (lado_referencia != Direito)`.

mod comum;

use comum::eixo::{Folha, ParedeTeste, VaoTeste, ifc_de_paredes};
use comum::opcoes;
use leitor_ifc::{Conversao, OpcoesConversao, converter_bytes};
use modelo::{Abertura, LadoPorta, LadoReferencia, Parede, SentidoAbertura, TipoAbertura};

/// Largura do vão da porta, em mm, ao longo da parede.
const LARGURA: f64 = 800.0;
/// Centro do vão no comprimento da parede (que vai de x = 0 a x = 3.000), em mm.
const CENTRO_X: f64 = 1400.0;

/// (operação, graus da porta em relação à parede, ponta esperada em mm a partir do início).
const TABELA: [(&str, f64, f64); 4] = [
    ("SINGLE_SWING_LEFT", 0.0, 1000.0),
    ("SINGLE_SWING_RIGHT", 0.0, 1800.0),
    ("SINGLE_SWING_LEFT", 180.0, 1800.0),
    ("SINGLE_SWING_RIGHT", 180.0, 1000.0),
];

/// (lado de referência, y inicial e final da espessura, em mm, no referencial da parede).
const FACES: [(LadoReferencia, f64, f64); 3] = [
    (LadoReferencia::Centro, -75.0, 75.0),
    (LadoReferencia::Direito, 0.0, 150.0),
    (LadoReferencia::Esquerdo, -150.0, 0.0),
];

const GRAUS_DA_PAREDE: [f64; 3] = [0.0, 30.0, 137.5];

/// Uma parede de 3.000 mm, com uma porta no vão de centro (1.400, meio da espessura).
fn parede_com_porta(
    operacao: &'static str,
    graus_porta: f64,
    graus_parede: f64,
    (y0, y1): (f64, f64),
    invertida: bool,
) -> ParedeTeste {
    let mut p = ParedeTeste::caixa(0.0, 3000.0, y0, y1)
        .em(0.0, 0.0, graus_parede)
        .com_vao(VaoTeste {
            centro: (CENTRO_X, (y0 + y1) / 2.0),
            medidas: (LARGURA, 400.0),
            z: 0.0,
            altura: 2100.0,
            folha: Folha::Porta(operacao, graus_porta),
        });
    p.invertida = invertida;
    p
}

fn converter_ifc(ifc: Vec<u8>) -> Conversao {
    converter_bytes(
        ifc,
        &opcoes(false),
        &OpcoesConversao {
            leituras_simultaneas_maximas: usize::MAX,
            ..OpcoesConversao::default()
        },
    )
    .expect("converter")
}

fn converter(p: &ParedeTeste) -> Conversao {
    converter_ifc(ifc_de_paredes(std::slice::from_ref(p)))
}

fn unica_parede(c: &Conversao) -> &Parede {
    assert_eq!(c.paredes.len(), 1, "{:?}", c.avisos);
    &c.paredes[0].1
}

fn unica_porta(c: &Conversao) -> &Abertura {
    let portas: Vec<_> = c
        .aberturas
        .iter()
        .filter(|a| a.1.tipo == TipoAbertura::Porta)
        .collect();
    assert_eq!(portas.len(), 1, "{:?}", c.avisos);
    &portas[0].1
}

fn perto(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-3
}

/// Vetor unitário do início para o fim da parede lida.
fn sentido_da_parede(p: &Parede) -> [f64; 2] {
    let (dx, dy) = (p.fim.x - p.inicio.x, p.fim.y - p.inicio.y);
    let l = dx.hypot(dy);
    [dx / l, dy / l]
}

/// Ponta (mm a partir do início da parede) em que a dobradiça fica, pelo IFC. O X da porta no mundo
/// é o da parede girado pelos graus da porta; a dobradiça está a meia largura do centro, no sentido
/// do X local com o sinal da operação, projetado no eixo início→fim lido.
fn ponta_pelo_ifc(operacao: &str, graus_total: f64, a: &Abertura, p: &Parede) -> f64 {
    let (s, c) = graus_total.to_radians().sin_cos();
    let u = sentido_da_parede(p);
    let x_no_eixo = c * u[0] + s * u[1];
    let sinal = if operacao == "SINGLE_SWING_LEFT" {
        -1.0
    } else {
        1.0
    };
    a.posicao + a.largura / 2.0 + sinal * (a.largura / 2.0) * x_no_eixo
}

/// Ponta em que o desenho do `cad2d` põe a dobradiça.
fn ponta_do_cad2d(a: &Abertura, p: &Parede, sentido: &SentidoAbertura) -> f64 {
    let no_fim = (sentido.dobradica == LadoPorta::Esquerda)
        == (p.lado_referencia != LadoReferencia::Direito);
    if no_fim {
        a.posicao + a.largura
    } else {
        a.posicao
    }
}

/// Se o Y da porta, pelo IFC (Y = Z × X), aponta para o lado de referência da parede. O lado de
/// referência é o `+n` (normal à esquerda do início→fim) em Centro e Esquerdo, e `-n` em Direito. Com o
/// Z para baixo (`invertida`), o Y fica do outro lado do X.
fn abre_pelo_ifc(graus_total: f64, p: &Parede, invertida: bool) -> bool {
    let (s, c) = graus_total.to_radians().sin_cos();
    let y_porta = if invertida { [s, -c] } else { [-s, c] };
    let u = sentido_da_parede(p);
    let n = [-u[1], u[0]];
    let sinal = if p.lado_referencia == LadoReferencia::Direito {
        -1.0
    } else {
        1.0
    };
    (y_porta[0] * n[0] + y_porta[1] * n[1]) * sinal > 0.0
}

#[test]
fn a_ponta_da_dobradica_segue_o_ifc_e_o_desenho_do_cad2d() {
    for (operacao, graus_porta, esperada) in TABELA {
        for graus_parede in GRAUS_DA_PAREDE {
            for (lado, y0, y1) in FACES {
                let caso = format!(
                    "{operacao}, porta a {graus_porta} graus, parede a {graus_parede} graus, lado {lado:?}"
                );
                let c = converter(&parede_com_porta(
                    operacao,
                    graus_porta,
                    graus_parede,
                    (y0, y1),
                    false,
                ));
                let parede = unica_parede(&c);
                let porta = unica_porta(&c);
                assert_eq!(parede.lado_referencia, lado, "{caso}");
                assert!(
                    perto(porta.posicao, 1000.0) && perto(porta.largura, LARGURA),
                    "{caso}: vão {porta:?}"
                );
                let sentido = porta
                    .sentido
                    .as_ref()
                    .unwrap_or_else(|| panic!("{caso}: sem sentido: {:?}", c.avisos));
                let total = graus_parede + graus_porta;

                let pelo_ifc = ponta_pelo_ifc(operacao, total, porta, parede);
                assert!(
                    perto(pelo_ifc, esperada),
                    "{caso}: ponta pelo IFC {pelo_ifc}"
                );

                let pelo_desenho = ponta_do_cad2d(porta, parede, sentido);
                assert!(
                    perto(pelo_desenho, esperada),
                    "{caso}: o desenho põe a dobradiça em {pelo_desenho}, o IFC em {esperada}"
                );

                assert_eq!(
                    sentido.abre_para_referencia,
                    abre_pelo_ifc(total, parede, false),
                    "{caso}: abre para a referência"
                );
                assert!(!c.avisos.iter().any(|a| a.codigo == "IR006"), "{caso}");
            }
        }
    }
}

#[test]
fn com_a_parede_de_z_para_baixo_a_ponta_ainda_segue_o_ifc() {
    for (operacao, graus_porta, esperada) in TABELA {
        for graus_parede in GRAUS_DA_PAREDE {
            for (_, y0, y1) in FACES {
                let caso = format!(
                    "invertida, {operacao}, porta a {graus_porta} graus, parede a {graus_parede} graus, y {y0}..{y1}"
                );
                let c = converter(&parede_com_porta(
                    operacao,
                    graus_porta,
                    graus_parede,
                    (y0, y1),
                    true,
                ));
                let parede = unica_parede(&c);
                let porta = unica_porta(&c);
                let sentido = porta
                    .sentido
                    .as_ref()
                    .unwrap_or_else(|| panic!("{caso}: sem sentido: {:?}", c.avisos));
                let total = graus_parede + graus_porta;

                let pelo_ifc = ponta_pelo_ifc(operacao, total, porta, parede);
                assert!(
                    perto(pelo_ifc, esperada),
                    "{caso}: ponta pelo IFC {pelo_ifc}"
                );
                let pelo_desenho = ponta_do_cad2d(porta, parede, sentido);
                assert!(
                    perto(pelo_desenho, esperada),
                    "{caso}: o desenho põe a dobradiça em {pelo_desenho}, o IFC em {esperada}"
                );
                assert_eq!(
                    sentido.abre_para_referencia,
                    abre_pelo_ifc(total, parede, true),
                    "{caso}: abre para a referência"
                );
                assert!(!c.avisos.iter().any(|a| a.codigo == "IR006"), "{caso}");
            }
        }
    }
}

#[test]
fn porta_girada_em_relacao_a_parede_nao_tem_sentido_e_sai_ir006() {
    for graus_parede in GRAUS_DA_PAREDE {
        let c = converter(&parede_com_porta(
            "SINGLE_SWING_LEFT",
            90.0,
            graus_parede,
            (-75.0, 75.0),
            false,
        ));
        let porta = unica_porta(&c);
        assert_eq!(porta.sentido, None, "parede a {graus_parede} graus");
        assert_eq!(
            c.avisos.iter().filter(|a| a.codigo == "IR006").count(),
            1,
            "parede a {graus_parede} graus: {:?}",
            c.avisos
        );
    }
}

#[test]
fn porta_sem_placement_nao_tem_sentido_e_sai_ir006() {
    let mut ifc = String::from_utf8(ifc_de_paredes(std::slice::from_ref(&parede_com_porta(
        "SINGLE_SWING_LEFT",
        0.0,
        0.0,
        (-75.0, 75.0),
        false,
    ))))
    .expect("texto");
    // A porta é o IFCDOOR com o nome 'Porta'; o ObjectPlacement é o campo depois de `$,$,`.
    let inicio = ifc.find("'Porta',$,$,#").expect("porta") + "'Porta',$,$,".len();
    let fim = inicio + ifc[inicio..].find(',').expect("fim do campo");
    ifc.replace_range(inicio..fim, "$");
    let c = converter_ifc(ifc.into_bytes());
    let porta = unica_porta(&c);
    assert_eq!(porta.sentido, None, "{:?}", c.avisos);
    assert_eq!(
        c.avisos.iter().filter(|a| a.codigo == "IR006").count(),
        1,
        "{:?}",
        c.avisos
    );
}
