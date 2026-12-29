//! Ligar na planta (E6b): dois cliques em pontos criam um eletroduto `Manual`, `Teto` e a flecha
//! padrão; as recusas do começo e do par, o Ctrl+Z, o seletor e a vista trocados, e o ponto a
//! demolir. Sem tela: usa o `Planta` e a `Sessao`, como `eletroduto_na_planta.rs`.

use cad2d::exibicao::FormaPrimitiva;
use cad2d::vistas::Escopo;
use editor::planta::{
    AlvoDaEdicao, Cardinal, InstalacoesNaPlanta, OpcaoDeVista, QueMostrar, TeclaDeComando, Verbo,
};
use editor::{Item, Modificadores, Sessao};
use modelo::FamiliaDoPonto;
use modelo::{
    Ambiente, ApoioDoPonto, Comodo, Eletroduto, Erro, EstadoDoEletroduto, Fase, Id, LadoReferencia,
    Nivel, Parede, PercursoDoEletroduto, Ponto, Ponto2D, PontoPlanta, Projeto, TipoDePonto,
    posicao_do_ponto_em_planta,
};

/// Flecha padrão de 3000 mm: 15% da distância, em mm.
const FLECHA_DE_3000: f64 = 450.0;

fn ligar_existente(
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
                flecha: -300.0,
                estado,
            }))
        })
        .unwrap();
    id
}

/// Uma parede de 4000 mm com dois pontos: `ta` em `pa` e `tb` em `pb` (mm ao longo da parede).
fn par(
    ta: TipoDePonto,
    pa: f64,
    tb: TipoDePonto,
    pb: f64,
    mostrar: InstalacoesNaPlanta,
) -> (Sessao, Id<Ponto>, Id<Ponto>, Id<Nivel>) {
    let mut projeto = Projeto::novo("Ligar");
    let (nivel, parede, _) = parede_de_teste(&mut projeto);
    let a = na_parede(&mut projeto, parede, ta, pa);
    let b = na_parede(&mut projeto, parede, tb, pb);
    (sessao_de(projeto, nivel, mostrar), a, b, nivel)
}

/// Um par de Luz com o eletroduto `estado` já gravado entre eles: (sessão, a, b, id do eletroduto).
fn par_com_eletroduto(
    estado: EstadoDoEletroduto,
) -> (Sessao, Id<Ponto>, Id<Ponto>, Id<Eletroduto>) {
    let mut projeto = Projeto::novo("Ligar");
    let (nivel, parede, _) = parede_de_teste(&mut projeto);
    let a = na_parede(&mut projeto, parede, TipoDePonto::Interruptor, 500.0);
    let b = na_parede(&mut projeto, parede, TipoDePonto::LuzDeParede, 3500.0);
    let id = ligar_existente(&mut projeto, a, b, estado);
    (
        sessao_de(projeto, nivel, InstalacoesNaPlanta::Luz),
        a,
        b,
        id,
    )
}

/// O vértice do símbolo do ponto `id` mais perto do meio dele (o clique no anel).
fn no_anel_do(s: &mut Sessao, id: Id<Ponto>) -> Ponto2D {
    let p = posicao(s.projeto(), id);
    no_anel(s, p)
}

/// O clique no meio do símbolo do ponto `id`.
fn clicar_no_meio(s: &mut Sessao, id: Id<Ponto>) {
    let p = posicao(s.projeto(), id);
    clicar(s, p, sem_modificadores());
}

fn comando(s: &mut Sessao) {
    linha(s, "LIG");
}

fn eletrodutos(s: &Sessao) -> usize {
    s.projeto().eletrodutos().iter().count()
}

fn sem_modificadores() -> Modificadores {
    Modificadores::default()
}

fn pedir_ctrl_z(s: &mut Sessao) {
    s.planta_com(|p, m| {
        p.tecla(m, TeclaDeComando::CtrlZ);
    });
}

#[test]
fn liga_dois_pontos_com_flecha_padrao_teto_e_manual() {
    let (mut s, a, b, _) = par(
        TipoDePonto::Interruptor,
        500.0,
        TipoDePonto::LuzDeParede,
        3500.0,
        InstalacoesNaPlanta::Luz,
    );
    comando(&mut s);
    let pa = no_anel_do(&mut s, a);
    clicar(&mut s, pa, sem_modificadores());
    let pb = no_anel_do(&mut s, b);
    clicar(&mut s, pb, sem_modificadores());
    assert_eq!(eletrodutos(&s), 1);
    let e = s.projeto().eletrodutos().iter().next().unwrap().1;
    assert_eq!(e.estado, EstadoDoEletroduto::Manual);
    assert_eq!(e.percurso, PercursoDoEletroduto::Teto);
    assert!(
        (e.flecha - FLECHA_DE_3000).abs() < 1e-9,
        "flecha {}",
        e.flecha
    );
    assert!(
        mensagens(&s).contains("Eletroduto criado."),
        "{}",
        mensagens(&s)
    );
}

#[test]
fn par_recusado_vira_manual_no_mesmo_registro() {
    let (mut s, a, b, id) = par_com_eletroduto(EstadoDoEletroduto::Recusado);
    comando(&mut s);
    let pa = no_anel_do(&mut s, a);
    clicar(&mut s, pa, sem_modificadores());
    let pb = no_anel_do(&mut s, b);
    clicar(&mut s, pb, sem_modificadores());
    assert_eq!(eletrodutos(&s), 1, "não cria um segundo registro");
    assert_eq!(estado(&s, id), Some(EstadoDoEletroduto::Manual));
}

#[test]
fn par_ja_ligado_recusa_sem_gravar() {
    let (mut s, a, b, _) = par_com_eletroduto(EstadoDoEletroduto::Manual);
    comando(&mut s);
    let pa = no_anel_do(&mut s, a);
    clicar(&mut s, pa, sem_modificadores());
    let pb = no_anel_do(&mut s, b);
    clicar(&mut s, pb, sem_modificadores());
    assert_eq!(eletrodutos(&s), 1);
    assert!(
        mensagens(&s).contains("Esses pontos já estão ligados."),
        "{}",
        mensagens(&s)
    );
}

#[test]
fn mesmo_ponto_recusa_e_continua_pedindo() {
    let (mut s, a, _, _) = par(
        TipoDePonto::Interruptor,
        500.0,
        TipoDePonto::LuzDeParede,
        3500.0,
        InstalacoesNaPlanta::Luz,
    );
    comando(&mut s);
    let pa = no_anel_do(&mut s, a);
    clicar(&mut s, pa, sem_modificadores());
    clicar(&mut s, pa, sem_modificadores());
    assert_eq!(eletrodutos(&s), 0);
    assert!(
        mensagens(&s).contains("Escolha dois pontos diferentes."),
        "{}",
        mensagens(&s)
    );
    assert_eq!(
        s.planta().ligar_em_curso().map(|l| l.primeiro),
        Some(Some(a))
    );
}

#[test]
fn tomada_nao_aparece_em_luz() {
    let (mut s, a, _, _) = par(
        TipoDePonto::TomadaBaixa,
        500.0,
        TipoDePonto::LuzDeParede,
        3500.0,
        InstalacoesNaPlanta::Luz,
    );
    comando(&mut s);
    clicar_no_meio(&mut s, a);
    assert_eq!(eletrodutos(&s), 0);
    assert!(
        mensagens(&s).contains("Clique num ponto de instalação."),
        "{}",
        mensagens(&s)
    );
}

/// O centro do símbolo do ponto `id`: a média dos vértices do anel dele (o círculo do interruptor
/// fica deslocado do ponto, então o centro não é a posição).
fn centro_do_simbolo(s: &mut Sessao, id: Id<Ponto>) -> Ponto2D {
    let p = posicao(s.projeto(), id);
    s.planta_com(|pl, m| {
        let q = pl.quadro(m);
        let exib = q.fundo.as_deref().expect("a planta gerada");
        let mut vs: Vec<Ponto2D> = Vec::new();
        for prim in &exib.primitivas {
            if prim.camada.as_ref() != "AX-PONTOS" {
                continue;
            }
            if let FormaPrimitiva::Segmento { a, b } = &prim.forma {
                for v in [*a, *b] {
                    if (v.x - p.x).hypot(v.y - p.y) < 400.0 {
                        vs.push(v);
                    }
                }
            }
        }
        let n = vs.len() as f64;
        Ponto2D::novo(
            vs.iter().map(|v| v.x).sum::<f64>() / n,
            vs.iter().map(|v| v.y).sum::<f64>() / n,
        )
    })
}

#[test]
fn clique_no_meio_do_interruptor_liga() {
    let (mut s, a, b, _) = par(
        TipoDePonto::Interruptor,
        500.0,
        TipoDePonto::LuzDeParede,
        3500.0,
        InstalacoesNaPlanta::Luz,
    );
    comando(&mut s);
    let ca = centro_do_simbolo(&mut s, a);
    clicar(&mut s, ca, sem_modificadores());
    let cb = centro_do_simbolo(&mut s, b);
    clicar(&mut s, cb, sem_modificadores());
    assert_eq!(eletrodutos(&s), 1, "{}", mensagens(&s));
}

#[test]
fn comeco_recusa_sem_luz_ou_forca() {
    let (mut s, _, _, _) = par(
        TipoDePonto::Interruptor,
        500.0,
        TipoDePonto::LuzDeParede,
        3500.0,
        InstalacoesNaPlanta::SoSimbolos,
    );
    comando(&mut s);
    assert!(
        mensagens(&s).contains("Escolha Luz ou Força em Instalações para ligar pontos."),
        "{}",
        mensagens(&s)
    );
    assert!(s.planta().ligar_em_curso().is_none());
}

#[test]
fn dois_pares_seguidos_e_ctrl_z_desfaz_um_a_um() {
    let mut projeto = Projeto::novo("Ligar");
    let (nivel, parede, _) = parede_de_teste(&mut projeto);
    let s1 = na_parede(&mut projeto, parede, TipoDePonto::Interruptor, 500.0);
    let l1 = na_parede(&mut projeto, parede, TipoDePonto::LuzDeParede, 1500.0);
    let s2 = na_parede(&mut projeto, parede, TipoDePonto::Interruptor, 2500.0);
    let l2 = na_parede(&mut projeto, parede, TipoDePonto::LuzDeParede, 3500.0);
    let mut s = sessao_de(projeto, nivel, InstalacoesNaPlanta::Luz);
    comando(&mut s);
    for id in [s1, l1, s2, l2] {
        let p = no_anel_do(&mut s, id);
        clicar(&mut s, p, sem_modificadores());
    }
    assert_eq!(eletrodutos(&s), 2);
    pedir_ctrl_z(&mut s);
    assert_eq!(eletrodutos(&s), 1, "Ctrl+Z desfaz só o último par");
    pedir_ctrl_z(&mut s);
    assert_eq!(eletrodutos(&s), 0, "o segundo Ctrl+Z desfaz o primeiro par");
}

#[test]
fn seletor_trocado_no_meio_solta_o_primeiro() {
    let (mut s, a, b, _) = par(
        TipoDePonto::Interruptor,
        500.0,
        TipoDePonto::LuzDeParede,
        3500.0,
        InstalacoesNaPlanta::Luz,
    );
    comando(&mut s);
    clicar_no_meio(&mut s, a);
    s.planta_com(|p, m| p.mostrar_instalacoes(m, InstalacoesNaPlanta::SoSimbolos));
    clicar_no_meio(&mut s, b);
    assert_eq!(eletrodutos(&s), 0);
    assert_eq!(s.planta().ligar_em_curso().map(|l| l.primeiro), Some(None));
    assert!(mensagens(&s).contains("Escolha Luz ou Força em Instalações para ligar pontos."));
}

#[test]
fn vista_trocada_no_meio_solta_o_primeiro() {
    let (mut s, a, _, _) = par(
        TipoDePonto::Interruptor,
        500.0,
        TipoDePonto::LuzDeParede,
        3500.0,
        InstalacoesNaPlanta::Luz,
    );
    comando(&mut s);
    let pa = no_anel_do(&mut s, a);
    clicar(&mut s, pa, sem_modificadores());
    s.planta_com(|p, _| p.mostrar(QueMostrar::Planta(Escopo::Nivel(None))));
    assert_eq!(s.planta().ligar_em_curso().map(|l| l.primeiro), Some(None));
    assert!(
        mensagens(&s).contains("Clique no primeiro ponto de novo: a vista mudou."),
        "{}",
        mensagens(&s)
    );
    clicar(&mut s, Ponto2D::novo(1000.0, 1000.0), sem_modificadores());
    assert_eq!(eletrodutos(&s), 0);
}

#[test]
fn ponto_a_demolir_nao_e_aceito() {
    let mut projeto = Projeto::novo("Ligar");
    let (nivel, parede, _) = parede_de_teste(&mut projeto);
    let a = na_parede(&mut projeto, parede, TipoDePonto::Interruptor, 500.0);
    let b = na_parede(&mut projeto, parede, TipoDePonto::LuzDeParede, 3500.0);
    projeto
        .transacao("demolir", |tx| tx.alterar(b, |p| p.fase = Fase::Demolir))
        .unwrap();
    let mut s = sessao_de(projeto, nivel, InstalacoesNaPlanta::Luz);
    comando(&mut s);
    clicar_no_meio(&mut s, a);
    clicar_no_meio(&mut s, b);
    assert_eq!(eletrodutos(&s), 0);
    assert!(
        mensagens(&s).contains("Este ponto é a demolir."),
        "{}",
        mensagens(&s)
    );
}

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

fn posicao(projeto: &Projeto, id: Id<Ponto>) -> Ponto2D {
    let p = posicao_do_ponto_em_planta(projeto, projeto.pontos().obter(id).unwrap()).unwrap();
    Ponto2D::novo(p.x, p.y)
}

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

fn clicar(s: &mut Sessao, p: Ponto2D, mods: Modificadores) {
    s.planta_com(|pl, m| {
        pl.clicar_em(m, p, mods);
    });
}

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

#[test]
fn meio_da_tomada_em_forca_escolhe_o_ponto() {
    let (mut s, a, b, _) = par(
        TipoDePonto::TomadaBaixa,
        500.0,
        TipoDePonto::TomadaMedia,
        3500.0,
        InstalacoesNaPlanta::Forca,
    );
    comando(&mut s);
    let ca = centro_do_simbolo(&mut s, a);
    clicar(&mut s, ca, sem_modificadores());
    let cb = centro_do_simbolo(&mut s, b);
    clicar(&mut s, cb, sem_modificadores());
    assert_eq!(eletrodutos(&s), 1, "{}", mensagens(&s));
}

#[test]
fn meio_do_quadro_com_luz_cria() {
    let (mut s, a, b, _) = par(
        TipoDePonto::Quadro,
        500.0,
        TipoDePonto::LuzDeParede,
        3500.0,
        InstalacoesNaPlanta::Luz,
    );
    comando(&mut s);
    let ca = centro_do_simbolo(&mut s, a);
    clicar(&mut s, ca, sem_modificadores());
    let cb = centro_do_simbolo(&mut s, b);
    clicar(&mut s, cb, sem_modificadores());
    assert_eq!(eletrodutos(&s), 1, "{}", mensagens(&s));
}

#[test]
fn meio_da_luz_de_teto_escolhe_o_ponto() {
    let (mut s, a, b, _) = par(
        TipoDePonto::Interruptor,
        500.0,
        TipoDePonto::LuzDeTeto,
        3500.0,
        InstalacoesNaPlanta::Luz,
    );
    comando(&mut s);
    let ca = centro_do_simbolo(&mut s, a);
    clicar(&mut s, ca, sem_modificadores());
    let cb = centro_do_simbolo(&mut s, b);
    clicar(&mut s, cb, sem_modificadores());
    assert_eq!(eletrodutos(&s), 1, "{}", mensagens(&s));
}

#[test]
fn tomada_e_dados_em_forca_nao_se_ligam_e_o_comando_segue() {
    let (mut s, a, b, _) = par(
        TipoDePonto::TomadaBaixa,
        500.0,
        TipoDePonto::Dados,
        3500.0,
        InstalacoesNaPlanta::Forca,
    );
    comando(&mut s);
    let ca = centro_do_simbolo(&mut s, a);
    clicar(&mut s, ca, sem_modificadores());
    let cb = centro_do_simbolo(&mut s, b);
    clicar(&mut s, cb, sem_modificadores());
    assert_eq!(eletrodutos(&s), 0);
    assert!(
        mensagens(&s).contains("Tomada baixa e Dados não se ligam por eletroduto."),
        "{}",
        mensagens(&s)
    );
    assert_eq!(
        s.planta().ligar_em_curso().map(|l| l.primeiro),
        Some(Some(a))
    );
}

#[test]
fn enter_encerra_e_outro_enter_repete_o_ligar() {
    let (mut s, a, b, _) = par(
        TipoDePonto::Interruptor,
        500.0,
        TipoDePonto::LuzDeParede,
        3500.0,
        InstalacoesNaPlanta::Luz,
    );
    comando(&mut s);
    let pa = no_anel_do(&mut s, a);
    clicar(&mut s, pa, sem_modificadores());
    let pb = no_anel_do(&mut s, b);
    clicar(&mut s, pb, sem_modificadores());
    linha(&mut s, "");
    assert!(s.planta().comando_ativo().is_none());
    linha(&mut s, "");
    assert_eq!(s.planta().comando_ativo(), Some(Verbo::Ligar));
}

#[test]
fn primeiro_ponto_apagado_por_fora_solta_o_comando() {
    let (mut s, a, b, _) = par(
        TipoDePonto::Interruptor,
        500.0,
        TipoDePonto::LuzDeParede,
        3500.0,
        InstalacoesNaPlanta::Luz,
    );
    comando(&mut s);
    let ca = centro_do_simbolo(&mut s, a);
    clicar(&mut s, ca, sem_modificadores());
    s.aplicar_no_projeto(|p| p.transacao("apagar", |tx| tx.remover_ponto_em_cascata(a)))
        .unwrap();
    let cb = centro_do_simbolo(&mut s, b);
    clicar(&mut s, cb, sem_modificadores());
    assert_eq!(eletrodutos(&s), 0);
    assert!(
        mensagens(&s).contains("Esse ponto não existe mais."),
        "{}",
        mensagens(&s)
    );
    assert_eq!(s.planta().ligar_em_curso().map(|l| l.primeiro), Some(None));
}

#[test]
fn nivel_trocado_no_meio_solta_o_primeiro() {
    let mut projeto = Projeto::novo("Ligar");
    let (nivel, parede, _) = parede_de_teste(&mut projeto);
    let outro = projeto
        .transacao("outro nivel", |tx| {
            Ok::<_, Erro>(tx.inserir(Nivel {
                nome: "Segundo".to_owned(),
                elevacao: 3000.0,
                pe_direito: 2700.0,
                ordem: 1,
                etiquetas: vec![],
            }))
        })
        .unwrap()
        .0;
    let a = na_parede(&mut projeto, parede, TipoDePonto::Interruptor, 500.0);
    let _b = na_parede(&mut projeto, parede, TipoDePonto::LuzDeParede, 3500.0);
    let mut s = sessao_de(projeto, nivel, InstalacoesNaPlanta::Luz);
    comando(&mut s);
    let pa = no_anel_do(&mut s, a);
    clicar(&mut s, pa, sem_modificadores());
    s.planta_com(|p, _| p.mostrar(QueMostrar::Planta(Escopo::Nivel(Some(outro)))));
    assert_eq!(s.planta().ligar_em_curso().map(|l| l.primeiro), Some(None));
    assert!(
        mensagens(&s).contains("Clique no primeiro ponto de novo: a vista mudou."),
        "{}",
        mensagens(&s)
    );
    clicar(&mut s, Ponto2D::novo(1000.0, 1000.0), sem_modificadores());
    assert_eq!(eletrodutos(&s), 0);
}

#[test]
fn recusas_do_comeco_desenho_elevacao_prancha_e_somente_leitura() {
    // Desenho livre: sem planta na tela.
    let (mut s, _, _, _) = par(
        TipoDePonto::Interruptor,
        500.0,
        TipoDePonto::LuzDeParede,
        3500.0,
        InstalacoesNaPlanta::Luz,
    );
    s.planta_com(|p, _| p.mostrar(QueMostrar::Desenho));
    comando(&mut s);
    assert!(s.planta().comando_ativo().is_none());
    assert!(
        mensagens(&s).contains("Escolha a Planta no seletor para ligar pontos."),
        "{}",
        mensagens(&s)
    );

    // Elevação: vista só de leitura.
    let (mut s, _, _, _) = par(
        TipoDePonto::Interruptor,
        500.0,
        TipoDePonto::LuzDeParede,
        3500.0,
        InstalacoesNaPlanta::Luz,
    );
    s.planta_com(|p, m| {
        p.escolher_vista(m, OpcaoDeVista::Elevacao(Cardinal::Sul), None)
            .unwrap();
    });
    comando(&mut s);
    assert!(s.planta().comando_ativo().is_none());
    assert!(
        mensagens(&s).contains("somente leitura"),
        "{}",
        mensagens(&s)
    );

    // Edição de vista e de prancha: LIGAR só vale na aba Planta.
    for alvo in [
        AlvoDaEdicao::Vista {
            vista: Id::novo(),
            denominador: 50,
        },
        AlvoDaEdicao::Papel {
            desenho: Id::novo(),
            folha: 0,
        },
    ] {
        let (mut s, _, _, _) = par(
            TipoDePonto::Interruptor,
            500.0,
            TipoDePonto::LuzDeParede,
            3500.0,
            InstalacoesNaPlanta::Luz,
        );
        s.planta_com(|p, _| p.definir_alvo(alvo));
        comando(&mut s);
        assert!(s.planta().comando_ativo().is_none());
        assert!(
            mensagens(&s).contains("só valem na aba Planta"),
            "{}",
            mensagens(&s)
        );
    }

    // Somente leitura: nada grava.
    let (mut s, a, b, _) = par(
        TipoDePonto::Interruptor,
        500.0,
        TipoDePonto::LuzDeParede,
        3500.0,
        InstalacoesNaPlanta::Luz,
    );
    s.definir_somente_leitura(true);
    comando(&mut s);
    let ca = centro_do_simbolo(&mut s, a);
    clicar(&mut s, ca, sem_modificadores());
    let cb = centro_do_simbolo(&mut s, b);
    clicar(&mut s, cb, sem_modificadores());
    assert_eq!(eletrodutos(&s), 0);
}

#[test]
fn com_salto_ligado_o_clique_fora_da_grade_vale() {
    let (mut s, a, b, _) = par(
        TipoDePonto::Interruptor,
        500.0,
        TipoDePonto::LuzDeParede,
        3500.0,
        InstalacoesNaPlanta::Luz,
    );
    s.planta_com(|p, _| {
        p.modos_mut().entrada.modos.alternar_salto();
        p.modos_mut().entrada.modos.passo = 1000.0;
    });
    comando(&mut s);
    let ca = centro_do_simbolo(&mut s, a);
    clicar(&mut s, ca, sem_modificadores());
    let cb = centro_do_simbolo(&mut s, b);
    clicar(&mut s, cb, sem_modificadores());
    assert_eq!(eletrodutos(&s), 1, "{}", mensagens(&s));
}

/// Clica no meio do símbolo de `id`: o primeiro ponto do comando.
fn primeiro_escolhido(s: &mut Sessao, id: Id<Ponto>) {
    let c = centro_do_simbolo(s, id);
    clicar(s, c, sem_modificadores());
}

#[test]
fn ctrl_z_com_primeiro_escolhido_solta_e_pede_de_novo() {
    let mut projeto = Projeto::novo("Ligar");
    let (nivel, parede, _) = parede_de_teste(&mut projeto);
    let s1 = na_parede(&mut projeto, parede, TipoDePonto::Interruptor, 500.0);
    let l1 = na_parede(&mut projeto, parede, TipoDePonto::LuzDeParede, 1500.0);
    let s2 = na_parede(&mut projeto, parede, TipoDePonto::Interruptor, 2500.0);
    let mut s = sessao_de(projeto, nivel, InstalacoesNaPlanta::Luz);
    comando(&mut s);
    primeiro_escolhido(&mut s, s1);
    primeiro_escolhido(&mut s, l1);
    assert_eq!(eletrodutos(&s), 1, "{}", mensagens(&s));
    primeiro_escolhido(&mut s, s2);
    pedir_ctrl_z(&mut s);
    assert_eq!(
        eletrodutos(&s),
        1,
        "o Ctrl+Z com o primeiro escolhido não desfaz o par feito"
    );
    assert_eq!(s.planta().ligar_em_curso().map(|l| l.primeiro), Some(None));
    assert!(
        mensagens(&s).contains("Primeiro ponto solto."),
        "{}",
        mensagens(&s)
    );
    assert!(
        mensagens(&s).contains("Clique no primeiro ponto"),
        "{}",
        mensagens(&s)
    );
}

#[test]
fn luz_ou_quadro_escolhido_solta_na_hora_ao_virar_forca() {
    for tipo in [TipoDePonto::Interruptor, TipoDePonto::Quadro] {
        let (mut s, a, _, _) = par(
            tipo,
            500.0,
            TipoDePonto::LuzDeParede,
            3500.0,
            InstalacoesNaPlanta::Luz,
        );
        comando(&mut s);
        primeiro_escolhido(&mut s, a);
        s.planta_com(|p, m| {
            p.mostrar_instalacoes(m, InstalacoesNaPlanta::Forca);
            p.sincronizar(m);
        });
        assert_eq!(
            s.planta().ligar_em_curso().map(|l| l.primeiro),
            Some(None),
            "{tipo:?}"
        );
        assert!(
            mensagens(&s).contains("Clique no primeiro ponto de novo: a vista mudou."),
            "{}",
            mensagens(&s)
        );
    }
}

#[test]
fn apagado_por_fora_solta_na_sincronizacao() {
    let (mut s, a, _, _) = par(
        TipoDePonto::Interruptor,
        500.0,
        TipoDePonto::LuzDeParede,
        3500.0,
        InstalacoesNaPlanta::Luz,
    );
    comando(&mut s);
    primeiro_escolhido(&mut s, a);
    s.aplicar_no_projeto(|p| p.transacao("apagar", |tx| tx.remover_ponto_em_cascata(a)))
        .unwrap();
    s.planta_com(|p, m| p.sincronizar(m));
    assert_eq!(s.planta().ligar_em_curso().map(|l| l.primeiro), Some(None));
    assert!(
        mensagens(&s).contains("Esse ponto não existe mais."),
        "{}",
        mensagens(&s)
    );
}

#[test]
fn ponto_movido_leva_a_previa_sem_mensagem() {
    let mut projeto = Projeto::novo("Ligar");
    let (nivel, parede, _) = parede_de_teste(&mut projeto);
    let a = na_parede(&mut projeto, parede, TipoDePonto::Interruptor, 500.0);
    let _b = na_parede(&mut projeto, parede, TipoDePonto::LuzDeParede, 3500.0);
    let mut s = sessao_de(projeto, nivel, InstalacoesNaPlanta::Luz);
    comando(&mut s);
    primeiro_escolhido(&mut s, a);
    let antes = s.planta().ligar_em_curso().and_then(|l| l.posicao);
    s.aplicar_no_projeto(|p| {
        p.transacao("mover", |tx| {
            tx.alterar(a, |pt| {
                pt.apoio = ApoioDoPonto::Parede {
                    parede,
                    posicao: 900.0,
                    lado_referencia: false,
                }
            })
        })
    })
    .unwrap();
    s.planta_com(|p, m| p.sincronizar(m));
    let depois = s.planta().ligar_em_curso().and_then(|l| l.posicao);
    assert_ne!(antes, depois);
    assert_eq!(depois, Some(posicao(s.projeto(), a)));
    assert_eq!(
        s.planta().ligar_em_curso().map(|l| l.primeiro),
        Some(Some(a))
    );
    assert!(!mensagens(&s).contains("Esse ponto"), "{}", mensagens(&s));
}

#[test]
fn esc_com_primeiro_escolhido_nao_grava() {
    let (mut s, a, _, _) = par(
        TipoDePonto::Interruptor,
        500.0,
        TipoDePonto::LuzDeParede,
        3500.0,
        InstalacoesNaPlanta::Luz,
    );
    comando(&mut s);
    primeiro_escolhido(&mut s, a);
    s.planta_com(|p, m| {
        p.tecla(m, TeclaDeComando::Esc);
    });
    assert!(s.planta().comando_ativo().is_none());
    assert_eq!(eletrodutos(&s), 0);
}

#[test]
fn dados_e_tv_liga_dois_pontos() {
    let (mut s, a, b, _) = par(
        TipoDePonto::Dados,
        500.0,
        TipoDePonto::Dados,
        3500.0,
        InstalacoesNaPlanta::DadosETv,
    );
    comando(&mut s);
    primeiro_escolhido(&mut s, a);
    primeiro_escolhido(&mut s, b);
    assert_eq!(eletrodutos(&s), 1, "{}", mensagens(&s));
}

#[test]
fn desfazer_ligacao_que_reaproveitou_recusado_volta_a_recusado() {
    let (mut s, a, b, id) = par_com_eletroduto(EstadoDoEletroduto::Recusado);
    let flecha_antes = s.projeto().eletrodutos().obter(id).unwrap().flecha;
    comando(&mut s);
    primeiro_escolhido(&mut s, a);
    primeiro_escolhido(&mut s, b);
    assert_eq!(estado(&s, id), Some(EstadoDoEletroduto::Manual));
    pedir_ctrl_z(&mut s);
    assert_eq!(estado(&s, id), Some(EstadoDoEletroduto::Recusado));
    assert_eq!(
        s.projeto().eletrodutos().obter(id).unwrap().flecha,
        flecha_antes
    );
}

/// Uma parede com um par Interruptor/Luz e um eletroduto `estado` entre eles, no nível dela.
fn cena_com_recusado(estado: EstadoDoEletroduto) -> (Sessao, Id<Nivel>) {
    let mut projeto = Projeto::novo("Ligar");
    let (nivel, parede, _) = parede_de_teste(&mut projeto);
    let a = na_parede(&mut projeto, parede, TipoDePonto::Interruptor, 500.0);
    let b = na_parede(&mut projeto, parede, TipoDePonto::LuzDeParede, 3500.0);
    ligar_existente(&mut projeto, a, b, estado);
    (sessao_de(projeto, nivel, InstalacoesNaPlanta::Luz), nivel)
}

#[test]
fn ha_eletrodutos_apagados_nenhum_recusado_do_nivel_outra_familia_outro_nivel_e_esquecer() {
    let (s, nivel) = cena_com_recusado(EstadoDoEletroduto::Manual);
    assert!(!s.ha_eletrodutos_apagados(Some(nivel), FamiliaDoPonto::Luz));
    let (mut s, nivel) = cena_com_recusado(EstadoDoEletroduto::Recusado);
    assert!(s.ha_eletrodutos_apagados(Some(nivel), FamiliaDoPonto::Luz));
    assert!(!s.ha_eletrodutos_apagados(Some(nivel), FamiliaDoPonto::Forca));
    assert!(!s.ha_eletrodutos_apagados(Some(Id::novo()), FamiliaDoPonto::Luz));
    s.esquecer_eletrodutos_apagados(Some(nivel), FamiliaDoPonto::Luz)
        .unwrap();
    assert!(!s.ha_eletrodutos_apagados(Some(nivel), FamiliaDoPonto::Luz));
}

#[test]
fn luz_para_forca_solta_sem_outro_clique_nem_sincronizar() {
    let (mut s, a, _, _) = par(
        TipoDePonto::Interruptor,
        500.0,
        TipoDePonto::LuzDeParede,
        3500.0,
        InstalacoesNaPlanta::Luz,
    );
    comando(&mut s);
    primeiro_escolhido(&mut s, a);
    s.planta_com(|p, m| p.mostrar_instalacoes(m, InstalacoesNaPlanta::Forca));
    assert_eq!(s.planta().ligar_em_curso().map(|l| l.primeiro), Some(None));
    assert!(mensagens(&s).contains("Clique no primeiro ponto de novo: a vista mudou."));
}

#[test]
fn ctrl_y_dentro_do_ligar_nao_refaz() {
    let (mut s, a, b, _) = par(
        TipoDePonto::Interruptor,
        500.0,
        TipoDePonto::LuzDeParede,
        3500.0,
        InstalacoesNaPlanta::Luz,
    );
    comando(&mut s);
    primeiro_escolhido(&mut s, a);
    primeiro_escolhido(&mut s, b);
    assert_eq!(eletrodutos(&s), 1);
    pedir_ctrl_z(&mut s);
    assert_eq!(eletrodutos(&s), 0);
    s.planta_com(|p, m| {
        p.tecla(m, TeclaDeComando::CtrlY);
    });
    assert_eq!(eletrodutos(&s), 0, "Ctrl+Y dentro do Ligar não refaz");
}

#[test]
fn ctrl_z_sem_passo_do_comando_nao_desfaz_o_comando_anterior() {
    let (mut s, a, b, _) = par(
        TipoDePonto::Interruptor,
        500.0,
        TipoDePonto::LuzDeParede,
        3500.0,
        InstalacoesNaPlanta::Luz,
    );
    comando(&mut s);
    primeiro_escolhido(&mut s, a);
    primeiro_escolhido(&mut s, b);
    linha(&mut s, "");
    assert!(s.planta().comando_ativo().is_none());
    comando(&mut s);
    pedir_ctrl_z(&mut s);
    assert_eq!(
        eletrodutos(&s),
        1,
        "o Ctrl+Z de outro comando não desfaz o passo anterior"
    );
}

#[test]
fn tres_pares_seguidos_criam_tres_eletrodutos() {
    let mut projeto = Projeto::novo("Ligar");
    let (nivel, parede, _) = parede_de_teste(&mut projeto);
    let mut ids = Vec::new();
    for (i, x) in [300.0, 900.0, 1500.0, 2100.0, 2700.0, 3300.0]
        .into_iter()
        .enumerate()
    {
        let tipo = if i % 2 == 0 {
            TipoDePonto::Interruptor
        } else {
            TipoDePonto::LuzDeParede
        };
        ids.push(na_parede(&mut projeto, parede, tipo, x));
    }
    let mut s = sessao_de(projeto, nivel, InstalacoesNaPlanta::Luz);
    comando(&mut s);
    for id in ids {
        primeiro_escolhido(&mut s, id);
    }
    assert_eq!(eletrodutos(&s), 3, "{}", mensagens(&s));
}

#[test]
fn somente_leitura_recusa_com_a_mensagem_e_nada_grava() {
    let (mut s, a, b, _) = par(
        TipoDePonto::Interruptor,
        500.0,
        TipoDePonto::LuzDeParede,
        3500.0,
        InstalacoesNaPlanta::Luz,
    );
    s.definir_somente_leitura(true);
    comando(&mut s);
    primeiro_escolhido(&mut s, a);
    primeiro_escolhido(&mut s, b);
    assert_eq!(eletrodutos(&s), 0);
    assert!(
        mensagens(&s).contains("somente para leitura"),
        "{}",
        mensagens(&s)
    );
}

#[test]
fn soltar_o_primeiro_tira_a_posicao_da_previa() {
    let (mut s, a, _, _) = par(
        TipoDePonto::Interruptor,
        500.0,
        TipoDePonto::LuzDeParede,
        3500.0,
        InstalacoesNaPlanta::Luz,
    );
    comando(&mut s);
    primeiro_escolhido(&mut s, a);
    assert!(
        s.planta()
            .ligar_em_curso()
            .and_then(|l| l.posicao)
            .is_some()
    );
    pedir_ctrl_z(&mut s);
    assert!(
        s.planta()
            .ligar_em_curso()
            .and_then(|l| l.posicao)
            .is_none()
    );
}

#[test]
fn mostrar_posicao_dentro_nao_mexe_e_fora_centraliza_com_o_mesmo_zoom() {
    let (mut s, _, _, _) = par(
        TipoDePonto::Interruptor,
        500.0,
        TipoDePonto::LuzDeParede,
        3500.0,
        InstalacoesNaPlanta::Luz,
    );
    s.planta_com(|p, _| {
        p.visao_mut().definir_centro(Ponto2D::novo(2000.0, 0.0));
        let zoom = p.visao().escala();
        p.mostrar_posicao(Ponto2D::novo(2010.0, 0.0));
        assert_eq!(p.visao().centro, Ponto2D::novo(2000.0, 0.0));
        p.mostrar_posicao(Ponto2D::novo(1.0e7, 1.0e7));
        assert_eq!(p.visao().centro, Ponto2D::novo(1.0e7, 1.0e7));
        assert_eq!(p.visao().escala(), zoom);
    });
}

#[test]
fn mostrar_item_leva_o_ponto_para_o_centro_e_ignora_o_sem_posicao() {
    let (mut s, a, _, _) = par(
        TipoDePonto::Interruptor,
        500.0,
        TipoDePonto::LuzDeParede,
        3500.0,
        InstalacoesNaPlanta::Luz,
    );
    let esperado = posicao(s.projeto(), a);
    s.planta_com(|p, m| {
        p.visao_mut().definir_centro(Ponto2D::novo(1.0e7, 1.0e7));
        p.mostrar_item(&*m.projeto, Item::Ponto(a));
        assert_eq!(p.visao().centro, esperado);
    });
}

#[test]
fn mostrar_item_eletroduto_leva_o_meio_do_arco_ao_centro() {
    let mut projeto = Projeto::novo("Ligar");
    let (nivel, parede, _) = parede_de_teste(&mut projeto);
    let a = na_parede(&mut projeto, parede, TipoDePonto::Interruptor, 500.0);
    let b = na_parede(&mut projeto, parede, TipoDePonto::LuzDeParede, 3500.0);
    let id = ligar_existente(&mut projeto, a, b, EstadoDoEletroduto::Manual);
    let mut s = sessao_de(projeto, nivel, InstalacoesNaPlanta::Luz);
    let (pa, pb) = (posicao(s.projeto(), a), posicao(s.projeto(), b));
    let (dx, dy) = (pb.x - pa.x, pb.y - pa.y);
    let d = dx.hypot(dy);
    let n = (-dy / d, dx / d);
    let m = ((pa.x + pb.x) / 2.0, (pa.y + pb.y) / 2.0);
    // A flecha de `ligar_existente` é -300 mm: o meio do arco fica -300 mm na normal.
    let esperado = (m.0 - 300.0 * n.0, m.1 - 300.0 * n.1);
    s.planta_com(|p, mundo| {
        p.visao_mut().definir_centro(Ponto2D::novo(1.0e7, 1.0e7));
        p.mostrar_item(&*mundo.projeto, Item::Eletroduto(id));
    });
    let c = s.planta().visao().centro;
    assert!(
        (c.x - esperado.0).abs() < 1e-6 && (c.y - esperado.1).abs() < 1e-6,
        "{c:?} != {esperado:?}"
    );
}

#[test]
fn mostrar_item_eletroduto_sem_arco_usa_a_ponta_a() {
    let mut projeto = Projeto::novo("Ligar");
    let (nivel, parede, _) = parede_de_teste(&mut projeto);
    let a = na_parede(&mut projeto, parede, TipoDePonto::Interruptor, 500.0);
    let b = na_parede(&mut projeto, parede, TipoDePonto::LuzDeParede, 500.5);
    let id = ligar_existente(&mut projeto, a, b, EstadoDoEletroduto::Manual);
    let mut s = sessao_de(projeto, nivel, InstalacoesNaPlanta::Luz);
    let pa = posicao(s.projeto(), a);
    s.planta_com(|p, mundo| {
        p.visao_mut().definir_centro(Ponto2D::novo(1.0e7, 1.0e7));
        p.mostrar_item(&*mundo.projeto, Item::Eletroduto(id));
    });
    assert_eq!(s.planta().visao().centro, pa);
}

#[test]
fn mostrar_item_sem_posicao_nao_mexe_na_vista() {
    let mut projeto = Projeto::novo("Ligar");
    let (nivel, parede, _) = parede_de_teste(&mut projeto);
    let mut s = sessao_de(projeto, nivel, InstalacoesNaPlanta::Luz);
    s.planta_com(|p, mundo| {
        p.visao_mut().definir_centro(Ponto2D::novo(1.0e7, 1.0e7));
        p.mostrar_item(&*mundo.projeto, Item::Parede(parede));
        assert_eq!(p.visao().centro, Ponto2D::novo(1.0e7, 1.0e7));
    });
}

#[test]
fn mostrar_posicao_margem_de_baixo_de_96_px() {
    let (mut s, _, _, _) = par(
        TipoDePonto::Interruptor,
        500.0,
        TipoDePonto::LuzDeParede,
        3500.0,
        InstalacoesNaPlanta::Luz,
    );
    s.planta_com(|p, _| {
        p.visao_mut().definir_tamanho(800.0, 600.0);
        p.visao_mut().definir_centro(Ponto2D::novo(2000.0, 0.0));
        let a_60 = p.visao().para_desenho((400.0, 540.0));
        let a_120 = p.visao().para_desenho((400.0, 480.0));
        p.mostrar_posicao(a_120);
        assert_eq!(
            p.visao().centro,
            Ponto2D::novo(2000.0, 0.0),
            "120 px do rodapé não mexe"
        );
        p.mostrar_posicao(a_60);
        assert_eq!(p.visao().centro, a_60, "60 px do rodapé vai ao centro");
    });
}

#[test]
fn ligar_nao_muda_a_selecao_do_modelo() {
    let (mut s, a, b, _) = par(
        TipoDePonto::Interruptor,
        500.0,
        TipoDePonto::LuzDeParede,
        3500.0,
        InstalacoesNaPlanta::Luz,
    );
    let pa = no_anel_do(&mut s, a);
    clicar(&mut s, pa, sem_modificadores());
    let antes: Vec<Item> = s.selecao().itens().collect();
    assert!(
        !antes.is_empty(),
        "a seleção de partida não pode estar vazia"
    );
    comando(&mut s);
    primeiro_escolhido(&mut s, a);
    primeiro_escolhido(&mut s, b);
    assert_eq!(eletrodutos(&s), 1, "{}", mensagens(&s));
    let depois: Vec<Item> = s.selecao().itens().collect();
    assert_eq!(depois, antes);
}
