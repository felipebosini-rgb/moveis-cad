//! O arremate contra parede e teto na sessão (motor 13): marcar e tirar um lado num passo de
//! desfazer, a folga de um lado, a sobra, o retorno e o material comuns a todos os lados marcados
//! num passo só, a recusa no lado de canto e no superior do canto diagonal com a frase do modelo
//! e o nome da peça.

use catalogo::CatalogoDaEmpresa;
use editor::peca::nome_da_peca;
use editor::{
    ErroEdicao, EstadoDoArremate, FOLGA_PADRAO_DO_ARREMATE_MM, PedidoDeInsercao, PontoDePartida,
    Sessao,
};
use modelo::{
    Chave, Id, LadoDoArremate, Material, Medida, Movel, Papel, Receita, RegraFuracao, TipoDeCanto,
    TipoMaterial,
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

fn item(codigo: &str, regra: RegraFuracao) -> modelo::ItemFerragem {
    modelo::ItemFerragem {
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

/// Um móvel inserido de uma partida, com o catálogo de teste.
fn inserido(partida: PontoDePartida) -> (Sessao, Id<Movel>) {
    let mut s = Sessao::nova();
    let c = catalogo();
    let m = s.inserir_movel_de_partida(&pedido(partida), &c).unwrap();
    (s, m)
}

fn receita(s: &Sessao, m: Id<Movel>) -> Receita {
    s.projeto().obter(m).unwrap().receita.clone().unwrap()
}

fn mm(v: f64) -> Medida {
    Medida::de_mm(v).unwrap()
}

fn passos(s: &Sessao) -> usize {
    s.historico().passos_desfazer()
}

/// A frase de recusa de uma tentativa; falha se a edição foi aceita.
fn recusa<T>(r: Result<T, ErroEdicao>) -> String {
    match r {
        Err(ErroEdicao::Arremate(m)) => m,
        Err(outro) => panic!("erro de outro tipo: {outro}"),
        Ok(_) => panic!("devia recusar"),
    }
}

fn marcado(estado: &[EstadoDoArremate; 3], lado: LadoDoArremate) -> bool {
    estado[lado.indice()].marcado
}

#[test]
fn marcar_e_tirar_um_lado_com_a_folga_padrao_e_um_passo_de_desfazer() {
    let (mut s, m) = inserido(PontoDePartida::Balcao);
    assert!(receita(&s, m).trechos[0].acabamentos.e_vazio());
    let n = passos(&s);

    let estado = s.arremates_do_trecho(m, 0).unwrap();
    assert!(estado.iter().all(|e| e.permitido && e.motivo.is_none()));

    let r = s.alternar_arremate(m, 0, LadoDoArremate::Esquerdo).unwrap();
    assert!(r.pendencias().is_empty(), "{:?}", r.pendencias());
    assert_eq!(passos(&s), n + 1);
    let a = receita(&s, m).trechos[0]
        .acabamentos
        .arremate_do_lado(LadoDoArremate::Esquerdo)
        .expect("arremate esquerdo marcado");
    assert_eq!(a.folga, mm(FOLGA_PADRAO_DO_ARREMATE_MM));
    assert_eq!((a.sobra, a.retorno, a.material), (None, None, None));
    assert!(marcado(
        &s.arremates_do_trecho(m, 0).unwrap(),
        LadoDoArremate::Esquerdo
    ));

    // Desfaz e refaz: um passo cada.
    assert!(s.desfazer().is_some());
    assert!(receita(&s, m).trechos[0].acabamentos.e_vazio());
    assert!(s.refazer().is_some());
    assert!(
        receita(&s, m).trechos[0]
            .acabamentos
            .arremate_do_lado(LadoDoArremate::Esquerdo)
            .is_some()
    );

    // Alternar de novo tira.
    s.alternar_arremate(m, 0, LadoDoArremate::Esquerdo).unwrap();
    assert!(receita(&s, m).trechos[0].acabamentos.e_vazio());
}

#[test]
fn mudar_a_folga_e_um_passo_de_desfazer() {
    let (mut s, m) = inserido(PontoDePartida::Balcao);
    s.alternar_arremate(m, 0, LadoDoArremate::Direito).unwrap();
    let n = passos(&s);

    s.mudar_folga_do_arremate(m, 0, LadoDoArremate::Direito, 40.0)
        .unwrap();
    assert_eq!(passos(&s), n + 1);
    let folga = |s: &Sessao| {
        receita(s, m).trechos[0]
            .acabamentos
            .arremate_do_lado(LadoDoArremate::Direito)
            .unwrap()
            .folga
    };
    assert_eq!(folga(&s), mm(40.0));

    s.desfazer().unwrap();
    assert_eq!(folga(&s), mm(FOLGA_PADRAO_DO_ARREMATE_MM));
}

#[test]
fn folga_de_lado_sem_arremate_e_fora_da_faixa_sao_recusadas_sem_mudar_nada() {
    let (mut s, m) = inserido(PontoDePartida::Balcao);
    let antes = receita(&s, m);
    let n = passos(&s);

    // Sem arremate no lado, não há folga para mudar.
    assert!(matches!(
        s.mudar_folga_do_arremate(m, 0, LadoDoArremate::Esquerdo, 40.0),
        Err(ErroEdicao::SemAlvo(_))
    ));
    assert_eq!(receita(&s, m), antes);

    // A folga lateral passa de 300 mm: a validação do modelo recusa.
    s.alternar_arremate(m, 0, LadoDoArremate::Esquerdo).unwrap();
    let antes = receita(&s, m);
    let n = n + 1;
    assert!(
        s.mudar_folga_do_arremate(m, 0, LadoDoArremate::Esquerdo, 301.0)
            .is_err()
    );
    assert_eq!(receita(&s, m), antes);
    assert_eq!(passos(&s), n);
}

#[test]
fn sobra_retorno_e_material_comuns_valem_para_todos_os_lados_marcados_num_passo() {
    let (mut s, m) = inserido(PontoDePartida::Balcao);
    s.alternar_arremate(m, 0, LadoDoArremate::Esquerdo).unwrap();
    s.mudar_folga_do_arremate(m, 0, LadoDoArremate::Esquerdo, 40.0)
        .unwrap();
    s.alternar_arremate(m, 0, LadoDoArremate::Superior).unwrap();
    s.mudar_folga_do_arremate(m, 0, LadoDoArremate::Superior, 180.0)
        .unwrap();
    let n = passos(&s);

    let material = Some(material_id(&s, "MDF-M18"));
    s.aplicar_arremate_do_trecho(m, 0, material, Some(mm(20.0)), Some(Medida::ZERO))
        .unwrap();
    assert_eq!(passos(&s), n + 1, "um passo só para os dois lados");

    let acab = receita(&s, m).trechos[0].acabamentos.clone();
    for lado in [LadoDoArremate::Esquerdo, LadoDoArremate::Superior] {
        let a = acab.arremate_do_lado(lado).unwrap();
        assert_eq!(a.sobra, Some(mm(20.0)), "sobra de {}", lado.descricao());
        assert_eq!(
            a.retorno,
            Some(Medida::ZERO),
            "retorno de {}",
            lado.descricao()
        );
        assert_eq!(a.material, material, "material de {}", lado.descricao());
    }
    // A folga de cada lado não muda, e o lado não marcado continua sem arremate.
    assert_eq!(
        acab.arremate_do_lado(LadoDoArremate::Esquerdo)
            .unwrap()
            .folga,
        mm(40.0)
    );
    assert_eq!(
        acab.arremate_do_lado(LadoDoArremate::Superior)
            .unwrap()
            .folga,
        mm(180.0)
    );
    assert!(acab.arremate_do_lado(LadoDoArremate::Direito).is_none());

    // Um lado marcado depois nasce com a sobra, o retorno e o material comuns.
    s.alternar_arremate(m, 0, LadoDoArremate::Direito).unwrap();
    let a = receita(&s, m).trechos[0]
        .acabamentos
        .arremate_do_lado(LadoDoArremate::Direito)
        .unwrap();
    assert_eq!(
        (a.sobra, a.retorno, a.material),
        (Some(mm(20.0)), Some(Medida::ZERO), material)
    );

    // Desfazer a marcação do direito e depois a dos comuns volta ao estado anterior.
    s.desfazer().unwrap();
    s.desfazer().unwrap();
    let acab = receita(&s, m).trechos[0].acabamentos.clone();
    assert_eq!(
        acab.arremate_do_lado(LadoDoArremate::Esquerdo)
            .unwrap()
            .sobra,
        None
    );
}

#[test]
fn comuns_sem_lado_marcado_sao_recusados_sem_passo() {
    let (mut s, m) = inserido(PontoDePartida::Balcao);
    let antes = receita(&s, m);
    let n = passos(&s);
    let r = s.aplicar_arremate_do_trecho(m, 0, None, Some(mm(20.0)), None);
    assert!(matches!(r, Err(ErroEdicao::SemAlvo(_))));
    assert_eq!(receita(&s, m), antes);
    assert_eq!(passos(&s), n);
}

#[test]
fn lado_de_canto_e_recusado_com_a_frase() {
    let (mut s, m) = inserido(PontoDePartida::BalcaoEmL);
    let estado = s.arremates_do_trecho(m, 0).unwrap();
    let no_canto = estado
        .iter()
        .find(|e| !e.permitido)
        .expect("um lado de canto no trecho A do L");
    let frase = no_canto.motivo.clone().expect("motivo");
    assert!(
        frase.contains("encosta no canto e não leva arremate"),
        "{frase}"
    );
    let antes = receita(&s, m);
    let msg = recusa(s.alternar_arremate(m, 0, no_canto.lado));
    assert_eq!(msg, frase);
    assert_eq!(receita(&s, m), antes);
}

#[test]
fn superior_no_canto_diagonal_e_recusado_com_a_frase_do_modelo() {
    // O L com o canto trocado por diagonal (como o motor grava, sem régua): o superior de A não
    // pode ser marcado, e o editor mostra a mesma frase da validação, sem mudar nada.
    let (s0, m) = inserido(PontoDePartida::BalcaoEmL);
    let mut projeto = s0.projeto().clone();
    projeto
        .transacao("canto diagonal", |tx| {
            tx.alterar(m, |movel| {
                if let Some(r) = &mut movel.receita {
                    r.cantos[0].tipo = TipoDeCanto::Diagonal;
                    r.cantos[0].regua = Medida::ZERO;
                }
            })
        })
        .expect("o L com canto diagonal é aceito");
    let mut s = Sessao::com_projeto(projeto);
    let estado = s.arremates_do_trecho(m, 0).unwrap();
    let superior = &estado[LadoDoArremate::Superior.indice()];
    assert!(!superior.permitido);
    let frase = superior.motivo.clone().expect("motivo");
    assert_eq!(frase, "o canto diagonal ainda não leva arremate superior");
    let antes = receita(&s, m);
    let msg = recusa(s.alternar_arremate(m, 0, LadoDoArremate::Superior));
    assert_eq!(msg, frase);
    assert_eq!(receita(&s, m), antes);
}

#[test]
fn nome_da_peca_do_arremate_pelo_lado() {
    let chave = |indice: u16, trecho: u8| Chave {
        trecho,
        no: 1,
        papel: Papel::Fechamento,
        indice,
    };
    assert_eq!(nome_da_peca(&chave(0, 0), 1), "Arremate esquerdo");
    assert_eq!(
        nome_da_peca(&chave(1, 0), 1),
        "Retorno do arremate esquerdo"
    );
    assert_eq!(nome_da_peca(&chave(4, 0), 1), "Arremate superior");
    assert_eq!(nome_da_peca(&chave(2, 1), 2), "Arremate direito — trecho B");
}

/// O id do material pelo código no catálogo da sessão.
fn material_id(s: &Sessao, codigo: &str) -> Id<Material> {
    s.projeto()
        .materiais()
        .iter()
        .find(|(_, m)| m.codigo == codigo)
        .map(|(id, _)| id)
        .unwrap()
}
