//! O painel do gaveteiro (PR D): as medidas de construção das gavetas gravadas na receita, um
//! passo de desfazer por ação, e o que a sessão recusa.

use catalogo::CatalogoDaEmpresa;
use editor::{
    EdicaoDoMovel, ErroEdicao, GaveteiroRef, MaterialDaGaveta, MedidaDoGaveteiro, ModoSelecao,
    PedidoDeInsercao, PontoDePartida, QualSobrescrita, Sessao,
};
use modelo::{
    ConstrucaoDoGaveteiro, Id, ItemFerragem, Material, Medida, Movel, Papel,
    RegraCorredicaTelescopica, RegraFuracao, TipoMaterial,
};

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
            item("PIS-80", RegraFuracao::pistao()),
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
        pistao: Some("PIS-80".into()),
        corredica: Some("COR-45".into()),
        trilho: None,
        ligacao: None,
        ferragem_de_canto: None,
        roldanas: None,
        larguras: [None; 3],
    }
}

fn mm(v: f64) -> Medida {
    Medida::de_mm(v).unwrap()
}

/// Uma sessão com um gaveteiro de 3 gavetas (o item é o nó 1) e a referência a ele.
fn com_gaveteiro() -> (Sessao, Id<Movel>, GaveteiroRef) {
    let mut s = Sessao::nova();
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Gaveteiro), &catalogo())
        .unwrap();
    (s, m, GaveteiroRef { movel: m, item: 1 })
}

fn construcao(s: &Sessao, m: Id<Movel>) -> ConstrucaoDoGaveteiro {
    let r = s.projeto().obter(m).unwrap().receita.clone().unwrap();
    // O gaveteiro de partida fica no vão livre do trecho.
    let modelo::Conteudo::Livre(itens) = &r.trechos[0].interior.conteudo else {
        panic!("o vão não é livre");
    };
    itens
        .iter()
        .find_map(|i| match i {
            modelo::Item::Gaveteiro { construcao, .. } => Some(*construcao),
            _ => None,
        })
        .unwrap()
}

fn passos(s: &Sessao) -> usize {
    s.historico().passos_desfazer()
}

fn material(s: &Sessao, nome: &str) -> Id<Material> {
    s.projeto()
        .materiais()
        .iter()
        .find(|(_, m)| m.nome == nome)
        .map(|(id, _)| id)
        .unwrap()
}

#[test]
fn painel_mostra_o_padrao_do_movel_as_medidas_das_caixas_e_a_corredica() {
    let (mut s, m, g) = com_gaveteiro();
    let p = s.painel_do_gaveteiro(g).unwrap();
    assert_eq!((p.movel, p.item, p.trecho, p.quantidade), (m, 1, 0, 3));
    assert_eq!(p.titulo, "Gaveteiro de 3 gavetas, vão 0");
    assert_eq!(p.campos.len(), MedidaDoGaveteiro::TODAS.len());
    for c in &p.campos {
        assert!(!c.sobrescrito, "{c:?}");
        assert_eq!(c.valor_efetivo, c.valor_do_padrao, "{c:?}");
    }
    assert!(!p.tem_sobrescrita);
    assert!(p.avisos.is_empty(), "{:?}", p.avisos);
    assert_eq!(p.gavetas.len(), 3);
    assert!(p.gavetas.iter().all(Option::is_some));
    assert!(p.corredica_comprimento.is_some());
    for mat in &p.materiais_da_gaveta {
        assert!(!mat.sobrescrito);
        assert_eq!(mat.efetivo, mat.do_padrao);
    }
    // O fundo é de 6 mm e a lateral de 18, como os materiais do trecho.
    let e = p.gavetas[0].unwrap();
    assert_eq!(e.espessura_lateral, mm(18.0));
    assert_eq!(e.espessura_fundo, mm(6.0));
    // Só chapas na lista de materiais, em ordem de nome.
    assert!(p.materiais.iter().all(|x| x.espessura_mm.is_some()));
    assert!(p.materiais.windows(2).all(|w| w[0].nome <= w[1].nome));
}

#[test]
fn campo_sobrescreve_muda_a_peca_desfaz_e_refaz() {
    let (mut s, m, g) = com_gaveteiro();
    let antes = s.painel_do_gaveteiro(g).unwrap();
    let padrao = antes
        .campos
        .iter()
        .find(|c| c.qual == MedidaDoGaveteiro::RecuoBaixo)
        .unwrap()
        .valor_do_padrao;
    let n = passos(&s);
    let novo = padrao + mm(10.0);
    let r = s
        .aplicar_campo_do_gaveteiro(g, MedidaDoGaveteiro::RecuoBaixo, &format!("{}", novo.mm()))
        .unwrap();
    assert!(r.mudou);
    assert!(r.resultado.pendencias().is_empty());
    assert_eq!(passos(&s), n + 1);
    assert_eq!(construcao(&s, m).recuo_baixo, Some(novo));
    s.projeto().validar().unwrap();

    let depois = s.painel_do_gaveteiro(g).unwrap();
    let campo = depois
        .campos
        .iter()
        .find(|c| c.qual == MedidaDoGaveteiro::RecuoBaixo)
        .unwrap();
    assert!(campo.sobrescrito);
    assert_eq!(campo.valor_efetivo, novo);
    assert_eq!(campo.valor_do_padrao, padrao);
    assert!(depois.tem_sobrescrita);
    // A caixa da gaveta começa 10 mm mais acima: a lateral fica 10 mm mais baixa.
    let h = |p: &editor::PainelDoGaveteiro| p.gavetas[0].unwrap().altura_lateral;
    assert_eq!(h(&depois), h(&antes) - mm(10.0));
    assert!(s.mensagem().starts_with("Mudar medidas da gaveta em"));

    s.desfazer().unwrap();
    assert!(construcao(&s, m).vazia());
    assert_eq!(s.painel_do_gaveteiro(g).unwrap(), antes);
    s.refazer().unwrap();
    assert_eq!(construcao(&s, m).recuo_baixo, Some(novo));
    assert_eq!(s.painel_do_gaveteiro(g).unwrap(), depois);
}

#[test]
fn valor_igual_ao_padrao_nao_grava_e_volta_a_seguir_o_padrao() {
    let (mut s, m, g) = com_gaveteiro();
    let padrao = s
        .painel_do_gaveteiro(g)
        .unwrap()
        .campos
        .iter()
        .find(|c| c.qual == MedidaDoGaveteiro::FolgaDoVao)
        .unwrap()
        .valor_do_padrao;
    let texto = format!("{}", padrao.mm());
    // Já está assim: nada gravado, nenhum passo.
    let n = passos(&s);
    let r = s
        .aplicar_campo_do_gaveteiro(g, MedidaDoGaveteiro::FolgaDoVao, &texto)
        .unwrap();
    assert!(!r.mudou);
    assert_eq!(passos(&s), n);
    // Sobrescreve e volta ao valor do padrão: a sobrescrita some.
    s.aplicar_campo_do_gaveteiro(g, MedidaDoGaveteiro::FolgaDoVao, "9")
        .unwrap();
    assert_eq!(construcao(&s, m).folga_vao, Some(mm(9.0)));
    s.aplicar_campo_do_gaveteiro(g, MedidaDoGaveteiro::FolgaDoVao, &texto)
        .unwrap();
    assert!(construcao(&s, m).vazia());
    assert_eq!(passos(&s), n + 2);
}

#[test]
fn texto_que_nao_vale_e_recusado_com_frase_e_sem_mexer_no_projeto() {
    let (mut s, m, g) = com_gaveteiro();
    let n = passos(&s);
    let versao = s.versao_do_projeto();
    for (campo, texto, trecho) in [
        (MedidaDoGaveteiro::RecuoCima, "-3", "negativo"),
        (MedidaDoGaveteiro::AlturaMinima, "0", "maior que zero"),
        (MedidaDoGaveteiro::RecuoFrontal, "1,5m", "passa do máximo"),
    ] {
        let e = s.aplicar_campo_do_gaveteiro(g, campo, texto).unwrap_err();
        assert!(matches!(e, ErroEdicao::ConstrucaoInvalida(_)), "{e:?}");
        assert!(e.to_string().contains(trecho), "{e}");
        assert!(s.mensagem().contains(trecho), "{}", s.mensagem());
    }
    for texto in ["abc", ""] {
        let e = s
            .aplicar_campo_do_gaveteiro(g, MedidaDoGaveteiro::RecuoCima, texto)
            .unwrap_err();
        assert!(matches!(e, ErroEdicao::MedidaDigitada(_)), "{e:?}");
    }
    assert_eq!(passos(&s), n);
    assert_eq!(s.versao_do_projeto(), versao);
    assert!(construcao(&s, m).vazia());
    // O zero vale nos recuos.
    s.aplicar_campo_do_gaveteiro(g, MedidaDoGaveteiro::RecuoCima, "0")
        .unwrap();
    assert_eq!(construcao(&s, m).recuo_cima, Some(Medida::ZERO));
}

#[test]
fn medida_que_faria_a_gaveta_deixar_de_sair_e_recusada() {
    let (mut s, m, g) = com_gaveteiro();
    let n = passos(&s);
    // Nenhuma caixa de gaveta chega a 500 mm de altura.
    let e = s
        .aplicar_campo_do_gaveteiro(g, MedidaDoGaveteiro::AlturaMinima, "500")
        .unwrap_err();
    assert!(matches!(e, ErroEdicao::GaveteiroNaoCabe(_)), "{e:?}");
    // Nem corrediça cabe com a caixa 900 mm para trás.
    let e = s
        .aplicar_campo_do_gaveteiro(g, MedidaDoGaveteiro::RecuoFrontal, "900")
        .unwrap_err();
    assert!(matches!(e, ErroEdicao::GaveteiroNaoCabe(_)), "{e:?}");
    assert!(
        s.mensagem().contains("Não foi possível"),
        "{}",
        s.mensagem()
    );
    assert_eq!(passos(&s), n);
    assert!(construcao(&s, m).vazia());
    assert!(s.painel_do_gaveteiro(g).unwrap().avisos.is_empty());
}

#[test]
fn recuo_frontal_encurta_a_caixa() {
    let (mut s, _m, g) = com_gaveteiro();
    let antes = s.painel_do_gaveteiro(g).unwrap();
    s.aplicar_campo_do_gaveteiro(g, MedidaDoGaveteiro::RecuoFrontal, "50")
        .unwrap();
    let depois = s.painel_do_gaveteiro(g).unwrap();
    let comprimento = |p: &editor::PainelDoGaveteiro| p.gavetas[0].unwrap().comprimento;
    assert!(comprimento(&depois) < comprimento(&antes));
    assert!(depois.corredica_comprimento <= antes.corredica_comprimento);
    assert!(depois.avisos.is_empty());
}

#[test]
fn material_do_fundo_muda_a_espessura_e_o_do_trecho_tira_a_sobrescrita() {
    let (mut s, m, g) = com_gaveteiro();
    let grosso = material(&s, "MDF Branco 18");
    let n = passos(&s);
    s.trocar_material_da_gaveta(g, MaterialDaGaveta::Fundo, grosso)
        .unwrap();
    assert_eq!(passos(&s), n + 1);
    assert_eq!(construcao(&s, m).material_fundo, Some(grosso));
    let p = s.painel_do_gaveteiro(g).unwrap();
    assert_eq!(p.gavetas[0].unwrap().espessura_fundo, mm(18.0));
    let [caixa, fundo] = &p.materiais_da_gaveta;
    assert!(!caixa.sobrescrito);
    assert!(fundo.sobrescrito);
    assert_eq!(fundo.efetivo.id, grosso);
    assert_ne!(fundo.do_padrao.id, grosso);
    // O material do trecho (o do padrão) volta a seguir o padrão.
    s.trocar_material_da_gaveta(g, MaterialDaGaveta::Fundo, fundo.do_padrao.id)
        .unwrap();
    assert!(construcao(&s, m).vazia());
    assert_eq!(
        s.painel_do_gaveteiro(g).unwrap().gavetas[0]
            .unwrap()
            .espessura_fundo,
        mm(6.0)
    );
}

#[test]
fn material_que_nao_e_chapa_ou_nao_existe_e_recusado() {
    let (mut s, m, g) = com_gaveteiro();
    let fita = material(&s, "Fita branca");
    let n = passos(&s);
    let e = s
        .trocar_material_da_gaveta(g, MaterialDaGaveta::Caixa, fita)
        .unwrap_err();
    assert!(matches!(e, ErroEdicao::ConstrucaoInvalida(_)), "{e:?}");
    assert!(e.to_string().contains("precisa ser uma chapa"), "{e}");
    let e = s
        .trocar_material_da_gaveta(g, MaterialDaGaveta::Caixa, Id::de_uuid(modelo::Uuid::nil()))
        .unwrap_err();
    assert!(matches!(e, ErroEdicao::ConstrucaoInvalida(_)), "{e:?}");
    assert_eq!(passos(&s), n);
    assert!(construcao(&s, m).vazia());
}

#[test]
fn voltar_ao_padrao_tira_um_campo_ou_tudo_num_passo() {
    let (mut s, m, g) = com_gaveteiro();
    s.aplicar_campo_do_gaveteiro(g, MedidaDoGaveteiro::RecuoCima, "30")
        .unwrap();
    s.aplicar_campo_do_gaveteiro(g, MedidaDoGaveteiro::FolgaEntreFrentes, "5")
        .unwrap();
    s.trocar_material_da_gaveta(g, MaterialDaGaveta::Fundo, material(&s, "MDF Branco 18"))
        .unwrap();
    let n = passos(&s);
    s.voltar_ao_padrao_do_gaveteiro(
        g,
        Some(QualSobrescrita::Medida(MedidaDoGaveteiro::RecuoCima)),
    )
    .unwrap();
    let c = construcao(&s, m);
    assert_eq!(c.recuo_cima, None);
    assert_eq!(c.folga_entre_frentes, Some(mm(5.0)));
    assert!(c.material_fundo.is_some());
    assert_eq!(passos(&s), n + 1);
    // Sem nada para tirar: não grava.
    let r = s
        .voltar_ao_padrao_do_gaveteiro(
            g,
            Some(QualSobrescrita::Medida(MedidaDoGaveteiro::RecuoCima)),
        )
        .unwrap();
    assert!(!r.mudou);
    assert_eq!(passos(&s), n + 1);
    // Tudo de uma vez.
    s.voltar_ao_padrao_do_gaveteiro(g, None).unwrap();
    assert!(construcao(&s, m).vazia());
    assert_eq!(passos(&s), n + 2);
    assert!(!s.painel_do_gaveteiro(g).unwrap().tem_sobrescrita);
    // E desfaz de uma vez também.
    s.desfazer().unwrap();
    assert_eq!(construcao(&s, m).folga_entre_frentes, Some(mm(5.0)));
}

#[test]
fn gaveteiro_da_selecao_so_com_pecas_de_um_gaveteiro() {
    let (mut s, m, g) = com_gaveteiro();
    let de = |s: &Sessao, papel: Papel| -> Vec<Id<modelo::Chapa>> {
        s.projeto()
            .chapas_do_movel(m)
            .filter(|(_, c)| c.papel == papel)
            .map(|(id, _)| id)
            .collect()
    };
    let lateral = de(&s, Papel::LateralGaveta)[0];
    let frente = de(&s, Papel::FrenteGaveta)[0];
    let fundo = de(&s, Papel::Fundo)[0];
    assert_eq!(s.gaveteiro_da_chapa(lateral), Some(g));
    assert_eq!(s.gaveteiro_da_chapa(frente), Some(g));
    assert_eq!(s.gaveteiro_da_chapa(fundo), None);
    s.selecionar_chapas(m, &[lateral, frente], ModoSelecao::Substituir);
    assert_eq!(s.gaveteiro_da_selecao(), Some(g));
    // Uma peça que não é de gaveta fecha o painel.
    s.selecionar_chapas(m, &[lateral, fundo], ModoSelecao::Substituir);
    assert_eq!(s.gaveteiro_da_selecao(), None);
    s.selecionar_chapas(m, &[fundo], ModoSelecao::Substituir);
    assert_eq!(s.gaveteiro_da_selecao(), None);
}

#[test]
fn gaveteiro_que_sumiu_ou_movel_livre_nao_tem_painel() {
    let (mut s, m, g) = com_gaveteiro();
    let fora = GaveteiroRef { movel: m, item: 99 };
    assert!(s.painel_do_gaveteiro(fora).is_none());
    let e = s
        .aplicar_campo_do_gaveteiro(fora, MedidaDoGaveteiro::RecuoCima, "10")
        .unwrap_err();
    assert_eq!(e, ErroEdicao::ItemInexistente(99));
    s.editar_movel(m, EdicaoDoMovel::RemoverItem { no: 1 })
        .unwrap();
    assert!(s.painel_do_gaveteiro(g).is_none());
}

#[test]
fn edicao_direta_confere_a_construcao_e_nao_entra_em_lote() {
    let (mut s, m, _g) = com_gaveteiro();
    let ruim = ConstrucaoDoGaveteiro {
        folga_vao: Some(mm(-1.0)),
        ..Default::default()
    };
    let e = s
        .editar_movel(
            m,
            EdicaoDoMovel::ConstrucaoDoGaveteiro {
                item: 1,
                construcao: ruim,
            },
        )
        .unwrap_err();
    assert!(matches!(e, ErroEdicao::ConstrucaoInvalida(_)), "{e:?}");
    let boa = ConstrucaoDoGaveteiro {
        folga_vao: Some(mm(8.0)),
        ..Default::default()
    };
    let e = s
        .editar_movel(
            m,
            EdicaoDoMovel::Lote(vec![EdicaoDoMovel::ConstrucaoDoGaveteiro {
                item: 1,
                construcao: boa,
            }]),
        )
        .unwrap_err();
    assert_eq!(e, ErroEdicao::LoteSoDeVaos { posicao: 1 });
    let e = s
        .editar_movel(
            m,
            EdicaoDoMovel::ConstrucaoDoGaveteiro {
                item: 7,
                construcao: boa,
            },
        )
        .unwrap_err();
    assert_eq!(e, ErroEdicao::ItemInexistente(7));
    assert!(construcao(&s, m).vazia());
}

#[test]
fn somente_leitura_recusa() {
    let (mut s, _m, g) = com_gaveteiro();
    s.definir_somente_leitura(true);
    let e = s
        .aplicar_campo_do_gaveteiro(g, MedidaDoGaveteiro::RecuoCima, "10")
        .unwrap_err();
    assert_eq!(e, ErroEdicao::SomenteLeitura);
}

// ------------------------------------------------ quantidade, corrediça e puxador

fn item_do_catalogo(s: &mut Sessao, codigo: &str, regra: RegraFuracao) -> Id<ItemFerragem> {
    let mut c = catalogo();
    c.itens.push(item(codigo, regra));
    s.trazer_item_do_catalogo(&c, codigo).unwrap()
}

fn frentes(s: &Sessao, m: Id<Movel>) -> Vec<modelo::Tamanho> {
    let r = s.projeto().obter(m).unwrap().receita.clone().unwrap();
    let modelo::Conteudo::Livre(itens) = &r.trechos[0].interior.conteudo else {
        panic!("o vão não é livre");
    };
    itens
        .iter()
        .find_map(|i| match i {
            modelo::Item::Gaveteiro { frentes, .. } => Some(frentes.clone()),
            _ => None,
        })
        .unwrap()
}

#[test]
fn quantidade_de_gavetas_vira_proporcoes_iguais_num_passo_e_desfaz() {
    let (mut s, m, g) = com_gaveteiro();
    // Uma altura própria numa frente, para ver que a quantidade nova a zera.
    let vao = s.painel_do_gaveteiro(g).unwrap().vao;
    s.editar_movel(
        m,
        EdicaoDoMovel::AlturaFrenteGaveta {
            vao,
            item: g.item,
            indice: 0,
            altura: modelo::Tamanho::Fixo(mm(200.0)),
        },
    )
    .unwrap();
    let antes = s.painel_do_gaveteiro(g).unwrap();
    assert_eq!(antes.quantidade, 3);
    let n = passos(&s);

    let r = s.mudar_quantidade_do_gaveteiro(g, 4).unwrap();
    assert!(r.mudou);
    assert_eq!(passos(&s), n + 1);
    assert_eq!(frentes(&s, m), vec![modelo::Tamanho::Proporcao(1); 4]);
    let depois = s.painel_do_gaveteiro(g).unwrap();
    assert_eq!(depois.quantidade, 4);
    assert_eq!(depois.gavetas.len(), 4);
    assert!(depois.gavetas.iter().all(Option::is_some));
    assert_eq!(depois.titulo, "Gaveteiro de 4 gavetas, vão 0");
    assert!(s.mensagem().starts_with("Mudar quantidade de gavetas em"));
    s.projeto().validar().unwrap();

    // Menos gavetas também vale; a mesma quantidade com as frentes iguais não grava.
    s.mudar_quantidade_do_gaveteiro(g, 1).unwrap();
    assert_eq!(s.painel_do_gaveteiro(g).unwrap().gavetas.len(), 1);
    let n = passos(&s);
    assert!(!s.mudar_quantidade_do_gaveteiro(g, 1).unwrap().mudou);
    assert_eq!(passos(&s), n);

    s.desfazer().unwrap();
    s.desfazer().unwrap();
    assert_eq!(s.painel_do_gaveteiro(g).unwrap(), antes);
    s.refazer().unwrap();
    assert_eq!(s.painel_do_gaveteiro(g).unwrap(), depois);
}

#[test]
fn quantidade_de_gavetas_mantem_a_construcao_e_recusa_o_que_nao_cabe() {
    let (mut s, m, g) = com_gaveteiro();
    s.aplicar_campo_do_gaveteiro(g, MedidaDoGaveteiro::RecuoBaixo, "30")
        .unwrap();
    s.mudar_quantidade_do_gaveteiro(g, 5).unwrap();
    assert_eq!(construcao(&s, m).recuo_baixo, Some(mm(30.0)));

    // Fora de 1 a 12.
    for n in [0u8, 13] {
        let e = s.mudar_quantidade_do_gaveteiro(g, n).unwrap_err();
        assert_eq!(e, ErroEdicao::GavetasInvalidas(n));
    }
    // Doze gavetas num balcão de 720 mm não cabem: a frase diz até quantas cabem.
    let (passos_antes, painel) = (passos(&s), s.painel_do_gaveteiro(g).unwrap());
    let e = s.mudar_quantidade_do_gaveteiro(g, 12).unwrap_err();
    let ErroEdicao::GaveteiroNaoCabe(frase) = e else {
        panic!("{e:?}");
    };
    assert!(frase.contains("no máximo"), "{frase}");
    assert_eq!(passos(&s), passos_antes);
    assert_eq!(s.painel_do_gaveteiro(g).unwrap(), painel);
}

#[test]
fn trocar_corredica_e_puxador_um_passo_cada_e_desfaz() {
    let (mut s, m, g) = com_gaveteiro();
    let antes = s.painel_do_gaveteiro(g).unwrap();
    let outra = item_do_catalogo(&mut s, "COR-60", RegraFuracao::corredica_telescopica());
    let n = passos(&s);
    let r = s.trocar_corredica_do_gaveteiro(g, outra).unwrap();
    assert!(r.mudou);
    assert_eq!(passos(&s), n + 1);
    assert_eq!(s.painel_do_gaveteiro(g).unwrap().corredica, outra);
    assert!(s.mensagem().starts_with("Trocar corrediça da gaveta em"));
    // A mesma corrediça não grava.
    assert!(!s.trocar_corredica_do_gaveteiro(g, outra).unwrap().mudou);
    assert_eq!(passos(&s), n + 1);

    // Puxador: trocar por outro, tirar e pôr de volta.
    let novo = item_do_catalogo(&mut s, "PUX-160", RegraFuracao::puxador());
    s.trocar_puxador_do_gaveteiro(g, Some(novo)).unwrap();
    assert_eq!(s.painel_do_gaveteiro(g).unwrap().puxador, Some(novo));
    s.trocar_puxador_do_gaveteiro(g, None).unwrap();
    assert_eq!(s.painel_do_gaveteiro(g).unwrap().puxador, None);
    assert!(!s.trocar_puxador_do_gaveteiro(g, None).unwrap().mudou);
    assert_eq!(passos(&s), n + 3);
    assert!(s.mensagem().starts_with("Trocar puxador da gaveta em"));
    s.projeto().validar().unwrap();

    for _ in 0..3 {
        s.desfazer().unwrap();
    }
    assert_eq!(s.painel_do_gaveteiro(g).unwrap(), antes);
    assert!(s.projeto().obter(m).is_some());
}

#[test]
fn corredica_e_puxador_que_nao_servem_sao_recusados_sem_mudar_nada() {
    let (mut s, _m, g) = com_gaveteiro();
    let painel = s.painel_do_gaveteiro(g).unwrap();
    let n = passos(&s);
    let puxador = painel.puxador.unwrap();
    // Um puxador no lugar da corrediça, e uma corrediça no lugar do puxador.
    let e = s.trocar_corredica_do_gaveteiro(g, puxador).unwrap_err();
    assert!(matches!(e, ErroEdicao::GaveteiroNaoCabe(_)), "{e:?}");
    let e = s
        .trocar_puxador_do_gaveteiro(g, Some(painel.corredica))
        .unwrap_err();
    assert!(matches!(e, ErroEdicao::GaveteiroNaoCabe(_)), "{e:?}");
    // Um item que não existe.
    let fantasma = Id::de_uuid(modelo::Uuid::from_u128(77));
    assert!(s.trocar_corredica_do_gaveteiro(g, fantasma).is_err());
    assert!(s.trocar_puxador_do_gaveteiro(g, Some(fantasma)).is_err());
    // Uma corrediça mínima de 900 mm não cabe numa caixa de 600 mm.
    let longa = RegraCorredicaTelescopica {
        comprimento_minimo: mm(900.0),
        comprimento_maximo: mm(900.0),
        ..RegraCorredicaTelescopica::default()
    };
    let longa = item_do_catalogo(
        &mut s,
        "COR-LONGA",
        RegraFuracao::CorredicaTelescopica(longa),
    );
    let e = s.trocar_corredica_do_gaveteiro(g, longa).unwrap_err();
    assert!(matches!(e, ErroEdicao::GaveteiroNaoCabe(_)), "{e:?}");
    assert_eq!(passos(&s), n);
    assert_eq!(s.painel_do_gaveteiro(g).unwrap(), painel);
}

#[test]
fn edicoes_novas_nao_entram_em_lote_e_somente_leitura_recusa() {
    let (mut s, m, g) = com_gaveteiro();
    let e = s
        .editar_movel(
            m,
            EdicaoDoMovel::Lote(vec![EdicaoDoMovel::QuantidadeDeGavetas {
                item: g.item,
                gavetas: 2,
            }]),
        )
        .unwrap_err();
    assert!(matches!(e, ErroEdicao::LoteSoDeVaos { .. }), "{e:?}");
    s.definir_somente_leitura(true);
    assert_eq!(
        s.mudar_quantidade_do_gaveteiro(g, 2).unwrap_err(),
        ErroEdicao::SomenteLeitura
    );
    let painel = s.painel_do_gaveteiro(g).unwrap();
    assert_eq!(
        s.trocar_puxador_do_gaveteiro(g, None).unwrap_err(),
        ErroEdicao::SomenteLeitura
    );
    assert_eq!(
        s.trocar_corredica_do_gaveteiro(g, painel.corredica)
            .unwrap_err(),
        ErroEdicao::SomenteLeitura
    );
}

// ---- Revisão do PR D: a edição que apagaria o gaveteiro é recusada (I-1), N-1, N-2, N-3 ----

/// A mesma sessão, com as frentes do gaveteiro trocadas (e as peças geradas de novo).
fn com_frentes(s: &Sessao, m: Id<Movel>, frentes: Vec<modelo::Tamanho>) -> Sessao {
    let mut p = s.projeto().clone();
    p.transacao("frentes de teste", |tx| {
        tx.alterar(m, |mv| {
            let r = mv.receita.as_mut().unwrap();
            let modelo::Conteudo::Livre(itens) = &mut r.trechos[0].interior.conteudo else {
                panic!("o vão não é livre");
            };
            for i in itens.iter_mut() {
                if let modelo::Item::Gaveteiro { frentes: f, .. } = i {
                    f.clone_from(&frentes);
                }
            }
        })
        .map(drop)
    })
    .unwrap();
    Sessao::com_projeto(p)
}

fn pecas_de(s: &Sessao, m: Id<Movel>, papel: Papel) -> usize {
    s.projeto()
        .chapas_do_movel(m)
        .filter(|(_, c)| c.chave().is_some_and(|k| k.papel == papel))
        .count()
}

/// Um gaveteiro de 3 gavetas em que a primeira (60 mm) é baixa demais para a caixa: já sai
/// sem caixa e com a pendência "medida impossível" na frente 0.
fn com_a_primeira_gaveta_sem_caixa() -> (Sessao, Id<Movel>, GaveteiroRef) {
    let (s0, m, g) = com_gaveteiro();
    let mut s = com_frentes(
        &s0,
        m,
        vec![
            modelo::Tamanho::Fixo(mm(60.0)),
            modelo::Tamanho::Proporcao(1),
            modelo::Tamanho::Proporcao(1),
        ],
    );
    // Uma edição neutra só para o móvel ser gerado de novo com essas frentes.
    s.editar_movel(
        m,
        EdicaoDoMovel::ConstrucaoDoGaveteiro {
            item: g.item,
            construcao: ConstrucaoDoGaveteiro {
                recuo_frontal: Some(mm(1.0)),
                ..Default::default()
            },
        },
    )
    .expect("edição neutra");
    assert_eq!(pecas_de(&s, m, Papel::FrenteGaveta), 3);
    assert_eq!(
        pecas_de(&s, m, Papel::FundoGaveta),
        2,
        "a primeira gaveta não tem caixa (pendência que já existia)"
    );
    (s, m, g)
}

#[test]
fn medida_que_apagaria_o_gaveteiro_e_recusada_mesmo_com_pendencia_igual_de_antes() {
    let (mut s, m, g) = com_a_primeira_gaveta_sem_caixa();
    let n = passos(&s);
    let painel = s.painel_do_gaveteiro(g).unwrap();
    // Folga de 900 mm entre as frentes (dentro do limite): "as frentes não cabem no vão" tem a
    // mesma chave da pendência que já existia, e o gaveteiro inteiro deixaria de sair.
    let e = s
        .aplicar_campo_do_gaveteiro(g, MedidaDoGaveteiro::FolgaEntreFrentes, "900")
        .unwrap_err();
    let ErroEdicao::GaveteiroNaoCabe(frase) = e else {
        panic!("{e:?}");
    };
    assert!(frase.contains("sem gerar"), "{frase}");
    assert_eq!(pecas_de(&s, m, Papel::FrenteGaveta), 3);
    assert_eq!(pecas_de(&s, m, Papel::FundoGaveta), 2);
    assert_eq!(passos(&s), n);
    assert_eq!(s.painel_do_gaveteiro(g).unwrap(), painel);
    // Uma edição que não tira peça nenhuma segue valendo, com a gaveta 0 ainda sem caixa.
    s.aplicar_campo_do_gaveteiro(g, MedidaDoGaveteiro::RecuoBaixo, "30")
        .unwrap();
    assert_eq!(pecas_de(&s, m, Papel::FundoGaveta), 2);
}

#[test]
fn corredica_e_puxador_que_apagariam_o_gaveteiro_sao_recusados_e_os_que_servem_passam() {
    let (mut s, m, g) = com_a_primeira_gaveta_sem_caixa();
    let n = passos(&s);
    let painel = s.painel_do_gaveteiro(g).unwrap();
    let longa = RegraCorredicaTelescopica {
        comprimento_minimo: mm(900.0),
        comprimento_maximo: mm(900.0),
        ..RegraCorredicaTelescopica::default()
    };
    let longa = item_do_catalogo(
        &mut s,
        "COR-LONGA",
        RegraFuracao::CorredicaTelescopica(longa),
    );
    let e = s.trocar_corredica_do_gaveteiro(g, longa).unwrap_err();
    assert!(matches!(e, ErroEdicao::GaveteiroNaoCabe(_)), "{e:?}");
    assert_eq!(pecas_de(&s, m, Papel::FundoGaveta), 2);
    assert_eq!(passos(&s), n);
    assert_eq!(s.painel_do_gaveteiro(g).unwrap(), painel);

    // Sem puxador as frentes e as caixas continuam saindo: vale.
    s.trocar_puxador_do_gaveteiro(g, None).unwrap();
    assert_eq!(pecas_de(&s, m, Papel::FrenteGaveta), 3);
    assert_eq!(pecas_de(&s, m, Papel::FundoGaveta), 2);
    // Outra corrediça que serve também.
    let outra = item_do_catalogo(&mut s, "COR-60", RegraFuracao::corredica_telescopica());
    s.trocar_corredica_do_gaveteiro(g, outra).unwrap();
    assert_eq!(pecas_de(&s, m, Papel::FundoGaveta), 2);
}

#[test]
fn quantidade_que_apagaria_o_gaveteiro_e_recusada_e_a_que_serve_passa() {
    let (mut s, m, g) = com_a_primeira_gaveta_sem_caixa();
    let n = passos(&s);
    let painel = s.painel_do_gaveteiro(g).unwrap();
    // Doze gavetas num balcão de 720 mm: o motor só gera uma pendência ("as frentes não cabem
    // no vão"), que tem a mesma chave da que já existia, mas o gaveteiro inteiro sumiria.
    let e = s.mudar_quantidade_do_gaveteiro(g, 12).unwrap_err();
    assert!(matches!(e, ErroEdicao::GaveteiroNaoCabe(_)), "{e:?}");
    assert_eq!(pecas_de(&s, m, Papel::FrenteGaveta), 3);
    assert_eq!(pecas_de(&s, m, Papel::FundoGaveta), 2);
    assert_eq!(passos(&s), n);
    assert_eq!(s.painel_do_gaveteiro(g).unwrap(), painel);
    // As frentes viram iguais: a gaveta que não tinha caixa passa a ter. Vale.
    s.mudar_quantidade_do_gaveteiro(g, 2).unwrap();
    assert_eq!(pecas_de(&s, m, Papel::FrenteGaveta), 2);
    assert_eq!(pecas_de(&s, m, Papel::FundoGaveta), 2);
}

#[test]
fn reduzir_a_quantidade_com_a_frente_de_baixo_selecionada_mantem_o_painel_no_gaveteiro() {
    let (mut s, m, g) = com_gaveteiro();
    let frente = |s: &Sessao, i: u16| {
        s.projeto()
            .chapas_do_movel(m)
            .find(|(_, c)| {
                c.chave()
                    .is_some_and(|k| k.papel == Papel::FrenteGaveta && k.indice == i)
            })
            .map(|(id, _)| id)
            .unwrap()
    };
    let de_baixo = frente(&s, 2);
    s.selecionar_chapa(m, de_baixo);
    assert_eq!(s.gaveteiro_da_selecao(), Some(g));
    s.mudar_quantidade_do_gaveteiro(g, 2).unwrap();
    assert_eq!(
        s.gaveteiro_da_selecao(),
        Some(g),
        "o painel segue no gaveteiro"
    );
    let selecionadas: Vec<_> = s.selecao().itens().collect();
    assert_eq!(selecionadas.len(), 1);
    assert_eq!(
        selecionadas[0],
        editor::Item::Chapa(frente(&s, 1)),
        "a seleção passa para a última frente que sobrou"
    );
    // Aumentar não mexe na seleção.
    s.mudar_quantidade_do_gaveteiro(g, 4).unwrap();
    assert_eq!(s.gaveteiro_da_selecao(), Some(g));
}

#[test]
fn quantidade_igual_nao_grava_e_mantem_as_alturas_personalizadas() {
    let (mut s, m, g) = com_gaveteiro();
    let vao = s.painel_do_gaveteiro(g).unwrap().vao;
    s.editar_movel(
        m,
        EdicaoDoMovel::AlturaFrenteGaveta {
            vao,
            item: g.item,
            indice: 0,
            altura: modelo::Tamanho::Fixo(mm(200.0)),
        },
    )
    .unwrap();
    let alturas = frentes(&s, m);
    assert_eq!(alturas[0], modelo::Tamanho::Fixo(mm(200.0)));
    let n = passos(&s);
    let r = s.mudar_quantidade_do_gaveteiro(g, 3).unwrap();
    assert!(!r.mudou);
    assert_eq!(passos(&s), n, "nenhum passo de desfazer");
    assert_eq!(frentes(&s, m), alturas);
}

#[test]
fn a_frase_de_no_maximo_cita_a_altura_minima_que_vale_para_o_gaveteiro() {
    let (mut s, _m, g) = com_gaveteiro();
    let frase_com = |s: &mut Sessao| {
        let ErroEdicao::GaveteiroNaoCabe(f) = s.mudar_quantidade_do_gaveteiro(g, 12).unwrap_err()
        else {
            panic!("não é GaveteiroNaoCabe");
        };
        f
    };
    let padrao = frase_com(&mut s);
    assert!(padrao.contains("pelo menos 60"), "{padrao}");
    s.aplicar_campo_do_gaveteiro(g, MedidaDoGaveteiro::AlturaMinima, "100")
        .unwrap();
    let frase = frase_com(&mut s);
    assert!(frase.contains("pelo menos 100"), "{frase}");
    assert!(!frase.contains("pelo menos 60"), "{frase}");
}
