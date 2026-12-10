//! O cabideiro na sessão (motor 10): pôr, tirar e mudar os campos no vão livre vazio da elevação,
//! um passo de desfazer por ação, as recusas, e o cabideiro dos closets em L.

use catalogo::CatalogoDaEmpresa;
use editor::edicao_movel::insercao::FerramentaDaElevacao;
use editor::{
    CampoDoCabideiro, Contexto, EdicaoDoMovel, ErroEdicao, Modificadores, PedidoDeInsercao,
    PontoDePartida, Sessao,
};
use modelo::{
    Chapa, Conteudo, Id, Item, ItemFerragem, Material, Medida, Movel, Receita, RegraFuracao,
    Sentido, TipoMaterial, Vao,
};
use vista3d::{CenaVista, ReferenciaObjeto};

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
        forma: Default::default(),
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

/// O catálogo de fábrica de teste; `com_cabideiro` põe o tubo e o suporte nele.
fn catalogo(com_cabideiro: bool) -> CatalogoDaEmpresa {
    let mut itens = vec![
        item("MINIFIX", RegraFuracao::minifix()),
        item("CAVILHA", RegraFuracao::cavilha()),
        item("SUPORTE", RegraFuracao::suporte_prateleira()),
        item("DOB-35", RegraFuracao::dobradica_caneco()),
        item("PUX-128", RegraFuracao::puxador()),
        item("COR-45", RegraFuracao::corredica_telescopica()),
        item("PIS-80", RegraFuracao::pistao()),
    ];
    if com_cabideiro {
        itens.push(item("TUBO", RegraFuracao::tubo_cabideiro()));
        itens.push(item("SUP-CAB", RegraFuracao::suporte_cabideiro()));
    }
    CatalogoDaEmpresa {
        materiais: vec![
            chapa("MDF-B18", "MDF Branco 18", 18, false),
            chapa("MDF-B06", "MDF Branco 6", 6, false),
            chapa("MDF-M18", "MDF Madeirado 18", 18, true),
            fita("FITA-B"),
        ],
        itens,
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
        pistao: Some("PIS-80".into()),
        corredica: Some("COR-45".into()),
        trilho: None,
        roldanas: None,
        ligacao: None,
        ferragem_de_canto: None,
        larguras: [None; 3],
    }
}

fn mm(v: f64) -> Medida {
    Medida::de_mm(v).unwrap()
}

fn receita(s: &Sessao, m: Id<Movel>) -> Receita {
    s.projeto().obter(m).unwrap().receita.clone().unwrap()
}

/// Os itens de cabideiro da receita, em qualquer vão.
fn cabideiros(r: &Receita) -> Vec<Item> {
    fn de_vao(v: &Vao, saida: &mut Vec<Item>) {
        match &v.conteudo {
            Conteudo::Livre(itens) => saida.extend(
                itens
                    .iter()
                    .filter(|i| matches!(i, Item::Cabideiro { .. }))
                    .cloned(),
            ),
            Conteudo::Dividido { partes, .. } => partes.iter().for_each(|p| de_vao(&p.vao, saida)),
        }
    }
    let mut saida = Vec::new();
    for t in &r.trechos {
        de_vao(&t.interior, &mut saida);
    }
    saida
}

/// Um móvel de torre com o vão 0 vazio, aberto na edição, e o projeto com o tubo e o suporte.
fn torre_vazia() -> (Sessao, Id<Movel>) {
    let mut s = Sessao::nova();
    let cat = catalogo(true);
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Torre), &cat)
        .unwrap();
    // O tubo e o suporte vêm do catálogo para o projeto (como a pessoa os traria no painel).
    s.trazer_item_do_catalogo(&cat, "TUBO").unwrap();
    s.trazer_item_do_catalogo(&cat, "SUP-CAB").unwrap();
    // A torre de fábrica vem com prateleiras reguláveis: tira-as.
    let itens: Vec<u32> = match &receita(&s, m).trechos[0].interior.conteudo {
        Conteudo::Livre(itens) => itens.iter().map(|i| i.no()).collect(),
        Conteudo::Dividido { .. } => panic!("a torre não divide"),
    };
    for no in itens {
        s.editar_movel(m, EdicaoDoMovel::RemoverItem { no })
            .unwrap();
    }
    assert!(s.entrar_na_edicao_do_movel());
    (s, m)
}

fn passos(s: &Sessao) -> usize {
    s.historico().passos_desfazer()
}

#[test]
fn por_e_tirar_o_cabideiro_com_o_tubo_e_o_suporte_do_projeto() {
    let (mut s, m) = torre_vazia();
    assert!(s.pode_por_cabideiro(0));
    let n = passos(&s);
    let r = s.alternar_cabideiro(0).unwrap();
    assert!(r.pendencias().is_empty(), "{:?}", r.pendencias());
    assert_eq!(passos(&s), n + 1);
    let itens = cabideiros(&receita(&s, m));
    assert_eq!(itens.len(), 1);
    let Item::Cabideiro {
        tubo,
        suporte,
        distancia_topo,
        ..
    } = &itens[0]
    else {
        unreachable!()
    };
    assert_eq!(*distancia_topo, None);
    assert!(suporte.is_some());
    let painel = s.painel_do_cabideiro(0).expect("o painel do vão");
    assert_eq!(painel.tubo, *tubo);
    assert_eq!(painel.suporte, *suporte);
    assert_eq!(painel.tubos.len(), 1);
    assert_eq!(painel.suportes.len(), 1);

    // Não se põe outro no vão que já tem um; alternar tira.
    assert!(!s.pode_por_cabideiro(0));
    s.alternar_cabideiro(0).unwrap();
    assert!(cabideiros(&receita(&s, m)).is_empty());
    assert!(s.painel_do_cabideiro(0).is_none());

    // Desfazer volta cada passo.
    s.desfazer().unwrap();
    assert_eq!(cabideiros(&receita(&s, m)).len(), 1);
    s.desfazer().unwrap();
    assert!(cabideiros(&receita(&s, m)).is_empty());
    s.refazer().unwrap();
    assert_eq!(cabideiros(&receita(&s, m)).len(), 1);
    s.projeto().validar().unwrap();
}

#[test]
fn vao_com_prateleira_recusa_e_nao_muda_nada() {
    let mut s = Sessao::nova();
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Torre), &catalogo(true))
        .unwrap();
    assert!(s.entrar_na_edicao_do_movel());
    let antes = receita(&s, m);
    let n = passos(&s);
    assert!(!s.pode_por_cabideiro(0));
    let erro = s.alternar_cabideiro(0).unwrap_err();
    assert!(
        matches!(erro, ErroEdicao::VaoOcupado { no: 0, .. }),
        "{erro:?}"
    );
    assert_eq!(receita(&s, m), antes);
    assert_eq!(passos(&s), n);
}

#[test]
fn sem_tubo_no_projeto_recusa_com_frase() {
    let mut s = Sessao::nova();
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Torre), &catalogo(false))
        .unwrap();
    let itens: Vec<u32> = match &receita(&s, m).trechos[0].interior.conteudo {
        Conteudo::Livre(itens) => itens.iter().map(|i| i.no()).collect(),
        Conteudo::Dividido { .. } => panic!("a torre não divide"),
    };
    for no in itens {
        s.editar_movel(m, EdicaoDoMovel::RemoverItem { no })
            .unwrap();
    }
    assert!(s.entrar_na_edicao_do_movel());
    assert!(!s.pode_por_cabideiro(0));
    match s.alternar_cabideiro(0) {
        Err(ErroEdicao::Cabideiro(frase)) => {
            assert!(frase.contains("tubo de cabideiro"), "{frase}")
        }
        outro => panic!("{outro:?}"),
    }
    assert!(cabideiros(&receita(&s, m)).is_empty());
}

#[test]
fn campos_do_cabideiro_mudam_e_desfazem_um_a_um() {
    let (mut s, m) = torre_vazia();
    s.alternar_cabideiro(0).unwrap();
    let n = passos(&s);
    s.aplicar_campo_do_cabideiro(0, CampoDoCabideiro::DistanciaDoTopo(Some(mm(100.0))))
        .unwrap();
    s.aplicar_campo_do_cabideiro(0, CampoDoCabideiro::Suporte(None))
        .unwrap();
    assert_eq!(passos(&s), n + 2);
    let Item::Cabideiro {
        suporte,
        distancia_topo,
        ..
    } = cabideiros(&receita(&s, m)).remove(0)
    else {
        unreachable!()
    };
    assert_eq!((suporte, distancia_topo), (None, Some(mm(100.0))));
    let painel = s.painel_do_cabideiro(0).unwrap();
    assert_eq!(painel.distancia_topo, Some(mm(100.0)));
    s.desfazer().unwrap();
    s.desfazer().unwrap();
    let Item::Cabideiro {
        suporte,
        distancia_topo,
        ..
    } = cabideiros(&receita(&s, m)).remove(0)
    else {
        unreachable!()
    };
    assert!(suporte.is_some());
    assert_eq!(distancia_topo, None);
}

#[test]
fn distancia_fora_da_faixa_e_recusada_e_nao_muda_nada() {
    let (mut s, m) = torre_vazia();
    s.alternar_cabideiro(0).unwrap();
    let antes = receita(&s, m);
    let n = passos(&s);
    // A distância passa de 1000 mm: a validação do projeto recusa (nada muda).
    let erro = s
        .aplicar_campo_do_cabideiro(0, CampoDoCabideiro::DistanciaDoTopo(Some(mm(2000.0))))
        .unwrap_err();
    assert!(matches!(erro, ErroEdicao::Projeto(_)), "{erro:?}");
    assert_eq!(receita(&s, m), antes);
    assert_eq!(passos(&s), n);
}

#[test]
fn vao_dividido_nao_recebe_cabideiro_e_dividir_com_cabideiro_e_recusado() {
    let (mut s, m) = torre_vazia();
    s.alternar_cabideiro(0).unwrap();
    let erro = s
        .editar_movel(
            m,
            EdicaoDoMovel::DividirVaoEm {
                no: 0,
                sentido: Sentido::Vertical,
                parte_fixa: mm(300.0),
            },
        )
        .unwrap_err();
    assert!(
        matches!(erro, ErroEdicao::VaoOcupado { no: 0, .. }),
        "{erro:?}"
    );
    assert_eq!(cabideiros(&receita(&s, m)).len(), 1);
}

#[test]
fn dividir_pelo_painel_recusa_vao_com_cabideiro_nos_dois_sentidos() {
    // O `DividirVao` do painel (que põe os itens na primeira parte) recusa vão com cabideiro,
    // como a elevação: nada muda e nenhum passo de desfazer é gasto.
    let (mut s, m) = torre_vazia();
    s.alternar_cabideiro(0).unwrap();
    for sentido in [Sentido::Vertical, Sentido::Horizontal] {
        let n = passos(&s);
        let erro = s
            .editar_movel(
                m,
                EdicaoDoMovel::DividirVao {
                    no: 0,
                    sentido,
                    partes: 2,
                },
            )
            .unwrap_err();
        assert!(
            matches!(erro, ErroEdicao::VaoOcupado { no: 0, .. }),
            "{erro:?}"
        );
        assert_eq!(cabideiros(&receita(&s, m)).len(), 1);
        assert_eq!(passos(&s), n);
    }
}

#[test]
fn closet_em_l_traz_o_cabideiro_quando_o_projeto_tem_tubo() {
    let mut s = Sessao::nova();
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::ClosetEmL), &catalogo(true))
        .unwrap();
    // A coluna de cabideiro de cada trecho (A e B) leva o tubo no espaço do cabide.
    let r = receita(&s, m);
    let itens = cabideiros(&r);
    assert_eq!(itens.len(), 2, "{itens:?}");
    for i in &itens {
        let Item::Cabideiro {
            suporte,
            distancia_topo,
            ..
        } = i
        else {
            unreachable!()
        };
        assert!(suporte.is_some());
        assert_eq!(*distancia_topo, None);
    }
    assert!(s.projeto().validar().is_ok());
}

#[test]
fn closet_sem_tubo_no_catalogo_sai_com_o_vao_do_cabide_vazio() {
    let mut s = Sessao::nova();
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::ClosetEmL), &catalogo(false))
        .unwrap();
    assert!(cabideiros(&receita(&s, m)).is_empty());
}

#[test]
fn distancia_que_o_motor_recusa_no_vao_baixo_e_recusada_sem_mudar_nada() {
    // Num vão de 264 mm (382 − 118), um eixo a 300 mm do topo fica abaixo da metade da seção do
    // tubo (15 mm de altura, de baixo do vão): o motor acusaria pendência nova, então a sessão
    // recusa e nada muda.
    let (mut s, m) = torre_vazia();
    s.editar_movel(
        m,
        EdicaoDoMovel::AlturaTotal {
            trecho: 0,
            altura: mm(400.0),
        },
    )
    .unwrap();
    s.alternar_cabideiro(0).unwrap();
    let antes = receita(&s, m);
    let n = passos(&s);
    match s.aplicar_campo_do_cabideiro(0, CampoDoCabideiro::DistanciaDoTopo(Some(mm(300.0)))) {
        Err(ErroEdicao::Cabideiro(frase)) => {
            assert!(frase.contains("não pode ficar assim"), "{frase}")
        }
        outro => panic!("{outro:?}"),
    }
    assert_eq!(receita(&s, m), antes);
    assert_eq!(passos(&s), n);
}

#[test]
fn elevacao_desenha_o_tubo_no_vao_na_altura_do_eixo() {
    let (mut s, _m) = torre_vazia();
    assert!(s.frontal_de_edicao().unwrap().tubos.is_empty());
    s.alternar_cabideiro(0).unwrap();
    let frontal = s.frontal_de_edicao().unwrap();
    assert_eq!(frontal.tubos.len(), 1);
    let t = &frontal.tubos[0];
    // A torre de fábrica (600 de largura, caixa de 2100 com pés): o vão vai de 18 a 582 mm em X,
    // e de 118 a 2182 mm em Z. O tubo tem o comprimento real: 564 de vão menos o desconto de 4
    // (2 de cada lado), ou seja, 560. Tem 15 mm de altura, centrado no eixo, 60 mm abaixo do topo.
    let largura = t.max.0 - t.min.0;
    let altura = t.max.1 - t.min.1;
    assert!((largura - 560.0).abs() < 1e-6, "{t:?}");
    assert!((altura - 15.0).abs() < 1e-6, "{t:?}");
    let eixo = (t.max.1 + t.min.1) / 2.0 + frontal.origem.1;
    assert!((eixo - 2122.0).abs() < 1e-6, "{eixo}");
}

/// Um vão da elevação com prateleira (a torre de fábrica, sem tirar as prateleiras).
fn torre_com_prateleiras() -> (Sessao, Id<Movel>) {
    let mut s = Sessao::nova();
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Torre), &catalogo(true))
        .unwrap();
    assert!(s.entrar_na_edicao_do_movel());
    (s, m)
}

/// O mouse sobre o vão `no` da elevação: o vão só vira alvo com uma ferramenta de inserir ativa
/// (com `Selecionar`, o clique escolhe chapa). A prateleira serve só para escolher o vão: o mouse
/// parado nada insere.
fn mouse_sobre_o_vao(s: &mut Sessao, no: u32) {
    s.escolher_ferramenta_da_elevacao(FerramentaDaElevacao::Prateleira);
    let c = centro_do_vao(s, no);
    s.mover_na_elevacao(Some(c), 0.0);
}

/// O centro do vão `no` na elevação, em `(h, v)` do desenho.
fn centro_do_vao(s: &mut Sessao, no: u32) -> (f64, f64) {
    let v = s
        .vaos_da_elevacao()
        .expect("vãos")
        .iter()
        .find(|v| v.no == no)
        .expect("o vão existe")
        .clone();
    ((v.min.0 + v.max.0) / 2.0, (v.min.1 + v.max.1) / 2.0)
}

/// Os objetos de ferragem (tubo de cabideiro) de um móvel na cena.
fn ferragens_na_cena(cena: &CenaVista, movel: Id<Movel>) -> Vec<usize> {
    cena.objetos
        .iter()
        .enumerate()
        .filter(|(_, o)| matches!(o.referencia, ReferenciaObjeto::Ferragem { movel: m, .. } if m == movel))
        .map(|(i, _)| i)
        .collect()
}

#[test]
fn cena_3d_tem_o_tubo_no_vao_com_o_comprimento_da_regra() {
    let (mut s, m) = torre_vazia();
    assert!(ferragens_na_cena(&s.cena_da_obra(), m).is_empty());
    let chapas_antes = s.cena_da_obra().objetos.len();
    s.alternar_cabideiro(0).unwrap();
    let cena = s.cena_da_obra();
    let tubos = ferragens_na_cena(&cena, m);
    assert_eq!(tubos.len(), 1, "um tubo no vão do cabideiro");
    // Só o tubo é novo na cena: as chapas do móvel são as mesmas.
    assert_eq!(cena.objetos.len(), chapas_antes + 1);
    let tubo = &cena.objetos[tubos[0]];
    // A torre de fábrica: vão de 18 a 582 mm em X; o tubo tem o comprimento da regra (560, com o
    // desconto de 4 mm). Seção de 30 (profundidade) por 15 (altura), com o eixo 60 mm abaixo do
    // topo do vão, em Z = 2122 mm no sistema do móvel.
    let t = s.projeto().obter(m).unwrap().posicao;
    let origem = t.aplicar([0.0, 0.0, 0.0]);
    let (min, max) = (tubo.caixa.min, tubo.caixa.max);
    assert!(((max[0] - min[0]) - 560.0).abs() < 0.1, "{min:?} {max:?}");
    assert!(((max[1] - min[1]) - 30.0).abs() < 0.1, "{min:?} {max:?}");
    assert!(((max[2] - min[2]) - 15.0).abs() < 0.1, "{min:?} {max:?}");
    assert!((min[0] - (origem[0] + 20.0)).abs() < 0.1, "{min:?}");
    let eixo_z = (min[2] + max[2]) / 2.0;
    assert!(
        (eixo_z - t.aplicar([0.0, 0.0, 2122.0])[2]).abs() < 0.1,
        "{eixo_z}"
    );
    let d = tubo.dimensoes_mm.expect("as medidas do tubo");
    assert!(
        (d[0] - 560.0).abs() < 0.1 && (d[1] - 30.0).abs() < 0.1 && (d[2] - 15.0).abs() < 0.1,
        "{d:?}"
    );
}

#[test]
fn cena_3d_do_movel_em_edicao_mostra_o_tubo_e_so_some_com_a_retirada() {
    let (mut s, m) = torre_vazia();
    s.alternar_cabideiro(0).unwrap();
    assert_eq!(ferragens_na_cena(&s.cena(), m).len(), 1);
    s.alternar_cabideiro(0).unwrap();
    assert!(ferragens_na_cena(&s.cena(), m).is_empty());
    s.desfazer().unwrap();
    assert_eq!(ferragens_na_cena(&s.cena(), m).len(), 1);
}

#[test]
fn o_tubo_nao_vira_chapa_nem_muda_as_pecas_do_projeto() {
    let (mut s, m) = torre_vazia();
    let chapas = s.projeto().chapas().len();
    s.alternar_cabideiro(0).unwrap();
    assert_eq!(s.projeto().chapas().len(), chapas);
    let cena = s.cena_da_obra();
    let nas_chapas = cena
        .objetos
        .iter()
        .filter(|o| matches!(o.referencia, ReferenciaObjeto::Chapa { movel, .. } if movel == m))
        .count();
    assert_eq!(
        nas_chapas, chapas,
        "a cena tem uma caixa por chapa, sem o tubo"
    );
}

#[test]
fn botao_da_elevacao_poe_e_tira_no_vao_selecionado() {
    let (mut s, m) = torre_vazia();
    // Sem vão escolhido: o botão está desabilitado e a ação é recusada com uma frase.
    assert_eq!(s.botao_do_cabideiro_na_elevacao(), None);
    assert!(matches!(
        s.alternar_cabideiro_na_elevacao(),
        Err(ErroEdicao::SemAlvo(_))
    ));
    assert!(cabideiros(&receita(&s, m)).is_empty());
    assert!(!s.mensagem().is_empty());

    // Com o vão escolhido (o mouse sobre ele), o botão põe.
    mouse_sobre_o_vao(&mut s, 0);
    assert_eq!(s.botao_do_cabideiro_na_elevacao(), Some((false, true)));
    s.alternar_cabideiro_na_elevacao().unwrap();
    assert_eq!(cabideiros(&receita(&s, m)).len(), 1);

    // O vão agora tem cabideiro: o botão tira, e continua habilitado.
    mouse_sobre_o_vao(&mut s, 0);
    assert_eq!(s.botao_do_cabideiro_na_elevacao(), Some((true, true)));
    s.alternar_cabideiro_na_elevacao().unwrap();
    assert!(cabideiros(&receita(&s, m)).is_empty());
    s.projeto().validar().unwrap();
}

#[test]
fn botao_da_elevacao_fica_desabilitado_no_vao_que_nao_aceita() {
    let (mut s, m) = torre_com_prateleiras();
    mouse_sobre_o_vao(&mut s, 0);
    assert_eq!(s.botao_do_cabideiro_na_elevacao(), Some((false, false)));
    let antes = receita(&s, m);
    assert!(matches!(
        s.alternar_cabideiro_na_elevacao(),
        Err(ErroEdicao::VaoOcupado { no: 0, .. })
    ));
    assert_eq!(receita(&s, m), antes);
}

/// Tolerância (mm) para dizer que um tubo está dentro da caixa das chapas de um trecho.
const TOL_MM: f64 = 0.5;

/// A caixa (no mundo) que engloba as caixas das chapas do trecho `trecho` do móvel `m`, na cena.
fn caixa_das_chapas_do_trecho(
    s: &Sessao,
    cena: &CenaVista,
    m: Id<Movel>,
    trecho: u8,
) -> ([f64; 3], [f64; 3]) {
    let do_trecho: Vec<Id<Chapa>> = s
        .projeto()
        .chapas_do_movel(m)
        .filter(|(_, c)| c.chave().is_some_and(|k| k.trecho == trecho))
        .map(|(id, _)| id)
        .collect();
    assert!(!do_trecho.is_empty(), "o trecho {trecho} tem chapas");
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for o in &cena.objetos {
        if let ReferenciaObjeto::Chapa { chapa, .. } = o.referencia
            && do_trecho.contains(&chapa)
        {
            for k in 0..3 {
                min[k] = min[k].min(o.caixa.min[k]);
                max[k] = max[k].max(o.caixa.max[k]);
            }
        }
    }
    (min, max)
}

/// Cada tubo de cabideiro da cena cai dentro da caixa das chapas **do próprio trecho** dele
/// (não do outro). Com um móvel em L ou U, o trecho girado precisa da transformação do trecho.
fn conferir_tubos_nas_caixas_dos_trechos(
    s: &mut Sessao,
    m: Id<Movel>,
    trechos_esperados: &[usize],
) {
    let r = receita(s, m);
    let cena = s.cena_da_obra();
    let tubos = ferragens_na_cena(&cena, m);
    assert_eq!(
        tubos.len(),
        trechos_esperados.len(),
        "um tubo por vão com cabideiro"
    );
    let mut vistos = Vec::new();
    for i in tubos {
        let tubo = &cena.objetos[i];
        let ReferenciaObjeto::Ferragem { no, .. } = tubo.referencia else {
            unreachable!()
        };
        let trecho = r.trecho_do_no(no).expect("o vão está num trecho");
        vistos.push(trecho);
        let (min, max) = caixa_das_chapas_do_trecho(s, &cena, m, trecho as u8);
        for k in 0..3 {
            assert!(
                tubo.caixa.min[k] >= min[k] - TOL_MM && tubo.caixa.max[k] <= max[k] + TOL_MM,
                "o tubo do trecho {trecho} sai da caixa das chapas dele: tubo {:?}..{:?}, caixa \
                 {min:?}..{max:?}",
                tubo.caixa.min,
                tubo.caixa.max
            );
        }
    }
    vistos.sort_unstable();
    assert_eq!(vistos, trechos_esperados);
}

#[test]
fn closet_em_l_o_tubo_de_cada_trecho_cai_na_caixa_das_chapas_dele() {
    let mut s = Sessao::nova();
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::ClosetEmL), &catalogo(true))
        .unwrap();
    assert_eq!(receita(&s, m).trechos.len(), 2);
    // O trecho A é a identidade; o B é girado 90° e deslocado (a transformação do trecho).
    conferir_tubos_nas_caixas_dos_trechos(&mut s, m, &[0, 1]);
}

/// O roupeiro em U (três trechos): tira os itens de um vão livre de cada trecho e põe o
/// cabideiro nele. Cada tubo tem de cair na caixa do próprio trecho, inclusive nos girados.
#[test]
fn roupeiro_em_u_o_tubo_de_cada_trecho_cai_na_caixa_das_chapas_dele() {
    fn livres(v: &Vao, saida: &mut Vec<(u32, Vec<u32>)>) {
        match &v.conteudo {
            Conteudo::Livre(itens) => saida.push((v.no, itens.iter().map(|i| i.no()).collect())),
            Conteudo::Dividido { partes, .. } => partes.iter().for_each(|p| livres(&p.vao, saida)),
        }
    }
    let mut s = Sessao::nova();
    let cat = catalogo(true);
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::RoupeiroEmU), &cat)
        .unwrap();
    s.trazer_item_do_catalogo(&cat, "TUBO").unwrap();
    s.trazer_item_do_catalogo(&cat, "SUP-CAB").unwrap();
    assert!(s.entrar_na_edicao_do_movel());
    assert_eq!(receita(&s, m).trechos.len(), 3);
    for trecho in 0..3 {
        let mut vaos = Vec::new();
        livres(&receita(&s, m).trechos[trecho].interior, &mut vaos);
        // O primeiro vão livre que aceita o cabideiro (o do canto aberto recusa com itens: a
        // prateleira de canto do outro trecho precisa dele vazio). Sem aceitar, desfaz o que tirou.
        let mut feito = false;
        for (no, itens) in vaos {
            let antes = passos(&s);
            for item in itens {
                s.editar_movel(m, EdicaoDoMovel::RemoverItem { no: item })
                    .unwrap();
            }
            if s.alternar_cabideiro(no).is_ok() {
                feito = true;
                break;
            }
            while passos(&s) > antes {
                s.desfazer().unwrap();
            }
        }
        assert!(feito, "o trecho {trecho} tem um vão que aceita o cabideiro");
    }
    conferir_tubos_nas_caixas_dos_trechos(&mut s, m, &[0, 1, 2]);
}

#[test]
fn com_selecionar_o_clique_no_vao_deixa_o_botao_por_e_tirar_sem_mexer_o_mouse() {
    let (mut s, m) = torre_vazia();
    assert_eq!(s.ferramenta_da_elevacao(), FerramentaDaElevacao::Selecionar);
    assert_eq!(s.botao_do_cabideiro_na_elevacao(), None);
    // O clique (com Selecionar) escolhe o vão sob o ponto; a seleção das chapas é a de sempre.
    let c = centro_do_vao(&mut s, 0);
    s.clicar_na_elevacao(c, 0.0, Modificadores::NENHUM);
    let vao = s
        .vaos_da_elevacao()
        .expect("vãos")
        .iter()
        .find(|v| v.no == 0)
        .expect("o vão 0")
        .retangulo();
    assert_eq!(s.realce_de_insercao().vao_escolhido, Some(vao));
    assert_eq!(s.botao_do_cabideiro_na_elevacao(), Some((false, true)));

    // Põe; o vão continua escolhido, então o botão tira sem nenhum movimento do mouse.
    s.alternar_cabideiro_na_elevacao().unwrap();
    assert_eq!(cabideiros(&receita(&s, m)).len(), 1);
    assert_eq!(s.botao_do_cabideiro_na_elevacao(), Some((true, true)));
    assert_eq!(s.realce_de_insercao().vao_escolhido, Some(vao));
    s.alternar_cabideiro_na_elevacao().unwrap();
    assert!(cabideiros(&receita(&s, m)).is_empty());
    assert_eq!(s.realce_de_insercao().vao_escolhido, Some(vao));
    s.projeto().validar().unwrap();
}

#[test]
fn o_clique_no_vao_com_selecionar_escolhe_o_vao_e_a_chapa_segue_a_regra_da_elevacao() {
    let (mut s, _m) = torre_vazia();
    // O vão vazio: o clique seleciona a chapa de trás (a regra da elevação) e guarda o vão.
    let c = centro_do_vao(&mut s, 0);
    s.clicar_na_elevacao(c, 0.0, Modificadores::NENHUM);
    assert!(
        s.selecao().itens().count() >= 1,
        "a chapa sob o clique fica selecionada"
    );
    assert!(s.realce_de_insercao().vao_escolhido.is_some());
    assert_eq!(s.botao_do_cabideiro_na_elevacao(), Some((false, true)));
    // Clique fora de qualquer vão livre: a seleção some (é o fundo) e o vão escolhido também.
    s.clicar_na_elevacao((-500.0, -500.0), 0.0, Modificadores::NENHUM);
    assert_eq!(s.selecao().itens().count(), 0);
    assert!(s.realce_de_insercao().vao_escolhido.is_none());
    assert_eq!(s.botao_do_cabideiro_na_elevacao(), None);
}

#[test]
fn clique_no_tubo_com_a_edicao_aberta_e_clique_no_fundo() {
    let (mut s, m) = torre_vazia();
    s.alternar_cabideiro(0).unwrap();
    let cena = s.cena();
    let tubo = cena.objetos[ferragens_na_cena(&cena, m)[0]].id;
    let chapa = cena
        .objetos
        .iter()
        .find(|o| matches!(o.referencia, ReferenciaObjeto::Chapa { movel, .. } if movel == m))
        .expect("o móvel tem chapas")
        .id;
    s.clicar(chapa, Modificadores::NENHUM);
    assert_eq!(s.selecao().itens().count(), 1);

    // O tubo, com a edição aberta, é o fundo: limpa a seleção e fica no móvel.
    s.clicar(tubo, Modificadores::NENHUM);
    assert_eq!(s.selecao().itens().count(), 0);
    assert_eq!(s.selecao().contexto(), Contexto::Movel(m));

    // O duplo clique no tubo fica no móvel, sem item selecionado.
    s.clicar(chapa, Modificadores::NENHUM);
    s.duplo_clique(tubo);
    assert_eq!(s.selecao().contexto(), Contexto::Movel(m));
    assert_eq!(s.selecao().itens().count(), 0);
}

#[test]
fn ids_destacados_do_movel_selecionado_levam_o_tubo() {
    let (mut s, m) = torre_vazia();
    s.alternar_cabideiro(0).unwrap();
    s.sair_da_edicao_do_movel();
    let cena = s.cena();
    let chapa = cena
        .objetos
        .iter()
        .find(|o| matches!(o.referencia, ReferenciaObjeto::Chapa { movel, .. } if movel == m))
        .expect("o móvel tem chapas")
        .id;
    let tubo = cena.objetos[ferragens_na_cena(&cena, m)[0]].id;
    // Na raiz, o clique numa chapa seleciona o móvel inteiro.
    s.clicar(chapa, Modificadores::NENHUM);
    assert_eq!(s.selecao().contexto(), Contexto::Raiz);
    assert!(s.ids_destacados().contains(&tubo));
}
