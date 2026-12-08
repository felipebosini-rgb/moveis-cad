//! Encaixe do móvel no canto das paredes (F2b-2, §3): a sessão lista os encaixes, encaixa num
//! canto e desfaz. A posição final é conferida em números: a caixa das chapas no mundo encosta
//! nas faces de dentro das duas paredes e fica dentro do cômodo.

use catalogo::CatalogoDaEmpresa;
use chapas::geometria::caixa_envolvente;
use editor::{ErroEdicao, PedidoDeInsercao, PontoDePartida, Sessao};
use modelo::{
    Ambiente, Fase, Id, ItemFerragem, LadoReferencia, Material, Medida, Movel, Parede, PontoPlanta,
    Projeto, RegraFuracao, TipoMaterial,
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
                inicio: PontoPlanta::novo(a.0, a.1),
                fim: PontoPlanta::novo(b.0, b.1),
                espessura: 150.0,
                altura: 2700.0,
                lado_referencia: *lado,
                fase: Fase::Existente,
                etiquetas: vec![],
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
    // U: B de 1800 com 600 de profundidade, e as asas de 1000 com a régua de 50 (600 + 50 + 1000 =
    // 1650 no sentido das asas): 1800 × 1650.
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
                    inicio: PontoPlanta::novo(a.0, a.1),
                    fim: PontoPlanta::novo(b.0, b.1),
                    espessura: 150.0,
                    altura: 2700.0,
                    lado_referencia: lado,
                    fase: Fase::Existente,
                    etiquetas: vec![],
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
    // canto, com uma divisória (18) e as laterais (2 × 18): precisa passar de 614 mm.
    let c = catalogo();
    let mut s = sala_mista();
    let antes = s.projeto().clone();
    let mut pouco = pedido(PontoDePartida::BalcaoEmL);
    pouco.larguras[0] = Some(Medida::de_decimos(5000));
    match s.inserir_movel_de_partida(&pouco, &c) {
        Err(ErroEdicao::Canto(frase)) => assert_eq!(
            frase,
            "a largura A precisa passar de 614 mm para caber o canto"
        ),
        outro => panic!("devia recusar: {outro:?}"),
    }
    assert_eq!(*s.projeto(), antes, "a recusa não muda o projeto");
    // O U: a asa B passa nos dois cantos, com duas partes cegas de 600 mm (profundidade) e as
    // divisórias e laterais: precisa passar de 1272 mm.
    let mut u = pedido(PontoDePartida::RoupeiroEmU);
    u.larguras[1] = Some(Medida::de_decimos(12000));
    match s.inserir_movel_de_partida(&u, &c) {
        Err(ErroEdicao::Canto(frase)) => assert_eq!(
            frase,
            "a largura B precisa passar de 1272 mm para caber o canto"
        ),
        outro => panic!("devia recusar: {outro:?}"),
    }
    assert_eq!(*s.projeto(), antes);
    // Um pouco acima do mínimo, cabe.
    let mut cabe = pedido(PontoDePartida::BalcaoEmL);
    cabe.larguras[0] = Some(Medida::de_decimos(6200));
    assert!(s.inserir_movel_de_partida(&cabe, &c).is_ok());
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
