//! O tamponamento por trecho na sessão (motor 11): marcar e tirar um lado num passo de desfazer,
//! o material e o avanço comuns a todos os lados marcados, as recusas com a frase (lado de canto,
//! inferior fora de móvel suspenso, base que deixa um inferior marcado) e o nome da peça.

use catalogo::CatalogoDaEmpresa;
use editor::peca::nome_da_peca;
use editor::{ErroEdicao, FRASE_AVANCO_FORA_DA_FAIXA, PedidoDeInsercao, PontoDePartida, Sessao};
use modelo::{
    Base, Chave, Id, LadoDoTamponamento, Material, Medida, Movel, Papel, Receita, RegraFuracao,
    Tamponamento, TipoMaterial,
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

fn material_id(s: &Sessao, codigo: &str) -> Id<Material> {
    s.projeto()
        .materiais()
        .iter()
        .find(|(_, m)| m.codigo == codigo)
        .map(|(id, _)| id)
        .unwrap()
}

fn mm(v: f64) -> Medida {
    Medida::de_mm(v).unwrap()
}

fn passos(s: &Sessao) -> usize {
    s.historico().passos_desfazer()
}

/// A frase de recusa de uma tentativa de marcar; falha se a edição foi aceita.
fn recusa<T>(r: Result<T, ErroEdicao>) -> String {
    match r {
        Err(ErroEdicao::Tamponamento(m)) => m,
        Err(outro) => panic!("erro de outro tipo: {outro}"),
        Ok(_) => panic!("devia recusar"),
    }
}

#[test]
fn marcar_e_tirar_um_lado_e_um_passo_de_desfazer() {
    let (mut s, m) = inserido(PontoDePartida::Balcao);
    assert!(receita(&s, m).trechos[0].acabamentos.e_vazio());
    let n = passos(&s);

    let r = s
        .alternar_tamponamento(m, 0, LadoDoTamponamento::Esquerdo)
        .unwrap();
    assert!(r.pendencias().is_empty(), "{:?}", r.pendencias());
    assert_eq!(passos(&s), n + 1);
    assert_eq!(
        receita(&s, m).trechos[0]
            .acabamentos
            .do_lado(LadoDoTamponamento::Esquerdo),
        Some(Tamponamento {
            material: None,
            avanco_frontal: None,
        })
    );
    let estado = s.tamponamentos_do_trecho(m, 0).unwrap();
    assert!(estado[0].marcado && estado[0].permitido && estado[0].motivo.is_none());

    // Desfaz e refaz: um passo cada.
    assert!(s.desfazer().is_some());
    assert!(receita(&s, m).trechos[0].acabamentos.e_vazio());
    assert!(s.refazer().is_some());
    assert!(
        receita(&s, m).trechos[0]
            .acabamentos
            .do_lado(LadoDoTamponamento::Esquerdo)
            .is_some()
    );

    // Alternar de novo tira.
    s.alternar_tamponamento(m, 0, LadoDoTamponamento::Esquerdo)
        .unwrap();
    assert!(receita(&s, m).trechos[0].acabamentos.e_vazio());
}

#[test]
fn material_e_avanco_comuns_valem_para_todos_os_lados_marcados_num_passo() {
    let (mut s, m) = inserido(PontoDePartida::Aereo);
    for lado in LadoDoTamponamento::TODOS {
        s.alternar_tamponamento(m, 0, lado).unwrap();
    }
    let fora = material_id(&s, "MDF-B06");
    let n = passos(&s);
    let r = s
        .aplicar_tamponamento_do_trecho(m, 0, Some(fora), Some(mm(30.0)))
        .unwrap();
    assert!(r.pendencias().is_empty(), "{:?}", r.pendencias());
    assert_eq!(passos(&s), n + 1, "um passo só");
    for lado in LadoDoTamponamento::TODOS {
        assert_eq!(
            receita(&s, m).trechos[0].acabamentos.do_lado(lado),
            Some(Tamponamento {
                material: Some(fora),
                avanco_frontal: Some(mm(30.0)),
            }),
            "{lado:?}"
        );
    }
    // Um passo de desfazer volta tudo ao padrão.
    s.desfazer();
    for lado in LadoDoTamponamento::TODOS {
        assert_eq!(
            receita(&s, m).trechos[0].acabamentos.do_lado(lado),
            Some(Tamponamento {
                material: None,
                avanco_frontal: None,
            }),
            "{lado:?}"
        );
    }
}

#[test]
fn lado_novo_copia_o_material_e_o_avanco_de_um_lado_ja_marcado() {
    // Marca o esquerdo, põe MDF-B06 e avanço 30; depois marca o superior. Ele sai com o mesmo
    // material e avanço do esquerdo, e não com o da frente e o padrão.
    let (mut s, m) = inserido(PontoDePartida::Aereo);
    s.alternar_tamponamento(m, 0, LadoDoTamponamento::Esquerdo)
        .unwrap();
    let fora = material_id(&s, "MDF-B06");
    s.aplicar_tamponamento_do_trecho(m, 0, Some(fora), Some(mm(30.0)))
        .unwrap();
    s.alternar_tamponamento(m, 0, LadoDoTamponamento::Superior)
        .unwrap();
    let acabamentos = receita(&s, m).trechos[0].acabamentos.clone();
    let esquerdo = acabamentos.do_lado(LadoDoTamponamento::Esquerdo);
    let superior = acabamentos.do_lado(LadoDoTamponamento::Superior);
    assert_eq!(superior, esquerdo);
    assert_eq!(
        superior,
        Some(Tamponamento {
            material: Some(fora),
            avanco_frontal: Some(mm(30.0)),
        })
    );
}

#[test]
fn avanco_fora_de_0_a_100_e_recusado_com_a_frase_da_sessao() {
    let (mut s, m) = inserido(PontoDePartida::Balcao);
    s.alternar_tamponamento(m, 0, LadoDoTamponamento::Esquerdo)
        .unwrap();
    let antes = receita(&s, m);
    for avanco in [150.0, -5.0] {
        let texto = recusa(s.aplicar_tamponamento_do_trecho(m, 0, None, Some(mm(avanco))));
        // A frase é a da sessão: sem o UUID do móvel nem o caminho do campo do modelo.
        assert_eq!(texto, FRASE_AVANCO_FORA_DA_FAIXA);
        assert!(
            !texto.contains("receita") && !texto.contains("móvel"),
            "{texto}"
        );
    }
    assert_eq!(receita(&s, m), antes, "nada muda");
    // Zero (rente à frente da caixa) e 100 valem.
    s.aplicar_tamponamento_do_trecho(m, 0, None, Some(mm(0.0)))
        .unwrap();
    s.aplicar_tamponamento_do_trecho(m, 0, None, Some(mm(100.0)))
        .unwrap();
}

#[test]
fn material_comum_sem_lado_marcado_e_recusado() {
    let (mut s, m) = inserido(PontoDePartida::Balcao);
    let antes = receita(&s, m);
    let e = s.aplicar_tamponamento_do_trecho(m, 0, None, None);
    assert!(matches!(e, Err(ErroEdicao::SemAlvo(_))), "{e:?}");
    assert_eq!(receita(&s, m), antes);
}

#[test]
fn inferior_com_pes_e_recusado_com_a_frase() {
    let (mut s, m) = inserido(PontoDePartida::Balcao);
    let estado = s.tamponamentos_do_trecho(m, 0).unwrap();
    let inferior = &estado[LadoDoTamponamento::Inferior.indice()];
    assert!(!inferior.permitido);
    let frase = inferior.motivo.clone().expect("motivo");
    assert!(frase.contains("só vai em móvel suspenso"), "{frase}");
    let antes = receita(&s, m);
    let msg = recusa(s.alternar_tamponamento(m, 0, LadoDoTamponamento::Inferior));
    assert_eq!(msg, frase);
    assert_eq!(receita(&s, m), antes, "nada muda");
}

#[test]
fn lado_de_canto_e_recusado_com_a_frase() {
    let (mut s, m) = inserido(PontoDePartida::BalcaoEmL);
    let estado = s.tamponamentos_do_trecho(m, 0).unwrap();
    let no_canto = estado
        .iter()
        .find(|e| !e.permitido && e.lado != LadoDoTamponamento::Inferior)
        .expect("um lado de canto no trecho A do L");
    let frase = no_canto.motivo.clone().expect("motivo");
    assert!(
        frase.contains("encosta no canto e não leva tamponamento"),
        "{frase}"
    );
    let antes = receita(&s, m);
    let msg = recusa(s.alternar_tamponamento(m, 0, no_canto.lado));
    assert_eq!(msg, frase);
    assert_eq!(receita(&s, m), antes);
}

#[test]
fn mudar_base_para_pes_com_inferior_marcado_e_recusado_com_a_frase() {
    let (mut s, m) = inserido(PontoDePartida::Aereo);
    s.alternar_tamponamento(m, 0, LadoDoTamponamento::Inferior)
        .unwrap();
    let antes = receita(&s, m);
    let e = s.editar_movel(
        m,
        editor::EdicaoDoMovel::Base {
            trecho: 0,
            base: Base::Pes {
                altura: mm(100.0),
                recuo_rodape: mm(0.0),
            },
        },
    );
    let Err(ErroEdicao::Projeto(erro)) = e else {
        panic!("devia recusar com a frase do modelo: {e:?}");
    };
    let texto = erro.to_string();
    assert!(
        texto.contains("o tamponamento inferior do trecho A só vai em móvel suspenso"),
        "{texto}"
    );
    assert_eq!(receita(&s, m), antes, "nada muda");
}

#[test]
fn nome_da_peca_do_tamponamento_pelo_lado() {
    assert_eq!(
        nome_da_peca(&Chave::no_trecho(0, 3, Papel::Tamponamento, 0), 1),
        "Tamponamento esquerdo"
    );
    assert_eq!(
        nome_da_peca(&Chave::no_trecho(0, 3, Papel::Tamponamento, 3), 1),
        "Tamponamento inferior"
    );
    assert_eq!(
        nome_da_peca(&Chave::no_trecho(1, 3, Papel::Tamponamento, 1), 2),
        "Tamponamento direito — trecho B"
    );
    // Um índice que não é lado (chave vinda do disco): sem espaço sobrando.
    assert_eq!(
        nome_da_peca(&Chave::no_trecho(0, 3, Papel::Tamponamento, 9), 1),
        "Tamponamento"
    );
}
