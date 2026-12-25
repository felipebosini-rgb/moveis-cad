//! Captura de pontos (`cad2d::captura`): os casos P1 a P6 da especificação de comportamento
//! (seção 12), cada tipo de captura, a regra de escolha da seção 6, camadas, blocos, entrada
//! hostil e uma propriedade contra uma conta de força bruta.
//!
//! Em todos os testes, salvo dito, 1 pixel = 1 unidade do desenho (`escala = 1.0`).

use cad2d::captura::{
    ATRASO_DE_AQUISICAO_MS, Captura, Consulta, EntradaDePontos, FonteDeCaptura, Grade,
    MAXIMO_DE_ADQUIRIDOS, ModosDeEntrada, Passe, RAIO_MAXIMO_PX, RAIO_MINIMO_PX, RAIO_PADRAO_PX,
    RAIO_PARADO_PX, Rastreio, TETO_DE_PECAS, TipoCaptura, TiposLigados, raio_valido,
};
use cad2d::documento::{
    Arco, Bloco, Camada, Circulo, Cota, Documento2D, Entidade2D, Forma2D, Insercao, Linha,
    Polilinha, Ponto2D, PontoCad, Solido, Texto, Vetor3D,
};
use cad2d::exibicao::{Exibicao, OpcoesExibicao};
use cad2d::selecao::Cenario;
use proptest::prelude::*;

fn pt(x: f64, y: f64) -> Ponto2D {
    Ponto2D::novo(x, y)
}

fn linha(x1: f64, y1: f64, x2: f64, y2: f64) -> Entidade2D {
    Entidade2D::nova(Forma2D::Linha(Linha {
        inicio: Vetor3D::novo(x1, y1, 0.0),
        fim: Vetor3D::novo(x2, y2, 0.0),
    }))
}

fn linha_na(camada: &str, x1: f64, y1: f64, x2: f64, y2: f64) -> Entidade2D {
    let mut e = linha(x1, y1, x2, y2);
    e.comuns.camada = camada.into();
    e
}

fn circulo(cx: f64, cy: f64, r: f64) -> Entidade2D {
    Entidade2D::nova(Forma2D::Circulo(Circulo {
        centro: Vetor3D::novo(cx, cy, 0.0),
        raio: r,
    }))
}

fn arco(cx: f64, cy: f64, r: f64, ini: f64, fim: f64) -> Entidade2D {
    Entidade2D::nova(Forma2D::Arco(Arco {
        centro: Vetor3D::novo(cx, cy, 0.0),
        raio: r,
        angulo_inicio: ini,
        angulo_fim: fim,
    }))
}

fn ponto_cad(x: f64, y: f64) -> Entidade2D {
    Entidade2D::nova(Forma2D::Ponto(PontoCad {
        posicao: Vetor3D::novo(x, y, 0.0),
    }))
}

fn polilinha(vertices: &[(f64, f64, f64)], fechada: bool) -> Entidade2D {
    let mut p = Polilinha {
        fechada,
        ..Polilinha::default()
    };
    for &(x, y, b) in vertices {
        p.acrescentar(x, y, b);
    }
    Entidade2D::nova(Forma2D::Polilinha(p))
}

fn insercao(nome: &str, x: f64, y: f64, escala: f64, rotacao: f64) -> Entidade2D {
    Entidade2D::nova(Forma2D::Insercao(Insercao {
        nome_bloco: nome.into(),
        posicao: Vetor3D::novo(x, y, 0.0),
        escala: Vetor3D::novo(escala, escala, 1.0),
        rotacao,
        atributos: vec![],
    }))
}

fn doc_com(entidades: Vec<Entidade2D>) -> Documento2D {
    let mut d = Documento2D::novo();
    d.modelo = entidades;
    d
}

fn camada(nome: &str, ligada: bool, congelada: bool, travada: bool) -> Camada {
    let mut c = Camada::nova(nome);
    c.ligada = ligada;
    c.congelada = congelada;
    c.travada = travada;
    c
}

fn consulta(x: f64, y: f64) -> Consulta {
    Consulta::nova(pt(x, y), 1.0)
}

fn so(tipos: &[TipoCaptura]) -> TiposLigados {
    TiposLigados::de(tipos)
}

fn perto(a: Ponto2D, x: f64, y: f64) {
    assert!(
        (a.x - x).abs() < 1e-6 && (a.y - y).abs() < 1e-6,
        "esperado ({x}, {y}), veio ({}, {})",
        a.x,
        a.y
    );
}

// ---------------------------------------------------------------------------------------
// Casos P1 a P6 da especificação
// ---------------------------------------------------------------------------------------

/// P1: duas linhas que se cruzam em (50,50), uma delas termina em (50,50); cursor a 1 pixel:
/// captura "ponta", não "interseção".
#[test]
fn caso_p1_ponta_em_cima_de_intersecao_vence() {
    let horizontal = linha(0.0, 50.0, 120.0, 50.0);
    let vertical = linha(50.0, 50.0, 50.0, 100.0);
    let (ih, iv) = (horizontal.id, vertical.id);
    let d = doc_com(vec![horizontal, vertical]);
    let f = FonteDeCaptura::do_modelo(&d);
    // 1 pixel de (50, 50).
    let c = f.capturar(&consulta(50.6, 50.8)).expect("capturou");
    assert_eq!(c.tipo, TipoCaptura::Ponta);
    perto(c.ponto, 50.0, 50.0);
    assert_eq!(c.entidade, Some(iv));
    // Os dois estavam lá: sem a ponta, sobra a interseção, com as duas entidades.
    let so_int = so(&[TipoCaptura::Intersecao]);
    let c = f
        .capturar(&consulta(50.6, 50.8).com_tipos(so_int))
        .expect("interseção");
    assert_eq!(c.tipo, TipoCaptura::Intersecao);
    perto(c.ponto, 50.0, 50.0);
    let duas = [c.entidade, c.outra_entidade];
    assert!(duas.contains(&Some(ih)) && duas.contains(&Some(iv)));
}

/// P1, a mesma coisa com as duas linhas passando uma pela outra (nenhuma termina ali) e a
/// ponta de uma terceira linha ao lado: a interseção vale quando não há ponta no mesmo lugar.
#[test]
fn caso_p1_sem_ponta_a_intersecao_aparece() {
    let d = doc_com(vec![
        linha(0.0, 0.0, 100.0, 100.0),
        linha(0.0, 100.0, 100.0, 0.0),
    ]);
    let f = FonteDeCaptura::do_modelo(&d);
    let c = f.capturar(&consulta(51.0, 49.0)).expect("capturou");
    assert_eq!(c.tipo, TipoCaptura::Intersecao);
    perto(c.ponto, 50.0, 50.0);
    // O meio das duas linhas também é (50, 50): a ordem clássica põe a interseção antes do meio.
    assert!(c.distancia_px < 3.0);
}

/// P2: círculo de raio 10 em (0,0), centro e quadrante ligados; cursor perto de (10,0): captura
/// o quadrante (10,0), não o centro.
#[test]
fn caso_p2_o_centro_nao_esconde_o_quadrante() {
    let c = circulo(0.0, 0.0, 10.0);
    let id = c.id;
    let d = doc_com(vec![c]);
    let f = FonteDeCaptura::do_modelo(&d);
    let ligados = so(&[TipoCaptura::Centro, TipoCaptura::Quadrante]);
    let q = |x: f64, y: f64, escala: f64| {
        f.capturar(
            &Consulta::nova(pt(x, y), escala)
                .com_tipos(ligados)
                .com_raio_px(RAIO_MAXIMO_PX),
        )
    };
    // 1 unidade por pixel: o centro está a 10 px, o quadrante a ~1 px.
    let c = q(10.8, 0.5, 1.0).expect("capturou");
    assert_eq!(c.tipo, TipoCaptura::Quadrante);
    perto(c.ponto, 10.0, 0.0);
    assert_eq!(c.entidade, Some(id));
    // Afastado (0,1 unidade por pixel), o centro nem está no raio.
    assert_eq!(q(10.08, 0.05, 0.1).unwrap().tipo, TipoCaptura::Quadrante);
    // Círculo minúsculo na tela (1 px de raio): centro e quadrante a menos de 2 px um do outro,
    // e vale a distância, não a prioridade do centro.
    let c = q(10.0, 0.0, 10.0).expect("capturou");
    assert_eq!(c.tipo, TipoCaptura::Quadrante);
    // Cursor no centro: o centro.
    let c = q(0.3, -0.2, 1.0).expect("capturou");
    assert_eq!(c.tipo, TipoCaptura::Centro);
    perto(c.ponto, 0.0, 0.0);
    // Os quatro quadrantes.
    for (x, y) in [(0.0, 10.0), (-10.0, 0.0), (0.0, -10.0)] {
        let c = q(x + 0.5, y + 0.5, 1.0).unwrap();
        assert_eq!(c.tipo, TipoCaptura::Quadrante);
        perto(c.ponto, x, y);
    }
}

/// P3: "mais próximo" e "ponta" ligados; cursor a 15 px de uma ponta e sobre a linha: captura a
/// ponta.
#[test]
fn caso_p3_mais_proximo_nao_esconde_a_ponta() {
    let l = linha(0.0, 0.0, 300.0, 0.0);
    let d = doc_com(vec![l]);
    let f = FonteDeCaptura::do_modelo(&d);
    let q = Consulta::nova(pt(15.0, 0.0), 1.0)
        .com_tipos(so(&[TipoCaptura::Ponta, TipoCaptura::MaisProximo]));
    let c = f.capturar(&q).expect("capturou");
    assert_eq!(c.tipo, TipoCaptura::Ponta);
    perto(c.ponto, 0.0, 0.0);
    assert!((c.distancia_px - 15.0).abs() < 1e-9);
    // Sem nenhum ponto discreto no raio, o "mais próximo" aparece.
    let q = Consulta::nova(pt(100.0, 0.0), 1.0)
        .com_tipos(so(&[TipoCaptura::Ponta, TipoCaptura::MaisProximo]));
    let c = f.capturar(&q).expect("capturou");
    assert_eq!(c.tipo, TipoCaptura::MaisProximo);
    perto(c.ponto, 100.0, 0.0);
}

/// P4: ponta a 30 px do cursor, raio de captura 25 px: nada é capturado.
#[test]
fn caso_p4_ponta_alem_do_raio_nao_captura() {
    let d = doc_com(vec![linha(0.0, 0.0, 500.0, 0.0)]);
    let f = FonteDeCaptura::do_modelo(&d);
    let q = Consulta::nova(pt(30.0, 0.0), 1.0).com_raio_px(25.0);
    assert!(f.capturar(&q).is_none());
    // Com o raio de 40 px, sim.
    let c = f.capturar(&q.com_raio_px(40.0)).expect("capturou");
    assert_eq!(c.tipo, TipoCaptura::Ponta);
    // O raio é em pixels: a 2 unidades por pixel, 30 unidades são 15 px.
    let q = Consulta::nova(pt(30.0, 0.0), 2.0).com_raio_px(25.0);
    assert_eq!(f.capturar(&q).unwrap().tipo, TipoCaptura::Ponta);
    // Na borda do raio (25 px exatos) ainda captura; um pouco além, não.
    assert!(f.capturar(&consulta(25.0, 0.0)).is_some());
    assert!(f.capturar(&consulta(25.01, 0.0)).is_none());
}

/// P5: digitar MID num pedido de ponto e clicar numa linha de (0,0) a (100,0) dá (50,0), e a
/// próxima captura volta às regras normais.
#[test]
fn caso_p5_passe_mid_vale_so_para_o_proximo_clique() {
    let d = doc_com(vec![linha(0.0, 0.0, 100.0, 0.0)]);
    let f = FonteDeCaptura::do_modelo(&d);
    let mut entrada = EntradaDePontos::default();
    // Sem o "meio" entre os ligados, para o passe fazer diferença.
    entrada.definir_tipo(TipoCaptura::Meio, false);
    assert!(
        f.capturar(&entrada.consulta(pt(52.0, 3.0), 1.0, None))
            .is_none()
    );

    let passe = entrada.digitar_passe("mid").expect("MID vale");
    assert_eq!(passe, Passe::Tipos(so(&[TipoCaptura::Meio])));
    // A prévia (o mouse andando) não gasta o passe.
    assert!(
        entrada
            .capturar_previa(&f, pt(52.0, 3.0), 1.0, None)
            .is_some()
    );
    assert!(entrada.passe().is_some());
    let clique = entrada.clicar(&f, pt(52.0, 3.0), 1.0, None);
    perto(clique.ponto, 50.0, 0.0);
    assert_eq!(clique.captura.unwrap().tipo, TipoCaptura::Meio);
    // O passe sumiu: o clique seguinte, no mesmo lugar, volta às regras normais.
    assert!(entrada.passe().is_none());
    let clique = entrada.clicar(&f, pt(52.0, 3.0), 1.0, None);
    assert!(clique.captura.is_none());
    perto(clique.ponto, 52.0, 3.0);
}

/// P5, os outros passes: o passe manda sobre o F3 desligado; `NON` desliga só um clique; o passe
/// que não acha nada também é gasto; vários juntos; sigla ruim.
#[test]
fn caso_p5_outros_passes() {
    let d = doc_com(vec![linha(0.0, 0.0, 100.0, 0.0)]);
    let f = FonteDeCaptura::do_modelo(&d);

    // F3 desligado: sem captura permanente; o passe vale mesmo assim, uma vez.
    let mut e = EntradaDePontos::default();
    e.modos.alternar_captura_permanente();
    assert!(e.clicar(&f, pt(1.0, 1.0), 1.0, None).captura.is_none());
    e.digitar_passe("END").unwrap();
    let c = e.clicar(&f, pt(1.0, 1.0), 1.0, None).captura.unwrap();
    assert_eq!(c.tipo, TipoCaptura::Ponta);
    assert!(e.clicar(&f, pt(1.0, 1.0), 1.0, None).captura.is_none());

    // NON: nenhuma captura para o próximo clique; depois volta.
    let mut e = EntradaDePontos::default();
    assert_eq!(e.digitar_passe("NON"), Ok(Passe::Nenhum));
    let c = e.clicar(&f, pt(1.0, 1.0), 1.0, None);
    assert!(c.captura.is_none());
    perto(c.ponto, 1.0, 1.0);
    let c = e.clicar(&f, pt(1.0, 1.0), 1.0, None);
    assert_eq!(c.captura.unwrap().tipo, TipoCaptura::Ponta);

    // Passe que não acha nada: gasto do mesmo jeito.
    let mut e = EntradaDePontos::default();
    e.digitar_passe("CEN").unwrap();
    assert!(e.clicar(&f, pt(1.0, 1.0), 1.0, None).captura.is_none());
    assert_eq!(
        e.clicar(&f, pt(1.0, 1.0), 1.0, None).captura.unwrap().tipo,
        TipoCaptura::Ponta
    );

    // Várias siglas, as 13 da especificação, e erros.
    for s in [
        "END", "MID", "CEN", "INT", "PER", "TAN", "NEA", "QUA", "NOD", "INS", "EXT", "PAR", "APP",
    ] {
        let p = Passe::de_texto(s).unwrap_or_else(|e| panic!("{s}: {e}"));
        assert!(matches!(p, Passe::Tipos(t) if t.quantidade() == 1), "{s}");
    }
    assert_eq!(
        Passe::de_texto(" end , Mid "),
        Ok(Passe::Tipos(so(&[TipoCaptura::Ponta, TipoCaptura::Meio])))
    );
    assert!(Passe::de_texto("").is_err());
    assert!(Passe::de_texto("XYZ").is_err());
    assert!(Passe::de_texto("END,XYZ").is_err());
    assert!(Passe::de_texto("NON,END").is_err());
    assert!(Passe::de_texto("END,,MID").is_err());
    assert!(
        Passe::de_texto("ENDX")
            .unwrap_err()
            .to_string()
            .contains("desconhecida")
    );
    // Esc cancela o passe.
    let mut e = EntradaDePontos::default();
    e.digitar_passe("END").unwrap();
    e.cancelar_passe();
    assert!(e.passe().is_none());
    // Passe com texto gigante: erro, sem estourar.
    assert!(Passe::de_texto(&"A".repeat(100_000)).is_err());
}

/// P6: ortogonal ligado, depois ligar polar: o ortogonal desliga (e ao contrário).
#[test]
fn caso_p6_ligar_polar_desliga_ortogonal() {
    let mut m = ModosDeEntrada::default();
    assert!(!m.ortogonal() && !m.polar());
    m.definir_ortogonal(true);
    assert!(m.ortogonal());
    m.definir_polar(true);
    assert!(
        m.polar() && !m.ortogonal(),
        "ligar o polar desliga o ortogonal"
    );
    m.definir_ortogonal(true);
    assert!(
        m.ortogonal() && !m.polar(),
        "ligar o ortogonal desliga o polar"
    );
    // F8 e F10.
    m.alternar_polar();
    assert!(m.polar() && !m.ortogonal());
    m.alternar_polar();
    assert!(!m.polar() && !m.ortogonal(), "desligar um não liga o outro");
    m.alternar_ortogonal();
    m.alternar_ortogonal();
    assert!(!m.ortogonal() && !m.polar());
    // Os outros modos são independentes.
    m.alternar_salto();
    m.alternar_grade_visivel();
    m.alternar_rastreamento();
    m.alternar_polar();
    assert!(m.salto() && m.grade_visivel && m.rastreamento && m.polar());
    assert!(m.captura_permanente, "F3 vem ligado de fábrica");
    m.alternar_captura_permanente();
    assert!(!m.captura_permanente);
}

// ---------------------------------------------------------------------------------------
// Modos: restrição do ponto
// ---------------------------------------------------------------------------------------

#[test]
fn ortogonal_polar_e_salto_restringem_o_ponto() {
    let base = Some(pt(10.0, 10.0));
    let mut m = ModosDeEntrada::default();
    // Sem modo: o cursor como está.
    assert_eq!(m.restringir(base, pt(33.0, 17.0)), pt(33.0, 17.0));
    // Ortogonal: o eixo de maior deslocamento.
    m.definir_ortogonal(true);
    assert_eq!(m.restringir(base, pt(33.0, 17.0)), pt(33.0, 10.0));
    assert_eq!(m.restringir(base, pt(12.0, 40.0)), pt(10.0, 40.0));
    // Sem ponto base, o ortogonal não tem o que restringir.
    assert_eq!(m.restringir(None, pt(33.0, 17.0)), pt(33.0, 17.0));
    // Polar de 45 graus: perto de 45 vai a 45; longe não mexe.
    m.definir_polar(true);
    m.incremento_polar = 45.0;
    let p = m.restringir(base, pt(10.0 + 30.0, 10.0 + 31.0));
    assert!((p.x - p.y).abs() < 1e-9, "{p:?}");
    let longe = pt(10.0 + 30.0, 10.0 + 12.0);
    assert_eq!(m.restringir(base, longe), longe);
    // Salto em passos de 5: arredonda, e vem antes da restrição.
    let mut m = ModosDeEntrada::default();
    m.passo = 5.0;
    m.definir_salto(true);
    assert_eq!(m.restringir(None, pt(12.4, 17.6)), pt(10.0, 20.0));
    m.definir_ortogonal(true);
    assert_eq!(
        m.restringir(Some(pt(10.0, 10.0)), pt(33.0, 12.4)),
        pt(35.0, 10.0)
    );
    // Hostis: cursor ou base com NaN não mexe, passo ruim não liga a grade.
    assert!(m.restringir(base, pt(f64::NAN, 1.0)).x.is_nan());
    assert_eq!(
        m.restringir(Some(pt(f64::NAN, 0.0)), pt(3.0, 4.0)),
        pt(5.0, 5.0)
    );
    m.passo = 0.0;
    assert!(m.grade().is_none());
    m.passo = f64::INFINITY;
    assert!(m.grade().is_none());
    m.passo = -3.0;
    assert!(m.grade().is_none());
}

#[test]
fn o_ponto_capturado_manda_sobre_ortogonal_e_salto() {
    let d = doc_com(vec![linha(0.0, 0.0, 100.0, 37.0)]);
    let f = FonteDeCaptura::do_modelo(&d);
    let mut e = EntradaDePontos::default();
    e.modos.definir_ortogonal(true);
    e.modos.definir_salto(true);
    e.modos.passo = 50.0;
    let c = e.clicar(&f, pt(98.0, 36.0), 1.0, Some(pt(0.0, 100.0)));
    assert_eq!(c.captura.unwrap().tipo, TipoCaptura::Ponta);
    perto(c.ponto, 100.0, 37.0);
    // Longe de tudo: salto e ortogonal.
    let c = e.clicar(&f, pt(260.0, 140.0), 1.0, Some(pt(0.0, 100.0)));
    assert!(c.captura.is_none());
    assert_eq!(c.ponto, pt(250.0, 100.0));
}

#[test]
fn raio_e_tipos_da_entrada() {
    let mut e = EntradaDePontos::default();
    assert_eq!(e.raio_px(), RAIO_PADRAO_PX);
    assert_eq!(RAIO_PADRAO_PX, 25.0);
    e.definir_raio_px(1.0);
    assert_eq!(e.raio_px(), RAIO_MINIMO_PX);
    e.definir_raio_px(1000.0);
    assert_eq!(e.raio_px(), RAIO_MAXIMO_PX);
    e.definir_raio_px(f64::NAN);
    assert_eq!(e.raio_px(), RAIO_PADRAO_PX);
    e.definir_raio_px(f64::NEG_INFINITY);
    assert_eq!(e.raio_px(), RAIO_PADRAO_PX);
    e.definir_raio_px(17.5);
    assert_eq!(e.raio_px(), 17.5);
    assert_eq!((RAIO_MINIMO_PX, RAIO_MAXIMO_PX), (4.0, 40.0));
    assert_eq!(raio_valido(f64::INFINITY), RAIO_PADRAO_PX);

    // De fábrica: ponta, meio, centro, nó, quadrante e interseção.
    let l = TiposLigados::padrao();
    for t in TipoCaptura::TODOS {
        let de_fabrica = matches!(
            t,
            TipoCaptura::Ponta
                | TipoCaptura::Meio
                | TipoCaptura::Centro
                | TipoCaptura::No
                | TipoCaptura::Quadrante
                | TipoCaptura::Intersecao
        );
        assert_eq!(l.contem(t), de_fabrica, "{t}");
    }
    assert_eq!(l.quantidade(), 6);
    assert_eq!(TiposLigados::todos().quantidade(), 15);
    assert_eq!(EntradaDePontos::default().ligados(), l);
    // F3 desligado: nenhum tipo vale, a menos que haja passe.
    let mut e = EntradaDePontos::default();
    e.modos.alternar_captura_permanente();
    assert!(e.tipos_efetivos().e_vazio());
    // O salto não vira tipo de captura: ele arredonda o cursor (`restringir`).
    e.modos.definir_salto(true);
    assert!(!e.tipos_efetivos().contem(TipoCaptura::Grade));
    // Siglas de ida e volta.
    for t in TipoCaptura::TODOS {
        if let Some(s) = t.sigla() {
            assert_eq!(TipoCaptura::de_sigla(s), Some(t));
        }
    }
    assert_eq!(TipoCaptura::Grade.sigla(), None);
    assert_eq!(TipoCaptura::Ponta.to_string(), "Ponta");
    // A ordem clássica é uma permutação.
    let mut ordens: Vec<u8> = TipoCaptura::TODOS
        .iter()
        .map(|t| t.ordem_classica())
        .collect();
    ordens.sort_unstable();
    assert_eq!(ordens, (0..15).collect::<Vec<u8>>());
}

// ---------------------------------------------------------------------------------------
// Cada tipo de captura
// ---------------------------------------------------------------------------------------

#[test]
fn ponta_e_meio_de_linha_arco_e_polilinha() {
    // Linha (0,0)-(100,0): pontas e meio.
    let d = doc_com(vec![linha(0.0, 0.0, 100.0, 0.0)]);
    let f = FonteDeCaptura::do_modelo(&d);
    perto(f.capturar(&consulta(99.0, 2.0)).unwrap().ponto, 100.0, 0.0);
    let c = f.capturar(&consulta(49.0, 2.0)).unwrap();
    assert_eq!(c.tipo, TipoCaptura::Meio);
    perto(c.ponto, 50.0, 0.0);

    // Arco de 0 a 90 graus, raio 10: pontas (10,0) e (0,10), meio a 45 graus, centro (0,0),
    // quadrantes só os das pontas (0 e 90).
    let d = doc_com(vec![arco(0.0, 0.0, 10.0, 0.0, 90.0)]);
    let f = FonteDeCaptura::do_modelo(&d);
    let r = 2f64.sqrt() * 5.0;
    let c = f.capturar(&consulta(r + 0.5, r + 0.5)).unwrap();
    assert_eq!(c.tipo, TipoCaptura::Meio);
    perto(c.ponto, r, r);
    let q = Consulta::nova(pt(-9.5, 0.0), 1.0)
        .com_tipos(so(&[TipoCaptura::Quadrante]))
        .com_raio_px(4.0);
    assert!(
        f.capturar(&q).is_none(),
        "o quadrante de 180 graus não está no arco"
    );
    // O arco que passa por 0 graus (de 350 a 10): quadrante a 0 graus.
    let d = doc_com(vec![arco(0.0, 0.0, 10.0, 350.0, 10.0)]);
    let f = FonteDeCaptura::do_modelo(&d);
    let q = Consulta::nova(pt(10.5, 0.5), 1.0).com_tipos(so(&[TipoCaptura::Quadrante]));
    perto(f.capturar(&q).unwrap().ponto, 10.0, 0.0);

    // Polilinha aberta de 3 vértices: 3 pontas, 2 meios.
    let d = doc_com(vec![polilinha(
        &[(0.0, 0.0, 0.0), (100.0, 0.0, 0.0), (100.0, 100.0, 0.0)],
        false,
    )]);
    let f = FonteDeCaptura::do_modelo(&d);
    let c = f.capturar(&consulta(101.0, 1.0)).unwrap();
    assert_eq!((c.tipo, c.ponto), (TipoCaptura::Ponta, pt(100.0, 0.0)));
    let c = f.capturar(&consulta(100.0, 51.0)).unwrap();
    assert_eq!((c.tipo, c.ponto), (TipoCaptura::Meio, pt(100.0, 50.0)));
    // Aberta: o trecho que fecharia não existe.
    assert!(f.capturar(&consulta(50.0, 50.0)).is_none());
    // Fechada: o trecho de (100,100) a (0,0) existe e tem meio em (50,50).
    let d = doc_com(vec![polilinha(
        &[(0.0, 0.0, 0.0), (100.0, 0.0, 0.0), (100.0, 100.0, 0.0)],
        true,
    )]);
    let f = FonteDeCaptura::do_modelo(&d);
    let q = consulta(51.0, 51.0).com_tipos(so(&[TipoCaptura::Meio]));
    perto(f.capturar(&q).unwrap().ponto, 50.0, 50.0);
}

#[test]
fn polilinha_com_bojo_vira_arco_com_centro_e_quadrante() {
    // De (0,0) a (20,0) com bojo 1 (semicírculo anti-horário): bojo para baixo, centro (10,0),
    // raio 10; o quadrante de 270 graus é (10,-10); o meio do arco é o mesmo ponto.
    let e = polilinha(&[(0.0, 0.0, 1.0), (20.0, 0.0, 0.0)], false);
    let id = e.id;
    let d = doc_com(vec![e]);
    let f = FonteDeCaptura::do_modelo(&d);
    let q = Consulta::nova(pt(10.0, 0.3), 1.0).com_tipos(so(&[TipoCaptura::Centro]));
    let c = f.capturar(&q).expect("centro do trecho em arco");
    perto(c.ponto, 10.0, 0.0);
    assert_eq!(c.entidade, Some(id));
    let q = Consulta::nova(pt(10.0, -9.0), 1.0).com_tipos(so(&[TipoCaptura::Meio]));
    perto(f.capturar(&q).unwrap().ponto, 10.0, -10.0);
    // Bojo negativo: para cima.
    let d = doc_com(vec![polilinha(
        &[(0.0, 0.0, -1.0), (20.0, 0.0, 0.0)],
        false,
    )]);
    let f = FonteDeCaptura::do_modelo(&d);
    let q = Consulta::nova(pt(10.0, 9.0), 1.0).com_tipos(so(&[TipoCaptura::Meio]));
    perto(f.capturar(&q).unwrap().ponto, 10.0, 10.0);
    // Bojo pequeno: o arco é raso, as pontas continuam as dos vértices.
    let d = doc_com(vec![polilinha(&[(0.0, 0.0, 0.1), (20.0, 0.0, 0.0)], false)]);
    let f = FonteDeCaptura::do_modelo(&d);
    let q = Consulta::nova(pt(20.2, 0.2), 1.0).com_tipos(so(&[TipoCaptura::Ponta]));
    perto(f.capturar(&q).unwrap().ponto, 20.0, 0.0);
}

#[test]
fn centro_geometrico_de_polilinha_fechada() {
    let g = so(&[TipoCaptura::CentroGeometrico]);
    // Retângulo 40 x 20 a partir de (10, 10): centro (30, 20).
    let e = polilinha(
        &[
            (10.0, 10.0, 0.0),
            (50.0, 10.0, 0.0),
            (50.0, 30.0, 0.0),
            (10.0, 30.0, 0.0),
        ],
        true,
    );
    let id = e.id;
    let d = doc_com(vec![e]);
    let f = FonteDeCaptura::do_modelo(&d);
    let c = f
        .capturar(&Consulta::nova(pt(31.0, 21.0), 1.0).com_tipos(g))
        .expect("centro geométrico");
    perto(c.ponto, 30.0, 20.0);
    assert_eq!(
        (c.tipo, c.entidade),
        (TipoCaptura::CentroGeometrico, Some(id))
    );
    // Aberta: sem centro geométrico. Percurso no sentido horário dá o mesmo ponto.
    let d = doc_com(vec![polilinha(
        &[
            (10.0, 10.0, 0.0),
            (50.0, 10.0, 0.0),
            (50.0, 30.0, 0.0),
            (10.0, 30.0, 0.0),
        ],
        false,
    )]);
    let f = FonteDeCaptura::do_modelo(&d);
    assert!(
        f.capturar(&Consulta::nova(pt(31.0, 21.0), 1.0).com_tipos(g))
            .is_none()
    );
    let d = doc_com(vec![polilinha(
        &[
            (10.0, 10.0, 0.0),
            (10.0, 30.0, 0.0),
            (50.0, 30.0, 0.0),
            (50.0, 10.0, 0.0),
        ],
        true,
    )]);
    let f = FonteDeCaptura::do_modelo(&d);
    perto(
        f.capturar(&Consulta::nova(pt(31.0, 21.0), 1.0).com_tipos(g))
            .unwrap()
            .ponto,
        30.0,
        20.0,
    );
    // Quadrado de lado 2 com um lado em semicírculo para fora (a direita, bojo +1 no sentido
    // anti-horário): área 4 + pi/2, centroide x = (4*1 + (pi/2)*(2 + 4/(3 pi))) / (4 + pi/2).
    let d = doc_com(vec![polilinha(
        &[
            (0.0, 0.0, 0.0),
            (2.0, 0.0, 1.0),
            (2.0, 2.0, 0.0),
            (0.0, 2.0, 0.0),
        ],
        true,
    )]);
    let f = FonteDeCaptura::do_modelo(&d);
    let pi = std::f64::consts::PI;
    let esperado_x = (4.0 + (pi / 2.0) * (2.0 + 4.0 / (3.0 * pi))) / (4.0 + pi / 2.0);
    let q = Consulta::nova(pt(esperado_x, 1.0), 1.0).com_tipos(g);
    let c = f.capturar(&q).expect("centro com bojo");
    assert!(
        (c.ponto.x - esperado_x).abs() < 1e-9,
        "{} x {esperado_x}",
        c.ponto.x
    );
    assert!((c.ponto.y - 1.0).abs() < 1e-9);
    // Degenerada (área zero): sem centro.
    let d = doc_com(vec![polilinha(
        &[(0.0, 0.0, 0.0), (10.0, 0.0, 0.0), (20.0, 0.0, 0.0)],
        true,
    )]);
    let f = FonteDeCaptura::do_modelo(&d);
    assert!(
        f.capturar(&Consulta::nova(pt(10.0, 0.0), 1.0).com_tipos(g))
            .is_none()
    );
}

#[test]
fn no_insercao_e_cota() {
    // Ponto: nó.
    let p = ponto_cad(5.0, 5.0);
    let idp = p.id;
    let d = doc_com(vec![p]);
    let f = FonteDeCaptura::do_modelo(&d);
    let c = f.capturar(&consulta(6.0, 6.0)).unwrap();
    assert_eq!(
        (c.tipo, c.ponto, c.entidade),
        (TipoCaptura::No, pt(5.0, 5.0), Some(idp))
    );

    // Texto: ponto de inserção.
    let t = Entidade2D::nova(Forma2D::Texto(Texto {
        posicao: Vetor3D::novo(40.0, 40.0, 0.0),
        valor: "abc".into(),
        ..Texto::default()
    }));
    let d = doc_com(vec![t]);
    let f = FonteDeCaptura::do_modelo(&d);
    let q = consulta(41.0, 41.0).com_tipos(so(&[TipoCaptura::Insercao]));
    assert_eq!(f.capturar(&q).unwrap().ponto, pt(40.0, 40.0));
    // Fora dos ligados de fábrica: não captura.
    assert!(f.capturar(&consulta(41.0, 41.0)).is_none());

    // Cota: pontos de definição como nó (mesmo sem bloco).
    let c = Cota {
        ponto13: Vetor3D::novo(0.0, 0.0, 0.0),
        ponto14: Vetor3D::novo(100.0, 0.0, 0.0),
        ponto_definicao: Vetor3D::novo(100.0, 20.0, 0.0),
        ..Cota::default()
    };
    let e = Entidade2D::nova(Forma2D::Cota(c));
    let id = e.id;
    let d = doc_com(vec![e]);
    let f = FonteDeCaptura::do_modelo(&d);
    let r = f.capturar(&consulta(99.0, 1.0)).unwrap();
    assert_eq!(
        (r.tipo, r.ponto, r.entidade),
        (TipoCaptura::No, pt(100.0, 0.0), Some(id))
    );
    let r = f.capturar(&consulta(101.0, 21.0)).unwrap();
    assert_eq!(r.ponto, pt(100.0, 20.0));
}

#[test]
fn solido_da_ponta_nos_cantos() {
    let s = Entidade2D::nova(Forma2D::Solido(Solido {
        cantos: [
            Vetor3D::novo(0.0, 0.0, 0.0),
            Vetor3D::novo(10.0, 0.0, 0.0),
            Vetor3D::novo(0.0, 10.0, 0.0),
            Vetor3D::novo(10.0, 10.0, 0.0),
        ],
    }));
    let d = doc_com(vec![s]);
    let f = FonteDeCaptura::do_modelo(&d);
    for (x, y) in [(0.0, 0.0), (10.0, 0.0), (0.0, 10.0), (10.0, 10.0)] {
        let c = f.capturar(&consulta(x + 1.0, y + 1.0)).unwrap();
        assert_eq!((c.tipo, c.ponto), (TipoCaptura::Ponta, pt(x, y)));
    }
}

#[test]
fn intersecao_de_linha_com_circulo_e_de_dois_arcos() {
    let l = linha(-30.0, 0.0, 30.0, 0.0);
    let c = circulo(0.0, 0.0, 10.0);
    let d = doc_com(vec![l, c]);
    let f = FonteDeCaptura::do_modelo(&d);
    let q = Consulta::nova(pt(10.5, 0.5), 1.0).com_tipos(so(&[TipoCaptura::Intersecao]));
    let r = f.capturar(&q).unwrap();
    assert_eq!(r.tipo, TipoCaptura::Intersecao);
    perto(r.ponto, 10.0, 0.0);
    assert!(r.entidade.is_some() && r.outra_entidade.is_some());
    // A linha que não alcança o círculo: sem interseção.
    let d = doc_com(vec![linha(-30.0, 0.0, 5.0, 0.0), circulo(0.0, 0.0, 10.0)]);
    let f = FonteDeCaptura::do_modelo(&d);
    // (A linha cruza o círculo em (-10, 0), longe do cursor; em (10, 0) ela não chega.)
    assert!(f.capturar(&q.com_raio_px(5.0)).is_none());
    // Dois círculos de raio 10 em (0,0) e (10,0): interseções em x = 5.
    let d = doc_com(vec![circulo(0.0, 0.0, 10.0), circulo(10.0, 0.0, 10.0)]);
    let f = FonteDeCaptura::do_modelo(&d);
    let q = Consulta::nova(pt(5.5, 8.5), 1.0).com_tipos(so(&[TipoCaptura::Intersecao]));
    perto(f.capturar(&q).unwrap().ponto, 5.0, 75f64.sqrt());
}

#[test]
fn polilinha_nao_tem_intersecao_nos_proprios_vertices() {
    // Os trechos de uma polilinha se tocam nos vértices; isso é ponta, não interseção.
    let d = doc_com(vec![polilinha(
        &[(0.0, 0.0, 0.0), (100.0, 0.0, 0.0), (100.0, 100.0, 0.0)],
        false,
    )]);
    let f = FonteDeCaptura::do_modelo(&d);
    let q = Consulta::nova(pt(100.0, 0.0), 1.0).com_tipos(so(&[TipoCaptura::Intersecao]));
    assert!(f.capturar(&q).is_none());
    // Mas uma polilinha que cruza a si mesma (um "8") tem interseção.
    let d = doc_com(vec![polilinha(
        &[
            (0.0, 0.0, 0.0),
            (100.0, 100.0, 0.0),
            (100.0, 0.0, 0.0),
            (0.0, 100.0, 0.0),
        ],
        false,
    )]);
    let f = FonteDeCaptura::do_modelo(&d);
    let q = Consulta::nova(pt(50.0, 51.0), 1.0).com_tipos(so(&[TipoCaptura::Intersecao]));
    let r = f.capturar(&q).expect("o cruzamento do 8");
    perto(r.ponto, 50.0, 50.0);
    assert_eq!(r.outra_entidade, None, "é a mesma entidade");
}

#[test]
fn perpendicular_e_tangente_partem_do_ponto_base() {
    let d = doc_com(vec![linha(0.0, 0.0, 100.0, 0.0), circulo(200.0, 0.0, 10.0)]);
    let f = FonteDeCaptura::do_modelo(&d);
    let base = pt(40.0, 60.0);
    // Perpendicular: o pé de (40, 60) na linha é (40, 0), mesmo com o cursor longe do pé (a
    // distância da escolha é a do cursor à linha).
    let q = Consulta::nova(pt(70.0, 3.0), 1.0)
        .com_tipos(so(&[TipoCaptura::Perpendicular]))
        .com_ponto_base(base);
    let r = f.capturar(&q).unwrap();
    assert_eq!(r.tipo, TipoCaptura::Perpendicular);
    perto(r.ponto, 40.0, 0.0);
    // Sem o ponto base, não há perpendicular.
    assert!(
        f.capturar(
            &Consulta::nova(pt(70.0, 3.0), 1.0).com_tipos(so(&[TipoCaptura::Perpendicular]))
        )
        .is_none()
    );
    // O pé fora do segmento: nada.
    let q = Consulta::nova(pt(70.0, 3.0), 1.0)
        .com_tipos(so(&[TipoCaptura::Perpendicular]))
        .com_ponto_base(pt(150.0, 60.0));
    assert!(f.capturar(&q).is_none());
    // Tangente desde (200, 40) ao círculo de raio 10 em (200, 0): pontos a y = 2,5 (r^2/d).
    let q = Consulta::nova(pt(209.0, 3.0), 1.0).with_tangente(pt(200.0, 40.0));
    let r = f.capturar(&q).unwrap();
    assert_eq!(r.tipo, TipoCaptura::Tangente);
    assert!((r.ponto.y - 2.5).abs() < 1e-9);
    assert!(((r.ponto.x - 200.0).abs() - (100.0f64 - 6.25).sqrt()).abs() < 1e-9);
}

trait ComTangente {
    fn with_tangente(self, base: Ponto2D) -> Self;
}
impl ComTangente for Consulta {
    fn with_tangente(self, base: Ponto2D) -> Self {
        self.com_tipos(so(&[TipoCaptura::Tangente]))
            .com_ponto_base(base)
    }
}

#[test]
fn mais_proximo_extensao_paralelo_e_aparente() {
    let d = doc_com(vec![linha(0.0, 0.0, 100.0, 0.0)]);
    let f = FonteDeCaptura::do_modelo(&d);
    // Mais próximo: o pé do cursor na linha.
    let q = Consulta::nova(pt(40.0, 7.0), 1.0).com_tipos(so(&[TipoCaptura::MaisProximo]));
    perto(f.capturar(&q).unwrap().ponto, 40.0, 0.0);
    // Extensão: além da ponta (100, 0), na direção da linha.
    let q = Consulta::nova(pt(130.0, 4.0), 1.0).com_tipos(so(&[TipoCaptura::Extensao]));
    let r = f.capturar(&q).unwrap();
    assert_eq!(r.tipo, TipoCaptura::Extensao);
    perto(r.ponto, 130.0, 0.0);
    // Do outro lado (antes de (0,0)) também; do lado de dentro da linha, não.
    let q = Consulta::nova(pt(-30.0, 4.0), 1.0).com_tipos(so(&[TipoCaptura::Extensao]));
    perto(f.capturar(&q).unwrap().ponto, -30.0, 0.0);
    let q = Consulta::nova(pt(50.0, 4.0), 1.0).com_tipos(so(&[TipoCaptura::Extensao]));
    assert!(f.capturar(&q).is_none());
    // Fora do raio da reta da extensão: nada.
    let q = Consulta::nova(pt(130.0, 40.0), 1.0).com_tipos(so(&[TipoCaptura::Extensao]));
    assert!(f.capturar(&q).is_none());
    // Paralelo: a paralela pelo ponto base (30, 50) à linha é y = 50.
    let q = Consulta::nova(pt(80.0, 52.0), 1.0)
        .com_tipos(so(&[TipoCaptura::Paralelo]))
        .com_ponto_base(pt(30.0, 50.0));
    let r = f.capturar(&q).unwrap();
    assert_eq!(r.tipo, TipoCaptura::Paralelo);
    perto(r.ponto, 80.0, 50.0);
    // Interseção aparente de duas linhas que não se encontram: o prolongamento delas.
    let d = doc_com(vec![
        linha(0.0, 0.0, 40.0, 0.0),
        linha(60.0, 20.0, 60.0, 80.0),
    ]);
    let f = FonteDeCaptura::do_modelo(&d);
    let q = Consulta::nova(pt(61.0, 1.0), 1.0).com_tipos(so(&[TipoCaptura::IntersecaoAparente]));
    let r = f.capturar(&q).unwrap();
    assert_eq!(r.tipo, TipoCaptura::IntersecaoAparente);
    perto(r.ponto, 60.0, 0.0);
    // A interseção de verdade não existe ali.
    let q = Consulta::nova(pt(61.0, 1.0), 1.0).com_tipos(so(&[TipoCaptura::Intersecao]));
    assert!(f.capturar(&q).is_none());
}

#[test]
fn extensao_de_arco_segue_o_circulo() {
    // Arco de 0 a 90 graus: a extensão da ponta final (0, 10) continua para 100, 110... graus.
    let d = doc_com(vec![arco(0.0, 0.0, 10.0, 0.0, 90.0)]);
    let f = FonteDeCaptura::do_modelo(&d);
    let ang = 120f64.to_radians();
    let q = Consulta::nova(pt(10.5 * ang.cos(), 10.5 * ang.sin()), 1.0)
        .com_tipos(so(&[TipoCaptura::Extensao]));
    let r = f.capturar(&q).expect("extensão do arco");
    perto(r.ponto, 10.0 * ang.cos(), 10.0 * ang.sin());
    // Dentro do arco: não é extensão.
    let ang = 45f64.to_radians();
    let q = Consulta::nova(pt(10.5 * ang.cos(), 10.5 * ang.sin()), 1.0)
        .com_tipos(so(&[TipoCaptura::Extensao]));
    assert!(f.capturar(&q).is_none());
}

#[test]
fn grade_so_com_o_salto_ligado() {
    let d = doc_com(vec![linha(0.0, 0.0, 1000.0, 0.0)]);
    let f = FonteDeCaptura::do_modelo(&d);
    let grade = Grade {
        origem: pt(0.0, 0.0),
        passo: 10.0,
    };
    let q = Consulta::nova(pt(203.0, 108.0), 1.0)
        .com_tipos(so(&[TipoCaptura::Grade]))
        .com_grade(grade);
    let r = f.capturar(&q).unwrap();
    assert_eq!(
        (r.tipo, r.ponto, r.entidade),
        (TipoCaptura::Grade, pt(200.0, 110.0), None)
    );
    // Fora do raio do ponto da grade (passo grande): nada.
    let q = Consulta::nova(pt(250.0, 250.0), 1.0)
        .com_tipos(so(&[TipoCaptura::Grade]))
        .com_grade(Grade {
            origem: pt(0.0, 0.0),
            passo: 1000.0,
        });
    assert!(f.capturar(&q).is_none());
    // Sem grade na consulta, o tipo não faz nada; passo ruim também.
    let q = Consulta::nova(pt(203.0, 108.0), 1.0).com_tipos(so(&[TipoCaptura::Grade]));
    assert!(f.capturar(&q).is_none());
    for passo in [0.0, -5.0, f64::NAN, f64::INFINITY] {
        let q = q.com_grade(Grade {
            origem: pt(0.0, 0.0),
            passo,
        });
        assert!(f.capturar(&q).is_none(), "passo {passo}");
    }
    // A grade é contínua: com uma ponta no raio, a ponta ganha.
    let q = Consulta::nova(pt(3.0, 4.0), 1.0)
        .com_tipos(so(&[TipoCaptura::Grade, TipoCaptura::Ponta]))
        .com_grade(grade);
    assert_eq!(f.capturar(&q).unwrap().tipo, TipoCaptura::Ponta);
}

// ---------------------------------------------------------------------------------------
// A regra de escolha
// ---------------------------------------------------------------------------------------

#[test]
fn empate_de_menos_de_2_px_usa_a_ordem_classica() {
    // Linha (0,0)-(100,0) e ponto (nó) em (1, 0): a ponta (0,0) e o nó (1,0) estão a 1 px um
    // do outro. Cursor em (1.4, 0): o nó está a 0,4 px e a ponta a 1,4 px (diferença de 1 px, < 2):
    // vale a ordem clássica, e a ponta vem antes do nó.
    let d = doc_com(vec![linha(0.0, 0.0, 100.0, 0.0), ponto_cad(1.0, 0.0)]);
    let f = FonteDeCaptura::do_modelo(&d);
    let r = f.capturar(&consulta(1.4, 0.0)).unwrap();
    assert_eq!(r.tipo, TipoCaptura::Ponta);
    // Com a diferença de 2 px ou mais, vale a distância: o nó, agora a 0,2 px contra 3,2.
    let d = doc_com(vec![linha(0.0, 0.0, 100.0, 0.0), ponto_cad(3.0, 0.0)]);
    let f = FonteDeCaptura::do_modelo(&d);
    let r = f.capturar(&consulta(3.2, 0.0)).unwrap();
    assert_eq!(r.tipo, TipoCaptura::No);
    perto(r.ponto, 3.0, 0.0);
}

/// Círculo (155,22) raio 56 e linha (99,16)-(0,0), cursor a 3 px de escala: o quadrante (99,22)
/// e a ponta (99,16) estão a 6 mm, no limite de 2 px; no limite empata e vale a ordem clássica,
/// que dá a ponta. Com só o quadrante ligado, os quatro quadrantes saem exatos.
#[test]
fn quadrante_e_exato_e_empata_no_limite() {
    let d = doc_com(vec![
        circulo(155.0, 22.0, 56.0),
        linha(99.0, 16.0, 0.0, 0.0),
    ]);
    let f = FonteDeCaptura::do_modelo(&d);
    let cursor = pt(94.73587728048064, 32.63540031926342);
    let tipos = so(&[
        TipoCaptura::Ponta,
        TipoCaptura::Meio,
        TipoCaptura::Centro,
        TipoCaptura::Quadrante,
    ]);
    let c = f
        .capturar(&Consulta::nova(cursor, 3.0).com_tipos(tipos))
        .expect("capturou");
    assert_eq!(c.tipo, TipoCaptura::Ponta);
    assert_eq!((c.ponto.x, c.ponto.y), (99.0, 16.0));

    let quadrantes = [(211.0, 22.0), (155.0, 78.0), (99.0, 22.0), (155.0, -34.0)];
    for (x, y) in quadrantes {
        let c = f
            .capturar(&Consulta::nova(pt(x, y), 3.0).com_tipos(so(&[TipoCaptura::Quadrante])))
            .expect("quadrante capturado");
        assert_eq!(c.tipo, TipoCaptura::Quadrante);
        assert_eq!((c.ponto.x, c.ponto.y), (x, y), "quadrante ({x}, {y})");
    }
}

/// M13 (revisão do PR 38): o empate é "no mesmo lugar" (pontos a menos de 2 px um do outro), não
/// "a distâncias parecidas do cursor". Dois pontos em lugares diferentes não empatam, então a
/// prioridade do tipo não escolhe o mais longe.
#[test]
fn m13_pontos_em_lugares_diferentes_nao_empatam_pela_distancia_ao_cursor() {
    // Ponta em (0,0) e nó em (3.5, 0): 3,5 px um do outro. Cursor em (2.5, 0): o nó a 1 px e a
    // ponta a 2,5 px (diferença de 1,5 px, que antes "empatava" e dava a ponta, pela ordem).
    let d = doc_com(vec![linha(0.0, 0.0, 100.0, 0.0), ponto_cad(3.5, 0.0)]);
    let f = FonteDeCaptura::do_modelo(&d);
    let r = f.capturar(&consulta(2.5, 0.0)).unwrap();
    assert_eq!(r.tipo, TipoCaptura::No);
    perto(r.ponto, 3.5, 0.0);
    // No mesmo lugar (a 1 px um do outro) a ordem clássica ainda vale.
    let d = doc_com(vec![linha(0.0, 0.0, 100.0, 0.0), ponto_cad(1.0, 0.0)]);
    let f = FonteDeCaptura::do_modelo(&d);
    assert_eq!(
        f.capturar(&consulta(1.4, 0.0)).unwrap().tipo,
        TipoCaptura::Ponta
    );
    // Com escala diferente a tolerância acompanha os pixels: a 2 unidades por pixel, 3,5 unidades
    // são 1,75 px e voltam a ser "o mesmo lugar".
    let d = doc_com(vec![linha(0.0, 0.0, 100.0, 0.0), ponto_cad(3.5, 0.0)]);
    let f = FonteDeCaptura::do_modelo(&d);
    let r = f.capturar(&Consulta::nova(pt(2.5, 0.0), 2.0)).unwrap();
    assert_eq!(r.tipo, TipoCaptura::Ponta);
}

#[test]
fn grupo_discreto_vence_o_continuo_mesmo_mais_longe() {
    // Cursor sobre a linha, a 20 px da ponta: "mais próximo" está a 0 px, mas a ponta (discreto)
    // ganha por ser discreta.
    let d = doc_com(vec![linha(0.0, 0.0, 300.0, 0.0)]);
    let f = FonteDeCaptura::do_modelo(&d);
    let q = Consulta::nova(pt(20.0, 0.0), 1.0).com_tipos(TiposLigados::todos());
    assert_eq!(f.capturar(&q).unwrap().tipo, TipoCaptura::Ponta);
    // Sem a ponta, entre os contínuos vale a distância: o mais próximo a 0 px contra a extensão a
    // ... (a extensão só existe além da ponta; aqui o cursor está dentro).
    let q = Consulta::nova(pt(20.0, 0.0), 1.0)
        .com_tipos(so(&[TipoCaptura::MaisProximo, TipoCaptura::Extensao]));
    assert_eq!(f.capturar(&q).unwrap().tipo, TipoCaptura::MaisProximo);
}

#[test]
fn candidatos_sao_ordenados_e_trazem_entidade_e_distancia() {
    let a = linha(0.0, 0.0, 100.0, 0.0);
    let ia = a.id;
    let d = doc_com(vec![a, ponto_cad(5.0, 0.0)]);
    let f = FonteDeCaptura::do_modelo(&d);
    let v = f.candidatos_na_consulta(&consulta(2.0, 0.0));
    assert_eq!(v.len(), 2);
    assert!(v[0].distancia_px <= v[1].distancia_px);
    assert_eq!(v[0].entidade, Some(ia));
    assert!((v[0].distancia_px - 2.0).abs() < 1e-9 && (v[1].distancia_px - 3.0).abs() < 1e-9);
    let c = f.capturar(&consulta(2.0, 0.0)).unwrap();
    assert!((c.distancia_px - 2.0).abs() < 1e-9);
}

// ---------------------------------------------------------------------------------------
// Camadas, blocos e a seleção
// ---------------------------------------------------------------------------------------

/// S4: a camada travada não seleciona, mas a captura continua funcionando nela.
#[test]
fn camada_travada_captura_mas_nao_seleciona() {
    let mut d = doc_com(vec![linha_na("TRAVADA", 0.0, 0.0, 100.0, 0.0)]);
    let id = d.modelo[0].id;
    d.camadas.push(camada("TRAVADA", true, false, true));
    let exib = Exibicao::montar(&d, &OpcoesExibicao::default());
    let cenario = Cenario::novo(&d, &exib);
    // Selecionar: nada.
    assert_eq!(cenario.achar_entidade(pt(50.0, 0.0), 3.0), None);
    assert!(cenario.travada(id));
    // O gancho de captura da 3A a vê...
    assert_eq!(cenario.achar_para_captura(pt(50.0, 0.0), 3.0), Some(id));
    // ... e a captura de pontos de verdade também.
    let f = FonteDeCaptura::do_modelo(&d);
    let c = f.capturar(&consulta(2.0, 1.0)).unwrap();
    assert_eq!(
        (c.tipo, c.ponto, c.entidade),
        (TipoCaptura::Ponta, pt(0.0, 0.0), Some(id))
    );
}

#[test]
fn camada_desligada_ou_congelada_nao_captura() {
    for (ligada, congelada) in [(false, false), (true, true), (false, true)] {
        let mut d = doc_com(vec![
            linha_na("X", 0.0, 0.0, 100.0, 0.0),
            linha_na("0", 0.0, 50.0, 100.0, 50.0),
        ]);
        d.camadas.push(camada("X", ligada, congelada, false));
        let f = FonteDeCaptura::do_modelo(&d);
        assert!(
            f.capturar(&consulta(1.0, 1.0)).is_none(),
            "{ligada} {congelada}"
        );
        // A da camada 0 continua.
        assert!(f.capturar(&consulta(1.0, 51.0)).is_some());
        // O que a captura vê, a exibição também desenha (a mesma regra).
        let exib = Exibicao::montar(&d, &OpcoesExibicao::default());
        let desenhadas: Vec<_> = exib.primitivas.iter().filter_map(|p| p.origem).collect();
        assert!(!desenhadas.contains(&d.modelo[0].id));
    }
    // O nome da camada não distingue maiúsculas.
    let mut d = doc_com(vec![linha_na("parede", 0.0, 0.0, 100.0, 0.0)]);
    d.camadas.push(camada("PAREDE", false, false, false));
    assert!(
        FonteDeCaptura::do_modelo(&d)
            .capturar(&consulta(1.0, 1.0))
            .is_none()
    );
    // Camada que não existe na tabela: captura.
    let d = doc_com(vec![linha_na("FANTASMA", 0.0, 0.0, 100.0, 0.0)]);
    assert!(
        FonteDeCaptura::do_modelo(&d)
            .capturar(&consulta(1.0, 1.0))
            .is_some()
    );
}

#[test]
fn entidade_invisivel_ou_com_extrusao_nao_captura() {
    let mut a = linha(0.0, 0.0, 100.0, 0.0);
    a.comuns.invisivel = true;
    let mut b = linha(0.0, 50.0, 100.0, 50.0);
    b.comuns.extrusao = Vetor3D::novo(0.0, 0.0, -1.0);
    let d = doc_com(vec![a, b]);
    let f = FonteDeCaptura::do_modelo(&d);
    assert!(f.e_vazia());
    assert!(f.capturar(&consulta(1.0, 1.0)).is_none());
}

fn bloco_com(nome: &str, base: (f64, f64), entidades: Vec<Entidade2D>) -> Bloco {
    let mut b = Bloco::novo(nome);
    b.ponto_base = Vetor3D::novo(base.0, base.1, 0.0);
    b.entidades = entidades;
    b
}

#[test]
fn insercao_de_bloco_e_expandida_com_matriz_e_aponta_para_a_insercao() {
    // Bloco "B": linha de (0,0) a (10,0) e círculo de raio 2 em (5,0), base (0,0). Inserido em
    // (100, 100), escala 2, girado 90 graus: a linha vai a (100,100)-(100,120) e o círculo a
    // centro (100,110), raio 4.
    let ins = insercao("B", 100.0, 100.0, 2.0, 90.0);
    let id = ins.id;
    let mut d = doc_com(vec![ins]);
    d.blocos.push(bloco_com(
        "B",
        (0.0, 0.0),
        vec![linha(0.0, 0.0, 10.0, 0.0), circulo(5.0, 0.0, 2.0)],
    ));
    let f = FonteDeCaptura::do_modelo(&d);
    let q = |x, y, t: &[TipoCaptura]| Consulta::nova(pt(x, y), 1.0).com_tipos(so(t));
    let r = f.capturar(&q(100.5, 120.5, &[TipoCaptura::Ponta])).unwrap();
    perto(r.ponto, 100.0, 120.0);
    assert_eq!(
        r.entidade,
        Some(id),
        "aponta para a inserção, não para a linha de dentro"
    );
    let r = f
        .capturar(&q(100.5, 110.5, &[TipoCaptura::Centro]))
        .unwrap();
    perto(r.ponto, 100.0, 110.0);
    // O quadrante do círculo (raio 4) girado: (100 - 4, 110) etc.
    let r = f
        .capturar(&q(96.5, 110.5, &[TipoCaptura::Quadrante]))
        .unwrap();
    perto(r.ponto, 96.0, 110.0);
    // O ponto de inserção.
    let r = f
        .capturar(&q(101.0, 101.0, &[TipoCaptura::Insercao]))
        .unwrap();
    perto(r.ponto, 100.0, 100.0);
    assert_eq!(r.entidade, Some(id));
}

#[test]
fn insercao_com_base_espelho_e_aninhamento() {
    // Bloco "A" com base (5, 0): linha de (0,0) a (10,0). Inserido em (50, 50) sem giro: o
    // ponto (5,0) do bloco cai em (50,50); a linha vai de (45,50) a (55,50).
    let ins = insercao("A", 50.0, 50.0, 1.0, 0.0);
    let mut d = doc_com(vec![ins]);
    d.blocos
        .push(bloco_com("A", (5.0, 0.0), vec![linha(0.0, 0.0, 10.0, 0.0)]));
    let f = FonteDeCaptura::do_modelo(&d);
    let pontas = so(&[TipoCaptura::Ponta]);
    perto(
        f.capturar(&Consulta::nova(pt(44.0, 51.0), 1.0).com_tipos(pontas))
            .unwrap()
            .ponto,
        45.0,
        50.0,
    );
    // Espelho (escala X negativa) com um arco: o arco de 0 a 90 graus vira o de 90 a 180.
    let mut espelhada = insercao("E", 0.0, 0.0, 1.0, 0.0);
    if let Forma2D::Insercao(i) = &mut espelhada.forma {
        i.escala = Vetor3D::novo(-1.0, 1.0, 1.0);
    }
    let mut d = doc_com(vec![espelhada]);
    d.blocos.push(bloco_com(
        "E",
        (0.0, 0.0),
        vec![arco(0.0, 0.0, 10.0, 0.0, 90.0)],
    ));
    let f = FonteDeCaptura::do_modelo(&d);
    // As pontas do arco espelhado: (-10, 0) e (0, 10); o meio, a 135 graus; o quadrante de 90
    // graus é ponta; o de 180 também; o de 0 e 270 não valem.
    let r = f
        .capturar(&Consulta::nova(pt(-10.5, 0.5), 1.0).com_tipos(pontas))
        .unwrap();
    perto(r.ponto, -10.0, 0.0);
    let m = 10.0 * 135f64.to_radians().cos();
    let r = f
        .capturar(&Consulta::nova(pt(m + 0.3, -m - 0.3), 1.0).com_tipos(so(&[TipoCaptura::Meio])))
        .unwrap();
    perto(r.ponto, m, -m);
    let q = Consulta::nova(pt(10.5, 0.5), 1.0)
        .com_tipos(so(&[TipoCaptura::Quadrante]))
        .com_raio_px(4.0);
    assert!(
        f.capturar(&q).is_none(),
        "o quadrante de 0 grau não está no arco espelhado"
    );

    // Aninhado: "EXT" insere "INT" deslocado em (100, 0); "INT" tem uma linha (0,0)-(10,0).
    let ext = insercao("EXT", 0.0, 0.0, 1.0, 0.0);
    let id = ext.id;
    let mut d = doc_com(vec![ext]);
    d.blocos.push(bloco_com(
        "INT",
        (0.0, 0.0),
        vec![linha(0.0, 0.0, 10.0, 0.0)],
    ));
    d.blocos.push(bloco_com(
        "EXT",
        (0.0, 0.0),
        vec![insercao("INT", 100.0, 0.0, 1.0, 0.0)],
    ));
    let f = FonteDeCaptura::do_modelo(&d);
    let r = f
        .capturar(&Consulta::nova(pt(109.0, 1.0), 1.0).com_tipos(pontas))
        .unwrap();
    perto(r.ponto, 110.0, 0.0);
    assert_eq!(r.entidade, Some(id));
    // Nome de bloco sem diferença de maiúsculas; bloco que não existe: só o ponto de inserção.
    let d2 = doc_com(vec![insercao("naoexiste", 3.0, 3.0, 1.0, 0.0)]);
    let f2 = FonteDeCaptura::do_modelo(&d2);
    assert_eq!(f2.quantidade_de_pecas(), 1);
}

#[test]
fn bloco_que_se_insere_a_si_mesmo_e_aninhamento_demais_nao_travam() {
    let mut d = doc_com(vec![insercao("A", 0.0, 0.0, 1.0, 0.0)]);
    d.blocos.push(bloco_com(
        "A",
        (0.0, 0.0),
        vec![linha(0.0, 0.0, 1.0, 0.0), insercao("A", 5.0, 0.0, 1.0, 0.0)],
    ));
    let f = FonteDeCaptura::do_modelo(&d);
    assert!(
        f.avisos().iter().any(|a| a.contains("a si mesmo")),
        "{:?}",
        f.avisos()
    );
    assert!(f.quantidade_de_pecas() < 10);
    // Cadeia de 40 blocos: corta no nível 16, com aviso.
    let mut d = doc_com(vec![insercao("N0", 0.0, 0.0, 1.0, 0.0)]);
    for i in 0..40 {
        d.blocos.push(bloco_com(
            &format!("N{i}"),
            (0.0, 0.0),
            vec![
                linha(0.0, 0.0, 1.0, 0.0),
                insercao(&format!("N{}", i + 1), 1.0, 0.0, 1.0, 0.0),
            ],
        ));
    }
    let f = FonteDeCaptura::do_modelo(&d);
    assert!(
        f.avisos().iter().any(|a| a.contains("16 níveis")),
        "{:?}",
        f.avisos()
    );
}

#[test]
fn camada_zero_do_bloco_herda_a_da_insercao() {
    // Insercao na camada X (desligada): a inserção em si ainda tem o ponto de inserção (a
    // exibição desenha a inserção em camada desligada), mas o que está na camada 0 do bloco
    // herda a camada e some. O que tem camada própria (Y) fica.
    let mut ins = insercao("B", 0.0, 0.0, 1.0, 0.0);
    ins.comuns.camada = "X".into();
    let mut d = doc_com(vec![ins]);
    d.camadas.push(camada("X", false, false, false));
    d.camadas.push(camada("Y", true, false, false));
    d.blocos.push(bloco_com(
        "B",
        (0.0, 0.0),
        vec![
            linha_na("0", 0.0, 0.0, 10.0, 0.0),
            linha_na("Y", 0.0, 20.0, 10.0, 20.0),
        ],
    ));
    let f = FonteDeCaptura::do_modelo(&d);
    let c = Consulta::nova(pt(1.0, 1.0), 1.0);
    // Ponta da linha da camada 0 (herda X, desligada): só o ponto de inserção da inserção sobra.
    let curto = c.com_tipos(so(&[TipoCaptura::Ponta])).com_raio_px(5.0);
    assert!(f.capturar(&curto).is_none());
    assert!(f.capturar(&Consulta::nova(pt(1.0, 21.0), 1.0)).is_some());
    // Congelada: a inserção some inteira (como na exibição), com o que tem dentro.
    d.camada_mut("X").unwrap().congelada = true;
    let f = FonteDeCaptura::do_modelo(&d);
    assert!(
        f.capturar(&c.com_tipos(so(&[TipoCaptura::Insercao])))
            .is_none()
    );
    assert!(f.capturar(&Consulta::nova(pt(1.0, 21.0), 1.0)).is_none());
    assert!(f.e_vazia());
}

#[test]
fn defpoints_nao_capturam_como_a_exibicao() {
    let mut p = ponto_cad(5.0, 5.0);
    p.comuns.camada = "Defpoints".into();
    let d = doc_com(vec![p]);
    assert!(FonteDeCaptura::do_modelo(&d).e_vazia());
}

#[test]
fn folha_tem_a_propria_fonte() {
    use cad2d::documento::Folha;
    let mut d = doc_com(vec![linha(0.0, 0.0, 100.0, 0.0)]);
    let mut folha = Folha::nova("A4");
    folha.entidades.push(linha(500.0, 500.0, 600.0, 500.0));
    d.folhas.push(folha);
    let modelo = FonteDeCaptura::do_modelo(&d);
    let papel = FonteDeCaptura::da_folha(&d, 0).expect("folha 0");
    assert!(modelo.capturar(&consulta(501.0, 501.0)).is_none());
    assert!(papel.capturar(&consulta(501.0, 501.0)).is_some());
    assert!(papel.capturar(&consulta(1.0, 1.0)).is_none());
    assert!(FonteDeCaptura::da_folha(&d, 1).is_none());
}

#[test]
fn a_captura_so_ve_o_que_a_exibicao_desenha() {
    // Um documento misto: todas as entidades que a captura enxerga têm primitivas na exibição.
    let mut d = doc_com(vec![
        linha_na("L1", 0.0, 0.0, 10.0, 0.0),
        linha_na("L2", 0.0, 10.0, 10.0, 10.0),
        linha_na("L3", 0.0, 20.0, 10.0, 20.0),
        linha_na("L4", 0.0, 30.0, 10.0, 30.0),
        circulo(50.0, 50.0, 5.0),
        insercao("B", 80.0, 80.0, 1.0, 0.0),
    ]);
    d.camadas.push(camada("L1", true, false, false));
    d.camadas.push(camada("L2", false, false, false));
    d.camadas.push(camada("L3", true, true, false));
    d.camadas.push(camada("L4", true, false, true));
    d.blocos
        .push(bloco_com("B", (0.0, 0.0), vec![linha(0.0, 0.0, 5.0, 5.0)]));
    let exib = Exibicao::montar(&d, &OpcoesExibicao::default());
    let desenhadas: std::collections::HashSet<_> =
        exib.primitivas.iter().filter_map(|p| p.origem).collect();
    let f = FonteDeCaptura::do_modelo(&d);
    let mut vistas = std::collections::HashSet::new();
    for x in (-5..100).step_by(3) {
        for y in (-5..100).step_by(3) {
            let q = Consulta::nova(pt(f64::from(x), f64::from(y)), 1.0)
                .com_tipos(TiposLigados::todos());
            for c in f.candidatos_na_consulta(&q) {
                if let Some(id) = c.entidade {
                    vistas.insert(id);
                }
            }
        }
    }
    assert!(!vistas.is_empty());
    assert!(
        vistas.is_subset(&desenhadas),
        "a captura viu o que a exibição não desenha"
    );
    // E o oposto, para esse documento: tudo o que se desenha tem pontos (L4 travada incluída).
    assert!(vistas.contains(&d.modelo[3].id));
}

// ---------------------------------------------------------------------------------------
// Rastreamento de captura (F11): a regra pura
// ---------------------------------------------------------------------------------------

fn captura_em(x: f64, y: f64) -> Option<Captura> {
    Some(Captura {
        tipo: TipoCaptura::Ponta,
        ponto: pt(x, y),
        entidade: None,
        outra_entidade: None,
        distancia_px: 0.0,
    })
}

#[test]
fn rastreio_adquire_pairando_um_quarto_de_segundo() {
    let mut r = Rastreio::novo();
    // Chegou sobre o ponto: começa a pairar, ainda não adquire.
    assert!(!r.mover(captura_em(10.0, 20.0), (100.0, 100.0), 1000));
    // Antes de 250 ms não adquire; com 250 ms, sim.
    assert!(!r.mover(
        captura_em(10.0, 20.0),
        (101.0, 100.0),
        1000 + ATRASO_DE_AQUISICAO_MS - 1
    ));
    assert!(r.mover(
        captura_em(10.0, 20.0),
        (102.0, 101.0),
        1000 + ATRASO_DE_AQUISICAO_MS
    ));
    assert_eq!(r.adquiridos().len(), 1);
    // Pairar de novo sobre o mesmo ponto não duplica.
    assert!(!r.mover(captura_em(10.0, 20.0), (102.0, 101.0), 5000));
    assert_eq!(r.adquiridos().len(), 1);
    // Sair de 8 px recomeça a contagem.
    let mut r = Rastreio::novo();
    r.mover(captura_em(1.0, 1.0), (0.0, 0.0), 0);
    assert!(!r.mover(captura_em(1.0, 1.0), (RAIO_PARADO_PX + 1.0, 0.0), 300));
    assert!(!r.mover(captura_em(1.0, 1.0), (RAIO_PARADO_PX + 2.0, 0.0), 500));
    assert!(r.mover(captura_em(1.0, 1.0), (RAIO_PARADO_PX + 2.0, 0.0), 560));
    // Sem captura sob o cursor, ou outro ponto: recomeça.
    let mut r = Rastreio::novo();
    r.mover(captura_em(1.0, 1.0), (0.0, 0.0), 0);
    r.mover(None, (0.0, 0.0), 100);
    assert!(!r.mover(captura_em(1.0, 1.0), (0.0, 0.0), 300));
    r.mover(captura_em(2.0, 2.0), (0.0, 0.0), 310);
    assert!(!r.mover(captura_em(2.0, 2.0), (0.0, 0.0), 400));
    // Hostil: cursor com NaN, relógio que volta.
    assert!(!r.mover(captura_em(2.0, 2.0), (f64::NAN, 0.0), 9999));
    assert!(!r.mover(captura_em(f64::NAN, 2.0), (0.0, 0.0), 9999));
    r.mover(captura_em(3.0, 3.0), (0.0, 0.0), 10_000);
    assert!(!r.mover(captura_em(3.0, 3.0), (0.0, 0.0), 5));
}

#[test]
fn rastreio_guarda_ate_sete_e_alinha_nos_eixos() {
    let mut r = Rastreio::novo();
    for k in 0..10_u32 {
        let t = u64::from(k) * 1000;
        r.mover(
            captura_em(f64::from(k) * 100.0, f64::from(k) * 10.0),
            (0.0, 0.0),
            t,
        );
        assert!(r.mover(
            captura_em(f64::from(k) * 100.0, f64::from(k) * 10.0),
            (0.0, 0.0),
            t + ATRASO_DE_AQUISICAO_MS
        ));
    }
    assert_eq!(r.adquiridos().len(), MAXIMO_DE_ADQUIRIDOS);
    assert_eq!(MAXIMO_DE_ADQUIRIDOS, 7);
    // Os mais antigos saíram: ficam os pontos 3 a 9.
    assert_eq!(r.adquiridos()[0].ponto, pt(300.0, 30.0));
    assert_eq!(r.adquiridos()[6].ponto, pt(900.0, 90.0));

    // Alinhamento: perto da vertical de x = 500 (a 3 px) e da horizontal de y = 70.
    let a = r.alinhar(pt(503.0, 71.0), 1.0, 25.0).expect("alinhou");
    assert_eq!(
        (
            a.ponto,
            a.vertical_de.map(|p| p.x),
            a.horizontal_de.map(|p| p.y)
        ),
        (pt(500.0, 70.0), Some(500.0), Some(70.0))
    );
    // Só a vertical.
    let a = r.alinhar(pt(503.0, 1000.0), 1.0, 25.0).unwrap();
    assert_eq!((a.ponto, a.horizontal_de), (pt(500.0, 1000.0), None));
    // Longe de todas as retas: nada. A escala conta: em pixels.
    assert!(r.alinhar(pt(250.0, 1000.0), 1.0, 25.0).is_none());
    assert!(r.alinhar(pt(503.0, 1000.0), 0.01, 25.0).is_none());
    // Hostis.
    assert!(r.alinhar(pt(f64::NAN, 0.0), 1.0, 25.0).is_none());
    assert!(r.alinhar(pt(500.0, 0.0), 0.0, 25.0).is_none());
    assert!(r.alinhar(pt(500.0, 0.0), f64::NAN, 25.0).is_none());
    r.limpar();
    assert!(r.adquiridos().is_empty() && r.alinhar(pt(500.0, 70.0), 1.0, 25.0).is_none());
}

// ---------------------------------------------------------------------------------------
// Hostis e bordas
// ---------------------------------------------------------------------------------------

#[test]
fn documento_vazio_e_consulta_hostil() {
    let vazio = FonteDeCaptura::do_modelo(&Documento2D::novo());
    assert!(vazio.e_vazia() && vazio.quantidade_de_pecas() == 0);
    assert!(vazio.capturar(&consulta(0.0, 0.0)).is_none());
    assert!(vazio.candidatos_na_consulta(&consulta(0.0, 0.0)).is_empty());

    let d = doc_com(vec![linha(0.0, 0.0, 100.0, 0.0)]);
    let f = FonteDeCaptura::do_modelo(&d);
    let todos = TiposLigados::todos();
    for (x, y) in [
        (f64::NAN, 0.0),
        (0.0, f64::NAN),
        (f64::INFINITY, 0.0),
        (0.0, f64::NEG_INFINITY),
    ] {
        assert!(
            f.capturar(&Consulta::nova(pt(x, y), 1.0).com_tipos(todos))
                .is_none()
        );
    }
    for escala in [0.0, -1.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(
            f.capturar(&Consulta::nova(pt(1.0, 1.0), escala).com_tipos(todos))
                .is_none(),
            "escala {escala}"
        );
    }
    // Sem nenhum tipo: nada.
    assert!(
        f.capturar(&consulta(1.0, 1.0).com_tipos(TiposLigados::NENHUM))
            .is_none()
    );
    // Ponto base e grade ruins são ignorados, sem pânico.
    let q = consulta(1.0, 1.0)
        .com_tipos(todos)
        .com_ponto_base(pt(f64::NAN, 1.0))
        .com_grade(Grade {
            origem: pt(f64::NAN, 0.0),
            passo: 5.0,
        });
    assert!(f.capturar(&q).is_some());
    // Escala gigante e minúscula.
    let _ = f.capturar(&Consulta::nova(pt(1.0, 1.0), 1e-300).com_tipos(todos));
    let _ = f.capturar(&Consulta::nova(pt(1e300, 1e300), 1e300).com_tipos(todos));
    let _ = f.capturar(&Consulta::nova(pt(1.0, 1.0), f64::MAX).com_tipos(todos));
    // Raio hostil.
    for raio in [f64::NAN, f64::INFINITY, -5.0, 0.0, 1e300] {
        let c = f.capturar(&consulta(1.0, 1.0).com_raio_px(raio)).unwrap();
        assert_eq!(c.tipo, TipoCaptura::Ponta);
    }
}

#[test]
fn numero_ruim_no_documento_nao_vira_peca() {
    let mut e = vec![
        linha(f64::NAN, 0.0, 10.0, 0.0),
        linha(0.0, 0.0, f64::INFINITY, 0.0),
        circulo(0.0, 0.0, f64::NAN),
        circulo(0.0, 0.0, -5.0),
        circulo(0.0, 0.0, 0.0),
        arco(0.0, 0.0, 10.0, f64::NAN, 90.0),
        polilinha(&[(0.0, 0.0, f64::NAN), (10.0, 0.0, 0.0)], false),
        polilinha(&[(f64::NAN, 0.0, 0.0), (10.0, 0.0, 0.0)], false),
        ponto_cad(f64::NAN, 0.0),
        insercao("B", f64::NAN, 0.0, 1.0, 0.0),
        insercao("B", 0.0, 0.0, f64::INFINITY, 0.0),
    ];
    e.push(linha(1000.0, 1000.0, 1010.0, 1000.0)); // a única boa
    let mut d = doc_com(e);
    d.blocos
        .push(bloco_com("B", (0.0, 0.0), vec![linha(0.0, 0.0, 5.0, 0.0)]));
    let f = FonteDeCaptura::do_modelo(&d);
    assert!(f.avisos().iter().any(|a| a.contains("não finito")));
    let todos = TiposLigados::todos();
    for x in (-20..40).step_by(5) {
        for y in (-20..40).step_by(5) {
            let q = Consulta::nova(pt(f64::from(x), f64::from(y)), 1.0).com_tipos(todos);
            for c in f.candidatos_na_consulta(&q) {
                assert!(c.ponto.x.is_finite() && c.ponto.y.is_finite(), "{c:?}");
            }
        }
    }
    assert!(
        f.capturar(&Consulta::nova(pt(1001.0, 1001.0), 1.0))
            .is_some()
    );
    // Bojo enorme, nulo e negativo extremo: sem pânico.
    let d = doc_com(vec![
        polilinha(&[(0.0, 0.0, 1e300), (10.0, 0.0, 0.0)], false),
        polilinha(&[(0.0, 0.0, 1e-300), (10.0, 0.0, 0.0)], false),
        polilinha(&[(0.0, 0.0, -1e300), (10.0, 0.0, 0.0)], true),
        polilinha(&[(0.0, 0.0, 1.0), (0.0, 0.0, 1.0), (0.0, 0.0, 1.0)], true),
        polilinha(&[], true),
        polilinha(&[(1.0, 1.0, 0.0)], true),
    ]);
    let f = FonteDeCaptura::do_modelo(&d);
    for x in (-20..40).step_by(7) {
        let _ = f.capturar(&Consulta::nova(pt(f64::from(x), 1.0), 1.0).com_tipos(todos));
    }
}

#[test]
fn escala_desigual_no_bloco_nao_deforma_arco_em_elipse() {
    let mut ins = insercao("B", 0.0, 0.0, 1.0, 0.0);
    if let Forma2D::Insercao(i) = &mut ins.forma {
        i.escala = Vetor3D::novo(2.0, 1.0, 1.0);
    }
    let mut d = doc_com(vec![ins]);
    d.blocos.push(bloco_com(
        "B",
        (0.0, 0.0),
        vec![circulo(0.0, 0.0, 5.0), linha(0.0, 0.0, 10.0, 0.0)],
    ));
    let f = FonteDeCaptura::do_modelo(&d);
    assert!(f.avisos().iter().any(|a| a.contains("escala desigual")));
    // A linha sobrevive, esticada: de (0,0) a (20,0).
    let c = f
        .capturar(&Consulta::nova(pt(19.0, 1.0), 1.0).com_tipos(so(&[TipoCaptura::Ponta])))
        .unwrap();
    perto(c.ponto, 20.0, 0.0);
}

#[test]
fn teto_de_pecas_corta_com_aviso() {
    let d = doc_com(
        (0..100)
            .map(|i| linha(f64::from(i), 0.0, f64::from(i) + 0.5, 0.0))
            .collect(),
    );
    let f = FonteDeCaptura::com_teto(&d, &d.modelo, 10);
    assert_eq!(f.quantidade_de_pecas(), 10);
    assert!(f.avisos().iter().any(|a| a.contains("peças demais")));
    assert_eq!(TETO_DE_PECAS, 1_000_000);
    // Teto zero: nada, sem pânico.
    let f = FonteDeCaptura::com_teto(&d, &d.modelo, 0);
    assert!(f.e_vazia());
}

#[test]
fn muita_coisa_no_mesmo_lugar_continua_respondendo() {
    // 30 mil linhas sobrepostas no mesmo ponto, e o cursor em cima: só as mais perto contam.
    let d = doc_com((0..30_000).map(|_| linha(0.0, 0.0, 100.0, 100.0)).collect());
    let f = FonteDeCaptura::do_modelo(&d);
    let t = std::time::Instant::now();
    let q = consulta(1.0, 1.0).com_tipos(TiposLigados::todos());
    let c = f.capturar(&q).expect("capturou");
    assert!(c.distancia_px < 2.0);
    // Folga enorme (opt-level 0 e máquina ocupada): o que importa é não ser quadrático.
    assert!(t.elapsed().as_secs() < 20, "{:?}", t.elapsed());
}

// ---------------------------------------------------------------------------------------
// 100 mil entidades
// ---------------------------------------------------------------------------------------

fn grade_de_linhas(n: usize) -> Documento2D {
    // Linhas em grade de 1000 colunas, cada uma de (x, y) a (x + 5, y + 5); passo 10.
    let mut d = Documento2D::novo();
    d.modelo.reserve(n);
    for i in 0..n {
        let x = (i % 1000) as f64 * 10.0;
        let y = (i / 1000) as f64 * 10.0;
        d.modelo.push(linha(x, y, x + 5.0, y + 5.0));
    }
    d
}

#[test]
fn cem_mil_entidades_respondem_e_acham_a_certa() {
    let d = grade_de_linhas(100_000);
    let t = std::time::Instant::now();
    let f = FonteDeCaptura::do_modelo(&d);
    let montagem = t.elapsed();
    assert_eq!(f.quantidade_de_pecas(), 100_000);
    // Linha 55 123: coluna 123, fileira 55 => de (1230, 550) a (1235, 555).
    let alvo = &d.modelo[55_123];
    let t = std::time::Instant::now();
    let mut ultimo = None;
    for k in 0..200 {
        let q = Consulta::nova(pt(1230.5 + f64::from(k) * 1e-3, 550.5), 1.0)
            .com_tipos(TiposLigados::padrao());
        ultimo = f.capturar(&q);
    }
    let consultas = t.elapsed();
    let c = ultimo.expect("capturou");
    assert_eq!(c.entidade, Some(alvo.id));
    assert_eq!(c.tipo, TipoCaptura::Ponta);
    perto(c.ponto, 1230.0, 550.0);
    // Folga grande para o opt-level 0 e máquinas ocupadas; os números reais estão no rastreio.
    assert!(montagem.as_secs() < 30, "montagem {montagem:?}");
    assert!(consultas.as_secs() < 30, "200 consultas {consultas:?}");
    // Nenhuma linha ali perto: nada.
    assert!(f.capturar(&consulta(-5000.0, -5000.0)).is_none());
}

// ---------------------------------------------------------------------------------------
// Propriedade: a captura contra uma conta de força bruta
// ---------------------------------------------------------------------------------------

#[derive(Clone, Debug)]
enum Forma {
    Linha(f64, f64, f64, f64),
    Circulo(f64, f64, f64),
}

fn forma() -> impl Strategy<Value = Forma> {
    prop_oneof![
        (0..200i32, 0..200i32, 0..200i32, 0..200i32).prop_map(|(a, b, c, d)| Forma::Linha(
            f64::from(a),
            f64::from(b),
            f64::from(c),
            f64::from(d)
        )),
        (0..200i32, 0..200i32, 1..60i32).prop_map(|(a, b, r)| Forma::Circulo(
            f64::from(a),
            f64::from(b),
            f64::from(r)
        )),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    /// Com ponta, meio, centro e quadrante ligados, a captura é a que uma varredura de todos os
    /// pontos faria: o mais perto dentro do raio; se há outro a menos de 2 px dele, o da ordem
    /// clássica; centro e quadrante da mesma entidade, o mais perto.
    #[test]
    fn captura_igual_a_forca_bruta(
        formas in prop::collection::vec(forma(), 1..40),
        cx in -20.0..220.0f64,
        cy in -20.0..220.0f64,
        escala in prop_oneof![Just(0.25f64), Just(1.0), Just(3.0)],
    ) {
        let ents: Vec<Entidade2D> = formas.iter().map(|f| match f {
            Forma::Linha(a, b, c, d) => linha(*a, *b, *c, *d),
            Forma::Circulo(a, b, r) => circulo(*a, *b, *r),
        }).collect();
        let d = doc_com(ents);
        let fonte = FonteDeCaptura::do_modelo(&d);
        let tipos = so(&[TipoCaptura::Ponta, TipoCaptura::Meio, TipoCaptura::Centro, TipoCaptura::Quadrante]);
        let r = 25.0 * escala;
        let cursor = pt(cx, cy);

        // Todos os pontos candidatos da conta de força bruta: (tipo, ponto, índice da forma).
        let mut todos: Vec<(TipoCaptura, Ponto2D, usize)> = Vec::new();
        for (i, f) in formas.iter().enumerate() {
            match f {
                Forma::Linha(a, b, c, dd) => {
                    todos.push((TipoCaptura::Ponta, pt(*a, *b), i));
                    todos.push((TipoCaptura::Ponta, pt(*c, *dd), i));
                    todos.push((TipoCaptura::Meio, pt((a + c) / 2.0, (b + dd) / 2.0), i));
                }
                Forma::Circulo(a, b, rr) => {
                    todos.push((TipoCaptura::Centro, pt(*a, *b), i));
                    for (dx, dy) in [(*rr, 0.0), (0.0, *rr), (-*rr, 0.0), (0.0, -*rr)] {
                        todos.push((TipoCaptura::Quadrante, pt(a + dx, b + dy), i));
                    }
                }
            }
        }
        // Linha degenerada (ponto): a conta dela não é o que a captura faz (o meio e as pontas
        // coincidem); fora do que a propriedade afirma.
        prop_assume!(formas.iter().all(|f| !matches!(f, Forma::Linha(a, b, c, d) if a == c && b == d)));
        let dist = |p: Ponto2D| (p.x - cx).hypot(p.y - cy);
        let dentro: Vec<_> = todos.iter().filter(|(_, p, _)| dist(*p) <= r).collect();
        let obtido = fonte.capturar(&Consulta::nova(cursor, escala).com_tipos(tipos));
        if dentro.is_empty() {
            prop_assert!(obtido.is_none());
            return Ok(());
        }
        let obtido = obtido.expect("a conta achou candidato");
        // O capturado está entre os candidatos e é um dos "empatados" com o melhor.
        let melhor = dentro.iter().map(|(_, p, _)| dist(*p)).fold(f64::INFINITY, f64::min);
        let tol = 2.0 * escala;
        let d_obtido = dist(obtido.ponto);
        prop_assert!(d_obtido <= melhor + tol + 1e-9, "longe demais: {d_obtido} contra {melhor}");
        prop_assert!(
            dentro.iter().any(|(t, p, _)| *t == obtido.tipo && (dist(*p) - d_obtido).abs() < 1e-9
                && (p.x - obtido.ponto.x).abs() < 1e-9 && (p.y - obtido.ponto.y).abs() < 1e-9),
            "o capturado não é um ponto da conta: {obtido:?}"
        );
        // Se ninguém estava no empate e o melhor é único, é o melhor. O empate é "no mesmo lugar":
        // os pontos a menos de 2 px do ponto mais perto do cursor (M13 da revisão do PR 38).
        let mais_perto = dentro
            .iter()
            .min_by(|a, b| dist(a.1).total_cmp(&dist(b.1)))
            .map(|(_, p, _)| *p)
            .expect("há candidato");
        let entre = |a: Ponto2D, b: Ponto2D| (a.x - b.x).hypot(a.y - b.y);
        let empatados: Vec<_> = dentro
            .iter()
            .filter(|(_, p, _)| entre(*p, mais_perto) <= tol)
            .collect();
        if empatados.len() == 1 {
            prop_assert!((d_obtido - melhor).abs() < 1e-9);
        }
        // Ordem clássica: entre os empatados, nenhum tem ordem melhor que o capturado, salvo o
        // par centro e quadrante (que vale a distância).
        for (t, p, i) in &empatados {
            let par_centro_quadrante = matches!(
                (*t, obtido.tipo),
                (TipoCaptura::Centro, TipoCaptura::Quadrante) | (TipoCaptura::Quadrante, TipoCaptura::Centro)
            );
            if t.ordem_classica() < obtido.tipo.ordem_classica() && !par_centro_quadrante {
                // Um de ordem melhor tem de ser de outra entidade e... não pode existir: a regra
                // manda o de melhor ordem. A exceção é o centro "removido" por um quadrante da
                // mesma forma, tratada acima.
                let _ = (p, i);
                prop_assert!(false, "{:?} tinha ordem melhor que {:?}", t, obtido.tipo);
            }
        }
    }
}

/// Revisão do PR 38, I7: a "rosca" (polilinha fechada de 2 vértices com bojo, o círculo feito de
/// dois arcos, comum no DXF) tem os **dois** trechos: o de volta também captura. Antes a captura
/// só tratava a polilinha fechada de 3 vértices ou mais como fechada e perdia o segundo arco.
#[test]
fn i7_polilinha_fechada_de_dois_vertices_captura_os_dois_arcos() {
    // v0 (0,0) -> v1 (10,0) com bojo 1: meia-volta anti-horária por baixo (quadrante (5,-5));
    // v1 -> v0 com bojo 1: meia-volta por cima (quadrante (5,5)).
    let d = doc_com(vec![polilinha(&[(0.0, 0.0, 1.0), (10.0, 0.0, 1.0)], true)]);
    let f = FonteDeCaptura::do_modelo(&d);
    let quadrantes = so(&[TipoCaptura::Quadrante]);
    let baixo = f
        .capturar(&consulta(5.0, -5.6).com_tipos(quadrantes))
        .expect("quadrante de baixo");
    perto(baixo.ponto, 5.0, -5.0);
    let cima = f
        .capturar(&consulta(5.0, 5.6).com_tipos(quadrantes))
        .expect("quadrante de cima (o segundo trecho)");
    perto(cima.ponto, 5.0, 5.0);
    // Com todos os tipos ligados o cursor perto do quadrante de cima também o acha (a ponta
    // (0,0) fica a 7 px, fora do raio da ponta).
    let todos = f.capturar(&consulta(5.0, 5.6)).expect("algo capturado");
    perto(todos.ponto, 5.0, 5.0);
    // Os dois extremos de cada arco continuam sendo pontas.
    let ponta = f
        .capturar(&consulta(10.4, 0.3).com_tipos(so(&[TipoCaptura::Ponta])))
        .expect("ponta");
    perto(ponta.ponto, 10.0, 0.0);
}
