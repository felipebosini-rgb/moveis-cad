//! A edição do móvel pela sessão: a elevação frontal 2D com seleção ligada ao 3D (só seleção e
//! realce; nada aqui muda o projeto).

use catalogo::CatalogoDaEmpresa;
use editor::selecao::{Contexto, Item};
use editor::{Modificadores, PedidoDeInsercao, PontoDePartida, Sessao};
use modelo::{Id, ItemFerragem, Material, Medida, Movel, RegraFuracao, TipoMaterial};

fn chapa(codigo: &str, nome: &str, espessura_mm: i32, veio: bool) -> Material {
    Material {
        nome: nome.into(),
        codigo: codigo.into(),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Chapa {
            espessura: Medida::de_decimos(espessura_mm * 10),
            comprimento: Medida::de_decimos(27500),
            largura: Medida::de_decimos(18500),
            tem_veio: veio,
            refilo: Medida::ZERO,
        },
        cor: Some([200, 200, 200]),
        textura: None,
        aparencia: None,
    }
}

fn fita(codigo: &str) -> Material {
    Material {
        nome: "Fita branca".into(),
        codigo: codigo.into(),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Fita {
            largura: Medida::de_decimos(220),
            espessura: Medida::de_um(450),
            combina_com: None,
        },
        cor: None,
        textura: None,
        aparencia: None,
    }
}

fn item(codigo: &str, regra: RegraFuracao) -> ItemFerragem {
    ItemFerragem {
        nome: codigo.into(),
        codigo: codigo.into(),
        revisao: 1,
        tipo: "ferragem".into(),
        unidade: "un".into(),
        pecas_por_unidade: 1,
        codigos_externos: Default::default(),
        regra,
        conferido_em: None,
    }
}

fn catalogo() -> CatalogoDaEmpresa {
    CatalogoDaEmpresa {
        materiais: vec![
            chapa("MDF-B18", "MDF Branco 18", 18, false),
            chapa("MDF-B06", "MDF Branco 6", 6, false),
            chapa("MDF-M18", "MDF Madeirado 18", 18, true),
            fita("FITA-B"),
        ],
        itens: vec![
            item("MINIFIX", RegraFuracao::minifix()),
            item("CAVILHA", RegraFuracao::cavilha()),
            item("SUPORTE", RegraFuracao::suporte_prateleira()),
            item("DOB-35", RegraFuracao::dobradica_caneco()),
            item("PUX-128", RegraFuracao::puxador()),
            item("COR-45", RegraFuracao::corredica_telescopica()),
        ],
        ..CatalogoDaEmpresa::default()
    }
}

fn pedido(partida: PontoDePartida) -> PedidoDeInsercao {
    PedidoDeInsercao {
        partida,
        nome: None,
        ambiente: None,
        material_caixa: "MDF-B18".into(),
        material_fundo: "MDF-B06".into(),
        material_frente: "MDF-M18".into(),
        fita_caixa: Some("FITA-B".into()),
        fita_frente: Some("FITA-B".into()),
        minifix: Some("MINIFIX".into()),
        cavilha: Some("CAVILHA".into()),
        parafuso: None,
        suporte_prateleira: Some("SUPORTE".into()),
        dobradica: Some("DOB-35".into()),
        puxador: Some("PUX-128".into()),
    }
}

/// Uma sessão vazia com um balcão inserido.
fn com_balcao() -> (Sessao, Id<Movel>, CatalogoDaEmpresa) {
    let mut s = Sessao::nova();
    let c = catalogo();
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    (s, m, c)
}

const CTRL: Modificadores = Modificadores {
    shift: false,
    ctrl: true,
    alt: false,
};

fn centro(p: &cad2d::vistas::PecaNaFrontal) -> (f64, f64) {
    ((p.min.0 + p.max.0) / 2.0, (p.min.1 + p.max.1) / 2.0)
}

fn chapas_selecionadas(s: &Sessao) -> Vec<Id<modelo::Chapa>> {
    s.selecao()
        .itens()
        .filter_map(|i| match i {
            Item::Chapa(c) => Some(c),
            _ => None,
        })
        .collect()
}

#[test]
fn sem_movel_selecionado_nao_entra_na_edicao() {
    let mut s = Sessao::nova();
    assert!(!s.entrar_na_edicao_do_movel());
    assert!(s.edicao_do_movel().is_none());
    assert!(s.frontal_de_edicao().is_none());
    // Sem edição, clicar na elevação e sair não fazem nada nem quebram.
    s.clicar_na_elevacao((1.0, 1.0), 2.0, Modificadores::default());
    s.alternar_frentes_na_elevacao();
    s.sair_da_edicao_do_movel();
    assert!(s.selecao().e_vazia());
}

#[test]
fn so_um_movel_selecionado_entra_na_edicao_e_a_tabela_tem_as_chapas() {
    let (mut s, m, _) = com_balcao();
    assert!(s.selecao().contem(Item::Movel(m)));
    assert!(s.entrar_na_edicao_do_movel());
    assert_eq!(s.selecao().contexto(), Contexto::Movel(m));
    let e = s.edicao_do_movel().unwrap();
    assert_eq!(e.movel(), m);
    assert_eq!(e.trechos(s.projeto()), vec!["A".to_string()]);
    let f = s.frontal_de_edicao().unwrap();
    assert_eq!(f.pecas.len(), s.projeto().chapas_do_movel(m).count());
    assert!(f.pecas.iter().any(|p| p.frente));
    // Abrir de novo é idempotente.
    assert!(s.entrar_na_edicao_do_movel());
    assert_eq!(s.edicao_do_movel().unwrap().movel(), m);
}

#[test]
fn clicar_na_elevacao_seleciona_a_chapa_da_frente_e_o_3d_enxerga() {
    let (mut s, m, _) = com_balcao();
    assert!(s.entrar_na_edicao_do_movel());
    let f = s.frontal_de_edicao().unwrap();
    let primeira = &f.pecas[0];
    s.clicar_na_elevacao(centro(primeira), 1.0, Modificadores::default());
    assert_eq!(chapas_selecionadas(&s), vec![primeira.chapa]);
    assert_eq!(s.selecao().contexto(), Contexto::Movel(m));
    let e = s.edicao_do_movel().unwrap();
    assert_eq!(e.chapas_realcadas(s.selecao()), vec![primeira.chapa]);
    // Ctrl soma outra chapa (uma que não é a primeira no ponto escolhido).
    let outra = f
        .pecas
        .iter()
        .find(|p| p.chapa != primeira.chapa && cad2d_sob_unica(&f, p))
        .map(|p| (p.chapa, centro(p)))
        .expect("o balcão tem outra chapa que fica na frente no centro dela");
    s.clicar_na_elevacao(outra.1, 0.0, CTRL);
    let escolhidas = chapas_selecionadas(&s);
    assert!(escolhidas.contains(&primeira.chapa));
    assert!(escolhidas.contains(&outra.0));
    assert_eq!(escolhidas.len(), 2);
}

/// A chapa da frente no centro dela mesma (para o teste somar uma segunda).
fn cad2d_sob_unica(f: &cad2d::vistas::FrontalDeEdicao, p: &cad2d::vistas::PecaNaFrontal) -> bool {
    editor::edicao_movel::EdicaoDoMovel::pecas_sob(f, centro(p), 0.0).first() == Some(&p.chapa)
}

#[test]
fn escolher_no_3d_realca_na_elevacao() {
    let (mut s, m, _) = com_balcao();
    assert!(s.entrar_na_edicao_do_movel());
    let f = s.frontal_de_edicao().unwrap();
    let alvo = f.pecas.last().unwrap().chapa;
    s.selecionar_chapa(m, alvo);
    let e = s.edicao_do_movel().unwrap();
    assert_eq!(e.chapas_realcadas(s.selecao()), vec![alvo]);
    // Entrar na edição com uma chapa já escolhida (duplo clique no 3D) mantém a escolha.
    s.sair_da_edicao_do_movel();
    s.selecionar_chapa(m, alvo);
    assert!(s.entrar_na_edicao_do_movel());
    assert_eq!(chapas_selecionadas(&s), vec![alvo]);
}

#[test]
fn ocultar_frentes_muda_a_tabela_e_as_candidatas() {
    let (mut s, _, _) = com_balcao();
    assert!(s.entrar_na_edicao_do_movel());
    let f = s.frontal_de_edicao().unwrap();
    let frente = f.pecas.iter().find(|p| p.frente).unwrap().clone();
    let ponto = centro(&frente);
    s.clicar_na_elevacao(ponto, 0.0, Modificadores::default());
    assert_eq!(chapas_selecionadas(&s), vec![frente.chapa]);
    s.alternar_frentes_na_elevacao();
    assert!(s.edicao_do_movel().unwrap().ocultar_frentes());
    let sem = s.frontal_de_edicao().unwrap();
    assert!(sem.pecas.iter().all(|p| !p.frente));
    assert!(sem.pecas.len() < f.pecas.len());
    // Mesmo ponto: agora não pode escolher a frente (que sumiu).
    s.clicar_na_elevacao(ponto, 0.0, Modificadores::default());
    assert!(!chapas_selecionadas(&s).contains(&frente.chapa));
    s.alternar_frentes_na_elevacao();
    assert!(!s.edicao_do_movel().unwrap().ocultar_frentes());
}

#[test]
fn esc_em_dois_tempos_limpa_as_chapas_e_depois_sai() {
    let (mut s, m, _) = com_balcao();
    assert!(s.entrar_na_edicao_do_movel());
    let f = s.frontal_de_edicao().unwrap();
    s.clicar_na_elevacao(centro(&f.pecas[0]), 1.0, Modificadores::default());
    assert_eq!(chapas_selecionadas(&s).len(), 1);
    s.tecla_esc();
    assert!(s.selecao().e_vazia());
    assert!(s.edicao_do_movel().is_some());
    assert_eq!(s.selecao().contexto(), Contexto::Movel(m));
    s.tecla_esc();
    assert!(s.edicao_do_movel().is_none());
    assert_eq!(s.selecao().contexto(), Contexto::Raiz);
    assert!(s.selecao().contem(Item::Movel(m)));
    // E o Esc seguinte volta a ser o de sempre: limpa a seleção.
    s.tecla_esc();
    assert!(s.selecao().e_vazia());
}

#[test]
fn sair_da_edicao_volta_ao_movel_selecionado() {
    let (mut s, m, _) = com_balcao();
    assert!(s.entrar_na_edicao_do_movel());
    let f = s.frontal_de_edicao().unwrap();
    s.clicar_na_elevacao(centro(&f.pecas[0]), 1.0, Modificadores::default());
    s.sair_da_edicao_do_movel();
    assert!(s.edicao_do_movel().is_none());
    assert_eq!(s.selecao().contexto(), Contexto::Raiz);
    assert_eq!(
        s.selecao().itens().collect::<Vec<_>>(),
        vec![Item::Movel(m)]
    );
}

#[test]
fn desfazer_que_remove_o_movel_sai_da_edicao_sem_panico() {
    let (mut s, m, _) = com_balcao();
    assert!(s.entrar_na_edicao_do_movel());
    let f = s.frontal_de_edicao().unwrap();
    s.clicar_na_elevacao(centro(&f.pecas[0]), 1.0, Modificadores::default());
    assert!(s.desfazer().is_some());
    assert!(s.projeto().obter(m).is_none());
    assert!(s.edicao_do_movel().is_none());
    assert!(s.frontal_de_edicao().is_none());
    assert_eq!(s.selecao().contexto(), Contexto::Raiz);
    // Nada quebra depois.
    s.clicar_na_elevacao((1.0, 1.0), 1.0, Modificadores::default());
    s.alternar_frentes_na_elevacao();
    s.tecla_esc();
    // Refazer traz o móvel de volta, mas a edição não reabre sozinha.
    assert!(s.refazer().is_some());
    assert!(s.edicao_do_movel().is_none());
}

#[test]
fn sem_nada_selecionado_depois_do_esc_nao_entra() {
    let (mut s, m, _) = com_balcao();
    let chapa = s.projeto().chapas_do_movel(m).next().unwrap().0;
    // Uma chapa escolhida no 3D já está no contexto do móvel: a edição abre para ele.
    s.selecionar_chapa(m, chapa);
    assert!(s.entrar_na_edicao_do_movel());
    s.sair_da_edicao_do_movel();
    // Esc leva à seleção vazia: não há móvel para editar.
    s.tecla_esc();
    assert!(s.selecao().e_vazia());
    assert!(!s.entrar_na_edicao_do_movel());
    assert!(s.edicao_do_movel().is_none());
}
