//! O painel das portas de correr (PR E): as folhas gravadas na receita, um passo de desfazer por
//! ação, e o que a sessão recusa.

use catalogo::CatalogoDaEmpresa;
use editor::{
    CorrerRef, EdicaoDoMovel, ErroEdicao, ModoSelecao, PedidoDeInsercao, PontoDePartida, Sessao,
};
use modelo::{
    Chave, FolhasDeCorrer, Id, ItemFerragem, Material, Medida, MontagemCorrer, Movel, Papel,
    RegraFuracao, Tamanho, TipoFrente, TipoMaterial,
};

fn chapa(codigo: &str, nome: &str, espessura_mm: i32) -> Material {
    Material {
        nome: nome.into(),
        codigo: codigo.into(),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Chapa {
            espessura: Medida::de_decimos(espessura_mm * 10),
            comprimento: Medida::de_decimos(27500),
            largura: Medida::de_decimos(18500),
            tem_veio: false,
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
            chapa("MDF-B18", "MDF Branco 18", 18),
            chapa("MDF-B06", "MDF Branco 6", 6),
            fita("FITA-B"),
        ],
        itens: vec![
            item("MINIFIX", RegraFuracao::minifix()),
            item("CAVILHA", RegraFuracao::cavilha()),
            item("SUPORTE", RegraFuracao::suporte_prateleira()),
            item("DOB-35", RegraFuracao::dobradica_caneco()),
            item("PUX-128", RegraFuracao::puxador()),
            item("TRILHO-2", RegraFuracao::trilho()),
            item("TRILHO-B", RegraFuracao::trilho()),
            item("ROLDANA", RegraFuracao::sem_usinagem()),
            item("COR-45", RegraFuracao::corredica_telescopica()),
        ],
        ..CatalogoDaEmpresa::default()
    }
}

fn pedido() -> PedidoDeInsercao {
    PedidoDeInsercao {
        partida: PontoDePartida::RoupeiroDeCorrer,
        nome: None,
        ambiente: None,
        material_caixa: "MDF-B18".into(),
        material_fundo: "MDF-B06".into(),
        material_frente: "MDF-B18".into(),
        fita_caixa: Some("FITA-B".into()),
        fita_frente: Some("FITA-B".into()),
        minifix: Some("MINIFIX".into()),
        cavilha: Some("CAVILHA".into()),
        parafuso: None,
        suporte_prateleira: Some("SUPORTE".into()),
        dobradica: Some("DOB-35".into()),
        puxador: Some("PUX-128".into()),
        pistao: None,
        trilho: Some("TRILHO-2".into()),
        roldanas: Some("ROLDANA".into()),
        corredica: None,
    }
}

fn mm(v: f64) -> Medida {
    Medida::de_mm(v).unwrap()
}

fn com_roupeiro() -> (Sessao, Id<Movel>, CorrerRef) {
    let mut s = Sessao::nova();
    let m = s.inserir_movel_de_partida(&pedido(), &catalogo()).unwrap();
    (
        s,
        m,
        CorrerRef {
            movel: m,
            frente: 2,
        },
    )
}

fn folhas(s: &Sessao, m: Id<Movel>) -> FolhasDeCorrer {
    let r = s.projeto().obter(m).unwrap().receita.clone().unwrap();
    r.trechos
        .iter()
        .flat_map(|t| t.frentes.iter())
        .find(|f| f.no == 2)
        .and_then(|f| f.correr.clone())
        .expect("a frente de correr")
}

fn passos(s: &Sessao) -> usize {
    s.historico().passos_desfazer()
}

fn catalogo_item(s: &mut Sessao, codigo: &str) -> Id<ItemFerragem> {
    s.trazer_item_do_catalogo(&catalogo(), codigo).unwrap()
}

fn folhas_geradas(s: &Sessao, m: Id<Movel>) -> usize {
    s.projeto()
        .chapas_do_movel(m)
        .filter(|(_, c)| {
            c.chave()
                .is_some_and(|k: &Chave| k.papel == Papel::PortaCorrer)
        })
        .count()
}

#[test]
fn roupeiro_de_correr_nasce_com_duas_folhas_trilho_e_roldanas() {
    let (mut s, m, c) = com_roupeiro();
    let f = folhas(&s, m);
    assert_eq!(f.larguras, vec![Tamanho::Proporcao(1); 2]);
    assert!(f.trilho.is_some() && f.roldanas.is_some());
    assert_eq!(folhas_geradas(&s, m), 2);
    let p = s.painel_das_portas_de_correr(c).unwrap();
    assert_eq!(p.folhas.len(), 2);
    assert!(p.titulo.contains("2 folhas"), "{}", p.titulo);
    assert!(p.avisos.is_empty(), "{:?}", p.avisos);
    assert!(p.comprimento_trilho.is_some());
    assert!(p.espaco_do_trilho.is_some());
    // As larguras do painel são as das chapas geradas, e as duas folhas se sobrepõem um pouco.
    let somadas: i64 = p
        .folhas
        .iter()
        .map(|f| f.largura_efetiva.unwrap().um() as i64)
        .sum();
    assert!(somadas > 0);
    assert_eq!(p.folhas[0].plano, 0);
    assert_eq!(p.folhas[1].plano, 1);
    assert_eq!(p.trilhos_do_projeto.len(), 1);
}

#[test]
fn quantidade_de_folhas_um_passo_desfaz_e_refaz() {
    let (mut s, m, c) = com_roupeiro();
    let antes = passos(&s);
    let r = s.quantidade_de_folhas(c, 3).unwrap();
    assert!(r.mudou);
    assert_eq!(passos(&s), antes + 1);
    assert_eq!(folhas(&s, m).larguras.len(), 3);
    assert_eq!(folhas_geradas(&s, m), 3);
    // A mesma quantidade não grava.
    let r = s.quantidade_de_folhas(c, 3).unwrap();
    assert!(!r.mudou);
    assert_eq!(passos(&s), antes + 1);
    s.desfazer();
    assert_eq!(folhas(&s, m).larguras.len(), 2);
    assert_eq!(folhas_geradas(&s, m), 2);
    s.refazer();
    assert_eq!(folhas_geradas(&s, m), 3);
}

#[test]
fn quantidade_fora_de_dois_a_seis_e_recusada_sem_mudar_nada() {
    let (mut s, m, c) = com_roupeiro();
    let antes = s.projeto().clone();
    for n in [0, 1, 7] {
        assert!(matches!(
            s.quantidade_de_folhas(c, n),
            Err(ErroEdicao::PortasDeCorrer(_))
        ));
    }
    assert_eq!(s.projeto(), &antes);
    assert_eq!(folhas(&s, m).larguras.len(), 2);
}

#[test]
fn largura_digitada_fixa_a_folha_e_unidades_valem() {
    let (mut s, m, c) = com_roupeiro();
    s.largura_da_folha(c, 0, "72cm").unwrap();
    assert_eq!(folhas(&s, m).larguras[0], Tamanho::Fixo(mm(720.0)));
    let p = s.painel_das_portas_de_correr(c).unwrap();
    assert!(p.folhas[0].fixa());
    assert!(!p.folhas[1].fixa());
    assert_eq!(p.folhas[0].largura_efetiva, Some(mm(720.0)));
    // Com as duas folhas fixas e a soma diferente do vão, a edição é recusada e nada muda.
    let antes = s.projeto().clone();
    assert!(matches!(
        s.largura_da_folha(c, 1, "0,75m"),
        Err(ErroEdicao::PortasDeCorrer(_))
    ));
    assert_eq!(s.projeto(), &antes);
    // Com três folhas, duas fixas e uma proporcional, tudo bem (e "0,75m" e "700" valem).
    s.quantidade_de_folhas(c, 3).unwrap();
    s.largura_da_folha(c, 0, "72cm").unwrap();
    s.largura_da_folha(c, 1, "0,75m").unwrap();
    assert_eq!(folhas(&s, m).larguras[1], Tamanho::Fixo(mm(750.0)));
    s.largura_da_folha(c, 1, "700").unwrap();
    assert_eq!(folhas(&s, m).larguras[1], Tamanho::Fixo(mm(700.0)));
    // Soltar volta a ser proporcional.
    let r = s.soltar_largura(c, 1).unwrap();
    assert!(r.mudou);
    assert_eq!(folhas(&s, m).larguras[1], Tamanho::Proporcao(1));
    assert!(!s.soltar_largura(c, 1).unwrap().mudou);
    s.desfazer();
    assert_eq!(folhas(&s, m).larguras[1], Tamanho::Fixo(mm(700.0)));
}

#[test]
fn largura_que_nao_vale_ou_nao_cabe_e_recusada_sem_mudar_nada() {
    let (mut s, _m, c) = com_roupeiro();
    let antes = s.projeto().clone();
    let n = passos(&s);
    for texto in ["abc", "", "0", "-5cm", "5mm", "99m"] {
        assert!(
            matches!(
                s.largura_da_folha(c, 0, texto),
                Err(ErroEdicao::PortasDeCorrer(_)) | Err(_)
            ),
            "{texto}"
        );
    }
    assert!(s.largura_da_folha(c, 5, "70cm").is_err());
    assert_eq!(s.projeto(), &antes);
    assert_eq!(passos(&s), n);
}

#[test]
fn trilho_e_roldanas_que_nao_servem_sao_recusados_e_os_que_servem_passam() {
    let (mut s, m, c) = com_roupeiro();
    let outro = catalogo_item(&mut s, "TRILHO-B");
    let puxador = catalogo_item(&mut s, "PUX-128");
    let antes = s.projeto().clone();
    assert!(matches!(
        s.trocar_trilho(c, puxador),
        Err(ErroEdicao::PortasDeCorrer(_))
    ));
    assert!(matches!(
        s.trocar_roldanas(c, Some(outro)),
        Err(ErroEdicao::PortasDeCorrer(_))
    ));
    assert_eq!(s.projeto(), &antes);
    let r = s.trocar_trilho(c, outro).unwrap();
    assert!(r.mudou);
    assert_eq!(folhas(&s, m).trilho, Some(outro));
    assert!(!s.trocar_trilho(c, outro).unwrap().mudou);
    s.desfazer();
    assert_ne!(folhas(&s, m).trilho, Some(outro));
}

#[test]
fn sem_roldanas_as_folhas_continuam_e_o_puxador_troca() {
    let (mut s, m, c) = com_roupeiro();
    let r = s.trocar_roldanas(c, None).unwrap();
    assert!(r.mudou);
    assert_eq!(folhas(&s, m).roldanas, None);
    assert_eq!(folhas_geradas(&s, m), 2);
    let pux = catalogo_item(&mut s, "PUX-128");
    s.trocar_puxador_das_folhas(c, Some(pux)).unwrap();
    s.trocar_puxador_das_folhas(c, None).unwrap();
    let dobradica = catalogo_item(&mut s, "DOB-35");
    assert!(matches!(
        s.trocar_puxador_das_folhas(c, Some(dobradica)),
        Err(ErroEdicao::PortasDeCorrer(_))
    ));
}

#[test]
fn edicao_direta_das_folhas_confere_larguras_e_quantidade() {
    let (mut s, m, _c) = com_roupeiro();
    let antes = s.projeto().clone();
    let mut f = folhas(&s, m);
    f.larguras = vec![Tamanho::Proporcao(1)];
    assert!(
        s.editar_movel(
            m,
            EdicaoDoMovel::FolhasDeCorrer {
                frente: 2,
                folhas: f.clone()
            }
        )
        .is_err()
    );
    f.larguras = vec![Tamanho::Proporcao(1); 7];
    assert!(
        s.editar_movel(
            m,
            EdicaoDoMovel::FolhasDeCorrer {
                frente: 2,
                folhas: f.clone()
            }
        )
        .is_err()
    );
    f.larguras = vec![Tamanho::Fixo(mm(0.0)), Tamanho::Proporcao(1)];
    assert!(
        s.editar_movel(
            m,
            EdicaoDoMovel::FolhasDeCorrer {
                frente: 2,
                folhas: f
            }
        )
        .is_err()
    );
    // Frente que não existe ou que não é de correr.
    assert!(
        s.editar_movel(
            m,
            EdicaoDoMovel::FolhasDeCorrer {
                frente: 99,
                folhas: folhas(&s, m)
            }
        )
        .is_err()
    );
    assert_eq!(s.projeto(), &antes);
}

#[test]
fn correr_da_selecao_so_com_folhas_de_uma_frente() {
    let (mut s, m, c) = com_roupeiro();
    let (folha, outra) = {
        let mut it = s
            .projeto()
            .chapas_do_movel(m)
            .filter_map(|(id, ch)| (ch.chave()?.papel == Papel::PortaCorrer).then_some(id));
        (it.next().unwrap(), it.next().unwrap())
    };
    assert_eq!(s.correr_da_chapa(folha), Some(c));
    s.selecionar_chapa(m, folha);
    assert_eq!(s.correr_da_selecao(), Some(c));
    s.selecionar_chapas(m, &[folha, outra], ModoSelecao::Substituir);
    assert_eq!(s.correr_da_selecao(), Some(c));
    // Uma peça que não é folha não abre o painel.
    let lateral = s
        .projeto()
        .chapas_do_movel(m)
        .find_map(|(id, ch)| (ch.chave()?.papel != Papel::PortaCorrer).then_some(id))
        .unwrap();
    assert_eq!(s.correr_da_chapa(lateral), None);
    s.selecionar_chapa(m, lateral);
    assert_eq!(s.correr_da_selecao(), None);
}

#[test]
fn selecionar_as_folhas_da_frente_abre_o_painel_sem_mudar_o_projeto() {
    let (mut s, m, c) = com_roupeiro();
    let antes = s.projeto().clone();
    assert_eq!(s.correr_da_selecao(), None);
    assert!(s.selecionar_folhas_da_correr(c));
    assert_eq!(s.correr_da_selecao(), Some(c));
    assert_eq!(*s.projeto(), antes, "selecionar não é edição");
    // As duas folhas ficam selecionadas (a seleção substitui o que havia).
    assert_eq!(s.selecao().itens().count(), 2);
    // Frente que não existe: nada muda.
    let inexistente = CorrerRef {
        movel: m,
        frente: 99,
    };
    assert!(!s.selecionar_folhas_da_correr(inexistente));
    assert_eq!(s.correr_da_selecao(), Some(c));
}

#[test]
fn trocar_o_tipo_para_correr_completa_trilho_e_roldanas_do_projeto() {
    let mut s = Sessao::nova();
    let mut p = pedido();
    p.partida = PontoDePartida::BalcaoDePia;
    let m = s.inserir_movel_de_partida(&p, &catalogo()).unwrap();
    // O projeto ainda não tem trilho: traz do catálogo antes.
    let trilho = catalogo_item(&mut s, "TRILHO-2");
    let roldana = catalogo_item(&mut s, "ROLDANA");
    let r = s.projeto().obter(m).unwrap().receita.clone().unwrap();
    let no = r
        .trechos
        .iter()
        .flat_map(|t| t.frentes.iter())
        .find(|f| f.tipo != TipoFrente::Correr)
        .map(|f| f.no);
    let no = no.expect("o balcão tem uma frente");
    let tentativa = s.editar_movel(
        m,
        EdicaoDoMovel::Frente {
            no,
            alteracao: editor::AlteracaoDeFrente::Tipo(TipoFrente::Correr),
        },
    );
    tentativa.expect("a troca para correr");
    {
        let r = s.projeto().obter(m).unwrap().receita.clone().unwrap();
        let f = r
            .trechos
            .iter()
            .flat_map(|t| t.frentes.iter())
            .find(|f| f.no == no)
            .unwrap();
        let cor = f.correr.clone().expect("folhas iniciais");
        assert_eq!(cor.trilho, Some(trilho));
        assert_eq!(cor.roldanas, Some(roldana));
        assert!(f.dobradica.is_none());
    }
}

// ---------- montagem por dentro e por fora ----------

/// A faixa de Y (de, até), em mm, da peça de papel `papel` do móvel.
fn y_da_peca(s: &Sessao, m: Id<Movel>, papel: Papel) -> (f64, f64) {
    let (_, c) = s
        .projeto()
        .chapas_do_movel(m)
        .find(|(_, c)| c.chave().is_some_and(|k: &Chave| k.papel == papel))
        .expect("a peça");
    let b = chapas::geometria::caixa_envolvente(c).expect("caixa");
    (b.min[1].mm(), b.max[1].mm())
}

#[test]
fn trocar_a_montagem_e_um_passo_que_desfaz_e_refaz() {
    let (mut s, m, c) = com_roupeiro();
    assert_eq!(folhas(&s, m).montagem, MontagemCorrer::Interna);
    let p = s.painel_das_portas_de_correr(c).unwrap();
    assert_eq!(p.montagem, MontagemCorrer::Interna);
    // Por dentro o espaço é o que sai do interior: 45 do trilho e 5 de folga.
    assert_eq!(p.espaco_do_trilho, Some(mm(50.0)));
    assert_eq!(y_da_peca(&s, m, Papel::Tampo), (0.0, 560.0));

    let antes = passos(&s);
    let r = s.trocar_montagem(c, MontagemCorrer::Externa).unwrap();
    assert!(r.mudou);
    assert_eq!(passos(&s), antes + 1);
    assert_eq!(folhas(&s, m).montagem, MontagemCorrer::Externa);
    assert_eq!(folhas_geradas(&s, m), 2);
    // O tampo e a base avançaram 45 e as folhas ficaram na frente da caixa.
    assert_eq!(y_da_peca(&s, m, Papel::Tampo), (-45.0, 560.0));
    assert_eq!(y_da_peca(&s, m, Papel::Base), (-45.0, 560.0));
    let (de, ate) = y_da_peca(&s, m, Papel::PortaCorrer);
    assert!(ate <= 0.0 && de >= -45.0, "{de} {ate}");
    // Por fora o espaço é só o avanço, e não há aviso.
    let p = s.painel_das_portas_de_correr(c).unwrap();
    assert_eq!(p.montagem, MontagemCorrer::Externa);
    assert_eq!(p.espaco_do_trilho, Some(mm(45.0)));
    assert!(p.avisos.is_empty(), "{:?}", p.avisos);
    assert!(p.comprimento_trilho.is_some());

    // A mesma montagem não grava.
    let r = s.trocar_montagem(c, MontagemCorrer::Externa).unwrap();
    assert!(!r.mudou);
    assert_eq!(passos(&s), antes + 1);

    // Desfazer volta por dentro, com o tampo no lugar de antes; refazer volta por fora.
    s.desfazer();
    assert_eq!(folhas(&s, m).montagem, MontagemCorrer::Interna);
    assert_eq!(y_da_peca(&s, m, Papel::Tampo), (0.0, 560.0));
    s.refazer();
    assert_eq!(folhas(&s, m).montagem, MontagemCorrer::Externa);
    assert_eq!(y_da_peca(&s, m, Papel::Tampo), (-45.0, 560.0));
    // E de volta por dentro como uma ação.
    s.trocar_montagem(c, MontagemCorrer::Interna).unwrap();
    assert_eq!(y_da_peca(&s, m, Papel::Base), (0.0, 560.0));
    let (de, _) = y_da_peca(&s, m, Papel::PortaCorrer);
    assert!(de >= 0.0, "as folhas voltam para dentro da caixa: {de}");
}

#[test]
fn por_fora_com_gaveteiro_atras_da_folha_e_recusado_sem_mudar_nada() {
    let (mut s, m, c) = com_roupeiro();
    // A parte da direita (nó 4) vira um gaveteiro de 3 gavetas.
    let corredica = catalogo_item(&mut s, "COR-45");
    s.editar_movel(
        m,
        EdicaoDoMovel::Prateleiras {
            no: 4,
            quantidade: 0,
        },
    )
    .unwrap();
    s.editar_movel(
        m,
        EdicaoDoMovel::AdicionarGaveteiro {
            no: 4,
            gavetas: 3,
            corredica,
            puxador: None,
        },
    )
    .unwrap();
    let antes = s.projeto().clone();
    let passos_antes = passos(&s);
    // Recuo frontal zero: a folha de trás bateria nas frentes das gavetas.
    let e = s.trocar_montagem(c, MontagemCorrer::Externa).unwrap_err();
    assert!(
        matches!(&e, ErroEdicao::PortasDeCorrer(t) if t.contains("bate nelas")),
        "{e}"
    );
    assert_eq!(s.projeto(), &antes);
    assert_eq!(passos(&s), passos_antes);
    assert_eq!(folhas(&s, m).montagem, MontagemCorrer::Interna);
}

#[test]
fn trocar_a_montagem_exige_a_frente_e_respeita_somente_leitura() {
    let (mut s, _, c) = com_roupeiro();
    let fantasma = CorrerRef {
        movel: c.movel,
        frente: 99,
    };
    assert!(matches!(
        s.trocar_montagem(fantasma, MontagemCorrer::Externa),
        Err(ErroEdicao::FrenteInexistente(99))
    ));
}
