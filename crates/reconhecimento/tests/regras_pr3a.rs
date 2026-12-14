//! Regras do reconhecimento corrigidas no PR 3a (achados I1 a I9, X5 e M1 a M13 da revisão do
//! PR 107). Cada teste falhava antes da correção do seu item e passa depois.

use modelo::{Arco, Camada, Documento2D, Entidade2D, Forma2D, Linha, Propriedades, Texto, Vetor3D};
use reconhecimento::{EstadoConferenciaPlanta, PerfilDeReconhecimento};

fn props(camada: &str) -> Propriedades {
    Propriedades {
        camada: camada.to_string(),
        ..Propriedades::default()
    }
}

fn linha(camada: &str, x1: f64, y1: f64, x2: f64, y2: f64) -> Entidade2D {
    Entidade2D::com_propriedades(
        Forma2D::Linha(Linha {
            inicio: Vetor3D::novo(x1, y1, 0.0),
            fim: Vetor3D::novo(x2, y2, 0.0),
        }),
        props(camada),
    )
}

fn arco(camada: &str, cx: f64, cy: f64, r: f64, a0: f64, a1: f64) -> Entidade2D {
    Entidade2D::com_propriedades(
        Forma2D::Arco(Arco {
            centro: Vetor3D::novo(cx, cy, 0.0),
            raio: r,
            angulo_inicio: a0,
            angulo_fim: a1,
        }),
        props(camada),
    )
}

fn texto(camada: &str, x: f64, y: f64, v: &str) -> Entidade2D {
    Entidade2D::com_propriedades(
        Forma2D::Texto(Texto {
            posicao: Vetor3D::novo(x, y, 0.0),
            altura: 150.0,
            valor: v.to_string(),
            ..Texto::default()
        }),
        props(camada),
    )
}

fn doc(unidade: i32) -> Documento2D {
    let mut d = Documento2D {
        unidade,
        ..Documento2D::default()
    };
    for n in ["ALVENARIA", "PORTAS", "TEXTO", "COTAS"] {
        d.camadas.push(Camada::nova(n));
    }
    d
}

/// Parede horizontal (faces em y±e/2) de x0 a x1 no eixo y.
fn parede_h(d: &mut Documento2D, x0: f64, x1: f64, y: f64, e: f64) {
    d.modelo
        .push(linha("ALVENARIA", x0, y + e / 2.0, x1, y + e / 2.0));
    d.modelo
        .push(linha("ALVENARIA", x0, y - e / 2.0, x1, y - e / 2.0));
}

/// Sala retangular fechada (eixos 0..w x 0..h), faces com cantos limpos.
fn sala(d: &mut Documento2D, w: f64, h: f64, e: f64) {
    let m = e / 2.0;
    d.modelo.push(linha("ALVENARIA", -m, -m, w + m, -m));
    d.modelo.push(linha("ALVENARIA", m, m, w - m, m));
    d.modelo.push(linha("ALVENARIA", -m, h + m, w + m, h + m));
    d.modelo.push(linha("ALVENARIA", m, h - m, w - m, h - m));
    d.modelo.push(linha("ALVENARIA", -m, -m, -m, h + m));
    d.modelo.push(linha("ALVENARIA", m, m, m, h - m));
    d.modelo.push(linha("ALVENARIA", w + m, -m, w + m, h + m));
    d.modelo.push(linha("ALVENARIA", w - m, m, w - m, h - m));
}

/// I1: porta com dobradiça no começo do vão (x = 1000, perto do início da parede Centro de
/// 0 a 3000, referência +n = +y). Pela convenção do modelo (`docs/cad2d-rastreio.md`, D7), a
/// dobradiça no começo do eixo é `Direita`, e a planta gerada tem de pôr o arco em x = 1000.
#[test]
fn i1_dobradica_no_comeco_do_vao_e_desenhada_no_mesmo_lugar() {
    let mut d = doc(4);
    parede_h(&mut d, 0.0, 1000.0, 0.0, 150.0);
    parede_h(&mut d, 1800.0, 3000.0, 0.0, 150.0);
    d.modelo.push(linha("PORTAS", 1000.0, 75.0, 1000.0, 875.0));
    d.modelo
        .push(arco("PORTAS", 1000.0, 75.0, 800.0, 0.0, 90.0));

    let mut conf = EstadoConferenciaPlanta::novo(d, PerfilDeReconhecimento::padrao(), "T");
    assert_eq!(conf.proposta.aberturas.len(), 1);
    let s = conf.proposta.aberturas[0].sentido.expect("sentido");
    assert_eq!(s.dobradica, modelo::LadoPorta::Direita);
    assert!(s.abre_para_referencia);

    conf.aceitar_todas_duvidas();
    let mut p = modelo::Projeto::novo("T");
    let (res, _) = conf.aplicar_no_projeto(&mut p).expect("aplicar");
    let v = cad2d::vistas::gerar_planta(
        &p,
        cad2d::vistas::Escopo::Ambiente(res.ambiente),
        &cad2d::vistas::ParametrosVista::default(),
    );
    let arcos: Vec<_> = v
        .documento
        .modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Arco(a) if (a.raio - 800.0).abs() < 1.0 => Some(a.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(arcos.len(), 1, "um arco de porta na planta");
    assert!(
        (arcos[0].centro.x - 1000.0).abs() < 1.0,
        "dobradiça no mesmo lugar do DWG"
    );
    assert!((arcos[0].centro.y - 75.0).abs() < 1.0);
}

/// I2: o texto de nível de piso de UM cômodo ("N= -0,05") não baixa o Nível inteiro. O Nível
/// fica com cota 0 e pé-direito do perfil (COM-05), marcados como do perfil ("A DEFINIR"). O
/// nível de piso do cômodo fica na proposta, com um aviso, e não vai para o Nível.
#[test]
fn i2_nivel_do_comodo_nao_vira_elevacao_do_nivel() {
    use modelo::{ETIQUETA_A_DEFINIR_COTA, ETIQUETA_A_DEFINIR_PE_DIREITO};
    use reconhecimento::{CodigoAviso, OrigemValor};

    let mut d = doc(4);
    sala(&mut d, 5000.0, 4000.0, 150.0);
    d.modelo.push(texto("TEXTO", 2500.0, 2000.0, "BANHO"));
    d.modelo.push(texto("TEXTO", 2500.0, 1500.0, "N= -0,05"));
    let perfil = PerfilDeReconhecimento::padrao();
    let mut conf = EstadoConferenciaPlanta::novo(d, perfil.clone(), "T");

    let nivel = &conf.proposta.niveis[0];
    assert_eq!(nivel.cota, 0.0);
    assert_eq!(
        nivel.origem_dos_valores.get("cota"),
        Some(&OrigemValor::Perfil)
    );
    assert_eq!(nivel.pe_direito, perfil.pe_direito_mm);
    assert_eq!(
        nivel.origem_dos_valores.get("pe_direito"),
        Some(&OrigemValor::Perfil)
    );
    // O nível de piso do cômodo continua no cômodo da proposta...
    assert_eq!(conf.proposta.comodos[0].nivel_piso, Some(-50.0));
    // ...e fica como pendência na proposta, sem virar o Nível.
    assert!(
        conf.proposta
            .avisos
            .iter()
            .any(|a| a.codigo == CodigoAviso::NivelDePisoNaoPromovido)
    );

    conf.aceitar_todas_duvidas();
    let mut p = modelo::Projeto::novo("T");
    let (res, _) = conf.aplicar_no_projeto(&mut p).expect("aplicar");
    let n = p.niveis().obter(res.nivel).expect("nivel");
    assert_eq!(n.elevacao, 0.0);
    assert!(p.campo_a_definir(&n.etiquetas, ETIQUETA_A_DEFINIR_COTA));
    assert!(p.campo_a_definir(&n.etiquetas, ETIQUETA_A_DEFINIR_PE_DIREITO));
    assert!(res.campos_a_definir.iter().any(|c| c.campo == "cota"));
}
