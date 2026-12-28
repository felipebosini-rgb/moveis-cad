//! Encaixe do móvel no canto das paredes (F2b-2, §3): a sessão lista os encaixes, encaixa num
//! canto e desfaz. A posição final é conferida em números: a caixa das chapas no mundo encosta
//! nas faces de dentro das duas paredes e fica dentro do cômodo.

use catalogo::CatalogoDaEmpresa;
use chapas::geometria::caixa_envolvente;
use editor::{ErroEdicao, PedidoDeInsercao, PontoDePartida, Sessao};
use modelo::{
    Abertura, Ambiente, Fase, Id, ItemFerragem, LadoDoArremate, LadoDoTamponamento, LadoReferencia,
    Material, Medida, Movel, Parede, PontoPlanta, Projeto, RegraFuracao, TipoAbertura,
    TipoMaterial,
};

const TOL: f64 = 1e-6;

fn perto(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-3
}

/// Uma parede da sala: `(inicio, fim, lado de referência)`.
type Trecho = ((f64, f64), (f64, f64), LadoReferencia);

/// Uma sala com as paredes dadas, `(inicio, fim, lado)` cada uma, em um ambiente só.
fn sala(paredes: &[Trecho]) -> Sessao {
    let mut p = Projeto::novo("Encaixe");
    p.transacao("Sala", |tx| {
        let ambiente = tx.inserir(Ambiente {
            codigo: 0,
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

/// A sala 3000 × 2500 (interior em x ∈ [0, 3000], y ∈ [0, 2500]) com os eixos na face de dentro
/// e os três lados `Esquerdo` e um `Direito`: os dois usam o eixo de dentro, o terceiro o de fora.
fn sala_mista() -> Sessao {
    use LadoReferencia::{Direito, Esquerdo};
    sala(&[
        ((0.0, 0.0), (3000.0, 0.0), Esquerdo),
        ((3000.0, 0.0), (3000.0, 2500.0), Esquerdo),
        ((3000.0, 2500.0), (0.0, 2500.0), Esquerdo),
        ((0.0, 0.0), (0.0, 2500.0), Direito),
    ])
}

/// A `sala_mista` com uma abertura na parede de baixo (y = 0, a do fundo do balcão no canto da
/// origem), feita por `abertura(parede)`.
fn sala_com_abertura(abertura: impl Fn(Id<Parede>) -> Abertura) -> Sessao {
    use LadoReferencia::{Direito, Esquerdo};
    let paredes: [Trecho; 4] = [
        ((0.0, 0.0), (3000.0, 0.0), Esquerdo),
        ((3000.0, 0.0), (3000.0, 2500.0), Esquerdo),
        ((3000.0, 2500.0), (0.0, 2500.0), Esquerdo),
        ((0.0, 0.0), (0.0, 2500.0), Direito),
    ];
    let mut p = Projeto::novo("Encaixe");
    p.transacao("Sala", |tx| {
        let ambiente = tx.inserir(Ambiente {
            codigo: 0,
            nome: "Cozinha".into(),
            pe_direito: 2700.0,
            ordem: 0,
            nivel: None,
            etiquetas: vec![],
        });
        let mut de_baixo = None;
        for (a, b, lado) in paredes {
            let id = tx.inserir(Parede {
                ambiente,
                nivel: None,
                inicio: PontoPlanta::novo(a.0, a.1),
                fim: PontoPlanta::novo(b.0, b.1),
                espessura: 150.0,
                altura: 2700.0,
                lado_referencia: lado,
                fase: Fase::Existente,
                etiquetas: vec![],
                material_face_esquerda: None,
                material_face_direita: None,
            });
            if a == (0.0, 0.0) && b == (3000.0, 0.0) {
                de_baixo = Some(id);
            }
        }
        tx.inserir(abertura(de_baixo.expect("a parede de baixo")));
        Ok(())
    })
    .unwrap();
    Sessao::com_projeto(p)
}

/// O aviso do encaixe no canto da origem (o de baixo à esquerda, com a parede de baixo do fundo)
/// que mencione `texto`, se houver.
fn aviso_no_canto_da_origem(s: &Sessao, m: Id<Movel>, texto: &str) -> Option<String> {
    let parede_de_baixo = s
        .projeto()
        .paredes()
        .iter()
        .find(|(_, p)| {
            p.inicio == PontoPlanta::novo(0.0, 0.0) && p.fim == PontoPlanta::novo(3000.0, 0.0)
        })
        .map(|(id, _)| id)
        .expect("a parede de baixo");
    s.encaixes_no_canto(m)
        .into_iter()
        .find(|e| {
            e.parede_do_fundo == parede_de_baixo && perto(e.ponto[0], 0.0) && perto(e.ponto[1], 0.0)
        })
        .expect("o canto da origem")
        .avisos
        .into_iter()
        .find(|a| a.contains(texto))
}

/// Uma abertura da parede dada (`tipo`, de `posicao` por `largura`, com o peitoril e a altura).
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

#[test]
fn trecho_que_cobre_a_porta_da_parede_em_que_encosta_avisa_no_encaixe() {
    // A porta vai de 300 a 1100 mm; o balcão de 800 no canto da origem cobre essa faixa.
    let mut s =
        sala_com_abertura(|p| abertura_na(p, TipoAbertura::Porta, 300.0, 800.0, 0.0, 2100.0));
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &catalogo())
        .unwrap();
    let aviso = aviso_no_canto_da_origem(&s, m, "cobre a porta").expect("o aviso da porta");
    assert_eq!(
        aviso,
        "trecho A cobre a porta da parede de (0, 0) a (3000, 0), de 300 a 1100 mm do início"
    );
    // O aviso não impede o encaixe: o móvel vai para o canto.
    let encaixe = encaixar_na_lista(&mut s, m, 0);
    assert!(encaixe.is_ok(), "{encaixe:?}");
}

#[test]
fn porta_que_o_trecho_nao_alcanca_ou_demolida_nao_avisa() {
    // De 2000 a 2800: o canto da origem (0 a 800) não a alcança.
    let mut longe =
        sala_com_abertura(|p| abertura_na(p, TipoAbertura::Porta, 2000.0, 800.0, 0.0, 2100.0));
    let m = longe
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &catalogo())
        .unwrap();
    assert_eq!(aviso_no_canto_da_origem(&longe, m, "cobre a porta"), None);
    // A mesma porta, de 300 a 1100, mas demolida: some da obra e não conta.
    let mut demolida = sala_com_abertura(|p| Abertura {
        fase: Fase::Demolir,
        ..abertura_na(p, TipoAbertura::Porta, 300.0, 800.0, 0.0, 2100.0)
    });
    let m = demolida
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &catalogo())
        .unwrap();
    assert_eq!(
        aviso_no_canto_da_origem(&demolida, m, "cobre a porta"),
        None
    );
}

#[test]
fn janela_com_peitoril_abaixo_do_topo_do_movel_avisa_e_acima_nao() {
    // O balcão tem 720 de altura. Peitoril de 600: a janela começa dentro da altura do móvel.
    let mut baixa =
        sala_com_abertura(|p| abertura_na(p, TipoAbertura::Janela, 100.0, 600.0, 600.0, 900.0));
    let m = baixa
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &catalogo())
        .unwrap();
    let aviso = aviso_no_canto_da_origem(&baixa, m, "cobre a janela").expect("o aviso da janela");
    assert!(aviso.contains("peitoril de 600 mm"), "{aviso}");
    // Peitoril de 1000, acima do topo: não avisa.
    let mut alta =
        sala_com_abertura(|p| abertura_na(p, TipoAbertura::Janela, 100.0, 600.0, 1000.0, 900.0));
    let m = alta
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &catalogo())
        .unwrap();
    assert_eq!(aviso_no_canto_da_origem(&alta, m, "cobre a janela"), None);
}

/// A mesma sala com os eixos no meio da espessura (`Centro`), 75 mm para fora da face de dentro.
fn sala_centro() -> Sessao {
    use LadoReferencia::Centro;
    sala(&[
        ((-75.0, -75.0), (3075.0, -75.0), Centro),
        ((3075.0, -75.0), (3075.0, 2575.0), Centro),
        ((3075.0, 2575.0), (-75.0, 2575.0), Centro),
        ((-75.0, 2575.0), (-75.0, -75.0), Centro),
    ])
}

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

/// O móvel encaixado: a caixa dentro do cômodo (0..3000, 0..2500) e encostada nas faces de dentro
/// do canto escolhido (uma aresta da caixa em cada eixo do ponto do canto).
fn confere_encostado_no_canto(s: &Sessao, m: Id<Movel>, ponto: [f64; 2]) -> (f64, f64, f64, f64) {
    let (x0, x1, y0, y1) = caixa_no_mundo(s, m);
    assert!(
        x0 >= -TOL && x1 <= 3000.0 + TOL && y0 >= -TOL && y1 <= 2500.0 + TOL,
        "fora da sala: {:?}",
        (x0, x1, y0, y1)
    );
    let encosta_x = perto(x0, ponto[0]) || perto(x1, ponto[0]);
    let encosta_y = perto(y0, ponto[1]) || perto(y1, ponto[1]);
    assert!(
        encosta_x && encosta_y,
        "não encosta no canto {ponto:?}: {:?}",
        (x0, x1, y0, y1)
    );
    (x0, x1, y0, y1)
}

/// A parede do projeto com esse início e esse fim (a ordem da tabela não importa).
fn parede_entre(s: &Sessao, inicio: (f64, f64), fim: (f64, f64)) -> Id<Parede> {
    s.projeto()
        .paredes()
        .iter()
        .find(|(_, p)| (p.inicio.x, p.inicio.y) == inicio && (p.fim.x, p.fim.y) == fim)
        .map(|(id, _)| id)
        .expect("parede do canto")
}

/// Encaixa no canto que está na posição `i` da lista (0 = o mais perto), pela identidade dele.
fn encaixar_na_lista(
    s: &mut Sessao,
    m: Id<Movel>,
    i: usize,
) -> Result<editor::encaixe::Encaixe, ErroEdicao> {
    let e = s
        .encaixes_no_canto(m)
        .into_iter()
        .nth(i)
        .expect("há o canto na lista");
    s.encaixar_no_canto(m, e.parede_do_fundo, e.parede_do_lado)
}

fn bbox(c: (f64, f64, f64, f64)) -> String {
    format!("[{:.1}, {:.1}] × [{:.1}, {:.1}]", c.0, c.1, c.2, c.3)
}

#[test]
fn a_lista_de_encaixes_vem_em_ordem_de_distancia_e_tem_duas_atribuicoes_por_canto() {
    let mut s = sala_mista();
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &catalogo())
        .unwrap();
    let lista = s.encaixes_no_canto(m);
    // Quatro cantos, duas atribuições cada (o balcão é de um trecho, sem virada).
    assert_eq!(lista.len(), 8, "{lista:?}");
    for par in lista.windows(2) {
        assert!(
            par[0].distancia <= par[1].distancia + TOL,
            "fora de ordem: {} > {}",
            par[0].distancia,
            par[1].distancia
        );
    }
}

#[test]
fn balcao_de_um_trecho_encaixa_no_canto_e_desfaz_a_posicao_anterior() {
    let mut s = sala_mista();
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &catalogo())
        .unwrap();
    let antes = s.projeto().obter(m).unwrap().posicao;
    let encaixe = encaixar_na_lista(&mut s, m, 0).unwrap();
    let (x0, x1, y0, y1) = confere_encostado_no_canto(&s, m, encaixe.ponto);
    // Balcão 800 × 560 com a frente de 18 mm à frente do corpo: 800 × 578 no mundo, com uma das
    // duas atribuições (o lado da frente sai para a sala).
    assert!(
        perto(x1 - x0, 800.0) && perto(y1 - y0, 578.0)
            || perto(x1 - x0, 578.0) && perto(y1 - y0, 800.0),
        "{}",
        bbox((x0, x1, y0, y1))
    );
    assert!(
        perto(encaixe.ponto[0], 0.0) && perto(encaixe.ponto[1], 0.0),
        "{:?}",
        encaixe.ponto
    );
    // A altura (Z) não muda.
    assert!(perto(
        s.projeto().obter(m).unwrap().posicao.translacao[2],
        antes.translacao[2]
    ));
    // Um passo de desfazer volta a posição.
    assert_eq!(s.desfazer().as_deref(), Some("Encaixar Balcão no canto"));
    assert_eq!(s.projeto().obter(m).unwrap().posicao, antes);
}

#[test]
fn balcao_em_l_direita_encosta_o_fundo_do_trecho_que_para_na_parede_do_lado() {
    let c = catalogo();
    let mut s = sala_mista();
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::BalcaoEmL), &c)
        .unwrap();
    let lista = s.encaixes_no_canto(m);
    // Virada Direita: só encosta pelo lado xmax (o fundo do trecho B), então uma atribuição por canto.
    assert!(!lista.is_empty());
    assert!(
        lista
            .iter()
            .all(|e| e.lado == editor::encaixe::LadoDoMovel::XMax),
        "{lista:?}"
    );
    let encaixe = encaixar_na_lista(&mut s, m, 0).unwrap();
    let (x0, x1, y0, y1) = confere_encostado_no_canto(&s, m, encaixe.ponto);
    // O L: A 1500 de comprimento e 560 de fundo, e B 1000 em frente de A com a régua de 50 mm
    // entre os dois (560 + 50 + 1000 = 1610 no sentido de B). No canto (0,0): 1500 × 1610, com o
    // fundo de B na parede da esquerda.
    assert!(
        perto(x1 - x0, 1500.0) && perto(y1 - y0, 1610.0)
            || perto(x1 - x0, 1610.0) && perto(y1 - y0, 1500.0),
        "{}",
        bbox((x0, x1, y0, y1))
    );
}

#[test]
fn balcao_em_l_esquerda_so_encosta_pelo_xmin() {
    let c = catalogo();
    let mut s = sala_mista();
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::BalcaoEmL), &c)
        .unwrap();
    s.editar_movel(
        m,
        editor::EdicaoDoMovel::Cantos(vec![modelo::Canto {
            virada: modelo::Lado::Esquerda,
            passa: modelo::Passa::Primeiro,
            tipo: modelo::TipoDeCanto::Cego,
            regua: Medida::ZERO,
        }]),
    )
    .unwrap();
    let lista = s.encaixes_no_canto(m);
    assert!(!lista.is_empty());
    assert!(
        lista
            .iter()
            .all(|e| e.lado == editor::encaixe::LadoDoMovel::XMin),
        "{lista:?}"
    );
    let encaixe = encaixar_na_lista(&mut s, m, 0).unwrap();
    confere_encostado_no_canto(&s, m, encaixe.ponto);
}

#[test]
fn roupeiro_em_u_encosta_nas_duas_pontas_do_canto_e_avisa_a_asa_oposta() {
    let c = catalogo();
    let mut s = sala_mista();
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::RoupeiroEmU), &c)
        .unwrap();
    let baixo = parede_entre(&s, (0.0, 0.0), (3000.0, 0.0));
    let esquerda = parede_entre(&s, (0.0, 0.0), (0.0, 2500.0));
    let lista = s.encaixes_no_canto(m);
    let no_canto = |fundo: Id<Parede>| {
        lista
            .iter()
            .position(|e| {
                perto(e.ponto[0], 0.0) && perto(e.ponto[1], 0.0) && e.parede_do_fundo == fundo
            })
            .unwrap()
    };
    // Com a parede de baixo como fundo, a asa cai na parede da direita (x = 3000): sobra de
    // 3000 − 1800 = 1200 mm. Com a da esquerda, a asa vai até a de cima (y = 2500): 700 mm.
    let de_baixo = &lista[no_canto(baixo)];
    assert!(
        de_baixo
            .avisos
            .iter()
            .any(|a| a.contains("sobra de 1200 mm")),
        "{:?}",
        de_baixo.avisos
    );
    let da_esquerda = &lista[no_canto(esquerda)];
    assert!(
        da_esquerda
            .avisos
            .iter()
            .any(|a| a.contains("sobra de 700 mm")),
        "{:?}",
        da_esquerda.avisos
    );
    let encaixe = encaixar_na_lista(&mut s, m, no_canto(baixo)).unwrap();
    confere_encostado_no_canto(&s, m, encaixe.ponto);
    let (x0, x1, y0, y1) = caixa_no_mundo(&s, m);
    // U aberto com a coluna de canto (régua 50 de fábrica): B de 1800 com 600 de profundidade, e
    // as asas de 1000 com a folga de 50 mm da coluna (600 + 50 + 1000 = 1650 no sentido das
    // asas): 1800 × 1650.
    assert!(
        perto(x1 - x0, 1800.0) && perto(y1 - y0, 1650.0)
            || perto(x1 - x0, 1650.0) && perto(y1 - y0, 1800.0),
        "{}",
        bbox((x0, x1, y0, y1))
    );
}

#[test]
fn a_sala_centro_eixos_fora_da_face_encaixa_na_face_de_dentro() {
    let mut s = sala_centro();
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &catalogo())
        .unwrap();
    assert_eq!(s.encaixes_no_canto(m).len(), 8);
    let encaixe = encaixar_na_lista(&mut s, m, 0).unwrap();
    // As quinas do cômodo (interior) são os cantos: o ponto do canto é uma delas.
    let quinas = [[0.0, 0.0], [3000.0, 0.0], [3000.0, 2500.0], [0.0, 2500.0]];
    assert!(
        quinas
            .iter()
            .any(|q| perto(q[0], encaixe.ponto[0]) && perto(q[1], encaixe.ponto[1])),
        "{:?}",
        encaixe.ponto
    );
    confere_encostado_no_canto(&s, m, encaixe.ponto);
}

#[test]
fn ambiente_sem_paredes_nao_tem_canto_e_recusa() {
    let mut s = Sessao::nova();
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &catalogo())
        .unwrap();
    assert!(s.encaixes_no_canto(m).is_empty());
    match s.encaixar_no_canto(m, Id::novo(), Id::novo()) {
        Err(ErroEdicao::Encaixe(frase)) => assert_eq!(frase, "o ambiente não tem cantos de parede"),
        outro => panic!("devia recusar: {outro:?}"),
    }
}

#[test]
fn canto_que_nao_e_da_lista_recusa_sem_mudar_o_movel() {
    let mut s = sala_mista();
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &catalogo())
        .unwrap();
    let antes = s.projeto().obter(m).unwrap().clone();
    assert!(matches!(
        s.encaixar_no_canto(m, Id::novo(), Id::novo()),
        Err(ErroEdicao::Encaixe(_))
    ));
    assert_eq!(*s.projeto().obter(m).unwrap(), antes);
}

/// Duas paredes só: o fundo de 3000 (embaixo) e a do lado de 900 (à esquerda), com o canto (0, 0).
fn sala_com_lado_de_900() -> Sessao {
    use LadoReferencia::{Direito, Esquerdo};
    sala(&[
        ((0.0, 0.0), (3000.0, 0.0), Esquerdo),
        ((0.0, 0.0), (0.0, 900.0), Direito),
    ])
}

#[test]
fn o_trecho_que_para_e_conferido_contra_a_parede_do_lado_e_nao_a_do_fundo() {
    // O L de 1610 mm de comprimento (A 1500 passa ao longo do fundo; B 1000 para e segue 560 + 50
    // a partir do canto): com a parede do lado de 900, B não cabe. Com a de 2500, cabe.
    let c = catalogo();
    let mut curta = sala_com_lado_de_900();
    let m = curta
        .inserir_movel_de_partida(&pedido(PontoDePartida::BalcaoEmL), &c)
        .unwrap();
    let baixo = parede_entre(&curta, (0.0, 0.0), (3000.0, 0.0));
    let lado = parede_entre(&curta, (0.0, 0.0), (0.0, 900.0));
    let no_canto = curta
        .encaixes_no_canto(m)
        .into_iter()
        .find(|e| e.parede_do_fundo == baixo && e.parede_do_lado == lado)
        .expect("o canto de baixo com a parede do lado");
    assert_eq!(
        no_canto.avisos,
        vec!["trecho B (1610 mm) é mais comprido que a parede em que encosta (900 mm)".to_owned()],
        "{:?}",
        no_canto.avisos
    );
    let mut longa = sala_mista();
    let m = longa
        .inserir_movel_de_partida(&pedido(PontoDePartida::BalcaoEmL), &c)
        .unwrap();
    assert!(
        longa
            .encaixes_no_canto(m)
            .iter()
            .all(|e| e.avisos.is_empty()),
        "{:?}",
        longa.encaixes_no_canto(m)
    );
}

#[test]
fn encaixar_grava_o_encosto_na_parede_do_fundo_e_o_movel_aparece_na_elevacao() {
    use cad2d::vistas::{Olhar, ParametrosVista, gerar_elevacao};
    let mut s = sala_mista();
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &catalogo())
        .unwrap();
    let baixo = parede_entre(&s, (0.0, 0.0), (3000.0, 0.0));
    let par = ParametrosVista::default();
    // Quantos móveis a elevação da parede mostra, de qualquer lado (só o lado da sala mostra).
    let vistos = |s: &Sessao, parede: Id<Parede>| {
        [Olhar::ParaDireita, Olhar::ParaEsquerda]
            .into_iter()
            .map(|o| gerar_elevacao(s.projeto(), parede, o, &par).moveis)
            .sum::<usize>()
    };
    assert_eq!(s.projeto().obter(m).unwrap().encostado_em, None);
    assert_eq!(vistos(&s, baixo), 0);
    let encaixe = encaixar_na_lista(&mut s, m, 0).unwrap();
    assert_eq!(
        s.projeto().obter(m).unwrap().encostado_em,
        Some(encaixe.parede_do_fundo)
    );
    // A elevação da parede do fundo mostra o móvel encostado nela.
    let baixo = encaixe.parede_do_fundo;
    assert_eq!(vistos(&s, baixo), 1);
    // O desfazer volta o campo e a elevação.
    assert_eq!(s.desfazer().as_deref(), Some("Encaixar Balcão no canto"));
    assert_eq!(s.projeto().obter(m).unwrap().encostado_em, None);
    assert_eq!(vistos(&s, baixo), 0);
}

#[test]
fn encaixe_com_paredes_de_outro_ambiente_nao_grava_o_encosto() {
    // O ambiente do móvel não tem paredes: o encaixe usa as da sala ao lado, e o móvel continua
    // no ambiente dele, sem `encostado_em` (a validação recusaria uma parede de outro ambiente).
    let mut p = Projeto::novo("Reserva");
    let (vazio, sala_com_paredes) = {
        let mut ids = (None, None);
        p.transacao("Ambientes", |tx| {
            let vazio = tx.inserir(Ambiente {
                codigo: 0,
                nome: "Depósito".into(),
                pe_direito: 2700.0,
                ordem: 1,
                nivel: None,
                etiquetas: vec![],
            });
            let sala = tx.inserir(Ambiente {
                codigo: 0,
                nome: "Cozinha".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: None,
                etiquetas: vec![],
            });
            for (a, b, lado) in [
                ((0.0, 0.0), (3000.0, 0.0), LadoReferencia::Esquerdo),
                ((0.0, 0.0), (0.0, 2500.0), LadoReferencia::Direito),
            ] {
                tx.inserir(Parede {
                    ambiente: sala,
                    nivel: None,
                    inicio: PontoPlanta::novo(a.0, a.1),
                    fim: PontoPlanta::novo(b.0, b.1),
                    espessura: 150.0,
                    altura: 2700.0,
                    lado_referencia: lado,
                    fase: Fase::Existente,
                    etiquetas: vec![],
                    material_face_esquerda: None,
                    material_face_direita: None,
                });
            }
            ids = (Some(vazio), Some(sala));
            Ok(())
        })
        .unwrap();
        (ids.0.unwrap(), ids.1.unwrap())
    };
    let _ = sala_com_paredes;
    let mut s = Sessao::com_projeto(p);
    let mut pedido_vazio = pedido(PontoDePartida::Balcao);
    pedido_vazio.ambiente = Some(vazio);
    let m = s
        .inserir_movel_de_partida(&pedido_vazio, &catalogo())
        .unwrap();
    let lista = s.encaixes_no_canto(m);
    assert!(!lista.is_empty(), "as paredes da sala ao lado valem");
    let encaixe = encaixar_na_lista(&mut s, m, 0).unwrap();
    assert_eq!(s.projeto().obter(m).unwrap().encostado_em, None);
    assert_eq!(s.projeto().obter(m).unwrap().ambiente, vazio);
    confere_encostado_no_canto(&s, m, encaixe.ponto);
}

#[test]
fn larguras_que_nao_cabem_as_partes_cegas_recusam_antes_de_inserir() {
    // Balcão em L: o trecho A passa e tem a parte cega de 560 mm (a profundidade) do lado do
    // canto, com uma divisória (18) e as laterais (2 × 18): são 614 mm, mais 40 mm de vão da
    // porta. Precisa passar de 654 mm, e 654 em si já é recusado.
    let c = catalogo();
    let mut s = sala_mista();
    let antes = s.projeto().clone();
    let mut pouco = pedido(PontoDePartida::BalcaoEmL);
    pouco.larguras[0] = Some(Medida::de_decimos(6540));
    match s.inserir_movel_de_partida(&pouco, &c) {
        Err(ErroEdicao::Canto(frase)) => assert_eq!(
            frase,
            "a largura A precisa passar de 654 mm para caber o canto"
        ),
        outro => panic!("devia recusar: {outro:?}"),
    }
    assert_eq!(*s.projeto(), antes, "a recusa não muda o projeto");
    // O U: a asa B passa nos dois cantos, com duas partes cegas de 600 mm (profundidade) e as
    // divisórias e laterais (1272 mm), mais o vão da porta: precisa passar de 1312 mm.
    let mut u = pedido(PontoDePartida::RoupeiroEmU);
    u.larguras[1] = Some(Medida::de_decimos(13120));
    match s.inserir_movel_de_partida(&u, &c) {
        Err(ErroEdicao::Canto(frase)) => assert_eq!(
            frase,
            "a largura B precisa passar de 1312 mm para caber o canto"
        ),
        outro => panic!("devia recusar: {outro:?}"),
    }
    assert_eq!(*s.projeto(), antes);
    // O trecho que para (o B do L) precisa passar de 120 mm: a porta e as ferragens.
    let mut para = pedido(PontoDePartida::BalcaoEmL);
    para.larguras[1] = Some(Medida::de_decimos(1190));
    match s.inserir_movel_de_partida(&para, &c) {
        Err(ErroEdicao::Canto(frase)) => assert_eq!(
            frase,
            "a largura B precisa passar de 120 mm para caber a porta e as ferragens"
        ),
        outro => panic!("devia recusar: {outro:?}"),
    }
    assert_eq!(*s.projeto(), antes);
    // O trecho que para num canto aberto (A do U) precisa caber a parte de canto de 400 mm, a
    // divisória, as laterais e a porta: passa de 494 mm (F2c-1, seção 6).
    let mut aberto = pedido(PontoDePartida::RoupeiroEmU);
    aberto.larguras[0] = Some(Medida::de_decimos(4940));
    match s.inserir_movel_de_partida(&aberto, &c) {
        Err(ErroEdicao::Canto(frase)) => assert_eq!(
            frase,
            "a largura A precisa passar de 494 mm para caber o canto aberto"
        ),
        outro => panic!("devia recusar: {outro:?}"),
    }
    assert_eq!(*s.projeto(), antes);
}

/// Gera o móvel com a largura `largura` no trecho `trecho` e devolve as pendências do motor e os
/// achados de Erro da verificação (ReceitaNaoGerada e os que ela cobre).
fn gerar_com_largura(partida: PontoDePartida, trecho: usize, largura: Medida) -> (usize, usize) {
    let c = catalogo();
    let mut s = sala_mista();
    let mut p = pedido(partida);
    p.larguras[trecho] = Some(largura);
    let (m, r) = s.inserir_movel_com_medidas(&p, &c, [None; 2]).unwrap();
    let erros = chapas::verificar_moveis(s.projeto(), &[m])
        .iter()
        .filter(|a| a.nivel == chapas::verificacao::Nivel::Erro)
        .count();
    (r.pendencias().len(), erros)
}

/// O primeiro valor aceito logo acima de cada limite (M5) gera sem pendência e sem Erro. Vale
/// para o trecho que passa (A do L, B do U) e para o que para (B do L, no canto cego; A do U, no
/// canto aberto, que tem a parte de canto de 400 mm: 494 mm, F2c-1 §6).
#[test]
fn logo_acima_do_minimo_do_canto_gera_sem_pendencia_e_sem_erro() {
    let casos = [
        (PontoDePartida::BalcaoEmL, 0, 6541),
        (PontoDePartida::RoupeiroEmU, 1, 13121),
        (PontoDePartida::BalcaoEmL, 1, 1201),
        (PontoDePartida::RoupeiroEmU, 0, 4941),
    ];
    for (partida, trecho, decimos) in casos {
        let (pendencias, erros) = gerar_com_largura(partida, trecho, Medida::de_decimos(decimos));
        assert_eq!(
            (pendencias, erros),
            (0, 0),
            "{partida:?}, trecho {trecho}, {decimos} décimos de mm"
        );
    }
}

#[test]
fn a_largura_do_trecho_a_vem_so_do_pedido() {
    let c = catalogo();
    let mut s = Sessao::nova();
    let mut p = pedido(PontoDePartida::Balcao);
    p.larguras[0] = Some(Medida::de_decimos(12000));
    let m = s.inserir_movel_de_partida(&p, &c).unwrap();
    assert_eq!(s.parametros_do_movel(m).unwrap().largura.mm(), 1200.0);
}

fn mm(v: f64) -> Medida {
    Medida::de_mm(v).unwrap()
}

/// As quatro paredes de `sala_centro` (faces de dentro em 0 e 3000 × 0 e 2500).
fn paredes_de_sala_centro(s: &Sessao) -> (Id<Parede>, Id<Parede>, Id<Parede>) {
    (
        parede_entre(s, (-75.0, -75.0), (3075.0, -75.0)),
        parede_entre(s, (-75.0, 2575.0), (-75.0, -75.0)),
        parede_entre(s, (3075.0, -75.0), (3075.0, 2575.0)),
    )
}

#[test]
fn arremate_lateral_afasta_o_movel_so_da_parede_do_lado_que_encosta() {
    // No canto da origem o móvel encosta na parede da esquerda pelo XMax (ele sai no sentido +X):
    // o arremate que afasta é o direito. O esquerdo, do lado de longe, não muda nada ali.
    let c = catalogo();
    let mut longe = sala_centro();
    let m = longe
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let (fundo, esquerda, _) = paredes_de_sala_centro(&longe);
    longe
        .alternar_arremate(m, 0, LadoDoArremate::Esquerdo, Some(mm(30.0)))
        .unwrap();
    longe.encaixar_no_canto(m, fundo, esquerda).unwrap();
    let (x0, _, y0, _) = caixa_no_mundo(&longe, m);
    assert!(
        perto(x0, 0.0) && perto(y0, 0.0),
        "{}",
        bbox((x0, 0.0, y0, 0.0))
    );

    let mut s = sala_centro();
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let (fundo, esquerda, _) = paredes_de_sala_centro(&s);
    s.alternar_arremate(m, 0, LadoDoArremate::Direito, Some(mm(30.0)))
        .unwrap();
    s.encaixar_no_canto(m, fundo, esquerda).unwrap();
    let (x0, _, y0, _) = caixa_no_mundo(&s, m);
    assert!(
        perto(x0, 30.0) && perto(y0, 0.0),
        "{}",
        bbox(caixa_no_mundo(&s, m))
    );
    // Mudar a folga depois não move o móvel: a folga não tem vínculo vivo.
    s.mudar_folga_do_arremate(m, 0, LadoDoArremate::Direito, 50.0)
        .unwrap();
    let (x0, _, _, _) = caixa_no_mundo(&s, m);
    assert!(perto(x0, 30.0), "{x0}");

    // Na parede da direita, o móvel encosta pelo XMin: aí o arremate que afasta é o esquerdo.
    let mut outra = sala_centro();
    let m = outra
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let (fundo, _, direita) = paredes_de_sala_centro(&outra);
    outra
        .alternar_arremate(m, 0, LadoDoArremate::Esquerdo, Some(mm(30.0)))
        .unwrap();
    outra.encaixar_no_canto(m, fundo, direita).unwrap();
    let (_, x1, _, _) = caixa_no_mundo(&outra, m);
    assert!(perto(x1, 2970.0), "{x1}");
}

#[test]
fn tamponamento_direito_com_folga_deixa_a_face_do_tamponamento_a_folga_da_parede() {
    let c = catalogo();
    let mut s = sala_centro();
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let (fundo, esquerda, _) = paredes_de_sala_centro(&s);
    // Na parede x = 0 (à direita de quem olha o móvel de frente) o móvel encosta pelo XMax: o
    // tamponamento e o arremate são do lado direito. A folga conta da face de fora do tamponamento.
    s.alternar_tamponamento(m, 0, LadoDoTamponamento::Direito)
        .unwrap();
    s.alternar_arremate(m, 0, LadoDoArremate::Direito, Some(mm(30.0)))
        .unwrap();
    s.encaixar_no_canto(m, fundo, esquerda).unwrap();
    let (x0, _, _, _) = caixa_no_mundo(&s, m);
    assert!(perto(x0, 30.0), "{x0}");
}

#[test]
fn tamponamento_esquerdo_com_folga_deixa_a_face_do_tamponamento_a_folga_da_parede() {
    let c = catalogo();
    let mut s = sala_centro();
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let (fundo, _, direita) = paredes_de_sala_centro(&s);
    // Na parede x = 3000 o móvel encosta pelo XMin: o tamponamento e o arremate são do lado
    // esquerdo. A face de fora do tamponamento fica 30 mm da parede (x = 2970).
    s.alternar_tamponamento(m, 0, LadoDoTamponamento::Esquerdo)
        .unwrap();
    s.alternar_arremate(m, 0, LadoDoArremate::Esquerdo, Some(mm(30.0)))
        .unwrap();
    s.encaixar_no_canto(m, fundo, direita).unwrap();
    let (_, x1, _, _) = caixa_no_mundo(&s, m);
    assert!(perto(x1, 2970.0), "{x1}");
}

#[test]
fn tamponamento_lateral_alarga_a_caixa_do_encaixe_pela_espessura() {
    let c = catalogo();
    let mut s = sala_centro();
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let antes = s.caixa_do_encaixe(m).unwrap();
    s.alternar_tamponamento(m, 0, LadoDoTamponamento::Esquerdo)
        .unwrap();
    let depois = s.caixa_do_encaixe(m).unwrap();
    let espessura = (antes.x.0 - depois.x.0).abs();
    assert!(espessura > 1.0, "{espessura}");
    assert!(perto(depois.x.1, antes.x.1));
    assert!(perto(
        depois.x.1 - depois.x.0,
        antes.x.1 - antes.x.0 + espessura
    ));
    // O trecho que tem o tamponamento alarga a faixa dele também.
    assert!(perto(depois.trechos[0].x.0, depois.x.0));
}

#[test]
fn arremate_lateral_conta_a_folga_no_aviso_de_trecho_mais_comprido_que_a_parede() {
    // Parede de fundo com 810 mm entre os cantos: o balcão de 800 cabe; com 30 mm de folga no
    // lado que encosta, passa de 810 e o aviso sai com largura + folga (830).
    let c = catalogo();
    let mut s = sala(&[
        ((-75.0, -75.0), (885.0, -75.0), LadoReferencia::Centro),
        ((885.0, -75.0), (885.0, 2575.0), LadoReferencia::Centro),
        ((885.0, 2575.0), (-75.0, 2575.0), LadoReferencia::Centro),
        ((-75.0, 2575.0), (-75.0, -75.0), LadoReferencia::Centro),
    ]);
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let sem_folga = s.encaixes_no_canto(m);
    assert!(
        sem_folga.iter().all(|e| e.avisos.is_empty()),
        "{:?}",
        sem_folga
    );
    s.alternar_arremate(m, 0, LadoDoArremate::Esquerdo, Some(mm(30.0)))
        .unwrap();
    let com_folga = s.encaixes_no_canto(m);
    assert!(
        com_folga.iter().any(|e| e
            .avisos
            .iter()
            .any(|a| a.contains("(830 mm)") && a.contains("(810 mm)"))),
        "{:?}",
        com_folga.iter().map(|e| &e.avisos).collect::<Vec<_>>()
    );
}

#[test]
fn sobra_do_arremate_nao_muda_a_posicao_do_encaixe() {
    // A sobra é só recorte em obra (a chapa de arremate não conta na caixa): sobra 0 e sobra 25
    // dão a mesma posição do móvel no canto.
    let c = catalogo();
    let mut posicoes = Vec::new();
    for sobra in [0.0, 25.0] {
        let mut s = sala_centro();
        let m = s
            .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
            .unwrap();
        let (fundo, esquerda, _) = paredes_de_sala_centro(&s);
        s.alternar_arremate(m, 0, LadoDoArremate::Direito, Some(mm(30.0)))
            .unwrap();
        s.aplicar_arremate_do_trecho(m, 0, None, Some(mm(sobra)), None)
            .unwrap();
        s.encaixar_no_canto(m, fundo, esquerda).unwrap();
        posicoes.push(caixa_no_mundo(&s, m));
    }
    assert_eq!(posicoes[0], posicoes[1]);
}

#[test]
fn l_com_arremate_no_lado_livre_deixa_o_encaixe_do_canto_igual() {
    // No L, o lado de canto é recusado; o arremate no lado livre não mexe no encaixe do canto.
    let c = catalogo();
    let mut s = sala_centro();
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::BalcaoEmL), &c)
        .unwrap();
    let antes = s.encaixes_no_canto(m);
    for trecho in 0..2 {
        for lado in [LadoDoArremate::Esquerdo, LadoDoArremate::Direito] {
            let estado = s.arremates_do_trecho(m, trecho).unwrap();
            let estado = estado.iter().find(|e| e.lado == lado).unwrap();
            if estado.permitido {
                s.alternar_arremate(m, trecho, lado, Some(mm(30.0)))
                    .unwrap();
            }
        }
    }
    let depois = s.encaixes_no_canto(m);
    assert_eq!(antes.len(), depois.len());
    for a in &antes {
        let b = depois
            .iter()
            .find(|b| {
                b.parede_do_fundo == a.parede_do_fundo
                    && b.parede_do_lado == a.parede_do_lado
                    && b.lado == a.lado
            })
            .expect("o mesmo encaixe");
        assert!(perto(a.posicao.translacao[0], b.posicao.translacao[0]));
        assert!(perto(a.posicao.translacao[1], b.posicao.translacao[1]));
    }
}

#[test]
fn u_com_arremate_lateral_em_todos_os_lados_permitidos_nao_muda_a_folga_nem_o_encaixe() {
    // No U as asas giradas têm a normal em Y e o trecho do meio tem os dois lados recusados: o
    // arremate lateral marcado em todo lado permitido não entra na folga do encaixe, e o encaixe
    // do canto sai igual ao de antes.
    let c = catalogo();
    let mut s = sala_mista();
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::RoupeiroEmU), &c)
        .unwrap();
    let antes = s.encaixes_no_canto(m);
    let trechos = s
        .projeto()
        .obter(m)
        .unwrap()
        .receita
        .as_ref()
        .unwrap()
        .trechos
        .len();
    let mut marcados = 0;
    for trecho in 0..trechos {
        for lado in [LadoDoArremate::Esquerdo, LadoDoArremate::Direito] {
            let estado = s.arremates_do_trecho(m, trecho).unwrap();
            if estado[lado.indice()].permitido {
                s.alternar_arremate(m, trecho, lado, Some(mm(30.0)))
                    .unwrap();
                marcados += 1;
            }
        }
    }
    assert!(marcados > 0, "o U tem pelo menos um lateral permitido");
    assert_eq!(s.caixa_do_encaixe(m).unwrap().folga_lateral, (0.0, 0.0));
    let depois = s.encaixes_no_canto(m);
    assert_eq!(antes.len(), depois.len());
    for a in &antes {
        let b = depois
            .iter()
            .find(|b| {
                b.parede_do_fundo == a.parede_do_fundo
                    && b.parede_do_lado == a.parede_do_lado
                    && b.lado == a.lado
            })
            .expect("o mesmo encaixe");
        assert!(perto(a.posicao.translacao[0], b.posicao.translacao[0]));
        assert!(perto(a.posicao.translacao[1], b.posicao.translacao[1]));
    }
}

/// S3: um móvel encostado na parede se seleciona pela face interna onde ele encosta (o fundo está na
/// face de dentro da parede); no meio da espessura da parede, seleciona a parede.
#[test]
fn s3_movel_encostado_na_parede_clique_na_face_seleciona_o_movel_e_no_meio_a_parede() {
    use cad2d::vistas::Escopo;
    use editor::mouse::Modificadores;
    use editor::planta::QueMostrar;
    use editor::selecao::Item;
    use modelo::Ponto2D;

    let mut s = sala_mista();
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &catalogo())
        .unwrap();
    encaixar_na_lista(&mut s, m, 0).unwrap();
    let amb = s
        .projeto()
        .ambientes()
        .iter()
        .next()
        .map(|(id, _)| id)
        .unwrap();
    let parede_de_baixo = parede_entre(&s, (0.0, 0.0), (3000.0, 0.0));
    s.planta_com(|p, _| p.mostrar(QueMostrar::Planta(Escopo::Ambiente(amb))));

    // A face de dentro (y = 0) onde o balcão encosta, no meio do balcão.
    let (x0, x1, y0, _) = caixa_no_mundo(&s, m);
    let face = Ponto2D {
        x: (x0 + x1) / 2.0,
        y: y0,
    };
    s.planta_com(|p, mundo| p.clicar_em(mundo, face, Modificadores::NENHUM));
    assert!(
        s.selecao().contem(Item::Movel(m)),
        "a face interna onde o móvel encosta devia selecionar o móvel"
    );
    assert!(!s.selecao().contem(Item::Parede(parede_de_baixo)));

    // Um clique no vazio limpa a seleção; depois, o meio da espessura da parede (y = -75), longe do móvel.
    s.planta_com(|p, mundo| {
        p.clicar_em(
            mundo,
            Ponto2D {
                x: -5000.0,
                y: -5000.0,
            },
            Modificadores::NENHUM,
        )
    });
    let meio = Ponto2D {
        x: 1500.0,
        y: -75.0,
    };
    s.planta_com(|p, mundo| p.clicar_em(mundo, meio, Modificadores::NENHUM));
    assert!(
        s.selecao().contem(Item::Parede(parede_de_baixo)),
        "o meio da parede devia selecionar a parede"
    );
    assert!(!s.selecao().contem(Item::Movel(m)));
}

#[test]
fn encaixar_no_canto_leva_sempre_a_parede_de_cima_em_salas_novas() {
    // Cada volta é um projeto novo, com ids novos: a ordem em que as paredes vêm não pode mudar a
    // escolha do canto.
    for _ in 0..20 {
        let mut s = sala_mista();
        let m = s
            .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &catalogo())
            .unwrap();
        let mut p = s.projeto().clone();
        let mut movel = p.obter(m).cloned().expect("o móvel");
        movel.posicao = modelo::Transformacao::translacao(100.0, 1900.0, 0.0);
        p.transacao("Pousar", |tx| {
            tx.substituir(m, movel)?;
            Ok(())
        })
        .unwrap();
        s = Sessao::com_projeto(p);
        let cima = parede_entre(&s, (3000.0, 2500.0), (0.0, 2500.0));
        let lista = s.encaixes_no_canto(m);
        assert_eq!(lista[0].parede_do_fundo, cima, "{:?}", lista[0]);
        let encaixe = encaixar_na_lista(&mut s, m, 0).unwrap();
        assert_eq!(encaixe.parede_do_fundo, cima);
        assert_eq!(
            s.projeto().obter(m).unwrap().encostado_em,
            Some(cima),
            "o encosto vai para a parede de cima"
        );
    }
}

/// Duas caixas no mundo iguais, com a tolerância de `perto`.
fn mesma_caixa(a: (f64, f64, f64, f64), b: (f64, f64, f64, f64)) -> bool {
    perto(a.0, b.0) && perto(a.1, b.1) && perto(a.2, b.2) && perto(a.3, b.3)
}

#[test]
fn pela_sessao_encaixar_de_novo_pela_lista_deixa_o_mesmo_lugar_em_cada_canto() {
    // Pela sessão: para cada canto da lista, encaixa nele e, em seguida, encaixa de novo pelo
    // primeiro da lista nova. A caixa não pode sair do lugar. Vale para as duas salas e para os
    // três móveis de canto.
    type CriarSessao = fn() -> Sessao;
    let salas: [(&str, CriarSessao); 2] =
        [("sala mista", sala_mista), ("sala centro", sala_centro)];
    let partidas: [fn() -> PontoDePartida; 3] = [
        || PontoDePartida::Balcao,
        || PontoDePartida::BalcaoEmL,
        || PontoDePartida::RoupeiroEmU,
    ];
    let c = catalogo();
    for (nome_da_sala, criar) in salas {
        for partida in partidas {
            let total = {
                let mut s = criar();
                let m = s.inserir_movel_de_partida(&pedido(partida()), &c).unwrap();
                s.encaixes_no_canto(m).len()
            };
            assert!(total > 0, "{nome_da_sala}: o móvel não tem canto na lista");
            for i in 0..total {
                let mut s = criar();
                let m = s.inserir_movel_de_partida(&pedido(partida()), &c).unwrap();
                encaixar_na_lista(&mut s, m, i).unwrap();
                let primeira_vez = caixa_no_mundo(&s, m);
                let lista = s.encaixes_no_canto(m);
                assert!(
                    !lista.is_empty(),
                    "{nome_da_sala}, canto {i}: a lista ficou vazia"
                );
                s.encaixar_no_canto(m, lista[0].parede_do_fundo, lista[0].parede_do_lado)
                    .unwrap();
                let segunda_vez = caixa_no_mundo(&s, m);
                assert!(
                    mesma_caixa(primeira_vez, segunda_vez),
                    "{nome_da_sala}, canto {i}: {} contra {}",
                    bbox(primeira_vez),
                    bbox(segunda_vez)
                );
            }
        }
    }
}

#[test]
fn balcao_com_arremate_nos_dois_lados_so_afasta_pelo_lado_que_encosta() {
    // O arremate do lado de longe (o esquerdo, no canto da origem) não muda nada; o do lado que
    // encosta (o direito, `XMax`) é o que afasta o móvel da parede. Com os dois, o resultado é o do
    // direito sozinho, e encaixar de novo pela lista nova deixa o móvel no mesmo lugar.
    let c = catalogo();
    let mut so_um = sala_centro();
    let m = so_um
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let (fundo, esquerda, _) = paredes_de_sala_centro(&so_um);
    so_um
        .alternar_arremate(m, 0, LadoDoArremate::Direito, Some(mm(30.0)))
        .unwrap();
    so_um.encaixar_no_canto(m, fundo, esquerda).unwrap();
    let so_o_que_encosta = caixa_no_mundo(&so_um, m);

    let mut dos_dois = sala_centro();
    let m = dos_dois
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    let (fundo, esquerda, _) = paredes_de_sala_centro(&dos_dois);
    dos_dois
        .alternar_arremate(m, 0, LadoDoArremate::Esquerdo, Some(mm(30.0)))
        .unwrap();
    dos_dois
        .alternar_arremate(m, 0, LadoDoArremate::Direito, Some(mm(30.0)))
        .unwrap();
    dos_dois.encaixar_no_canto(m, fundo, esquerda).unwrap();
    let dos = caixa_no_mundo(&dos_dois, m);
    assert!(
        mesma_caixa(so_o_que_encosta, dos),
        "{} contra {}",
        bbox(so_o_que_encosta),
        bbox(dos)
    );
    assert!(perto(dos.0, 30.0) && perto(dos.2, 0.0), "{}", bbox(dos));

    let lista = dos_dois.encaixes_no_canto(m);
    dos_dois
        .encaixar_no_canto(m, lista[0].parede_do_fundo, lista[0].parede_do_lado)
        .unwrap();
    assert!(
        mesma_caixa(dos, caixa_no_mundo(&dos_dois, m)),
        "{}",
        bbox(caixa_no_mundo(&dos_dois, m))
    );
}
