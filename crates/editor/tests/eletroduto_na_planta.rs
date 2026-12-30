//! Eletroduto na planta (E6a): clicar no arco ou no anel de um ponto seleciona cada um; a ponta do
//! arco é do ponto; "Só símbolos" e a família errada não selecionam o eletroduto; apagar o marca
//! `Recusado` (que desfazer devolve); M, S e copiar não mexem no eletroduto (ele acompanha os
//! pontos). Sem tela: usa o `Planta` e a `Sessao`, como `instalacoes_na_planta.rs`.
//!
//! As posições dos cliques vêm do modelo (`posicao_do_ponto_em_planta`) e da vista gerada (o
//! vértice do símbolo do ponto), não de número fixo: o ponto de parede fica na face da parede.

use cad2d::exibicao::FormaPrimitiva;
use cad2d::vistas::Escopo;
use editor::planta::{BotaoDoMouse, InstalacoesNaPlanta, OpcaoDeVista, QueMostrar, TeclaDeComando};
use editor::{Item, Modificadores, Sessao};
use modelo::{
    Ambiente, ApoioDoPonto, Comodo, Eletroduto, Erro, EstadoDoEletroduto, Fase, Id, LadoReferencia,
    Nivel, Parede, PercursoDoEletroduto, Ponto, Ponto2D, PontoPlanta, Projeto, TipoDePonto,
    posicao_do_ponto_em_planta,
};

/// A mensagem da regra 4 (M, S e copiar só com eletroduto).
const MSG_ACOMPANHA: &str =
    "O eletroduto acompanha os pontos. Para mudar a curva, arraste o meio dele.";

/// Flecha dos eletrodutos de teste, em mm: negativa, à direita de quem vai de `a` para `b`.
const FLECHA: f64 = -300.0;

/// Um térreo com uma parede de (0, 0) a (4000, 0) e o cômodo dela (0..4000, 0..3000).
fn parede_de_teste(projeto: &mut Projeto) -> (Id<Nivel>, Id<Parede>, Id<Comodo>) {
    let ((nivel, parede, comodo), _) = projeto
        .transacao("cena", |tx| {
            let nivel = tx.inserir(Nivel {
                nome: "Térreo".to_owned(),
                elevacao: 0.0,
                pe_direito: 2700.0,
                ordem: 0,
                etiquetas: vec![],
            });
            let ambiente = tx.inserir(Ambiente {
                nome: "Sala".to_owned(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: Some(nivel),
                etiquetas: vec![],
                codigo: 1,
            });
            let parede = tx.inserir(Parede {
                ambiente,
                nivel: Some(nivel),
                inicio: PontoPlanta { x: 0.0, y: 0.0 },
                fim: PontoPlanta { x: 4000.0, y: 0.0 },
                espessura: 150.0,
                altura: 2700.0,
                lado_referencia: LadoReferencia::Centro,
                fase: Fase::Existente,
                etiquetas: vec![],
                material_face_esquerda: None,
                material_face_direita: None,
            });
            let comodo = tx.inserir(Comodo {
                nome: "Sala".to_owned(),
                nivel,
                ambiente: Some(ambiente),
                contorno: vec![
                    PontoPlanta { x: 0.0, y: 0.0 },
                    PontoPlanta { x: 4000.0, y: 0.0 },
                    PontoPlanta {
                        x: 4000.0,
                        y: 3000.0,
                    },
                    PontoPlanta { x: 0.0, y: 3000.0 },
                ],
                pe_direito: None,
                etiquetas: vec![],
                medidas_travadas: vec![],
            });
            Ok::<_, Erro>((nivel, parede, comodo))
        })
        .unwrap();
    (nivel, parede, comodo)
}

fn ponto_com_apoio(projeto: &mut Projeto, tipo: TipoDePonto, apoio: ApoioDoPonto) -> Id<Ponto> {
    let valor = Ponto {
        tipo,
        apoio,
        altura: Some(1200.0),
        cano: vec![],
        potencia_w: None,
        comandos: vec![],
        circuito: None,
        observacao: String::new(),
        fase: Fase::Construir,
        etiquetas: vec![],
    };
    let (id, _) = projeto
        .transacao("ponto", |tx| Ok::<_, Erro>(tx.inserir(valor)))
        .unwrap();
    id
}

fn na_parede(
    projeto: &mut Projeto,
    parede: Id<Parede>,
    tipo: TipoDePonto,
    posicao: f64,
) -> Id<Ponto> {
    ponto_com_apoio(
        projeto,
        tipo,
        ApoioDoPonto::Parede {
            parede,
            posicao,
            lado_referencia: false,
        },
    )
}

fn no_piso(
    projeto: &mut Projeto,
    comodo: Id<Comodo>,
    tipo: TipoDePonto,
    x: f64,
    y: f64,
) -> Id<Ponto> {
    ponto_com_apoio(
        projeto,
        tipo,
        ApoioDoPonto::Piso {
            comodo,
            ponto: PontoPlanta { x, y },
        },
    )
}

fn ligar(
    projeto: &mut Projeto,
    a: Id<Ponto>,
    b: Id<Ponto>,
    estado: EstadoDoEletroduto,
) -> Id<Eletroduto> {
    let (id, _) = projeto
        .transacao("eletroduto", |tx| {
            Ok::<_, Erro>(tx.inserir(Eletroduto {
                a,
                b,
                percurso: PercursoDoEletroduto::Teto,
                flecha: FLECHA,
                estado,
            }))
        })
        .unwrap();
    id
}

fn posicao(projeto: &Projeto, id: Id<Ponto>) -> Ponto2D {
    let p = posicao_do_ponto_em_planta(projeto, projeto.pontos().obter(id).unwrap()).unwrap();
    Ponto2D::novo(p.x, p.y)
}

/// O meio do arco de `a` a `b`: o meio da reta mais `FLECHA` na normal (como o desenho faz).
fn meio_do_arco(projeto: &Projeto, a: Id<Ponto>, b: Id<Ponto>) -> Ponto2D {
    let (pa, pb) = (posicao(projeto, a), posicao(projeto, b));
    let (dx, dy) = (pb.x - pa.x, pb.y - pa.y);
    let d = dx.hypot(dy);
    let n = (-dy / d, dx / d);
    let m = ((pa.x + pb.x) / 2.0, (pa.y + pb.y) / 2.0);
    Ponto2D::novo(m.0 + FLECHA * n.0, m.1 + FLECHA * n.1)
}

/// Uma sessão com o projeto, a planta do nível e as instalações `mostrar`.
fn sessao_de(projeto: Projeto, nivel: Id<Nivel>, mostrar: InstalacoesNaPlanta) -> Sessao {
    let mut s = Sessao::com_projeto(projeto);
    s.planta_com(|p, m| {
        p.definir_tamanho(1000.0, 700.0);
        p.escolher_vista(m, OpcaoDeVista::Planta, None).unwrap();
        p.mostrar(QueMostrar::Planta(Escopo::Nivel(Some(nivel))));
        p.mostrar_instalacoes(m, mostrar);
    });
    s
}

/// Cena de Luz: interruptor `s` em (1000 mm) e luz de parede `lp` em (2000 mm) na parede, e um
/// eletroduto `estado` entre eles.
struct Luz {
    s: Sessao,
    nivel: Id<Nivel>,
    parede: Id<Parede>,
    s_id: Id<Ponto>,
    lp_id: Id<Ponto>,
    eletroduto: Id<Eletroduto>,
}

fn cena_luz(estado: EstadoDoEletroduto) -> Luz {
    let mut projeto = Projeto::novo("Luz");
    let (nivel, parede, _) = parede_de_teste(&mut projeto);
    let s_id = na_parede(&mut projeto, parede, TipoDePonto::Interruptor, 1000.0);
    let lp_id = na_parede(&mut projeto, parede, TipoDePonto::LuzDeParede, 2000.0);
    let eletroduto = ligar(&mut projeto, s_id, lp_id, estado);
    Luz {
        s: sessao_de(projeto, nivel, InstalacoesNaPlanta::Luz),
        nivel,
        parede,
        s_id,
        lp_id,
        eletroduto,
    }
}

fn clicar(s: &mut Sessao, p: Ponto2D, mods: Modificadores) {
    s.planta_com(|pl, m| {
        pl.clicar_em(m, p, mods);
    });
}

/// Ctrl-clique: soma à seleção o que está sob o cursor (como em `planta_mover_ponto.rs`).
fn somar() -> Modificadores {
    Modificadores::CTRL
}

/// O vértice do símbolo de um ponto (camada `AX-PONTOS`) mais perto de `p`: o clique no anel dele.
fn no_anel(s: &mut Sessao, p: Ponto2D) -> Ponto2D {
    s.planta_com(|pl, m| {
        let q = pl.quadro(m);
        let exib = q.fundo.as_deref().expect("a planta gerada");
        let mut melhor: Option<(f64, Ponto2D)> = None;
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
                let d = (v.x - p.x).hypot(v.y - p.y);
                if melhor.is_none_or(|(m0, _)| d < m0) {
                    melhor = Some((d, v));
                }
            }
        }
        melhor.expect("o símbolo do ponto aparece na planta").1
    })
}

fn linha(s: &mut Sessao, texto: &str) {
    s.planta_com(|p, m| p.linha_enter(m, texto));
}

fn mensagens(s: &Sessao) -> String {
    s.planta().linha_de_comando().ultimas(3).join(" | ")
}

fn estado(s: &Sessao, id: Id<Eletroduto>) -> Option<EstadoDoEletroduto> {
    s.projeto().eletrodutos().obter(id).map(|x| x.estado)
}

fn del(s: &mut Sessao) {
    s.planta_com(|p, m| {
        p.tecla(m, TeclaDeComando::Delete);
    });
}

#[test]
fn clique_no_arco_seleciona_o_eletroduto() {
    let mut c = cena_luz(EstadoDoEletroduto::Manual);
    let meio = meio_do_arco(c.s.projeto(), c.s_id, c.lp_id);
    clicar(&mut c.s, meio, Modificadores::NENHUM);
    assert!(c.s.selecao().contem(Item::Eletroduto(c.eletroduto)));
}

#[test]
fn na_ponta_do_arco_o_ponto_ganha_do_eletroduto() {
    // Luz de teto em (2000, 1000) no piso: o símbolo dela passa pela posição, onde o arco chega.
    let mut projeto = Projeto::novo("Luz");
    let (nivel, parede, comodo) = parede_de_teste(&mut projeto);
    let s_id = na_parede(&mut projeto, parede, TipoDePonto::Interruptor, 1000.0);
    let lt_id = no_piso(&mut projeto, comodo, TipoDePonto::LuzDeTeto, 2000.0, 1000.0);
    ligar(&mut projeto, s_id, lt_id, EstadoDoEletroduto::Manual);
    let mut s = sessao_de(projeto, nivel, InstalacoesNaPlanta::Luz);
    let pos = posicao(s.projeto(), lt_id);
    clicar(&mut s, pos, Modificadores::NENHUM);
    assert!(s.selecao().contem(Item::Ponto(lt_id)));
    assert!(
        !s.selecao()
            .itens()
            .any(|i| matches!(i, Item::Eletroduto(_)))
    );
}

#[test]
fn so_simbolos_nao_seleciona_eletroduto() {
    let mut c = cena_luz(EstadoDoEletroduto::Manual);
    c.s.planta_com(|p, m| p.mostrar_instalacoes(m, InstalacoesNaPlanta::SoSimbolos));
    let meio = meio_do_arco(c.s.projeto(), c.s_id, c.lp_id);
    clicar(&mut c.s, meio, Modificadores::NENHUM);
    assert!(!c.s.selecao().contem(Item::Eletroduto(c.eletroduto)));
}

#[test]
fn familia_errada_nao_seleciona_eletroduto_de_luz() {
    // Em Força, o eletroduto de luz fica escondido pelo seletor: o clique no arco não pega nada.
    let mut c = cena_luz(EstadoDoEletroduto::Manual);
    c.s.planta_com(|p, m| p.mostrar_instalacoes(m, InstalacoesNaPlanta::Forca));
    let meio = meio_do_arco(c.s.projeto(), c.s_id, c.lp_id);
    clicar(&mut c.s, meio, Modificadores::NENHUM);
    assert!(!c.s.selecao().contem(Item::Eletroduto(c.eletroduto)));
}

#[test]
fn del_apaga_o_eletroduto_e_desfazer_devolve() {
    let mut c = cena_luz(EstadoDoEletroduto::Manual);
    let meio = meio_do_arco(c.s.projeto(), c.s_id, c.lp_id);
    clicar(&mut c.s, meio, Modificadores::NENHUM);
    del(&mut c.s);
    assert_eq!(
        estado(&c.s, c.eletroduto),
        Some(EstadoDoEletroduto::Recusado),
        "apagar marca Recusado, não remove"
    );
    assert!(!c.s.selecao().contem(Item::Eletroduto(c.eletroduto)));
    assert!(c.s.desfazer().is_some());
    assert_eq!(estado(&c.s, c.eletroduto), Some(EstadoDoEletroduto::Manual));
}

#[test]
fn ponto_e_eletroduto_no_del_saem_num_passo_so() {
    let mut c = cena_luz(EstadoDoEletroduto::Manual);
    let pos = posicao(c.s.projeto(), c.s_id);
    let anel = no_anel(&mut c.s, pos);
    let meio = meio_do_arco(c.s.projeto(), c.s_id, c.lp_id);
    clicar(&mut c.s, anel, Modificadores::NENHUM);
    clicar(&mut c.s, meio, somar());
    assert!(c.s.selecao().contem(Item::Ponto(c.s_id)));
    assert!(c.s.selecao().contem(Item::Eletroduto(c.eletroduto)));
    del(&mut c.s);
    // O ponto sai com o eletroduto dele, na cascata do modelo.
    assert!(c.s.projeto().pontos().obter(c.s_id).is_none());
    assert!(c.s.projeto().eletrodutos().obter(c.eletroduto).is_none());
    assert!(c.s.desfazer().is_some(), "um passo só");
    assert!(c.s.projeto().pontos().obter(c.s_id).is_some());
    assert_eq!(estado(&c.s, c.eletroduto), Some(EstadoDoEletroduto::Manual));
}

/// Projeto de Luz com a parede de teste e a cena vazia de pontos (cada teste põe os seus).
fn projeto_luz() -> (Projeto, Id<Nivel>, Id<Parede>, Id<Comodo>) {
    let mut projeto = Projeto::novo("Luz");
    let (nivel, parede, comodo) = parede_de_teste(&mut projeto);
    (projeto, nivel, parede, comodo)
}

#[test]
fn del_misto_com_arandela_solta_sai_num_passo_so() {
    // Eletroduto (s-lp) e uma arandela que não está ligada a ele: o Del leva os dois, num passo só.
    let (mut projeto, nivel, parede, _) = projeto_luz();
    let s_id = na_parede(&mut projeto, parede, TipoDePonto::Interruptor, 1000.0);
    let lp_id = na_parede(&mut projeto, parede, TipoDePonto::LuzDeParede, 2000.0);
    let t_id = na_parede(&mut projeto, parede, TipoDePonto::Arandela, 3000.0);
    let e = ligar(&mut projeto, s_id, lp_id, EstadoDoEletroduto::Manual);
    let mut s = sessao_de(projeto, nivel, InstalacoesNaPlanta::Luz);
    let pos_t = posicao(s.projeto(), t_id);
    let anel_t = no_anel(&mut s, pos_t);
    let meio = meio_do_arco(s.projeto(), s_id, lp_id);
    clicar(&mut s, meio, Modificadores::NENHUM);
    clicar(&mut s, anel_t, somar());
    assert!(s.selecao().contem(Item::Ponto(t_id)), "{}", mensagens(&s));
    assert!(s.selecao().contem(Item::Eletroduto(e)));
    del(&mut s);
    assert!(s.projeto().pontos().obter(t_id).is_none());
    assert_eq!(estado(&s, e), Some(EstadoDoEletroduto::Recusado));
    assert!(s.desfazer().is_some(), "um passo só");
    assert!(s.projeto().pontos().obter(t_id).is_some());
    assert_eq!(estado(&s, e), Some(EstadoDoEletroduto::Manual));
}

#[test]
fn parede_com_ponto_ligado_e_eletroduto_saem_na_cascata() {
    // A parede e o eletroduto (dos pontos dela) vão no mesmo Del: o eletroduto sai na cascata do
    // modelo, sem ser marcado antes; um desfazer devolve tudo.
    let c = cena_luz(EstadoDoEletroduto::Manual);
    let (mut s, parede, e) = (c.s, c.parede, c.eletroduto);
    clicar(&mut s, Ponto2D::novo(3500.0, 0.0), Modificadores::NENHUM);
    let meio = meio_do_arco(s.projeto(), c.s_id, c.lp_id);
    clicar(&mut s, meio, somar());
    assert!(
        s.selecao().contem(Item::Parede(parede)),
        "{}",
        mensagens(&s)
    );
    assert!(s.selecao().contem(Item::Eletroduto(e)));
    del(&mut s);
    assert!(s.projeto().paredes().obter(parede).is_none());
    assert!(
        s.projeto().eletrodutos().obter(e).is_none(),
        "sai na cascata, não Recusado"
    );
    assert!(s.desfazer().is_some(), "um passo só");
    assert!(s.projeto().paredes().obter(parede).is_some());
    assert_eq!(estado(&s, e), Some(EstadoDoEletroduto::Manual));
}

#[test]
fn dois_eletrodutos_no_del_saem_num_passo_so() {
    let (mut projeto, nivel, parede, _) = projeto_luz();
    let s_id = na_parede(&mut projeto, parede, TipoDePonto::Interruptor, 1000.0);
    let lp_id = na_parede(&mut projeto, parede, TipoDePonto::LuzDeParede, 2000.0);
    let t_id = na_parede(&mut projeto, parede, TipoDePonto::Arandela, 3000.0);
    let e1 = ligar(&mut projeto, s_id, lp_id, EstadoDoEletroduto::Manual);
    let e2 = ligar(&mut projeto, lp_id, t_id, EstadoDoEletroduto::Manual);
    let mut s = sessao_de(projeto, nivel, InstalacoesNaPlanta::Luz);
    let meio1 = meio_do_arco(s.projeto(), s_id, lp_id);
    let meio2 = meio_do_arco(s.projeto(), lp_id, t_id);
    clicar(&mut s, meio1, Modificadores::NENHUM);
    let depois_1: Vec<Item> = s.selecao().itens().collect();
    assert!(
        depois_1.contains(&Item::Eletroduto(e1)),
        "{:?} {}",
        depois_1,
        mensagens(&s)
    );
    clicar(&mut s, meio2, Modificadores::NENHUM);
    assert!(s.selecao().contem(Item::Eletroduto(e2)));
    del(&mut s);
    assert_eq!(estado(&s, e1), Some(EstadoDoEletroduto::Recusado));
    assert_eq!(estado(&s, e2), Some(EstadoDoEletroduto::Recusado));
    assert!(s.desfazer().is_some(), "um passo só");
    assert_eq!(estado(&s, e1), Some(EstadoDoEletroduto::Manual));
    assert_eq!(estado(&s, e2), Some(EstadoDoEletroduto::Manual));
}

#[test]
fn apagado_nao_se_seleciona() {
    let mut c = cena_luz(EstadoDoEletroduto::Manual);
    let meio = meio_do_arco(c.s.projeto(), c.s_id, c.lp_id);
    clicar(&mut c.s, meio, Modificadores::NENHUM);
    del(&mut c.s);
    clicar(&mut c.s, meio, Modificadores::NENHUM);
    assert!(!c.s.selecao().contem(Item::Eletroduto(c.eletroduto)));
}

#[test]
fn manual_apagado_nao_volta_com_sugerir() {
    let mut c = cena_luz(EstadoDoEletroduto::Manual);
    let meio = meio_do_arco(c.s.projeto(), c.s_id, c.lp_id);
    clicar(&mut c.s, meio, Modificadores::NENHUM);
    del(&mut c.s);
    let _ =
        c.s.sugerir_eletrodutos(Some(c.nivel), modelo::FamiliaDoPonto::Luz);
    let vivos =
        c.s.projeto()
            .eletrodutos()
            .iter()
            .filter(|(_, x)| x.estado != EstadoDoEletroduto::Recusado)
            .count();
    assert_eq!(vivos, 0, "o par apagado não volta");
    assert_eq!(
        estado(&c.s, c.eletroduto),
        Some(EstadoDoEletroduto::Recusado)
    );
}

#[test]
fn desfazer_devolve_a_selecao_como_no_ponto() {
    // Depois de apagar e desfazer, o eletroduto volta a ser selecionável do mesmo jeito que o
    // ponto: a seleção que sobra é limpa nos dois casos (ou devolvida nos dois).
    let mut c = cena_luz(EstadoDoEletroduto::Manual);
    let pos = posicao(c.s.projeto(), c.s_id);
    let anel = no_anel(&mut c.s, pos);
    clicar(&mut c.s, anel, Modificadores::NENHUM);
    del(&mut c.s);
    c.s.desfazer();
    let ponto_sel = c.s.selecao().contem(Item::Ponto(c.s_id));

    let mut e = cena_luz(EstadoDoEletroduto::Manual);
    let meio = meio_do_arco(e.s.projeto(), e.s_id, e.lp_id);
    clicar(&mut e.s, meio, Modificadores::NENHUM);
    del(&mut e.s);
    e.s.desfazer();
    let eletro_sel = e.s.selecao().contem(Item::Eletroduto(e.eletroduto));
    assert_eq!(
        eletro_sel, ponto_sel,
        "eletroduto e ponto se comportam igual"
    );
}

#[test]
fn projeto_sem_eletroduto_gera_a_mesma_planta() {
    // Um eletroduto apagado (Recusado) não desenha nada: a planta fica igual à de um projeto sem ele.
    let quantas = |mut s: Sessao| {
        s.planta_com(|p, m| p.quadro(m).fundo.map(|f| f.primitivas.len()).unwrap_or(0))
    };
    let (mut com, nivel, parede, _) = projeto_luz();
    let s1 = na_parede(&mut com, parede, TipoDePonto::Interruptor, 1000.0);
    let l1 = na_parede(&mut com, parede, TipoDePonto::LuzDeParede, 2000.0);
    ligar(&mut com, s1, l1, EstadoDoEletroduto::Recusado);
    let (mut sem, nivel2, parede2, _) = projeto_luz();
    na_parede(&mut sem, parede2, TipoDePonto::Interruptor, 1000.0);
    na_parede(&mut sem, parede2, TipoDePonto::LuzDeParede, 2000.0);
    let _ = nivel2;
    assert_eq!(
        quantas(sessao_de(com, nivel, InstalacoesNaPlanta::Luz)),
        quantas(sessao_de(sem, nivel2, InstalacoesNaPlanta::Luz)),
    );
}

// Regra 4: M, S e copiar não mexem no eletroduto; ele acompanha os pontos.

#[test]
fn m_so_eletroduto_recusa_com_mensagem_e_nada_muda() {
    let mut c = cena_luz(EstadoDoEletroduto::Manual);
    let antes = (
        posicao(c.s.projeto(), c.s_id),
        posicao(c.s.projeto(), c.lp_id),
    );
    let meio = meio_do_arco(c.s.projeto(), c.s_id, c.lp_id);
    clicar(&mut c.s, meio, Modificadores::NENHUM);
    linha(&mut c.s, "M");
    assert!(
        mensagens(&c.s).contains(MSG_ACOMPANHA),
        "{}",
        mensagens(&c.s)
    );
    assert_eq!(estado(&c.s, c.eletroduto), Some(EstadoDoEletroduto::Manual));
    assert_eq!(posicao(c.s.projeto(), c.s_id), antes.0);
    assert_eq!(posicao(c.s.projeto(), c.lp_id), antes.1);
}

#[test]
fn s_so_eletroduto_recusa_com_mensagem_e_nada_muda() {
    let mut c = cena_luz(EstadoDoEletroduto::Manual);
    let meio = meio_do_arco(c.s.projeto(), c.s_id, c.lp_id);
    clicar(&mut c.s, meio, Modificadores::NENHUM);
    linha(&mut c.s, "S");
    assert!(
        mensagens(&c.s).contains(MSG_ACOMPANHA),
        "{}",
        mensagens(&c.s)
    );
    assert_eq!(estado(&c.s, c.eletroduto), Some(EstadoDoEletroduto::Manual));
}

#[test]
fn copiar_so_eletroduto_recusa_com_mensagem_e_nada_muda() {
    let mut c = cena_luz(EstadoDoEletroduto::Manual);
    let meio = meio_do_arco(c.s.projeto(), c.s_id, c.lp_id);
    clicar(&mut c.s, meio, Modificadores::NENHUM);
    linha(&mut c.s, "CO");
    assert!(
        mensagens(&c.s).contains(MSG_ACOMPANHA),
        "{}",
        mensagens(&c.s)
    );
    assert_eq!(c.s.projeto().eletrodutos().len(), 1);
    assert_eq!(estado(&c.s, c.eletroduto), Some(EstadoDoEletroduto::Manual));
}

#[test]
fn m_com_ponto_e_eletroduto_so_o_ponto_anda() {
    let mut c = cena_luz(EstadoDoEletroduto::Manual);
    let pos = posicao(c.s.projeto(), c.s_id);
    let anel = no_anel(&mut c.s, pos);
    let meio = meio_do_arco(c.s.projeto(), c.s_id, c.lp_id);
    clicar(&mut c.s, anel, Modificadores::NENHUM);
    clicar(&mut c.s, meio, somar());
    linha(&mut c.s, "M");
    linha(&mut c.s, "0,0");
    linha(&mut c.s, "500,0");
    assert!(
        posicao(c.s.projeto(), c.s_id).x > 1400.0,
        "o ponto andou: {}",
        mensagens(&c.s)
    );
    assert_eq!(posicao(c.s.projeto(), c.lp_id).x, 2000.0, "a luz não andou");
    assert_eq!(estado(&c.s, c.eletroduto), Some(EstadoDoEletroduto::Manual));
    assert!(
        c.s.selecao().contem(Item::Eletroduto(c.eletroduto)),
        "continua selecionado"
    );
}

#[test]
fn janela_com_ponto_e_eletroduto_move_so_os_pontos() {
    let mut c = cena_luz(EstadoDoEletroduto::Manual);
    c.s.planta_com(|p, m| {
        p.arrastar_de_a(
            m,
            Ponto2D::novo(500.0, -800.0),
            Ponto2D::novo(2500.0, 800.0),
            Modificadores::NENHUM,
        );
    });
    assert!(
        c.s.selecao().contem(Item::Eletroduto(c.eletroduto)),
        "{}",
        mensagens(&c.s)
    );
    linha(&mut c.s, "M");
    linha(&mut c.s, "0,0");
    linha(&mut c.s, "500,0");
    assert_eq!(posicao(c.s.projeto(), c.s_id).x, 1500.0);
    assert_eq!(posicao(c.s.projeto(), c.lp_id).x, 2500.0);
    assert_eq!(estado(&c.s, c.eletroduto), Some(EstadoDoEletroduto::Manual));
}

/// Arrasta na planta de `de` até `para` (pontos do desenho), com o botão esquerdo, sem modificadores.
fn arrastar(s: &mut Sessao, de: Ponto2D, para: Ponto2D) {
    s.planta_com(|pl, m| {
        pl.arrastar_de_a(m, de, para, Modificadores::NENHUM);
    });
}

#[test]
fn arrastar_o_meio_grava_a_flecha_e_vira_manual() {
    let mut c = cena_luz(EstadoDoEletroduto::Sugerido);
    let a = posicao(c.s.projeto(), c.s_id);
    let b = posicao(c.s.projeto(), c.lp_id);
    let f0 =
        c.s.projeto()
            .eletrodutos()
            .obter(c.eletroduto)
            .unwrap()
            .flecha;
    let meio = meio_do_arco(c.s.projeto(), c.s_id, c.lp_id);
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let d = dx.hypot(dy);
    let (nx, ny) = (-dy / d, dx / d);
    let (mx, my) = ((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
    let alvo = Ponto2D::novo(mx + 450.0 * nx, my + 450.0 * ny);
    // Primeiro seleciona o eletroduto (o arrasto só começa com ele selecionado).
    clicar(&mut c.s, meio, Modificadores::NENHUM);
    arrastar(&mut c.s, meio, alvo);
    let e = c.s.projeto().eletrodutos().obter(c.eletroduto).unwrap();
    assert_eq!(e.flecha, 450.0, "{}", mensagens(&c.s));
    assert_eq!(estado(&c.s, c.eletroduto), Some(EstadoDoEletroduto::Manual));
    assert!(c.s.desfazer().is_some(), "um passo só");
    let volta = c.s.projeto().eletrodutos().obter(c.eletroduto).unwrap();
    assert_eq!(volta.flecha, f0);
    assert_eq!(
        estado(&c.s, c.eletroduto),
        Some(EstadoDoEletroduto::Sugerido)
    );
}

#[test]
fn clique_no_meio_sem_mover_nao_grava() {
    let mut c = cena_luz(EstadoDoEletroduto::Sugerido);
    let meio = meio_do_arco(c.s.projeto(), c.s_id, c.lp_id);
    clicar(&mut c.s, meio, Modificadores::NENHUM);
    // Segundo clique com o eletroduto já selecionado, com movimento de 2 px (menos de 4 px).
    c.s.planta_com(|p, m| {
        let pa = p.visao().para_tela(meio);
        let pb = (pa.0 + 2.0, pa.1);
        p.botao_baixo(m, pa, BotaoDoMouse::Esquerdo, Modificadores::NENHUM);
        p.mover_mouse(m, pb, Modificadores::NENHUM);
        p.botao_cima(m, pb, BotaoDoMouse::Esquerdo, Modificadores::NENHUM);
    });
    assert_eq!(
        estado(&c.s, c.eletroduto),
        Some(EstadoDoEletroduto::Sugerido)
    );
    assert!(c.s.desfazer().is_none(), "clique não cria passo");
}

/// Arrasta o meio de `de` até `para` em pixels, apertando Esc antes de soltar (arrasto cancelado).
fn arrasta_e_esc(s: &mut Sessao, de: Ponto2D, para: Ponto2D) {
    s.planta_com(|p, m| {
        let pa = p.visao().para_tela(de);
        let pb = p.visao().para_tela(para);
        p.botao_baixo(m, pa, BotaoDoMouse::Esquerdo, Modificadores::NENHUM);
        p.mover_mouse(m, pb, Modificadores::NENHUM);
        p.tecla(m, TeclaDeComando::Esc);
        p.botao_cima(m, pb, BotaoDoMouse::Esquerdo, Modificadores::NENHUM);
    });
}

#[test]
fn esc_no_meio_do_arrasto_nao_grava() {
    let mut c = cena_luz(EstadoDoEletroduto::Sugerido);
    let f0 =
        c.s.projeto()
            .eletrodutos()
            .obter(c.eletroduto)
            .unwrap()
            .flecha;
    let meio = meio_do_arco(c.s.projeto(), c.s_id, c.lp_id);
    clicar(&mut c.s, meio, Modificadores::NENHUM);
    let alvo = Ponto2D::novo(meio.x, meio.y + 450.0);
    arrasta_e_esc(&mut c.s, meio, alvo);
    assert_eq!(
        c.s.projeto()
            .eletrodutos()
            .obter(c.eletroduto)
            .unwrap()
            .flecha,
        f0
    );
    assert_eq!(
        estado(&c.s, c.eletroduto),
        Some(EstadoDoEletroduto::Sugerido)
    );
    assert!(c.s.desfazer().is_none(), "Esc não cria passo");
}

#[test]
fn arrastar_longe_da_mira_do_meio_nao_comeca() {
    let mut c = cena_luz(EstadoDoEletroduto::Sugerido);
    let f0 =
        c.s.projeto()
            .eletrodutos()
            .obter(c.eletroduto)
            .unwrap()
            .flecha;
    let meio = meio_do_arco(c.s.projeto(), c.s_id, c.lp_id);
    clicar(&mut c.s, meio, Modificadores::NENHUM);
    let longe = Ponto2D::novo(meio.x, meio.y + 400.0);
    arrastar(&mut c.s, longe, Ponto2D::novo(meio.x, meio.y + 900.0));
    assert_eq!(
        c.s.projeto()
            .eletrodutos()
            .obter(c.eletroduto)
            .unwrap()
            .flecha,
        f0
    );
    assert_eq!(
        estado(&c.s, c.eletroduto),
        Some(EstadoDoEletroduto::Sugerido)
    );
}

#[test]
fn alca_no_meio_aparece_so_com_um_eletroduto_selecionado() {
    let mut c = cena_luz(EstadoDoEletroduto::Manual);
    let meio = meio_do_arco(c.s.projeto(), c.s_id, c.lp_id);
    let alcas = |s: &mut Sessao| s.planta_com(|pl, m| pl.quadro(m).alcas.len());
    assert_eq!(alcas(&mut c.s), 0, "sem seleção, sem alça");
    clicar(&mut c.s, meio, Modificadores::NENHUM);
    assert_eq!(alcas(&mut c.s), 1, "um eletroduto, uma alça");
    // Clique no vazio, longe de tudo, tira a seleção do modelo.
    clicar(
        &mut c.s,
        Ponto2D::novo(-50_000.0, -50_000.0),
        Modificadores::NENHUM,
    );
    assert_eq!(alcas(&mut c.s), 0, "sem seleção de novo, sem alça");
}

/// Luz com dois eletrodutos (s-lp e lp-t), ambos Sugeridos, e a arandela `t`.
/// Sessão, ponto s, ponto lp, ponto t, eletroduto s-lp e eletroduto lp-t.
type DoisEletrodutos = (
    Sessao,
    Id<Ponto>,
    Id<Ponto>,
    Id<Ponto>,
    Id<Eletroduto>,
    Id<Eletroduto>,
);

fn luz_com_dois_eletrodutos() -> DoisEletrodutos {
    let (mut projeto, nivel, parede, _) = projeto_luz();
    let s_id = na_parede(&mut projeto, parede, TipoDePonto::Interruptor, 1000.0);
    let lp_id = na_parede(&mut projeto, parede, TipoDePonto::LuzDeParede, 2000.0);
    let t_id = na_parede(&mut projeto, parede, TipoDePonto::Arandela, 3000.0);
    let e1 = ligar(&mut projeto, s_id, lp_id, EstadoDoEletroduto::Sugerido);
    let e2 = ligar(&mut projeto, lp_id, t_id, EstadoDoEletroduto::Sugerido);
    (
        sessao_de(projeto, nivel, InstalacoesNaPlanta::Luz),
        s_id,
        lp_id,
        t_id,
        e1,
        e2,
    )
}

/// O ponto do arco de `s_id`-`lp_id` deslocado `d` mm a partir do meio da reta, pela normal.
fn alvo_na_normal(s: &Sessao, s_id: Id<Ponto>, lp_id: Id<Ponto>, d: f64) -> Ponto2D {
    let a = posicao(s.projeto(), s_id);
    let b = posicao(s.projeto(), lp_id);
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let len = dx.hypot(dy);
    let (nx, ny) = (-dy / len, dx / len);
    let (mx, my) = ((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
    Ponto2D::novo(mx + d * nx, my + d * ny)
}

fn flecha_de(s: &Sessao, id: Id<Eletroduto>) -> f64 {
    s.projeto().eletrodutos().obter(id).unwrap().flecha
}

#[test]
fn somente_leitura_nao_comeca_o_arrasto_do_meio() {
    let mut c = cena_luz(EstadoDoEletroduto::Sugerido);
    let f0 = flecha_de(&c.s, c.eletroduto);
    let meio = meio_do_arco(c.s.projeto(), c.s_id, c.lp_id);
    clicar(&mut c.s, meio, Modificadores::NENHUM);
    c.s.definir_somente_leitura(true);
    let alvo = alvo_na_normal(&c.s, c.s_id, c.lp_id, 450.0);
    arrastar(&mut c.s, meio, alvo);
    assert_eq!(flecha_de(&c.s, c.eletroduto), f0);
    assert_eq!(
        estado(&c.s, c.eletroduto),
        Some(EstadoDoEletroduto::Sugerido)
    );
}

#[test]
fn dois_eletrodutos_selecionados_nao_arrastam_nem_tem_alca() {
    let (mut s, s_id, lp_id, t_id, e1, e2) = luz_com_dois_eletrodutos();
    let meio1 = meio_do_arco(s.projeto(), s_id, lp_id);
    let meio2 = meio_do_arco(s.projeto(), lp_id, t_id);
    clicar(&mut s, meio1, Modificadores::NENHUM);
    clicar(&mut s, meio2, somar());
    assert!(
        s.selecao().contem(Item::Eletroduto(e1)),
        "{}",
        mensagens(&s)
    );
    assert!(
        s.selecao().contem(Item::Eletroduto(e2)),
        "{}",
        mensagens(&s)
    );
    let alcas = s.planta_com(|pl, m| pl.quadro(m).alcas.len());
    assert_eq!(alcas, 0, "dois selecionados, nenhuma alça");
    let f1 = flecha_de(&s, e1);
    let alvo = alvo_na_normal(&s, s_id, lp_id, 450.0);
    arrastar(&mut s, meio1, alvo);
    assert_eq!(flecha_de(&s, e1), f1, "dois selecionados não arrastam");
}

#[test]
fn arrastado_para_450_continua_450_ao_sugerir_de_novo() {
    let mut c = cena_luz(EstadoDoEletroduto::Sugerido);
    let meio = meio_do_arco(c.s.projeto(), c.s_id, c.lp_id);
    clicar(&mut c.s, meio, Modificadores::NENHUM);
    let alvo = alvo_na_normal(&c.s, c.s_id, c.lp_id, 450.0);
    arrastar(&mut c.s, meio, alvo);
    assert_eq!(flecha_de(&c.s, c.eletroduto), 450.0, "{}", mensagens(&c.s));
    assert!(
        c.s.sugerir_eletrodutos(Some(c.nivel), modelo::FamiliaDoPonto::Luz)
            .is_ok()
    );
    assert_eq!(flecha_de(&c.s, c.eletroduto), 450.0);
    assert_eq!(estado(&c.s, c.eletroduto), Some(EstadoDoEletroduto::Manual));
}

#[test]
fn arrasto_alem_da_metade_da_distancia_prende() {
    let mut c = cena_luz(EstadoDoEletroduto::Sugerido);
    let a = posicao(c.s.projeto(), c.s_id);
    let b = posicao(c.s.projeto(), c.lp_id);
    let limite = (a.x - b.x).hypot(a.y - b.y).div_euclid(2.0);
    let meio = meio_do_arco(c.s.projeto(), c.s_id, c.lp_id);
    clicar(&mut c.s, meio, Modificadores::NENHUM);
    let alvo = alvo_na_normal(&c.s, c.s_id, c.lp_id, 5000.0);
    arrastar(&mut c.s, meio, alvo);
    assert_eq!(flecha_de(&c.s, c.eletroduto), limite, "{}", mensagens(&c.s));
}

#[test]
fn salto_ligado_nao_muda_a_conta_da_flecha() {
    let mut c = cena_luz(EstadoDoEletroduto::Sugerido);
    c.s.planta_com(|p, _| p.modos_mut().entrada.modos.definir_salto(true));
    let meio = meio_do_arco(c.s.projeto(), c.s_id, c.lp_id);
    clicar(&mut c.s, meio, Modificadores::NENHUM);
    let alvo = alvo_na_normal(&c.s, c.s_id, c.lp_id, 450.0);
    arrastar(&mut c.s, meio, alvo);
    assert_eq!(flecha_de(&c.s, c.eletroduto), 450.0, "{}", mensagens(&c.s));
}

#[test]
fn eletroduto_apagado_no_meio_do_arrasto_da_erro_e_nao_grava() {
    let mut c = cena_luz(EstadoDoEletroduto::Sugerido);
    let f0 = flecha_de(&c.s, c.eletroduto);
    let meio = meio_do_arco(c.s.projeto(), c.s_id, c.lp_id);
    clicar(&mut c.s, meio, Modificadores::NENHUM);
    let alvo = alvo_na_normal(&c.s, c.s_id, c.lp_id, 450.0);
    c.s.planta_com(|p, m| {
        let pa = p.visao().para_tela(meio);
        let pb = p.visao().para_tela(alvo);
        p.botao_baixo(m, pa, BotaoDoMouse::Esquerdo, Modificadores::NENHUM);
        p.mover_mouse(m, pb, Modificadores::NENHUM);
    });
    c.s.apagar_eletrodutos(&[c.eletroduto]).unwrap();
    c.s.planta_com(|p, m| {
        let pb = p.visao().para_tela(alvo);
        p.botao_cima(m, pb, BotaoDoMouse::Esquerdo, Modificadores::NENHUM);
    });
    assert!(
        mensagens(&c.s).contains("Esse eletroduto não existe mais."),
        "{}",
        mensagens(&c.s)
    );
    assert_eq!(flecha_de(&c.s, c.eletroduto), f0);
    assert_eq!(
        estado(&c.s, c.eletroduto),
        Some(EstadoDoEletroduto::Recusado)
    );
}

/// Esc com um comando começado no meio do arrasto: o gesto some e soltar não grava.
#[test]
fn comando_no_meio_do_arrasto_e_esc_nao_gravam_a_curva() {
    let mut c = cena_luz(EstadoDoEletroduto::Sugerido);
    let f0 = flecha_de(&c.s, c.eletroduto);
    let meio = meio_do_arco(c.s.projeto(), c.s_id, c.lp_id);
    clicar(&mut c.s, meio, Modificadores::NENHUM);
    let alvo = alvo_na_normal(&c.s, c.s_id, c.lp_id, 450.0);
    c.s.planta_com(|p, m| {
        let pa = p.visao().para_tela(meio);
        let pb = p.visao().para_tela(alvo);
        p.botao_baixo(m, pa, BotaoDoMouse::Esquerdo, Modificadores::NENHUM);
        p.mover_mouse(m, pb, Modificadores::NENHUM);
        p.linha_enter(m, "PTO");
        p.tecla(m, TeclaDeComando::Esc);
        p.botao_cima(m, pb, BotaoDoMouse::Esquerdo, Modificadores::NENHUM);
    });
    assert_eq!(flecha_de(&c.s, c.eletroduto), f0, "{}", mensagens(&c.s));
}

#[test]
fn luz_para_forca_tira_o_eletroduto_da_selecao() {
    let mut c = cena_luz(EstadoDoEletroduto::Manual);
    let meio = meio_do_arco(c.s.projeto(), c.s_id, c.lp_id);
    clicar(&mut c.s, meio, Modificadores::NENHUM);
    assert!(c.s.selecao().contem(Item::Eletroduto(c.eletroduto)));
    c.s.planta_com(|p, m| p.mostrar_instalacoes(m, InstalacoesNaPlanta::Forca));
    assert!(
        !c.s.selecao().contem(Item::Eletroduto(c.eletroduto)),
        "{}",
        mensagens(&c.s)
    );
}

#[test]
fn so_simbolos_tira_os_eletrodutos_e_deixa_os_pontos() {
    let mut c = cena_luz(EstadoDoEletroduto::Manual);
    let meio = meio_do_arco(c.s.projeto(), c.s_id, c.lp_id);
    let pos = posicao(c.s.projeto(), c.s_id);
    let anel = no_anel(&mut c.s, pos);
    clicar(&mut c.s, anel, Modificadores::NENHUM);
    clicar(&mut c.s, meio, somar());
    assert!(
        c.s.selecao().contem(Item::Ponto(c.s_id)),
        "{}",
        mensagens(&c.s)
    );
    assert!(c.s.selecao().contem(Item::Eletroduto(c.eletroduto)));
    c.s.planta_com(|p, m| p.mostrar_instalacoes(m, InstalacoesNaPlanta::SoSimbolos));
    assert!(!c.s.selecao().contem(Item::Eletroduto(c.eletroduto)));
    assert!(
        c.s.selecao().contem(Item::Ponto(c.s_id)),
        "os pontos ficam como hoje"
    );
}

#[test]
fn refazer_depois_de_desfazer_um_del_nao_deixa_o_eletroduto_selecionado() {
    let mut c = cena_luz(EstadoDoEletroduto::Manual);
    let meio = meio_do_arco(c.s.projeto(), c.s_id, c.lp_id);
    clicar(&mut c.s, meio, Modificadores::NENHUM);
    del(&mut c.s);
    assert!(c.s.desfazer().is_some());
    assert!(c.s.refazer().is_some());
    assert_eq!(
        estado(&c.s, c.eletroduto),
        Some(EstadoDoEletroduto::Recusado)
    );
    assert!(!c.s.selecao().contem(Item::Eletroduto(c.eletroduto)));
}

#[test]
fn pegar_a_5_px_do_meio_e_arrastar_100_mm_muda_a_flecha_em_100() {
    let mut c = cena_luz(EstadoDoEletroduto::Sugerido);
    let f0 = flecha_de(&c.s, c.eletroduto);
    let meio = meio_do_arco(c.s.projeto(), c.s_id, c.lp_id);
    clicar(&mut c.s, meio, Modificadores::NENHUM);
    let a = posicao(c.s.projeto(), c.s_id);
    let b = posicao(c.s.projeto(), c.lp_id);
    let len = (b.x - a.x).hypot(b.y - a.y);
    let (nx, ny) = (-(b.y - a.y) / len, (b.x - a.x) / len);
    let (pegada, alvo) = c.s.planta_com(|p, _| {
        let mm5 = p.visao().em_unidades(5.0);
        let ini = Ponto2D::novo(meio.x + mm5 * nx, meio.y + mm5 * ny);
        (ini, Ponto2D::novo(ini.x + 100.0 * nx, ini.y + 100.0 * ny))
    });
    arrastar(&mut c.s, pegada, alvo);
    assert_eq!(
        flecha_de(&c.s, c.eletroduto) - f0,
        100.0,
        "{}",
        mensagens(&c.s)
    );
}

#[test]
fn orto_ligado_nao_muda_a_conta_da_flecha() {
    let mut c = cena_luz(EstadoDoEletroduto::Sugerido);
    c.s.planta_com(|p, m| {
        p.tecla(m, TeclaDeComando::F8);
    });
    let meio = meio_do_arco(c.s.projeto(), c.s_id, c.lp_id);
    clicar(&mut c.s, meio, Modificadores::NENHUM);
    let alvo = alvo_na_normal(&c.s, c.s_id, c.lp_id, 450.0);
    arrastar(&mut c.s, meio, alvo);
    assert_eq!(flecha_de(&c.s, c.eletroduto), 450.0, "{}", mensagens(&c.s));
}

#[test]
fn soltar_com_a_mesma_flecha_nao_cria_passo() {
    let mut c = cena_luz(EstadoDoEletroduto::Sugerido);
    let meio = meio_do_arco(c.s.projeto(), c.s_id, c.lp_id);
    clicar(&mut c.s, meio, Modificadores::NENHUM);
    c.s.planta_com(|p, m| {
        let pa = p.visao().para_tela(meio);
        let pb = p.visao().para_tela(Ponto2D::novo(meio.x + 50.0, meio.y));
        p.botao_baixo(m, pa, BotaoDoMouse::Esquerdo, Modificadores::NENHUM);
        p.mover_mouse(m, pb, Modificadores::NENHUM);
        p.mover_mouse(m, pa, Modificadores::NENHUM);
        p.botao_cima(m, pa, BotaoDoMouse::Esquerdo, Modificadores::NENHUM);
    });
    assert!(c.s.desfazer().is_none(), "mesma flecha, nenhum passo");
}

#[test]
fn vista_trocada_no_meio_do_arrasto_nao_grava() {
    let mut c = cena_luz(EstadoDoEletroduto::Sugerido);
    let f0 = flecha_de(&c.s, c.eletroduto);
    let meio = meio_do_arco(c.s.projeto(), c.s_id, c.lp_id);
    clicar(&mut c.s, meio, Modificadores::NENHUM);
    let alvo = alvo_na_normal(&c.s, c.s_id, c.lp_id, 450.0);
    c.s.planta_com(|p, m| {
        let pa = p.visao().para_tela(meio);
        let pb = p.visao().para_tela(alvo);
        p.botao_baixo(m, pa, BotaoDoMouse::Esquerdo, Modificadores::NENHUM);
        p.mover_mouse(m, pb, Modificadores::NENHUM);
        p.mostrar(QueMostrar::Planta(Escopo::Nivel(None)));
        p.botao_cima(m, pb, BotaoDoMouse::Esquerdo, Modificadores::NENHUM);
    });
    assert_eq!(flecha_de(&c.s, c.eletroduto), f0, "{}", mensagens(&c.s));
}

/// Muda o apoio de um ponto por fora da planta, por uma transação do projeto.
fn mover_ponto_por_fora(s: &mut Sessao, ponto: Id<Ponto>, novo: ApoioDoPonto) {
    s.aplicar_no_projeto(|projeto| {
        projeto.transacao("mover ponto por fora", |tx| {
            tx.alterar(ponto, |p: &mut Ponto| p.apoio = novo.clone())
        })
    })
    .unwrap();
}

#[test]
fn ponto_movido_por_fora_no_meio_do_arrasto_da_erro_e_nao_grava() {
    let mut c = cena_luz(EstadoDoEletroduto::Sugerido);
    let f0 = flecha_de(&c.s, c.eletroduto);
    let meio = meio_do_arco(c.s.projeto(), c.s_id, c.lp_id);
    clicar(&mut c.s, meio, Modificadores::NENHUM);
    let alvo = alvo_na_normal(&c.s, c.s_id, c.lp_id, 450.0);
    let novo = ApoioDoPonto::Parede {
        parede: c.parede,
        posicao: 2500.0,
        lado_referencia: false,
    };
    c.s.planta_com(|p, m| {
        let pa = p.visao().para_tela(meio);
        let pb = p.visao().para_tela(alvo);
        p.botao_baixo(m, pa, BotaoDoMouse::Esquerdo, Modificadores::NENHUM);
        p.mover_mouse(m, pb, Modificadores::NENHUM);
    });
    mover_ponto_por_fora(&mut c.s, c.lp_id, novo);
    c.s.planta_com(|p, m| {
        let pb = p.visao().para_tela(alvo);
        p.botao_cima(m, pb, BotaoDoMouse::Esquerdo, Modificadores::NENHUM);
    });
    assert!(
        mensagens(&c.s).contains("Esse eletroduto não existe mais."),
        "{}",
        mensagens(&c.s)
    );
    assert_eq!(flecha_de(&c.s, c.eletroduto), f0);
}

#[test]
fn sugerir_de_novo_nao_deixa_eletroduto_morto_na_selecao() {
    let mut c = cena_luz(EstadoDoEletroduto::Sugerido);
    let meio = meio_do_arco(c.s.projeto(), c.s_id, c.lp_id);
    clicar(&mut c.s, meio, Modificadores::NENHUM);
    assert!(c.s.selecao().contem(Item::Eletroduto(c.eletroduto)));
    let novo = ApoioDoPonto::Parede {
        parede: c.parede,
        posicao: 2500.0,
        lado_referencia: false,
    };
    mover_ponto_por_fora(&mut c.s, c.lp_id, novo);
    assert!(
        c.s.sugerir_eletrodutos(Some(c.nivel), modelo::FamiliaDoPonto::Luz)
            .is_ok()
    );
    let vivo =
        c.s.projeto()
            .eletrodutos()
            .obter(c.eletroduto)
            .is_some_and(|e| e.estado != EstadoDoEletroduto::Recusado);
    let na_selecao = c.s.selecao().contem(Item::Eletroduto(c.eletroduto));
    assert!(!na_selecao || vivo, "a seleção guarda eletroduto morto");
}

#[test]
fn par_girado_90_graus_mede_o_mesmo_lado_na_planta() {
    let (mut projeto, nivel, _, comodo) = projeto_luz();
    let s_id = ponto_com_apoio(
        &mut projeto,
        TipoDePonto::LuzDeTeto,
        ApoioDoPonto::Forro {
            comodo,
            ponto: PontoPlanta {
                x: 1000.0,
                y: 500.0,
            },
        },
    );
    let lp_id = ponto_com_apoio(
        &mut projeto,
        TipoDePonto::LuzDeTeto,
        ApoioDoPonto::Forro {
            comodo,
            ponto: PontoPlanta {
                x: 1000.0,
                y: 2500.0,
            },
        },
    );
    let e = ligar(&mut projeto, s_id, lp_id, EstadoDoEletroduto::Manual);
    let mut s = sessao_de(projeto, nivel, InstalacoesNaPlanta::Luz);
    let meio = meio_do_arco(s.projeto(), s_id, lp_id);
    clicar(&mut s, meio, Modificadores::NENHUM);
    // De (1000, 500) a (1000, 2500): a esquerda de quem vai para cima é x menor.
    let alvo = Ponto2D::novo(1000.0 - 777.0, 1500.0);
    arrastar(&mut s, meio, alvo);
    assert_eq!(flecha_de(&s, e), 777.0, "{}", mensagens(&s));
}

#[test]
fn apagar_pela_sessao_tira_o_eletroduto_da_selecao() {
    let mut c = cena_luz(EstadoDoEletroduto::Manual);
    let meio = meio_do_arco(c.s.projeto(), c.s_id, c.lp_id);
    clicar(&mut c.s, meio, Modificadores::NENHUM);
    assert!(c.s.selecao().contem(Item::Eletroduto(c.eletroduto)));
    c.s.apagar_eletrodutos(&[c.eletroduto]).unwrap();
    assert!(
        !c.s.selecao().contem(Item::Eletroduto(c.eletroduto)),
        "{}",
        mensagens(&c.s)
    );
}

/// A flecha depois de apertar a 5 px do meio e soltar em um ponto fixo do desenho, com ou sem zoom
/// no meio do arrasto (o zoom muda a vista; o ponto em mm não muda).
fn flecha_com_zoom_no_meio(zoom: bool) -> f64 {
    let mut c = cena_luz(EstadoDoEletroduto::Sugerido);
    let meio = meio_do_arco(c.s.projeto(), c.s_id, c.lp_id);
    clicar(&mut c.s, meio, Modificadores::NENHUM);
    let a = posicao(c.s.projeto(), c.s_id);
    let b = posicao(c.s.projeto(), c.lp_id);
    let len = (b.x - a.x).hypot(b.y - a.y);
    let (nx, ny) = (-(b.y - a.y) / len, (b.x - a.x) / len);
    c.s.planta_com(|p, m| {
        let mm5 = p.visao().em_unidades(5.0);
        let pegada = Ponto2D::novo(meio.x + mm5 * nx, meio.y + mm5 * ny);
        let destino = Ponto2D::novo(meio.x + 300.0 * nx, meio.y + 300.0 * ny);
        let pa = p.visao().para_tela(pegada);
        p.botao_baixo(m, pa, BotaoDoMouse::Esquerdo, Modificadores::NENHUM);
        if zoom {
            let longe = (pa.0 + 200.0, pa.1 + 200.0);
            p.mover_mouse(m, longe, Modificadores::NENHUM);
            p.roda(m, 3.0, longe);
        }
        let pb = p.visao().para_tela(destino);
        p.mover_mouse(m, pb, Modificadores::NENHUM);
        p.botao_cima(m, pb, BotaoDoMouse::Esquerdo, Modificadores::NENHUM);
    });
    flecha_de(&c.s, c.eletroduto)
}

#[test]
fn zoom_no_meio_do_arrasto_nao_muda_a_curva() {
    let sem_zoom = flecha_com_zoom_no_meio(false);
    let com_zoom = flecha_com_zoom_no_meio(true);
    assert!(
        (com_zoom - sem_zoom).abs() < 0.01,
        "com zoom {com_zoom}, sem zoom {sem_zoom}"
    );
}
