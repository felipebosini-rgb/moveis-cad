//! O painel das portas de correr (PR E): as folhas gravadas na receita, um passo de desfazer por
//! ação, e o que a sessão recusa.

use catalogo::CatalogoDaEmpresa;
use editor::{
    AlteracaoDeFrente, CorrerRef, EdicaoDoMovel, ErroEdicao, ModoSelecao, PedidoDeInsercao,
    PontoDePartida, Sessao,
};
use modelo::{
    Chave, Conteudo, FolhasDeCorrer, Frente, Id, ItemFerragem, LadoPorta, Material, Medida,
    MontagemCorrer, Movel, Papel, Parte, Projeto, RegraFuracao, Sentido, Sobreposicao, Tamanho,
    TipoFrente, TipoMaterial, Vao,
};
use vista3d::{CenaVista, ReferenciaObjeto};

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
        ligacao: None,
        ferragem_de_canto: None,
        roldanas: Some("ROLDANA".into()),
        corredica: None,
        larguras: [None; 3],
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

/// Troca a parte da direita (nó 4) por um gaveteiro de 3 gavetas.
fn gaveteiro_no_vao_4(s: &mut Sessao, m: Id<Movel>) -> Result<(), ErroEdicao> {
    let corredica = catalogo_item(s, "COR-45");
    s.editar_movel(
        m,
        EdicaoDoMovel::Prateleiras {
            no: 4,
            quantidade: 0,
        },
    )?;
    s.editar_movel(
        m,
        EdicaoDoMovel::AdicionarGaveteiro {
            no: 4,
            gavetas: 3,
            corredica,
            puxador: None,
        },
    )
    .map(drop)
}

/// B1 da revisão: por fora, o gaveteiro dentro do vão das portas tem as frentes de gaveta
/// embutidas (de 0 a 18, atrás da folha), então a troca para por fora **passa** (e a ordem
/// inversa também), sem pendência nem colisão com o tampo e a base avançados.
#[test]
fn por_fora_com_gaveteiro_no_vao_das_portas_e_aceito_com_as_gavetas_embutidas() {
    // Primeiro o gaveteiro, depois a troca para por fora.
    let (mut s, m, c) = com_roupeiro();
    gaveteiro_no_vao_4(&mut s, m).unwrap();
    s.trocar_montagem(c, MontagemCorrer::Externa).unwrap();
    assert_eq!(folhas_geradas(&s, m), 2);
    assert_eq!(y_da_peca(&s, m, Papel::FrenteGaveta), (0.0, 18.0));
    assert_eq!(y_da_peca(&s, m, Papel::Tampo), (-45.0, 560.0));
    assert!(s.painel_das_portas_de_correr(c).unwrap().avisos.is_empty());
    // A ordem inversa: com a porta já por fora, o gaveteiro entra.
    let (mut s, m, c) = com_roupeiro();
    s.trocar_montagem(c, MontagemCorrer::Externa).unwrap();
    gaveteiro_no_vao_4(&mut s, m).unwrap();
    assert_eq!(folhas_geradas(&s, m), 2);
    assert_eq!(y_da_peca(&s, m, Papel::FrenteGaveta), (0.0, 18.0));
    assert!(s.painel_das_portas_de_correr(c).unwrap().avisos.is_empty());
}

/// I2 da revisão (sonda E1): a edição que faz as folhas sumirem é recusada mesmo quando já havia
/// outra pendência de medida na folha 0 (aqui, o aviso de vão raso de um trilho largo demais): a
/// pendência nova tem o mesmo código e a mesma folha, mas é outra frase.
#[test]
fn edicao_que_faz_as_folhas_sumirem_e_recusada_mesmo_com_outra_pendencia_na_folha_0() {
    // O catálogo muda por fora da sessão (um trilho largo demais): o móvel já nasce com o aviso.
    let (s, m, c) = com_roupeiro();
    let mut p = s.projeto().clone();
    let trilho = folhas(&s, m).trilho.unwrap();
    p.transacao("trilho largo", |tx| {
        tx.alterar(trilho, |i| {
            if let RegraFuracao::Trilho(t) = &mut i.regra {
                t.largura = mm(500.0);
                t.distancia_entre_planos = mm(22.0);
            }
        })
        .map(drop)
    })
    .unwrap();
    chapas::recalcular_movel(&mut p, m, &mut chapas::IdsAleatorios).unwrap();
    let mut s = Sessao::com_projeto(p);
    let avisos = s.painel_das_portas_de_correr(c).unwrap().avisos;
    assert!(
        avisos.iter().any(|a| a.contains("raso")),
        "o aviso que já existia: {avisos:?}"
    );
    assert_eq!(folhas_geradas(&s, m), 2);
    let antes = s.projeto().clone();
    let passos_antes = passos(&s);
    // Uma largura fixa que deixa a outra folha estreita demais.
    let e = s.largura_da_folha(c, 0, "1750").unwrap_err();
    assert!(matches!(&e, ErroEdicao::PortasDeCorrer(_)), "{e}");
    assert_eq!(s.projeto(), &antes);
    assert_eq!(passos(&s), passos_antes);
    assert_eq!(folhas_geradas(&s, m), 2);
}

/// A mesma recusa por fora com o gaveteiro (sem nenhuma pendência de antes).
#[test]
fn largura_que_faz_as_folhas_sumirem_e_recusada_por_fora_com_gaveteiro() {
    let (mut s, m, c) = com_roupeiro();
    s.trocar_montagem(c, MontagemCorrer::Externa).unwrap();
    gaveteiro_no_vao_4(&mut s, m).unwrap();
    let antes = s.projeto().clone();
    assert!(s.largura_da_folha(c, 0, "1750").is_err());
    assert_eq!(s.projeto(), &antes);
    assert_eq!(folhas_geradas(&s, m), 2);
}

/// O roupeiro com a frente de correr só na parte esquerda (vão 3), em lugar da que cobria tudo.
/// Devolve a frente de correr nova.
fn correr_so_na_esquerda(s: &mut Sessao, m: Id<Movel>) -> CorrerRef {
    s.editar_movel(m, EdicaoDoMovel::RemoverFrente { no: 2 })
        .unwrap();
    s.editar_movel(
        m,
        EdicaoDoMovel::AdicionarFrente {
            cobre: vec![3],
            tipo: TipoFrente::Correr,
            dobradica: None,
            puxador: None,
        },
    )
    .unwrap();
    let no = s
        .projeto()
        .obter(m)
        .unwrap()
        .receita
        .as_ref()
        .unwrap()
        .trechos
        .iter()
        .flat_map(|t| t.frentes.iter())
        .find(|f| f.tipo == TipoFrente::Correr)
        .map(|f| f.no)
        .expect("a frente de correr nova");
    CorrerRef {
        movel: m,
        frente: no,
    }
}

fn porta_de_abrir_no_vao_4(s: &mut Sessao, m: Id<Movel>) -> Result<(), ErroEdicao> {
    let dobradica = catalogo_item(s, "DOB-35");
    s.editar_movel(
        m,
        EdicaoDoMovel::AdicionarFrente {
            cobre: vec![4],
            tipo: TipoFrente::Porta {
                lado: modelo::LadoPorta::Esquerda,
            },
            dobradica: Some(dobradica),
            puxador: None,
        },
    )
    .map(drop)
}

/// B1 da revisão: por fora, uma porta de abrir sobreposta num vão vizinho bateria no tampo e na
/// base avançados. A troca para por fora é recusada com a frase, e nada muda.
#[test]
fn trocar_para_por_fora_com_porta_de_abrir_no_vao_vizinho_e_recusado() {
    let (mut s, m, _) = com_roupeiro();
    let c = correr_so_na_esquerda(&mut s, m);
    porta_de_abrir_no_vao_4(&mut s, m).unwrap();
    assert_eq!(folhas_geradas(&s, m), 2);
    let antes = s.projeto().clone();
    let passos_antes = passos(&s);
    let e = s.trocar_montagem(c, MontagemCorrer::Externa).unwrap_err();
    assert!(
        matches!(&e, ErroEdicao::PortasDeCorrer(t) if t.contains("avança o tampo e a base")),
        "{e}"
    );
    assert_eq!(s.projeto(), &antes);
    assert_eq!(passos(&s), passos_antes);
}

/// B1 da revisão, na ordem inversa: com a porta já por fora, a porta de abrir no vão vizinho é
/// recusada (antes era aceita, e o tampo atravessava a porta).
#[test]
fn pondo_porta_de_abrir_no_vao_vizinho_de_uma_porta_por_fora_e_recusado() {
    let (mut s, m, _) = com_roupeiro();
    let c = correr_so_na_esquerda(&mut s, m);
    s.trocar_montagem(c, MontagemCorrer::Externa).unwrap();
    let antes = s.projeto().clone();
    let passos_antes = passos(&s);
    let e = porta_de_abrir_no_vao_4(&mut s, m).unwrap_err();
    assert!(
        matches!(&e, ErroEdicao::PortasDeCorrer(t) if t.contains("avança o tampo e a base")),
        "{e}"
    );
    assert_eq!(s.projeto(), &antes);
    assert_eq!(passos(&s), passos_antes);
    assert_eq!(folhas_geradas(&s, m), 2);
}

#[test]
fn trocar_a_montagem_exige_a_frente() {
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

/// Uma porta de abrir `Total` com a dobradiça dada.
fn porta_total(no: u32, cobre: Vec<u32>, dobradica: Id<ItemFerragem>) -> Frente {
    Frente {
        ligacao: None,
        no,
        cobre,
        tipo: TipoFrente::Porta {
            lado: LadoPorta::Esquerda,
        },
        sobreposicao: Sobreposicao::Total,
        dobradica: Some(dobradica),
        puxador: None,
        pistao: None,
        correr: None,
    }
}

/// A coluna da direita (vão 4) dividida em cima (vão 7) e embaixo (vão 8).
fn dividir_a_direita(movel: &mut Movel) {
    let r = movel.receita.as_mut().unwrap();
    let vazio = |no| Vao {
        no,
        conteudo: Conteudo::Livre(vec![]),
    };
    if let Conteudo::Dividido { partes, .. } = &mut r.trechos[0].interior.conteudo {
        partes[1].vao.conteudo = Conteudo::Dividido {
            sentido: Sentido::Horizontal,
            partes: vec![
                Parte::nova(Tamanho::Proporcao(1), vazio(7)),
                Parte::nova(Tamanho::Proporcao(1), vazio(8)),
            ],
        };
    }
}

/// Sessão com a frente de correr por fora só na coluna da esquerda (vão 3) e uma porta de abrir
/// `Total` em cada metade da coluna da direita (nós 6 e 9): o estado em que a pendência "bate
/// neles" lista duas frentes (o editor não leva até ele por edições, só um arquivo ou o padrão do
/// móvel; ver `trocar_o_tipo_com_montagem_padrao_por_fora_deixa_duas_portas_batendo`).
fn por_fora_com_duas_portas_batendo() -> (Sessao, Id<Movel>, CorrerRef) {
    let mut s = Sessao::nova();
    let m = s.inserir_movel_de_partida(&pedido(), &catalogo()).unwrap();
    let dobradica = catalogo_item(&mut s, "DOB-35");
    let mut p = s.projeto().clone();
    p.transacao("duas portas", |tx| {
        tx.alterar(m, |mv: &mut Movel| {
            dividir_a_direita(mv);
            let r = mv.receita.as_mut().unwrap();
            let t = &mut r.trechos[0];
            t.frentes[0].cobre = vec![3];
            t.frentes[0].correr.as_mut().unwrap().montagem = MontagemCorrer::Externa;
            t.frentes.push(porta_total(6, vec![7], dobradica));
            t.frentes.push(porta_total(9, vec![8], dobradica));
            r.proximo_no = 10;
        })
        .map(drop)
    })
    .unwrap();
    (
        Sessao::com_projeto(p),
        m,
        CorrerRef {
            movel: m,
            frente: 2,
        },
    )
}

fn avisos(s: &mut Sessao, c: CorrerRef) -> Vec<String> {
    s.painel_das_portas_de_correr(c).unwrap().avisos
}

/// I2-novo (sondas E3 e E6): com duas portas batendo no tampo avançado, deixar uma delas embutida
/// ou tirá-la é melhora, e não pendência nova: a edição é aceita e sobra só a pendência da outra;
/// corrigir as duas deixa as folhas saírem.
#[test]
fn consertar_uma_de_duas_portas_que_batem_no_tampo_avancado_e_aceito() {
    let (mut s, _, c) = por_fora_com_duas_portas_batendo();
    let a = avisos(&mut s, c);
    assert_eq!(a.len(), 2, "{a:?}");
    assert!(a.iter().any(|x| x.contains("a frente do nó 6 bate neles")));
    assert!(a.iter().any(|x| x.contains("a frente do nó 9 bate neles")));

    // Deixar a frente 9 embutida, depois a 6.
    let (mut s, m, c) = por_fora_com_duas_portas_batendo();
    s.editar_movel(
        m,
        EdicaoDoMovel::Frente {
            no: 9,
            alteracao: AlteracaoDeFrente::Sobreposicao(Sobreposicao::Embutida),
        },
    )
    .expect("embutir uma das duas conserta metade");
    let a = avisos(&mut s, c);
    assert_eq!(a.len(), 1, "{a:?}");
    assert!(a[0].contains("a frente do nó 6 bate neles"), "{a:?}");
    assert_eq!(folhas_geradas(&s, m), 0);
    s.editar_movel(
        m,
        EdicaoDoMovel::Frente {
            no: 6,
            alteracao: AlteracaoDeFrente::Sobreposicao(Sobreposicao::Embutida),
        },
    )
    .expect("embutir a outra");
    assert!(avisos(&mut s, c).is_empty());
    assert_eq!(folhas_geradas(&s, m), 2);
    assert_eq!(y_da_peca(&s, m, Papel::Tampo), (-45.0, 560.0));

    // Tirar a frente 9.
    let (mut s, m, c) = por_fora_com_duas_portas_batendo();
    s.editar_movel(m, EdicaoDoMovel::RemoverFrente { no: 9 })
        .expect("tirar uma das duas conserta metade");
    let a = avisos(&mut s, c);
    assert_eq!(a.len(), 1, "{a:?}");
    assert!(a[0].contains("a frente do nó 6 bate neles"), "{a:?}");
}

/// I2-novo (sonda E6): o estado das duas portas batendo nasce pela tela: o padrão do móvel
/// com montagem por fora, a porta da coluna 3 trocada para correr (o aviso fica, porque a frente
/// nasceu com a edição). Depois, embutir uma das portas é aceito, e trocar para por dentro
/// resolve de vez.
#[test]
fn trocar_o_tipo_com_montagem_padrao_por_fora_deixa_duas_portas_batendo() {
    let mut s = Sessao::nova();
    let m = s.inserir_movel_de_partida(&pedido(), &catalogo()).unwrap();
    let dobradica = catalogo_item(&mut s, "DOB-35");
    let mut p = s.projeto().clone();
    p.transacao("estado", |tx| {
        tx.alterar(m, |mv: &mut Movel| {
            dividir_a_direita(mv);
            let r = mv.receita.as_mut().unwrap();
            r.padrao.correr.montagem_padrao = MontagemCorrer::Externa;
            let t = &mut r.trechos[0];
            t.frentes.clear();
            t.frentes.push(porta_total(2, vec![3], dobradica));
            t.frentes.push(porta_total(6, vec![7], dobradica));
            t.frentes.push(porta_total(9, vec![8], dobradica));
            r.proximo_no = 10;
        })
        .map(drop)
    })
    .unwrap();
    let mut s = Sessao::com_projeto(p);
    s.editar_movel(
        m,
        EdicaoDoMovel::Frente {
            no: 2,
            alteracao: AlteracaoDeFrente::Tipo(TipoFrente::Correr),
        },
    )
    .expect("a frente que nasce de correr fica só com aviso");
    let c = CorrerRef {
        movel: m,
        frente: 2,
    };
    assert_eq!(avisos(&mut s, c).len(), 2, "{:?}", avisos(&mut s, c));
    s.editar_movel(
        m,
        EdicaoDoMovel::Frente {
            no: 9,
            alteracao: AlteracaoDeFrente::Sobreposicao(Sobreposicao::Embutida),
        },
    )
    .expect("embutir uma das duas");
    assert_eq!(avisos(&mut s, c).len(), 1);
    let r = s.trocar_montagem(c, MontagemCorrer::Interna).unwrap();
    assert!(r.mudou);
    assert!(avisos(&mut s, c).is_empty());
    assert_eq!(folhas_geradas(&s, m), 2);
}

/// I1-novo (sonda E5): com as duas frentes de correr por fora, lado a lado, o gaveteiro no vão de
/// uma delas é aceito (as frentes de gaveta ficam embutidas pela frente dele) e nada fica com aviso.
#[test]
fn gaveteiro_no_vao_de_uma_de_duas_portas_por_fora_e_aceito() {
    let mut s = Sessao::nova();
    let m = s.inserir_movel_de_partida(&pedido(), &catalogo()).unwrap();
    let mut p = s.projeto().clone();
    p.transacao("duas por fora", |tx| {
        tx.alterar(m, |mv: &mut Movel| {
            let r = mv.receita.as_mut().unwrap();
            let t = &mut r.trechos[0];
            t.frentes[0].cobre = vec![3];
            t.frentes[0].correr.as_mut().unwrap().montagem = MontagemCorrer::Externa;
            let mut f2 = t.frentes[0].clone();
            f2.no = 6;
            f2.cobre = vec![4];
            t.frentes.push(f2);
            r.proximo_no = 7;
        })
        .map(drop)
    })
    .unwrap();
    let mut s = Sessao::com_projeto(p);
    gaveteiro_no_vao_4(&mut s, m).expect("o gaveteiro no vão da frente 6");
    assert_eq!(folhas_geradas(&s, m), 4);
    assert_eq!(y_da_peca(&s, m, Papel::FrenteGaveta), (0.0, 18.0));
    assert_eq!(y_da_peca(&s, m, Papel::Tampo), (-45.0, 560.0));
    for frente in [2, 6] {
        let a = avisos(&mut s, CorrerRef { movel: m, frente });
        assert!(a.is_empty(), "frente {frente}: {a:?}");
    }
}

// ------------------------------------------- portas de correr na vista 3D (abrir, ocultar)

/// As folhas de correr da cena da vista: (id, mínimo, máximo) de cada uma, na ordem da cena.
fn folhas_na_vista(s: &mut Sessao) -> Vec<(u32, [f64; 3], [f64; 3])> {
    let cena = s.cena();
    cena.objetos
        .iter()
        .filter(|o| match o.referencia {
            vista3d::ReferenciaObjeto::Chapa { chapa, .. } => s
                .projeto()
                .obter(chapa)
                .and_then(|c| c.chave())
                .is_some_and(|k| k.papel == Papel::PortaCorrer),
            _ => false,
        })
        .map(|o| (o.id, o.caixa.min, o.caixa.max))
        .collect()
}

/// O roupeiro de correr com a edição aberta (a vista 3D fica isolada nele).
fn na_edicao_do_roupeiro() -> (Sessao, Id<Movel>, CorrerRef) {
    let (mut s, m, c) = com_roupeiro();
    assert!(s.selecionar_folhas_da_correr(c));
    assert!(s.entrar_na_edicao_do_movel());
    (s, m, c)
}

#[test]
fn vista_abrir_move_so_as_folhas_em_x_e_fechar_volta() {
    let (mut s, _m, _c) = na_edicao_do_roupeiro();
    let fechadas = folhas_na_vista(&mut s);
    assert_eq!(fechadas.len(), 2);
    let projeto_antes = s.projeto().clone();
    let passos_antes = passos(&s);

    s.alternar_portas_de_correr_abertas();
    let abertas = folhas_na_vista(&mut s);
    assert_eq!(abertas.len(), 2);
    for (a, b) in fechadas.iter().zip(&abertas) {
        assert_eq!(a.0, b.0, "as folhas mantêm o id na vista");
        // Só anda em X: Y e Z ficam como estavam.
        assert_eq!(a.1[1..], b.1[1..]);
        assert_eq!(a.2[1..], b.2[1..]);
    }
    assert!(
        fechadas.iter().zip(&abertas).any(|(a, b)| a.1[0] != b.1[0]),
        "abrir tem de mover alguma folha"
    );
    // Só a vista: nada no projeto, nada no desfazer.
    assert_eq!(*s.projeto(), projeto_antes);
    assert_eq!(passos(&s), passos_antes);

    s.alternar_portas_de_correr_abertas();
    assert_eq!(folhas_na_vista(&mut s), fechadas, "fechar volta ao lugar");
}

#[test]
fn vista_ocultar_tira_as_folhas_da_cena_e_nao_mexe_no_projeto() {
    let (mut s, _m, _c) = na_edicao_do_roupeiro();
    let total_antes = s.cena().objetos.len();
    let projeto_antes = s.projeto().clone();
    let passos_antes = passos(&s);

    s.alternar_portas_de_correr_ocultas();
    assert!(folhas_na_vista(&mut s).is_empty());
    // As duas folhas e os dois puxadores desenhados (eles seguem a folha): quatro objetos.
    assert_eq!(
        s.cena().objetos.len(),
        total_antes - 4,
        "as duas folhas e os puxadores delas saem"
    );
    assert_eq!(*s.projeto(), projeto_antes);
    assert_eq!(passos(&s), passos_antes);

    s.alternar_portas_de_correr_ocultas();
    assert_eq!(folhas_na_vista(&mut s).len(), 2);
    assert_eq!(s.cena().objetos.len(), total_antes);
}

#[test]
fn vista_ocultas_e_abertas_juntas_nao_quebram_a_cena() {
    let (mut s, _m, _c) = na_edicao_do_roupeiro();
    s.alternar_portas_de_correr_abertas();
    s.alternar_portas_de_correr_ocultas();
    assert!(folhas_na_vista(&mut s).is_empty());
    assert!(
        !s.cena().objetos.is_empty(),
        "o resto do móvel continua na vista"
    );
}

#[test]
fn vista_das_portas_volta_ao_normal_ao_sair_e_entrar_de_novo() {
    let (mut s, m, c) = na_edicao_do_roupeiro();
    let fechadas = folhas_na_vista(&mut s);
    s.alternar_portas_de_correr_abertas();
    s.alternar_portas_de_correr_ocultas();
    s.sair_da_edicao_do_movel();
    assert!(s.selecionar_folhas_da_correr(c));
    assert!(s.entrar_na_edicao_do_movel());
    assert_eq!(s.edicao_do_movel().map(|e| e.movel()), Some(m));
    assert!(!s.edicao_do_movel().unwrap().portas_de_correr_abertas());
    assert!(!s.edicao_do_movel().unwrap().portas_de_correr_ocultas());
    assert_eq!(folhas_na_vista(&mut s), fechadas);
}

fn eh_ferragem_do_movel(o: &vista3d::ObjetoVista, movel: Id<Movel>) -> bool {
    matches!(o.referencia, ReferenciaObjeto::FerragemDesenhada { movel: m, .. } if m == movel)
}

/// Se o objeto é uma ferragem desenhada do móvel que uma folha de correr carrega: a portadora dele
/// é uma chapa com a chave `PortaCorrer`. O trilho (carregado pelo tampo) e as ferragens internas
/// (sem portadora) ficam de fora. Não depende do nome do item do catálogo.
fn carregada_por_folha(p: &Projeto, o: &vista3d::ObjetoVista, movel: Id<Movel>) -> bool {
    eh_ferragem_do_movel(o, movel)
        && o.portadora
            .and_then(|c| p.obter(c))
            .is_some_and(|c| c.chave().is_some_and(|k| k.papel == Papel::PortaCorrer))
}

/// Quantos puxadores (ferragem desenhada que uma folha carrega) o móvel tem na cena.
fn puxadores_desenhados(s: &Sessao, cena: &CenaVista, movel: Id<Movel>) -> usize {
    cena.objetos
        .iter()
        .filter(|o| carregada_por_folha(s.projeto(), o, movel))
        .count()
}

#[test]
fn puxador_desenhado_do_roupeiro_esta_na_obra_e_na_vista_isolada() {
    let (mut s, m, _c) = com_roupeiro();
    let obra = s.cena_da_obra();
    assert!(
        puxadores_desenhados(&s, &obra, m) > 0,
        "o puxador aparece na obra"
    );
    let (mut s, m, _c) = na_edicao_do_roupeiro();
    let obra = s.cena_da_obra();
    assert!(
        puxadores_desenhados(&s, &obra, m) > 0,
        "a obra inteira segue com ele"
    );
    let isolada = s.cena();
    assert!(
        puxadores_desenhados(&s, &isolada, m) > 0,
        "a vista isolada também"
    );
}

#[test]
fn vista_abrir_leva_o_puxador_desenhado_junto_com_a_folha() {
    let (mut s, m, _c) = na_edicao_do_roupeiro();
    let antes = s.cena();
    s.alternar_portas_de_correr_abertas();
    let depois = s.cena();
    let puxadores: Vec<_> = antes
        .objetos
        .iter()
        .filter(|o| carregada_por_folha(s.projeto(), o, m))
        .collect();
    assert!(!puxadores.is_empty(), "o roupeiro tem puxador desenhado");
    // Uma folha que já cobre o vão não anda (ver `posicoes_abertas`): o puxador dela também não.
    let mut folhas_que_andaram = 0;
    for puxador in puxadores {
        let folha_id = puxador
            .portadora
            .expect("o puxador segue uma folha de correr");
        let folha = antes
            .objetos
            .iter()
            .find(|o| matches!(o.referencia, ReferenciaObjeto::Chapa { chapa, .. } if chapa == folha_id))
            .expect("a folha está na cena");
        let folha_depois = depois.objetos.iter().find(|o| o.id == folha.id).unwrap();
        let puxador_depois = depois.objetos.iter().find(|o| o.id == puxador.id).unwrap();
        let anda_folha = folha_depois.caixa.min[0] - folha.caixa.min[0];
        let anda_puxador = puxador_depois.caixa.min[0] - puxador.caixa.min[0];
        assert!(
            (anda_folha - anda_puxador).abs() < 1e-6,
            "o puxador anda com a folha: {anda_folha} e {anda_puxador}"
        );
        if anda_folha.abs() > 1.0 {
            folhas_que_andaram += 1;
        }
    }
    assert!(folhas_que_andaram > 0, "ao menos uma folha anda ao abrir");
}

#[test]
fn vista_ocultar_tira_o_puxador_desenhado_junto_com_as_folhas() {
    let (mut s, m, _c) = na_edicao_do_roupeiro();
    let isolada = s.cena();
    assert!(puxadores_desenhados(&s, &isolada, m) > 0);
    s.alternar_portas_de_correr_ocultas();
    let isolada = s.cena();
    assert_eq!(puxadores_desenhados(&s, &isolada, m), 0);
    // A obra inteira não muda: o projeto segue com o puxador.
    let obra = s.cena_da_obra();
    assert!(puxadores_desenhados(&s, &obra, m) > 0);
}

#[test]
fn portas_de_correr_abertas_num_piso_elevado_andam_como_no_terreo() {
    // I2: o roupeiro sem nível cai no nível mais baixo. Com o único nível do projeto a 2800 mm, a
    // cena da obra põe o móvel 2800 mm acima, e as folhas abertas andam o mesmo que no térreo.
    let (mut s, m, _) = com_roupeiro();
    let fechado_no_terreo = editor::portas_na_vista::aplicar(
        s.cena_da_obra().so_do_movel(m),
        s.projeto(),
        m,
        false,
        false,
    );
    let aberto_no_terreo = editor::portas_na_vista::aplicar(
        s.cena_da_obra().so_do_movel(m),
        s.projeto(),
        m,
        true,
        false,
    );
    s.criar_nivel(editor::DadosDeNivel {
        nome: "Piso 1".into(),
        elevacao: 2800.0,
        pe_direito: 2700.0,
    })
    .expect("nível");
    let aberto_no_piso = editor::portas_na_vista::aplicar(
        s.cena_da_obra().so_do_movel(m),
        s.projeto(),
        m,
        true,
        false,
    );
    assert_eq!(aberto_no_terreo.objetos.len(), aberto_no_piso.objetos.len());
    // Abrir de fato mexe em alguma folha (senão o teste não diz nada).
    let abriu = fechado_no_terreo
        .objetos
        .iter()
        .zip(&aberto_no_terreo.objetos)
        .any(|(f, a)| (f.caixa.min[0] - a.caixa.min[0]).abs() > 1.0);
    assert!(abriu, "nenhuma folha andou ao abrir");
    for (a, b) in aberto_no_terreo.objetos.iter().zip(&aberto_no_piso.objetos) {
        assert_eq!(a.id, b.id);
        for k in 0..2 {
            assert!(
                (a.caixa.min[k] - b.caixa.min[k]).abs() < 1e-6
                    && (a.caixa.max[k] - b.caixa.max[k]).abs() < 1e-6,
                "{}: planta mudou no eixo {k}",
                a.nome
            );
        }
        assert!(
            (b.caixa.min[2] - a.caixa.min[2] - 2800.0).abs() < 1e-6,
            "{}: a base não subiu os 2800 mm",
            a.nome
        );
    }
}
