//! Correções da revisão do PR 139 (editar parede e abertura na planta): R1 a R13. Cada teste
//! observa o comportamento pela API pública da sessão (a mesma que a planta e o 3D usam).

use cad2d::exibicao::{Exibicao, FormaPrimitiva, OpcoesExibicao};
use cad2d::vistas::{Escopo, EstiloDeHachura, ParametrosVista, gerar_planta};
use editor::mouse::Modificadores;
use editor::planta::{Cardinal, QueMostrar, TeclaDeComando};
use editor::selecao::Item;
use editor::{CamposADefinir, Sessao};
use modelo::{
    Abertura, Ambiente, Fase, Id, LadoReferencia, Nivel, Parede, Ponto, Ponto2D, PontoPlanta,
    Projeto, SentidoAbertura, TipoAbertura,
};

fn pt(x: f64, y: f64) -> PontoPlanta {
    PontoPlanta::novo(x, y)
}

fn q(x: f64, y: f64) -> Ponto2D {
    Ponto2D { x, y }
}

fn parede(amb: Id<Ambiente>, a: PontoPlanta, b: PontoPlanta) -> Parede {
    Parede {
        ambiente: amb,
        nivel: None,
        inicio: a,
        fim: b,
        espessura: 150.0,
        altura: 2700.0,
        lado_referencia: LadoReferencia::Centro,
        material_face_esquerda: None,
        material_face_direita: None,
        fase: Fase::Existente,
        etiquetas: Vec::new(),
    }
}

fn janela(p: Id<Parede>, posicao: f64) -> Abertura {
    Abertura {
        parede: p,
        tipo: TipoAbertura::Janela,
        posicao,
        largura: 900.0,
        altura: 1100.0,
        peitoril: 900.0,
        sentido: None::<SentidoAbertura>,
        detalhe: None,
        fase: Fase::Existente,
        etiquetas: Vec::new(),
    }
}

struct Sala {
    s: Sessao,
    nivel: Id<Nivel>,
    amb: Id<Ambiente>,
    baixo: Id<Parede>,
    direita: Id<Parede>,
    esquerda: Id<Parede>,
    janela: Id<Abertura>,
}

/// Sala 6 x 3 m (paredes de baixo, direita, de cima, esquerda, ligadas pelas pontas) com uma janela
/// de 900 mm na parede de baixo (x de 2000 a 2900). `extra` insere o que o teste precisa a mais.
fn sala_com(extra: impl FnOnce(&mut modelo::Tx<'_>, Id<Ambiente>, Id<Parede>, Id<Parede>)) -> Sala {
    let mut projeto = Projeto::novo("Teste");
    let ((nivel, amb, baixo, direita, esquerda, jan), _) = projeto
        .transacao("sala", |tx| {
            let nivel = tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 2700.0,
                ordem: 0,
                etiquetas: Vec::new(),
            });
            let amb = tx.inserir(Ambiente {
                nome: "Sala".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: Some(nivel),
                etiquetas: Vec::new(),
                codigo: 0,
            });
            let baixo = tx.inserir(parede(amb, pt(0.0, 0.0), pt(6000.0, 0.0)));
            let direita = tx.inserir(parede(amb, pt(6000.0, 0.0), pt(6000.0, 3000.0)));
            tx.inserir(parede(amb, pt(6000.0, 3000.0), pt(0.0, 3000.0)));
            let esquerda = tx.inserir(parede(amb, pt(0.0, 3000.0), pt(0.0, 0.0)));
            let jan = tx.inserir(janela(baixo, 2000.0));
            extra(tx, amb, baixo, direita);
            Ok((nivel, amb, baixo, direita, esquerda, jan))
        })
        .unwrap();
    let mut s = Sessao::com_projeto(projeto);
    s.planta_com(|p, _| p.mostrar(QueMostrar::Planta(Escopo::Nivel(Some(nivel)))));
    Sala {
        s,
        nivel,
        amb,
        baixo,
        direita,
        esquerda,
        janela: jan,
    }
}

fn sala() -> Sala {
    sala_com(|_, _, _, _| {})
}

/// Os cantos (início e fim) de uma parede do projeto.
fn cantos(s: &Sessao, id: Id<Parede>) -> ((f64, f64), (f64, f64)) {
    let w = s.projeto().paredes().obter(id).expect("parede");
    ((w.inicio.x, w.inicio.y), (w.fim.x, w.fim.y))
}

/// Uma operação de mover pela linha de comando: `M`, a base e o destino.
fn mover(s: &mut Sessao, base: &str, destino: &str) {
    s.planta_com(|p, m| p.linha_enter(m, "M"));
    s.planta_com(|p, m| p.linha_enter(m, base));
    s.planta_com(|p, m| p.linha_enter(m, destino));
}

fn clicar(s: &mut Sessao, x: f64, y: f64) {
    s.planta_com(|p, m| p.clicar_em(m, q(x, y), Modificadores::NENHUM));
}

fn ultimas(s: &Sessao) -> Vec<String> {
    s.planta()
        .linha_de_comando()
        .ultimas(4)
        .into_iter()
        .map(str::to_owned)
        .collect()
}

// ---------------------------------------------------------------- R1: apagar

/// R1: a parede e a janela dela na mesma seleção apagam juntas, num passo só. A janela de seleção
/// que cobre a parede pega a janela também, e o clique na parede seguido do clique na janela soma
/// as duas. Antes, a cascata da parede levava a janela e o passo seguinte, que apagava a janela de
/// novo, era recusado: nada se apagava.
#[test]
fn r1_apagar_parede_com_a_propria_janela_selecionada() {
    let Sala {
        mut s,
        baixo,
        janela: jan,
        ..
    } = sala();
    s.planta_com(|p, m| {
        p.arrastar_de_a(
            m,
            q(-200.0, -200.0),
            q(6200.0, 200.0),
            Modificadores::NENHUM,
        )
    });
    assert!(s.selecao().contem(Item::Parede(baixo)));
    assert!(
        s.selecao().contem(Item::Abertura(jan)),
        "a janela de seleção cobre a janela também"
    );
    let antes = s.historico().passos_desfazer();
    s.planta_com(|p, m| p.tecla(m, TeclaDeComando::Delete));
    assert!(
        !s.projeto().paredes().contem(baixo),
        "a parede devia sumir: {:?}",
        ultimas(&s)
    );
    assert!(!s.projeto().aberturas().contem(jan));
    assert_eq!(s.historico().passos_desfazer(), antes + 1, "um passo só");

    // Dois cliques: a parede e a janela entram na seleção da sessão.
    let Sala {
        mut s,
        baixo,
        janela: jan,
        ..
    } = sala();
    clicar(&mut s, 1000.0, 75.0);
    clicar(&mut s, 2450.0, 0.0);
    assert!(s.selecao().contem(Item::Parede(baixo)) && s.selecao().contem(Item::Abertura(jan)));
    s.planta_com(|p, m| p.tecla(m, TeclaDeComando::Delete));
    assert!(
        !s.projeto().paredes().contem(baixo),
        "parede e janela selecionadas: a parede devia sumir ({:?})",
        ultimas(&s)
    );
    assert!(!s.projeto().aberturas().contem(jan));
}

// ---------------------------------------------------------------- R2: comprimento mínimo

/// R2: mover a parede de baixo 3000 mm para cima junta as pontas das laterais (ligadas) e as deixaria
/// com comprimento zero. A operação é recusada com a mensagem, e nada muda.
#[test]
fn r2_mover_que_deixaria_parede_ligada_com_comprimento_zero_e_recusado() {
    let Sala {
        mut s,
        baixo,
        direita,
        esquerda,
        ..
    } = sala();
    let (antes_b, antes_d, antes_e) =
        (cantos(&s, baixo), cantos(&s, direita), cantos(&s, esquerda));
    let passos = s.historico().passos_desfazer();
    clicar(&mut s, 1000.0, 75.0);
    mover(&mut s, "0,0", "@0,3000");
    assert!(
        ultimas(&s)
            .iter()
            .any(|l| l.contains("precisa ter pelo menos")),
        "a recusa devia dizer o mínimo: {:?}",
        ultimas(&s)
    );
    assert_eq!(cantos(&s, baixo), antes_b, "a parede movida não muda");
    assert_eq!(cantos(&s, direita), antes_d, "a lateral não muda");
    assert_eq!(cantos(&s, esquerda), antes_e, "a lateral não muda");
    assert_eq!(
        s.historico().passos_desfazer(),
        passos,
        "sem passo de desfazer"
    );
}

/// R2 (esticar): esticar a ponta de baixo até (6000, 3000) junta a ponta da parede da direita, que
/// ficaria com comprimento zero. Recusado com a mensagem; nada muda.
#[test]
fn r2_esticar_que_deixaria_parede_ligada_com_comprimento_zero_e_recusado() {
    let Sala {
        mut s,
        baixo,
        direita,
        ..
    } = sala();
    let (antes_b, antes_d) = (cantos(&s, baixo), cantos(&s, direita));
    s.planta_com(|p, m| p.linha_enter(m, "S"));
    s.planta_com(|p, m| {
        p.arrastar_de_a(
            m,
            q(5700.0, -200.0),
            q(5500.0, 200.0),
            Modificadores::NENHUM,
        )
    });
    s.planta_com(|p, m| p.tecla(m, TeclaDeComando::Enter));
    s.planta_com(|p, m| p.linha_enter(m, "6000,0"));
    s.planta_com(|p, m| p.linha_enter(m, "@0,3000"));
    assert!(
        ultimas(&s)
            .iter()
            .any(|l| l.contains("precisa ter pelo menos")),
        "{:?}",
        ultimas(&s)
    );
    assert_eq!(cantos(&s, baixo), antes_b);
    assert_eq!(cantos(&s, direita), antes_d);
}

// ---------------------------------------------------------------- R3: parede em T

/// R3: uma parede que encosta no MEIO da parede movida (um T, não um canto) acompanha o movimento na
/// perpendicular. Mover a parede de baixo 500 mm para fora leva a divisória junto, sem vão; para
/// dentro, a divisória também acompanha (não atravessa a parede).
#[test]
fn r3_parede_em_t_acompanha_o_movimento_na_perpendicular() {
    let mut divisoria = None;
    let mut sala = sala_com(|tx, amb, _, _| {
        divisoria = Some(tx.inserir(parede(amb, pt(4000.0, 0.0), pt(4000.0, 3000.0))));
    });
    let divisoria = divisoria.expect("divisória");
    let s = &mut sala.s;
    clicar(s, 1000.0, 75.0);
    assert!(s.selecao().contem(Item::Parede(sala.baixo)));
    mover(s, "0,0", "@0,-500");
    assert_eq!(cantos(s, sala.baixo), ((0.0, -500.0), (6000.0, -500.0)));
    assert_eq!(
        cantos(s, divisoria),
        ((4000.0, -500.0), (4000.0, 3000.0)),
        "a divisória em T acompanha a parede movida"
    );
    // Para dentro: a divisória sobe junto (a ponta acompanha a parede, não a atravessa).
    clicar(s, 1000.0, -575.0);
    mover(s, "0,-500", "@0,1000");
    assert_eq!(cantos(s, sala.baixo), ((0.0, 500.0), (6000.0, 500.0)));
    assert_eq!(cantos(s, divisoria).0, (4000.0, 500.0));
}

/// R3 (S5): a face em T é a da parede pelo lado de referência, e não só a meia espessura. Parede de
/// baixo Direito (corpo de y 0 a 150): a divisória encostada na face de dentro (y = 150) acompanha o
/// movimento. Parede de baixo Esquerdo (corpo de y -150 a 0): a divisória encostada na face de fora
/// (y = -150) acompanha, e a ponta a 75 mm do eixo, do lado sem corpo, não é uma face: não anda.
#[test]
fn r3_t_na_face_segue_o_lado_de_referencia() {
    let mut divisoria = None;
    let mut sala = sala_com(|tx, amb, baixo, _| {
        tx.alterar(baixo, |w| w.lado_referencia = LadoReferencia::Direito)
            .unwrap();
        divisoria = Some(tx.inserir(parede(amb, pt(4000.0, 150.0), pt(4000.0, 3000.0))));
    });
    let divisoria = divisoria.expect("divisória");
    let s = &mut sala.s;
    clicar(s, 1000.0, 150.0);
    assert!(s.selecao().contem(Item::Parede(sala.baixo)));
    mover(s, "0,0", "@0,-500");
    assert_eq!(cantos(s, sala.baixo).0, (0.0, -500.0), "{:?}", ultimas(s));
    assert_eq!(
        cantos(s, divisoria),
        ((4000.0, -350.0), (4000.0, 3000.0)),
        "Direito: a divisória na face de dentro acompanha"
    );

    let mut fora = None;
    let mut livre = None;
    let mut sala = sala_com(|tx, amb, baixo, _| {
        tx.alterar(baixo, |w| w.lado_referencia = LadoReferencia::Esquerdo)
            .unwrap();
        fora = Some(tx.inserir(parede(amb, pt(4000.0, -150.0), pt(4000.0, -3000.0))));
        livre = Some(tx.inserir(parede(amb, pt(5000.0, 75.0), pt(5000.0, 3000.0))));
    });
    let (fora, livre) = (
        fora.expect("divisória de fora"),
        livre.expect("divisória livre"),
    );
    let s = &mut sala.s;
    clicar(s, 1000.0, -150.0);
    assert!(s.selecao().contem(Item::Parede(sala.baixo)));
    mover(s, "0,0", "@0,-500");
    assert_eq!(cantos(s, sala.baixo).0, (0.0, -500.0), "{:?}", ultimas(s));
    assert_eq!(
        cantos(s, fora).0,
        (4000.0, -650.0),
        "Esquerdo: a divisória na face de fora acompanha"
    );
    assert_eq!(
        cantos(s, livre),
        ((5000.0, 75.0), (5000.0, 3000.0)),
        "Esquerdo: a ponta a 75 mm do lado sem corpo não é face e não anda"
    );
}

/// R3 (S6): a divisória inclinada em T estica ao longo da própria direção: a ponta que encosta na
/// parede movida anda até a reta nova da face (ou do eixo), e a outra ponta fica. O ângulo não muda.
/// Divisória (4000,0)-(5000,3000) com a ponta no eixo da parede de baixo; mover @0,-500 leva a ponta
/// até y = -500 sobre a mesma reta: x = 4000 - 500/3 = 3833,33.
#[test]
fn r3_divisoria_inclinada_em_t_estica_mantendo_a_direcao() {
    let mut divisoria = None;
    let mut sala = sala_com(|tx, amb, _, _| {
        divisoria = Some(tx.inserir(parede(amb, pt(4000.0, 0.0), pt(5000.0, 3000.0))));
    });
    let divisoria = divisoria.expect("divisória");
    let s = &mut sala.s;
    clicar(s, 1000.0, 75.0);
    assert!(s.selecao().contem(Item::Parede(sala.baixo)));
    mover(s, "0,0", "@0,-500");
    assert_eq!(cantos(s, sala.baixo).0, (0.0, -500.0), "{:?}", ultimas(s));
    let ((x0, y0), (x1, y1)) = cantos(s, divisoria);
    assert!(
        (x0 - 3833.333).abs() < 1e-2 && (y0 + 500.0).abs() < 1e-6,
        "a ponta vai pela reta da divisória: ({x0:.3}, {y0:.3})"
    );
    assert_eq!((x1, y1), (5000.0, 3000.0), "a outra ponta fica");
    // A direção continua a mesma: a razão dy/dx não muda (3000 / 1000 = 3).
    assert!(
        ((y1 - y0) / (x1 - x0) - 3.0).abs() < 1e-9,
        "a divisória não gira"
    );
}

/// R3 (S6): a divisória que corre paralela à parede movida, encostada na face dela, não tem como
/// acompanhar (a reta nova da face não a cruza). O movimento é recusado com a mensagem, e nada muda.
#[test]
fn r3_divisoria_paralela_na_face_recusa_o_movimento_com_mensagem() {
    let mut paralela = None;
    let mut sala = sala_com(|tx, amb, _, _| {
        paralela = Some(tx.inserir(parede(amb, pt(4000.0, 75.0), pt(5000.0, 75.0))));
    });
    let paralela = paralela.expect("paralela");
    let s = &mut sala.s;
    let antes = (cantos(s, sala.baixo), cantos(s, paralela));
    clicar(s, 1000.0, 75.0);
    assert!(s.selecao().contem(Item::Parede(sala.baixo)));
    mover(s, "0,0", "@0,-500");
    assert_eq!(
        (cantos(s, sala.baixo), cantos(s, paralela)),
        antes,
        "nada muda"
    );
    assert!(
        ultimas(s).iter().any(|l| l.contains("paralela")),
        "{:?}",
        ultimas(s)
    );
}

// ---------------------------------------------------------------- R4: posição no início que anda

/// R4: a janela de uma parede LIGADA, cujo início anda com o movimento da parede de baixo, fica no
/// mesmo lugar físico da obra. A posição é medida a partir do início, então ela é corrigida: a
/// janela da direita (de y 1000 a 1900) continua de y 1000 a 1900 com o início em y 500.
#[test]
fn r4_janela_da_parede_ligada_fica_no_mesmo_lugar_quando_o_inicio_anda() {
    let mut jd = None;
    let mut sala = sala_com(|tx, _, _, direita| {
        jd = Some(tx.inserir(janela(direita, 1000.0)));
    });
    let jd = jd.expect("janela");
    let s = &mut sala.s;
    clicar(s, 1000.0, 75.0);
    mover(s, "0,0", "@0,500");
    assert_eq!(cantos(s, sala.direita), ((6000.0, 500.0), (6000.0, 3000.0)));
    assert_eq!(
        s.projeto().aberturas().obter(jd).unwrap().posicao,
        500.0,
        "a janela continua de y 1000 a 1900 (500 a partir do novo início)"
    );
}

/// R4: o mesmo com um ponto (tomada) apoiado na parede ligada: ele fica no lugar na obra.
#[test]
fn r4_ponto_da_parede_ligada_fica_no_mesmo_lugar_quando_o_inicio_anda() {
    let mut ponto = None;
    let mut sala = sala_com(|tx, _, _, direita| {
        ponto = Some(tx.inserir(modelo::Ponto {
            tipo: modelo::TipoDePonto::TomadaBaixa,
            apoio: modelo::ApoioDoPonto::Parede {
                parede: direita,
                posicao: 1000.0,
                lado_referencia: true,
            },
            altura: Some(300.0),
            cano: Vec::new(),
            potencia_w: None,
            comandos: Vec::new(),
            circuito: None,
            observacao: String::new(),
            fase: Fase::Existente,
            etiquetas: Vec::new(),
        }));
    });
    let ponto = ponto.expect("ponto");
    let s = &mut sala.s;
    clicar(s, 1000.0, 75.0);
    mover(s, "0,0", "@0,500");
    let apoio = s.projeto().pontos().obter(ponto).unwrap().apoio.clone();
    assert!(
        matches!(apoio, modelo::ApoioDoPonto::Parede { posicao, .. } if posicao == 500.0),
        "a tomada continua no mesmo lugar (500 a partir do novo início): {apoio:?}"
    );
}

/// R4 (esticar): esticar o início de 0 para 2500 mm leva a janela (de x 2000 a 2900) para fora da
/// parede: é recusado com a mensagem, e nada muda. Esticar só um pouco (início em -500) mantém a
/// janela no mesmo lugar, com posição 2500.
#[test]
fn r4_esticar_o_inicio_mantem_a_janela_ou_recusa() {
    let Sala {
        mut s,
        baixo,
        janela: jan,
        ..
    } = sala();
    s.planta_com(|p, m| p.linha_enter(m, "S"));
    s.planta_com(|p, m| {
        p.arrastar_de_a(m, q(500.0, -200.0), q(300.0, 200.0), Modificadores::NENHUM)
    });
    s.planta_com(|p, m| p.tecla(m, TeclaDeComando::Enter));
    s.planta_com(|p, m| p.linha_enter(m, "0,0"));
    s.planta_com(|p, m| p.linha_enter(m, "@-500,0"));
    assert_eq!(cantos(&s, baixo), ((-500.0, 0.0), (6000.0, 0.0)));
    assert_eq!(
        s.projeto().aberturas().obter(jan).unwrap().posicao,
        2500.0,
        "a janela continua em x 2000 a 2900"
    );

    // Agora o início vai para 2500: a janela (x 2000) sairia da parede. Recusado, nada muda.
    s.planta_com(|p, m| p.linha_enter(m, "S"));
    s.planta_com(|p, m| {
        p.arrastar_de_a(
            m,
            q(-400.0, -200.0),
            q(-600.0, 200.0),
            Modificadores::NENHUM,
        )
    });
    s.planta_com(|p, m| p.tecla(m, TeclaDeComando::Enter));
    s.planta_com(|p, m| p.linha_enter(m, "-500,0"));
    s.planta_com(|p, m| p.linha_enter(m, "@3000,0"));
    assert!(
        ultimas(&s).iter().any(|l| l.contains("sairia da parede")),
        "{:?}",
        ultimas(&s)
    );
    assert_eq!(
        cantos(&s, baixo),
        ((-500.0, 0.0), (6000.0, 0.0)),
        "recusado"
    );
    assert_eq!(s.projeto().aberturas().obter(jan).unwrap().posicao, 2500.0);
}

// ---------------------------------------------------------------- R5: marcas A DEFINIR

fn etiqueta(s: &mut Sessao, nome: &str) -> Id<modelo::Etiqueta> {
    s.aplicar_no_projeto(|p| {
        p.transacao("etiqueta", |tx| {
            Ok(tx.inserir(modelo::Etiqueta {
                nome: nome.to_owned(),
                cor: [255, 0, 0],
                visivel: true,
            }))
        })
    })
    .unwrap()
}

/// R5: a largura provisória não confirma a altura nem o peitoril. Editar só a largura deixa as duas
/// marcas "A DEFINIR" (o painel as mostra), e mudar a altura tira só a da altura.
#[test]
fn r5_editar_so_a_largura_nao_tira_a_definir_de_altura_nem_de_peitoril() {
    let Sala {
        mut s, janela: jan, ..
    } = sala();
    let ea = etiqueta(&mut s, modelo::ETIQUETA_A_DEFINIR_ALTURA);
    let ep = etiqueta(&mut s, modelo::ETIQUETA_A_DEFINIR_PEITORIL);
    s.aplicar_no_projeto(|p| {
        p.transacao("marcas", |tx| {
            tx.alterar(jan, |a| {
                a.etiquetas.push(ea);
                a.etiquetas.push(ep);
            })
        })
    })
    .unwrap();
    let marcadas = CamposADefinir {
        altura: true,
        peitoril: true,
    };
    assert_eq!(s.campos_a_definir_da_abertura(jan), marcadas);

    let mut v = s.propriedades_da_abertura(jan).unwrap();
    v.largura = 1000.0;
    s.editar_abertura(jan, v).unwrap();
    let a = s.projeto().aberturas().obter(jan).unwrap();
    assert_eq!(
        (a.altura, a.peitoril),
        (1100.0, 900.0),
        "valores provisórios intactos"
    );
    assert_eq!(
        s.campos_a_definir_da_abertura(jan),
        marcadas,
        "editar a largura não tira a marca da altura nem a do peitoril"
    );

    let mut v = s.propriedades_da_abertura(jan).unwrap();
    v.altura = 1200.0;
    s.editar_abertura(jan, v).unwrap();
    assert_eq!(
        s.campos_a_definir_da_abertura(jan),
        CamposADefinir {
            altura: false,
            peitoril: true
        },
        "mudar a altura tira só a marca da altura"
    );
}

/// R5 (parede): a espessura não tira a marca "A DEFINIR" da altura; a altura, sim.
#[test]
fn r5_parede_editar_a_espessura_nao_tira_a_definir_da_altura() {
    let Sala { mut s, baixo, .. } = sala();
    let ea = etiqueta(&mut s, modelo::ETIQUETA_A_DEFINIR_ALTURA);
    s.aplicar_no_projeto(|p| {
        p.transacao("marca", |tx| tx.alterar(baixo, |w| w.etiquetas.push(ea)))
    })
    .unwrap();
    assert!(s.campos_a_definir_da_parede(baixo).altura);
    let mut v = s.propriedades_da_parede(baixo).unwrap();
    v.espessura = 200.0;
    s.editar_parede(baixo, v).unwrap();
    assert!(
        s.campos_a_definir_da_parede(baixo).altura,
        "a espessura mudou e a altura continua provisória"
    );
    let mut v = s.propriedades_da_parede(baixo).unwrap();
    v.altura = 2500.0;
    s.editar_parede(baixo, v).unwrap();
    assert!(!s.campos_a_definir_da_parede(baixo).altura);
}

// ---------------------------------------------------------------- R6: topo da parede

/// R6: o painel recusa a abertura que passa do topo da parede (peitoril + altura > altura da parede,
/// a mesma regra do ABR), e a parede que baixaria abaixo do topo de uma abertura dela. Nada muda. Uma
/// abertura que chega exatamente ao topo é aceita.
#[test]
fn r6_painel_recusa_abertura_acima_do_topo_e_parede_baixa_demais() {
    let Sala {
        mut s,
        baixo,
        janela: jan,
        ..
    } = sala();
    let mut v = s.propriedades_da_abertura(jan).unwrap();
    v.peitoril = 2000.0; // 2000 + 1100 = 3100 > 2700
    let erro = s
        .editar_abertura(jan, v.clone())
        .expect_err("a abertura acima do topo devia ser recusada");
    assert!(erro.contains("passa do topo da parede"), "{erro}");
    assert_eq!(s.projeto().aberturas().obter(jan).unwrap().peitoril, 900.0);

    v.peitoril = 1600.0; // 1600 + 1100 = 2700: chega exatamente ao topo
    s.editar_abertura(jan, v)
        .expect("a abertura que chega ao topo é aceita");

    let mut w = s.propriedades_da_parede(baixo).unwrap();
    w.altura = 1500.0; // a janela vai até 1600 + 1100 = 2700
    let erro = s
        .editar_parede(baixo, w)
        .expect_err("a parede baixa demais devia ser recusada");
    assert!(erro.contains("mais baixa que uma abertura"), "{erro}");
    assert_eq!(s.projeto().paredes().obter(baixo).unwrap().altura, 2700.0);
}

/// R6 (S7): a conferência do topo só recusa a mudança que piora. Parede de 2000 mm com porta de
/// 2100 mm (um arquivo antigo, ou um IFC com pé-direito baixo): trocar só a fase da parede, ou só a
/// posição da porta, é aceito, porque o topo não muda. Piorar (a parede baixa mais, ou a porta sobe)
/// continua recusado.
#[test]
fn r6_so_recusa_a_mudanca_que_piora_o_topo() {
    let mut porta = None;
    let mut sala = sala_com(|tx, _, baixo, _| {
        tx.alterar(baixo, |w| w.altura = 2000.0).unwrap();
        porta = Some(tx.inserir(Abertura {
            parede: baixo,
            tipo: TipoAbertura::Porta,
            posicao: 300.0,
            largura: 900.0,
            altura: 2100.0,
            peitoril: 0.0,
            sentido: None,
            detalhe: None,
            fase: Fase::Existente,
            etiquetas: Vec::new(),
        }));
    });
    let porta = porta.expect("porta");
    let s = &mut sala.s;

    let mut w = s.propriedades_da_parede(sala.baixo).unwrap();
    w.fase = Fase::Demolir;
    s.editar_parede(sala.baixo, w)
        .expect("trocar só a fase de uma parede com abertura acima do topo é aceito");

    let mut v = s.propriedades_da_abertura(porta).unwrap();
    v.posicao = 3000.0;
    s.editar_abertura(porta, v)
        .expect("mover a porta que já passava do topo é aceito");
    assert_eq!(
        s.projeto().aberturas().obter(porta).unwrap().posicao,
        3000.0
    );

    let mut w = s.propriedades_da_parede(sala.baixo).unwrap();
    w.altura = 1900.0;
    let erro = s
        .editar_parede(sala.baixo, w)
        .expect_err("baixar a parede abaixo da porta é recusado");
    assert!(erro.contains("mais baixa que uma abertura"), "{erro}");

    let mut v = s.propriedades_da_abertura(porta).unwrap();
    v.altura = 2300.0;
    let erro = s
        .editar_abertura(porta, v)
        .expect_err("subir a porta acima do topo é recusado");
    assert!(erro.contains("passa do topo da parede"), "{erro}");
}

// ---------------------------------------------------------------- R7: lado de referência

/// Os cantos e o lado de referência de uma parede: o corpo, em y (a parede da sala é horizontal),
/// vai de `axis + f[0]` a `axis + f[1]`, com `f` conforme o lado (Esquerdo: [-e, 0]; Direito: [0, e]).
fn corpo_em_y(s: &Sessao, id: Id<Parede>) -> (f64, f64) {
    let w = s.projeto().paredes().obter(id).expect("parede");
    let e = w.espessura;
    let f = match w.lado_referencia {
        LadoReferencia::Esquerdo => [-e, 0.0],
        LadoReferencia::Centro => [-e / 2.0, e / 2.0],
        LadoReferencia::Direito => [0.0, e],
    };
    (w.inicio.y + f[0], w.inicio.y + f[1])
}

/// O centro, em y, do símbolo de um ponto na planta gerada (a média das caixas das primitivas dele).
fn y_do_simbolo(s: &Sessao, nivel: Id<Nivel>, ponto: Id<Ponto>) -> f64 {
    let v = gerar_planta(
        s.projeto(),
        Escopo::Nivel(Some(nivel)),
        &ParametrosVista::default(),
    );
    let ex = Exibicao::montar(&v.documento, &OpcoesExibicao::default());
    let mut ys = Vec::new();
    for p in &ex.primitivas {
        let Some(o) = p.origem else { continue };
        if v.origens.get(&o) != Some(&ponto.uuid()) {
            continue;
        }
        if let Some((a, b)) = cad2d::selecao::caixa_da_primitiva(p) {
            ys.push((a.y + b.y) / 2.0);
        }
    }
    assert!(!ys.is_empty(), "o símbolo do ponto devia estar na planta");
    ys.iter().sum::<f64>() / ys.len() as f64
}

/// R7: trocar o lado de referência Esquerdo -> Direito mantém a parede física no lugar: o corpo
/// continua de y -150 a 0, a tomada continua na mesma face (o símbolo no mesmo y) e a porta continua
/// abrindo para o mesmo lado da obra (o sentido que aponta para a referência é invertido, porque a
/// referência mudou de face).
#[test]
fn r7_trocar_lado_de_referencia_mantem_parede_tomada_e_porta_no_lugar() {
    let mut ponto = None;
    let mut porta = None;
    let mut sala = sala_com(|tx, amb, baixo, _| {
        let _ = amb;
        tx.alterar(baixo, |w| w.lado_referencia = LadoReferencia::Esquerdo)
            .unwrap();
        ponto = Some(tx.inserir(modelo::Ponto {
            tipo: modelo::TipoDePonto::TomadaBaixa,
            apoio: modelo::ApoioDoPonto::Parede {
                parede: baixo,
                posicao: 4000.0,
                lado_referencia: true,
            },
            altura: Some(300.0),
            cano: Vec::new(),
            potencia_w: None,
            comandos: Vec::new(),
            circuito: None,
            observacao: String::new(),
            fase: Fase::Existente,
            etiquetas: Vec::new(),
        }));
        porta = Some(tx.inserir(Abertura {
            parede: baixo,
            tipo: TipoAbertura::Porta,
            posicao: 500.0,
            largura: 900.0,
            altura: 2100.0,
            peitoril: 0.0,
            sentido: Some(SentidoAbertura {
                dobradica: modelo::LadoPorta::Esquerda,
                abre_para_referencia: true,
            }),
            detalhe: None,
            fase: Fase::Existente,
            etiquetas: Vec::new(),
        }));
    });
    let (ponto, porta) = (ponto.expect("ponto"), porta.expect("porta"));
    let (nivel, baixo) = (sala.nivel, sala.baixo);
    let s = &mut sala.s;
    let y_antes = y_do_simbolo(s, nivel, ponto);
    assert_eq!(corpo_em_y(s, baixo), (-150.0, 0.0));

    let mut w = s.propriedades_da_parede(baixo).unwrap();
    w.lado_referencia = LadoReferencia::Direito;
    s.editar_parede(baixo, w).unwrap();

    assert_eq!(
        corpo_em_y(s, baixo),
        (-150.0, 0.0),
        "o corpo da parede não anda"
    );
    let y_depois = y_do_simbolo(s, nivel, ponto);
    assert!(
        (y_antes - y_depois).abs() < 1e-6,
        "a tomada passou de face: y {y_antes:.1} -> {y_depois:.1}"
    );
    let apoio = s.projeto().pontos().obter(ponto).unwrap().apoio.clone();
    assert!(
        matches!(
            apoio,
            modelo::ApoioDoPonto::Parede {
                lado_referencia: false,
                ..
            }
        ),
        "o lado da tomada é invertido com a referência: {apoio:?}"
    );
    let sentido = s
        .projeto()
        .aberturas()
        .obter(porta)
        .unwrap()
        .sentido
        .unwrap();
    assert!(
        !sentido.abre_para_referencia,
        "a porta continua abrindo para o mesmo lado da obra"
    );
    // Desfazer devolve a parede, a tomada e a porta.
    s.desfazer();
    assert_eq!(corpo_em_y(s, baixo), (-150.0, 0.0));
    assert!(matches!(
        s.projeto().pontos().obter(ponto).unwrap().apoio,
        modelo::ApoioDoPonto::Parede {
            lado_referencia: true,
            ..
        }
    ));
}

/// A posição (x, y) do centro do símbolo ou da primitiva de um objeto na planta gerada.
fn centro_do_simbolo(s: &Sessao, nivel: Id<Nivel>, uuid: modelo::Uuid) -> (f64, f64) {
    let v = gerar_planta(
        s.projeto(),
        Escopo::Nivel(Some(nivel)),
        &ParametrosVista::default(),
    );
    let ex = Exibicao::montar(&v.documento, &OpcoesExibicao::default());
    let (mut sx, mut sy, mut n) = (0.0, 0.0, 0.0);
    for p in &ex.primitivas {
        let Some(o) = p.origem else { continue };
        if v.origens.get(&o) != Some(&uuid) {
            continue;
        }
        if let Some((a, b)) = cad2d::selecao::caixa_da_primitiva(p) {
            sx += (a.x + b.x) / 2.0;
            sy += (a.y + b.y) / 2.0;
            n += 1.0;
        }
    }
    assert!(n > 0.0, "o objeto devia estar na planta");
    (sx / n, sy / n)
}

/// O desenho de uma porta de giro na planta gerada, em coordenadas do mundo: a dobradiça (o centro
/// do arco), a ponta aberta da folha (o ponto mais longe da dobradiça) e todos os pontos das
/// primitivas da porta.
struct DesenhoDaPorta {
    dobradica: (f64, f64),
    ponta: (f64, f64),
    pontos: Vec<(f64, f64)>,
}

fn desenho_da_porta(s: &Sessao, nivel: Id<Nivel>, uuid: modelo::Uuid) -> DesenhoDaPorta {
    let v = gerar_planta(
        s.projeto(),
        Escopo::Nivel(Some(nivel)),
        &ParametrosVista::default(),
    );
    let ex = Exibicao::montar(&v.documento, &OpcoesExibicao::default());
    let mut pontos = Vec::new();
    let mut dobradica = None;
    for p in &ex.primitivas {
        let Some(o) = p.origem else { continue };
        if v.origens.get(&o) != Some(&uuid) {
            continue;
        }
        match &p.forma {
            FormaPrimitiva::Segmento { a, b } => {
                pontos.push((a.x, a.y));
                pontos.push((b.x, b.y));
            }
            FormaPrimitiva::Poligono {
                pontos: vertices, ..
            } => {
                pontos.extend(vertices.iter().map(|q| (q.x, q.y)));
            }
            FormaPrimitiva::Arco { centro, .. } => {
                dobradica = Some((centro.x, centro.y));
            }
            _ => {}
        }
    }
    let dobradica = dobradica.expect("a porta de giro tem arco, com a dobradiça no centro");
    let ponta = pontos
        .iter()
        .copied()
        .max_by(|a, b| {
            let da = (a.0 - dobradica.0).hypot(a.1 - dobradica.1);
            let db = (b.0 - dobradica.0).hypot(b.1 - dobradica.1);
            da.total_cmp(&db)
        })
        .expect("a folha tem pontos");
    DesenhoDaPorta {
        dobradica,
        ponta,
        pontos,
    }
}

fn perto_de(a: (f64, f64), b: (f64, f64)) -> bool {
    (a.0 - b.0).hypot(a.1 - b.1) < 1e-6
}

/// Cada ponto de `a` tem um igual em `b` e o contrário também (os desenhos são o mesmo conjunto).
fn mesmos_pontos(a: &[(f64, f64)], b: &[(f64, f64)]) -> bool {
    a.len() == b.len()
        && a.iter().all(|p| b.iter().any(|q| perto_de(*p, *q)))
        && b.iter().all(|p| a.iter().any(|q| perto_de(*p, *q)))
}

/// R7 (S1): trocar o lado de referência da parede de baixo não leva junto as divisórias em T. A face
/// física delas não anda: a divisória fica como está. A ligada no canto (a parede da direita, que
/// encosta na ponta de baixo) só tem a ponta que encosta deslizada até o eixo novo (R1); o resto dela
/// fica. Centro -> Esquerdo com a divisória encostada na face (y = 75; o eixo novo fica em y = 75), e
/// Esquerdo -> Direito com a divisória no eixo (y = 0; o eixo novo fica em y = -150).
#[test]
fn r7_trocar_lado_nao_leva_a_divisoria_em_t_so_desliza_a_ponta_da_ligada() {
    use LadoReferencia::{Centro, Direito, Esquerdo};
    for (de, para, y_do_t, y_eixo_novo) in [
        (Centro, Esquerdo, 75.0, 75.0),
        (Esquerdo, Direito, 0.0, -150.0),
    ] {
        let mut divisoria = None;
        let mut sala = sala_com(|tx, amb, baixo, _| {
            tx.alterar(baixo, |w| w.lado_referencia = de).unwrap();
            divisoria = Some(tx.inserir(parede(amb, pt(4000.0, y_do_t), pt(4000.0, 3000.0))));
        });
        let divisoria = divisoria.expect("divisória");
        let s = &mut sala.s;
        let corpo_antes = corpo_em_y(s, sala.baixo);
        let div_antes = cantos(s, divisoria);
        let ligada_antes = cantos(s, sala.direita);

        let mut w = s.propriedades_da_parede(sala.baixo).unwrap();
        w.lado_referencia = para;
        s.editar_parede(sala.baixo, w).unwrap();

        assert_eq!(
            corpo_em_y(s, sala.baixo),
            corpo_antes,
            "{de:?} -> {para:?}: o corpo fica"
        );
        assert_eq!(
            cantos(s, divisoria),
            div_antes,
            "{de:?} -> {para:?}: a divisória em T fica"
        );
        // A ligada da direita começa no canto de baixo: a ponta que encosta vai até o eixo novo; a
        // outra ponta fica.
        assert_eq!(
            cantos(s, sala.direita),
            ((6000.0, y_eixo_novo), ligada_antes.1),
            "{de:?} -> {para:?}: a ponta da ligada desliza até o eixo novo, a outra fica"
        );
    }
}

/// R7 (S7): a fachada em dois trechos colineares (0 a 3000 e 3000 a 6000, Esquerdo). Trocar o lado
/// do primeiro não mexe no segundo, que ninguém editou: ele fica exatamente como estava. O primeiro
/// fica com o corpo no mesmo lugar (y de -150 a 0).
#[test]
fn r7_trecho_colinear_vizinho_nao_fica_torto() {
    let mut projeto = Projeto::novo("Teste");
    let ((nivel, a, b), _) = projeto
        .transacao("fachada", |tx| {
            let nivel = tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 2700.0,
                ordem: 0,
                etiquetas: Vec::new(),
            });
            let amb = tx.inserir(Ambiente {
                nome: "Sala".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: Some(nivel),
                etiquetas: Vec::new(),
                codigo: 0,
            });
            let a = tx.inserir(Parede {
                lado_referencia: LadoReferencia::Esquerdo,
                ..parede(amb, pt(0.0, 0.0), pt(3000.0, 0.0))
            });
            let b = tx.inserir(Parede {
                lado_referencia: LadoReferencia::Esquerdo,
                ..parede(amb, pt(3000.0, 0.0), pt(6000.0, 0.0))
            });
            Ok((nivel, a, b))
        })
        .unwrap();
    let mut s = Sessao::com_projeto(projeto);
    s.planta_com(|p, _| p.mostrar(QueMostrar::Planta(Escopo::Nivel(Some(nivel)))));
    let (b_antes, corpo_b_antes) = (cantos(&s, b), corpo_em_y(&s, b));

    let mut w = s.propriedades_da_parede(a).unwrap();
    w.lado_referencia = LadoReferencia::Direito;
    s.editar_parede(a, w).unwrap();

    assert_eq!(cantos(&s, b), b_antes, "o trecho vizinho não muda");
    assert_eq!(corpo_em_y(&s, b), corpo_b_antes);
    assert_eq!(
        corpo_em_y(&s, a),
        (-150.0, 0.0),
        "o corpo do trecho editado fica"
    );
    assert_eq!(
        cantos(&s, a),
        ((0.0, -150.0), (3000.0, -150.0)),
        "só o eixo dele anda"
    );
}

/// R7 (S2): a porta de giro nas seis trocas de lado da referência. Corpo, tomada, dobradiça e ponta
/// da folha ficam no mesmo lugar da obra: a dobradiça não muda de batente e a porta não muda de lado
/// de abertura. Compara o desenho gerado, não só a marca do sentido.
#[test]
fn r7_porta_de_giro_nas_seis_trocas_de_lado_fica_no_lugar() {
    use LadoReferencia::{Centro, Direito, Esquerdo};
    for (de, para) in [
        (Esquerdo, Direito),
        (Esquerdo, Centro),
        (Centro, Direito),
        (Direito, Esquerdo),
        (Direito, Centro),
        (Centro, Esquerdo),
    ] {
        let mut ids = None;
        let mut sala = sala_com(|tx, amb, baixo, _| {
            let _ = amb;
            tx.alterar(baixo, |w| w.lado_referencia = de).unwrap();
            let tomada = tx.inserir(modelo::Ponto {
                tipo: modelo::TipoDePonto::TomadaBaixa,
                apoio: modelo::ApoioDoPonto::Parede {
                    parede: baixo,
                    posicao: 4000.0,
                    lado_referencia: true,
                },
                altura: Some(300.0),
                cano: Vec::new(),
                potencia_w: None,
                comandos: Vec::new(),
                circuito: None,
                observacao: String::new(),
                fase: Fase::Existente,
                etiquetas: Vec::new(),
            });
            let porta = tx.inserir(Abertura {
                parede: baixo,
                tipo: TipoAbertura::Porta,
                posicao: 300.0,
                largura: 900.0,
                altura: 2100.0,
                peitoril: 0.0,
                sentido: Some(SentidoAbertura {
                    dobradica: modelo::LadoPorta::Esquerda,
                    abre_para_referencia: true,
                }),
                detalhe: None,
                fase: Fase::Existente,
                etiquetas: Vec::new(),
            });
            ids = Some((tomada, porta));
        });
        let (tomada, porta) = ids.expect("tomada e porta");
        let (nivel, baixo) = (sala.nivel, sala.baixo);
        let s = &mut sala.s;
        let corpo_antes = corpo_em_y(s, baixo);
        let tomada_antes = centro_do_simbolo(s, nivel, tomada.uuid());
        let desenho_antes = desenho_da_porta(s, nivel, porta.uuid());

        let mut w = s.propriedades_da_parede(baixo).unwrap();
        w.lado_referencia = para;
        s.editar_parede(baixo, w).unwrap();

        let rotulo = format!("{de:?} -> {para:?}");
        assert_eq!(corpo_em_y(s, baixo), corpo_antes, "{rotulo}: o corpo fica");
        assert!(
            perto_de(centro_do_simbolo(s, nivel, tomada.uuid()), tomada_antes),
            "{rotulo}: a tomada fica"
        );
        let desenho = desenho_da_porta(s, nivel, porta.uuid());
        assert!(
            perto_de(desenho.dobradica, desenho_antes.dobradica),
            "{rotulo}: a dobradiça fica no mesmo batente ({:?} -> {:?})",
            desenho_antes.dobradica,
            desenho.dobradica
        );
        assert!(
            perto_de(desenho.ponta, desenho_antes.ponta),
            "{rotulo}: a ponta da folha fica ({:?} -> {:?})",
            desenho_antes.ponta,
            desenho.ponta
        );
        assert!(
            mesmos_pontos(&desenho.pontos, &desenho_antes.pontos),
            "{rotulo}: o desenho da porta é o mesmo"
        );
    }
}

/// Um segmento da planta, em mm do mundo: as duas pontas.
type Segmento = ((f64, f64), (f64, f64));

/// Os segmentos (em mm, do mundo) que um objeto desenha na planta gerada: o contorno de uma parede
/// (a origem é o uuid da parede) ou as linhas de uma janela (a origem é o uuid da janela).
fn segmentos_do_objeto(s: &Sessao, nivel: Id<Nivel>, uuid: modelo::Uuid) -> Vec<Segmento> {
    // Sem hachura e sem cotas: o que sobra de segmento com a origem da parede é o contorno dela.
    let parametros = ParametrosVista {
        hachura: EstiloDeHachura::Nenhuma,
        cotas: false,
        ..ParametrosVista::default()
    };
    let v = gerar_planta(s.projeto(), Escopo::Nivel(Some(nivel)), &parametros);
    let ex = Exibicao::montar(&v.documento, &OpcoesExibicao::default());
    let mut segs = Vec::new();
    for p in &ex.primitivas {
        let Some(o) = p.origem else { continue };
        if v.origens.get(&o) != Some(&uuid) {
            continue;
        }
        if let FormaPrimitiva::Segmento { a, b } = &p.forma {
            segs.push(((a.x, a.y), (b.x, b.y)));
        }
    }
    segs
}

/// As pontas dos segmentos, sem repetir (cada vértice uma vez).
fn vertices_distintos(segs: &[Segmento]) -> Vec<(f64, f64)> {
    let mut v: Vec<(f64, f64)> = Vec::new();
    for (a, b) in segs {
        for p in [*a, *b] {
            if !v.iter().any(|q| perto_de(*q, p)) {
                v.push(p);
            }
        }
    }
    v
}

/// Um contorno é fechado quando cada vértice é ponta de exatamente dois segmentos.
fn contorno_fechado(segs: &[Segmento]) -> bool {
    let pontas: Vec<(f64, f64)> = segs.iter().flat_map(|(a, b)| [*a, *b]).collect();
    pontas
        .iter()
        .all(|p| pontas.iter().filter(|q| perto_de(**q, *p)).count() == 2)
}

/// Canto em L (R7, troca de lado): a parede `a` vai de (3000,0) a (0,0) e a `b` de (3000,0) a
/// (3000,`fim_b`), as duas Centro de 150 mm, com o canto no início das duas. Uma janela de 900 mm,
/// de 1000 a 1900 mm do início, está em cada uma. `lado_a` é o lado de referência inicial de `a`.
struct Canto {
    s: Sessao,
    nivel: Id<Nivel>,
    a: Id<Parede>,
    b: Id<Parede>,
    janela_a: Id<Abertura>,
    janela_b: Id<Abertura>,
}

fn canto_em_l(fim_b: f64, lado_a: LadoReferencia) -> Canto {
    let mut projeto = Projeto::novo("Teste");
    let ((nivel, a, b, janela_a, janela_b), _) = projeto
        .transacao("canto", |tx| {
            let nivel = tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 2700.0,
                ordem: 0,
                etiquetas: Vec::new(),
            });
            let amb = tx.inserir(Ambiente {
                nome: "Sala".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: Some(nivel),
                etiquetas: Vec::new(),
                codigo: 0,
            });
            let a = tx.inserir(Parede {
                lado_referencia: lado_a,
                ..parede(amb, pt(3000.0, 0.0), pt(0.0, 0.0))
            });
            let b = tx.inserir(parede(amb, pt(3000.0, 0.0), pt(3000.0, fim_b)));
            let janela_a = tx.inserir(janela(a, 1000.0));
            let janela_b = tx.inserir(janela(b, 1000.0));
            Ok((nivel, a, b, janela_a, janela_b))
        })
        .unwrap();
    Canto {
        s: Sessao::com_projeto(projeto),
        nivel,
        a,
        b,
        janela_a,
        janela_b,
    }
}

/// O que a troca de lado não pode mudar na planta: o contorno das duas paredes (os vértices, e se ele
/// fecha) e as linhas das duas janelas.
struct FotoDoCanto {
    vertices: Vec<(f64, f64)>,
    fechado: bool,
    janelas: Vec<(f64, f64)>,
}

fn foto_do_canto(c: &Canto) -> FotoDoCanto {
    let mut contorno = segmentos_do_objeto(&c.s, c.nivel, c.a.uuid());
    contorno.extend(segmentos_do_objeto(&c.s, c.nivel, c.b.uuid()));
    let mut janelas = segmentos_do_objeto(&c.s, c.nivel, c.janela_a.uuid());
    janelas.extend(segmentos_do_objeto(&c.s, c.nivel, c.janela_b.uuid()));
    FotoDoCanto {
        vertices: vertices_distintos(&contorno),
        fechado: contorno_fechado(&contorno),
        janelas: vertices_distintos(&janelas),
    }
}

/// Posição do canto e das janelas (o estado que um desfazer tem de devolver).
type EstadoDoCanto = (((f64, f64), (f64, f64)), ((f64, f64), (f64, f64)), f64, f64);

fn estado_do_canto(c: &Canto) -> EstadoDoCanto {
    let pos = |j: Id<Abertura>| c.s.projeto().aberturas().obter(j).unwrap().posicao;
    (
        cantos(&c.s, c.a),
        cantos(&c.s, c.b),
        pos(c.janela_a),
        pos(c.janela_b),
    )
}

/// R7 (S6 / R1, R4): canto em L com as duas paredes Centro de 150 mm. Trocar o lado de referência de
/// uma delas (Centro -> Esquerdo -> Direito) desliza a ponta da outra até o eixo novo, e:
/// (a) os eixos continuam se encontrando no canto (distância < 0,01 mm);
/// (b) o contorno das paredes continua fechado e com os mesmos vértices do mundo, inclusive as
///     esquadrias externa (3075, -75) e interna (2925, 75);
/// (c) as janelas das duas paredes não mudam de lugar no mundo;
/// e o desfazer de cada troca volta tudo num passo só. Vale trocar a parede `a` ou a `b`.
#[test]
fn r7_troca_de_lado_num_canto_em_l_mantem_o_canto_a_janela_e_o_contorno() {
    use LadoReferencia::{Centro, Direito, Esquerdo};
    for editar_b in [false, true] {
        let mut c = canto_em_l(3000.0, Centro);
        let rotulo = |passo: u32| {
            format!(
                "trocando a parede {} (passo {passo})",
                if editar_b { "b" } else { "a" }
            )
        };
        let antes = foto_do_canto(&c);
        let inicial = estado_do_canto(&c);
        assert!(antes.fechado, "o canto de partida já devia estar fechado");
        assert!(
            antes.vertices.iter().any(|v| perto_de(*v, (3075.0, -75.0)))
                && antes.vertices.iter().any(|v| perto_de(*v, (2925.0, 75.0))),
            "o canto de partida devia ter as esquadrias (3075, -75) e (2925, 75)"
        );

        let x = if editar_b { c.b } else { c.a };
        let trocar = |c: &mut Canto, lado: LadoReferencia| {
            let mut w = c.s.propriedades_da_parede(x).unwrap();
            w.lado_referencia = lado;
            c.s.editar_parede(x, w).unwrap();
        };
        let mut depois_do_passo = Vec::new();
        for (passo, lado) in [(1, Esquerdo), (2, Direito)] {
            trocar(&mut c, lado);
            let r = rotulo(passo);

            // (a) os eixos continuam se encontrando no canto.
            let ((ai, _), (bi, _)) = (cantos(&c.s, c.a), cantos(&c.s, c.b));
            assert!(
                (ai.0 - bi.0).hypot(ai.1 - bi.1) < 0.01,
                "{r}: o canto abriu: a {ai:?}, b {bi:?}"
            );
            // (b) o contorno continua fechado, com os mesmos vértices, e as esquadrias do canto.
            let depois = foto_do_canto(&c);
            assert!(depois.fechado, "{r}: o contorno das paredes abriu");
            assert!(
                mesmos_pontos(&depois.vertices, &antes.vertices),
                "{r}: os vértices do contorno mudaram: {:?} -> {:?}",
                antes.vertices,
                depois.vertices
            );
            // (c) as janelas das duas paredes não mudam de lugar no mundo.
            assert!(
                mesmos_pontos(&depois.janelas, &antes.janelas),
                "{r}: uma janela mudou de lugar no mundo"
            );
            depois_do_passo.push(estado_do_canto(&c));
        }

        // O desfazer da última troca volta ao estado do passo 1; o próximo, ao inicial.
        c.s.desfazer();
        assert_eq!(
            estado_do_canto(&c),
            depois_do_passo[0],
            "{}: um desfazer não voltou ao passo 1",
            rotulo(2)
        );
        c.s.desfazer();
        assert_eq!(
            estado_do_canto(&c),
            inicial,
            "{}: dois desfazeres não voltaram ao inicio",
            rotulo(2)
        );
    }
}

/// R1 (recusa): a ligada que ficaria abaixo do mínimo (10 mm) ou invertida recusa a troca com a
/// mensagem, e nada muda. A parede `a` começa Esquerdo; trocá-la para Centro leva o eixo a y = 75,
/// e a ponta da `b` (que vai de y 0 a `fim_b`) iria para y = 75: com `fim_b` = 80 sobram 5 mm; com
/// `fim_b` = 50 ela inverte.
#[test]
fn r7_troca_de_lado_que_encurta_a_ligada_abaixo_do_minimo_e_recusada() {
    use LadoReferencia::{Centro, Esquerdo};
    for fim_b in [80.0, 50.0] {
        let mut projeto = Projeto::novo("Teste");
        let ((nivel, a, b), _) = projeto
            .transacao("canto curto", |tx| {
                let nivel = tx.inserir(Nivel {
                    nome: "Térreo".into(),
                    elevacao: 0.0,
                    pe_direito: 2700.0,
                    ordem: 0,
                    etiquetas: Vec::new(),
                });
                let amb = tx.inserir(Ambiente {
                    nome: "Sala".into(),
                    pe_direito: 2700.0,
                    ordem: 0,
                    nivel: Some(nivel),
                    etiquetas: Vec::new(),
                    codigo: 0,
                });
                let a = tx.inserir(Parede {
                    lado_referencia: Esquerdo,
                    ..parede(amb, pt(3000.0, 0.0), pt(0.0, 0.0))
                });
                let b = tx.inserir(parede(amb, pt(3000.0, 0.0), pt(3000.0, fim_b)));
                Ok((nivel, a, b))
            })
            .unwrap();
        let mut s = Sessao::com_projeto(projeto);
        s.planta_com(|p, _| p.mostrar(QueMostrar::Planta(Escopo::Nivel(Some(nivel)))));
        let antes = (cantos(&s, a), cantos(&s, b));

        let mut w = s.propriedades_da_parede(a).unwrap();
        w.lado_referencia = Centro;
        let erro = s
            .editar_parede(a, w)
            .expect_err("a troca encurtaria a ligada abaixo do mínimo");
        assert!(erro.contains("precisa ter pelo menos 10 mm"), "{erro}");
        assert_eq!((cantos(&s, a), cantos(&s, b)), antes, "recusada: nada muda");
        assert_eq!(
            s.projeto().paredes().obter(a).unwrap().lado_referencia,
            Esquerdo
        );
    }
}

// ---------------------------------------------------------------- R8: referência por tipo de vista

/// Um desenho de referência (uma linha) de um ambiente, como o DWG da "Conferir planta".
fn referencia_do_ambiente(s: &mut Sessao, amb: Id<modelo::Ambiente>) {
    s.aplicar_no_projeto(|p| {
        p.transacao("referência", |tx| {
            let mut doc = modelo::Documento2D::novo();
            doc.modelo
                .push(modelo::Entidade2D::nova(modelo::Forma2D::Linha(
                    modelo::Linha {
                        inicio: modelo::Vetor3D::novo(0.0, 0.0, 0.0),
                        fim: modelo::Vetor3D::novo(6000.0, 0.0, 0.0),
                    },
                )));
            tx.inserir(modelo::Desenho2D {
                dono: modelo::DonoDesenho::Ambiente { ambiente: amb },
                nome: "Referência DWG".into(),
                documento: doc,
                origem: modelo::OrigemDesenho::Livre,
            });
            Ok(())
        })
    })
    .unwrap();
}

fn quantas_na_referencia(s: &mut Sessao) -> Option<usize> {
    s.planta_com(|p, m| p.quadro(m).referencia.map(|r| r.quantidade()))
}

/// R8: a referência (coordenadas da planta) não aparece por trás da elevação, que usa outras
/// coordenadas (x ao longo da parede, y a altura). Só a planta a mostra.
#[test]
fn r8_referencia_da_planta_nao_aparece_atras_da_elevacao() {
    let Sala {
        mut s, amb, baixo, ..
    } = sala();
    referencia_do_ambiente(&mut s, amb);
    s.planta_com(|p, _| {
        p.mostrar(QueMostrar::Elevacao {
            parede: baixo,
            olhando_para: Cardinal::Norte,
        })
    });
    assert_eq!(quantas_na_referencia(&mut s), None);
}

/// R8: a planta mostra só a referência dos ambientes do nível da vista. Com dois níveis, cada um
/// com o seu DWG, a planta de um nível não traz o DWG do outro.
#[test]
fn r8_planta_mostra_so_a_referencia_do_nivel_da_vista() {
    let Sala {
        mut s, amb, nivel, ..
    } = sala();
    referencia_do_ambiente(&mut s, amb);
    let (nivel2, amb2) = s
        .aplicar_no_projeto(|p| {
            p.transacao("segundo nível", |tx| {
                let nivel2 = tx.inserir(Nivel {
                    nome: "Pavimento".into(),
                    elevacao: 3000.0,
                    pe_direito: 2700.0,
                    ordem: 1,
                    etiquetas: Vec::new(),
                });
                let amb2 = tx.inserir(Ambiente {
                    nome: "Quarto".into(),
                    pe_direito: 2700.0,
                    ordem: 1,
                    nivel: Some(nivel2),
                    etiquetas: Vec::new(),
                    codigo: 0,
                });
                Ok((nivel2, amb2))
            })
        })
        .unwrap();
    referencia_do_ambiente(&mut s, amb2);

    s.planta_com(|p, _| p.mostrar(QueMostrar::Planta(Escopo::Nivel(Some(nivel)))));
    assert_eq!(
        quantas_na_referencia(&mut s),
        Some(1),
        "a planta do térreo traz só o DWG do térreo"
    );
    s.planta_com(|p, _| p.mostrar(QueMostrar::Planta(Escopo::Nivel(Some(nivel2)))));
    assert_eq!(quantas_na_referencia(&mut s), Some(1));
}

/// Reabre a sessão como um arquivo antigo: a parede que começa em `inicio` tem a ponta final no mesmo
/// ponto (comprimento zero). A edição do usuário não deixa isso (R2 do PR 139).
fn reabrir_com_parede_de_comprimento_zero(
    s: &Sessao,
    nivel: Id<Nivel>,
    inicio: (f64, f64),
) -> Sessao {
    let mut v = serde_json::to_value(s.projeto()).unwrap();
    fn zerar(v: &mut serde_json::Value, inicio: (f64, f64)) -> bool {
        match v {
            serde_json::Value::Object(m) => {
                let comeca_ali = m.get("inicio").is_some_and(|i| {
                    i.get("x").and_then(|x| x.as_f64()) == Some(inicio.0)
                        && i.get("y").and_then(|y| y.as_f64()) == Some(inicio.1)
                });
                if m.contains_key("lado_referencia") && m.contains_key("espessura") && comeca_ali {
                    let ponta = m["inicio"].clone();
                    m.insert("fim".into(), ponta);
                    return true;
                }
                m.values_mut().any(|x| zerar(x, inicio))
            }
            serde_json::Value::Array(a) => a.iter_mut().any(|x| zerar(x, inicio)),
            _ => false,
        }
    }
    assert!(zerar(&mut v, inicio), "a parede está no arquivo");
    let projeto: Projeto = serde_json::from_value(v).expect("o arquivo antigo abre");
    let mut nova = Sessao::com_projeto(projeto);
    nova.planta_com(|p, _| p.mostrar(QueMostrar::Planta(Escopo::Nivel(Some(nivel)))));
    nova
}

/// S8: a parede de comprimento zero de um arquivo antigo não tem corpo, mas a planta marca a ponta dela,
/// e o clique nessa marca a seleciona; o Delete a apaga. Antes ela ficava invisível e não se apagava.
#[test]
fn s8_parede_de_comprimento_zero_se_seleciona_e_se_apaga_na_planta() {
    let mut zero = None;
    let sala = sala_com(|tx, amb, _, _| {
        zero = Some(tx.inserir(parede(amb, pt(1000.0, 1500.0), pt(1100.0, 1500.0))));
    });
    let zero = zero.expect("parede");
    let mut s = reabrir_com_parede_de_comprimento_zero(&sala.s, sala.nivel, (1000.0, 1500.0));
    assert!(
        s.projeto()
            .paredes()
            .obter(zero)
            .is_some_and(|w| w.fim == w.inicio),
        "a parede ficou com comprimento zero"
    );
    clicar(&mut s, 1000.0, 1500.0);
    assert!(
        s.selecao().contem(Item::Parede(zero)),
        "a parede de comprimento zero devia ser selecionável na planta: {:?}",
        ultimas(&s)
    );
    s.planta_com(|p, m| p.tecla(m, TeclaDeComando::Delete));
    assert!(
        !s.projeto().paredes().contem(zero),
        "o Delete apaga a parede de comprimento zero: {:?}",
        ultimas(&s)
    );
}

/// S8: mover a parede de baixo com a parede de comprimento zero ligada (no canto (6000, 3000)) é recusado
/// com uma mensagem clara, sem o identificador (uuid) da parede; nada muda.
#[test]
fn s8_mover_a_vizinha_com_parede_de_comprimento_zero_ligada_da_mensagem_clara() {
    let mut zero = None;
    let sala = sala_com(|tx, amb, _, _| {
        zero = Some(tx.inserir(parede(amb, pt(6000.0, 3000.0), pt(6100.0, 3000.0))));
    });
    let _ = zero;
    let mut s = reabrir_com_parede_de_comprimento_zero(&sala.s, sala.nivel, (6000.0, 3000.0));
    let antes = (
        s.projeto().paredes().iter().count(),
        cantos(&s, sala.direita),
    );
    clicar(&mut s, 6050.0, 1500.0);
    assert!(s.selecao().contem(Item::Parede(sala.direita)));
    mover(&mut s, "0,0", "@500,0");
    let linha = ultimas(&s);
    assert!(
        linha
            .iter()
            .any(|l| l.contains("há uma parede de comprimento zero ligada; apague-a primeiro")),
        "{linha:?}"
    );
    assert!(
        linha.iter().all(|l| !l
            .split_whitespace()
            .any(|w| w.len() == 36 && w.matches('-').count() == 4)),
        "sem o identificador (uuid) na mensagem: {linha:?}"
    );
    assert_eq!(
        (
            s.projeto().paredes().iter().count(),
            cantos(&s, sala.direita)
        ),
        antes
    );
}

// ---------------------------------------------------------------- R9: apagar só o que a tela mostra

/// R9: o Delete e o E na planta só apagam o objeto do modelo que a planta gerada mostra agora. Com o
/// seletor em "Desenho livre" a parede selecionada (que a planta não desenha) fica. Voltando à planta,
/// o mesmo Delete apaga a parede.
#[test]
fn r9_delete_e_e_nao_apagam_objeto_do_modelo_que_a_planta_nao_mostra() {
    let Sala {
        mut s,
        baixo,
        nivel,
        ..
    } = sala();
    clicar(&mut s, 1000.0, 75.0);
    assert!(s.selecao().contem(Item::Parede(baixo)));

    s.planta_com(|p, _| p.mostrar(QueMostrar::Desenho));
    s.planta_com(|p, m| p.tecla(m, TeclaDeComando::Delete));
    assert!(
        s.projeto().paredes().contem(baixo),
        "o Delete no desenho livre não apaga a parede da planta gerada: {:?}",
        ultimas(&s)
    );
    s.planta_com(|p, m| p.linha_enter(m, "E"));
    assert!(
        s.projeto().paredes().contem(baixo),
        "o E no desenho livre não apaga a parede: {:?}",
        ultimas(&s)
    );

    // O E abriu o comando Apagar (pedindo seleção): cancela antes de voltar à planta.
    s.planta_com(|p, m| p.tecla(m, TeclaDeComando::Esc));
    // Voltando à planta do nível, a parede aparece e o Delete a apaga.
    s.planta_com(|p, _| p.mostrar(QueMostrar::Planta(Escopo::Nivel(Some(nivel)))));
    clicar(&mut s, 1000.0, 75.0);
    s.planta_com(|p, m| p.tecla(m, TeclaDeComando::Delete));
    assert!(!s.projeto().paredes().contem(baixo), "{:?}", ultimas(&s));
}

// ---------------------------------------------------------------- R10: cômodos e móveis

/// R10: mover uma parede não atualiza o contorno dos cômodos nem os móveis encostados (a limitação
/// fica documentada, sem implementar o acompanhamento). Com um cômodo no projeto, a linha de comando
/// avisa; sem nenhum, o aviso não aparece.
#[test]
fn r10_mover_parede_avisa_que_comodos_e_moveis_nao_acompanham() {
    let Sala {
        mut s,
        baixo,
        nivel,
        amb,
        ..
    } = sala();
    clicar(&mut s, 1000.0, 75.0);
    mover(&mut s, "0,0", "@0,500");
    assert_eq!(cantos(&s, baixo), ((0.0, 500.0), (6000.0, 500.0)));
    assert!(
        !ultimas(&s).iter().any(|l| l.contains("não acompanham")),
        "sem cômodo nem móvel não há o que avisar: {:?}",
        ultimas(&s)
    );

    s.aplicar_no_projeto(|p| {
        p.transacao("cômodo", |tx| {
            Ok(tx.inserir(modelo::Comodo {
                nome: "Sala".into(),
                nivel,
                ambiente: Some(amb),
                contorno: vec![
                    pt(0.0, 0.0),
                    pt(6000.0, 0.0),
                    pt(6000.0, 3000.0),
                    pt(0.0, 3000.0),
                ],
                pe_direito: None,
                etiquetas: Vec::new(),
                medidas_travadas: Vec::new(),
            }))
        })
    })
    .unwrap();
    clicar(&mut s, 1000.0, 575.0);
    assert!(s.selecao().contem(Item::Parede(baixo)));
    mover(&mut s, "0,500", "@0,500");
    assert!(
        ultimas(&s)
            .iter()
            .any(|l| l.contains("cômodos e móveis não acompanham")),
        "{:?}",
        ultimas(&s)
    );
}

// ---------------------------------------------------------------- R11: abertura além da parede

/// R11: mover a abertura além do começo da parede é recusado com a mensagem. Antes a posição era
/// cortada em 0 em silêncio e a linha dizia "1 objeto(s) alterado(s)".
#[test]
fn r11_mover_abertura_alem_da_parede_e_recusado() {
    let Sala {
        mut s, janela: jan, ..
    } = sala();
    clicar(&mut s, 2450.0, 0.0);
    assert!(s.selecao().contem(Item::Abertura(jan)));
    mover(&mut s, "2450,0", "@-5000,0");
    assert_eq!(
        s.projeto().aberturas().obter(jan).unwrap().posicao,
        2000.0,
        "recusado: a janela continua onde estava"
    );
    assert!(
        ultimas(&s).iter().any(|l| l.contains("sairia da parede")),
        "{:?}",
        ultimas(&s)
    );
}

// ---------------------------------------------------------------- R12: copiar e girar

/// R12: COPIAR e GIRAR com a parede do modelo selecionada não fazem nada no modelo, e a planta diz
/// que o comando ainda não existe para ela (use mover). Antes, a parede virava entidade do desenho
/// livre, e o comando terminava com "Esta entidade não está no modelo nem numa folha".
#[test]
fn r12_copiar_e_girar_com_parede_do_modelo_dao_mensagem_clara() {
    for (cmd, acao) in [("CO", "Copiar"), ("RO", "Girar")] {
        let Sala { mut s, baixo, .. } = sala();
        clicar(&mut s, 1000.0, 75.0);
        assert!(s.selecao().contem(Item::Parede(baixo)));
        let antes = cantos(&s, baixo);
        let passos = s.historico().passos_desfazer();
        s.planta_com(|p, m| p.linha_enter(m, cmd));
        let linha = ultimas(&s);
        assert!(
            linha
                .iter()
                .any(|l| l.contains(&format!("{acao} parede ainda não existe; use mover"))),
            "{cmd}: {linha:?}"
        );
        assert_eq!(cantos(&s, baixo), antes, "{cmd}: a parede não muda");
        assert_eq!(s.historico().passos_desfazer(), passos, "{cmd}: sem passo");
    }
}
