//! Encostar um móvel ao lado de outro, sem tela (contrato W3): a lista de encostos, a preferência,
//! a gravação num passo só de desfazer e as recusas. Os números são em mm, com as paredes de
//! `sala_mista` (3000 × 2500, faces de dentro) quando não se diz outra coisa.

use catalogo::CatalogoDaEmpresa;
use chapas::geometria::caixa_envolvente;
use editor::encaixe_ao_lado::{Encosto, LadoDoVizinho};
use editor::{ErroEdicao, PedidoDeInsercao, PontoDePartida, Sessao};
use modelo::{
    Abertura, Ambiente, Chapa, Fase, Fitas, Id, ItemFerragem, LadoDoArremate, LadoReferencia,
    Material, Medida, Movel, Origem, Papel, Parede, PontoPlanta, Projeto, RegraFuracao,
    TipoAbertura, TipoMaterial, Transformacao, Veio,
};

use LadoDoVizinho::{Direita, Esquerda};

fn perto(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-3
}

fn mm(v: f64) -> Medida {
    Medida::de_mm(v).unwrap()
}

/// Uma parede da sala: `(inicio, fim, lado de referência)`.
type Trecho = ((f64, f64), (f64, f64), LadoReferencia);

/// Uma sala com as paredes dadas, em um ambiente só, com código 1 (o número sai "A-01").
fn sala(paredes: &[Trecho]) -> Sessao {
    let mut p = Projeto::novo("Encostar");
    p.transacao("Sala", |tx| {
        let ambiente = tx.inserir(Ambiente {
            codigo: 1,
            nome: "Cozinha".into(),
            pe_direito: 2700.0,
            ordem: 0,
            nivel: None,
            etiquetas: vec![],
        });
        for (a, b, lado) in paredes {
            tx.inserir(Parede {
                ambiente,
                nivel: None,
                inicio: PontoPlanta::novo(a.0, a.1),
                fim: PontoPlanta::novo(b.0, b.1),
                espessura: 150.0,
                altura: 2700.0,
                lado_referencia: *lado,
                fase: Fase::Existente,
                etiquetas: vec![],
                material_face_esquerda: None,
                material_face_direita: None,
            });
        }
        Ok(())
    })
    .unwrap();
    Sessao::com_projeto(p)
}

/// A sala 3000 × 2500 (interior em x ∈ [0, 3000], y ∈ [0, 2500]), com os eixos na face de dentro.
fn sala_mista() -> Sessao {
    use LadoReferencia::{Direito, Esquerdo};
    sala(&[
        ((0.0, 0.0), (3000.0, 0.0), Esquerdo),
        ((3000.0, 0.0), (3000.0, 2500.0), Esquerdo),
        ((3000.0, 2500.0), (0.0, 2500.0), Esquerdo),
        ((0.0, 0.0), (0.0, 2500.0), Direito),
    ])
}

/// A parede do projeto com esse início e esse fim.
fn parede_entre(s: &Sessao, inicio: (f64, f64), fim: (f64, f64)) -> Id<Parede> {
    s.projeto()
        .paredes()
        .iter()
        .find(|(_, p)| (p.inicio.x, p.inicio.y) == inicio && (p.fim.x, p.fim.y) == fim)
        .map(|(id, _)| id)
        .expect("a parede pedida")
}

/// Uma abertura (porta, janela ou vão) da parede dada, com a posição a partir do início dela.
fn abertura_na(
    parede: Id<Parede>,
    tipo: TipoAbertura,
    posicao: f64,
    largura: f64,
    peitoril: f64,
    altura: f64,
) -> Abertura {
    Abertura {
        parede,
        tipo,
        posicao,
        largura,
        altura,
        peitoril,
        sentido: None,
        fase: Fase::Existente,
        etiquetas: vec![],
        detalhe: None,
    }
}

/// A sessão com uma abertura posta na parede que vai de `inicio` a `fim`. Refaz a sessão, sem
/// histórico (os móveis ainda não existem).
fn com_abertura(
    s: Sessao,
    inicio: (f64, f64),
    fim: (f64, f64),
    monta: impl Fn(Id<Parede>) -> Abertura,
) -> Sessao {
    let mut p = s.projeto().clone();
    let parede = p
        .paredes()
        .iter()
        .find(|(_, w)| (w.inicio.x, w.inicio.y) == inicio && (w.fim.x, w.fim.y) == fim)
        .map(|(id, _)| id)
        .expect("a parede da abertura");
    let abertura = monta(parede);
    p.transacao("Abertura", |tx| {
        tx.inserir(abertura);
        Ok(())
    })
    .unwrap();
    Sessao::com_projeto(p)
}

/// A sessão com o móvel posto na posição dada e na parede dada (ou sem parede), sem histórico.
fn pousar(
    s: Sessao,
    m: Id<Movel>,
    posicao: Transformacao,
    encostado_em: Option<Id<Parede>>,
) -> Sessao {
    let mut p = s.projeto().clone();
    let mut movel = p.obter(m).cloned().expect("o móvel");
    movel.posicao = posicao;
    movel.encostado_em = encostado_em;
    p.transacao("Pousar", |tx| {
        tx.substituir(m, movel)?;
        Ok(())
    })
    .unwrap();
    Sessao::com_projeto(p)
}

/// A sessão com um móvel livre (sem receita e sem chapa) no ambiente de `perto`, e o id dele.
fn com_movel_livre(s: Sessao, perto: Id<Movel>) -> (Sessao, Id<Movel>) {
    let mut p = s.projeto().clone();
    let ambiente = p.obter(perto).expect("o móvel").ambiente;
    let (id, _) = p
        .transacao("Móvel livre", |tx| {
            Ok(tx.inserir(Movel {
                ambiente,
                nome: "Móvel livre".into(),
                posicao: translacao(1000.0, 1000.0),
                receita: None,
                ajustes: vec![],
                encostado_em: None,
                etiquetas: vec![],
                numero: 0,
                proximo_numero_peca: 1,
                bancada: None,
            }))
        })
        .unwrap();
    (Sessao::com_projeto(p), id)
}

/// A sessão com um móvel sem receita em `posicao`, com uma chapa manual (`Origem::Manual`) de
/// `comprimento` × `largura` × `espessura` na origem dele, e o id do móvel.
fn com_movel_com_chapa_manual(
    s: Sessao,
    perto: Id<Movel>,
    posicao: Transformacao,
    comprimento: Medida,
    largura: Medida,
    espessura: Medida,
) -> (Sessao, Id<Movel>) {
    let mut p = s.projeto().clone();
    let ambiente = p.obter(perto).expect("o móvel").ambiente;
    let (id, _) = p
        .transacao("Móvel livre com chapa", |tx| {
            let material = tx.inserir(chapa("MDF", "MDF", 18, false));
            let movel = tx.inserir(Movel {
                ambiente,
                nome: "Móvel livre".into(),
                posicao,
                receita: None,
                ajustes: vec![],
                encostado_em: None,
                etiquetas: vec![],
                numero: 0,
                proximo_numero_peca: 1,
                bancada: None,
            });
            tx.inserir(Chapa {
                numero: 0,
                movel,
                nome: None,
                origem: Origem::Manual,
                papel: Papel::Outro("Teste".into()),
                comprimento,
                largura,
                espessura,
                material,
                veio: Veio::Indiferente,
                fitas: Fitas::default(),
                usinagens: vec![],
                posicao: Transformacao::identidade(),
                etiquetas: vec![],
            });
            Ok(movel)
        })
        .unwrap();
    (Sessao::com_projeto(p), id)
}

/// A sessão com um segundo ambiente, e o id dele.
fn com_segundo_ambiente(s: Sessao) -> (Sessao, Id<Ambiente>) {
    let mut p = s.projeto().clone();
    let (ambiente, _) = p
        .transacao("Segundo ambiente", |tx| {
            Ok(tx.inserir(Ambiente {
                codigo: 2,
                nome: "Banheiro".into(),
                pe_direito: 2700.0,
                ordem: 1,
                nivel: None,
                etiquetas: vec![],
            }))
        })
        .unwrap();
    (Sessao::com_projeto(p), ambiente)
}

/// Um material de chapa, com a espessura em mm.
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

/// O pedido com a largura do trecho A, em mm.
fn pedido_com_largura(partida: PontoDePartida, largura_mm: f64) -> PedidoDeInsercao {
    let mut p = pedido(partida);
    p.larguras[0] = Some(mm(largura_mm));
    p
}

/// A caixa das chapas do móvel no mundo, em planta: `(xmin, xmax, ymin, ymax)`.
fn caixa_no_mundo(s: &Sessao, m: Id<Movel>) -> (f64, f64, f64, f64) {
    let movel = s.projeto().obter(m).unwrap();
    let (mut x0, mut x1, mut y0, mut y1) = (
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
    );
    for (_, c) in s.projeto().chapas_do_movel(m) {
        // O arremate (fora da caixa, na folga) fica de fora: é a caixa do móvel que se mede.
        if !c.conta_na_caixa_do_movel() {
            continue;
        }
        let caixa = caixa_envolvente(c).unwrap();
        for x in [caixa.min[0].mm(), caixa.max[0].mm()] {
            for y in [caixa.min[1].mm(), caixa.max[1].mm()] {
                let p = movel.posicao.aplicar([x, y, 0.0]);
                x0 = x0.min(p[0]);
                x1 = x1.max(p[0]);
                y0 = y0.min(p[1]);
                y1 = y1.max(p[1]);
            }
        }
    }
    (x0, x1, y0, y1)
}

fn bbox(c: (f64, f64, f64, f64)) -> String {
    format!("[{:.1}, {:.1}] × [{:.1}, {:.1}]", c.0, c.1, c.2, c.3)
}

/// Encaixa o móvel no canto de `ponto`, com `fundo` como parede do fundo.
fn no_canto(s: &mut Sessao, m: Id<Movel>, fundo: Id<Parede>, ponto: (f64, f64)) {
    let e = s
        .encaixes_no_canto(m)
        .into_iter()
        .find(|e| {
            e.parede_do_fundo == fundo && perto(e.ponto[0], ponto.0) && perto(e.ponto[1], ponto.1)
        })
        .expect("o canto na lista");
    s.encaixar_no_canto(m, e.parede_do_fundo, e.parede_do_lado)
        .unwrap();
}

/// A parede de cima da `sala_mista` (y = 2500), de x = 3000 para x = 0.
fn cima(s: &Sessao) -> Id<Parede> {
    parede_entre(s, (3000.0, 2500.0), (0.0, 2500.0))
}

/// A mensagem do erro de encostar, que tem de ser o de `Encaixe`.
fn mensagem_do_erro(e: ErroEdicao) -> String {
    match e {
        ErroEdicao::Encaixe(m) => m,
        outro => panic!("erro inesperado: {outro:?}"),
    }
}

fn translacao(x: f64, y: f64) -> Transformacao {
    Transformacao::translacao(x, y, 0.0)
}

#[test]
fn balcao_de_1500_encosta_a_direita_do_que_esta_no_canto_da_origem() {
    let c = catalogo();
    let mut s = sala_mista();
    let m1 = s
        .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, 1500.0), &c)
        .unwrap();
    let m2 = s
        .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, 1500.0), &c)
        .unwrap();
    let cima = cima(&s);
    no_canto(&mut s, m1, cima, (0.0, 2500.0));
    let z_antes = s.projeto().obter(m2).unwrap().posicao.translacao[2];
    let preferido = s.encosto_preferido(m2).expect("o 2 tem um encosto");
    assert_eq!((preferido.vizinho, preferido.lado), (m1, Direita));
    let e = s.encostar_ao_lado(m2, m1, Direita).unwrap();
    let (x0, x1, _, y1) = caixa_no_mundo(&s, m2);
    assert!(
        perto(x0, 1500.0) && perto(x1, 3000.0) && perto(y1, 2500.0),
        "{}",
        bbox((x0, x1, 0.0, y1))
    );
    assert!(e.avisos.is_empty(), "{:?}", e.avisos);
    assert!(e.livre);
    assert_eq!(s.projeto().obter(m2).unwrap().encostado_em, Some(cima));
    assert_eq!(
        s.projeto().obter(m2).unwrap().posicao.translacao[2],
        z_antes
    );
}

#[test]
fn balcao_no_canto_da_direita_encosta_a_esquerda() {
    let c = catalogo();
    let mut s = sala_mista();
    let m1 = s
        .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, 1500.0), &c)
        .unwrap();
    let m2 = s
        .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, 1500.0), &c)
        .unwrap();
    let cima = cima(&s);
    no_canto(&mut s, m1, cima, (3000.0, 2500.0));
    s.encostar_ao_lado(m2, m1, Esquerda).unwrap();
    let (x0, x1, _, _) = caixa_no_mundo(&s, m2);
    assert!(
        perto(x0, 0.0) && perto(x1, 1500.0),
        "{}",
        bbox((x0, x1, 0.0, 0.0))
    );
}

#[test]
fn parede_de_2800_encosta_e_avisa_que_passa_do_fim() {
    let c = catalogo();
    let mut s = sala(&[
        ((0.0, 0.0), (2800.0, 0.0), LadoReferencia::Esquerdo),
        ((2800.0, 0.0), (2800.0, 2500.0), LadoReferencia::Esquerdo),
        ((2800.0, 2500.0), (0.0, 2500.0), LadoReferencia::Esquerdo),
        ((0.0, 0.0), (0.0, 2500.0), LadoReferencia::Direito),
    ]);
    let m1 = s
        .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, 1500.0), &c)
        .unwrap();
    let m2 = s
        .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, 1500.0), &c)
        .unwrap();
    let cima = parede_entre(&s, (2800.0, 2500.0), (0.0, 2500.0));
    no_canto(&mut s, m1, cima, (0.0, 2500.0));
    let e = s.encostar_ao_lado(m2, m1, Direita).unwrap();
    assert_eq!(e.avisos, vec!["passa 200 mm do fim da parede".to_string()]);
    assert!(!e.livre);
    assert_eq!(s.projeto().obter(m2).unwrap().encostado_em, Some(cima));
}

#[test]
fn porta_na_parede_do_lado_encostado_avisa_com_o_texto_do_canto() {
    let c = catalogo();
    // A porta vai de 1700 a 2500 mm em x: a 500 a 1300 mm do início da parede de cima (x = 3000).
    let s = sala_mista();
    let mut s = com_abertura(s, (3000.0, 2500.0), (0.0, 2500.0), |p| {
        abertura_na(p, TipoAbertura::Porta, 500.0, 800.0, 0.0, 2100.0)
    });
    let m1 = s
        .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, 1500.0), &c)
        .unwrap();
    let m2 = s
        .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, 1500.0), &c)
        .unwrap();
    let cima = cima(&s);
    no_canto(&mut s, m1, cima, (0.0, 2500.0));
    let e = s.encostar_ao_lado(m2, m1, Direita).unwrap();
    assert_eq!(
        e.avisos,
        vec![
            "trecho A cobre a porta da parede de (3000, 2500) a (0, 2500), de 500 a 1300 mm do início"
                .to_string()
        ]
    );
}

#[test]
fn janela_com_peitoril_acima_do_topo_do_movel_nao_avisa() {
    let c = catalogo();
    let s = sala_mista();
    let mut s = com_abertura(s, (3000.0, 2500.0), (0.0, 2500.0), |p| {
        abertura_na(p, TipoAbertura::Janela, 500.0, 800.0, 1000.0, 900.0)
    });
    let m1 = s
        .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, 1500.0), &c)
        .unwrap();
    let m2 = s
        .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, 1500.0), &c)
        .unwrap();
    let cima = cima(&s);
    no_canto(&mut s, m1, cima, (0.0, 2500.0));
    let e = s.encostar_ao_lado(m2, m1, Direita).unwrap();
    assert!(e.avisos.is_empty(), "{:?}", e.avisos);
}

#[test]
fn parede_de_baixo_com_movel_girado_180_encosta_com_as_caixas_coladas() {
    let c = catalogo();
    let mut s = sala_mista();
    let baixo = parede_entre(&s, (0.0, 0.0), (3000.0, 0.0));
    let m1 = s
        .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, 1000.0), &c)
        .unwrap();
    let m2 = s
        .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, 1000.0), &c)
        .unwrap();
    no_canto(&mut s, m1, baixo, (0.0, 0.0));
    let pref = s.encosto_preferido(m2).expect("um encosto");
    let e = s.encostar_ao_lado(m2, m1, pref.lado).unwrap();
    assert!(e.livre && e.avisos.is_empty(), "{:?}", e.avisos);
    assert_eq!(pref.lado, Esquerda);
    let (b0, b1, _, _) = caixa_no_mundo(&s, m2);
    assert!(
        perto(b0, 1000.0) && perto(b1, 2000.0),
        "{}",
        bbox((b0, b1, 0.0, 0.0))
    );
    let (a0, a1, ay0, _) = caixa_no_mundo(&s, m1);
    let (b0, b1, by0, _) = caixa_no_mundo(&s, m2);
    assert!(
        perto(a1, b0) || perto(b1, a0),
        "caixas não coladas: {} e {}",
        bbox((a0, a1, ay0, 0.0)),
        bbox((b0, b1, by0, 0.0))
    );
    assert!(perto(by0, 0.0), "o fundo na parede: {by0}");
    assert_eq!(s.projeto().obter(m2).unwrap().encostado_em, Some(baixo));
}

#[test]
fn parede_lateral_com_movel_girado_90_encosta_com_as_caixas_coladas() {
    let c = catalogo();
    let mut s = sala_mista();
    let esquerda = parede_entre(&s, (0.0, 0.0), (0.0, 2500.0));
    let m1 = s
        .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, 1000.0), &c)
        .unwrap();
    let m2 = s
        .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, 1000.0), &c)
        .unwrap();
    no_canto(&mut s, m1, esquerda, (0.0, 0.0));
    let pref = s.encosto_preferido(m2).expect("um encosto");
    let e = s.encostar_ao_lado(m2, m1, pref.lado).unwrap();
    assert!(e.livre && e.avisos.is_empty(), "{:?}", e.avisos);
    assert_eq!(pref.lado, Direita);
    let (_, _, c0, c1) = caixa_no_mundo(&s, m2);
    assert!(
        perto(c0, 1000.0) && perto(c1, 2000.0),
        "{}",
        bbox((0.0, 0.0, c0, c1))
    );
    let (a0, _, ay0, ay1) = caixa_no_mundo(&s, m1);
    let (b0, _, by0, by1) = caixa_no_mundo(&s, m2);
    assert!(
        (perto(ay1, by0) || perto(by1, ay0)) && perto(b0, 0.0) && perto(a0, 0.0),
        "caixas não coladas: {} e {}",
        bbox((a0, 0.0, ay0, ay1)),
        bbox((b0, 0.0, by0, by1))
    );
    assert_eq!(s.projeto().obter(m2).unwrap().encostado_em, Some(esquerda));
}

#[test]
fn tres_modulos_encostam_em_ordem_e_o_preferido_e_o_vizinho_certo() {
    let c = catalogo();
    let mut s = sala_mista();
    let r = s
        .inserir_em_modulos(
            &pedido_com_largura(PontoDePartida::Balcao, 3000.0),
            &c,
            [None; 2],
            3,
        )
        .unwrap();
    let (m1, m2, m3) = (r.modulos[0].0, r.modulos[1].0, r.modulos[2].0);
    let cima = cima(&s);
    no_canto(&mut s, m1, cima, (0.0, 2500.0));
    let pref = s.encosto_preferido(m2).expect("o 2 tem encosto");
    assert_eq!((pref.vizinho, pref.lado), (m1, Direita));
    s.encostar_ao_lado(m2, m1, Direita).unwrap();
    let pref = s.encosto_preferido(m3).expect("o 3 tem encosto");
    assert_eq!((pref.vizinho, pref.lado), (m2, Direita));
    s.encostar_ao_lado(m3, m2, Direita).unwrap();
    let (x0, x1, _, _) = caixa_no_mundo(&s, m2);
    assert!(
        perto(x0, 1000.0) && perto(x1, 2000.0),
        "{}",
        bbox((x0, x1, 0.0, 0.0))
    );
    let (x0, x1, _, _) = caixa_no_mundo(&s, m3);
    assert!(
        perto(x0, 2000.0) && perto(x1, 3000.0),
        "{}",
        bbox((x0, x1, 0.0, 0.0))
    );
    assert_eq!(s.projeto().obter(m3).unwrap().posicao.translacao[2], 0.0);
}

#[test]
fn o_aereo_mais_perto_e_o_preferido_e_o_balcao_fica_na_lista_dos_dois_lados() {
    let c = catalogo();
    let mut s = sala_mista();
    let m1 = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let m2 = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Aereo), &c)
        .unwrap();
    let m3 = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let s = pousar(s, m1, translacao(200.0, 1000.0), None);
    let s = pousar(
        s,
        m2,
        Transformacao::translacao(2100.0, 1900.0, 1500.0),
        None,
    );
    let mut s = pousar(s, m3, translacao(2000.0, 1000.0), None);
    let lista = s.encostos_ao_lado(m3);
    assert!(
        lista.iter().any(|e| e.vizinho == m1 && e.lado == Esquerda)
            && lista.iter().any(|e| e.vizinho == m1 && e.lado == Direita),
        "{lista:?}"
    );
    let preferido = s.encosto_preferido(m3).expect("o preferido");
    assert_eq!(preferido.vizinho, m2, "{preferido:?}");
    let z_antes = s.projeto().obter(m3).unwrap().posicao.translacao[2];
    s.encostar_ao_lado(m3, preferido.vizinho, preferido.lado)
        .unwrap();
    let (x0_3, x1_3, _, y1_3) = caixa_no_mundo(&s, m3);
    let (x0_2, x1_2, _, y1_2) = caixa_no_mundo(&s, m2);
    assert!(perto(y1_3, y1_2), "fundos: {y1_3} e {y1_2}");
    assert!(perto(x1_2, x0_3) || perto(x1_3, x0_2), "caixas não coladas");
    assert_eq!(
        s.projeto().obter(m3).unwrap().posicao.translacao[2],
        z_antes
    );
}

#[test]
fn aereo_acima_do_lado_livre_do_balcao_deixa_o_lado_livre() {
    let c = catalogo();
    let mut s = sala_mista();
    let m1 = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let m2 = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Aereo), &c)
        .unwrap();
    let m3 = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let s = pousar(s, m1, translacao(200.0, 1000.0), None);
    // O aéreo fica em cima do lado direito do balcão (x de 1000 a 1800), a 1500 de altura.
    let s = pousar(
        s,
        m2,
        Transformacao::translacao(1000.0, 1000.0, 1500.0),
        None,
    );
    let s = pousar(s, m3, translacao(2000.0, 200.0), None);
    let lista = s.encostos_ao_lado(m3);
    let direita = lista
        .iter()
        .find(|e| e.vizinho == m1 && e.lado == Direita)
        .expect("o lado direito do balcão");
    assert!(direita.livre, "{:?}", direita.avisos);
    assert!(
        !direita.avisos.iter().any(|a| a.contains("fica sobre")),
        "{:?}",
        direita.avisos
    );
}

#[test]
fn balcao_em_l_girado_45_no_lado_ocupa_o_lado() {
    let c = catalogo();
    let mut s = sala_mista();
    let m1 = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let l = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::BalcaoEmL), &c)
        .unwrap();
    let m3 = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let s = pousar(s, m1, translacao(200.0, 1000.0), None);
    let girado = Transformacao {
        translacao: [1300.0, 1000.0, 0.0],
        ..Transformacao::rotacao_z(45.0)
    };
    let s = pousar(s, l, girado, None);
    let s = pousar(s, m3, translacao(2400.0, 200.0), None);
    let lista = s.encostos_ao_lado(m3);
    let direita = lista
        .iter()
        .find(|e| e.vizinho == m1 && e.lado == Direita)
        .expect("o lado direito do balcão");
    assert!(!direita.livre);
    assert!(
        direita
            .avisos
            .iter()
            .any(|a| a.starts_with("fica sobre Balcão em L (")),
        "{:?}",
        direita.avisos
    );
}

#[test]
fn canto_vazio_do_retangulo_girado_nao_conta_como_sobre() {
    // O obstáculo é um balcão girado 45° com o centro na origem: o retângulo dele não chega ao
    // canto (350..1150, 350..928), mas a caixa desse retângulo em planta (os eixos do mundo) chega.
    // O lado não fica sobre ele: a invasão tem de olhar os eixos dos dois retângulos.
    let c = catalogo();
    let mut s = sala_mista();
    let m1 = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let obstaculo = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let m3 = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    // O vizinho acaba em x 350 e o fundo dele em y 928: o lado direito do móvel vai a 350..1150.
    let s = pousar(s, m1, translacao(-450.0, 368.0), None);
    let girado = Transformacao {
        translacao: [-91.2, -474.4, 0.0],
        ..Transformacao::rotacao_z(45.0)
    };
    let s = pousar(s, obstaculo, girado, None);
    let mut s = pousar(s, m3, translacao(2000.0, 200.0), None);
    let lista = s.encostos_ao_lado(m3);
    let direita = lista
        .iter()
        .find(|e| e.vizinho == m1 && e.lado == Direita)
        .expect("o lado direito do vizinho");
    assert!(
        !direita.avisos.iter().any(|a| a.contains("fica sobre")),
        "{:?}",
        direita.avisos
    );
    assert!(direita.livre);
    s.encostar_ao_lado(m3, m1, Direita).unwrap();
    let (x0, _, y0, y1) = caixa_no_mundo(&s, m3);
    assert!(
        perto(x0, 350.0) && perto(y0, 350.0) && perto(y1, 928.0),
        "{}",
        bbox((x0, 0.0, y0, y1))
    );
}

#[test]
fn com_dois_lados_livres_vence_o_mais_perto_de_onde_o_movel_esta() {
    let c = catalogo();
    let mut s = sala_mista();
    let m1 = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let m3 = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let s = pousar(s, m1, translacao(1000.0, 1000.0), None);
    let mut s = pousar(s, m3, translacao(100.0, 1000.0), None);
    let lista = s.encostos_ao_lado(m3);
    assert!(lista.iter().all(|e| e.livre), "{lista:?}");
    let preferido = s.encosto_preferido(m3).expect("o preferido");
    assert_eq!(preferido.lado, Esquerda);
    let menor = lista
        .iter()
        .min_by(|a, b| a.distancia.partial_cmp(&b.distancia).unwrap())
        .expect("a lista");
    assert_eq!(menor.lado, preferido.lado);
    s.encostar_ao_lado(m3, m1, Esquerda).unwrap();
}

#[test]
fn sem_lado_livre_vence_o_mais_perto_e_avisa() {
    let c = catalogo();
    let mut s = sala(&[
        ((0.0, 0.0), (1000.0, 0.0), LadoReferencia::Esquerdo),
        ((1000.0, 0.0), (1000.0, 2500.0), LadoReferencia::Esquerdo),
        ((1000.0, 2500.0), (0.0, 2500.0), LadoReferencia::Esquerdo),
        ((0.0, 0.0), (0.0, 2500.0), LadoReferencia::Direito),
    ]);
    let m1 = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let m3 = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let cima = parede_entre(&s, (1000.0, 2500.0), (0.0, 2500.0));
    no_canto(&mut s, m1, cima, (0.0, 2500.0));
    let s = pousar(s, m3, translacao(0.0, 1000.0), None);
    let preferido = s.encosto_preferido(m3).expect("o preferido");
    assert_eq!(preferido.vizinho, m1);
    assert_eq!(preferido.lado, Esquerda);
    assert!(!preferido.livre, "{preferido:?}");
    assert!(
        preferido.avisos.iter().any(|a| a.contains("passa")),
        "{:?}",
        preferido.avisos
    );
}

#[test]
fn vizinho_sem_parede_faz_o_movel_sair_da_parede() {
    let c = catalogo();
    let mut s = sala_mista();
    let m1 = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let m2 = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let cima = cima(&s);
    let s = pousar(s, m1, translacao(1000.0, 1000.0), None);
    let mut s = pousar(s, m2, translacao(0.0, 1940.0), Some(cima));
    let e = s.encostar_ao_lado(m2, m1, Direita).unwrap();
    assert_eq!(e.parede, None);
    assert_eq!(s.projeto().obter(m2).unwrap().encostado_em, None);
}

#[test]
fn parede_do_vizinho_nao_perpendicular_fica_vazia() {
    let c = catalogo();
    let mut s = sala_mista();
    let m1 = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let m2 = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let cima = cima(&s);
    // Girado 45° e dito encostado na parede de cima: a profundidade não é perpendicular a ela.
    let girado = Transformacao {
        translacao: [1000.0, 2200.0, 0.0],
        ..Transformacao::rotacao_z(45.0)
    };
    let s = pousar(s, m1, girado, Some(cima));
    let lista = s.encostos_ao_lado(m2);
    assert!(!lista.is_empty());
    assert!(
        lista
            .iter()
            .filter(|e| e.vizinho == m1)
            .all(|e| e.parede.is_none()),
        "{lista:?}"
    );
}

#[test]
fn arremate_na_juncao_soma_as_duas_folgas() {
    let c = catalogo();
    let mut s = sala_mista();
    let m1 = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let m2 = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    s.alternar_arremate(m1, 0, LadoDoArremate::Direito, Some(mm(30.0)))
        .unwrap();
    s.alternar_arremate(m2, 0, LadoDoArremate::Esquerdo, Some(mm(20.0)))
        .unwrap();
    let s = pousar(s, m1, translacao(200.0, 1000.0), None);
    let mut s = pousar(s, m2, translacao(2000.0, 200.0), None);
    s.encostar_ao_lado(m2, m1, Direita).unwrap();
    let (_, a1, _, _) = caixa_no_mundo(&s, m1);
    let (b0, _, _, _) = caixa_no_mundo(&s, m2);
    assert!(perto(b0 - a1, 50.0), "folga {}", b0 - a1);
}

#[test]
fn a_ordem_da_lista_e_a_mesma_antes_e_depois_de_encostar() {
    let c = catalogo();
    let mut s = sala_mista();
    let m1 = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let m2 = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let m3 = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let s = pousar(s, m1, translacao(200.0, 1000.0), None);
    let s = pousar(s, m2, translacao(1200.0, 200.0), None);
    let mut s = pousar(s, m3, translacao(2200.0, 1000.0), None);
    let chave = |s: &Sessao| -> Vec<(u32, LadoDoVizinho)> {
        s.encostos_ao_lado(m3)
            .iter()
            .map(|e| (s.projeto().obter(e.vizinho).unwrap().numero, e.lado))
            .collect()
    };
    let antes = chave(&s);
    let mut numeros = antes.clone();
    numeros.sort_by_key(|(n, l)| (*n, *l == Direita));
    assert_eq!(antes, numeros, "fora de ordem: {antes:?}");
    s.encostar_ao_lado(m3, m1, Esquerda).unwrap();
    assert_eq!(chave(&s), antes);
}

#[test]
fn movel_em_l_livre_e_sozinho_dao_lista_vazia_e_a_recusa_certa() {
    let c = catalogo();
    // Um L selecionado: não encosta.
    let mut s = sala_mista();
    let l = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::BalcaoEmL), &c)
        .unwrap();
    let m1 = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let s = pousar(s, m1, translacao(200.0, 1000.0), None);
    let mut s = pousar(s, l, translacao(1300.0, 200.0), None);
    assert!(s.encostos_ao_lado(l).is_empty());
    let erro = mensagem_do_erro(s.encostar_ao_lado(l, m1, Direita).unwrap_err());
    assert_eq!(erro, "só para móvel de um trecho");
    // O L como vizinho não serve: não há o lado dele na lista.
    let m3 = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let mut s = pousar(s, m3, translacao(2400.0, 200.0), None);
    let erro = mensagem_do_erro(s.encostar_ao_lado(m3, l, Direita).unwrap_err());
    assert_eq!(erro, "não há esse lado para encostar (os móveis mudaram)");

    // Um móvel livre (sem receita): também não encosta.
    let (mut s, livre) = com_movel_livre(s, m1);
    assert!(s.encostos_ao_lado(livre).is_empty());
    let erro = mensagem_do_erro(s.encostar_ao_lado(livre, m3, Direita).unwrap_err());
    assert_eq!(erro, "só para móvel de um trecho");

    // Sozinho no ambiente: a lista vazia e a recusa de quem não tem vizinho.
    let mut sozinho = sala_mista();
    let so = sozinho
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    assert!(sozinho.encostos_ao_lado(so).is_empty());
    let erro = mensagem_do_erro(sozinho.encostar_ao_lado(so, so, Direita).unwrap_err());
    assert_eq!(erro, "o ambiente não tem outro móvel");

    // Num outro ambiente: o vizinho de outro ambiente não entra.
    let mut dois = sala_mista();
    let a = dois
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let b = dois
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let (dois, outro) = com_segundo_ambiente(dois);
    let mut dois = dois;
    dois.mudar_ambiente_do_movel(b, outro).unwrap();
    assert!(dois.encostos_ao_lado(a).is_empty());
    let erro = mensagem_do_erro(dois.encostar_ao_lado(a, b, Direita).unwrap_err());
    assert_eq!(erro, "o ambiente não tem outro móvel");
}

#[test]
fn repetir_o_mesmo_lado_nao_cria_passo_e_avisa() {
    let c = catalogo();
    let mut s = sala_mista();
    let m1 = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let m2 = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let cima = cima(&s);
    let mut s = pousar(s, m1, translacao(1000.0, 1000.0), None);
    no_canto(&mut s, m2, cima, (0.0, 2500.0));
    let antes = s.projeto().clone();
    s.encostar_ao_lado(m2, m1, Direita).unwrap();
    s.encostar_ao_lado(m2, m1, Direita).unwrap();
    assert_eq!(s.mensagem(), "Balcão já está encostado nesse lado.");
    assert_eq!(
        s.desfazer().as_deref(),
        Some("Encostar Balcão no móvel ao lado")
    );
    assert_eq!(
        *s.projeto(),
        antes,
        "desfazer volta ao projeto de antes, byte a byte"
    );
    assert_eq!(s.desfazer().as_deref(), Some("Encaixar Balcão no canto"));
}

#[test]
fn desfazer_volta_o_projeto_igual_e_o_nome_do_passo_e_o_do_encostar() {
    let c = catalogo();
    let mut s = sala_mista();
    let m1 = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let m2 = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let cima = cima(&s);
    let mut s = pousar(s, m1, translacao(1000.0, 1000.0), None);
    no_canto(&mut s, m2, cima, (0.0, 2500.0));
    let antes = s.projeto().clone();
    let e = s.encostar_ao_lado(m2, m1, Direita).unwrap();
    assert_eq!(s.mensagem(), "Encostar Balcão no móvel ao lado");
    assert!(e.livre);
    assert_eq!(
        s.desfazer().as_deref(),
        Some("Encostar Balcão no móvel ao lado")
    );
    assert!(*s.projeto() == antes);
}

#[test]
fn so_leitura_recusa_encostar() {
    let c = catalogo();
    let mut s = sala_mista();
    let m1 = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let m2 = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    s.definir_somente_leitura(true);
    assert!(matches!(
        s.encostar_ao_lado(m2, m1, Direita),
        Err(ErroEdicao::SomenteLeitura)
    ));
}

#[test]
fn encosto_preferido_nao_muda_a_lista_nem_grava() {
    let c = catalogo();
    let mut s = sala_mista();
    let m1 = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let m2 = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let s = pousar(s, m1, translacao(1000.0, 1000.0), None);
    let antes = s.projeto().clone();
    let pref: Option<Encosto> = s.encosto_preferido(m2);
    assert!(pref.is_some());
    assert!(*s.projeto() == antes);
}

// ---- Correções W3, rodada 1 ----

/// Uma sala com paredes de fase e altura dadas: `(parede, fase, altura)`.
fn sala_fases(paredes: &[(Trecho, Fase, f64)]) -> Sessao {
    let mut p = Projeto::novo("Encostar");
    p.transacao("Sala", |tx| {
        let ambiente = tx.inserir(Ambiente {
            codigo: 1,
            nome: "Cozinha".into(),
            pe_direito: 2700.0,
            ordem: 0,
            nivel: None,
            etiquetas: vec![],
        });
        for ((a, b, lado), fase, altura) in paredes {
            tx.inserir(Parede {
                ambiente,
                nivel: None,
                inicio: PontoPlanta::novo(a.0, a.1),
                fim: PontoPlanta::novo(b.0, b.1),
                espessura: 150.0,
                altura: *altura,
                lado_referencia: *lado,
                fase: *fase,
                etiquetas: vec![],
                material_face_esquerda: None,
                material_face_direita: None,
            });
        }
        Ok(())
    })
    .unwrap();
    Sessao::com_projeto(p)
}

/// A sala 3000 × 2500 com as paredes de eixo `Centro` (faces de dentro em 0 e 3000 × 0 e 2500).
fn sala_centro() -> Sessao {
    use LadoReferencia::Centro;
    sala(&[
        ((-75.0, -75.0), (3075.0, -75.0), Centro),
        ((3075.0, -75.0), (3075.0, 2575.0), Centro),
        ((3075.0, 2575.0), (-75.0, 2575.0), Centro),
        ((-75.0, 2575.0), (-75.0, -75.0), Centro),
    ])
}

#[test]
fn centro_com_1550_passa_50_e_com_1500_cabe() {
    let c = catalogo();
    for (largura, passa) in [(1550.0, true), (1500.0, false)] {
        let mut s = sala_centro();
        let m1 = s
            .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, 1500.0), &c)
            .unwrap();
        let m2 = s
            .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, largura), &c)
            .unwrap();
        let cima = parede_entre(&s, (3075.0, 2575.0), (-75.0, 2575.0));
        no_canto(&mut s, m1, cima, (0.0, 2500.0));
        let e = s.encostar_ao_lado(m2, m1, Direita).unwrap();
        if passa {
            assert_eq!(e.avisos, vec!["passa 50 mm do fim da parede".to_string()]);
            assert!(!e.livre);
        } else {
            assert!(e.avisos.is_empty(), "{:?}", e.avisos);
            assert!(e.livre);
        }
    }
}

#[test]
fn parede_que_desce_do_canto_nao_conta_como_atravessada() {
    let c = catalogo();
    let s = sala(&[
        ((0.0, 0.0), (3000.0, 0.0), LadoReferencia::Centro),
        ((3000.0, 0.0), (3000.0, -2500.0), LadoReferencia::Centro),
    ]);
    let mut s = s;
    let m1 = s
        .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, 1500.0), &c)
        .unwrap();
    let m2 = s
        .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, 1500.0), &c)
        .unwrap();
    let baixo = parede_entre(&s, (0.0, 0.0), (3000.0, 0.0));
    // Girado 180°, de frente para cima, com o fundo na parede de baixo, em x de 0 a 1500.
    let girado = Transformacao {
        translacao: [1500.0, 560.0, 0.0],
        ..Transformacao::rotacao_z(180.0)
    };
    let mut s = pousar(s, m1, girado, Some(baixo));
    let e = s.encostar_ao_lado(m2, m1, Esquerda).unwrap();
    let (x0, x1, _, _) = caixa_no_mundo(&s, m2);
    assert!(
        perto(x0, 1500.0) && perto(x1, 3000.0),
        "{}",
        bbox((x0, x1, 0.0, 0.0))
    );
    assert!(e.livre, "{:?}", e.avisos);
    assert!(e.avisos.is_empty(), "{:?}", e.avisos);
}

#[test]
fn parede_sem_canto_e_com_um_canto_so_usam_a_ponta_do_eixo() {
    let c = catalogo();
    for com_canto in [false, true] {
        for (vizinho_x, cabe) in [(0.0, true), (1200.0, false)] {
            let mut paredes: Vec<Trecho> =
                vec![((2000.0, 2500.0), (0.0, 2500.0), LadoReferencia::Esquerdo)];
            if com_canto {
                paredes.push(((0.0, 0.0), (0.0, 2500.0), LadoReferencia::Direito));
            }
            let mut s = sala(&paredes);
            let m1 = s
                .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
                .unwrap();
            let m2 = s
                .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
                .unwrap();
            let parede = parede_entre(&s, (2000.0, 2500.0), (0.0, 2500.0));
            let mut s = pousar(s, m1, translacao(vizinho_x, 1940.0), Some(parede));
            let e = s.encostar_ao_lado(m2, m1, Direita).unwrap();
            if cabe {
                assert!(e.avisos.is_empty(), "canto {com_canto}: {:?}", e.avisos);
                assert!(e.livre, "canto {com_canto}");
            } else {
                assert_eq!(
                    e.avisos,
                    vec!["passa 800 mm do fim da parede".to_string()],
                    "canto {com_canto}"
                );
                assert!(!e.livre, "canto {com_canto}");
            }
        }
    }
}

#[test]
fn preferido_vai_ao_vizinho_com_lado_livre_mesmo_com_outro_mais_perto() {
    let c = catalogo();
    let mut s = sala_mista();
    let m1 = s
        .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, 1000.0), &c)
        .unwrap();
    let m2 = s
        .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, 1000.0), &c)
        .unwrap();
    let m3 = s
        .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, 1000.0), &c)
        .unwrap();
    let cima = cima(&s);
    no_canto(&mut s, m1, cima, (0.0, 2500.0));
    let s = pousar(s, m2, translacao(1000.0, 1940.0), Some(cima));
    let s = pousar(s, m3, translacao(0.0, 1000.0), None);
    let pref = s.encosto_preferido(m3).expect("o preferido");
    assert_eq!((pref.vizinho, pref.lado), (m2, Direita));
}

#[test]
fn dois_lados_livres_vence_o_mais_perto_e_e_a_direita() {
    let c = catalogo();
    let mut s = sala_mista();
    let m1 = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let m3 = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let s = pousar(s, m1, translacao(1000.0, 1000.0), None);
    let s = pousar(s, m3, translacao(2000.0, 1000.0), None);
    let lista = s.encostos_ao_lado(m3);
    assert!(lista.iter().all(|e| e.livre), "{lista:?}");
    let pref = s.encosto_preferido(m3).expect("o preferido");
    assert_eq!(pref.lado, Direita);
}

#[test]
fn nenhum_lado_livre_vence_o_mais_perto_com_o_aviso_do_fim_so() {
    let c = catalogo();
    let mut s = sala(&[
        ((0.0, 0.0), (1000.0, 0.0), LadoReferencia::Esquerdo),
        ((1000.0, 0.0), (1000.0, 2500.0), LadoReferencia::Esquerdo),
        ((1000.0, 2500.0), (0.0, 2500.0), LadoReferencia::Esquerdo),
        ((0.0, 0.0), (0.0, 2500.0), LadoReferencia::Direito),
    ]);
    let m1 = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let m3 = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let cima = parede_entre(&s, (1000.0, 2500.0), (0.0, 2500.0));
    no_canto(&mut s, m1, cima, (0.0, 2500.0));
    let s = pousar(s, m3, translacao(600.0, 1000.0), None);
    let pref = s.encosto_preferido(m3).expect("o preferido");
    assert_eq!(pref.vizinho, m1);
    assert_eq!(pref.lado, Direita);
    assert!(!pref.livre);
    // A parede do lado do canto (x = 1000) não conta de novo: só o aviso do fim.
    assert_eq!(
        pref.avisos,
        vec!["passa 600 mm do fim da parede".to_string()]
    );
}

#[test]
fn movel_ja_na_parede_nao_usa_a_chave_da_parede_e_vai_pela_distancia() {
    let c = catalogo();
    let mut s = sala_mista();
    let m1 = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let m2 = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let m3 = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let cima = cima(&s);
    no_canto(&mut s, m1, cima, (0.0, 2500.0));
    let s = pousar(s, m2, translacao(1200.0, 1000.0), None);
    let s = pousar(s, m3, translacao(2200.0, 1940.0), Some(cima));
    let pref = s.encosto_preferido(m3).expect("o preferido");
    assert_eq!(pref.vizinho, m2);
}

#[test]
fn vizinho_deitado_nao_e_candidato() {
    let c = catalogo();
    let mut s = sala_mista();
    let m1 = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let m2 = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let deitado = Transformacao {
        translacao: [1000.0, 1000.0, 0.0],
        rotacao: [[1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]],
    };
    let mut s = pousar(s, m1, deitado, None);
    assert!(s.encostos_ao_lado(m2).iter().all(|e| e.vizinho != m1));
    let erro = mensagem_do_erro(s.encostar_ao_lado(m2, m1, Direita).unwrap_err());
    assert_eq!(erro, "nenhum móvel do ambiente serve de vizinho");
}

#[test]
fn fim_atravessa_sobre_e_porta_saem_nesta_ordem() {
    let c = catalogo();
    // Parede de cima de 1200 com o canto da esquerda; uma divisória em x de 1250 a 1400 cruza o
    // móvel, que passa 400 do fim aberto (x = 1200) e fica sobre um balcão.
    let s = sala_fases(&[
        (
            ((1200.0, 2500.0), (0.0, 2500.0), LadoReferencia::Esquerdo),
            Fase::Existente,
            2700.0,
        ),
        (
            ((0.0, 0.0), (0.0, 2500.0), LadoReferencia::Direito),
            Fase::Existente,
            2700.0,
        ),
        (
            ((1400.0, 2500.0), (1400.0, 1000.0), LadoReferencia::Esquerdo),
            Fase::Existente,
            2700.0,
        ),
    ]);
    let mut s = com_abertura(s, (1200.0, 2500.0), (0.0, 2500.0), |p| {
        abertura_na(p, TipoAbertura::Porta, 0.0, 400.0, 0.0, 2100.0)
    });
    let m1 = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let m3 = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let obst = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let parede = parede_entre(&s, (1200.0, 2500.0), (0.0, 2500.0));
    let s = pousar(s, obst, translacao(1300.0, 1940.0), None);
    let mut s = s;
    no_canto(&mut s, m1, parede, (0.0, 2500.0));
    let e = s.encostar_ao_lado(m3, m1, Direita).unwrap();
    assert_eq!(
        e.avisos,
        vec![
            "passa 400 mm do fim da parede".to_string(),
            "atravessa uma parede".to_string(),
            format!("fica sobre {}", s.nome_com_numero(obst)),
            "trecho A cobre a porta da parede de (1200, 2500) a (0, 2500), de 0 a 400 mm do início"
                .to_string(),
        ]
    );
    assert!(!e.livre);
}

#[test]
fn encostado_na_parede_do_fundo_nunca_atravessa() {
    let c = catalogo();
    let mut s = sala_mista();
    let m1 = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let m2 = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let m3 = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let cima = cima(&s);
    no_canto(&mut s, m1, cima, (0.0, 2500.0));
    let s = pousar(s, m2, translacao(1000.0, 1000.0), None);
    let s = pousar(s, m3, translacao(2000.0, 1940.0), Some(cima));
    for e in s.encostos_ao_lado(m3) {
        assert!(
            !e.avisos.iter().any(|a| a.contains("atravessa")),
            "{:?}",
            e.avisos
        );
    }
}

#[test]
fn passa_do_canto_e_entra_na_parede_do_lado_so_avisa_o_fim() {
    let c = catalogo();
    let mut s = sala_mista();
    let m1 = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let m2 = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let cima = cima(&s);
    let mut s = pousar(s, m1, translacao(0.0, 1940.0), Some(cima));
    let e = s.encostar_ao_lado(m2, m1, Esquerda).unwrap();
    assert_eq!(e.avisos, vec!["passa 800 mm do fim da parede".to_string()]);
}

#[test]
fn arremate_de_fora_conta_no_fim_da_parede() {
    let c = catalogo();
    let mut s = sala_mista();
    let m1 = s
        .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, 1500.0), &c)
        .unwrap();
    let m2 = s
        .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, 1500.0), &c)
        .unwrap();
    s.alternar_arremate(m2, 0, LadoDoArremate::Direito, Some(mm(30.0)))
        .unwrap();
    let cima = cima(&s);
    no_canto(&mut s, m1, cima, (0.0, 2500.0));
    let e = s.encostar_ao_lado(m2, m1, Direita).unwrap();
    assert_eq!(e.avisos, vec!["passa 30 mm do fim da parede".to_string()]);
    assert!(!e.livre);
}

#[test]
fn so_um_l_no_ambiente_nao_serve_de_vizinho() {
    let c = catalogo();
    let mut s = sala_mista();
    let l = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::BalcaoEmL), &c)
        .unwrap();
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let erro = mensagem_do_erro(s.encostar_ao_lado(m, l, Direita).unwrap_err());
    assert_eq!(erro, "nenhum móvel do ambiente serve de vizinho");
}

#[test]
fn divisoria_em_t_atravessa_ate_a_face_e_some_se_demolida_ou_baixa() {
    let c = catalogo();
    // (fase da divisória, altura da divisória, largura do segundo, z do segundo, deve ser livre)
    let casos = [
        (Fase::Existente, 2700.0, 2000.0, 0.0, false),
        (Fase::Existente, 2700.0, 1350.0, 0.0, true),
        (Fase::Demolir, 2700.0, 2000.0, 0.0, true),
        (Fase::Existente, 1000.0, 2000.0, 1500.0, true),
    ];
    for (fase, altura, largura, z, livre) in casos {
        let s = sala_fases(&[
            (
                ((6000.0, 2500.0), (0.0, 2500.0), LadoReferencia::Esquerdo),
                Fase::Existente,
                2700.0,
            ),
            (
                ((0.0, 0.0), (0.0, 2500.0), LadoReferencia::Direito),
                Fase::Existente,
                2700.0,
            ),
            (
                ((3000.0, 2500.0), (3000.0, 0.0), LadoReferencia::Esquerdo),
                fase,
                altura,
            ),
        ]);
        let mut s = s;
        let m1 = s
            .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, 1500.0), &c)
            .unwrap();
        let m2 = s
            .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, largura), &c)
            .unwrap();
        let cima = parede_entre(&s, (6000.0, 2500.0), (0.0, 2500.0));
        no_canto(&mut s, m1, cima, (0.0, 2500.0));
        let s = pousar(s, m2, Transformacao::translacao(1500.0, 1940.0, z), None);
        let mut s = s;
        let e = s.encostar_ao_lado(m2, m1, Direita).unwrap();
        assert_eq!(
            e.livre, livre,
            "fase {fase:?}, altura {altura}, largura {largura}: {:?}",
            e.avisos
        );
        if !livre {
            assert!(
                e.avisos.iter().any(|a| a == "atravessa uma parede"),
                "{:?}",
                e.avisos
            );
        }
    }
}

#[test]
fn movel_livre_com_chapa_manual_no_lado_fica_sobre_e_nao_vira_vizinho() {
    let c = catalogo();
    let mut s = sala_mista();
    let vizinho = s
        .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, 800.0), &c)
        .unwrap();
    let encosta = s
        .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, 800.0), &c)
        .unwrap();
    let s = pousar(s, vizinho, translacao(200.0, 1000.0), None);
    // A chapa de 800 × 500 × 18 fica em X de 1100 a 1900 e em Z de 100 a 118: na altura do balcão.
    let (s, livre) = com_movel_com_chapa_manual(
        s,
        vizinho,
        Transformacao::translacao(1100.0, 1000.0, 100.0),
        mm(800.0),
        mm(500.0),
        mm(18.0),
    );
    let nome = s.nome_com_numero(livre);
    let lista = s.encostos_ao_lado(encosta);
    assert!(
        lista.iter().all(|e| e.vizinho != livre),
        "o móvel livre não é vizinho: {:?}",
        lista.iter().map(|e| e.rotulo.clone()).collect::<Vec<_>>()
    );
    let e = lista
        .iter()
        .find(|e| e.vizinho == vizinho && e.lado == Direita)
        .expect("o lado direito do balcão");
    assert!(!e.livre, "{:?}", e.avisos);
    assert!(
        e.avisos.iter().any(|a| a == &format!("fica sobre {nome}")),
        "{:?}",
        e.avisos
    );
}

#[test]
fn vizinho_sem_parede_que_cruza_a_parede_atravessa() {
    let c = catalogo();
    let mut s = sala_mista();
    let vizinho = s
        .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, 800.0), &c)
        .unwrap();
    let m = s
        .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, 800.0), &c)
        .unwrap();
    // O vizinho acaba em x 2900; o móvel à direita vai de 2900 a 3700 e cruza a parede de x 3000.
    let s = pousar(s, vizinho, translacao(2100.0, 1000.0), None);
    let lista = s.encostos_ao_lado(m);
    let e = lista
        .iter()
        .find(|e| e.vizinho == vizinho && e.lado == Direita)
        .expect("o lado direito do vizinho");
    assert_eq!(e.parede, None);
    assert_eq!(e.avisos, vec!["atravessa uma parede".to_string()]);
    assert!(!e.livre);
}

#[test]
fn arremate_de_fora_na_divisoria_em_t_faz_atravessar() {
    let c = catalogo();
    // (com arremate direito de 30 mm no móvel que encosta, deve ser livre)
    for (com_arremate, livre) in [(false, true), (true, false)] {
        let mut s = sala_fases(&[
            (
                ((6000.0, 2500.0), (0.0, 2500.0), LadoReferencia::Esquerdo),
                Fase::Existente,
                2700.0,
            ),
            (
                ((0.0, 0.0), (0.0, 2500.0), LadoReferencia::Direito),
                Fase::Existente,
                2700.0,
            ),
            (
                ((3000.0, 2500.0), (3000.0, 0.0), LadoReferencia::Esquerdo),
                Fase::Existente,
                2700.0,
            ),
        ]);
        let m1 = s
            .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, 1500.0), &c)
            .unwrap();
        let m2 = s
            .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, 1350.0), &c)
            .unwrap();
        if com_arremate {
            s.alternar_arremate(m2, 0, LadoDoArremate::Direito, Some(mm(30.0)))
                .unwrap();
        }
        let cima = parede_entre(&s, (6000.0, 2500.0), (0.0, 2500.0));
        no_canto(&mut s, m1, cima, (0.0, 2500.0));
        let mut s = pousar(s, m2, Transformacao::translacao(1500.0, 1940.0, 0.0), None);
        let e = s.encostar_ao_lado(m2, m1, Direita).unwrap();
        assert_eq!(e.livre, livre, "arremate {com_arremate}: {:?}", e.avisos);
        if com_arremate {
            assert_eq!(e.avisos, vec!["atravessa uma parede".to_string()]);
        }
    }
}

#[test]
fn arremate_de_fora_a_esquerda_passa_do_fim_da_parede() {
    let c = catalogo();
    // (com arremate esquerdo de 30 mm no móvel que encosta, deve ser livre)
    for (com_arremate, livre) in [(false, true), (true, false)] {
        let mut s = sala_mista();
        let m1 = s
            .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, 1500.0), &c)
            .unwrap();
        let m2 = s
            .inserir_movel_de_partida(&pedido_com_largura(PontoDePartida::Balcao, 1500.0), &c)
            .unwrap();
        if com_arremate {
            s.alternar_arremate(m2, 0, LadoDoArremate::Esquerdo, Some(mm(30.0)))
                .unwrap();
        }
        let cima = cima(&s);
        no_canto(&mut s, m1, cima, (3000.0, 2500.0));
        let e = s.encostar_ao_lado(m2, m1, Esquerda).unwrap();
        assert_eq!(e.livre, livre, "arremate {com_arremate}: {:?}", e.avisos);
        if com_arremate {
            assert_eq!(e.avisos, vec!["passa 30 mm do fim da parede".to_string()]);
        }
    }
}

#[test]
fn movel_inexistente_recusa() {
    let c = catalogo();
    let mut outra = sala_mista();
    let fantasma = outra
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let mut s = sala_mista();
    let m1 = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    assert!(matches!(
        s.encostar_ao_lado(fantasma, m1, Direita),
        Err(ErroEdicao::MovelInexistente)
    ));
}

#[test]
fn juncao_a_esquerda_soma_o_arremate_esquerdo_do_vizinho_e_o_direito_do_movel() {
    let c = catalogo();
    let mut s = sala_mista();
    let m1 = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let m2 = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    s.alternar_arremate(m1, 0, LadoDoArremate::Esquerdo, Some(mm(30.0)))
        .unwrap();
    s.alternar_arremate(m2, 0, LadoDoArremate::Direito, Some(mm(20.0)))
        .unwrap();
    let s = pousar(s, m1, translacao(1000.0, 1000.0), None);
    let mut s = pousar(s, m2, translacao(0.0, 200.0), None);
    s.encostar_ao_lado(m2, m1, Esquerda).unwrap();
    let (x0_1, _, _, _) = caixa_no_mundo(&s, m1);
    let (_, x1_2, _, _) = caixa_no_mundo(&s, m2);
    assert!(perto(x0_1 - x1_2, 50.0), "folga {}", x0_1 - x1_2);
}

#[test]
fn motivo_sem_encosto_tem_a_frase_de_cada_caso_e_none_com_vizinho() {
    let c = catalogo();
    // Balcão em L não encosta: "só para móvel de um trecho".
    let mut s = sala_mista();
    let l = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::BalcaoEmL), &c)
        .unwrap();
    assert_eq!(s.motivo_sem_encosto(l), Some("só para móvel de um trecho"));
    assert_eq!(
        mensagem_do_erro(s.encostar_ao_lado(l, l, Direita).unwrap_err()),
        "só para móvel de um trecho"
    );

    // Um balcão sozinho no ambiente: "o ambiente não tem outro móvel".
    let mut s = sala_mista();
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    assert_eq!(
        s.motivo_sem_encosto(m),
        Some("o ambiente não tem outro móvel")
    );
    assert_eq!(
        mensagem_do_erro(s.encostar_ao_lado(m, m, Direita).unwrap_err()),
        "o ambiente não tem outro móvel"
    );

    // Balcão com um L de vizinho: o L não serve, então "nenhum móvel do ambiente serve de vizinho".
    let mut s = sala_mista();
    s.inserir_movel_de_partida(&pedido(PontoDePartida::BalcaoEmL), &c)
        .unwrap();
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    assert_eq!(
        s.motivo_sem_encosto(m),
        Some("nenhum móvel do ambiente serve de vizinho")
    );

    // Dois balcões: há encosto, então não há motivo.
    let mut s = sala_mista();
    let m1 = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    s.inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    assert_eq!(s.motivo_sem_encosto(m1), None);
    // Móvel inexistente: sem motivo também.
    let mut outra = sala_mista();
    let fantasma = outra
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    assert_eq!(s.motivo_sem_encosto(fantasma), None);
}
