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
    Chave, Comodo, Fase, Forro, Id, LadoDoArremate, LadoDoTamponamento, Material, Medida, Movel,
    Nivel, Papel, Passa, PontoPlanta, Receita, RegraFuracao, Tamponamento, TipoDeCanto,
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

    let r = s
        .alternar_arremate(m, 0, LadoDoArremate::Esquerdo, None)
        .unwrap();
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
    s.alternar_arremate(m, 0, LadoDoArremate::Esquerdo, None)
        .unwrap();
    assert!(receita(&s, m).trechos[0].acabamentos.e_vazio());
}

#[test]
fn mudar_a_folga_e_um_passo_de_desfazer() {
    let (mut s, m) = inserido(PontoDePartida::Balcao);
    s.alternar_arremate(m, 0, LadoDoArremate::Direito, None)
        .unwrap();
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
    s.alternar_arremate(m, 0, LadoDoArremate::Esquerdo, None)
        .unwrap();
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
    s.alternar_arremate(m, 0, LadoDoArremate::Esquerdo, None)
        .unwrap();
    s.mudar_folga_do_arremate(m, 0, LadoDoArremate::Esquerdo, 40.0)
        .unwrap();
    s.alternar_arremate(m, 0, LadoDoArremate::Superior, None)
        .unwrap();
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
    s.alternar_arremate(m, 0, LadoDoArremate::Direito, None)
        .unwrap();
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
    let msg = recusa(s.alternar_arremate(m, 0, no_canto.lado, None));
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
    let msg = recusa(s.alternar_arremate(m, 0, LadoDoArremate::Superior, None));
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

#[test]
fn folga_escolhida_na_marcacao_aparece_no_estado_e_none_e_o_padrao() {
    let (mut s, m) = inserido(PontoDePartida::Balcao);
    s.alternar_arremate(m, 0, LadoDoArremate::Esquerdo, Some(mm(40.0)))
        .unwrap();
    let estado = s.arremates_do_trecho(m, 0).unwrap();
    assert_eq!(
        estado[LadoDoArremate::Esquerdo.indice()].folga,
        Some(mm(40.0))
    );
    assert_eq!(estado[LadoDoArremate::Direito.indice()].folga, None);
    // Sem folga, o padrão de 30 mm.
    s.alternar_arremate(m, 0, LadoDoArremate::Direito, None)
        .unwrap();
    let estado = s.arremates_do_trecho(m, 0).unwrap();
    assert_eq!(
        estado[LadoDoArremate::Direito.indice()].folga,
        Some(mm(FOLGA_PADRAO_DO_ARREMATE_MM))
    );
    // Tirar um lado marcado ignora a folga que vier.
    s.alternar_arremate(m, 0, LadoDoArremate::Esquerdo, Some(mm(20.0)))
        .unwrap();
    assert!(!marcado(
        &s.arremates_do_trecho(m, 0).unwrap(),
        LadoDoArremate::Esquerdo
    ));
}

#[test]
fn o_arremate_nao_entra_na_caixa_do_encaixe() {
    // A caixa do encaixe (parede, planta) é a do móvel sem a sobra e o arremate: com os dois
    // lados marcados (e o arremate gerado), sai a mesma caixa de antes.
    let (mut s, m) = inserido(PontoDePartida::Balcao);
    let sem = s.caixa_do_encaixe(m).expect("caixa sem arremate");
    s.alternar_arremate(m, 0, LadoDoArremate::Esquerdo, Some(mm(40.0)))
        .unwrap();
    s.alternar_arremate(m, 0, LadoDoArremate::Superior, Some(mm(180.0)))
        .unwrap();
    assert!(
        receita(&s, m).trechos[0]
            .acabamentos
            .arremate_do_lado(LadoDoArremate::Superior)
            .is_some(),
        "o superior tem que estar marcado"
    );
    let com = s.caixa_do_encaixe(m).expect("caixa com arremate");
    // A medida da caixa (e os trechos) é a mesma; o que o arremate lateral muda é só a folga,
    // que afasta o móvel da parede do lado (ver `folga_lateral`).
    assert_eq!((sem.x, sem.y, sem.z), (com.x, com.y, com.z));
    assert_eq!(sem.trechos, com.trechos);
    assert_eq!(sem.folga_lateral, (0.0, 0.0));
    assert_eq!(com.folga_lateral, (40.0, 0.0));
}

#[test]
fn superior_de_quem_passa_e_recusado_pelo_tamponamento_do_que_para() {
    // I3: o trecho que passa fica 10 mm acima do que para, e o que para tem tamponamento superior
    // (chapa da frente, 18 mm): o topo dele fica 8 mm acima do de quem passa. O editor recusa o
    // superior de quem passa, com a frase do modelo, e não muda nada.
    let (s0, m) = inserido(PontoDePartida::BalcaoEmL);
    let passa = match receita(&s0, m).cantos[0].passa {
        Passa::Primeiro => 0,
        Passa::Segundo => 1,
    };
    let para = 1 - passa;
    let mut projeto = s0.projeto().clone();
    projeto
        .transacao("topo do que para com tamponamento", |tx| {
            tx.alterar(m, |movel| {
                if let Some(r) = &mut movel.receita {
                    r.trechos[passa].caixa.altura += mm(10.0);
                    r.trechos[para].acabamentos.tamponamento
                        [LadoDoTamponamento::Superior.indice()] = Some(Tamponamento {
                        material: None,
                        avanco_frontal: None,
                    });
                }
            })
        })
        .expect("o L com o tamponamento do que para é aceito");
    let mut s = Sessao::com_projeto(projeto);
    let estado = s.arremates_do_trecho(m, passa).unwrap();
    let superior = &estado[LadoDoArremate::Superior.indice()];
    assert!(!superior.permitido, "{superior:?}");
    let frase = superior.motivo.clone().expect("motivo");
    assert!(frase.contains("atravessaria"), "{frase}");
    let antes = receita(&s, m);
    let msg = recusa(s.alternar_arremate(m, passa, LadoDoArremate::Superior, None));
    assert_eq!(msg, frase);
    assert_eq!(receita(&s, m), antes);
}

/// Um balcão com o pé-direito do ambiente dado e o móvel na altura `z` (o topo do balcão fica 820
/// mm acima da posição, sem arremate).
fn balcao_em_altura(pe_direito: f64, z: f64) -> (Sessao, Id<Movel>) {
    let (s, m) = inserido(PontoDePartida::Balcao);
    let ambiente = s.projeto().obter(m).unwrap().ambiente;
    let mut projeto = s.projeto().clone();
    projeto
        .transacao("pé-direito e altura do móvel", |tx| {
            tx.alterar(ambiente, |a| a.pe_direito = pe_direito)?;
            tx.alterar(m, |movel| movel.posicao.translacao[2] = z)
        })
        .expect("a transação de teste é aceita");
    (Sessao::com_projeto(projeto), m)
}

#[test]
fn folga_superior_pelo_ambiente_e_o_pe_direito_menos_o_topo_do_trecho() {
    // Topo do balcão em 1800 + 820 = 2620: com pé-direito 2700, a folga é 80.
    let (s, m) = balcao_em_altura(2700.0, 1800.0);
    let antes = receita(&s, m);
    assert_eq!(s.folga_superior_pelo_ambiente(m, 0), Some(mm(80.0)));
    // A sugestão não altera a receita.
    assert_eq!(receita(&s, m), antes);
    // Pé-direito zero: nada.
    let (zero, mz) = balcao_em_altura(0.0, 1800.0);
    assert_eq!(zero.folga_superior_pelo_ambiente(mz, 0), None);
    // Topo acima do pé-direito (1900 + 820 = 2720 > 2700): nada.
    let (acima, ma) = balcao_em_altura(2700.0, 1900.0);
    assert_eq!(acima.folga_superior_pelo_ambiente(ma, 0), None);
    // Acima de 600 mm de folga: nada (pé-direito 3500, topo 2620 dá 880).
    let (alto, mt) = balcao_em_altura(3500.0, 1800.0);
    assert_eq!(alto.folga_superior_pelo_ambiente(mt, 0), None);
}

#[test]
fn folga_superior_pelo_ambiente_some_com_movel_fora_do_prumo() {
    let (s, m) = balcao_em_altura(2700.0, 1800.0);
    let mut projeto = s.projeto().clone();
    projeto
        .transacao("móvel deitado", |tx| {
            tx.alterar(m, |movel| {
                movel.posicao.rotacao = [[1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]];
            })
        })
        .expect("a transação de teste é aceita");
    let deitado = Sessao::com_projeto(projeto);
    assert_eq!(deitado.folga_superior_pelo_ambiente(m, 0), None);
}

#[test]
fn folga_superior_pelo_ambiente_some_com_forro_no_ambiente_mas_nao_com_forro_demolido() {
    let (s, m) = balcao_em_altura(2700.0, 1800.0);
    let ambiente = s.projeto().obter(m).unwrap().ambiente;
    let com = |fase: Fase| {
        let mut projeto = s.projeto().clone();
        projeto
            .transacao("forro do ambiente", |tx| {
                let nivel = tx.inserir(Nivel {
                    nome: "Térreo".into(),
                    elevacao: 0.0,
                    pe_direito: 2700.0,
                    ordem: 0,
                    etiquetas: vec![],
                });
                let comodo = tx.inserir(Comodo {
                    nome: "Cozinha".into(),
                    nivel,
                    ambiente: Some(ambiente),
                    contorno: vec![
                        PontoPlanta { x: 0.0, y: 0.0 },
                        PontoPlanta { x: 3000.0, y: 0.0 },
                        PontoPlanta {
                            x: 3000.0,
                            y: 2500.0,
                        },
                        PontoPlanta { x: 0.0, y: 2500.0 },
                    ],
                    pe_direito: None,
                    etiquetas: vec![],
                    medidas_travadas: Vec::new(),
                });
                tx.inserir(Forro {
                    comodo,
                    acabamento: "Gesso liso".into(),
                    material: None,
                    altura: 2400.0,
                    espessura: 10.0,
                    contorno: None,
                    fase,
                    etiquetas: vec![],
                });
                Ok(())
            })
            .expect("a transação de teste é aceita");
        Sessao::com_projeto(projeto)
    };
    assert_eq!(
        com(Fase::Existente).folga_superior_pelo_ambiente(m, 0),
        None
    );
    assert_eq!(
        com(Fase::Demolir).folga_superior_pelo_ambiente(m, 0),
        Some(mm(80.0))
    );
}

#[test]
fn folga_superior_pelo_ambiente_some_no_trecho_com_o_superior_recusado() {
    // O trecho que passa no L, com o topo mais alto que o do que para (que tem tamponamento
    // superior), tem o superior recusado: nenhuma folga a sugerir. Sem o tamponamento do que para,
    // o mesmo trecho não é recusado e a sugestão sai.
    let (s0, m) = inserido(PontoDePartida::BalcaoEmL);
    let passa = match receita(&s0, m).cantos[0].passa {
        Passa::Primeiro => 0,
        Passa::Segundo => 1,
    };
    let para = 1 - passa;
    let com_tamponamento_no_para = |com: bool| {
        let mut projeto = s0.projeto().clone();
        let ambiente = projeto.obter(m).unwrap().ambiente;
        projeto
            .transacao("L com o topo de quem passa mais alto", |tx| {
                tx.alterar(ambiente, |a| a.pe_direito = 2700.0)?;
                tx.alterar(m, |movel| {
                    movel.posicao.translacao[2] = 1800.0;
                    if let Some(r) = &mut movel.receita {
                        r.trechos[passa].caixa.altura += mm(10.0);
                        if com {
                            r.trechos[para].acabamentos.tamponamento
                                [LadoDoTamponamento::Superior.indice()] = Some(Tamponamento {
                                material: None,
                                avanco_frontal: None,
                            });
                        }
                    }
                })
            })
            .expect("a transação de teste é aceita");
        Sessao::com_projeto(projeto)
    };

    let recusado = com_tamponamento_no_para(true);
    let superior =
        &recusado.arremates_do_trecho(m, passa).unwrap()[LadoDoArremate::Superior.indice()];
    assert!(!superior.permitido, "{superior:?}");
    assert_eq!(recusado.folga_superior_pelo_ambiente(m, passa), None);

    let livre = com_tamponamento_no_para(false);
    let superior = &livre.arremates_do_trecho(m, passa).unwrap()[LadoDoArremate::Superior.indice()];
    assert!(superior.permitido, "{superior:?}");
    assert!(livre.folga_superior_pelo_ambiente(m, passa).is_some());
}

#[test]
fn arremate_com_material_que_nao_e_chapa_e_recusado_e_o_encaixe_nao_muda() {
    // Uma fita no arremate não passa na validação do modelo (o arremate é de chapa), então a
    // edição é recusada e a folga que o encaixe conta fica como estava. A regra de "sem régua, folga
    // zero" do encaixe é a defensiva do motor (`arremate_gera_regua`): com um projeto válido, o
    // lado marcado sempre gera régua.
    let (mut s, m) = inserido(PontoDePartida::Balcao);
    s.alternar_arremate(m, 0, LadoDoArremate::Esquerdo, Some(mm(40.0)))
        .unwrap();
    let antes = s.caixa_do_encaixe(m).unwrap().folga_lateral;
    assert_eq!(antes, (40.0, 0.0));
    let n = passos(&s);
    let fita = material_id(&s, "FITA-B");
    let erro = s
        .aplicar_arremate_do_trecho(m, 0, Some(fita), None, None)
        .expect_err("a fita não é material de arremate");
    assert!(
        matches!(
            erro,
            ErroEdicao::Projeto(modelo::Erro::TipoDeMaterialErrado { .. })
        ),
        "{erro:?}"
    );
    assert_eq!(passos(&s), n, "a recusa não é passo de desfazer");
    assert_eq!(s.caixa_do_encaixe(m).unwrap().folga_lateral, antes);
}
