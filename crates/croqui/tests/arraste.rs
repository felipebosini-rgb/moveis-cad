//! Testes de `croqui::gestos::inserir_pelo_arraste`: o traço do dedo junto da parede (com o botão de porta, janela
//! ou vão ligado) vira a abertura. A largura é a extensão que o traço cobre ao longo da parede, a porta tem a
//! dobradiça do lado em que o traço começou, e a forma do traço (reta, arco ou retângulo) não muda a largura.

mod comum;

use comum::{Cena, abertura, cena, parede, pt};
use croqui::gestos::inserir_pelo_arraste;
use croqui::itens::ModeloDeAbertura;
use modelo::{
    Abertura, Fase, Historico, Id, LadoPorta, LadoReferencia, Parede, PontoPlanta, TipoAbertura,
};

const LADOS: [LadoReferencia; 3] = [
    LadoReferencia::Esquerdo,
    LadoReferencia::Centro,
    LadoReferencia::Direito,
];
/// Raio do dedo (mm) para o traço estar junto da parede.
const RAIO: f64 = 312.0;

/// Uma parede de 4000 mm, de (0, 0) a (4000, 0), no lado `lado`.
fn muro(lado: LadoReferencia) -> (Cena, Id<Parede>) {
    let mut c = cena();
    let id = parede(&mut c, pt(0.0, 0.0), pt(4000.0, 0.0), lado);
    (c, id)
}

/// Meia elipse de (`de`, 0) a (`ate`, 0), com a altura `altura` (negativa, do outro lado da parede). A elipse
/// fica entre as duas pontas no eixo da parede, como um arco de porta desenhado com o dedo.
fn arco(de: f64, ate: f64, altura: f64, passos: usize) -> Vec<PontoPlanta> {
    let (meio, raio_x) = ((de + ate) / 2.0, (ate - de) / 2.0);
    (0..=passos)
        .map(|i| {
            let t = std::f64::consts::PI * i as f64 / passos as f64;
            pt(meio - raio_x * t.cos(), altura * t.sin())
        })
        .collect()
}

/// Retângulo de (`de`, 0) a (`ate`, `altura`), com a primeira ponta na parede.
fn retangulo(de: f64, ate: f64, altura: f64) -> Vec<PontoPlanta> {
    vec![pt(de, 0.0), pt(de, altura), pt(ate, altura), pt(ate, 0.0)]
}

fn abertura_de(c: &Cena, id: Id<Abertura>) -> &Abertura {
    c.projeto.aberturas().obter(id).expect("abertura gravada")
}

/// O exemplo de Felipe (29/12/2026): parede de (0, 0) a (4000, 0), traço de (1000, 0) a (2210, 30), raio 312 e
/// janela de 1200 mm. A extensão é 1210, arredondada a 1200, e o centro é 1605: a posição (a borda da esquerda)
/// é 1005, com 1 mm de folga pelo arredondamento.
#[test]
fn exemplo_do_contrato_janela_de_1200_na_posicao_1005() {
    let (mut c, parede_id) = muro(LadoReferencia::Centro);
    let (id, _) = inserir_pelo_arraste(
        &mut c.projeto,
        c.nivel,
        &[pt(1000.0, 0.0), pt(2210.0, 30.0)],
        RAIO,
        &ModeloDeAbertura::janela(),
        Fase::Existente,
    )
    .expect("janela");
    let a = abertura_de(&c, id);
    assert_eq!(a.parede, parede_id);
    assert_eq!(a.tipo, TipoAbertura::Janela);
    assert_eq!(a.largura, 1200.0);
    assert!((a.posicao - 1005.0).abs() <= 1.0, "posição {}", a.posicao);
    assert_eq!(a.sentido, None);
}

/// O mesmo traço feito ao contrário (de (2210, 30) a (1000, 0)) dá a mesma janela.
#[test]
fn traco_ao_contrario_da_a_mesma_janela() {
    let mut posicoes = Vec::new();
    for pontos in [
        vec![pt(1000.0, 0.0), pt(2210.0, 30.0)],
        vec![pt(2210.0, 30.0), pt(1000.0, 0.0)],
    ] {
        let (mut c, _) = muro(LadoReferencia::Centro);
        let (id, _) = inserir_pelo_arraste(
            &mut c.projeto,
            c.nivel,
            &pontos,
            RAIO,
            &ModeloDeAbertura::janela(),
            Fase::Existente,
        )
        .expect("janela");
        let a = abertura_de(&c, id);
        assert_eq!(a.largura, 1200.0);
        posicoes.push(a.posicao);
    }
    assert!((posicoes[0] - posicoes[1]).abs() <= 1e-6, "{posicoes:?}");
}

/// Porta: a dobradiça fica do lado em que o traço começou, nos dois sentidos do traço e nos três lados de
/// referência. A folha abre para o lado do arco (`altura` > 0 é o lado +d da parede); `abre_para_referencia`
/// vale quando esse lado é o da referência. Conta feita à mão: com `Direito`, a referência é -n, e cada
/// sentido inverte a dobradiça e a folha.
#[test]
fn porta_tem_dobradica_no_comeco_do_traco_nos_dois_sentidos_e_nos_tres_lados() {
    let casos = [
        // (lado, o traço começa no fim (2000), a folha abre para +d, dobradiça, abre para a referência)
        (
            LadoReferencia::Esquerdo,
            false,
            true,
            LadoPorta::Direita,
            true,
        ),
        (
            LadoReferencia::Esquerdo,
            false,
            false,
            LadoPorta::Direita,
            false,
        ),
        (
            LadoReferencia::Esquerdo,
            true,
            true,
            LadoPorta::Esquerda,
            true,
        ),
        (
            LadoReferencia::Esquerdo,
            true,
            false,
            LadoPorta::Esquerda,
            false,
        ),
        (
            LadoReferencia::Centro,
            false,
            true,
            LadoPorta::Direita,
            true,
        ),
        (
            LadoReferencia::Centro,
            false,
            false,
            LadoPorta::Direita,
            false,
        ),
        (
            LadoReferencia::Centro,
            true,
            true,
            LadoPorta::Esquerda,
            true,
        ),
        (
            LadoReferencia::Centro,
            true,
            false,
            LadoPorta::Esquerda,
            false,
        ),
        (
            LadoReferencia::Direito,
            false,
            true,
            LadoPorta::Esquerda,
            false,
        ),
        (
            LadoReferencia::Direito,
            false,
            false,
            LadoPorta::Esquerda,
            true,
        ),
        (
            LadoReferencia::Direito,
            true,
            true,
            LadoPorta::Direita,
            false,
        ),
        (
            LadoReferencia::Direito,
            true,
            false,
            LadoPorta::Direita,
            true,
        ),
    ];
    for (lado, comeca_no_fim, para_mais, dobradica, abre_ref) in casos {
        let (mut c, _) = muro(lado);
        let (de, ate) = if comeca_no_fim {
            (2000.0, 1000.0)
        } else {
            (1000.0, 2000.0)
        };
        let altura = if para_mais { 1080.0 } else { -1080.0 };
        let (id, _) = inserir_pelo_arraste(
            &mut c.projeto,
            c.nivel,
            &arco(de, ate, altura, 60),
            RAIO,
            &ModeloDeAbertura::porta(),
            Fase::Existente,
        )
        .expect("porta");
        let a = abertura_de(&c, id);
        assert_eq!(a.tipo, TipoAbertura::Porta, "{lado:?}");
        let sentido = a.sentido.expect("porta tem sentido");
        let caso = format!("{lado:?}, começa no fim {comeca_no_fim}, folha para +d {para_mais}");
        assert_eq!(sentido.dobradica, dobradica, "{caso}");
        assert_eq!(sentido.abre_para_referencia, abre_ref, "{caso}");
    }
}

/// Arco para cada lado: a folha abre para o lado em que o arco está (o +d com altura positiva, o -d com negativa).
#[test]
fn arco_para_cada_lado_abre_a_folha_para_aquele_lado() {
    for lado in LADOS {
        for altura in [1080.0, -1080.0] {
            let (mut c, _) = muro(lado);
            let (id, _) = inserir_pelo_arraste(
                &mut c.projeto,
                c.nivel,
                &arco(1000.0, 2000.0, altura, 60),
                RAIO,
                &ModeloDeAbertura::porta(),
                Fase::Existente,
            )
            .expect("porta");
            let sentido = abertura_de(&c, id).sentido.expect("porta tem sentido");
            // A referência é +n para Esquerdo e Centro, e -n para Direito: abre_para_referencia diz se a folha
            // abre para o lado da referência.
            let referencia_positiva = lado != LadoReferencia::Direito;
            let para_mais = sentido.abre_para_referencia == referencia_positiva;
            assert_eq!(para_mais, altura > 0.0, "{lado:?}, altura {altura}");
        }
    }
}

/// Reta, arco e retângulo de 1000 mm ao longo com 1080 de altura dão a mesma largura: 1000.
#[test]
fn arco_e_retangulo_de_1000_com_1080_dao_a_largura_da_reta() {
    let formas = [
        ("reta", vec![pt(1000.0, 0.0), pt(2000.0, 0.0)]),
        ("arco", arco(1000.0, 2000.0, 1080.0, 60)),
        ("retângulo", retangulo(1000.0, 2000.0, 1080.0)),
    ];
    for (nome, traco) in formas {
        let (mut c, _) = muro(LadoReferencia::Centro);
        let (id, _) = inserir_pelo_arraste(
            &mut c.projeto,
            c.nivel,
            &traco,
            RAIO,
            &ModeloDeAbertura::janela(),
            Fase::Existente,
        )
        .expect(nome);
        assert_eq!(abertura_de(&c, id).largura, 1000.0, "{nome}");
    }
}

/// Dois pontos, um de cada lado da parede, em linha reta: a largura é a do modelo, centrada no cruzamento
/// (1600 mm; a janela de 1200 mm começa em 1000).
#[test]
fn dois_pontos_cruzando_a_parede_dao_a_largura_do_modelo_no_cruzamento() {
    let (mut c, _) = muro(LadoReferencia::Centro);
    let (id, _) = inserir_pelo_arraste(
        &mut c.projeto,
        c.nivel,
        &[pt(1600.0, -200.0), pt(1600.0, 200.0)],
        RAIO,
        &ModeloDeAbertura::janela(),
        Fase::Existente,
    )
    .expect("janela");
    let a = abertura_de(&c, id);
    assert_eq!(a.largura, 1200.0);
    assert!((a.posicao - 1000.0).abs() <= 1.0, "posição {}", a.posicao);
}

/// Extensão de 299 mm usa a largura do modelo (1200); de 300 mm dá 300.
#[test]
fn extensao_de_299_usa_a_largura_do_modelo_e_300_da_300() {
    for (fim_x, esperada) in [(1299.0, 1200.0), (1300.0, 300.0)] {
        let (mut c, _) = muro(LadoReferencia::Centro);
        let (id, _) = inserir_pelo_arraste(
            &mut c.projeto,
            c.nivel,
            &[pt(1000.0, 0.0), pt(fim_x, 0.0)],
            RAIO,
            &ModeloDeAbertura::janela(),
            Fase::Existente,
        )
        .expect("janela");
        assert_eq!(abertura_de(&c, id).largura, esperada, "fim em {fim_x}");
    }
}

/// Traço no canto de duas paredes: a de maior extensão ganha. A parede A vai de (0, 0) a (4000, 0); a B, de
/// (4000, 0) a (4000, 3000). O traço desce pela B de y 100 a 1500 (1400 mm); na A ele só encosta no canto.
#[test]
fn traco_no_canto_escolhe_a_parede_de_maior_extensao() {
    let mut c = cena();
    let _a = parede(
        &mut c,
        pt(0.0, 0.0),
        pt(4000.0, 0.0),
        LadoReferencia::Centro,
    );
    let b = parede(
        &mut c,
        pt(4000.0, 0.0),
        pt(4000.0, 3000.0),
        LadoReferencia::Centro,
    );
    let (id, _) = inserir_pelo_arraste(
        &mut c.projeto,
        c.nivel,
        &[pt(3990.0, 100.0), pt(3990.0, 1500.0)],
        RAIO,
        &ModeloDeAbertura::janela(),
        Fase::Existente,
    )
    .expect("janela");
    let a = abertura_de(&c, id);
    assert_eq!(a.parede, b);
    assert_eq!(a.largura, 1400.0);
}

/// Longe de tudo, lista vazia, um ponto só, NaN e raio 0 dão erro com a mensagem de toque, sem mudar o projeto.
#[test]
fn longe_de_tudo_e_entrada_ruim_dao_erro_sem_mudar_o_projeto() {
    let (mut c, _) = muro(LadoReferencia::Centro);
    let antes = c.projeto.clone();
    let casos: Vec<(Vec<PontoPlanta>, f64)> = vec![
        (vec![pt(10000.0, 10000.0), pt(10100.0, 10000.0)], RAIO),
        (vec![], RAIO),
        (vec![pt(1000.0, 0.0)], RAIO),
        (vec![pt(f64::NAN, 0.0), pt(1000.0, 0.0)], RAIO),
        (vec![pt(1000.0, 0.0), pt(1500.0, 0.0)], 0.0),
        (vec![pt(1000.0, 0.0), pt(1500.0, 0.0)], f64::NAN),
    ];
    for (pontos, raio) in casos {
        let r = inserir_pelo_arraste(
            &mut c.projeto,
            c.nivel,
            &pontos,
            raio,
            &ModeloDeAbertura::janela(),
            Fase::Existente,
        );
        assert_eq!(
            r.err().as_deref(),
            Some("Toque sobre uma parede."),
            "{pontos:?}, raio {raio}"
        );
        assert_eq!(c.projeto, antes, "{pontos:?}, raio {raio}");
    }
}

/// Abertura maior que o trecho da parede: recusa e o projeto fica igual. A parede tem 1000 mm; a janela tem 1200.
#[test]
fn abertura_maior_que_o_trecho_recusa_sem_mudar() {
    let mut c = cena();
    parede(
        &mut c,
        pt(0.0, 0.0),
        pt(1000.0, 0.0),
        LadoReferencia::Centro,
    );
    let antes = c.projeto.clone();
    let r = inserir_pelo_arraste(
        &mut c.projeto,
        c.nivel,
        &[pt(400.0, 0.0), pt(600.0, 0.0)],
        RAIO,
        &ModeloDeAbertura::janela(),
        Fase::Existente,
    );
    assert!(r.is_err());
    assert_eq!(c.projeto, antes);
}

/// Sobre uma porta existente (de 1000 a 1800), a janela de 1200 que o traço pede não pode sobrepor: ou vai para a
/// folga ao lado (a partir de 1800) ou recusa, sem mudar o projeto.
#[test]
fn sobre_porta_existente_vai_para_a_folga_ou_recusa_sem_sobrepor() {
    let (mut c, id_parede) = muro(LadoReferencia::Centro);
    abertura(&mut c, id_parede, TipoAbertura::Porta, 1000.0, 800.0);
    let antes = c.projeto.clone();
    let r = inserir_pelo_arraste(
        &mut c.projeto,
        c.nivel,
        &[pt(1000.0, 0.0), pt(2210.0, 30.0)],
        RAIO,
        &ModeloDeAbertura::janela(),
        Fase::Existente,
    );
    match r {
        Ok((id, _)) => {
            let nova = abertura_de(&c, id);
            let (ini, fim) = (nova.posicao, nova.posicao + nova.largura);
            assert!(
                ini >= 1800.0 || fim <= 1000.0,
                "sobrepõe a porta: {ini} a {fim}"
            );
        }
        Err(_) => assert_eq!(c.projeto, antes),
    }
}

/// Desfazer a porta do arraste devolve o projeto igual ao de antes.
#[test]
fn um_passo_de_desfazer_devolve_o_projeto() {
    let (mut c, _) = muro(LadoReferencia::Centro);
    let antes = c.projeto.clone();
    let (_, reg) = inserir_pelo_arraste(
        &mut c.projeto,
        c.nivel,
        &arco(1000.0, 2000.0, 1080.0, 60),
        RAIO,
        &ModeloDeAbertura::porta(),
        Fase::Existente,
    )
    .expect("porta");
    assert_ne!(c.projeto, antes);
    let mut historico = Historico::novo(10);
    historico.registrar(reg);
    historico.desfazer(&mut c.projeto).expect("desfazer");
    assert_eq!(c.projeto, antes);
}

/// Vão pelo arraste: sai como vão, sem sentido de porta.
#[test]
fn vao_funciona() {
    let (mut c, _) = muro(LadoReferencia::Centro);
    let (id, _) = inserir_pelo_arraste(
        &mut c.projeto,
        c.nivel,
        &[pt(1000.0, 0.0), pt(2210.0, 30.0)],
        RAIO,
        &ModeloDeAbertura::vao(),
        Fase::Existente,
    )
    .expect("vão");
    let a = abertura_de(&c, id);
    assert_eq!(a.tipo, TipoAbertura::Vao);
    assert_eq!(a.largura, 1200.0);
    assert_eq!(a.sentido, None);
}
