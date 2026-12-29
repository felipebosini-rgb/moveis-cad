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

/// Sobre uma porta existente (de 1000 a 1800), a janela de 1200 que o traço pede vai para a folga ao lado: começa
/// em 1800, a folga livre mais perto do centro do traço (1605).
#[test]
fn sobre_porta_existente_vai_para_a_folga_ao_lado() {
    let (mut c, id_parede) = muro(LadoReferencia::Centro);
    abertura(&mut c, id_parede, TipoAbertura::Porta, 1000.0, 800.0);
    let (id, _) = inserir_pelo_arraste(
        &mut c.projeto,
        c.nivel,
        &[pt(1000.0, 0.0), pt(2210.0, 30.0)],
        RAIO,
        &ModeloDeAbertura::janela(),
        Fase::Existente,
    )
    .expect("janela na folga");
    let nova = abertura_de(&c, id);
    assert_eq!(nova.largura, 1200.0);
    assert!(
        (nova.posicao - 1800.0).abs() <= 1.0,
        "posição {}",
        nova.posicao
    );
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

/// Parede A, de (0, 0) a (4000, 0), e B, de (4000, 0) a (4000, 3000), as duas no lado Centro. Devolve os ids (A, B).
fn canto() -> (Cena, Id<Parede>, Id<Parede>) {
    let mut c = cena();
    let a = parede(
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
    (c, a, b)
}

/// O ponto do eixo da parede a `s` mm do início, no mundo.
fn ponto_no_eixo(w: &Parede, s: f64) -> PontoPlanta {
    let (dx, dy) = (w.fim.x - w.inicio.x, w.fim.y - w.inicio.y);
    let c = dx.hypot(dy);
    pt(w.inicio.x + dx / c * s, w.inicio.y + dy / c * s)
}

/// A parede da abertura gravada.
fn parede_da(c: &Cena, id: Id<Abertura>) -> &Parede {
    let a = abertura_de(c, id);
    c.projeto
        .paredes()
        .obter(a.parede)
        .expect("parede da abertura")
}

/// O centro da abertura, no mundo (mm).
fn centro_no_mundo(c: &Cena, id: Id<Abertura>) -> PontoPlanta {
    let a = abertura_de(c, id);
    ponto_no_eixo(parede_da(c, id), a.posicao + a.largura / 2.0)
}

/// A dobradiça da porta, no mundo (mm): a ponta da folha do lado da dobradiça (ver `sentido_da_porta`).
fn dobradica_no_mundo(c: &Cena, id: Id<Abertura>) -> PontoPlanta {
    let a = abertura_de(c, id);
    let w = parede_da(c, id);
    let sentido = a.sentido.expect("porta tem sentido");
    let ref_positiva = w.lado_referencia != LadoReferencia::Direito;
    let no_fim = (sentido.dobradica == LadoPorta::Esquerda) == ref_positiva;
    let s = if no_fim {
        a.posicao + a.largura
    } else {
        a.posicao
    };
    ponto_no_eixo(w, s)
}

fn perto(p: PontoPlanta, q: PontoPlanta, tolerancia: f64) -> bool {
    (p.x - q.x).hypot(p.y - q.y) <= tolerancia
}

/// Símbolo de porta com a dobradiça no canto: a folha de (3850, 0) a (3850, 850) e um arco de (3850, 850) até
/// (3050, 0), com o raio caindo de 850 a 800.
fn simbolo_no_canto() -> Vec<PontoPlanta> {
    let mut pontos = vec![pt(3850.0, 0.0), pt(3850.0, 850.0)];
    let passos = 60;
    for i in 1..=passos {
        let t = std::f64::consts::FRAC_PI_2 * (1.0 + i as f64 / passos as f64);
        let r = 850.0 - 50.0 * i as f64 / passos as f64;
        pontos.push(pt(3850.0 + r * t.cos(), r * t.sin()));
    }
    pontos
}

/// Quarto de círculo de (`cx`, 900) até (`cx` + 900, 0), com centro em (`cx`, 0).
fn quarto_de_circulo(cx: f64) -> Vec<PontoPlanta> {
    (0..=60)
        .map(|i| {
            let t = std::f64::consts::FRAC_PI_2 * (1.0 - i as f64 / 60.0);
            pt(cx + 900.0 * t.cos(), 900.0 * t.sin())
        })
        .collect()
}

/// Retângulo fechado de `de` a `ate` em x, com `meia` de altura para cada lado de y = 0.
fn retangulo_fechado(de: f64, ate: f64, meia: f64) -> Vec<PontoPlanta> {
    vec![
        pt(de, -meia),
        pt(ate, -meia),
        pt(ate, meia),
        pt(de, meia),
        pt(de, -meia),
    ]
}

/// Ponto de um traço feito na parede normal (de (0, 0) a (4000, 0)), girado para a parede de `angulo` graus.
fn girado(p: PontoPlanta, angulo: f64) -> PontoPlanta {
    let (sen, cos) = angulo.to_radians().sin_cos();
    pt(p.x * cos - p.y * sen, p.x * sen + p.y * cos)
}

/// (F) Meia elipse de (3000, 0) a (3800, 0), altura 1080: a porta é de 800 na A, no meio do arco (centro 3400).
#[test]
fn meia_elipse_longa_de_800_na_parede_de_800() {
    let (mut c, a, _) = canto();
    let (id, _) = inserir_pelo_arraste(
        &mut c.projeto,
        c.nivel,
        &arco(3000.0, 3800.0, 1080.0, 60),
        RAIO,
        &ModeloDeAbertura::porta(),
        Fase::Existente,
    )
    .expect("porta");
    let ab = abertura_de(&c, id);
    assert_eq!(ab.parede, a);
    assert_eq!(ab.largura, 800.0);
    assert!((ab.posicao - 3000.0).abs() <= 1.0, "posição {}", ab.posicao);
}

/// (F) Símbolo com a dobradiça no canto: a porta é da A, e a dobradiça fica na ponta de (3850, 0). O traço na
/// ordem inversa dá a mesma dobradiça.
#[test]
fn simbolo_com_dobradica_no_canto_nos_dois_sentidos() {
    let ida = simbolo_no_canto();
    let volta: Vec<PontoPlanta> = ida.iter().rev().copied().collect();
    for pontos in [ida, volta] {
        let (mut c, a, _) = canto();
        let (id, _) = inserir_pelo_arraste(
            &mut c.projeto,
            c.nivel,
            &pontos,
            RAIO,
            &ModeloDeAbertura::porta(),
            Fase::Existente,
        )
        .expect("porta do símbolo");
        assert_eq!(abertura_de(&c, id).parede, a, "{pontos:?}");
        assert_eq!(abertura_de(&c, id).largura, 800.0);
        let dobradica = dobradica_no_mundo(&c, id);
        assert!(
            perto(dobradica, pt(3850.0, 0.0), 1.0),
            "dobradiça em {dobradica:?}"
        );
    }
}

/// Traço de (3700, -200) a (3700, 200), no canto: é a parede A (a B fica a 225 mm, e o traço é perpendicular a
/// ela), e a largura é a do modelo (800 para a porta).
#[test]
fn traco_curto_perpendicular_usa_a_largura_do_modelo() {
    let (mut c, a, _) = canto();
    let (id, _) = inserir_pelo_arraste(
        &mut c.projeto,
        c.nivel,
        &[pt(3700.0, -200.0), pt(3700.0, 200.0)],
        RAIO,
        &ModeloDeAbertura::porta(),
        Fase::Existente,
    )
    .expect("porta");
    assert_eq!(abertura_de(&c, id).parede, a);
    assert_eq!(abertura_de(&c, id).largura, 800.0);
}

/// (F) Quarto de círculo de (1000, 900) até (1900, 0), centro (1000, 0): porta de 900 na posição 1000, dobradiça
/// do lado de 1000. E o mesmo junto do canto, de (2900, 900) até (3800, 0): na A, posição 2900.
#[test]
fn quarto_de_circulo_com_dobradica_e_junto_do_canto() {
    let (mut c, _) = muro(LadoReferencia::Centro);
    let (id, _) = inserir_pelo_arraste(
        &mut c.projeto,
        c.nivel,
        &quarto_de_circulo(1000.0),
        RAIO,
        &ModeloDeAbertura::porta(),
        Fase::Existente,
    )
    .expect("porta do quarto de círculo");
    let ab = abertura_de(&c, id);
    assert_eq!(ab.largura, 900.0);
    assert!((ab.posicao - 1000.0).abs() <= 1.0, "posição {}", ab.posicao);
    assert!(perto(dobradica_no_mundo(&c, id), pt(1000.0, 0.0), 1.0));

    let (mut c, a, _) = canto();
    let (id, _) = inserir_pelo_arraste(
        &mut c.projeto,
        c.nivel,
        &quarto_de_circulo(2900.0),
        RAIO,
        &ModeloDeAbertura::porta(),
        Fase::Existente,
    )
    .expect("porta junto do canto");
    let ab = abertura_de(&c, id);
    assert_eq!(ab.parede, a);
    assert_eq!(ab.largura, 900.0);
    assert!((ab.posicao - 2900.0).abs() <= 1.0, "posição {}", ab.posicao);
}

/// (F) Duas perpendiculares com eixos a 1050 (x = 1000 e x = 2050): entre as faces sobram 900 mm. A janela de eixo
/// a eixo, de (1000, 0) a (2050, 0), é na A, com 900 de largura e começa na face da esquerda (1075).
#[test]
fn parede_com_900_livres_entre_perpendiculares_cabe_a_janela() {
    let (mut c, a) = muro(LadoReferencia::Centro);
    parede(
        &mut c,
        pt(1000.0, 0.0),
        pt(1000.0, 2000.0),
        LadoReferencia::Centro,
    );
    parede(
        &mut c,
        pt(2050.0, 0.0),
        pt(2050.0, 2000.0),
        LadoReferencia::Centro,
    );
    let (id, _) = inserir_pelo_arraste(
        &mut c.projeto,
        c.nivel,
        &[pt(1000.0, 0.0), pt(2050.0, 0.0)],
        RAIO,
        &ModeloDeAbertura::janela(),
        Fase::Existente,
    )
    .expect("janela entre as perpendiculares");
    let ab = abertura_de(&c, id);
    assert_eq!(ab.parede, a);
    assert_eq!(ab.largura, 900.0);
    assert!((ab.posicao - 1075.0).abs() <= 1.0, "posição {}", ab.posicao);
}

/// (F) Divisória em T em s = 2000 na A; a janela pedida de 1000 a 2600 fica do lado da divisória. O recorte vai de
/// 1000 à face da divisória (1925). A regra 3 arredonda o recorte de 925 mm para 950 (925 / 50 = 18,5, para cima),
/// e a janela centrada no recorte encosta na face: começa em 975 e termina em 1925. O contrato dizia "posição 1000",
/// que só sai com largura de 925 (fora do passo de 50 mm): conferido o que a regra escrita dá.
#[test]
fn divisoria_em_t_corta_a_janela_na_face() {
    let (mut c, a) = muro(LadoReferencia::Centro);
    parede(
        &mut c,
        pt(2000.0, 0.0),
        pt(2000.0, 1500.0),
        LadoReferencia::Centro,
    );
    let (id, _) = inserir_pelo_arraste(
        &mut c.projeto,
        c.nivel,
        &[pt(1000.0, 0.0), pt(2600.0, 0.0)],
        RAIO,
        &ModeloDeAbertura::janela(),
        Fase::Existente,
    )
    .expect("janela até a divisória");
    let ab = abertura_de(&c, id);
    assert_eq!(ab.parede, a);
    assert_eq!(ab.largura, 950.0);
    assert!((ab.posicao - 975.0).abs() <= 1.0, "posição {}", ab.posicao);
    assert!(
        (ab.posicao + ab.largura - 1925.0).abs() <= 1.0,
        "fim {}",
        ab.posicao + ab.largura
    );
}

/// Reta de (3000, 10) a (4200, -15), que passa da ponta da parede: a folha abre para o lado de referência, nos três
/// lados de referência.
#[test]
fn reta_que_passa_da_ponta_abre_para_o_lado_de_referencia() {
    for lado in LADOS {
        let (mut c, _) = muro(lado);
        let (id, _) = inserir_pelo_arraste(
            &mut c.projeto,
            c.nivel,
            &[pt(3000.0, 10.0), pt(4200.0, -15.0)],
            RAIO,
            &ModeloDeAbertura::porta(),
            Fase::Existente,
        )
        .expect("porta");
        let sentido = abertura_de(&c, id).sentido.expect("porta tem sentido");
        assert!(sentido.abre_para_referencia, "{lado:?}");
    }
}

/// (F) Retângulo fechado de 900 x 980 centrado na A, junto do canto (x de 2800 a 3700): janela de 900 na A.
#[test]
fn retangulo_fechado_junto_do_canto_vai_para_a_parede_que_ele_atravessa() {
    let (mut c, a, _) = canto();
    let (id, _) = inserir_pelo_arraste(
        &mut c.projeto,
        c.nivel,
        &retangulo_fechado(2800.0, 3700.0, 490.0),
        RAIO,
        &ModeloDeAbertura::janela(),
        Fase::Existente,
    )
    .expect("janela do retângulo");
    let ab = abertura_de(&c, id);
    assert_eq!(ab.parede, a);
    assert_eq!(ab.largura, 900.0);
}

/// (F) A parede invertida (fim e início trocados) e a parede a 30 graus dão a mesma abertura no mundo que a parede
/// normal, girada junto: o mesmo centro, a mesma largura e, na porta, a mesma dobradiça.
#[test]
fn parede_invertida_e_a_30_graus_dao_a_mesma_abertura_no_mundo() {
    let traco_janela = [pt(1000.0, 0.0), pt(2210.0, 0.0)];
    let arco_porta = arco(1000.0, 2000.0, 1080.0, 60);
    // Abre a parede de (`ini`, `fim`) e grava o traço (girado por `rotacao` graus) como janela ou porta.
    let no_mundo = |pontos: &[PontoPlanta],
                    ini: PontoPlanta,
                    fim: PontoPlanta,
                    modelo: ModeloDeAbertura,
                    rotacao: f64| {
        let mut c = cena();
        parede(&mut c, ini, fim, LadoReferencia::Centro);
        let traco: Vec<PontoPlanta> = pontos.iter().map(|p| girado(*p, rotacao)).collect();
        let (id, _) = inserir_pelo_arraste(
            &mut c.projeto,
            c.nivel,
            &traco,
            RAIO,
            &modelo,
            Fase::Existente,
        )
        .expect("abertura");
        let dobradica = (modelo.tipo == TipoAbertura::Porta).then(|| dobradica_no_mundo(&c, id));
        (
            centro_no_mundo(&c, id),
            abertura_de(&c, id).largura,
            dobradica,
        )
    };
    let referencia = |pontos: &[PontoPlanta], modelo: ModeloDeAbertura| {
        no_mundo(pontos, pt(0.0, 0.0), pt(4000.0, 0.0), modelo, 0.0)
    };
    let (centro0, largura0, _) = referencia(&traco_janela, ModeloDeAbertura::janela());
    let (_, _, dobradica0) = referencia(&arco_porta, ModeloDeAbertura::porta());
    let dobradica0 = dobradica0.expect("porta");
    let casos = [
        ("invertida", (pt(4000.0, 0.0), pt(0.0, 0.0)), 0.0),
        (
            "30 graus",
            (pt(0.0, 0.0), girado(pt(4000.0, 0.0), 30.0)),
            30.0,
        ),
    ];
    for (rotulo, (ini, fim), rotacao) in casos {
        let (centro, largura, _) =
            no_mundo(&traco_janela, ini, fim, ModeloDeAbertura::janela(), rotacao);
        assert_eq!(largura, largura0, "{rotulo}");
        let esperado = girado(centro0, rotacao);
        assert!(
            perto(centro, esperado, 1.0),
            "{rotulo}: centro {centro:?} contra {esperado:?}"
        );
        let (_, _, dobradica) = no_mundo(&arco_porta, ini, fim, ModeloDeAbertura::porta(), rotacao);
        let dobradica = dobradica.expect("porta");
        let esperada = girado(dobradica0, rotacao);
        assert!(
            perto(dobradica, esperada, 1.0),
            "{rotulo}: dobradiça {dobradica:?} contra {esperada:?}"
        );
    }
}

/// (F) Fatia fechada no canto: a folha de (3850, 0) a (3850, 850), o arco até (3050, 0) e a volta a (3850, 0). Não
/// atravessa parede nenhuma; o empate é pela distância média das amostras perto, e a A ganha. Porta de 800 na A.
#[test]
fn fatia_fechada_no_canto_vai_para_a_a() {
    let mut fatia = simbolo_no_canto();
    fatia.push(pt(3850.0, 0.0));
    let (mut c, a, _) = canto();
    let (id, _) = inserir_pelo_arraste(
        &mut c.projeto,
        c.nivel,
        &fatia,
        RAIO,
        &ModeloDeAbertura::porta(),
        Fase::Existente,
    )
    .expect("porta da fatia");
    assert_eq!(abertura_de(&c, id).parede, a);
    assert_eq!(abertura_de(&c, id).largura, 800.0);
}

/// (F) Retângulo apoiado na A, de x 2900 a 3800 e y 0 a 1080, fechado e perto do canto: porta de 900 na A.
#[test]
fn retangulo_apoiado_fechado_vai_para_a_a() {
    let apoiado = vec![
        pt(2900.0, 0.0),
        pt(3800.0, 0.0),
        pt(3800.0, 1080.0),
        pt(2900.0, 1080.0),
        pt(2900.0, 0.0),
    ];
    let (mut c, a, _) = canto();
    let (id, _) = inserir_pelo_arraste(
        &mut c.projeto,
        c.nivel,
        &apoiado,
        RAIO,
        &ModeloDeAbertura::porta(),
        Fase::Existente,
    )
    .expect("porta do retângulo apoiado");
    assert_eq!(abertura_de(&c, id).parede, a);
    assert_eq!(abertura_de(&c, id).largura, 900.0);
}

/// (F) Retângulo mal fechado, centrado na A: começa em (3850, 490), dá a volta (x de 2950 a 3850, y de -490 a 490)
/// e termina em (3850, 140). As pontas estão a 350 mm, mais que o raio, mas menos de D / 3 (D, a diagonal da caixa,
/// passa de 1300): é fechado,
/// atravessa a A, e a porta é de 900 na A.
#[test]
fn retangulo_mal_fechado_centrado_na_a_vai_para_a_a() {
    let mal_fechado = vec![
        pt(3850.0, 490.0),
        pt(2950.0, 490.0),
        pt(2950.0, -490.0),
        pt(3850.0, -490.0),
        pt(3850.0, 140.0),
    ];
    let (mut c, a, _) = canto();
    let (id, _) = inserir_pelo_arraste(
        &mut c.projeto,
        c.nivel,
        &mal_fechado,
        RAIO,
        &ModeloDeAbertura::porta(),
        Fase::Existente,
    )
    .expect("porta do retângulo mal fechado");
    assert_eq!(abertura_de(&c, id).parede, a);
    assert_eq!(abertura_de(&c, id).largura, 900.0);
}

/// (F) Aberturas vizinhas: porta de 1000 a 1800 e janela de 2650 a 3850. O arraste de 1800 a 2700 cobre 900 da folga
/// de 1800 a 2650 (850, 94% do traço): recorta a ela. Largura 850, posição 1800.
#[test]
fn arraste_recorta_a_folga_livre_entre_as_aberturas() {
    let (mut c, id_parede) = muro(LadoReferencia::Centro);
    abertura(&mut c, id_parede, TipoAbertura::Porta, 1000.0, 800.0);
    abertura(&mut c, id_parede, TipoAbertura::Janela, 2650.0, 1200.0);
    let (id, _) = inserir_pelo_arraste(
        &mut c.projeto,
        c.nivel,
        &[pt(1800.0, 0.0), pt(2700.0, 0.0)],
        RAIO,
        &ModeloDeAbertura::porta(),
        Fase::Existente,
    )
    .expect("porta na folga");
    let nova = abertura_de(&c, id);
    assert_eq!(nova.largura, 850.0);
    assert!(
        (nova.posicao - 1800.0).abs() <= 1.0,
        "posição {}",
        nova.posicao
    );
}

/// (F) Aberturas vizinhas: o traço de 1100 a 3700 cobre as duas aberturas e nenhuma folga cobre 75% dele. A janela
/// de 2600 não cabe em folga nenhuma: recusa com "Não há espaço livre nesse trecho da parede.", e o projeto não muda.
#[test]
fn arraste_sobre_as_duas_aberturas_recusa_sem_mudar() {
    let (mut c, id_parede) = muro(LadoReferencia::Centro);
    abertura(&mut c, id_parede, TipoAbertura::Porta, 1000.0, 800.0);
    abertura(&mut c, id_parede, TipoAbertura::Janela, 2650.0, 1200.0);
    let antes = c.projeto.clone();
    let r = inserir_pelo_arraste(
        &mut c.projeto,
        c.nivel,
        &[pt(1100.0, 0.0), pt(3700.0, 0.0)],
        RAIO,
        &ModeloDeAbertura::janela(),
        Fase::Existente,
    );
    assert_eq!(
        r.err().as_deref(),
        Some("Não há espaço livre nesse trecho da parede.")
    );
    assert_eq!(c.projeto, antes);
}

/// (F) Aberturas vizinhas: traço de 1000 a 1800, que é a porta existente. A folga que cabe mais perto (de 200 a
/// 1000) não toca o traço, e a de 1800 a 2650 também não: recusa com a mensagem de espaço livre, sem mudar.
#[test]
fn arraste_sem_sobreposicao_com_o_traco_recusa_sem_mudar() {
    let (mut c, id_parede) = muro(LadoReferencia::Centro);
    abertura(&mut c, id_parede, TipoAbertura::Porta, 1000.0, 800.0);
    abertura(&mut c, id_parede, TipoAbertura::Janela, 2650.0, 1200.0);
    let antes = c.projeto.clone();
    let r = inserir_pelo_arraste(
        &mut c.projeto,
        c.nivel,
        &[pt(1000.0, 0.0), pt(1800.0, 0.0)],
        RAIO,
        &ModeloDeAbertura::porta(),
        Fase::Existente,
    );
    assert_eq!(
        r.err().as_deref(),
        Some("Não há espaço livre nesse trecho da parede.")
    );
    assert_eq!(c.projeto, antes);
}

/// (F) Arrasto de 900 mm entre duas perpendiculares a 1050 (x = 1000 e x = 2050) em uma parede a 30 graus: o vão é
/// de 900, e não de 850 por causa do arredondamento de um espaço livre de 899,999…
#[test]
fn vao_de_900_entre_perpendiculares_a_30_graus_da_900() {
    let mut c = cena();
    let a = parede(
        &mut c,
        pt(0.0, 0.0),
        girado(pt(4000.0, 0.0), 30.0),
        LadoReferencia::Centro,
    );
    parede(
        &mut c,
        girado(pt(1000.0, 0.0), 30.0),
        girado(pt(1000.0, 2000.0), 30.0),
        LadoReferencia::Centro,
    );
    parede(
        &mut c,
        girado(pt(2050.0, 0.0), 30.0),
        girado(pt(2050.0, 2000.0), 30.0),
        LadoReferencia::Centro,
    );
    let (id, _) = inserir_pelo_arraste(
        &mut c.projeto,
        c.nivel,
        &[girado(pt(1000.0, 0.0), 30.0), girado(pt(2050.0, 0.0), 30.0)],
        RAIO,
        &ModeloDeAbertura::vao(),
        Fase::Existente,
    )
    .expect("vão entre as perpendiculares");
    assert_eq!(abertura_de(&c, id).parede, a);
    assert_eq!(abertura_de(&c, id).largura, 900.0);
}

/// (F) U reto: sobe 1080 de (1000, 0) a (1000, 1080), atravessa até (2000, 1080) e desce até (2000, 0). A ponta da
/// folha é a de cima (ela está a 1080), mas a aresta de cima inteira (de 1000 a 2000) está nas duas faixas de ponta:
/// não está numa faixa só, então a dobradiça é onde o traço começou, em 1000.
#[test]
fn u_reto_tem_dobradica_onde_o_traco_comeca() {
    let (mut c, _) = muro(LadoReferencia::Centro);
    let u = vec![
        pt(1000.0, 0.0),
        pt(1000.0, 1080.0),
        pt(2000.0, 1080.0),
        pt(2000.0, 0.0),
    ];
    let (id, _) = inserir_pelo_arraste(
        &mut c.projeto,
        c.nivel,
        &u,
        RAIO,
        &ModeloDeAbertura::porta(),
        Fase::Existente,
    )
    .expect("porta do U");
    assert!(perto(dobradica_no_mundo(&c, id), pt(1000.0, 0.0), 1.0));
}

/// (F) Traço fechado que atravessa a parede escolhida: abre para o lado de referência, mesmo com o retângulo
/// deslocado 5 mm para cada lado de referência.
#[test]
fn fechado_que_atravessa_abre_para_o_lado_de_referencia() {
    for lado in LADOS {
        let (mut c, _) = muro(lado);
        let deslocado = vec![
            pt(2800.0, -485.0),
            pt(3700.0, -485.0),
            pt(3700.0, 495.0),
            pt(2800.0, 495.0),
            pt(2800.0, -485.0),
        ];
        let (id, _) = inserir_pelo_arraste(
            &mut c.projeto,
            c.nivel,
            &deslocado,
            RAIO,
            &ModeloDeAbertura::porta(),
            Fase::Existente,
        )
        .expect("porta do retângulo");
        let sentido = abertura_de(&c, id).sentido.expect("porta tem sentido");
        assert!(sentido.abre_para_referencia, "{lado:?}");
    }
}

/// Traço com tremor do dedo, determinado: cada segmento de `pontos` vira `por_segmento` amostras (interpoladas),
/// e cada amostra (inclusive as pontas) sai de ±19 mm em x e em y. Gerador congruente simples, sem dependência.
fn tremido(pontos: &[PontoPlanta], por_segmento: usize) -> Vec<PontoPlanta> {
    let mut estado: u64 = 0x2545_F491_4F6C_DD1D;
    let mut ruido = move || {
        estado = estado
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (estado >> 11) as f64 / (1_u64 << 53) as f64 * 38.0 - 19.0
    };
    let mut saida = Vec::new();
    for p in pontos.windows(2) {
        for i in 0..por_segmento {
            let t = i as f64 / por_segmento as f64;
            let (x, y) = (
                p[0].x + (p[1].x - p[0].x) * t,
                p[0].y + (p[1].y - p[0].y) * t,
            );
            saida.push(pt(x + ruido(), y + ruido()));
        }
    }
    let ultimo = pontos[pontos.len() - 1];
    saida.push(pt(ultimo.x + ruido(), ultimo.y + ruido()));
    saida
}

/// (F) Meia elipse de 800 por 1080 junto da B, na A, com 301 amostras e tremor de ±19 mm: é traço aberto, e a
/// porta é de 800 (tolerância 50) na parede A.
#[test]
fn meia_elipse_com_tremor_continua_aberta_e_vai_para_a_a() {
    let (mut c, a, _) = canto();
    let pontos = tremido(&arco(3100.0, 3900.0, 1080.0, 60), 5);
    assert_eq!(pontos.len(), 301);
    let (id, _) = inserir_pelo_arraste(
        &mut c.projeto,
        c.nivel,
        &pontos,
        RAIO,
        &ModeloDeAbertura::porta(),
        Fase::Existente,
    )
    .expect("porta com tremor");
    let ab = abertura_de(&c, id);
    assert_eq!(ab.parede, a);
    assert!((ab.largura - 800.0).abs() <= 50.0, "largura {}", ab.largura);
}

/// (F) O retângulo mal fechado centrado na A (2950 a 3850, de y -490 a 490, pontas em 3850, 490 e 140), com
/// 301 amostras e o mesmo tremor de ±19 mm: vai para a A, com largura de 900 (tolerância 50).
#[test]
fn retangulo_mal_fechado_com_tremor_vai_para_a_a() {
    let mal_fechado = vec![
        pt(3850.0, 490.0),
        pt(2950.0, 490.0),
        pt(2950.0, -490.0),
        pt(3850.0, -490.0),
        pt(3850.0, 140.0),
    ];
    let (mut c, a, _) = canto();
    let pontos = tremido(&mal_fechado, 75);
    assert_eq!(pontos.len(), 301);
    let (id, _) = inserir_pelo_arraste(
        &mut c.projeto,
        c.nivel,
        &pontos,
        RAIO,
        &ModeloDeAbertura::porta(),
        Fase::Existente,
    )
    .expect("porta do retângulo com tremor");
    let ab = abertura_de(&c, id);
    assert_eq!(ab.parede, a);
    assert!((ab.largura - 900.0).abs() <= 50.0, "largura {}", ab.largura);
}

/// Sala do navegador: paredes em x = 1961 e x = -2033, y = -1483 e y = 1518. Meia elipse de 800 ao longo da
/// parede da direita (de y -1300 a -500) e 1080 para dentro da sala, com 301 amostras e tremor de ±19 mm.
fn sala_de_canto() -> (Cena, Id<Parede>) {
    let mut c = cena();
    let direita = parede(
        &mut c,
        pt(1961.0, -1483.0),
        pt(1961.0, 1518.0),
        LadoReferencia::Centro,
    );
    parede(
        &mut c,
        pt(-2033.0, 1518.0),
        pt(-2033.0, -1483.0),
        LadoReferencia::Centro,
    );
    parede(
        &mut c,
        pt(-2033.0, -1483.0),
        pt(1961.0, -1483.0),
        LadoReferencia::Centro,
    );
    parede(
        &mut c,
        pt(1961.0, 1518.0),
        pt(-2033.0, 1518.0),
        LadoReferencia::Centro,
    );
    (c, direita)
}

/// (F) A meia elipse de 800 por 1080 junto do canto da sala do navegador, com tremor, vai para a parede da direita
/// e a porta é de 800 (tolerância 50). É o caso que o navegador mostrou indo para a parede de baixo.
#[test]
fn meia_elipse_de_canto_com_tremor_vai_para_a_parede_da_direita() {
    let (mut c, direita) = sala_de_canto();
    let meio = (-1300.0 + -500.0) / 2.0;
    let contorno: Vec<PontoPlanta> = (0..=60)
        .map(|i| {
            let f = std::f64::consts::PI * i as f64 / 60.0;
            pt(1961.0 - 1080.0 * f.sin(), meio - 400.0 * f.cos())
        })
        .collect();
    let pontos = tremido(&contorno, 5);
    assert_eq!(pontos.len(), 301);
    let (id, _) = inserir_pelo_arraste(
        &mut c.projeto,
        c.nivel,
        &pontos,
        RAIO,
        &ModeloDeAbertura::porta(),
        Fase::Existente,
    )
    .expect("porta do arco de canto com tremor");
    let ab = abertura_de(&c, id);
    assert_eq!(ab.parede, direita, "parede {:?}", ab.parede);
    assert!((ab.largura - 800.0).abs() <= 50.0, "largura {}", ab.largura);
}

/// (F) Retângulo fechado de x 3000 a 4100 e y -490 a 490, no canto: atravessa a A e a B. Entre as duas atravessadas,
/// vence a de maior extensão (a A, de 3000 a 4000 no traço): janela de 950 na A (o trecho da A vai até a face da B,
/// em 3925, e 925 arredonda para 950).
#[test]
fn retangulo_que_atravessa_a_a_e_a_b_vai_para_a_a_pela_extensao() {
    let (mut c, a, _) = canto();
    let (id, _) = inserir_pelo_arraste(
        &mut c.projeto,
        c.nivel,
        &retangulo_fechado(3000.0, 4100.0, 490.0),
        RAIO,
        &ModeloDeAbertura::janela(),
        Fase::Existente,
    )
    .expect("janela do retângulo entre as duas paredes");
    let ab = abertura_de(&c, id);
    assert_eq!(ab.parede, a);
    assert_eq!(ab.largura, 950.0);
}

/// (F) Divisória em T em x = 2000 (de y 0 a 1500), e retângulo fechado de x 1200 a 2100 e y -490 a 490: atravessa a
/// A e a divisória, e a extensão na A (900) passa da extensão na divisória. Vai para a A.
#[test]
fn retangulo_que_atravessa_a_a_e_a_divisoria_vai_para_a_a() {
    let (mut c, a) = muro(LadoReferencia::Centro);
    parede(
        &mut c,
        pt(2000.0, 0.0),
        pt(2000.0, 1500.0),
        LadoReferencia::Centro,
    );
    let (id, _) = inserir_pelo_arraste(
        &mut c.projeto,
        c.nivel,
        &retangulo_fechado(1200.0, 2100.0, 490.0),
        RAIO,
        &ModeloDeAbertura::janela(),
        Fase::Existente,
    )
    .expect("janela do retângulo na divisória em T");
    assert_eq!(abertura_de(&c, id).parede, a);
}

/// (F) Porta, retângulo fechado de x 1000 a 1900 e y -80 a 1080, numa parede de referência do lado oposto ao
/// desenho (Direito, -n). Os dois lados saem de 5 e de 1005 mm: não estão quase iguais, então a folha abre para o
/// lado do desenho (abre_para_referencia é falso).
#[test]
fn fechado_com_lados_desiguais_abre_para_o_lado_do_desenho() {
    let (mut c, _) = muro(LadoReferencia::Direito);
    let retangulo = vec![
        pt(1000.0, -80.0),
        pt(1000.0, 1080.0),
        pt(1900.0, 1080.0),
        pt(1900.0, -80.0),
        pt(1000.0, -80.0),
    ];
    let (id, _) = inserir_pelo_arraste(
        &mut c.projeto,
        c.nivel,
        &retangulo,
        RAIO,
        &ModeloDeAbertura::porta(),
        Fase::Existente,
    )
    .expect("porta do retângulo que atravessa");
    let sentido = abertura_de(&c, id).sentido.expect("porta tem sentido");
    assert!(!sentido.abre_para_referencia);
}
