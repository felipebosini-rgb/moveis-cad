//! Mover o ponto de instalação pela planta: arrastar com o mouse e o comando `M`. Cenário de
//! `planta_ponto_tecnico.rs`: uma parede sul (0,0)-(4000,0), espessura 150, altura 2700, num cômodo
//! de (0,0) a (4000,3000), no nível "Térreo". Os cliques de criação são em (1000, 75), na face de
//! cima da parede, e em (2000, 1500), no piso do cômodo.

use cad2d::exibicao::{Exibicao, FormaPrimitiva};
use cad2d::vistas::Escopo;
use editor::planta::{BotaoDoMouse, Cardinal, OpcaoDeVista, QueMostrar, TeclaDeComando};
use editor::{Item, Modificadores, Sessao};
use modelo::{
    Abertura, Ambiente, ApoioDoPonto, CaminhoDoCano, Comodo, Etiqueta, Fase, Id, IdQualquer,
    LadoReferencia, Nivel, Parede, Ponto, Ponto2D, PontoPlanta, Projeto, SentidoDoCano,
    TipoAbertura, TipoDePonto, TrechoDoCano,
};

fn pt(x: f64, y: f64) -> PontoPlanta {
    PontoPlanta { x, y }
}

fn sessao_com_parede() -> (Sessao, Id<Nivel>, Id<Parede>) {
    let mut projeto = Projeto::novo("teste");
    let ((nivel, parede), _) = projeto
        .transacao("cena", |tx| {
            let nivel = tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 2700.0,
                ordem: 0,
                etiquetas: Vec::new(),
            });
            let ambiente = tx.inserir(Ambiente {
                nome: "Sala".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: Some(nivel),
                etiquetas: Vec::new(),
                codigo: 1,
            });
            let parede = tx.inserir(Parede {
                ambiente,
                nivel: Some(nivel),
                inicio: pt(0.0, 0.0),
                fim: pt(4000.0, 0.0),
                espessura: 150.0,
                altura: 2700.0,
                lado_referencia: LadoReferencia::Centro,
                fase: Fase::Existente,
                etiquetas: Vec::new(),
                material_face_esquerda: None,
                material_face_direita: None,
            });
            tx.inserir(Comodo {
                nome: "Sala".into(),
                nivel,
                ambiente: Some(ambiente),
                contorno: vec![
                    pt(0.0, 0.0),
                    pt(4000.0, 0.0),
                    pt(4000.0, 3000.0),
                    pt(0.0, 3000.0),
                ],
                pe_direito: None,
                etiquetas: Vec::new(),
                medidas_travadas: Vec::new(),
            });
            Ok((nivel, parede))
        })
        .unwrap();
    let mut s = Sessao::com_projeto(projeto);
    s.planta_com(|p, _| p.definir_tamanho(1000.0, 700.0));
    s.planta_com(|p, m| {
        p.escolher_vista(m, OpcaoDeVista::Planta, None).unwrap();
        p.mostrar(QueMostrar::Planta(Escopo::Nivel(Some(nivel))));
    });
    (s, nivel, parede)
}

fn linhas(s: &mut Sessao, textos: &[&str]) {
    s.planta_com(|p, m| {
        for t in textos {
            p.linha_enter(m, t);
        }
    });
}

fn clicar(s: &mut Sessao, x: f64, y: f64) {
    s.planta_com(|p, m| p.clicar_em(m, Ponto2D::novo(x, y), Modificadores::NENHUM));
}

/// Ctrl-clique: soma à seleção o que está sob o cursor.
fn ctrl_clicar(s: &mut Sessao, x: f64, y: f64) {
    s.planta_com(|p, m| p.clicar_em(m, Ponto2D::novo(x, y), Modificadores::CTRL));
}

/// O vértice do símbolo dos pontos (camada `AX-PONTOS`) mais perto de (x, y): onde o mouse pega o
/// símbolo. O clique na face da parede cai na parede, não no símbolo (o símbolo fica afastado dela).
fn pegada_do_simbolo(s: &mut Sessao, x: f64, y: f64) -> (f64, f64) {
    s.planta_com(|p, m| {
        let q = p.quadro(m);
        let exib = q.fundo.as_deref().expect("a planta gerada");
        let mut melhor: Option<(f64, (f64, f64))> = None;
        for prim in &exib.primitivas {
            if prim.camada.as_ref() != "AX-PONTOS" {
                continue;
            }
            let vertices: Vec<Ponto2D> = match &prim.forma {
                FormaPrimitiva::Segmento { a, b } => vec![*a, *b],
                FormaPrimitiva::Poligono { pontos, .. } => pontos.clone(),
                _ => Vec::new(),
            };
            for v in vertices {
                let d = (v.x - x).hypot(v.y - y);
                if melhor.is_none_or(|(m0, _)| d < m0) {
                    melhor = Some((d, (v.x, v.y)));
                }
            }
        }
        melhor.expect("o símbolo do ponto aparece na planta").1
    })
}

/// Arrasta de `a` a `b` (mm), com o mouse, sem modificadores.
fn arrastar(s: &mut Sessao, a: (f64, f64), b: (f64, f64)) {
    s.planta_com(|p, m| {
        p.arrastar_de_a(
            m,
            Ponto2D::novo(a.0, a.1),
            Ponto2D::novo(b.0, b.1),
            Modificadores::NENHUM,
        );
    });
}

/// Arrasta o ponto `(x, y)` (o símbolo dele) de `dx` e `dy` mm.
fn arrastar_ponto(s: &mut Sessao, x: f64, y: f64, dx: f64, dy: f64) {
    let (px, py) = pegada_do_simbolo(s, x, y);
    arrastar(s, (px, py), (px + dx, py + dy));
}

fn esc(s: &mut Sessao) {
    s.planta_com(|p, m| {
        p.tecla(m, TeclaDeComando::Esc);
    });
}

fn desfazer(s: &mut Sessao) {
    s.planta_com(|p, m| {
        p.tecla(m, TeclaDeComando::CtrlZ);
    });
}

fn mensagens(s: &Sessao) -> String {
    s.planta()
        .linha_de_comando()
        .linhas()
        .iter()
        .map(|l| l.texto.as_str())
        .collect::<Vec<_>>()
        .join(" | ")
}

fn pontos(s: &Sessao) -> Vec<(Id<Ponto>, Ponto)> {
    s.projeto()
        .pontos()
        .iter()
        .map(|(id, p)| (id, p.clone()))
        .collect()
}

fn ids_dos_pontos(s: &Sessao) -> Vec<Id<Ponto>> {
    pontos(s).into_iter().map(|(id, _)| id).collect()
}

/// Cria um interruptor na face de cima da parede, em x = 1000, e sai do comando. O ponto fica
/// selecionado sozinho.
fn ponto_de_parede(s: &mut Sessao) -> Id<Ponto> {
    let antes = ids_dos_pontos(s);
    linhas(s, &["PTO", "T", "S"]);
    clicar(s, 1000.0, 75.0);
    esc(s);
    pontos(s)
        .into_iter()
        .map(|(id, _)| id)
        .find(|id| !antes.contains(id))
        .expect("o ponto de parede foi criado")
}

/// Cria uma tomada baixa no piso do cômodo, em (2000, 1500), e sai do comando.
fn ponto_de_piso(s: &mut Sessao) -> Id<Ponto> {
    let antes = ids_dos_pontos(s);
    linhas(s, &["PTO", "T", "TB"]);
    clicar(s, 2000.0, 1500.0);
    esc(s);
    pontos(s)
        .into_iter()
        .map(|(id, _)| id)
        .find(|id| !antes.contains(id))
        .expect("o ponto de piso foi criado")
}

fn apoio_de(s: &Sessao, id: Id<Ponto>) -> ApoioDoPonto {
    s.projeto()
        .pontos()
        .obter(id)
        .expect("o ponto existe")
        .apoio
        .clone()
}

fn posicao_de(s: &Sessao, id: Id<Ponto>) -> f64 {
    match apoio_de(s, id) {
        ApoioDoPonto::Parede { posicao, .. } => posicao,
        outro => panic!("devia ser parede, veio {outro:?}"),
    }
}

fn ponto_plano_de(s: &Sessao, id: Id<Ponto>) -> PontoPlanta {
    match apoio_de(s, id) {
        ApoioDoPonto::Piso { ponto, .. } | ApoioDoPonto::Forro { ponto, .. } => ponto,
        outro => panic!("devia ser piso ou forro, veio {outro:?}"),
    }
}

/// A menor coordenada X das primitivas da camada `AX-PONTOS` (os símbolos dos pontos).
fn menor_x_dos_simbolos(exib: &Exibicao) -> f64 {
    let mut menor = f64::INFINITY;
    for p in &exib.primitivas {
        if p.camada.as_ref() != "AX-PONTOS" {
            continue;
        }
        match &p.forma {
            FormaPrimitiva::Segmento { a, b } => menor = menor.min(a.x).min(b.x),
            FormaPrimitiva::Poligono { pontos, .. } => {
                for q in pontos {
                    menor = menor.min(q.x);
                }
            }
            FormaPrimitiva::Arco { centro, raio, .. } => menor = menor.min(centro.x - raio),
            FormaPrimitiva::Texto(_) => {}
        }
    }
    menor
}

// ----------------------------------------------------------------------------------- arrasto

/// 1. Arrastar o ponto de parede de x 1000 para 1500: posição 1500, um passo; Ctrl+Z volta a 1000;
///    o ponto segue existindo e selecionado.
#[test]
fn arrastar_ponto_de_parede_e_um_passo_de_desfazer() {
    let (mut s, _, _) = sessao_com_parede();
    let id = ponto_de_parede(&mut s);
    arrastar_ponto(&mut s, 1000.0, 75.0, 500.0, 0.0);
    assert_eq!(posicao_de(&s, id), 1500.0, "{}", mensagens(&s));
    assert!(mensagens(&s).contains("Ponto movido."), "{}", mensagens(&s));
    desfazer(&mut s);
    assert_eq!(
        posicao_de(&s, id),
        1000.0,
        "um Ctrl+Z desfaz o arrasto inteiro"
    );
    assert!(s.projeto().pontos().contem(id), "o ponto segue existindo");
    assert!(
        s.selecao().contem(Item::Ponto(id)),
        "o ponto segue selecionado"
    );
}

/// 2. Pegar o símbolo alguns mm ao lado do centro e arrastar 500: anda 500, não pula para o cursor.
#[test]
fn pegar_fora_do_centro_anda_pelo_delta_e_nao_pula() {
    let (mut s, _, _) = sessao_com_parede();
    let id = ponto_de_parede(&mut s);
    // Cinco mm ao lado do vértice do símbolo: continua dentro da mira.
    let (px, py) = pegada_do_simbolo(&mut s, 1000.0, 75.0);
    arrastar(&mut s, (px + 5.0, py), (px + 505.0, py));
    assert_eq!(posicao_de(&s, id), 1500.0);
}

/// 3. Arrastar para muito além da ponta: para em 4000. Arrastar só na perpendicular: nada muda e
///    não há passo (um Ctrl+Z tira a criação do ponto).
#[test]
fn ponta_da_parede_para_o_arrasto_e_perpendicular_nao_gera_passo() {
    let (mut s, _, _) = sessao_com_parede();
    let id = ponto_de_parede(&mut s);
    arrastar_ponto(&mut s, 1000.0, 75.0, 8000.0, 0.0);
    assert_eq!(posicao_de(&s, id), 4000.0);
    desfazer(&mut s);
    assert_eq!(posicao_de(&s, id), 1000.0);

    let (mut s, _, _) = sessao_com_parede();
    let id = ponto_de_parede(&mut s);
    arrastar_ponto(&mut s, 1000.0, 75.0, 0.0, 500.0);
    assert_eq!(posicao_de(&s, id), 1000.0, "perpendicular: nada muda");
    desfazer(&mut s);
    assert!(
        !s.projeto().pontos().contem(id),
        "sem passo, o desfazer tira a criação do ponto"
    );
}

/// 4. Piso: anda em X e Y; para fora do cômodo é recusado com a mensagem e nada muda.
#[test]
fn ponto_de_piso_anda_em_x_e_y_e_recusa_sair_do_comodo() {
    let (mut s, _, _) = sessao_com_parede();
    let id = ponto_de_piso(&mut s);
    arrastar_ponto(&mut s, 2000.0, 1500.0, 500.0, 300.0);
    assert_eq!(
        ponto_plano_de(&s, id),
        pt(2500.0, 1800.0),
        "{}",
        mensagens(&s)
    );

    arrastar_ponto(&mut s, 2500.0, 1800.0, 2000.0, 0.0);
    assert_eq!(
        ponto_plano_de(&s, id),
        pt(2500.0, 1800.0),
        "fora do cômodo: nada muda"
    );
    assert!(
        mensagens(&s).contains("O ponto sairia do cômodo."),
        "{}",
        mensagens(&s)
    );
}

/// 5. Ponto não selecionado: arrastar faz a janela de seleção e não move. Dois pontos selecionados:
///    idem.
#[test]
fn ponto_nao_selecionado_ou_dois_selecionados_nao_movem() {
    let (mut s, _, _) = sessao_com_parede();
    let id = ponto_de_parede(&mut s);
    s.planta_com(|p, m| p.clicar_em(m, Ponto2D::novo(3000.0, 2000.0), Modificadores::NENHUM));
    assert!(s.selecao().e_vazia(), "clique no vazio limpa a seleção");
    arrastar_ponto(&mut s, 1000.0, 75.0, 500.0, 0.0);
    assert_eq!(posicao_de(&s, id), 1000.0, "sem seleção, não move");

    let (mut s, _, _) = sessao_com_parede();
    let a = ponto_de_parede(&mut s);
    linhas(&mut s, &["PTO", "T", "S"]);
    clicar(&mut s, 2000.0, 75.0);
    esc(&mut s);
    let b = ids_dos_pontos(&s)
        .into_iter()
        .find(|id| *id != a)
        .expect("o segundo ponto");
    let (px, py) = pegada_do_simbolo(&mut s, 1000.0, 75.0);
    ctrl_clicar(&mut s, px, py);
    assert!(s.selecao().contem(Item::Ponto(a)) && s.selecao().contem(Item::Ponto(b)));
    arrastar_ponto(&mut s, 1000.0, 75.0, 500.0, 0.0);
    assert_eq!(posicao_de(&s, a), 1000.0, "dois selecionados: não move");
    assert_eq!(posicao_de(&s, b), 2000.0, "dois selecionados: não move");
}

/// 6. Tremida menor que o limiar é clique: nada muda.
#[test]
fn tremida_menor_que_o_limiar_e_clique() {
    let (mut s, _, _) = sessao_com_parede();
    let id = ponto_de_parede(&mut s);
    let (x, y) = pegada_do_simbolo(&mut s, 1000.0, 75.0);
    s.planta_com(|p, m| {
        let pa = p.visao().para_tela(Ponto2D::novo(x, y));
        let pb = (pa.0 + 2.0, pa.1);
        p.botao_baixo(m, pa, BotaoDoMouse::Esquerdo, Modificadores::NENHUM);
        p.mover_mouse(m, pb, Modificadores::NENHUM);
        p.botao_cima(m, pb, BotaoDoMouse::Esquerdo, Modificadores::NENHUM);
    });
    assert_eq!(posicao_de(&s, id), 1000.0);
}

/// 7. Esc no meio, ponto apagado no meio e vista trocada no meio: nada muda.
#[test]
fn esc_ponto_apagado_e_vista_trocada_no_meio_nao_movem() {
    let (mut s, _, _) = sessao_com_parede();
    let id = ponto_de_parede(&mut s);
    let (x, y) = pegada_do_simbolo(&mut s, 1000.0, 75.0);
    s.planta_com(|p, m| {
        let pa = p.visao().para_tela(Ponto2D::novo(x, y));
        let pm = (pa.0 + 40.0, pa.1);
        let pb = (pa.0 + 80.0, pa.1);
        p.botao_baixo(m, pa, BotaoDoMouse::Esquerdo, Modificadores::NENHUM);
        p.mover_mouse(m, pm, Modificadores::NENHUM);
        p.tecla(m, TeclaDeComando::Esc);
        p.mover_mouse(m, pb, Modificadores::NENHUM);
        p.botao_cima(m, pb, BotaoDoMouse::Esquerdo, Modificadores::NENHUM);
    });
    assert_eq!(posicao_de(&s, id), 1000.0, "Esc cancela o arrasto");

    let (mut s, _, _) = sessao_com_parede();
    let id = ponto_de_parede(&mut s);
    let (x, y) = pegada_do_simbolo(&mut s, 1000.0, 75.0);
    s.planta_com(|p, m| {
        let pa = p.visao().para_tela(Ponto2D::novo(x, y));
        let pm = (pa.0 + 40.0, pa.1);
        p.botao_baixo(m, pa, BotaoDoMouse::Esquerdo, Modificadores::NENHUM);
        p.mover_mouse(m, pm, Modificadores::NENHUM);
    });
    s.aplicar_no_projeto(|projeto| {
        projeto.transacao("apagar ponto", |tx| tx.remover(id).map(|_| ()))
    })
    .expect("o ponto apaga");
    s.planta_com(|p, m| {
        let pb = p.visao().para_tela(Ponto2D::novo(x + 500.0, y));
        p.mover_mouse(m, pb, Modificadores::NENHUM);
        p.botao_cima(m, pb, BotaoDoMouse::Esquerdo, Modificadores::NENHUM);
    });
    assert!(!s.projeto().pontos().contem(id), "o ponto segue apagado");

    let (mut s, _, _) = sessao_com_parede();
    let id = ponto_de_parede(&mut s);
    let (x, y) = pegada_do_simbolo(&mut s, 1000.0, 75.0);
    s.planta_com(|p, m| {
        let pa = p.visao().para_tela(Ponto2D::novo(x, y));
        let pm = (pa.0 + 40.0, pa.1);
        p.botao_baixo(m, pa, BotaoDoMouse::Esquerdo, Modificadores::NENHUM);
        p.mover_mouse(m, pm, Modificadores::NENHUM);
        p.mostrar(QueMostrar::Desenho);
    });
    s.planta_com(|p, m| {
        let pb = p.visao().para_tela(Ponto2D::novo(x + 500.0, y));
        p.mover_mouse(m, pb, Modificadores::NENHUM);
        p.botao_cima(m, pb, BotaoDoMouse::Esquerdo, Modificadores::NENHUM);
    });
    assert_eq!(
        posicao_de(&s, id),
        1000.0,
        "vista trocada no meio: nada muda"
    );
}

/// 8. Somente leitura: mensagem e nada muda.
#[test]
fn somente_leitura_recusa_com_mensagem_e_nada_muda() {
    let (mut s, _, _) = sessao_com_parede();
    let id = ponto_de_parede(&mut s);
    s.definir_somente_leitura(true);
    arrastar_ponto(&mut s, 1000.0, 75.0, 500.0, 0.0);
    assert_eq!(posicao_de(&s, id), 1000.0);
    assert!(
        mensagens(&s).contains("O projeto está aberto somente para leitura."),
        "{}",
        mensagens(&s)
    );
}

/// 9. A prévia existe durante o arrasto e está deslocada 500 mm em X; depois de soltar, vazia.
#[test]
fn previa_existe_durante_o_arrasto_e_some_ao_soltar() {
    let (mut s, _, _) = sessao_com_parede();
    let _id = ponto_de_parede(&mut s);
    let (parado_x, _) = s.planta_com(|p, m| {
        let q = p.quadro(m);
        (
            menor_x_dos_simbolos(q.fundo.as_deref().expect("a planta gerada")),
            q.previa.len(),
        )
    });
    let (x, y) = pegada_do_simbolo(&mut s, 1000.0, 75.0);
    s.planta_com(|p, m| {
        let pa = p.visao().para_tela(Ponto2D::novo(x, y));
        let pb = p.visao().para_tela(Ponto2D::novo(x + 500.0, y));
        p.botao_baixo(m, pa, BotaoDoMouse::Esquerdo, Modificadores::NENHUM);
        p.mover_mouse(m, pb, Modificadores::NENHUM);
    });
    let previa = s.planta_com(|p, m| p.quadro(m).previa.clone());
    assert!(!previa.is_empty(), "a prévia existe durante o arrasto");
    let menor_previa = previa
        .iter()
        .flat_map(|(a, b)| [a.x, b.x])
        .fold(f64::INFINITY, f64::min);
    assert!(
        (menor_previa - (parado_x + 500.0)).abs() < 1e-6,
        "prévia {menor_previa} devia estar 500 mm à frente de {parado_x}"
    );
    s.planta_com(|p, m| {
        let pb = p.visao().para_tela(Ponto2D::novo(x + 500.0, y));
        p.botao_cima(m, pb, BotaoDoMouse::Esquerdo, Modificadores::NENHUM);
    });
    let depois = s.planta_com(|p, m| p.quadro(m).previa.clone());
    assert!(depois.is_empty(), "depois de soltar, a prévia some");
}

/// 10. ORTO ligado (F8) com ponto de piso: só um eixo muda.
#[test]
fn orto_com_ponto_de_piso_muda_so_um_eixo() {
    let (mut s, _, _) = sessao_com_parede();
    let id = ponto_de_piso(&mut s);
    s.planta_com(|p, m| {
        p.tecla(m, TeclaDeComando::F8);
    });
    arrastar_ponto(&mut s, 2000.0, 1500.0, 500.0, 300.0);
    assert_eq!(
        ponto_plano_de(&s, id),
        pt(2500.0, 1500.0),
        "com ORTO, o eixo dominante (X) vale"
    );
}

// ------------------------------------------------------------------------------------- M

/// 11. `M` com ponto de parede anda na parede; para fora, recusa com a mensagem de `conferir_pontos`.
#[test]
fn m_com_ponto_de_parede_anda_na_parede_e_recusa_fora_dela() {
    let (mut s, _, _) = sessao_com_parede();
    let id = ponto_de_parede(&mut s);
    linhas(&mut s, &["M", "0,0", "500,0"]);
    assert_eq!(posicao_de(&s, id), 1500.0, "{}", mensagens(&s));

    linhas(&mut s, &["M", "0,0", "5000,0"]);
    assert_eq!(posicao_de(&s, id), 1500.0, "fora da parede: nada muda");
    assert!(
        mensagens(&s).contains("O ponto sairia da parede"),
        "{}",
        mensagens(&s)
    );
}

/// `M` com ponto de piso: anda; para fora do cômodo, recusa.
#[test]
fn m_com_ponto_de_piso_anda_e_recusa_fora_do_comodo() {
    let (mut s, _, _) = sessao_com_parede();
    let id = ponto_de_piso(&mut s);
    linhas(&mut s, &["M", "0,0", "1000,0"]);
    assert_eq!(
        ponto_plano_de(&s, id),
        pt(3000.0, 1500.0),
        "{}",
        mensagens(&s)
    );

    linhas(&mut s, &["M", "0,0", "3000,0"]);
    assert_eq!(ponto_plano_de(&s, id), pt(3000.0, 1500.0));
    assert!(
        mensagens(&s).contains("O ponto sairia do cômodo."),
        "{}",
        mensagens(&s)
    );
}

/// `M` com a parede e o ponto dela selecionados: a posição não muda (não soma duas vezes).
#[test]
fn m_com_parede_e_ponto_dela_selecionados_nao_soma_duas_vezes() {
    let (mut s, _, parede) = sessao_com_parede();
    let id = ponto_de_parede(&mut s);
    clicar(&mut s, 2000.0, 0.0);
    let (px, py) = pegada_do_simbolo(&mut s, 1000.0, 75.0);
    ctrl_clicar(&mut s, px, py);
    assert!(
        s.selecao().contem(Item::Parede(parede)),
        "a parede está selecionada"
    );
    assert!(
        s.selecao().contem(Item::Ponto(id)),
        "o ponto está selecionado"
    );
    linhas(&mut s, &["M", "0,0", "500,0"]);
    assert_eq!(posicao_de(&s, id), 1000.0, "{}", mensagens(&s));
}

/// `M` com dois pontos: um passo só.
#[test]
fn m_com_dois_pontos_e_um_passo_so() {
    let (mut s, _, _) = sessao_com_parede();
    let a = ponto_de_parede(&mut s);
    linhas(&mut s, &["PTO", "T", "S"]);
    clicar(&mut s, 2000.0, 75.0);
    esc(&mut s);
    let b = ids_dos_pontos(&s)
        .into_iter()
        .find(|id| *id != a)
        .expect("o segundo ponto");
    let (px, py) = pegada_do_simbolo(&mut s, 1000.0, 75.0);
    ctrl_clicar(&mut s, px, py);
    linhas(&mut s, &["M", "0,0", "500,0"]);
    assert_eq!(posicao_de(&s, a), 1500.0);
    assert_eq!(posicao_de(&s, b), 2500.0);
    desfazer(&mut s);
    assert_eq!(posicao_de(&s, a), 1000.0, "um Ctrl+Z desfaz os dois");
    assert_eq!(posicao_de(&s, b), 2000.0, "um Ctrl+Z desfaz os dois");
}

// ------------------------------------------------------------------- o que não muda

/// 12. `cano`, altura, circuito, observação, fase e etiquetas iguais depois de arrastar e de `M`.
#[test]
fn cano_altura_circuito_observacao_fase_e_etiquetas_nao_mudam() {
    let (mut s, _, _) = sessao_com_parede();
    let id = ponto_de_parede(&mut s);
    let etiqueta = s
        .aplicar_no_projeto(|pr| {
            pr.transacao("etiqueta", |tx| {
                Ok(tx.inserir(Etiqueta {
                    nome: "Cozinha".into(),
                    cor: [10, 20, 30],
                    visivel: true,
                }))
            })
        })
        .expect("a etiqueta grava");
    let cano = vec![CaminhoDoCano {
        trechos: vec![TrechoDoCano {
            sentido: SentidoDoCano::Cima,
            comprimento: None,
        }],
    }];
    s.aplicar_no_projeto(|projeto| {
        projeto.transacao("dados do ponto", |tx| {
            tx.alterar(id, |q: &mut Ponto| {
                q.cano = cano.clone();
                q.altura = Some(900.0);
                q.circuito = Some("C1".into());
                q.observacao = "conferir".into();
                q.fase = Fase::Construir;
                q.etiquetas = vec![etiqueta];
            })
        })
    })
    .expect("os dados gravam");
    let antes = s.projeto().pontos().obter(id).expect("o ponto").clone();

    arrastar_ponto(&mut s, 1000.0, 75.0, 500.0, 0.0);
    let depois_do_arrasto = s.projeto().pontos().obter(id).expect("o ponto").clone();
    assert_eq!(depois_do_arrasto.cano, antes.cano);
    assert_eq!(depois_do_arrasto.altura, antes.altura);
    assert_eq!(depois_do_arrasto.circuito, antes.circuito);
    assert_eq!(depois_do_arrasto.observacao, antes.observacao);
    assert_eq!(depois_do_arrasto.fase, antes.fase);
    assert_eq!(depois_do_arrasto.etiquetas, antes.etiquetas);

    linhas(&mut s, &["M", "0,0", "300,0"]);
    let depois_do_m = s.projeto().pontos().obter(id).expect("o ponto").clone();
    assert_eq!(depois_do_m.cano, antes.cano);
    assert_eq!(depois_do_m.altura, antes.altura);
    assert_eq!(depois_do_m.circuito, antes.circuito);
    assert_eq!(depois_do_m.observacao, antes.observacao);
    assert_eq!(depois_do_m.fase, antes.fase);
    assert_eq!(depois_do_m.etiquetas, antes.etiquetas);
}

// ------------------------------------------------------------------ correção 1 (revisão)

/// Cena com as paredes dadas (cada uma de `a` a `b`) e um cômodo (0,0)-(4000,3000) no nível.
fn sessao_com_paredes(paredes: &[(PontoPlanta, PontoPlanta)]) -> (Sessao, Vec<Id<Parede>>) {
    let mut projeto = Projeto::novo("teste");
    let ((ids, nivel), _) = projeto
        .transacao("cena", |tx| {
            let nivel = tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 2700.0,
                ordem: 0,
                etiquetas: Vec::new(),
            });
            let ambiente = tx.inserir(Ambiente {
                nome: "Sala".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: Some(nivel),
                etiquetas: Vec::new(),
                codigo: 1,
            });
            let mut ids = Vec::new();
            for (a, b) in paredes {
                ids.push(tx.inserir(Parede {
                    ambiente,
                    nivel: Some(nivel),
                    inicio: *a,
                    fim: *b,
                    espessura: 150.0,
                    altura: 2700.0,
                    lado_referencia: LadoReferencia::Centro,
                    fase: Fase::Existente,
                    etiquetas: Vec::new(),
                    material_face_esquerda: None,
                    material_face_direita: None,
                }));
            }
            tx.inserir(Comodo {
                nome: "Sala".into(),
                nivel,
                ambiente: Some(ambiente),
                contorno: vec![
                    pt(0.0, 0.0),
                    pt(4000.0, 0.0),
                    pt(4000.0, 3000.0),
                    pt(0.0, 3000.0),
                ],
                pe_direito: None,
                etiquetas: Vec::new(),
                medidas_travadas: Vec::new(),
            });
            Ok((ids, nivel))
        })
        .unwrap();
    let mut s = Sessao::com_projeto(projeto);
    s.planta_com(|p, _| p.definir_tamanho(1000.0, 700.0));
    s.planta_com(|p, m| {
        p.escolher_vista(m, OpcaoDeVista::Planta, None).unwrap();
        p.mostrar(QueMostrar::Planta(Escopo::Nivel(Some(nivel))));
    });
    (s, ids)
}

/// Grava um ponto com o apoio dado e devolve o identificador.
fn ponto_com_apoio(s: &mut Sessao, tipo: TipoDePonto, apoio: ApoioDoPonto) -> Id<Ponto> {
    s.aplicar_no_projeto(|pr| {
        pr.transacao("ponto", |tx| {
            Ok(tx.inserir(Ponto {
                tipo,
                apoio: apoio.clone(),
                altura: None,
                cano: Vec::new(),
                potencia_w: None,
                comandos: Vec::new(),
                circuito: None,
                observacao: String::new(),
                fase: Fase::Existente,
                etiquetas: Vec::new(),
            }))
        })
    })
    .expect("o ponto grava")
}

/// Ctrl+Z no meio do arrasto, depois novo arrasto e Ctrl+Z com o botão apertado: nada grava, e o
/// refazer leva a 1500.
#[test]
fn ctrl_z_no_meio_do_arrasto_nao_grava_e_o_refazer_leva_a_1500() {
    let (mut s, _, _) = sessao_com_parede();
    let id = ponto_de_parede(&mut s);
    arrastar_ponto(&mut s, 1000.0, 75.0, 500.0, 0.0);
    assert_eq!(posicao_de(&s, id), 1500.0);
    let (px, py) = pegada_do_simbolo(&mut s, 1500.0, 75.0);
    s.planta_com(|p, m| {
        let pa = p.visao().para_tela(Ponto2D::novo(px, py));
        let pb = p.visao().para_tela(Ponto2D::novo(px - 500.0, py));
        p.botao_baixo(m, pa, BotaoDoMouse::Esquerdo, Modificadores::NENHUM);
        p.mover_mouse(m, pb, Modificadores::NENHUM);
        p.tecla(m, TeclaDeComando::CtrlZ);
        p.botao_cima(m, pb, BotaoDoMouse::Esquerdo, Modificadores::NENHUM);
    });
    assert_eq!(posicao_de(&s, id), 1000.0, "{}", mensagens(&s));
    s.planta_com(|p, m| {
        p.tecla(m, TeclaDeComando::CtrlY);
    });
    assert_eq!(posicao_de(&s, id), 1500.0);
}

/// Comando iniciado no meio do arrasto (PTO pela linha), Esc e soltar: nada muda.
#[test]
fn comando_iniciado_no_meio_e_esc_cancelam_o_arrasto() {
    let (mut s, _, _) = sessao_com_parede();
    let id = ponto_de_parede(&mut s);
    let (px, py) = pegada_do_simbolo(&mut s, 1000.0, 75.0);
    s.planta_com(|p, m| {
        let pa = p.visao().para_tela(Ponto2D::novo(px, py));
        let pb = p.visao().para_tela(Ponto2D::novo(px + 500.0, py));
        p.botao_baixo(m, pa, BotaoDoMouse::Esquerdo, Modificadores::NENHUM);
        p.mover_mouse(m, pb, Modificadores::NENHUM);
        p.linha_enter(m, "PTO");
        p.tecla(m, TeclaDeComando::Esc);
        p.botao_cima(m, pb, BotaoDoMouse::Esquerdo, Modificadores::NENHUM);
    });
    assert_eq!(posicao_de(&s, id), 1000.0, "{}", mensagens(&s));
}

/// SALTO (F9), passo 10, ponto de piso, símbolo pego fora da grade: o deslocamento é múltiplo de 10 e
/// o outro eixo não muda.
#[test]
fn salto_f9_com_ponto_de_piso_anda_em_multiplos_do_passo() {
    let (mut s, _, _) = sessao_com_parede();
    let id = ponto_de_piso(&mut s);
    s.planta_com(|p, m| {
        p.tecla(m, TeclaDeComando::F9);
    });
    let (px, py) = pegada_do_simbolo(&mut s, 2000.0, 1500.0);
    arrastar(&mut s, (px + 3.0, py + 1.0), (px + 540.0, py + 4.0));
    let q = ponto_plano_de(&s, id);
    assert!((q.x - 2540.0).abs() < 1e-6, "X {} devia ser 2540", q.x);
    assert!((q.y - 1500.0).abs() < 1e-6, "Y {} não muda", q.y);
}

/// ORTO (F8) com ponto numa parede a 45 graus: seguir a parede por 500 mm anda 500 mm.
#[test]
fn orto_com_ponto_em_parede_de_45_graus_anda_500_mm() {
    let (mut s, _) = sessao_com_paredes(&[(pt(0.0, 0.0), pt(3000.0, 3000.0))]);
    linhas(&mut s, &["PTO", "T", "S"]);
    clicar(&mut s, 1000.0, 1000.0);
    esc(&mut s);
    let id = *ids_dos_pontos(&s).last().expect("o ponto da diagonal");
    let p0 = posicao_de(&s, id);
    s.planta_com(|p, m| {
        p.tecla(m, TeclaDeComando::F8);
    });
    let (px, py) = pegada_do_simbolo(&mut s, 1000.0, 1000.0);
    let k = 500.0 / std::f64::consts::SQRT_2;
    arrastar(&mut s, (px, py), (px + k, py + k));
    assert!(
        (posicao_de(&s, id) - (p0 + 500.0)).abs() < 1e-6,
        "{} devia ser {} mais 500",
        posicao_de(&s, id),
        p0
    );
}

/// Arrasto perpendicular numa parede inclinada: nenhum passo.
#[test]
fn arrasto_perpendicular_em_parede_inclinada_nao_gera_passo() {
    let (mut s, _) = sessao_com_paredes(&[(pt(0.0, 0.0), pt(3000.0, 3000.0))]);
    linhas(&mut s, &["PTO", "T", "S"]);
    clicar(&mut s, 1000.0, 1000.0);
    esc(&mut s);
    let id = *ids_dos_pontos(&s).last().expect("o ponto da diagonal");
    let k = 500.0 / std::f64::consts::SQRT_2;
    let (px, py) = pegada_do_simbolo(&mut s, 1000.0, 1000.0);
    arrastar(&mut s, (px, py), (px - k, py + k));
    desfazer(&mut s);
    assert!(
        !s.projeto().pontos().contem(id),
        "sem passo, o desfazer tira a criação do ponto"
    );
}

/// Shift apertado não arrasta o ponto; com o arrasto sem seleção, a caixa aparece; com o arrasto do
/// ponto, o marcador de captura some.
#[test]
fn shift_nao_arrasta_o_ponto_e_o_marcador_some_no_arrasto() {
    let (mut s, _, _) = sessao_com_parede();
    let id = ponto_de_parede(&mut s);
    let (px, py) = pegada_do_simbolo(&mut s, 1000.0, 75.0);
    s.planta_com(|p, m| {
        let pa = p.visao().para_tela(Ponto2D::novo(px, py));
        let pb = p.visao().para_tela(Ponto2D::novo(px + 500.0, py));
        p.botao_baixo(m, pa, BotaoDoMouse::Esquerdo, Modificadores::SHIFT);
        p.mover_mouse(m, pb, Modificadores::SHIFT);
        p.botao_cima(m, pb, BotaoDoMouse::Esquerdo, Modificadores::SHIFT);
    });
    assert_eq!(posicao_de(&s, id), 1000.0, "com Shift não arrasta");

    s.planta_com(|p, m| {
        let pa = p.visao().para_tela(Ponto2D::novo(px, py));
        let pb = p.visao().para_tela(Ponto2D::novo(px + 500.0, py));
        p.botao_baixo(m, pa, BotaoDoMouse::Esquerdo, Modificadores::NENHUM);
        p.mover_mouse(m, pb, Modificadores::NENHUM);
        let q = p.quadro(m);
        assert!(
            q.marcador.is_none(),
            "o marcador de captura some no arrasto"
        );
        p.botao_cima(m, pb, BotaoDoMouse::Esquerdo, Modificadores::NENHUM);
    });
    assert_eq!(posicao_de(&s, id), 1500.0);

    // Teste 5: sem ponto selecionado, o arrasto desenha a caixa de seleção.
    s.planta_com(|p, m| p.clicar_em(m, Ponto2D::novo(3000.0, 2000.0), Modificadores::NENHUM));
    s.planta_com(|p, m| {
        let pa = p.visao().para_tela(Ponto2D::novo(3000.0, 2000.0));
        let pb = p.visao().para_tela(Ponto2D::novo(3500.0, 2300.0));
        p.botao_baixo(m, pa, BotaoDoMouse::Esquerdo, Modificadores::NENHUM);
        p.mover_mouse(m, pb, Modificadores::NENHUM);
        assert!(p.quadro(m).caixa.is_some(), "sem seleção, a caixa aparece");
        p.botao_cima(m, pb, BotaoDoMouse::Esquerdo, Modificadores::NENHUM);
    });
}

/// Forro: um arrasto e um `M`.
#[test]
fn forro_arrasta_e_m_anda() {
    let (mut s, _, _) = sessao_com_parede();
    linhas(&mut s, &["PTO", "T", "LT"]);
    clicar(&mut s, 2000.0, 1500.0);
    esc(&mut s);
    let id = *ids_dos_pontos(&s).last().expect("a luz de teto");
    assert!(matches!(apoio_de(&s, id), ApoioDoPonto::Forro { .. }));
    arrastar_ponto(&mut s, 2000.0, 1500.0, 500.0, 0.0);
    assert_eq!(
        ponto_plano_de(&s, id),
        pt(2500.0, 1500.0),
        "{}",
        mensagens(&s)
    );
    linhas(&mut s, &["M", "0,0", "300,0"]);
    assert_eq!(
        ponto_plano_de(&s, id),
        pt(2800.0, 1500.0),
        "{}",
        mensagens(&s)
    );
}

/// `M` com as quatro paredes, uma luz no forro e um ponto no piso, 5000 mm: as paredes andam, os
/// pontos ficam, com um aviso para cada. Só a luz: recusa.
#[test]
fn m_com_paredes_e_pontos_de_piso_e_forro() {
    let paredes = [
        (pt(0.0, 0.0), pt(4000.0, 0.0)),
        (pt(4000.0, 0.0), pt(4000.0, 3000.0)),
        (pt(4000.0, 3000.0), pt(0.0, 3000.0)),
        (pt(0.0, 3000.0), pt(0.0, 0.0)),
    ];
    let (mut s, ids) = sessao_com_paredes(&paredes);
    let c = comodo_da_cena(&s);
    let luz = ponto_com_apoio(
        &mut s,
        TipoDePonto::LuzDeTeto,
        ApoioDoPonto::Forro {
            comodo: c,
            ponto: pt(2000.0, 1500.0),
        },
    );
    let tomada = ponto_com_apoio(
        &mut s,
        TipoDePonto::TomadaBaixa,
        ApoioDoPonto::Piso {
            comodo: c,
            ponto: pt(1000.0, 1000.0),
        },
    );
    s.selecionar_caixa((-500.0, -500.0), (4500.0, 3500.0), Modificadores::NENHUM);
    let (px, py) = pegada_do_simbolo(&mut s, 2000.0, 1500.0);
    ctrl_clicar(&mut s, px, py);
    let (px, py) = pegada_do_simbolo(&mut s, 1000.0, 1000.0);
    ctrl_clicar(&mut s, px, py);
    assert!(s.selecao().contem(Item::Ponto(luz)) && s.selecao().contem(Item::Ponto(tomada)));
    linhas(&mut s, &["M", "0,0", "5000,0"]);
    let msgs = mensagens(&s);
    assert!(
        msgs.contains("O ponto (LT) ficou onde estava: ele sairia do cômodo."),
        "{msgs}"
    );
    assert!(
        msgs.contains("O ponto (TB) ficou onde estava: ele sairia do cômodo."),
        "{msgs}"
    );
    assert_eq!(ponto_plano_de(&s, luz), pt(2000.0, 1500.0));
    assert_eq!(ponto_plano_de(&s, tomada), pt(1000.0, 1000.0));
    assert_eq!(
        s.projeto().paredes().obter(ids[0]).unwrap().inicio.x,
        5000.0,
        "a parede andou"
    );

    // Só a luz selecionada: recusa com a mensagem do cômodo.
    let (mut s, _) = sessao_com_paredes(&paredes);
    let c = comodo_da_cena(&s);
    let luz = ponto_com_apoio(
        &mut s,
        TipoDePonto::LuzDeTeto,
        ApoioDoPonto::Forro {
            comodo: c,
            ponto: pt(2000.0, 1500.0),
        },
    );
    let (px, py) = pegada_do_simbolo(&mut s, 2000.0, 1500.0);
    clicar(&mut s, px, py);
    linhas(&mut s, &["M", "0,0", "5000,0"]);
    assert_eq!(ponto_plano_de(&s, luz), pt(2000.0, 1500.0));
    assert!(
        mensagens(&s).contains("O ponto sairia do cômodo."),
        "{}",
        mensagens(&s)
    );
}

/// O comodo da cena (o único).
fn comodo_da_cena(s: &Sessao) -> Id<Comodo> {
    s.projeto().comodos().iter().next().expect("o cômodo").0
}

/// Dois pontos na mesma posição: o que o clique pega é o que anda; o outro fica. Primeiro `a` anda
/// 500 e o Ctrl+Z o devolve a 1000; só então `b` é selecionado por id e anda, e `a` continua em 1000.
/// Mutação: trocar o XOR por a condição de `objeto_do_modelo_em` não deve passar.
#[test]
fn dois_pontos_na_mesma_posicao_so_um_move() {
    let (mut s, _, parede) = sessao_com_parede();
    let a = ponto_de_parede(&mut s);
    // Mesmo tipo e mesma forma: a pegada do símbolo não escolhe um dos dois.
    let b = ponto_com_apoio(
        &mut s,
        TipoDePonto::Interruptor,
        ApoioDoPonto::Parede {
            parede,
            posicao: 1000.0,
            lado_referencia: true,
        },
    );
    s.selecionar_objeto_a_definir(IdQualquer::de(a))
        .expect("seleciona a");
    arrastar_ponto(&mut s, 1000.0, 75.0, 500.0, 0.0);
    assert_eq!(posicao_de(&s, a), 1500.0, "{}", mensagens(&s));
    assert_eq!(posicao_de(&s, b), 1000.0, "b fica");
    desfazer(&mut s);
    assert_eq!(posicao_de(&s, a), 1000.0, "o desfazer devolve a");
    s.selecionar_objeto_a_definir(IdQualquer::de(b))
        .expect("seleciona b");
    arrastar_ponto(&mut s, 1000.0, 75.0, 500.0, 0.0);
    assert_eq!(posicao_de(&s, b), 1500.0, "b anda: {}", mensagens(&s));
    assert_eq!(posicao_de(&s, a), 1000.0, "a fica em 1000");
}

/// `M` que leva a posição a -0,5 vira 0; a 4000,5 vira 4000; a -2 recusa com a mensagem de
/// `conferir_pontos`. Sem `prender_pontos`, o -0,5 chegaria ao modelo e daria erro técnico.
#[test]
fn m_na_ponta_da_parede_prende_e_recusa_o_que_sai_mais_de_1_mm() {
    let (mut s, _, _) = sessao_com_parede();
    let id = ponto_de_parede(&mut s);
    linhas(&mut s, &["M", "0,0", "@-1000.5,0"]);
    assert_eq!(posicao_de(&s, id), 0.0, "{}", mensagens(&s));
    linhas(&mut s, &["M", "0,0", "@4000.5,0"]);
    assert_eq!(posicao_de(&s, id), 4000.0, "{}", mensagens(&s));
    linhas(&mut s, &["M", "0,0", "@-4002,0"]);
    assert_eq!(posicao_de(&s, id), 4000.0, "{}", mensagens(&s));
    assert!(
        mensagens(&s).contains("O ponto sairia da parede"),
        "{}",
        mensagens(&s)
    );
}

/// `M` com a parede de baixo e a tomada na parede da direita (posição 1000, ligada à de baixo):
/// a posição final é 1000. Mutação: a base `*posicao` tem de falhar.
#[test]
fn m_de_parede_ligada_que_estica_mantem_a_posicao_da_ponta() {
    let (mut s, ids) = sessao_com_paredes(&[
        (pt(0.0, 0.0), pt(4000.0, 0.0)),
        (pt(4000.0, 0.0), pt(4000.0, 3000.0)),
    ]);
    let tomada = ponto_com_apoio(
        &mut s,
        TipoDePonto::TomadaBaixa,
        ApoioDoPonto::Parede {
            parede: ids[1],
            posicao: 1000.0,
            lado_referencia: true,
        },
    );
    clicar(&mut s, 2000.0, 0.0);
    let (px, py) = pegada_do_simbolo(&mut s, 4000.0, 1000.0);
    ctrl_clicar(&mut s, px, py);
    assert!(
        s.selecao().contem(Item::Parede(ids[0])),
        "{}",
        mensagens(&s)
    );
    assert!(s.selecao().contem(Item::Ponto(tomada)), "{}", mensagens(&s));
    linhas(&mut s, &["M", "0,0", "@0,500"]);
    assert_eq!(posicao_de(&s, tomada), 1000.0, "{}", mensagens(&s));
}

/// Vista trocada no meio (outro nível, elevação, desenho livre): nada muda e a prévia fica vazia.
/// Mutação: a comparação do escopo por `is_none()` tem de falhar.
#[test]
fn vista_trocada_no_meio_nao_move_e_a_previa_fica_vazia() {
    let trocas: [QueMostrar; 3] = [
        QueMostrar::Planta(Escopo::Nivel(None)),
        QueMostrar::Elevacao {
            parede: Id::de_uuid(modelo::Uuid::nil()),
            olhando_para: Cardinal::Norte,
        },
        QueMostrar::Desenho,
    ];
    for troca in trocas {
        let (mut s, _, _) = sessao_com_parede();
        let id = ponto_de_parede(&mut s);
        let (px, py) = pegada_do_simbolo(&mut s, 1000.0, 75.0);
        s.planta_com(|p, m| {
            let pa = p.visao().para_tela(Ponto2D::novo(px, py));
            let pb = p.visao().para_tela(Ponto2D::novo(px + 500.0, py));
            p.botao_baixo(m, pa, BotaoDoMouse::Esquerdo, Modificadores::NENHUM);
            p.mover_mouse(m, pb, Modificadores::NENHUM);
            p.mostrar(troca);
            assert!(
                p.quadro(m).previa.is_empty(),
                "a prévia some com a vista trocada"
            );
            p.mover_mouse(m, pb, Modificadores::NENHUM);
            p.botao_cima(m, pb, BotaoDoMouse::Esquerdo, Modificadores::NENHUM);
        });
        assert_eq!(posicao_de(&s, id), 1000.0, "vista trocada: nada muda");
    }
}

/// Sem arrasto em andamento, a planta não desenha prévia nenhuma.
#[test]
fn sem_arrasto_nao_ha_previa() {
    let (mut s, _, _) = sessao_com_parede();
    let _ = ponto_de_parede(&mut s);
    assert!(s.planta_com(|p, m| p.quadro(m).previa.is_empty()));
}

/// Ctrl+Z no meio do arrasto (o botão apertado): o apoio mudou, então a prévia some.
#[test]
fn previa_vazia_quando_o_apoio_mudou_no_meio() {
    let (mut s, _, _) = sessao_com_parede();
    let id = ponto_de_parede(&mut s);
    arrastar_ponto(&mut s, 1000.0, 75.0, 500.0, 0.0);
    assert_eq!(posicao_de(&s, id), 1500.0);
    let (px, py) = pegada_do_simbolo(&mut s, 1500.0, 75.0);
    s.planta_com(|p, m| {
        let pa = p.visao().para_tela(Ponto2D::novo(px, py));
        let pb = p.visao().para_tela(Ponto2D::novo(px - 200.0, py));
        p.botao_baixo(m, pa, BotaoDoMouse::Esquerdo, Modificadores::NENHUM);
        p.mover_mouse(m, pb, Modificadores::NENHUM);
        assert!(!p.quadro(m).previa.is_empty(), "com o arrasto, há prévia");
        p.tecla(m, TeclaDeComando::CtrlZ);
        assert!(p.quadro(m).previa.is_empty(), "o apoio mudou: prévia vazia");
        p.botao_cima(m, pb, BotaoDoMouse::Esquerdo, Modificadores::NENHUM);
    });
    assert_eq!(posicao_de(&s, id), 1000.0);
}

/// `M` com a parede de baixo e a tomada na parede da direita (posição 2900, que sai da parede depois
/// que a direita encurta): recusa com a mensagem de `conferir_pontos`, e nada muda.
#[test]
fn m_de_parede_ligada_recusa_o_ponto_que_sairia_sem_erro_tecnico() {
    let (mut s, ids) = sessao_com_paredes(&[
        (pt(0.0, 0.0), pt(4000.0, 0.0)),
        (pt(4000.0, 0.0), pt(4000.0, 3000.0)),
    ]);
    let tomada = ponto_com_apoio(
        &mut s,
        TipoDePonto::TomadaBaixa,
        ApoioDoPonto::Parede {
            parede: ids[1],
            posicao: 2900.0,
            lado_referencia: true,
        },
    );
    clicar(&mut s, 2000.0, 0.0);
    let (px, py) = pegada_do_simbolo(&mut s, 4000.0, 2900.0);
    ctrl_clicar(&mut s, px, py);
    linhas(&mut s, &["M", "0,0", "@0,500"]);
    assert!(
        mensagens(&s).contains("O ponto sairia da parede"),
        "{}",
        mensagens(&s)
    );
    assert_eq!(posicao_de(&s, tomada), 2900.0);
    assert_eq!(s.projeto().paredes().obter(ids[0]).unwrap().inicio.y, 0.0);
    assert_eq!(s.projeto().paredes().obter(ids[1]).unwrap().inicio.y, 0.0);
}

/// Com o PTO ativo (iniciado pela linha, sem Esc), soltar o botão não move o ponto.
#[test]
fn soltar_com_pto_ativo_sem_esc_nao_move() {
    let (mut s, _, _) = sessao_com_parede();
    let id = ponto_de_parede(&mut s);
    let (px, py) = pegada_do_simbolo(&mut s, 1000.0, 75.0);
    s.planta_com(|p, m| {
        let pa = p.visao().para_tela(Ponto2D::novo(px, py));
        let pb = p.visao().para_tela(Ponto2D::novo(px + 500.0, py));
        p.botao_baixo(m, pa, BotaoDoMouse::Esquerdo, Modificadores::NENHUM);
        p.mover_mouse(m, pb, Modificadores::NENHUM);
        p.linha_enter(m, "PTO");
        p.botao_cima(m, pb, BotaoDoMouse::Esquerdo, Modificadores::NENHUM);
    });
    assert_eq!(posicao_de(&s, id), 1000.0, "{}", mensagens(&s));
}

/// Escopo de ambiente (o mesmo ambiente, outra vista): a prévia some e nada move.
#[test]
fn escopo_de_ambiente_nao_move_nem_mostra_previa() {
    let (mut s, _, _) = sessao_com_parede();
    let id = ponto_de_parede(&mut s);
    let ambiente = s.projeto().ambientes().iter().next().expect("o ambiente").0;
    let (px, py) = pegada_do_simbolo(&mut s, 1000.0, 75.0);
    s.planta_com(|p, m| {
        let pa = p.visao().para_tela(Ponto2D::novo(px, py));
        let pb = p.visao().para_tela(Ponto2D::novo(px + 500.0, py));
        p.botao_baixo(m, pa, BotaoDoMouse::Esquerdo, Modificadores::NENHUM);
        p.mover_mouse(m, pb, Modificadores::NENHUM);
        p.mostrar(QueMostrar::Planta(Escopo::Ambiente(ambiente)));
        assert!(p.quadro(m).previa.is_empty(), "o escopo mudou: sem prévia");
        p.botao_cima(m, pb, BotaoDoMouse::Esquerdo, Modificadores::NENHUM);
    });
    assert_eq!(posicao_de(&s, id), 1000.0);
}

/// Um extremo de algum segmento da exibição está em (x, y) (mm).
fn tem_extremo(exib: &Exibicao, x: f64, y: f64) -> bool {
    exib.primitivas.iter().any(|p| match &p.forma {
        FormaPrimitiva::Segmento { a, b } => [a, b]
            .iter()
            .any(|q| (q.x - x).abs() < 1e-6 && (q.y - y).abs() < 1e-6),
        _ => false,
    })
}

/// Alça do desenho livre com o ponto de instalação por baixo: a alça ganha, a linha muda e o ponto
/// fica. Selecionar a linha tira a seleção do ponto (a seleção do modelo é limpa pela do desenho
/// livre), então o arrasto do símbolo nem começa: a prioridade vem disso, e a alça é testada.
#[test]
fn alca_do_desenho_livre_ganha_do_simbolo_do_ponto() {
    let (mut s, _, _) = sessao_com_parede();
    let id = ponto_de_parede(&mut s);
    linhas(&mut s, &["L", "1000,107", "1000,500", ""]);
    esc(&mut s);
    ctrl_clicar(&mut s, 1000.0, 300.0);
    assert!(
        !s.selecao().contem(Item::Ponto(id)),
        "selecionar a linha tira o ponto da seleção: {}",
        mensagens(&s)
    );
    s.planta_com(|p, m| {
        let pa = p.visao().para_tela(Ponto2D::novo(1000.0, 107.0));
        let pb = p.visao().para_tela(Ponto2D::novo(1300.0, 107.0));
        p.botao_baixo(m, pa, BotaoDoMouse::Esquerdo, Modificadores::NENHUM);
        p.mover_mouse(m, pb, Modificadores::NENHUM);
        p.botao_cima(m, pb, BotaoDoMouse::Esquerdo, Modificadores::NENHUM);
    });
    let na_linha = s.planta_com(|p, m| tem_extremo(&p.quadro(m).desenho, 1300.0, 107.0));
    assert!(
        na_linha,
        "a alça levou a ponta da linha até 1300: {}",
        mensagens(&s)
    );
    assert_eq!(posicao_de(&s, id), 1000.0, "o ponto não se move com a alça");
}

/// `M` com parede, abertura de outra parede e ponto de outra parede juntos: a parede A anda 500, B
/// estica com A, a porta de B vai de 500 para 1000, e o ponto de D (vertical, não encosta em A) vai de
/// 1000 para 1500. São quatro objetos; a mensagem diz 4. Um Ctrl+Z desfaz tudo.
#[test]
fn m_com_parede_abertura_e_ponto_de_paredes_diferentes_juntos() {
    let (mut s, ids) = sessao_com_paredes(&[
        (pt(0.0, 3000.0), pt(4000.0, 3000.0)), // A: em cima
        (pt(4000.0, 0.0), pt(4000.0, 3000.0)), // B: direita, com a porta
        (pt(0.0, 0.0), pt(4000.0, 0.0)),       // C: embaixo
        (pt(2000.0, 0.0), pt(2000.0, 1500.0)), // D: vertical, não encosta em A
    ]);
    let (a, b, d) = (ids[0], ids[1], ids[3]);
    let porta = s
        .aplicar_no_projeto(|pr| {
            pr.transacao("porta", |tx| {
                Ok(tx.inserir(Abertura {
                    parede: b,
                    tipo: TipoAbertura::Porta,
                    posicao: 500.0,
                    largura: 900.0,
                    altura: 2100.0,
                    peitoril: 0.0,
                    sentido: None,
                    detalhe: None,
                    fase: Fase::Existente,
                    etiquetas: Vec::new(),
                }))
            })
        })
        .expect("a porta grava");
    let ponto = ponto_com_apoio(
        &mut s,
        TipoDePonto::TomadaBaixa,
        ApoioDoPonto::Parede {
            parede: d,
            posicao: 1000.0,
            lado_referencia: true,
        },
    );
    clicar(&mut s, 2000.0, 3000.0);
    ctrl_clicar(&mut s, 4000.0, 900.0);
    let (px, py) = pegada_do_simbolo(&mut s, 2000.0, 1000.0);
    ctrl_clicar(&mut s, px, py);
    assert!(s.selecao().contem(Item::Parede(a)), "{}", mensagens(&s));
    assert!(
        s.selecao().contem(Item::Abertura(porta)),
        "{}",
        mensagens(&s)
    );
    assert!(s.selecao().contem(Item::Ponto(ponto)), "{}", mensagens(&s));

    linhas(&mut s, &["M", "0,0", "0,500"]);
    assert!(
        mensagens(&s).contains("4 objeto(s) do modelo alterado(s)."),
        "{}",
        mensagens(&s)
    );
    assert_eq!(s.projeto().paredes().obter(a).unwrap().inicio.y, 3500.0);
    assert_eq!(
        s.projeto().paredes().obter(b).unwrap().fim.y,
        3500.0,
        "B estica com A"
    );
    assert_eq!(
        s.projeto().aberturas().obter(porta).unwrap().posicao,
        1000.0
    );
    assert_eq!(
        posicao_de(&s, ponto),
        1500.0,
        "o ponto de D anda com o eixo dele"
    );

    desfazer(&mut s);
    assert_eq!(s.projeto().paredes().obter(a).unwrap().inicio.y, 3000.0);
    assert_eq!(s.projeto().paredes().obter(b).unwrap().fim.y, 3000.0);
    assert_eq!(s.projeto().aberturas().obter(porta).unwrap().posicao, 500.0);
    assert_eq!(posicao_de(&s, ponto), 1000.0);
}

/// Dois pontos na mesma posição: selecionado cada um por `Item::Ponto(id)`, o arrasto move aquele e
/// o outro fica. Mutação: exigir `objeto_do_modelo_em == Some(Item::Ponto(..))` tem de falhar.
#[test]
fn dois_pontos_na_mesma_posicao_cada_um_selecionado_por_id() {
    let (mut s, _, parede) = sessao_com_parede();
    let a = ponto_de_parede(&mut s);
    let b = ponto_com_apoio(
        &mut s,
        TipoDePonto::Interruptor,
        ApoioDoPonto::Parede {
            parede,
            posicao: 1000.0,
            lado_referencia: true,
        },
    );
    s.selecionar_objeto_a_definir(IdQualquer::de(a))
        .expect("seleciona a");
    arrastar_ponto(&mut s, 1000.0, 75.0, 500.0, 0.0);
    assert_eq!(posicao_de(&s, a), 1500.0, "a andou: {}", mensagens(&s));
    assert_eq!(posicao_de(&s, b), 1000.0, "b ficou");

    s.selecionar_objeto_a_definir(IdQualquer::de(b))
        .expect("seleciona b");
    arrastar_ponto(&mut s, 1000.0, 75.0, 500.0, 0.0);
    assert_eq!(posicao_de(&s, b), 1500.0, "b andou: {}", mensagens(&s));
    assert_eq!(posicao_de(&s, a), 1500.0, "a ficou onde estava");
}
