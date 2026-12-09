//! Dividir vãos largos (F2c-3): o botão do painel divide só os vãos que geram prateleira com vão
//! grande (CH011) ou porta larga (CH013), com as frentes e as prateleiras do motor, e desfaz num
//! passo. Os valores em mm são os da especificação (calculados à mão).

use catalogo::CatalogoDaEmpresa;
use editor::{
    AlteracaoDeFrente, EdicaoDoMovel, ErroEdicao, PedidoDeInsercao, PontoDePartida, Sessao,
    VaoLargo, vaos_largos,
};
use modelo::{
    Chapa, Conteudo, Frente, Id, Item, ItemFerragem, LadoPorta, Material, Medida, Movel, Papel,
    Parte, Projeto, Receita, RegraFuracao, Sentido, Tamanho, TipoFrente, TipoMaterial, Vao,
};

fn mm(v: f64) -> Medida {
    Medida::de_mm(v).unwrap()
}

fn chapa_mdf(codigo: &str, nome: &str, espessura_mm: i32, veio: bool) -> Material {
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
            chapa_mdf("MDF-B18", "MDF Branco 18", 18, false),
            chapa_mdf("MDF-B06", "MDF Branco 6", 6, false),
            chapa_mdf("MDF-M18", "MDF Madeirado 18", 18, true),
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
            item("TRILHO-2", RegraFuracao::trilho()),
            item("ROLDANA", RegraFuracao::sem_usinagem()),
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
        trilho: Some("TRILHO-2".into()),
        ligacao: None,
        ferragem_de_canto: None,
        roldanas: Some("ROLDANA".into()),
        larguras: [None; 3],
    }
}

/// Um móvel com as larguras dadas (A, B e C; `None` = as de fábrica).
fn inserido(partida: PontoDePartida, larguras: [Option<Medida>; 3]) -> (Sessao, Id<Movel>) {
    let mut s = Sessao::nova();
    let c = catalogo();
    let mut p = pedido(partida);
    p.larguras = larguras;
    let m = s.inserir_movel_de_partida(&p, &c).unwrap();
    (s, m)
}

fn receita_de(s: &Sessao, m: Id<Movel>) -> Receita {
    s.projeto().obter(m).unwrap().receita.clone().unwrap()
}

/// Os achados da verificação de fabricação que citam o móvel.
fn achados_de(s: &Sessao, m: Id<Movel>) -> Vec<chapas::Achado> {
    chapas::verificar(s.projeto())
        .into_iter()
        .filter(|a| a.movel == Some(m))
        .collect()
}

/// Os avisos de vão (prateleira com vão grande e porta larga) do móvel.
fn avisos_de_vao(s: &Sessao, m: Id<Movel>) -> Vec<chapas::verificacao::Codigo> {
    use chapas::verificacao::Codigo;
    achados_de(s, m)
        .into_iter()
        .map(|a| a.codigo)
        .filter(|c| matches!(c, Codigo::PrateleiraComVaoGrande | Codigo::PortaLarga))
        .collect()
}

/// Os números das pendências do motor (um recálculo, que é um passo de histórico).
fn pendencias_do_motor(s: &mut Sessao, m: Id<Movel>) -> usize {
    s.editar_movel(m, EdicaoDoMovel::Recalcular)
        .unwrap()
        .pendencias()
        .len()
}

/// A medida em X ou Y, a maior (a largura de uma porta ou de uma prateleira), em mm.
fn maior_extensao_xy(c: &Chapa) -> f64 {
    let caixa = chapas::geometria::caixa_envolvente(c).unwrap();
    let x = caixa.max[0].mm() - caixa.min[0].mm();
    let y = caixa.max[1].mm() - caixa.min[1].mm();
    x.max(y)
}

fn assert_mm(obtido: f64, esperado: f64, qual: &str) {
    assert!(
        (obtido - esperado).abs() < 0.05,
        "{qual}: o motor deu {obtido:.2} mm, a especificação diz {esperado:.1} mm"
    );
}

/// Acha o vão de nó `no` no interior (qualquer nível).
fn vao_de(v: &Vao, no: u32) -> Option<&Vao> {
    if v.no == no {
        return Some(v);
    }
    match &v.conteudo {
        Conteudo::Livre(_) => None,
        Conteudo::Dividido { partes, .. } => partes.iter().find_map(|p| vao_de(&p.vao, no)),
    }
}

fn partes_de(v: &Vao) -> &[Parte] {
    match &v.conteudo {
        Conteudo::Dividido { partes, .. } => partes,
        Conteudo::Livre(_) => &[],
    }
}

fn itens_de(v: &Vao) -> &[Item] {
    match &v.conteudo {
        Conteudo::Livre(itens) => itens,
        Conteudo::Dividido { .. } => &[],
    }
}

fn nos_das_partes(v: &Vao) -> Vec<u32> {
    partes_de(v).iter().map(|p| p.vao.no).collect()
}

fn nos_dos_itens(v: &Vao) -> Vec<u32> {
    itens_de(v).iter().map(Item::no).collect()
}

fn frentes_do_trecho(r: &Receita, trecho: usize) -> Vec<Frente> {
    r.trechos[trecho].frentes.clone()
}

fn lados_das_portas(fs: &[Frente]) -> Vec<LadoPorta> {
    fs.iter()
        .map(|f| match f.tipo {
            TipoFrente::Porta { lado } => lado,
            outro => panic!("devia ser porta única, é {outro:?}"),
        })
        .collect()
}

/// O que todo teste que divide confere (§5): um passo de histórico, sem pendência do motor a
/// mais que antes (contadas por `Recalcular`), projeto válido, sem aviso de vão (salvo
/// `porta_larga_pode_ficar`), e `desfazer` (um passo só) devolve o projeto de antes do clique.
/// Termina com o projeto dividido de novo (`refazer`), para o teste seguir conferindo.
fn dividir_e_conferir(s: &mut Sessao, m: Id<Movel>, porta_larga_pode_ficar: bool) {
    let pendencias_antes = pendencias_do_motor(s, m);
    let antes: Projeto = s.projeto().clone();
    let passos_antes = s.historico().passos_desfazer();

    let r = s.editar_movel(m, EdicaoDoMovel::DividirVaosLargos).unwrap();
    assert!(r.pendencias().is_empty(), "{:?}", r.pendencias());
    assert_eq!(
        s.historico().passos_desfazer(),
        passos_antes + 1,
        "um passo só de desfazer"
    );
    assert!(
        s.mensagem().starts_with("Dividir vãos largos de"),
        "{}",
        s.mensagem()
    );
    let dividido: Projeto = s.projeto().clone();

    let avisos = avisos_de_vao(s, m);
    assert!(
        !avisos.contains(&chapas::verificacao::Codigo::PrateleiraComVaoGrande),
        "{avisos:?}"
    );
    if !porta_larga_pode_ficar {
        assert!(avisos.is_empty(), "{avisos:?}");
    }
    assert!(s.projeto().validar().is_ok(), "{:?}", s.projeto().validar());

    assert!(s.desfazer().is_some());
    assert!(
        s.projeto() == &antes,
        "desfazer devolve o projeto igual ao de antes do clique"
    );
    assert!(s.refazer().is_some());
    assert!(s.projeto() == &dividido, "refazer devolve o dividido");
    assert_eq!(pendencias_do_motor(s, m), pendencias_antes);
}

#[test]
fn balcao_reto_1800_divide_em_dois_vaos_com_par_de_portas() {
    let (mut s, m) = inserido(PontoDePartida::Balcao, [Some(mm(1800.0)), None, None]);
    assert_eq!(
        vaos_largos(s.projeto(), m),
        vec![VaoLargo { trecho: 0, no: 0 }]
    );
    assert_eq!(s.parametros_do_movel(m).unwrap().vaos_largos, 1);
    let antes = receita_de(&s, m);
    let frente_antiga = antes.trechos[0].frentes[0].clone();

    dividir_e_conferir(&mut s, m, false);

    let r = receita_de(&s, m);
    let raiz = &r.trechos[0].interior;
    assert_eq!(raiz.no, 0);
    assert!(matches!(
        raiz.conteudo,
        Conteudo::Dividido {
            sentido: Sentido::Vertical,
            ..
        }
    ));
    assert_eq!(nos_das_partes(raiz), vec![3, 5]);
    assert!(
        partes_de(raiz)
            .iter()
            .all(|p| p.tamanho == Tamanho::Proporcao(1))
    );
    assert_eq!(nos_dos_itens(vao_de(raiz, 3).unwrap()), vec![4]);
    assert_eq!(nos_dos_itens(vao_de(raiz, 5).unwrap()), vec![6]);
    for no in [3, 5] {
        match itens_de(vao_de(raiz, no).unwrap())[0] {
            Item::PrateleirasRegulaveis { quantidade, .. } => assert_eq!(quantidade, 1),
            ref outro => panic!("{outro:?}"),
        }
    }
    let frentes = frentes_do_trecho(&r, 0);
    assert_eq!(frentes.iter().map(|f| f.no).collect::<Vec<_>>(), vec![7, 8]);
    assert_eq!(frentes[0].cobre, vec![3]);
    assert_eq!(frentes[1].cobre, vec![5]);
    for f in &frentes {
        assert_eq!(f.tipo, TipoFrente::ParDePortas);
        assert_eq!(f.dobradica, frente_antiga.dobradica);
        assert_eq!(f.puxador, frente_antiga.puxador);
    }
    assert_eq!(r.proximo_no, 9);

    let chapas_do_movel: Vec<&Chapa> = s.projeto().chapas_do_movel(m).map(|(_, c)| c).collect();
    let portas: Vec<f64> = chapas_do_movel
        .iter()
        .filter(|c| c.papel == Papel::Porta)
        .map(|c| maior_extensao_xy(c))
        .collect();
    assert_eq!(portas.len(), 4, "{portas:?}");
    for p in &portas {
        assert_mm(*p, 447.0, "porta do par");
    }
    let prateleiras: Vec<f64> = chapas_do_movel
        .iter()
        .filter(|c| c.papel == Papel::PrateleiraRegulavel)
        .map(|c| maior_extensao_xy(c))
        .collect();
    assert_eq!(prateleiras.len(), 2, "{prateleiras:?}");
    for p in &prateleiras {
        assert_mm(*p, 871.0, "prateleira");
    }
    let divisorias = chapas_do_movel
        .iter()
        .filter(|c| c.papel == Papel::Divisoria)
        .count();
    assert_eq!(divisorias, 1, "uma divisória entre as duas partes");
    assert!(vaos_largos(s.projeto(), m).is_empty());
}

#[test]
fn torre_reta_900_so_a_porta_larga_vira_par_sem_divisoria() {
    let (mut s, m) = inserido(PontoDePartida::Torre, [Some(mm(900.0)), None, None]);
    assert_eq!(
        vaos_largos(s.projeto(), m),
        vec![VaoLargo { trecho: 0, no: 0 }]
    );
    dividir_e_conferir(&mut s, m, false);

    let r = receita_de(&s, m);
    let raiz = &r.trechos[0].interior;
    assert!(
        matches!(raiz.conteudo, Conteudo::Livre(_)),
        "o vão fica inteiro"
    );
    assert!(matches!(
        itens_de(raiz)[0],
        Item::PrateleirasRegulaveis { quantidade: 4, .. }
    ));
    let frentes = frentes_do_trecho(&r, 0);
    assert_eq!(frentes.len(), 1);
    assert_eq!(frentes[0].no, 2);
    assert_eq!(frentes[0].tipo, TipoFrente::ParDePortas);
    assert_eq!(frentes[0].cobre, vec![0]);
    assert_eq!(r.proximo_no, 3);
    let portas: Vec<f64> = s
        .projeto()
        .chapas_do_movel(m)
        .map(|(_, c)| c)
        .filter(|c| c.papel == Papel::Porta)
        .map(maior_extensao_xy)
        .collect();
    assert_eq!(portas.len(), 2, "{portas:?}");
    for p in &portas {
        assert_mm(*p, 447.0, "folha do par");
    }
    assert!(
        !s.projeto()
            .chapas_do_movel(m)
            .any(|(_, c)| c.papel == Papel::Divisoria)
    );
}

#[test]
fn torre_reta_1300_divide_em_tres_com_portas_unicas() {
    let (mut s, m) = inserido(PontoDePartida::Torre, [Some(mm(1300.0)), None, None]);
    dividir_e_conferir(&mut s, m, false);

    let r = receita_de(&s, m);
    let raiz = &r.trechos[0].interior;
    assert_eq!(nos_das_partes(raiz), vec![3, 5, 7]);
    assert_eq!(nos_dos_itens(vao_de(raiz, 3).unwrap()), vec![4]);
    assert_eq!(nos_dos_itens(vao_de(raiz, 5).unwrap()), vec![6]);
    assert_eq!(nos_dos_itens(vao_de(raiz, 7).unwrap()), vec![8]);
    for no in [3, 5, 7] {
        match itens_de(vao_de(raiz, no).unwrap())[0] {
            Item::PrateleirasRegulaveis { quantidade, .. } => assert_eq!(quantidade, 4),
            ref outro => panic!("{outro:?}"),
        }
    }
    let frentes = frentes_do_trecho(&r, 0);
    assert_eq!(
        frentes.iter().map(|f| f.no).collect::<Vec<_>>(),
        vec![9, 10, 11]
    );
    assert_eq!(
        lados_das_portas(&frentes),
        vec![LadoPorta::Esquerda, LadoPorta::Direita, LadoPorta::Direita]
    );
    assert_eq!(r.proximo_no, 12);

    let chapas_do_movel: Vec<&Chapa> = s.projeto().chapas_do_movel(m).map(|(_, c)| c).collect();
    // Na ordem das frentes (9, 10, 11). Os valores são os do motor, com as sobreposições das
    // portas (a conta à mão da especificação, ≈ 433 / 424 / 433, não as incluía).
    let mut portas: Vec<(u32, f64)> = chapas_do_movel
        .iter()
        .filter(|c| c.papel == Papel::Porta)
        .map(|c| (c.chave().unwrap().no, maior_extensao_xy(c)))
        .collect();
    portas.sort_by_key(|(no, _)| *no);
    assert_eq!(
        portas.iter().map(|(no, _)| *no).collect::<Vec<_>>(),
        vec![9, 10, 11]
    );
    for ((_, p), esperado) in portas.iter().zip([433.3, 424.3, 433.4]) {
        assert_mm(*p, esperado, "porta da torre 1300");
        assert!(*p <= 600.0 + 1e-6);
    }
    let prateleiras: Vec<f64> = chapas_do_movel
        .iter()
        .filter(|c| c.papel == Papel::PrateleiraRegulavel)
        .map(|c| maior_extensao_xy(c))
        .collect();
    assert_eq!(prateleiras.len(), 12, "{prateleiras:?}");
    assert!(
        prateleiras.iter().all(|p| *p <= 1000.0 + 1e-6),
        "{prateleiras:?}"
    );
}

#[test]
fn sem_vao_largo_recusa_com_frase_e_nao_muda_nada() {
    let casos = [
        ("Balcão de fábrica", PontoDePartida::Balcao),
        ("Roupeiro em U de fábrica", PontoDePartida::RoupeiroEmU),
        (
            "Roupeiro de correr de fábrica",
            PontoDePartida::RoupeiroDeCorrer,
        ),
    ];
    for (qual, partida) in casos {
        let (mut s, m) = inserido(partida, [None; 3]);
        assert_eq!(s.parametros_do_movel(m).unwrap().vaos_largos, 0, "{qual}");
        let antes = s.projeto().clone();
        let passos = s.historico().passos_desfazer();
        let erro = s
            .editar_movel(m, EdicaoDoMovel::DividirVaosLargos)
            .unwrap_err();
        assert!(matches!(erro, ErroEdicao::SemAlvo(_)), "{qual}: {erro:?}");
        assert!(s.projeto() == &antes, "{qual}");
        assert_eq!(s.historico().passos_desfazer(), passos, "{qual}");
    }
}

#[test]
fn l_so_divide_o_trecho_com_vao_largo() {
    let (mut s, m) = inserido(PontoDePartida::BalcaoEmL, [Some(mm(1800.0)), None, None]);
    let antes = receita_de(&s, m);
    let largos = vaos_largos(s.projeto(), m);
    assert_eq!(largos.len(), 1, "{largos:?}");
    assert_eq!(largos[0].trecho, 0);
    let vao_b = antes.trechos[1].clone();
    let raiz_a = antes.trechos[0].interior.clone();
    let proporcao = partes_de(&raiz_a)
        .iter()
        .find(|p| matches!(p.tamanho, Tamanho::Proporcao(_)))
        .unwrap()
        .vao
        .no;
    assert_eq!(largos[0].no, proporcao);

    dividir_e_conferir(&mut s, m, false);

    let r = receita_de(&s, m);
    assert!(r.trechos[1] == vao_b, "o trecho B fica igual");
    let raiz_depois = &r.trechos[0].interior;
    assert_eq!(nos_das_partes(raiz_depois), nos_das_partes(&raiz_a));
    let tamanhos = |v: &Vao| partes_de(v).iter().map(|p| p.tamanho).collect::<Vec<_>>();
    assert_eq!(tamanhos(raiz_depois), tamanhos(&raiz_a));
    let fixa_antes = partes_de(&raiz_a)
        .iter()
        .find(|p| matches!(p.tamanho, Tamanho::Fixo(_)))
        .unwrap();
    let fixa_depois = partes_de(raiz_depois)
        .iter()
        .find(|p| matches!(p.tamanho, Tamanho::Fixo(_)))
        .unwrap();
    assert!(fixa_antes == fixa_depois, "a parte cega fica igual");

    let dividida = vao_de(raiz_depois, proporcao).unwrap();
    assert_eq!(partes_de(dividida).len(), 3);
    let frentes = frentes_do_trecho(&r, 0);
    assert_eq!(
        lados_das_portas(&frentes),
        vec![LadoPorta::Esquerda, LadoPorta::Direita, LadoPorta::Direita]
    );
    for p in &frentes {
        assert_eq!(p.cobre.len(), 1);
    }
    for parte in partes_de(dividida) {
        match itens_de(&parte.vao) {
            [Item::PrateleirasRegulaveis { quantidade, .. }] => assert_eq!(*quantidade, 1),
            outro => panic!("a parte devia ter 1 item de prateleiras: {outro:?}"),
        }
    }
    let portas: Vec<f64> = s
        .projeto()
        .chapas_do_movel(m)
        .map(|(_, c)| c)
        .filter(|c| c.papel == Papel::Porta && c.chave().is_some_and(|k| k.trecho == 0))
        .map(maior_extensao_xy)
        .collect();
    assert_eq!(portas.len(), 3, "{portas:?}");
    assert!(portas.iter().all(|p| *p <= 600.0 + 1e-6), "{portas:?}");
}

#[test]
fn vao_com_gaveteiro_vizinho_nao_conta_e_o_outro_e_dividido() {
    let (mut s, m) = inserido(PontoDePartida::BalcaoMisto, [Some(mm(2400.0)), None, None]);
    let antes = receita_de(&s, m);
    assert_eq!(
        vaos_largos(s.projeto(), m),
        vec![VaoLargo { trecho: 0, no: 3 }]
    );
    let gaveteiro_antes = vao_de(&antes.trechos[0].interior, 4).unwrap().clone();

    dividir_e_conferir(&mut s, m, false);

    let r = receita_de(&s, m);
    let vao3 = vao_de(&r.trechos[0].interior, 3).unwrap();
    assert_eq!(nos_das_partes(vao3), vec![6, 8, 10]);
    assert_eq!(nos_dos_itens(vao_de(vao3, 6).unwrap()), vec![7]);
    assert_eq!(nos_dos_itens(vao_de(vao3, 8).unwrap()), vec![9]);
    assert_eq!(nos_dos_itens(vao_de(vao3, 10).unwrap()), vec![11]);
    let frentes = frentes_do_trecho(&r, 0);
    assert_eq!(
        frentes
            .iter()
            .filter(|f| f.no >= 12)
            .map(|f| f.no)
            .collect::<Vec<_>>(),
        vec![12, 13, 14]
    );
    assert_eq!(
        lados_das_portas(&frentes[frentes.len() - 3..]),
        vec![LadoPorta::Esquerda, LadoPorta::Direita, LadoPorta::Direita]
    );
    assert_eq!(r.proximo_no, 15);
    assert!(vao_de(&r.trechos[0].interior, 4).unwrap() == &gaveteiro_antes);
}

#[test]
fn clicar_duas_vezes_recusa_na_segunda() {
    let (mut s, m) = inserido(PontoDePartida::Balcao, [Some(mm(1800.0)), None, None]);
    s.editar_movel(m, EdicaoDoMovel::DividirVaosLargos).unwrap();
    assert!(vaos_largos(s.projeto(), m).is_empty());
    let antes = s.projeto().clone();
    let passos = s.historico().passos_desfazer();
    let erro = s
        .editar_movel(m, EdicaoDoMovel::DividirVaosLargos)
        .unwrap_err();
    assert!(matches!(erro, ErroEdicao::SemAlvo(_)), "{erro:?}");
    assert!(s.projeto() == &antes);
    assert_eq!(s.historico().passos_desfazer(), passos);
}

#[test]
fn vao_ja_dividido_a_mao_e_frente_sobre_o_vao_inteiro_nao_ganha_frente() {
    let (mut s, m) = inserido(PontoDePartida::Balcao, [Some(mm(2400.0)), None, None]);
    s.editar_movel(
        m,
        EdicaoDoMovel::DividirVao {
            no: 0,
            sentido: Sentido::Vertical,
            partes: 2,
        },
    )
    .unwrap();
    assert_eq!(
        vaos_largos(s.projeto(), m),
        vec![VaoLargo { trecho: 0, no: 3 }]
    );
    let frente_antes = frentes_do_trecho(&receita_de(&s, m), 0);
    assert_eq!(frente_antes[0].cobre, vec![0]);

    dividir_e_conferir(&mut s, m, true);

    let r = receita_de(&s, m);
    let vao3 = vao_de(&r.trechos[0].interior, 3).unwrap();
    assert_eq!(nos_das_partes(vao3), vec![5, 7]);
    assert_eq!(nos_dos_itens(vao_de(vao3, 5).unwrap()), vec![6]);
    assert_eq!(nos_dos_itens(vao_de(vao3, 7).unwrap()), vec![8]);
    assert_eq!(
        frentes_do_trecho(&r, 0),
        frente_antes,
        "nenhuma frente nova; a 2 igual"
    );
    assert_eq!(r.proximo_no, 9);
    assert!(vaos_largos(s.projeto(), m).is_empty());
    let avisos = avisos_de_vao(&s, m);
    assert!(
        avisos.contains(&chapas::verificacao::Codigo::PortaLarga),
        "a porta que cobre o vão dividido continua: {avisos:?}"
    );
    assert!(!avisos.contains(&chapas::verificacao::Codigo::PrateleiraComVaoGrande));
}

#[test]
fn lote_recusa_o_botao() {
    let (mut s, m) = inserido(PontoDePartida::Balcao, [Some(mm(1800.0)), None, None]);
    let antes = s.projeto().clone();
    let erro = s
        .editar_movel(
            m,
            EdicaoDoMovel::Lote(vec![EdicaoDoMovel::DividirVaosLargos]),
        )
        .unwrap_err();
    assert_eq!(erro, ErroEdicao::LoteSoDeVaos { posicao: 1 });
    assert!(s.projeto() == &antes);
}

/// O vão largo que o móvel tem, quando ele é o único (confere o número real).
fn unico_vao_largo(s: &Sessao, m: Id<Movel>) -> VaoLargo {
    let largos = vaos_largos(s.projeto(), m);
    assert_eq!(largos.len(), 1, "{largos:?}");
    largos[0]
}

#[test]
fn l_com_so_o_trecho_b_largo_divide_o_b_e_o_a_fica_igual() {
    let (mut s, m) = inserido(PontoDePartida::BalcaoEmL, [None, Some(mm(1800.0)), None]);
    let antes = receita_de(&s, m);
    assert_eq!(
        vaos_largos(s.projeto(), m),
        vec![VaoLargo { trecho: 1, no: 6 }]
    );
    assert_eq!(unico_vao_largo(&s, m).trecho, 1);

    dividir_e_conferir(&mut s, m, false);

    let r = receita_de(&s, m);
    assert!(r.trechos[0] == antes.trechos[0], "o trecho A fica igual");
    assert!(
        vaos_largos(s.projeto(), m).is_empty(),
        "nenhum vão largo sobra no B"
    );
}

#[test]
fn parte_cega_larga_nao_conta_como_vao_largo() {
    // A parte cega (Fixo) do trecho que passa no canto: a prateleira dela fica com 1100 mm, e o
    // aviso CH011 aparece. O botão não a conta: nada a dividir.
    let (mut s, m) = inserido(PontoDePartida::BalcaoEmL, [Some(mm(1500.0)), None, None]);
    let cega = partes_de(&receita_de(&s, m).trechos[0].interior)
        .iter()
        .find(|p| matches!(p.tamanho, Tamanho::Fixo(_)))
        .unwrap()
        .vao
        .no;
    s.editar_movel(
        m,
        EdicaoDoMovel::TamanhoDaParte {
            no: cega,
            tamanho: Tamanho::Fixo(mm(1100.0)),
        },
    )
    .unwrap();
    assert!(
        avisos_de_vao(&s, m).contains(&chapas::verificacao::Codigo::PrateleiraComVaoGrande),
        "o aviso existe"
    );
    assert!(vaos_largos(s.projeto(), m).is_empty());
    let antes = s.projeto().clone();
    let passos = s.historico().passos_desfazer();
    let erro = s
        .editar_movel(m, EdicaoDoMovel::DividirVaosLargos)
        .unwrap_err();
    assert!(matches!(erro, ErroEdicao::SemAlvo(_)), "{erro:?}");
    assert!(s.projeto() == &antes);
    assert_eq!(s.historico().passos_desfazer(), passos);
}

#[test]
fn medida_igual_ao_limite_nao_e_larga() {
    // Balcão 1038: a prateleira de 18 mm tem 1000 mm, o vão máximo (1039 já passa).
    let (mut s, m) = inserido(PontoDePartida::Balcao, [Some(mm(1038.0)), None, None]);
    assert!(vaos_largos(s.projeto(), m).is_empty());
    assert!(avisos_de_vao(&s, m).is_empty());
    let erro = s
        .editar_movel(m, EdicaoDoMovel::DividirVaosLargos)
        .unwrap_err();
    assert!(matches!(erro, ErroEdicao::SemAlvo(_)), "{erro:?}");
    let (s_controle, m_controle) = inserido(PontoDePartida::Balcao, [Some(mm(1039.0)), None, None]);
    assert_eq!(
        vaos_largos(s_controle.projeto(), m_controle),
        vec![VaoLargo { trecho: 0, no: 0 }]
    );

    // Torre 603: a porta fica em 600 mm, a largura máxima da porta (604 já passa).
    let (s, m) = inserido(PontoDePartida::Torre, [Some(mm(603.0)), None, None]);
    assert!(vaos_largos(s.projeto(), m).is_empty());
    assert!(avisos_de_vao(&s, m).is_empty());
    let (s_controle, m_controle) = inserido(PontoDePartida::Torre, [Some(mm(604.0)), None, None]);
    assert_eq!(
        vaos_largos(s_controle.projeto(), m_controle),
        vec![VaoLargo { trecho: 0, no: 0 }]
    );
}

#[test]
fn porta_larga_que_cobre_dois_vaos_nao_conta() {
    let (mut s, m) = inserido(PontoDePartida::Torre, [Some(mm(1300.0)), None, None]);
    s.editar_movel(
        m,
        EdicaoDoMovel::DividirVao {
            no: 0,
            sentido: Sentido::Vertical,
            partes: 2,
        },
    )
    .unwrap();
    s.editar_movel(m, EdicaoDoMovel::RemoverFrente { no: 2 })
        .unwrap();
    let nos = nos_das_partes(&receita_de(&s, m).trechos[0].interior);
    assert_eq!(nos.len(), 2);
    s.editar_movel(
        m,
        EdicaoDoMovel::AdicionarFrente {
            cobre: nos,
            tipo: TipoFrente::Porta {
                lado: LadoPorta::Esquerda,
            },
            dobradica: None,
            puxador: None,
        },
    )
    .unwrap();
    assert!(
        avisos_de_vao(&s, m).contains(&chapas::verificacao::Codigo::PortaLarga),
        "a porta larga existe"
    );
    assert!(vaos_largos(s.projeto(), m).is_empty());
    let erro = s
        .editar_movel(m, EdicaoDoMovel::DividirVaosLargos)
        .unwrap_err();
    assert!(matches!(erro, ErroEdicao::SemAlvo(_)), "{erro:?}");
}

#[test]
fn frente_de_correr_sobre_vao_largo_nao_conta() {
    let (mut s, m) = inserido(PontoDePartida::Torre, [Some(mm(900.0)), None, None]);
    assert_eq!(
        vaos_largos(s.projeto(), m),
        vec![VaoLargo { trecho: 0, no: 0 }]
    );
    s.editar_movel(
        m,
        EdicaoDoMovel::Frente {
            no: 2,
            alteracao: AlteracaoDeFrente::Tipo(TipoFrente::Correr),
        },
    )
    .unwrap();
    assert!(
        receita_de(&s, m).trechos[0].frentes[0].tipo == TipoFrente::Correr,
        "a frente virou de correr"
    );
    assert!(vaos_largos(s.projeto(), m).is_empty());
    assert!(avisos_de_vao(&s, m).is_empty());
    let erro = s
        .editar_movel(m, EdicaoDoMovel::DividirVaosLargos)
        .unwrap_err();
    assert!(matches!(erro, ErroEdicao::SemAlvo(_)), "{erro:?}");
}
