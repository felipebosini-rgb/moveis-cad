//! O primeiro móvel do cômodo nasce encostado por dentro no canto mais perto (contrato D1), pela
//! `Sessao::inserir_primeiro_no_canto`. Os números são em mm: sala de 4000 × 3000 com as paredes de
//! 150 no eixo (Centro), faces de dentro em x ∈ [75, 3925] e y ∈ [75, 2925]. A fabricação e a altura
//! têm de sair iguais às da inserção de hoje (`inserir_movel_com_medidas`).

use cad2d::vistas::{Olhar, ParametrosVista, gerar_elevacao};
use catalogo::CatalogoDaEmpresa;
use chapas::geometria::caixa_envolvente;
use editor::{PedidoDeInsercao, PontoDePartida, Sessao};
use modelo::{
    Abertura, Ambiente, Fase, Id, ItemFerragem, LadoReferencia, Material, Medida, Movel, Nivel,
    Parede, PontoPlanta, Projeto, RegraFuracao, TipoAbertura, TipoMaterial,
};

const TOL: f64 = 0.5;
const X0: f64 = 75.0;
const X1: f64 = 3925.0;
const Y0: f64 = 75.0;
const Y1: f64 = 2925.0;

fn perto(a: f64, b: f64) -> bool {
    (a - b).abs() < TOL
}

fn parede(ambiente: Id<Ambiente>, a: (f64, f64), b: (f64, f64), fase: Fase) -> Parede {
    Parede {
        ambiente,
        nivel: None,
        inicio: PontoPlanta::novo(a.0, a.1),
        fim: PontoPlanta::novo(b.0, b.1),
        espessura: 150.0,
        altura: 2700.0,
        lado_referencia: LadoReferencia::Centro,
        fase,
        etiquetas: vec![],
        material_face_esquerda: None,
        material_face_direita: None,
    }
}

/// Uma sala `larg` × `alt` (eixos) com um ambiente, "Cozinha". A parede de baixo (y = 0) tem a fase
/// dada; `porta` põe uma porta de 800 mm nela, a `porta` mm do início.
fn sala_de(larg: f64, alt: f64, fase_de_baixo: Fase, porta: Option<f64>) -> Sessao {
    let mut p = Projeto::novo("Nasce");
    p.transacao("Sala", |tx| {
        let ambiente = tx.inserir(Ambiente {
            codigo: 1,
            nome: "Cozinha".into(),
            pe_direito: 2700.0,
            ordem: 0,
            nivel: None,
            etiquetas: vec![],
        });
        let cantos = [(0.0, 0.0), (larg, 0.0), (larg, alt), (0.0, alt)];
        let mut paredes = Vec::new();
        for i in 0..4 {
            let fase = if i == 0 {
                fase_de_baixo
            } else {
                Fase::Existente
            };
            paredes.push(tx.inserir(parede(ambiente, cantos[i], cantos[(i + 1) % 4], fase)));
        }
        if let Some(posicao) = porta {
            tx.inserir(Abertura {
                parede: paredes[0],
                tipo: TipoAbertura::Porta,
                posicao,
                largura: 800.0,
                altura: 2100.0,
                peitoril: 0.0,
                sentido: None,
                fase: Fase::Existente,
                etiquetas: vec![],
                detalhe: None,
            });
        }
        Ok(())
    })
    .unwrap();
    Sessao::com_projeto(p)
}

/// A sala de 4000 × 3000, vazia, com as paredes existentes.
fn sala_centro() -> Sessao {
    sala_de(4000.0, 3000.0, Fase::Existente, None)
}

/// Duas salas no mesmo projeto: a "Cozinha" com as quatro paredes (4000 × 3000) e a "Sala", sem
/// parede. Devolve também os dois ambientes.
fn dois_ambientes() -> (Sessao, Id<Ambiente>, Id<Ambiente>) {
    let mut p = Projeto::novo("Nasce");
    let mut ids = None;
    p.transacao("Dois ambientes", |tx| {
        let cozinha = tx.inserir(Ambiente {
            codigo: 1,
            nome: "Cozinha".into(),
            pe_direito: 2700.0,
            ordem: 0,
            nivel: None,
            etiquetas: vec![],
        });
        let sala = tx.inserir(Ambiente {
            codigo: 2,
            nome: "Sala".into(),
            pe_direito: 2700.0,
            ordem: 1,
            nivel: None,
            etiquetas: vec![],
        });
        let cantos = [(0.0, 0.0), (4000.0, 0.0), (4000.0, 3000.0), (0.0, 3000.0)];
        for i in 0..4 {
            tx.inserir(parede(
                cozinha,
                cantos[i],
                cantos[(i + 1) % 4],
                Fase::Existente,
            ));
        }
        ids = Some((cozinha, sala));
        Ok(())
    })
    .unwrap();
    let (cozinha, sala) = ids.expect("os ambientes");
    (Sessao::com_projeto(p), cozinha, sala)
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

fn pedido(partida: PontoDePartida, ambiente: Option<Id<Ambiente>>) -> PedidoDeInsercao {
    PedidoDeInsercao {
        partida,
        nome: None,
        ambiente,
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

/// Quantos móveis a elevação da parede mostra, de qualquer lado.
fn vistos(s: &Sessao, parede: Id<Parede>) -> usize {
    let par = ParametrosVista::default();
    [Olhar::ParaDireita, Olhar::ParaEsquerda]
        .into_iter()
        .map(|o| gerar_elevacao(s.projeto(), parede, o, &par).moveis)
        .sum()
}

/// Troca cada `Id(...)` de um texto de `Debug` por `Id(_)`: os `Id` mudam de um projeto para outro.
fn sem_ids(texto: &str) -> String {
    let mut saida = String::new();
    let mut resto = texto;
    while let Some(i) = resto.find("Id(") {
        saida.push_str(&resto[..i]);
        saida.push_str("Id(_)");
        resto = match resto[i..].find(')') {
            Some(fim) => &resto[i + fim + 1..],
            None => "",
        };
    }
    saida.push_str(resto);
    saida
}

/// As chapas do móvel, sem os `Id` do móvel, das chapas, do material e das ferragens, em ordem: a
/// fabricação para comparar (dimensões, papel, usinagens e posição na peça).
fn chapas_sem_ids(s: &Sessao, m: Id<Movel>) -> Vec<String> {
    let mut v: Vec<String> = s
        .projeto()
        .chapas_do_movel(m)
        .map(|(_, c)| {
            sem_ids(&format!(
                "{:?}|{:?}|{:?}|{:?}|{:?}|{:?}",
                c.papel, c.comprimento, c.largura, c.espessura, c.usinagens, c.posicao
            ))
        })
        .collect();
    v.sort();
    v
}

/// O móvel nasce encostado no canto da origem (caixa dentro da sala, a partir do canto (75, 75))?
fn no_canto_da_origem(caixa: (f64, f64, f64, f64)) -> bool {
    perto(caixa.0, X0) && perto(caixa.2, Y0)
}

#[test]
fn sala_vazia_o_balcao_e_o_aereo_nascem_encostados_por_dentro_e_aparecem_na_elevacao() {
    let c = catalogo();
    for partida in [PontoDePartida::Balcao, PontoDePartida::Aereo] {
        let mut s = sala_centro();
        let (m, _) = s
            .inserir_primeiro_no_canto(&pedido(partida, None), &c, [None; 2])
            .unwrap();
        let movel = s.projeto().obter(m).unwrap();
        let fundo = movel.encostado_em.expect("encostado em uma parede");
        assert_eq!(
            s.projeto().paredes().obter(fundo).unwrap().ambiente,
            movel.ambiente
        );
        let caixa = caixa_no_mundo(&s, m);
        assert!(
            caixa.0 >= X0 - TOL
                && caixa.1 <= X1 + TOL
                && caixa.2 >= Y0 - TOL
                && caixa.3 <= Y1 + TOL,
            "fora da sala: {}",
            bbox(caixa)
        );
        assert_eq!(vistos(&s, fundo), 1, "a elevação da parede mostra o móvel");

        // A altura é a da inserção de hoje.
        let mut hoje = sala_centro();
        let (m_hoje, _) = hoje
            .inserir_movel_com_medidas(&pedido(partida, None), &c, [None; 2])
            .unwrap();
        assert_eq!(
            movel.posicao.translacao[2],
            hoje.projeto().obter(m_hoje).unwrap().posicao.translacao[2]
        );
    }
}

#[test]
fn a_fabricacao_do_primeiro_balcao_e_a_da_insercao_de_hoje() {
    let c = catalogo();
    let mut novo = sala_centro();
    let (m, r) = novo
        .inserir_primeiro_no_canto(&pedido(PontoDePartida::Balcao, None), &c, [None; 2])
        .unwrap();
    let mut hoje = sala_centro();
    let (m_hoje, r_hoje) = hoje
        .inserir_movel_com_medidas(&pedido(PontoDePartida::Balcao, None), &c, [None; 2])
        .unwrap();
    let chapas = chapas_sem_ids(&novo, m);
    assert!(!chapas.is_empty());
    assert_eq!(chapas, chapas_sem_ids(&hoje, m_hoje));
    assert_eq!(r.pendencias().len(), r_hoje.pendencias().len());
}

#[test]
fn ja_ha_movel_no_ambiente_a_posicao_e_a_de_hoje() {
    let c = catalogo();
    let mut novo = sala_centro();
    novo.inserir_movel_de_partida(&pedido(PontoDePartida::Balcao, None), &c)
        .unwrap();
    let (m, _) = novo
        .inserir_primeiro_no_canto(&pedido(PontoDePartida::Balcao, None), &c, [None; 2])
        .unwrap();
    let mut hoje = sala_centro();
    hoje.inserir_movel_de_partida(&pedido(PontoDePartida::Balcao, None), &c)
        .unwrap();
    let (m_hoje, _) = hoje
        .inserir_movel_com_medidas(&pedido(PontoDePartida::Balcao, None), &c, [None; 2])
        .unwrap();
    let (a, b) = (
        novo.projeto().obter(m).unwrap(),
        hoje.projeto().obter(m_hoje).unwrap(),
    );
    assert_eq!(a.posicao, b.posicao);
    assert_eq!(a.encostado_em, b.encostado_em);
}

#[test]
fn so_ha_movel_em_outro_ambiente_o_novo_nasce_no_canto() {
    let c = catalogo();
    let (mut s, cozinha, sala) = dois_ambientes();
    s.inserir_movel_de_partida(&pedido(PontoDePartida::Balcao, Some(sala)), &c)
        .unwrap();
    let (m, _) = s
        .inserir_primeiro_no_canto(
            &pedido(PontoDePartida::Balcao, Some(cozinha)),
            &c,
            [None; 2],
        )
        .unwrap();
    let fundo = s
        .projeto()
        .obter(m)
        .unwrap()
        .encostado_em
        .expect("encostado");
    assert_eq!(
        s.projeto().paredes().obter(fundo).unwrap().ambiente,
        cozinha
    );
    let caixa = caixa_no_mundo(&s, m);
    assert!(
        caixa.0 >= X0 - TOL && caixa.1 <= X1 + TOL && caixa.2 >= Y0 - TOL && caixa.3 <= Y1 + TOL,
        "fora da sala: {}",
        bbox(caixa)
    );
}

#[test]
fn ambiente_sem_parede_com_paredes_em_outro_fica_como_hoje() {
    let c = catalogo();
    let (mut s, _cozinha, sala) = dois_ambientes();
    let (m, _) = s
        .inserir_primeiro_no_canto(&pedido(PontoDePartida::Balcao, Some(sala)), &c, [None; 2])
        .unwrap();
    let (mut hoje, _cozinha, sala_hoje) = dois_ambientes();
    let (m_hoje, _) = hoje
        .inserir_movel_com_medidas(
            &pedido(PontoDePartida::Balcao, Some(sala_hoje)),
            &c,
            [None; 2],
        )
        .unwrap();
    let movel = s.projeto().obter(m).unwrap();
    assert_eq!(movel.encostado_em, None);
    assert_eq!(movel.posicao, hoje.projeto().obter(m_hoje).unwrap().posicao);
}

#[test]
fn sala_menor_que_o_movel_fica_como_hoje() {
    let c = catalogo();
    let mut s = sala_de(500.0, 500.0, Fase::Existente, None);
    let (m, _) = s
        .inserir_primeiro_no_canto(&pedido(PontoDePartida::Balcao, None), &c, [None; 2])
        .unwrap();
    let mut hoje = sala_de(500.0, 500.0, Fase::Existente, None);
    let (m_hoje, _) = hoje
        .inserir_movel_com_medidas(&pedido(PontoDePartida::Balcao, None), &c, [None; 2])
        .unwrap();
    let movel = s.projeto().obter(m).unwrap();
    assert_eq!(movel.encostado_em, None);
    assert_eq!(movel.posicao, hoje.projeto().obter(m_hoje).unwrap().posicao);
}

#[test]
fn porta_no_canto_mais_perto_nao_vale_e_o_primeiro_encaixe_sem_aviso_serve() {
    let c = catalogo();
    // A porta de 300 a 1100 mm na parede de baixo (y = 0) cobre o trecho do balcão que encosta nela,
    // no canto da origem. A regra pega o primeiro encaixe sem aviso: o mesmo canto, pela parede do
    // lado (x = 0), em que a porta não cobre o trecho. Por isso o fundo não pode ser a parede de baixo.
    let mut s = sala_de(4000.0, 3000.0, Fase::Existente, Some(300.0));
    let (m, _) = s
        .inserir_primeiro_no_canto(&pedido(PontoDePartida::Balcao, None), &c, [None; 2])
        .unwrap();
    let fundo = s
        .projeto()
        .obter(m)
        .unwrap()
        .encostado_em
        .expect("encostado");
    let parede_de_baixo = s
        .projeto()
        .paredes()
        .iter()
        .find(|(_, p)| {
            (p.inicio.x, p.inicio.y) == (0.0, 0.0) && (p.fim.x, p.fim.y) == (4000.0, 0.0)
        })
        .map(|(id, _)| id)
        .expect("a parede de baixo");
    assert_ne!(fundo, parede_de_baixo, "encostou na parede da porta");
    let (x0, _, y0, _) = caixa_no_mundo(&s, m);
    assert!(
        perto(x0, X0) && perto(y0, Y0),
        "o canto da origem, pela parede do lado"
    );
}

#[test]
fn parede_do_canto_marcada_para_demolir_nao_vale() {
    let c = catalogo();
    // A parede de baixo é a que sai: os cantos dela (origem e (4000, 0)) não valem.
    let mut s = sala_de(4000.0, 3000.0, Fase::Demolir, None);
    let (m, _) = s
        .inserir_primeiro_no_canto(&pedido(PontoDePartida::Balcao, None), &c, [None; 2])
        .unwrap();
    let movel = s.projeto().obter(m).unwrap();
    let fundo = movel.encostado_em.expect("encostado em outra parede");
    assert!(!matches!(
        s.projeto().paredes().obter(fundo).unwrap().fase,
        Fase::Demolir
    ));
    let caixa = caixa_no_mundo(&s, m);
    assert!(
        !no_canto_da_origem(caixa),
        "foi para o canto demolido: {}",
        bbox(caixa)
    );
}

#[test]
fn um_desfazer_tira_o_movel_e_o_refazer_volta_no_canto() {
    let c = catalogo();
    let mut s = sala_centro();
    let antes = s.projeto().clone();
    let (m, _) = s
        .inserir_primeiro_no_canto(&pedido(PontoDePartida::Balcao, None), &c, [None; 2])
        .unwrap();
    let depois = s.projeto().clone();
    assert_eq!(s.desfazer().as_deref(), Some("Inserir Balcão"));
    assert_eq!(s.projeto(), &antes);
    assert_eq!(s.refazer().as_deref(), Some("Inserir Balcão"));
    assert_eq!(s.projeto(), &depois);
    assert!(s.projeto().obter(m).unwrap().encostado_em.is_some());
}

#[test]
fn balcao_em_l_encosta_nas_duas_paredes_do_canto() {
    let c = catalogo();
    let mut s = sala_centro();
    let (m, _) = s
        .inserir_primeiro_no_canto(&pedido(PontoDePartida::BalcaoEmL, None), &c, [None; 2])
        .unwrap();
    assert!(s.projeto().obter(m).unwrap().encostado_em.is_some());
    let (x0, x1, y0, y1) = caixa_no_mundo(&s, m);
    assert!(
        perto(x0, X0) || perto(x1, X1),
        "não encosta no eixo X: {}",
        bbox((x0, x1, y0, y1))
    );
    assert!(
        perto(y0, Y0) || perto(y1, Y1),
        "não encosta no eixo Y: {}",
        bbox((x0, x1, y0, y1))
    );
}

/// Os dois níveis da casa: o térreo (cota 0) e o superior (cota 3000).
#[derive(Clone, Copy, PartialEq)]
enum Andar {
    Terreo,
    Superior,
}

/// Uma cozinha de 4000 × 3000 com os dois níveis. O ambiente fica no `ambiente_no`; cada parede da sala
/// (na ordem dos cantos) sai no andar de `paredes`, na ordem em que é inserida.
fn sala_em_andares(ambiente_no: Andar, paredes: &[Andar]) -> Sessao {
    let mut p = Projeto::novo("Nasce");
    p.transacao("Sala em andares", |tx| {
        let terreo = tx.inserir(Nivel {
            nome: "Térreo".into(),
            elevacao: 0.0,
            pe_direito: 2700.0,
            ordem: 0,
            etiquetas: vec![],
        });
        let superior = tx.inserir(Nivel {
            nome: "Superior".into(),
            elevacao: 3000.0,
            pe_direito: 2700.0,
            ordem: 1,
            etiquetas: vec![],
        });
        let nivel = |a: Andar| if a == Andar::Terreo { terreo } else { superior };
        let ambiente = tx.inserir(Ambiente {
            codigo: 1,
            nome: "Cozinha".into(),
            pe_direito: 2700.0,
            ordem: 0,
            nivel: Some(nivel(ambiente_no)),
            etiquetas: vec![],
        });
        let cantos = [(0.0, 0.0), (4000.0, 0.0), (4000.0, 3000.0), (0.0, 3000.0)];
        for (i, andar) in paredes.iter().enumerate() {
            // A sala de cima é deslocada 300 mm em X: o canto dela, (300, 0), fica mais perto do móvel.
            let dx = if *andar == Andar::Superior {
                300.0
            } else {
                0.0
            };
            let (a, b) = (cantos[i % 4], cantos[(i % 4 + 1) % 4]);
            let mut w = parede(ambiente, (a.0 + dx, a.1), (b.0 + dx, b.1), Fase::Existente);
            w.nivel = Some(nivel(*andar));
            tx.inserir(w);
        }
        Ok(())
    })
    .unwrap();
    Sessao::com_projeto(p)
}

/// Uma sala em L (eixos): a parede de baixo (y = 0) sai, e o canto reentrante é (2000, 1500).
fn sala_em_l() -> Sessao {
    sala_com_eixos(vec![
        ((0.0, 0.0), (4000.0, 0.0), Fase::Demolir),
        ((4000.0, 0.0), (4000.0, 1500.0), Fase::Existente),
        ((4000.0, 1500.0), (2000.0, 1500.0), Fase::Existente),
        ((2000.0, 1500.0), (2000.0, 4000.0), Fase::Existente),
        ((2000.0, 4000.0), (0.0, 4000.0), Fase::Existente),
        ((0.0, 4000.0), (0.0, 0.0), Fase::Existente),
    ])
}

/// Um eixo de parede: o início, o fim e a fase.
type Eixo = ((f64, f64), (f64, f64), Fase);

/// Uma sala com as paredes dadas (eixos, de 150 no `Centro`), num ambiente "Cozinha" sem nível.
fn sala_com_eixos(eixos: Vec<Eixo>) -> Sessao {
    let mut p = Projeto::novo("Nasce");
    p.transacao("Sala", |tx| {
        let ambiente = tx.inserir(Ambiente {
            codigo: 1,
            nome: "Cozinha".into(),
            pe_direito: 2700.0,
            ordem: 0,
            nivel: None,
            etiquetas: vec![],
        });
        for (a, b, fase) in eixos {
            tx.inserir(parede(ambiente, a, b, fase));
        }
        Ok(())
    })
    .unwrap();
    Sessao::com_projeto(p)
}

#[test]
fn sala_em_l_estreita_o_balcao_em_l_nasce_no_canto_da_origem_com_os_dois_trechos_no_contorno() {
    let c = catalogo();
    // Canto reentrante em (1200, 1200). O balcão em L de 2600 x 2600 no canto da origem tem o centro
    // da caixa inteira em (1375, 1375), no vazio do canto; o centro de cada trecho cai na sala.
    let mut s = sala_com_eixos(vec![
        ((0.0, 0.0), (4000.0, 0.0), Fase::Existente),
        ((4000.0, 0.0), (4000.0, 1200.0), Fase::Existente),
        ((4000.0, 1200.0), (1200.0, 1200.0), Fase::Existente),
        ((1200.0, 1200.0), (1200.0, 4000.0), Fase::Existente),
        ((1200.0, 4000.0), (0.0, 4000.0), Fase::Existente),
        ((0.0, 4000.0), (0.0, 0.0), Fase::Existente),
    ]);
    let mut p = pedido(PontoDePartida::BalcaoEmL, None);
    p.larguras = [Medida::de_mm(2600.0), Medida::de_mm(2600.0), None];
    let (m, _) = s.inserir_primeiro_no_canto(&p, &c, [None; 2]).unwrap();
    let caixa = caixa_no_mundo(&s, m);
    assert!(
        no_canto_da_origem(caixa),
        "fora do canto da origem: {}",
        bbox(caixa)
    );
    assert!(
        s.projeto().obter(m).unwrap().encostado_em.is_some(),
        "encostado numa parede por dentro"
    );
}

#[test]
fn sala_em_l_o_balcao_nasce_dentro_do_contorno_e_encostado_numa_parede_que_fica() {
    let c = catalogo();
    let mut s = sala_em_l();
    let (m, _) = s
        .inserir_primeiro_no_canto(&pedido(PontoDePartida::Balcao, None), &c, [None; 2])
        .unwrap();
    let (x0, x1, y0, y1) = caixa_no_mundo(&s, m);
    let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    // A sala em L: a faixa de baixo (y até 1500) e a de cima à esquerda (x até 2000).
    let dentro = (cy <= 1500.0 && cx <= 4000.0) || (cx <= 2000.0 && cy >= 1500.0);
    assert!(
        dentro,
        "o centro ({cx:.1}, {cy:.1}) fora da sala: {}",
        bbox((x0, x1, y0, y1))
    );
    let fundo = s
        .projeto()
        .obter(m)
        .unwrap()
        .encostado_em
        .expect("encostado");
    assert!(!matches!(
        s.projeto().paredes().obter(fundo).unwrap().fase,
        Fase::Demolir
    ));
}

#[test]
fn ambiente_no_terreo_com_as_paredes_so_no_superior_fica_como_hoje() {
    let c = catalogo();
    let mut s = sala_em_andares(Andar::Terreo, &[Andar::Superior; 4]);
    let (m, _) = s
        .inserir_primeiro_no_canto(&pedido(PontoDePartida::Balcao, None), &c, [None; 2])
        .unwrap();
    let mut hoje = sala_em_andares(Andar::Terreo, &[Andar::Superior; 4]);
    let (m_hoje, _) = hoje
        .inserir_movel_com_medidas(&pedido(PontoDePartida::Balcao, None), &c, [None; 2])
        .unwrap();
    let movel = s.projeto().obter(m).unwrap();
    assert_eq!(movel.encostado_em, None);
    assert_eq!(movel.posicao, hoje.projeto().obter(m_hoje).unwrap().posicao);
}

#[test]
fn paredes_iguais_nos_dois_andares_com_a_sala_de_cima_300_mm_deslocada_o_encosto_e_na_do_terreo() {
    let c = catalogo();
    // As de cima entram primeiro. A sala de cima está 300 mm deslocada em X (canto (300, 0)), mais perto
    // do móvel que o canto da origem: o encosto tem de ser de parede do térreo, o nível do ambiente.
    let paredes = [
        Andar::Superior,
        Andar::Superior,
        Andar::Superior,
        Andar::Superior,
        Andar::Terreo,
        Andar::Terreo,
        Andar::Terreo,
        Andar::Terreo,
    ];
    let mut s = sala_em_andares(Andar::Terreo, &paredes);
    let (m, _) = s
        .inserir_primeiro_no_canto(&pedido(PontoDePartida::Balcao, None), &c, [None; 2])
        .unwrap();
    let movel = s.projeto().obter(m).unwrap();
    let fundo = movel.encostado_em.expect("encostado");
    let nivel_do_ambiente = s.projeto().ambientes().obter(movel.ambiente).unwrap().nivel;
    assert_eq!(
        s.projeto().paredes().obter(fundo).unwrap().nivel,
        nivel_do_ambiente
    );
    // A sala de cima (x a partir de 300) tem cantos mais perto do móvel: o móvel tem de ficar dentro da
    // sala do térreo, e não num canto da sala de cima.
    let caixa = caixa_no_mundo(&s, m);
    assert!(
        caixa.0 >= X0 - TOL && caixa.1 <= X1 + TOL && caixa.2 >= Y0 - TOL && caixa.3 <= Y1 + TOL,
        "fora da sala do térreo: {}",
        bbox(caixa)
    );
}

#[test]
fn partindo_de_movel_aberto_em_edicao_em_outro_ambiente_diz_o_mesmo_que_hoje() {
    let c = catalogo();
    let (mut s, cozinha, sala) = dois_ambientes();
    s.inserir_movel_de_partida(&pedido(PontoDePartida::Balcao, Some(sala)), &c)
        .unwrap();
    assert!(s.entrar_na_edicao_do_movel());
    let (mut hoje, cozinha_hoje, sala_hoje) = dois_ambientes();
    hoje.inserir_movel_de_partida(&pedido(PontoDePartida::Balcao, Some(sala_hoje)), &c)
        .unwrap();
    assert!(hoje.entrar_na_edicao_do_movel());
    let (m, _) = s
        .inserir_primeiro_no_canto(
            &pedido(PontoDePartida::Balcao, Some(cozinha)),
            &c,
            [None; 2],
        )
        .unwrap();
    let (m_hoje, _) = hoje
        .inserir_movel_com_medidas(
            &pedido(PontoDePartida::Balcao, Some(cozinha_hoje)),
            &c,
            [None; 2],
        )
        .unwrap();
    assert_eq!(s.mensagem(), hoje.mensagem());
    assert_eq!(
        sem_ids(&format!("{:?}", s.selecao())),
        sem_ids(&format!("{:?}", hoje.selecao()))
    );
    assert!(s.edicao_do_movel().is_none());
    assert!(hoje.edicao_do_movel().is_none());
    assert!(s.projeto().obter(m).unwrap().encostado_em.is_some());
    assert!(hoje.projeto().obter(m_hoje).unwrap().encostado_em.is_none());
}

#[test]
fn ambiente_no_nivel_de_3000_a_altura_e_a_de_hoje() {
    let c = catalogo();
    let mut s = sala_em_andares(Andar::Superior, &[Andar::Superior; 4]);
    let (m, _) = s
        .inserir_primeiro_no_canto(&pedido(PontoDePartida::Balcao, None), &c, [None; 2])
        .unwrap();
    let mut hoje = sala_em_andares(Andar::Superior, &[Andar::Superior; 4]);
    let (m_hoje, _) = hoje
        .inserir_movel_com_medidas(&pedido(PontoDePartida::Balcao, None), &c, [None; 2])
        .unwrap();
    let movel = s.projeto().obter(m).unwrap();
    assert!(movel.encostado_em.is_some());
    assert_eq!(
        movel.posicao.translacao[2],
        hoje.projeto().obter(m_hoje).unwrap().posicao.translacao[2]
    );
}

#[test]
fn insercao_que_falha_nao_deixa_nada_no_projeto_e_diz_o_mesmo_que_hoje() {
    let c = catalogo();
    let mut p = pedido(PontoDePartida::Balcao, None);
    p.material_caixa = "NAO-EXISTE".into();
    let mut s = sala_centro();
    let antes = s.projeto().clone();
    let erro = match s.inserir_primeiro_no_canto(&p, &c, [None; 2]) {
        Err(e) => e,
        Ok(_) => panic!("o material que não existe devia recusar"),
    };
    let mut hoje = sala_centro();
    let erro_hoje = match hoje.inserir_movel_com_medidas(&p, &c, [None; 2]) {
        Err(e) => e,
        Ok(_) => panic!("o material que não existe devia recusar"),
    };
    assert_eq!(erro.to_string(), erro_hoje.to_string());
    assert_eq!(s.mensagem(), hoje.mensagem());
    assert_eq!(s.projeto(), &antes);
    assert_eq!(
        format!("{:?}", s.selecao()),
        format!("{:?}", hoje.selecao())
    );
    assert!(!s.tem_registros_pendentes());
    assert_eq!(s.desfazer(), None);
}
