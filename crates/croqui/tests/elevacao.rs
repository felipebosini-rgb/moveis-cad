//! Testes da elevação (`croqui::elevacao`, P1a): a parede vista de frente, medida do canto
//! esquerdo do cômodo. As plantas são montadas direto no `modelo`, como em `tests/medidas.rs`.
//!
//! Os números da tabela dos seis casos estão escritos aqui como o contrato os dá. Não são
//! calculados com a fórmula do código.

use cad2d::vistas::{Olhar, ParametrosVista, Vista, camadas, gerar_elevacao};
use croqui::elevacao::{
    AlturaDoPonto, AlvoDaFace, CaminhoNaFace, Canto, Face, FaixasDoPonto, FimDoTrecho,
    MudancaDaAbertura, MudancaDoPonto, ParedeDaFace, PeDireitoFeito, PontoDaFace, TrechoDaFaixa,
    TrechoNaFace, alterar_ponto, apagar_ponto, definir_abertura, definir_altura_do_ponto,
    definir_cano_do_ponto, definir_pe_direito, face, face_no_toque, faixas_do_ponto, inserir_ponto,
    inserir_ponto_com, inserir_ponto_com_cano, mover_ponto, outro_lado,
};
use croqui::elevacao::{FimDoTrecho::*, LadoDoTrecho::*};
use modelo::{
    Abertura, Ambiente, ApoioDoPonto, Comodo, ETIQUETA_A_DEFINIR_ALTURA,
    ETIQUETA_A_DEFINIR_PE_DIREITO, ETIQUETA_A_DEFINIR_PEITORIL, Etiqueta, Fase, Forma2D, Forro,
    Historico, Id, LadoPorta, LadoReferencia, Nivel, Parede, Ponto, PontoPlanta, Projeto, Registro,
    SentidoAbertura, TipoAbertura, TipoDePonto,
};
use modelo::{CaminhoDoCano, SentidoDoCano, TrechoDoCano};

mod comum;
use comum::Quadro;

/// Parede comum e cômodos montados por `planta`.
struct Planta {
    projeto: Projeto,
    nivel: Id<Nivel>,
    /// A parede comum (a que a tabela mede).
    comum: Id<Parede>,
    paredes: Vec<Id<Parede>>,
}

/// Um segmento de parede, em mm (início e fim).
type Segmento = ((f64, f64), (f64, f64));

/// Sentido da parede comum: de oeste para leste, ou o contrário.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Sentido {
    OesteLeste,
    LesteOeste,
}

/// O que a tabela da seção 1 dá para um lado: `origem`, `crescente`, `referencia`, a distância da
/// porta e o `s` do ponto a 300 mm do canto esquerdo.
#[derive(Clone, Copy, Debug)]
struct Esperado {
    origem: f64,
    crescente: bool,
    referencia: bool,
    distancia: f64,
    ponto_s: f64,
}

/// Uma linha da tabela: a parede comum (sentido, lado e `y` do eixo) e os dois lados.
#[derive(Clone, Copy, Debug)]
struct Caso {
    sentido: Sentido,
    lado: LadoReferencia,
    eixo: f64,
    coz: Esperado,
    corr: Esperado,
}

/// Seis linhas da tabela da seção 1 (cozinha de x 0 a 4000 e y 0 a 3000; corredor de y −1350 a
/// −150; porta de 800 com borda oeste em x = 400; ponto a 300 mm do canto de cada lado).
const SEIS: [Caso; 6] = [
    Caso {
        sentido: Sentido::OesteLeste,
        lado: LadoReferencia::Esquerdo,
        eixo: 0.0,
        coz: Esperado {
            origem: 4075.0,
            crescente: false,
            referencia: true,
            distancia: 2800.0,
            ponto_s: 3775.0,
        },
        corr: Esperado {
            origem: -75.0,
            crescente: true,
            referencia: false,
            distancia: 400.0,
            ponto_s: 375.0,
        },
    },
    Caso {
        sentido: Sentido::OesteLeste,
        lado: LadoReferencia::Centro,
        eixo: -75.0,
        coz: Esperado {
            origem: 4075.0,
            crescente: false,
            referencia: true,
            distancia: 2800.0,
            ponto_s: 3775.0,
        },
        corr: Esperado {
            origem: -75.0,
            crescente: true,
            referencia: false,
            distancia: 400.0,
            ponto_s: 375.0,
        },
    },
    Caso {
        sentido: Sentido::OesteLeste,
        lado: LadoReferencia::Direito,
        eixo: -150.0,
        coz: Esperado {
            origem: 4075.0,
            crescente: false,
            referencia: false,
            distancia: 2800.0,
            ponto_s: 3775.0,
        },
        corr: Esperado {
            origem: -75.0,
            crescente: true,
            referencia: true,
            distancia: 400.0,
            ponto_s: 375.0,
        },
    },
    Caso {
        sentido: Sentido::LesteOeste,
        lado: LadoReferencia::Esquerdo,
        eixo: -150.0,
        coz: Esperado {
            origem: -75.0,
            crescente: true,
            referencia: false,
            distancia: 2800.0,
            ponto_s: 375.0,
        },
        corr: Esperado {
            origem: 4075.0,
            crescente: false,
            referencia: true,
            distancia: 400.0,
            ponto_s: 3775.0,
        },
    },
    Caso {
        sentido: Sentido::LesteOeste,
        lado: LadoReferencia::Centro,
        eixo: -75.0,
        coz: Esperado {
            origem: -75.0,
            crescente: true,
            referencia: false,
            distancia: 2800.0,
            ponto_s: 375.0,
        },
        corr: Esperado {
            origem: 4075.0,
            crescente: false,
            referencia: true,
            distancia: 400.0,
            ponto_s: 3775.0,
        },
    },
    Caso {
        sentido: Sentido::LesteOeste,
        lado: LadoReferencia::Direito,
        eixo: 0.0,
        coz: Esperado {
            origem: -75.0,
            crescente: true,
            referencia: true,
            distancia: 2800.0,
            ponto_s: 375.0,
        },
        corr: Esperado {
            origem: 4075.0,
            crescente: false,
            referencia: false,
            distancia: 400.0,
            ponto_s: 3775.0,
        },
    },
];

/// Toque dentro da cozinha e dentro do corredor, na parede comum.
const COZ: (f64, f64) = (2000.0, 50.0);
const CORR: (f64, f64) = (2000.0, -100.0);

fn girar(p: PontoPlanta, graus: f64) -> PontoPlanta {
    let (s, c) = graus.to_radians().sin_cos();
    PontoPlanta::novo(p.x * c - p.y * s, p.x * s + p.y * c)
}

/// Projeto com um nível (de `elevacao`, pé-direito 2700), um ambiente, as paredes dadas (`altura`)
/// e um cômodo por contorno detectado. `comum_idx` é a parede comum na lista.
fn planta(
    paredes: &[(PontoPlanta, PontoPlanta, LadoReferencia, f64)],
    comum_idx: usize,
    altura: f64,
    elevacao: f64,
) -> Planta {
    let mut projeto = Projeto::novo("teste");
    let nivel = Id::novo();
    let ambiente = Id::novo();
    let mut ids = Vec::new();
    projeto
        .transacao("montar", |tx| {
            tx.inserir_com_id(
                nivel,
                Nivel {
                    nome: "Térreo".into(),
                    elevacao,
                    pe_direito: 2700.0,
                    ordem: 0,
                    etiquetas: vec![],
                },
            )?;
            tx.inserir_com_id(
                ambiente,
                Ambiente {
                    nome: "Sala".into(),
                    pe_direito: 2700.0,
                    ordem: 0,
                    nivel: Some(nivel),
                    etiquetas: vec![],
                    codigo: 0,
                },
            )?;
            for (a, b, lado, espessura) in paredes {
                ids.push(tx.inserir(Parede {
                    ambiente,
                    nivel: None,
                    inicio: *a,
                    fim: *b,
                    espessura: *espessura,
                    altura,
                    lado_referencia: *lado,
                    fase: Fase::Existente,
                    etiquetas: vec![],
                    material_face_esquerda: None,
                    material_face_direita: None,
                }));
            }
            Ok(())
        })
        .expect("transação de teste");
    let contornos = projeto.detectar_contornos_de_ambiente(ambiente);
    projeto
        .transacao("comodos", |tx| {
            for (i, c) in contornos.iter().enumerate() {
                tx.inserir(Comodo {
                    nome: format!("Cômodo {}", i + 1),
                    nivel,
                    ambiente: Some(ambiente),
                    contorno: c.clone(),
                    pe_direito: None,
                    etiquetas: vec![],
                    medidas_travadas: vec![],
                });
            }
            Ok(())
        })
        .expect("cômodos de teste");
    Planta {
        projeto,
        nivel,
        comum: ids[comum_idx],
        paredes: ids,
    }
}

/// A cozinha e o corredor da tabela, com a parede comum do `caso`, girados `graus`, com as paredes
/// de `extra` (em Centro de 150) depois da comum. Sem porta nem ponto.
fn cozinha_e_corredor_com(
    caso: &Caso,
    graus: f64,
    extra: &[Segmento],
    altura: f64,
    elevacao: f64,
) -> Planta {
    let g = |x: f64, y: f64| girar(PontoPlanta::novo(x, y), graus);
    let c = LadoReferencia::Centro;
    let mut paredes = vec![
        (g(-75.0, -1425.0), g(-75.0, 3075.0), c, 150.0),
        (g(4075.0, -1425.0), g(4075.0, 3075.0), c, 150.0),
        (g(-75.0, 3075.0), g(4075.0, 3075.0), c, 150.0),
        (g(-75.0, -1425.0), g(4075.0, -1425.0), c, 150.0),
    ];
    let (a, b) = match caso.sentido {
        Sentido::OesteLeste => (g(-75.0, caso.eixo), g(4075.0, caso.eixo)),
        Sentido::LesteOeste => (g(4075.0, caso.eixo), g(-75.0, caso.eixo)),
    };
    paredes.push((a, b, caso.lado, 150.0));
    for (p, q) in extra {
        paredes.push((g(p.0, p.1), g(q.0, q.1), c, 150.0));
    }
    planta(&paredes, 4, altura, elevacao)
}

fn cozinha_e_corredor(caso: &Caso, graus: f64, extra: &[Segmento]) -> Planta {
    cozinha_e_corredor_com(caso, graus, extra, 2700.0, 0.0)
}

/// Porta de 800 na parede comum (`posicao` 475 de oeste para leste, 2875 o contrário) e um ponto
/// de cada lado, cada um com o `s` e o `lado_referencia` da tabela.
fn com_porta_e_pontos(p: &mut Planta, caso: &Caso) {
    let posicao = match caso.sentido {
        Sentido::OesteLeste => 475.0,
        Sentido::LesteOeste => 2875.0,
    };
    let comum = p.comum;
    p.projeto
        .transacao("porta", |tx| {
            Ok(tx.inserir(Abertura {
                parede: comum,
                tipo: TipoAbertura::Porta,
                posicao,
                largura: 800.0,
                altura: 2100.0,
                peitoril: 0.0,
                sentido: None,
                detalhe: None,
                fase: Fase::Existente,
                etiquetas: vec![],
            }))
        })
        .expect("porta de teste");
    for esp in [caso.coz, caso.corr] {
        let ponto = Ponto {
            tipo: TipoDePonto::TomadaBaixa,
            apoio: ApoioDoPonto::Parede {
                parede: comum,
                posicao: esp.ponto_s,
                lado_referencia: esp.referencia,
            },
            altura: None,
            cano: Vec::new(),
            potencia_w: None,
            comandos: Vec::new(),
            circuito: None,
            observacao: String::new(),
            fase: Fase::Existente,
            etiquetas: vec![],
        };
        p.projeto
            .transacao("ponto", |tx| Ok(tx.inserir(ponto)))
            .expect("ponto de teste");
    }
}

/// A face do lado tocado em `toque` (girado `graus`) na parede comum, já lida.
fn face_no(p: &Planta, toque: (f64, f64), graus: f64) -> Face {
    let t = girar(PontoPlanta::novo(toque.0, toque.1), graus);
    face_na(p, p.comum, t)
}

/// A face do lado tocado em `toque` na parede `parede`, já lida.
fn face_na(p: &Planta, parede: Id<Parede>, toque: PontoPlanta) -> Face {
    let alvo = face_no_toque(&p.projeto, p.nivel, parede, toque).expect("o toque acha uma face");
    face(&p.projeto, p.nivel, &alvo).expect("a face do toque existe")
}

fn alvo_no(p: &Planta, toque: (f64, f64)) -> AlvoDaFace {
    face_no(p, toque, 0.0).alvo
}

fn parede_da(f: &Face, id: Id<Parede>) -> ParedeDaFace {
    *f.paredes
        .iter()
        .find(|w| w.parede == id)
        .expect("a parede está na face")
}

fn extremos(alvo: &AlvoDaFace) -> ((f64, f64), (f64, f64)) {
    match *alvo {
        AlvoDaFace::Aresta { esquerdo, direito }
        | AlvoDaFace::Solta {
            esquerdo, direito, ..
        } => ((esquerdo.x, esquerdo.y), (direito.x, direito.y)),
    }
}

/// `p` girado `graus`, como par.
fn girar_par(p: (f64, f64), graus: f64) -> (f64, f64) {
    let q = girar(PontoPlanta::novo(p.0, p.1), graus);
    (q.x, q.y)
}

/// O lugar no mundo do `s` de uma parede, pelo início e pela direção dela (sem `ParedeDaFace`).
fn no_mundo(p: &Planta, parede: Id<Parede>, s: f64) -> (f64, f64) {
    let w = p.projeto.paredes().obter(parede).expect("a parede existe");
    let (dx, dy) = (w.fim.x - w.inicio.x, w.fim.y - w.inicio.y);
    let c = dx.hypot(dy);
    (w.inicio.x + dx / c * s, w.inicio.y + dy / c * s)
}

/// As duas pontas da abertura `id`, no mundo, têm de ser as `esperadas` (em qualquer ordem).
fn confere_pontas(p: &Planta, id: Id<Abertura>, esperadas: [(f64, f64); 2], onde: &str) {
    let ab = abertura(p, id);
    let pontas = [
        no_mundo(p, ab.parede, ab.posicao),
        no_mundo(p, ab.parede, ab.posicao + ab.largura),
    ];
    for e in esperadas {
        let perto = pontas
            .iter()
            .any(|q| (q.0 - e.0).abs() <= 1e-6 && (q.1 - e.1).abs() <= 1e-6);
        assert!(perto, "{onde}: a ponta {e:?} não está entre {pontas:?}");
    }
}

/// Ponto de tomada baixa a 300 mm do canto esquerdo da face `alvo`.
fn ponto_a_300(p: &mut Planta, alvo: &AlvoDaFace) -> Id<Ponto> {
    inserir_ponto(
        &mut p.projeto,
        p.nivel,
        alvo,
        TipoDePonto::TomadaBaixa,
        300.0,
        None,
    )
    .expect("o ponto cabe na parede")
    .0
}

fn confere(a: f64, b: f64, onde: &str) {
    assert!((a - b).abs() <= 1e-6, "{onde}: {a} deveria ser {b}");
}

fn confere_ponto(p: (f64, f64), q: (f64, f64), onde: &str) {
    confere(p.0, q.0, &format!("{onde} x"));
    confere(p.1, q.1, &format!("{onde} y"));
}

fn conferir_lado(
    f: &Face,
    esp: &Esperado,
    comum: Id<Parede>,
    (e, d): ((f64, f64), (f64, f64)),
    ctx: &str,
) {
    let (esquerdo, direito) = extremos(&f.alvo);
    confere_ponto(esquerdo, e, &format!("{ctx} esquerdo"));
    confere_ponto(direito, d, &format!("{ctx} direito"));
    confere(f.largura, 4000.0, &format!("{ctx} largura"));
    let pw = parede_da(f, comum);
    confere(pw.origem, esp.origem, &format!("{ctx} origem"));
    assert_eq!(pw.crescente, esp.crescente, "{ctx} crescente");
    assert_eq!(pw.referencia, esp.referencia, "{ctx} referencia");
    confere(
        pw.eixo_do_x(300.0),
        esp.ponto_s,
        &format!("{ctx} eixo_do_x(300)"),
    );
    assert_eq!(f.aberturas.len(), 1, "{ctx}: uma porta");
    confere(
        f.aberturas[0].distancia,
        esp.distancia,
        &format!("{ctx} distancia da porta"),
    );
    assert_eq!(
        f.pontos.len(),
        1,
        "{ctx}: um ponto (o do outro lado não entra)"
    );
    confere(
        f.pontos[0].distancia,
        300.0,
        &format!("{ctx} distancia do ponto"),
    );
}

#[test]
fn tabela_dos_seis_casos() {
    for (i, caso) in SEIS.iter().enumerate() {
        let mut p = cozinha_e_corredor(caso, 0.0, &[]);
        com_porta_e_pontos(&mut p, caso);
        let fc = face_no(&p, COZ, 0.0);
        let fk = face_no(&p, CORR, 0.0);
        conferir_lado(
            &fc,
            &caso.coz,
            p.comum,
            ((4000.0, 0.0), (0.0, 0.0)),
            &format!("caso {i} cozinha"),
        );
        conferir_lado(
            &fk,
            &caso.corr,
            p.comum,
            ((0.0, -150.0), (4000.0, -150.0)),
            &format!("caso {i} corredor"),
        );
    }
}

#[test]
fn os_dois_lados_somam_a_largura() {
    for graus in [0.0, 17.0, 30.0, 90.0, 213.0] {
        for (i, caso) in SEIS.iter().enumerate() {
            let mut p = cozinha_e_corredor(caso, graus, &[]);
            com_porta_e_pontos(&mut p, caso);
            let fc = face_no(&p, COZ, graus);
            let fk = face_no(&p, CORR, graus);
            assert_eq!(
                fc.aberturas.len(),
                1,
                "caso {i} a {graus} graus: porta na cozinha"
            );
            assert_eq!(
                fk.aberturas.len(),
                1,
                "caso {i} a {graus} graus: porta no corredor"
            );
            let soma = fc.aberturas[0].distancia + fk.aberturas[0].distancia;
            confere(soma, 4000.0 - 800.0, &format!("caso {i} a {graus} graus"));
            confere(fc.largura, 4000.0, "largura da cozinha");
            confere(fk.largura, 4000.0, "largura do corredor");
            // Cada lado, com os números da tabela (distância da porta, origem, sentido, referência
            // e `eixo_do_x(300)`): o desenho girado vê a mesma face, com os cantos girados.
            let r = |x: f64, y: f64| girar_par((x, y), graus);
            conferir_lado(
                &fc,
                &caso.coz,
                p.comum,
                (r(4000.0, 0.0), r(0.0, 0.0)),
                &format!("caso {i} cozinha a {graus} graus"),
            );
            conferir_lado(
                &fk,
                &caso.corr,
                p.comum,
                (r(0.0, -150.0), r(4000.0, -150.0)),
                &format!("caso {i} corredor a {graus} graus"),
            );
        }
    }
}

#[test]
fn ida_e_volta_entre_x_e_eixo() {
    for origem in [-75.0, 4075.0, 123.5] {
        for crescente in [true, false] {
            let pw = ParedeDaFace {
                parede: Id::novo(),
                x0: 0.0,
                x1: 0.0,
                altura: 2700.0,
                comprimento: 4150.0,
                origem,
                crescente,
                referencia: true,
            };
            for s in [0.0, 300.0, 1234.5, 4150.0] {
                confere(pw.eixo_do_x(pw.x_do_eixo(s)), s, "s");
            }
            for x in [-75.0, 0.0, 300.0, 4000.0] {
                confere(pw.x_do_eixo(pw.eixo_do_x(x)), x, "x");
            }
            for posicao in [0.0, 475.0, 2875.0] {
                let d = pw.distancia_da_abertura(posicao, 800.0);
                confere(
                    pw.posicao_da_abertura(d, 800.0),
                    posicao,
                    "posicao da abertura",
                );
            }
        }
    }
}

/// A elevação do `cad2d` (`gerar_elevacao`) põe a porta no mesmo lugar: a borda esquerda do
/// retângulo da porta, mais o deslocamento do comentário da P1a, é a `distancia`.
fn borda_da_porta(v: &Vista, largura: f64, altura: f64) -> f64 {
    v.documento
        .modelo
        .iter()
        .filter(|e| e.comuns.camada == camadas::ABERTURA)
        .filter_map(|e| match &e.forma {
            Forma2D::Polilinha(p) if p.fechada && p.vertices.len() == 4 => Some(p),
            _ => None,
        })
        .find_map(|p| {
            let x0 = p.vertices.iter().map(|v| v.x).fold(f64::INFINITY, f64::min);
            let x1 = p
                .vertices
                .iter()
                .map(|v| v.x)
                .fold(f64::NEG_INFINITY, f64::max);
            let y0 = p.vertices.iter().map(|v| v.y).fold(f64::INFINITY, f64::min);
            let y1 = p
                .vertices
                .iter()
                .map(|v| v.y)
                .fold(f64::NEG_INFINITY, f64::max);
            let certo = (x1 - x0 - largura).abs() < 1e-6 && (y1 - y0 - altura).abs() < 1e-6;
            certo.then_some(x0)
        })
        .expect("a porta aparece no desenho da elevação")
}

#[test]
fn bate_com_a_elevacao_do_cad2d() {
    for (i, caso) in SEIS.iter().enumerate() {
        let mut p = cozinha_e_corredor(caso, 0.0, &[]);
        com_porta_e_pontos(&mut p, caso);
        for (quem, f, esp) in [
            ("cozinha", face_no(&p, COZ, 0.0), caso.coz),
            ("corredor", face_no(&p, CORR, 0.0), caso.corr),
        ] {
            let pw = parede_da(&f, p.comum);
            let (olhar, deslocamento) = if pw.crescente {
                (Olhar::ParaEsquerda, pw.origem)
            } else {
                (Olhar::ParaDireita, pw.origem - pw.comprimento)
            };
            let vista = gerar_elevacao(&p.projeto, p.comum, olhar, &ParametrosVista::default());
            let x0 = borda_da_porta(&vista, 800.0, 2100.0);
            confere(
                x0 + deslocamento,
                esp.distancia,
                &format!("caso {i} {quem} no cad2d"),
            );
        }
    }
}

#[test]
fn paredes_em_linha_viram_uma_face() {
    let c = LadoReferencia::Centro;
    let ordens: [[usize; 5]; 2] = [[0, 1, 2, 3, 4], [1, 0, 2, 3, 4]];
    let base = [
        (pt(0.0, 0.0), pt(2500.0, 0.0), c, 150.0),
        (pt(6000.0, 0.0), pt(2500.0, 0.0), c, 150.0),
        (pt(6000.0, 0.0), pt(6000.0, 3000.0), c, 150.0),
        (pt(6000.0, 3000.0), pt(0.0, 3000.0), c, 150.0),
        (pt(0.0, 3000.0), pt(0.0, 0.0), c, 150.0),
    ];
    for ordem in ordens {
        let lista: Vec<_> = ordem.iter().map(|&i| base[i]).collect();
        let p = planta(&lista, 0, 2700.0, 0.0);
        let p0 = p.paredes[ordem.iter().position(|&i| i == 0).expect("P0")];
        let p1 = p.paredes[ordem.iter().position(|&i| i == 1).expect("P1")];
        let f = face_na(&p, p0, pt(1000.0, 0.0));
        let (e, d) = extremos(&f.alvo);
        confere_ponto(e, (5925.0, 75.0), "E");
        confere_ponto(d, (75.0, 75.0), "D");
        confere(f.largura, 5850.0, "largura");
        assert_eq!(
            f.paredes.len(),
            2,
            "as duas paredes em linha formam uma face"
        );
        let w1 = parede_da(&f, p1);
        confere(w1.origem, -75.0, "P1 origem");
        assert!(
            w1.crescente && !w1.referencia,
            "P1 crescente e referencia false"
        );
        confere(w1.x0, 0.0, "P1 x0");
        confere(w1.x1, 3425.0, "P1 x1");
        let w0 = parede_da(&f, p0);
        confere(w0.origem, 5925.0, "P0 origem");
        assert!(
            !w0.crescente && w0.referencia,
            "P0 não crescente e referencia true"
        );
        confere(w0.x0, 3425.0, "P0 x0");
        confere(w0.x1, 5850.0, "P0 x1");
    }

    // Degrau: 150 e 300 de espessura na mesma linha dão duas faces.
    let degrau = [
        (pt(0.0, 0.0), pt(2500.0, 0.0), c, 150.0),
        (pt(6000.0, 0.0), pt(2500.0, 0.0), c, 300.0),
        (pt(6000.0, 0.0), pt(6000.0, 3000.0), c, 150.0),
        (pt(6000.0, 3000.0), pt(0.0, 3000.0), c, 150.0),
        (pt(0.0, 3000.0), pt(0.0, 0.0), c, 150.0),
    ];
    let p = planta(&degrau, 0, 2700.0, 0.0);
    let a = p.paredes[0];
    let b = p.paredes[1];
    let fa = face_na(&p, a, pt(1000.0, 0.0));
    let fb = face_na(&p, b, pt(4000.0, 0.0));
    assert_ne!(fa.alvo, fb.alvo, "degrau: duas faces");
    assert_eq!(fa.paredes.len(), 1, "degrau: a face de A tem só A");
    assert_eq!(fb.paredes.len(), 1, "degrau: a face de B tem só B");
}

fn pt(x: f64, y: f64) -> PontoPlanta {
    PontoPlanta::novo(x, y)
}

#[test]
fn divisoria_em_t_separa_as_faces() {
    let c = LadoReferencia::Centro;
    let paredes = [
        (pt(0.0, 0.0), pt(6000.0, 0.0), c, 150.0),
        (pt(6000.0, 0.0), pt(6000.0, 3000.0), c, 150.0),
        (pt(6000.0, 3000.0), pt(0.0, 3000.0), c, 150.0),
        (pt(0.0, 3000.0), pt(0.0, 0.0), c, 150.0),
        (pt(2500.0, 0.0), pt(2500.0, 3000.0), c, 150.0),
    ];
    let mut p = planta(&paredes, 0, 2700.0, 0.0);
    let comum = p.comum;
    p.projeto
        .transacao("porta", |tx| {
            Ok(tx.inserir(Abertura {
                parede: comum,
                tipo: TipoAbertura::Porta,
                posicao: 1525.0,
                largura: 800.0,
                altura: 2100.0,
                peitoril: 0.0,
                sentido: None,
                detalhe: None,
                fase: Fase::Existente,
                etiquetas: vec![],
            }))
        })
        .expect("porta de teste");
    let esquerda = face_no(&p, (1000.0, 0.0), 0.0);
    let direita = face_no(&p, (4000.0, 0.0), 0.0);
    let (e, d) = extremos(&esquerda.alvo);
    confere_ponto(e, (2425.0, 75.0), "esquerda E");
    confere_ponto(d, (75.0, 75.0), "esquerda D");
    confere(esquerda.largura, 2350.0, "esquerda largura");
    confere(
        parede_da(&esquerda, comum).origem,
        2425.0,
        "esquerda origem",
    );
    assert_eq!(esquerda.aberturas.len(), 1);
    confere(esquerda.aberturas[0].distancia, 100.0, "porta na esquerda");

    let (e, d) = extremos(&direita.alvo);
    confere_ponto(e, (5925.0, 75.0), "direita E");
    confere_ponto(d, (2575.0, 75.0), "direita D");
    confere(direita.largura, 3350.0, "direita largura");
    confere(parede_da(&direita, comum).origem, 5925.0, "direita origem");
    assert!(
        direita.aberturas.is_empty(),
        "a porta não aparece na direita"
    );
}

#[test]
fn ponto_do_outro_lado_nao_aparece() {
    for (i, caso) in SEIS.iter().enumerate() {
        let mut p = cozinha_e_corredor(caso, 0.0, &[]);
        com_porta_e_pontos(&mut p, caso);
        let fc = face_no(&p, COZ, 0.0);
        let fk = face_no(&p, CORR, 0.0);
        assert_eq!(fc.pontos.len(), 1, "caso {i}: a cozinha vê só a sua tomada");
        assert_eq!(
            fk.pontos.len(),
            1,
            "caso {i}: o corredor vê só a sua tomada"
        );
        confere(fc.pontos[0].distancia, 300.0, "tomada da cozinha");
        confere(fk.pontos[0].distancia, 300.0, "tomada do corredor");
    }
}

#[test]
fn ponto_sem_altura_continua_none() {
    let mut p = cozinha_e_corredor(&SEIS[0], 0.0, &[]);
    com_porta_e_pontos(&mut p, &SEIS[0]);
    let f = face_no(&p, COZ, 0.0);
    assert_eq!(f.pontos.len(), 1);
    assert_eq!(f.pontos[0].altura, None, "ponto sem altura não ganha uma");
}

#[test]
fn nivel_com_cota_nao_muda_as_alturas() {
    let mut baixo = cozinha_e_corredor_com(&SEIS[0], 0.0, &[], 2700.0, 0.0);
    let mut alto = cozinha_e_corredor_com(&SEIS[0], 0.0, &[], 2700.0, 2800.0);
    com_porta_e_pontos(&mut baixo, &SEIS[0]);
    com_porta_e_pontos(&mut alto, &SEIS[0]);
    com_janela(&mut baixo);
    com_janela(&mut alto);
    let fb = face_no(&baixo, COZ, 0.0);
    let fa = face_no(&alto, COZ, 0.0);
    confere(fa.pe_direito, fb.pe_direito, "pé-direito");
    confere(fa.pe_direito, 2700.0, "pé-direito do nível");
    confere(
        parede_da(&fa, alto.comum).altura,
        2700.0,
        "altura da parede",
    );
    assert_eq!(fa.pontos[0].altura, fb.pontos[0].altura, "altura do ponto");
    let porta = |f: &Face| {
        f.aberturas
            .iter()
            .find(|a| a.tipo == TipoAbertura::Porta)
            .expect("a porta está na face")
            .distancia
    };
    confere(porta(&fa), porta(&fb), "distância da porta");
    for (f, nivel) in [(&fb, "nível 0"), (&fa, "nível 2800")] {
        let janela = f
            .aberturas
            .iter()
            .find(|a| a.tipo == TipoAbertura::Janela)
            .expect("a janela está na face");
        confere(
            janela.peitoril,
            1100.0,
            &format!("peitoril da janela, {nivel}"),
        );
        confere(janela.altura, 1000.0, &format!("altura da janela, {nivel}"));
    }
}

/// Janela de 1200 com peitoril 1100 e altura 1000 na parede comum, a `x` 2000 do mundo.
fn com_janela(p: &mut Planta) {
    let comum = p.comum;
    p.projeto
        .transacao("janela", |tx| {
            Ok(tx.inserir(Abertura {
                parede: comum,
                tipo: TipoAbertura::Janela,
                posicao: 2000.0,
                largura: 1200.0,
                altura: 1000.0,
                peitoril: 1100.0,
                sentido: None,
                detalhe: None,
                fase: Fase::Existente,
                etiquetas: vec![],
            }))
        })
        .expect("janela de teste");
}

#[test]
fn toque_escolhe_o_lado() {
    let mut p = cozinha_e_corredor(&SEIS[0], 0.0, &[]);
    com_porta_e_pontos(&mut p, &SEIS[0]);
    // Um pouco acima e abaixo do meio da parede comum, e no eixo.
    let (e, _) = extremos(&alvo_no(&p, (2000.0, 10.0)));
    confere_ponto(e, (4000.0, 0.0), "acima do meio: cozinha");
    let (e, _) = extremos(&alvo_no(&p, (2000.0, -100.0)));
    confere_ponto(e, (0.0, -150.0), "abaixo do meio: corredor");
    let (e, _) = extremos(&alvo_no(&p, (2000.0, 0.0)));
    confere_ponto(e, (4000.0, 0.0), "no eixo: cozinha");

    // Sobre a ponta da divisória de um T: o lado com a falta menor (o da esquerda).
    let c = LadoReferencia::Centro;
    let t = [
        (pt(0.0, 0.0), pt(6000.0, 0.0), c, 150.0),
        (pt(6000.0, 0.0), pt(6000.0, 3000.0), c, 150.0),
        (pt(6000.0, 3000.0), pt(0.0, 3000.0), c, 150.0),
        (pt(0.0, 3000.0), pt(0.0, 0.0), c, 150.0),
        (pt(2500.0, 0.0), pt(2500.0, 3000.0), c, 150.0),
    ];
    let tp = planta(&t, 0, 2700.0, 0.0);
    let alvo = face_no_toque(&tp.projeto, tp.nivel, tp.comum, pt(2425.0, 0.0)).expect("T");
    let (e, _) = extremos(&alvo);
    confere_ponto(e, (2425.0, 75.0), "ponta da divisória");

    // Fora do cômodo, numa parede com cômodo de um lado só: cai no outro lado.
    let sala = [
        (pt(0.0, 0.0), pt(3000.0, 0.0), c, 150.0),
        (pt(3000.0, 0.0), pt(3000.0, 3000.0), c, 150.0),
        (pt(3000.0, 3000.0), pt(0.0, 3000.0), c, 150.0),
        (pt(0.0, 3000.0), pt(0.0, 0.0), c, 150.0),
    ];
    let sp = planta(&sala, 0, 2700.0, 0.0);
    let fora = face_no_toque(&sp.projeto, sp.nivel, sp.comum, pt(1500.0, -40.0))
        .expect("toque de fora cai no cômodo do outro lado");
    // A única face que existe é a de dentro da sala (y = 75, de x = 2925 a x = 75).
    assert!(
        matches!(fora, AlvoDaFace::Aresta { .. }),
        "toque de fora: é a aresta da sala"
    );
    let (e, d) = extremos(&fora);
    confere_ponto(e, (2925.0, 75.0), "toque de fora: E");
    confere_ponto(d, (75.0, 75.0), "toque de fora: D");
}

#[test]
fn parede_solta() {
    for (lado, esquerdo, direito, distancia) in [
        (LadoReferencia::Esquerdo, (3000.0, 0.0), (0.0, 0.0), 1700.0),
        (LadoReferencia::Direito, (0.0, 0.0), (3000.0, 0.0), 500.0),
    ] {
        let s = [(pt(0.0, 0.0), pt(3000.0, 0.0), lado, 150.0)];
        let mut p = planta(&s, 0, 2700.0, 0.0);
        let parede = p.comum;
        p.projeto
            .transacao("porta", |tx| {
                Ok(tx.inserir(Abertura {
                    parede,
                    tipo: TipoAbertura::Porta,
                    posicao: 500.0,
                    largura: 800.0,
                    altura: 2100.0,
                    peitoril: 0.0,
                    sentido: None,
                    detalhe: None,
                    fase: Fase::Existente,
                    etiquetas: vec![],
                }))
            })
            .expect("porta de teste");
        let alvo = face_no_toque(&p.projeto, p.nivel, parede, pt(1500.0, 0.0)).expect("solta");
        match alvo {
            AlvoDaFace::Solta {
                parede: q,
                esquerdo: e,
                direito: d,
            } => {
                assert_eq!(q, parede);
                confere_ponto((e.x, e.y), esquerdo, "E da solta");
                confere_ponto((d.x, d.y), direito, "D da solta");
            }
            other => panic!("deveria ser solta: {other:?}"),
        }
        let f = face(&p.projeto, p.nivel, &alvo).expect("face da solta");
        assert_eq!(f.comodo, None, "solta não tem cômodo");
        assert_eq!(f.aberturas.len(), 1);
        confere(f.aberturas[0].distancia, distancia, "porta na solta");
        assert_eq!(
            outro_lado(&p.projeto, p.nivel, &alvo),
            None,
            "solta não tem outro lado"
        );
    }
}

#[test]
fn outro_lado_vai_e_volta() {
    let p = cozinha_e_corredor(&SEIS[0], 0.0, &[]);
    let coz = alvo_no(&p, COZ);
    let corr = alvo_no(&p, CORR);
    assert_eq!(outro_lado(&p.projeto, p.nivel, &coz), Some(corr));
    assert_eq!(outro_lado(&p.projeto, p.nivel, &corr), Some(coz));

    // Com um T do outro lado: a cozinha vai para o trecho de maior comprimento em comum.
    // A divisória termina nos eixos da parede de baixo (y = −1425) e da parede comum (y = 0).
    let extra = [((3000.0, -1425.0), (3000.0, 0.0))];
    let q = cozinha_e_corredor(&SEIS[0], 0.0, &extra);
    let coz = alvo_no(&q, COZ);
    let esquerda = alvo_no(&q, (1500.0, -100.0));
    assert_eq!(outro_lado(&q.projeto, q.nivel, &coz), Some(esquerda));
    let (e, d) = extremos(&esquerda);
    confere_ponto(e, (0.0, -150.0), "E do corredor da esquerda");
    confere_ponto(d, (2925.0, -150.0), "D do corredor da esquerda");
    assert_eq!(outro_lado(&q.projeto, q.nivel, &esquerda), Some(coz));
}

#[test]
fn projeto_do_windows_sem_nivel() {
    let pasta = concat!(env!("CARGO_MANIFEST_DIR"), "/../web/testes/dados");
    let caminho = std::path::Path::new(pasta).join("obra-com-moveis.axarq");
    let projeto =
        arquivo::Documento::abrir_somente_leitura(&caminho, arquivo::Configuracao::padrao())
            .unwrap_or_else(|e| panic!("abrir obra-com-moveis.axarq: {e}"))
            .projeto;
    let antes = projeto.clone();
    let nivel: Id<Nivel> = Id::novo();
    let mut achados = 0;
    for (id, w) in projeto.paredes().iter() {
        let (dx, dy) = (w.fim.x - w.inicio.x, w.fim.y - w.inicio.y);
        let len = dx.hypot(dy);
        if len < 1.0 {
            continue;
        }
        let meio = pt((w.inicio.x + w.fim.x) / 2.0, (w.inicio.y + w.fim.y) / 2.0);
        let n = (-dy / len, dx / len);
        for lado in [-100.0, 0.0, 100.0] {
            let toque = pt(meio.x + n.0 * lado, meio.y + n.1 * lado);
            if let Some(alvo) = face_no_toque(&projeto, nivel, id, toque) {
                let f = face(&projeto, nivel, &alvo).expect("todo lado dá face");
                assert_eq!(f.comodo, None, "projeto sem nível: sem cômodo");
                achados += 1;
            }
        }
    }
    assert!(achados > 0, "a obra de exemplo tem paredes com face");
    assert!(projeto == antes, "ler as faces não muda o projeto");
}

#[test]
fn alvo_velho_ou_ruim_recusa() {
    let p = cozinha_e_corredor(&SEIS[0], 0.0, &[]);
    let bom = alvo_no(&p, COZ);
    let (e, d) = extremos(&bom);
    let e = pt(e.0, e.1);
    let d = pt(d.0, d.1);

    // Canto com NaN.
    let nan = AlvoDaFace::Aresta {
        esquerdo: pt(f64::NAN, 0.0),
        direito: d,
    };
    assert!(face(&p.projeto, p.nivel, &nan).is_err(), "NaN recusa");

    // Cantos trocados: o outro lado tem E e D trocados, mas aqui não há cômodo com esses cantos.
    let trocado = AlvoDaFace::Aresta {
        esquerdo: d,
        direito: e,
    };
    assert!(
        face(&p.projeto, p.nivel, &trocado).is_err(),
        "cantos trocados recusam"
    );

    // Parede solta que não existe.
    let solta = AlvoDaFace::Solta {
        parede: Id::novo(),
        esquerdo: e,
        direito: d,
    };
    assert!(
        face(&p.projeto, p.nivel, &solta).is_err(),
        "parede que não existe recusa"
    );
    assert_eq!(
        face_no_toque(&p.projeto, p.nivel, Id::novo(), pt(1000.0, 0.0)),
        None
    );

    // Projeto vazio.
    let vazio = Projeto::novo("vazio");
    assert!(
        face(&vazio, Id::novo(), &bom).is_err(),
        "projeto vazio recusa"
    );
    assert_eq!(outro_lado(&vazio, Id::novo(), &bom), None);
}

// ---------------------------------------------------------------------------------------------
// P1b-1: pé-direito.

/// Alvo da face que o toque `(x, y)` acha na parede `parede` (sem girar).
fn alvo_em(p: &Planta, parede: Id<Parede>, toque: (f64, f64)) -> AlvoDaFace {
    face_no_toque(&p.projeto, p.nivel, parede, pt(toque.0, toque.1)).expect("o toque acha uma face")
}

/// Cômodo da face que o toque acha na parede comum.
fn comodo_no(p: &Planta, toque: (f64, f64)) -> Id<Comodo> {
    face_no(p, toque, 0.0)
        .comodo
        .expect("o toque acha um cômodo")
}

/// Altura, em mm, da parede `id`.
fn altura(p: &Planta, id: Id<Parede>) -> f64 {
    p.projeto.obter(id).expect("a parede existe").altura
}

/// Confere uma linha da tabela da seção 1 do contrato (pé-direito): cozinha, corredor, parede de
/// cima, comum, esquerda, direita e de baixo, nessa ordem.
fn confere_linha(p: &Planta, linha: [f64; 7], onde: &str) {
    const COLUNAS: [&str; 7] = [
        "cozinha",
        "corredor",
        "parede de cima",
        "comum",
        "esquerda",
        "direita",
        "de baixo",
    ];
    let lidos = [
        face_no(p, COZ, 0.0).pe_direito,
        face_no(p, CORR, 0.0).pe_direito,
        altura(p, p.paredes[2]),
        altura(p, p.comum),
        altura(p, p.paredes[0]),
        altura(p, p.paredes[1]),
        altura(p, p.paredes[3]),
    ];
    for ((lido, esperado), nome) in lidos.iter().zip(linha).zip(COLUNAS) {
        confere(*lido, esperado, &format!("{onde}: {nome}"));
    }
}

/// Abertura de `tipo` na parede `parede`, com `posicao` (a borda mais perto do início da parede).
fn inserir_abertura(
    p: &mut Planta,
    parede: Id<Parede>,
    tipo: TipoAbertura,
    posicao: f64,
    largura: f64,
    altura: f64,
    peitoril: f64,
) {
    p.projeto
        .transacao("abertura de teste", |tx| {
            Ok(tx.inserir(Abertura {
                parede,
                tipo,
                posicao,
                largura,
                altura,
                peitoril,
                sentido: None,
                detalhe: None,
                fase: Fase::Existente,
                etiquetas: vec![],
            }))
        })
        .expect("abertura de teste");
}

/// Porta de 800 × 2100 na parede.
fn porta_em(p: &mut Planta, parede: Id<Parede>, posicao: f64) {
    inserir_abertura(p, parede, TipoAbertura::Porta, posicao, 800.0, 2100.0, 0.0);
}

/// Janela de `largura` × `altura`, com `peitoril`, na parede.
fn janela_em(
    p: &mut Planta,
    parede: Id<Parede>,
    posicao: f64,
    largura: f64,
    altura: f64,
    peitoril: f64,
) {
    inserir_abertura(
        p,
        parede,
        TipoAbertura::Janela,
        posicao,
        largura,
        altura,
        peitoril,
    );
}

/// Ponto de tomada alta, a `altura` do piso, na parede (lado de referência do lado da cozinha).
fn tomada_em(p: &mut Planta, parede: Id<Parede>, posicao: f64, altura: f64) {
    let ponto = Ponto {
        tipo: TipoDePonto::TomadaAlta,
        apoio: ApoioDoPonto::Parede {
            parede,
            posicao,
            lado_referencia: true,
        },
        altura: Some(altura),
        cano: Vec::new(),
        potencia_w: None,
        comandos: Vec::new(),
        circuito: None,
        observacao: String::new(),
        fase: Fase::Existente,
        etiquetas: vec![],
    };
    p.projeto
        .transacao("ponto de teste", |tx| Ok(tx.inserir(ponto)))
        .expect("ponto de teste");
}

#[test]
fn pe_direito_da_cozinha_e_do_corredor() {
    let mut p = cozinha_e_corredor(&SEIS[0], 0.0, &[]);
    confere_linha(
        &p,
        [2700.0, 2700.0, 2700.0, 2700.0, 2700.0, 2700.0, 2700.0],
        "início",
    );

    let alvo = alvo_no(&p, COZ);
    let (feito, _) =
        definir_pe_direito(&mut p.projeto, p.nivel, &alvo, 2600.0).expect("cozinha → 2600");
    assert_eq!(
        feito,
        PeDireitoFeito {
            ajustadas: 1,
            mantidas: 0
        },
        "cozinha → 2600"
    );
    confere_linha(
        &p,
        [2600.0, 2700.0, 2600.0, 2700.0, 2700.0, 2700.0, 2700.0],
        "cozinha → 2600",
    );

    let alvo = alvo_no(&p, CORR);
    let (feito, _) =
        definir_pe_direito(&mut p.projeto, p.nivel, &alvo, 2600.0).expect("corredor → 2600");
    assert_eq!(
        feito,
        PeDireitoFeito {
            ajustadas: 4,
            mantidas: 0
        },
        "corredor → 2600"
    );
    confere_linha(
        &p,
        [2600.0, 2600.0, 2600.0, 2600.0, 2600.0, 2600.0, 2600.0],
        "corredor → 2600",
    );

    let alvo = alvo_no(&p, COZ);
    let (feito, _) =
        definir_pe_direito(&mut p.projeto, p.nivel, &alvo, 3000.0).expect("cozinha → 3000");
    assert_eq!(
        feito,
        PeDireitoFeito {
            ajustadas: 4,
            mantidas: 0
        },
        "cozinha → 3000"
    );
    confere_linha(
        &p,
        [3000.0, 2600.0, 3000.0, 3000.0, 3000.0, 3000.0, 2600.0],
        "cozinha → 3000",
    );
}

/// Como o contorno gravado do corredor chega ao teste de `pe_direito_respeita_vizinho_desatualizado`.
#[derive(Clone, Copy, Debug)]
enum Gravado {
    Original,
    /// O mesmo polígono, no sentido horário.
    Invertido,
    /// O mesmo polígono, com um vértice a mais no meio do lado de cima.
    ComVerticeNoMeio,
}

#[test]
fn pe_direito_respeita_vizinho_desatualizado() {
    for variante in [
        Gravado::Original,
        Gravado::Invertido,
        Gravado::ComVerticeNoMeio,
    ] {
        vizinho_desatualizado(variante);
    }
}

fn vizinho_desatualizado(variante: Gravado) {
    let mut p = cozinha_e_corredor(&SEIS[0], 0.0, &[]);
    let corredor = comodo_no(&p, CORR);
    // A parede de baixo do corredor foi movida (Windows) sem o contorno gravado do corredor
    // acompanhar: ela vai de y −1425 para −1625, e as duas laterais começam em −1625.
    let (baixo, esquerda, direita) = (p.paredes[3], p.paredes[0], p.paredes[1]);
    p.projeto
        .transacao("parede movida no Windows", |tx| {
            tx.alterar(baixo, |w| {
                w.inicio.y = -1625.0;
                w.fim.y = -1625.0;
            })?;
            tx.alterar(esquerda, |w| w.inicio.y = -1625.0)?;
            tx.alterar(direita, |w| w.inicio.y = -1625.0)?;
            tx.alterar(corredor, |c| match variante {
                Gravado::Original => {}
                Gravado::Invertido => c.contorno.reverse(),
                Gravado::ComVerticeNoMeio => {
                    // O lado de cima é o trecho de y −150; o vértice novo vai no meio dele.
                    let n = c.contorno.len();
                    let i = (0..n)
                        .find(|&i| {
                            let (a, b) = (c.contorno[i], c.contorno[(i + 1) % n]);
                            (a.y + 150.0).abs() < 1e-6 && (b.y + 150.0).abs() < 1e-6
                        })
                        .expect("o lado de cima do corredor");
                    let (a, b) = (c.contorno[i], c.contorno[(i + 1) % n]);
                    c.contorno.insert(i + 1, pt((a.x + b.x) / 2.0, a.y));
                }
            })?;
            Ok(())
        })
        .expect("mover as paredes");
    assert!(
        face_no(&p, COZ, 0.0).comodo.is_some(),
        "a face da cozinha tem cômodo"
    );
    assert_eq!(
        face_no(&p, CORR, 0.0).comodo,
        None,
        "a face do corredor não tem cômodo"
    );

    let alvo = alvo_no(&p, COZ);
    let (feito, _) =
        definir_pe_direito(&mut p.projeto, p.nivel, &alvo, 2600.0).expect("cozinha → 2600");
    assert_eq!(
        feito,
        PeDireitoFeito {
            ajustadas: 1,
            mantidas: 0
        },
        "cozinha → 2600 com o corredor desatualizado ({variante:?})"
    );
    confere_linha(
        &p,
        [2600.0, 2700.0, 2600.0, 2700.0, 2700.0, 2700.0, 2700.0],
        &format!("cozinha → 2600 com o corredor desatualizado ({variante:?})"),
    );
}

#[test]
fn pe_direito_ignora_comodo_antigo() {
    // Sala interna de 4000 x 3200 (paredes Centro de 150, a 2700). No mesmo nível, um cômodo
    // gravado de 4000 x 3000 no mesmo canto: é o cômodo de antes de a sala crescer. O lado de baixo
    // dele cai sobre a parede de baixo da sala, mas esse lado já tem o cômodo da sala.
    let paredes = [
        (
            pt(-75.0, -75.0),
            pt(-75.0, 3275.0),
            LadoReferencia::Centro,
            150.0,
        ),
        (
            pt(4075.0, -75.0),
            pt(4075.0, 3275.0),
            LadoReferencia::Centro,
            150.0,
        ),
        (
            pt(-75.0, 3275.0),
            pt(4075.0, 3275.0),
            LadoReferencia::Centro,
            150.0,
        ),
        (
            pt(-75.0, -75.0),
            pt(4075.0, -75.0),
            LadoReferencia::Centro,
            150.0,
        ),
    ];
    let mut p = planta(&paredes, 3, 2700.0, 0.0);
    let nivel = p.nivel;
    p.projeto
        .transacao("cômodo antigo", |tx| {
            tx.inserir(Comodo {
                nome: "Cômodo antigo".into(),
                nivel,
                ambiente: None,
                contorno: vec![
                    pt(0.0, 0.0),
                    pt(4000.0, 0.0),
                    pt(4000.0, 3000.0),
                    pt(0.0, 3000.0),
                ],
                pe_direito: None,
                etiquetas: vec![],
                medidas_travadas: vec![],
            });
            Ok(())
        })
        .expect("cômodo antigo de teste");

    let alvo = alvo_no(&p, (2000.0, 1600.0));
    let (feito, _) =
        definir_pe_direito(&mut p.projeto, p.nivel, &alvo, 2600.0).expect("sala → 2600");
    assert_eq!(
        feito,
        PeDireitoFeito {
            ajustadas: 4,
            mantidas: 0
        },
        "sala → 2600 com o cômodo antigo por perto"
    );
    for (i, id) in p.paredes.iter().enumerate() {
        confere(altura(&p, *id), 2600.0, &format!("parede {i} da sala"));
    }
}

#[test]
fn pe_direito_com_parede_que_mudou_de_espessura() {
    // A comum (lado de referência Esquerdo, a face da cozinha fica parada) muda de espessura sem
    // tocar em cômodo: a face do corredor anda, e o contorno gravado dele não encosta mais nela.
    // O contorno gravado continua dentro do corpo da parede, a até uma espessura dela.
    for espessura in [200.0, 100.0] {
        let mut p = cozinha_e_corredor(&SEIS[0], 0.0, &[]);
        let comum = p.comum;
        p.projeto
            .transacao("espessura da comum", |tx| {
                tx.alterar(comum, |w| w.espessura = espessura)?;
                Ok(())
            })
            .expect("mudar a espessura");
        // O ponto do corredor fica fora do corpo da comum (que agora vai de −espessura a 0): a
        // face do corredor é a que o toque acha do lado dele.
        let corredor_fora = (2000.0, -250.0);
        assert!(
            face_no(&p, COZ, 0.0).comodo.is_some(),
            "espessura {espessura}: a face da cozinha tem cômodo"
        );
        assert_eq!(
            face_no(&p, corredor_fora, 0.0).comodo,
            None,
            "espessura {espessura}: a face do corredor não tem cômodo"
        );

        let alvo = alvo_no(&p, COZ);
        let (feito, _) =
            definir_pe_direito(&mut p.projeto, p.nivel, &alvo, 2600.0).expect("cozinha → 2600");
        assert_eq!(
            feito,
            PeDireitoFeito {
                ajustadas: 1,
                mantidas: 0
            },
            "espessura {espessura}: cozinha → 2600"
        );
        let lidos = [
            face_no(&p, COZ, 0.0).pe_direito,
            altura(&p, p.paredes[2]),
            altura(&p, p.comum),
            altura(&p, p.paredes[0]),
            altura(&p, p.paredes[1]),
            altura(&p, p.paredes[3]),
        ];
        let esperados = [2600.0, 2600.0, 2700.0, 2700.0, 2700.0, 2700.0];
        for ((lido, esperado), nome) in lidos.iter().zip(esperados).zip([
            "cozinha", "de cima", "comum", "esquerda", "direita", "de baixo",
        ]) {
            confere(*lido, esperado, &format!("espessura {espessura}: {nome}"));
        }
    }
}

#[test]
fn pe_direito_sobe_parede_segurada_pelo_vizinho() {
    // Cozinha → 2600 (a comum e as laterais continuam em 2700, pedidas pelo corredor), depois
    // cozinha → 3000 sem mexer no corredor: a comum e as laterais sobem, porque estavam na altura
    // mais alta entre os donos (2700), e não só na do pé-direito antigo da cozinha (2600).
    let mut p = cozinha_e_corredor(&SEIS[0], 0.0, &[]);
    let alvo = alvo_no(&p, COZ);
    definir_pe_direito(&mut p.projeto, p.nivel, &alvo, 2600.0).expect("cozinha → 2600");
    let alvo = alvo_no(&p, COZ);
    let (feito, _) =
        definir_pe_direito(&mut p.projeto, p.nivel, &alvo, 3000.0).expect("cozinha → 3000");
    assert_eq!(
        feito,
        PeDireitoFeito {
            ajustadas: 4,
            mantidas: 0
        },
        "cozinha → 3000"
    );
    confere_linha(
        &p,
        [3000.0, 2700.0, 3000.0, 3000.0, 3000.0, 3000.0, 2700.0],
        "cozinha → 3000 depois de 2600",
    );
}

#[test]
fn pe_direito_com_divisoria_em_t() {
    let c = LadoReferencia::Centro;
    // 0: de baixo, inteira; 1: direita; 2: de cima, inteira; 3: esquerda; 4: divisória em x = 2500.
    let t = [
        (pt(0.0, 0.0), pt(6000.0, 0.0), c, 150.0),
        (pt(6000.0, 0.0), pt(6000.0, 3000.0), c, 150.0),
        (pt(6000.0, 3000.0), pt(0.0, 3000.0), c, 150.0),
        (pt(0.0, 3000.0), pt(0.0, 0.0), c, 150.0),
        (pt(2500.0, 0.0), pt(2500.0, 3000.0), c, 150.0),
    ];
    let mut p = planta(&t, 0, 2700.0, 0.0);
    let (de_baixo, direita, de_cima, esquerda, divisoria) = (
        p.paredes[0],
        p.paredes[1],
        p.paredes[2],
        p.paredes[3],
        p.paredes[4],
    );
    let fachada_esquerda = alvo_em(&p, p.comum, (1000.0, 10.0));
    let fachada_direita = alvo_em(&p, p.comum, (4000.0, 10.0));

    // Baixar só o da esquerda: a fachada de baixo tem dois donos, e o da direita ainda pede 2700.
    definir_pe_direito(&mut p.projeto, p.nivel, &fachada_esquerda, 2600.0)
        .expect("esquerda → 2600");
    confere(
        altura(&p, de_baixo),
        2700.0,
        "de baixo fica com o da direita",
    );
    confere(altura(&p, de_cima), 2700.0, "de cima fica com o da direita");
    confere(
        altura(&p, divisoria),
        2700.0,
        "divisória fica com o da direita",
    );
    confere(altura(&p, esquerda), 2600.0, "parede da esquerda acompanha");
    confere(
        face(&p.projeto, p.nivel, &fachada_esquerda)
            .expect("a fachada da esquerda")
            .pe_direito,
        2600.0,
        "pé-direito da esquerda",
    );
    confere(
        face(&p.projeto, p.nivel, &fachada_direita)
            .expect("a fachada da direita")
            .pe_direito,
        2700.0,
        "pé-direito da direita",
    );

    // Agora o da direita: a fachada de baixo e a divisória baixam, porque os dois donos estão em 2600.
    definir_pe_direito(&mut p.projeto, p.nivel, &fachada_direita, 2600.0).expect("direita → 2600");
    confere(altura(&p, de_baixo), 2600.0, "de baixo baixa com os dois");
    confere(altura(&p, de_cima), 2600.0, "de cima baixa com os dois");
    confere(altura(&p, divisoria), 2600.0, "divisória baixa com os dois");
    confere(altura(&p, direita), 2600.0, "parede da direita acompanha");
}

#[test]
fn pe_direito_mantem_a_meia_parede() {
    let mut p = cozinha_e_corredor(&SEIS[0], 0.0, &[]);
    let cima = p.paredes[2];
    p.projeto
        .transacao("meia parede", |tx| tx.alterar(cima, |w| w.altura = 1100.0))
        .expect("parede de 1100");

    let alvo = alvo_no(&p, COZ);
    let (feito, _) =
        definir_pe_direito(&mut p.projeto, p.nivel, &alvo, 2600.0).expect("cozinha → 2600");
    assert_eq!(
        feito,
        PeDireitoFeito {
            ajustadas: 0,
            mantidas: 1
        },
        "a meia parede conta em mantidas"
    );
    confere(altura(&p, cima), 1100.0, "a meia parede fica de 1100");
    confere(
        face_no(&p, COZ, 0.0).pe_direito,
        2600.0,
        "pé-direito da cozinha",
    );
}

#[test]
fn pe_direito_recusa_e_lista_o_que_passa() {
    // Porta, janela e tomada na parede de cima, que cai de 2700 para 2000: a mensagem exata.
    let mut p = cozinha_e_corredor(&SEIS[0], 0.0, &[]);
    let cima = p.paredes[2];
    porta_em(&mut p, cima, 475.0);
    janela_em(&mut p, cima, 1900.0, 1200.0, 1200.0, 1000.0);
    tomada_em(&mut p, cima, 1000.0, 2300.0);
    let antes = p.projeto.clone();
    let alvo = alvo_no(&p, COZ);
    let erro = definir_pe_direito(&mut p.projeto, p.nivel, &alvo, 2000.0)
        .expect_err("a porta e a janela passam do 2000");
    assert_eq!(
        erro,
        "Não dá para usar o pé-direito de 2000 mm. Passam dele: porta de 800 mm (até 2100 mm), janela de 1200 mm (até 2200 mm), tomada alta (a 2300 mm). Corrija antes."
    );
    assert!(p.projeto == antes, "recusa: o projeto fica idêntico");

    // Cinco itens: lista três e diz "e mais 2".
    let mut p = cozinha_e_corredor(&SEIS[0], 0.0, &[]);
    let cima = p.paredes[2];
    porta_em(&mut p, cima, 475.0);
    janela_em(&mut p, cima, 1900.0, 1200.0, 1200.0, 1000.0);
    janela_em(&mut p, cima, 3000.0, 1000.0, 1000.0, 1100.0);
    tomada_em(&mut p, cima, 1000.0, 2300.0);
    tomada_em(&mut p, cima, 2500.0, 2300.0);
    let antes = p.projeto.clone();
    let alvo = alvo_no(&p, COZ);
    let erro = definir_pe_direito(&mut p.projeto, p.nivel, &alvo, 2000.0)
        .expect_err("cinco itens passam do 2000");
    assert_eq!(
        erro,
        "Não dá para usar o pé-direito de 2000 mm. Passam dele: porta de 800 mm (até 2100 mm), janela de 1200 mm (até 2200 mm), janela de 1000 mm (até 2100 mm) e mais 2. Corrija antes."
    );
    assert!(p.projeto == antes, "recusa de cinco: projeto idêntico");

    // Porta na parede comum, que não baixa (o corredor continua de 2700): não impede.
    let mut p = cozinha_e_corredor(&SEIS[0], 0.0, &[]);
    let comum = p.comum;
    porta_em(&mut p, comum, 475.0);
    let alvo = alvo_no(&p, COZ);
    let (feito, _) = definir_pe_direito(&mut p.projeto, p.nivel, &alvo, 2000.0)
        .expect("a porta da parede comum não impede");
    assert_eq!(
        feito,
        PeDireitoFeito {
            ajustadas: 1,
            mantidas: 0
        },
        "só a parede de cima baixa"
    );
    confere(altura(&p, comum), 2700.0, "a comum não baixa");
}

#[test]
fn pe_direito_com_forro() {
    let mut p = cozinha_e_corredor(&SEIS[0], 0.0, &[]);
    let coz = comodo_no(&p, COZ);
    p.projeto
        .transacao("forro", |tx| {
            Ok(tx.inserir(Forro {
                comodo: coz,
                acabamento: "Gesso liso".into(),
                material: None,
                altura: 2500.0,
                espessura: 30.0,
                contorno: None,
                fase: Fase::Existente,
                etiquetas: vec![],
            }))
        })
        .expect("forro de teste");
    let alvo = alvo_no(&p, COZ);
    let antes = p.projeto.clone();

    let erro = definir_pe_direito(&mut p.projeto, p.nivel, &alvo, 2529.0)
        .expect_err("2529 não cabe o forro");
    assert_eq!(
        erro,
        "O forro deste cômodo vai até 2530 mm do piso. Baixe o forro no programa do Windows antes de usar o pé-direito de 2529 mm."
    );
    assert!(p.projeto == antes, "recusa: projeto idêntico");

    definir_pe_direito(&mut p.projeto, p.nivel, &alvo, 2530.0).expect("2530 cabe o forro");
    confere(
        face_no(&p, COZ, 0.0).pe_direito,
        2530.0,
        "pé-direito de 2530",
    );
}

#[test]
fn pe_direito_confirma_o_do_nivel_e_tira_a_marca() {
    let mut p = cozinha_e_corredor(&SEIS[0], 0.0, &[]);
    let coz = comodo_no(&p, COZ);
    let (cima, esquerda, baixo) = (p.paredes[2], p.paredes[0], p.paredes[3]);
    let (marca_pe, marca_altura, obra) = p
        .projeto
        .transacao("marcas", |tx| {
            let mut nova = |nome: &str| {
                tx.inserir(Etiqueta {
                    nome: nome.into(),
                    cor: [0, 0, 0],
                    visivel: true,
                })
            };
            Ok((
                nova(ETIQUETA_A_DEFINIR_PE_DIREITO),
                nova(ETIQUETA_A_DEFINIR_ALTURA),
                nova("Obra"),
            ))
        })
        .expect("marcas")
        .0;
    p.projeto
        .transacao("marcas nas paredes e no cômodo", |tx| {
            tx.alterar(coz, |c| c.etiquetas = vec![marca_pe, obra])?;
            tx.alterar(cima, |w| w.etiquetas = vec![marca_altura, obra])?;
            tx.alterar(esquerda, |w| w.etiquetas = vec![marca_altura])?;
            tx.alterar(baixo, |w| w.etiquetas = vec![marca_altura])?;
            Ok(())
        })
        .expect("marcas nas paredes");
    assert_eq!(
        p.projeto.obter(coz).expect("cômodo").pe_direito,
        None,
        "começa no pé-direito do nível"
    );

    let alvo = alvo_no(&p, COZ);
    definir_pe_direito(&mut p.projeto, p.nivel, &alvo, 2700.0).expect("confirmar 2700");
    let c = p.projeto.obter(coz).expect("cômodo");
    assert_eq!(c.pe_direito, Some(2700.0), "grava o valor digitado");
    assert_eq!(
        c.etiquetas,
        vec![obra],
        "sai a marca do pé-direito; a da obra fica"
    );
    assert_eq!(
        p.projeto.obter(cima).expect("parede").etiquetas,
        vec![obra],
        "sai a marca da altura; a da obra fica"
    );
    assert!(
        p.projeto
            .obter(esquerda)
            .expect("parede")
            .etiquetas
            .is_empty(),
        "parede que fica no valor perde a marca da altura"
    );
    assert_eq!(
        p.projeto.obter(baixo).expect("parede").etiquetas,
        vec![marca_altura],
        "parede de outro cômodo não muda"
    );

    let erro = definir_pe_direito(&mut p.projeto, p.nivel, &alvo, 2700.0)
        .expect_err("repetir não muda nada");
    assert_eq!(erro, "Essa medida já é essa.");
}

#[test]
fn pe_direito_sem_comodo_recusa() {
    // Parede solta: um trecho só, sem espaço fechado de nenhum lado.
    let solta = [(
        pt(0.0, 0.0),
        pt(3000.0, 0.0),
        LadoReferencia::Esquerdo,
        150.0,
    )];
    let mut s = planta(&solta, 0, 2700.0, 0.0);
    let alvo = alvo_em(&s, s.comum, (1500.0, 0.0));
    assert!(matches!(alvo, AlvoDaFace::Solta { .. }), "é a parede solta");
    let erro = definir_pe_direito(&mut s.projeto, s.nivel, &alvo, 2600.0)
        .expect_err("parede solta recusa");
    assert_eq!(
        erro,
        "Esta parede está solta: não há cômodo para gravar o pé-direito."
    );

    // Projeto sem nível (o do Windows, com paredes sem nível): cada face é espaço sem cômodo, ou
    // parede solta. Nenhuma muda o projeto.
    let pasta = concat!(env!("CARGO_MANIFEST_DIR"), "/../web/testes/dados");
    let caminho = std::path::Path::new(pasta).join("obra-com-moveis.axarq");
    let mut windows =
        arquivo::Documento::abrir_somente_leitura(&caminho, arquivo::Configuracao::padrao())
            .unwrap_or_else(|e| panic!("abrir obra-com-moveis.axarq: {e}"))
            .projeto;
    let antes_windows = windows.clone();
    let nivel: Id<Nivel> = Id::novo();
    let mut alvos = Vec::new();
    for (id, w) in antes_windows.paredes().iter() {
        let (dx, dy) = (w.fim.x - w.inicio.x, w.fim.y - w.inicio.y);
        let len = dx.hypot(dy);
        if len < 1.0 {
            continue;
        }
        let meio = pt((w.inicio.x + w.fim.x) / 2.0, (w.inicio.y + w.fim.y) / 2.0);
        let n = (-dy / len, dx / len);
        for lado in [-100.0, 0.0, 100.0] {
            let toque = pt(meio.x + n.0 * lado, meio.y + n.1 * lado);
            if let Some(alvo) = face_no_toque(&antes_windows, nivel, id, toque) {
                alvos.push(alvo);
            }
        }
    }
    assert!(!alvos.is_empty(), "a obra de exemplo tem faces");
    for alvo in &alvos {
        let erro = definir_pe_direito(&mut windows, nivel, alvo, 2600.0)
            .expect_err("sem cômodo, a mudança é recusada");
        let esperado = match alvo {
            AlvoDaFace::Solta { .. } => {
                "Esta parede está solta: não há cômodo para gravar o pé-direito."
            }
            AlvoDaFace::Aresta { .. } => {
                "O contorno deste espaço não bate com nenhum cômodo do projeto: não dá para gravar o pé-direito dele."
            }
        };
        assert_eq!(erro, esperado);
    }
    assert!(windows == antes_windows, "projeto sem nível: nada muda");

    // Cozinha, valor fora da faixa: NaN, 999 e 10001.
    let mut p = cozinha_e_corredor(&SEIS[0], 0.0, &[]);
    let antes = p.projeto.clone();
    let alvo = alvo_no(&p, COZ);
    for valor in [f64::NAN, 999.0, 10_001.0] {
        let erro = definir_pe_direito(&mut p.projeto, p.nivel, &alvo, valor)
            .expect_err("valor fora da faixa recusa");
        assert_eq!(
            erro, "O pé-direito precisa estar entre 1000 e 10000 mm.",
            "valor {valor}"
        );
        assert!(p.projeto == antes, "valor {valor}: projeto idêntico");
    }
}

#[test]
fn um_passo_de_desfazer_e_projeto_identico() {
    // Pé-direito: uma operação, um registro; desfazer volta ao antes; refazer vai ao depois.
    let mut p = cozinha_e_corredor(&SEIS[0], 0.0, &[]);
    let mut historico = Historico::novo(100);
    let antes = p.projeto.clone();
    let alvo = alvo_no(&p, COZ);
    let (_, registro) =
        definir_pe_direito(&mut p.projeto, p.nivel, &alvo, 2600.0).expect("pé-direito");
    historico.registrar(registro);
    let depois = p.projeto.clone();
    historico
        .desfazer(&mut p.projeto)
        .expect("desfazer o pé-direito");
    assert!(p.projeto == antes, "pé-direito: desfazer devolve o projeto");
    historico
        .refazer(&mut p.projeto)
        .expect("refazer o pé-direito");
    assert!(p.projeto == depois, "pé-direito: refazer devolve o depois");

    // Abertura: cada operação é um passo. Distância, depois largura e altura, cada uma com o seu
    // histórico, para desfazer e refazer.
    for mudanca in [
        so_distancia(100.0),
        MudancaDaAbertura {
            largura: Some(900.0),
            altura: Some(2000.0),
            ..Default::default()
        },
    ] {
        let mut p = cozinha_e_corredor(&SEIS[0], 0.0, &[]);
        let comum = p.comum;
        porta_em(&mut p, comum, 475.0);
        let id = abertura_id(&p);
        let alvo = alvo_no(&p, COZ);
        let mut historico = Historico::novo(100);
        let antes = p.projeto.clone();
        let registro = definir_abertura(&mut p.projeto, p.nivel, &alvo, id, &mudanca)
            .expect("mudar a abertura");
        historico.registrar(registro);
        let depois = p.projeto.clone();
        historico
            .desfazer(&mut p.projeto)
            .expect("desfazer a abertura");
        assert!(
            p.projeto == antes,
            "abertura {mudanca:?}: desfazer devolve o projeto"
        );
        historico
            .refazer(&mut p.projeto)
            .expect("refazer a abertura");
        assert!(
            p.projeto == depois,
            "abertura {mudanca:?}: refazer devolve o depois"
        );
    }
}

// ---------------------------------------------------------------------------------------------
// P1b-2: distância, largura, altura e peitoril da abertura.

/// Id da primeira abertura do projeto.
fn abertura_id(p: &Planta) -> Id<Abertura> {
    p.projeto
        .aberturas()
        .iter()
        .next()
        .expect("há uma abertura")
        .0
}

/// A abertura `id`, como está gravada.
fn abertura(p: &Planta, id: Id<Abertura>) -> Abertura {
    p.projeto
        .aberturas()
        .obter(id)
        .cloned()
        .expect("a abertura existe")
}

/// Distância da abertura `id` lida pela face `alvo`.
fn distancia_lida(p: &Planta, alvo: &AlvoDaFace, id: Id<Abertura>) -> f64 {
    face(&p.projeto, p.nivel, alvo)
        .expect("a face existe")
        .aberturas
        .iter()
        .find(|a| a.id == id)
        .expect("a abertura está na face")
        .distancia
}

/// Mudança só da distância.
fn so_distancia(distancia: f64) -> MudancaDaAbertura {
    MudancaDaAbertura {
        distancia: Some(distancia),
        ..Default::default()
    }
}

/// Mudança só da largura.
fn so_largura(largura: f64) -> MudancaDaAbertura {
    MudancaDaAbertura {
        largura: Some(largura),
        ..Default::default()
    }
}

/// Mudança só da altura.
fn so_altura(altura: f64) -> MudancaDaAbertura {
    MudancaDaAbertura {
        altura: Some(altura),
        ..Default::default()
    }
}

/// Define a abertura e confere que a mudança coube.
fn mexer(p: &mut Planta, alvo: &AlvoDaFace, id: Id<Abertura>, mudanca: MudancaDaAbertura) {
    definir_abertura(&mut p.projeto, p.nivel, alvo, id, &mudanca).expect("a mudança cabe");
}

/// A mensagem da recusa da mudança (o projeto tem de ficar como estava).
fn recusa(
    p: &mut Planta,
    alvo: &AlvoDaFace,
    id: Id<Abertura>,
    mudanca: MudancaDaAbertura,
) -> String {
    definir_abertura(&mut p.projeto, p.nivel, alvo, id, &mudanca).expect_err("a mudança é recusada")
}

/// Posição de porta na parede comum da cozinha, do lado da tabela (a borda mais perto do início).
fn posicao_da_porta(caso: &Caso) -> f64 {
    match caso.sentido {
        Sentido::OesteLeste => 475.0,
        Sentido::LesteOeste => 2875.0,
    }
}

/// Porta de 800 × 2100 com `sentido` na parede.
fn porta_com_sentido(
    p: &mut Planta,
    parede: Id<Parede>,
    posicao: f64,
    sentido: SentidoAbertura,
) -> Id<Abertura> {
    p.projeto
        .transacao("porta com sentido", |tx| {
            Ok(tx.inserir(Abertura {
                parede,
                tipo: TipoAbertura::Porta,
                posicao,
                largura: 800.0,
                altura: 2100.0,
                peitoril: 0.0,
                sentido: Some(sentido),
                detalhe: None,
                fase: Fase::Existente,
                etiquetas: vec![],
            }))
        })
        .expect("porta de teste")
        .0
}

/// A sala do exemplo da divisória em T: a parede de baixo inteira, de (0,0) a (6000,0), e a
/// divisória em x = 2500. A parede comum é a de baixo (índice 0).
fn sala_em_t() -> Planta {
    let c = LadoReferencia::Centro;
    let paredes = [
        (pt(0.0, 0.0), pt(6000.0, 0.0), c, 150.0),
        (pt(2500.0, 0.0), pt(2500.0, 3000.0), c, 150.0),
        (pt(0.0, 3000.0), pt(0.0, 0.0), c, 150.0),
        (pt(6000.0, 0.0), pt(6000.0, 3000.0), c, 150.0),
        (pt(6000.0, 3000.0), pt(0.0, 3000.0), c, 150.0),
    ];
    planta(&paredes, 0, 2700.0, 0.0)
}

/// Duas paredes em linha no lado de baixo do cômodo: `P0` de (0,0) a (2500,0) e `P1` de (6000,0)
/// a (2500,0). A parede comum é `P1` (índice 4). Os outros lados são Centro.
fn paredes_em_linha(lado_p0: LadoReferencia, lado_p1: LadoReferencia) -> Planta {
    let c = LadoReferencia::Centro;
    let paredes = [
        (pt(0.0, 0.0), pt(0.0, 3000.0), c, 150.0),
        (pt(0.0, 3000.0), pt(6000.0, 3000.0), c, 150.0),
        (pt(6000.0, 3000.0), pt(6000.0, 0.0), c, 150.0),
        (pt(0.0, 0.0), pt(2500.0, 0.0), lado_p0, 150.0),
        (pt(6000.0, 0.0), pt(2500.0, 0.0), lado_p1, 150.0),
    ];
    planta(&paredes, 4, 2700.0, 0.0)
}

/// O que a porta faz, visto de dentro do cômodo, cuja parede tem a normal `n_sala` apontando para
/// dentro dele: `(dobradiça à esquerda de quem está na sala, folha abre para dentro)`. A dobradiça
/// `Esquerda` fica à esquerda de quem olha do lado de referência da parede (é o que `cad2d` desenha
/// em `vistas/planta.rs`). Quando a porta muda de parede, o ponto do mundo muda, mas isto não pode.
fn porta_vista_da_sala(projeto: &Projeto, id: Id<Abertura>, n_sala: (f64, f64)) -> (bool, bool) {
    let ab = projeto.aberturas().obter(id).expect("a abertura existe");
    let w = projeto.paredes().obter(ab.parede).expect("a parede existe");
    let q = Quadro::da_parede(w.inicio, w.fim);
    let n = if w.lado_referencia == LadoReferencia::Direito {
        (-q.n.0, -q.n.1)
    } else {
        q.n
    };
    let sentido = ab.sentido.expect("a porta tem sentido");
    let proj = |p: PontoPlanta, v: (f64, f64)| p.x * v.0 + p.y * v.1;
    // Esquerda de quem olha de `n` é (n.y, −n.x).
    let esquerda_da_referencia = (n.1, -n.0);
    let a = q.ponto(ab.posicao, 0.0);
    let b = q.ponto(ab.posicao + ab.largura, 0.0);
    let a_mais_a_esquerda = proj(a, esquerda_da_referencia) >= proj(b, esquerda_da_referencia);
    let a_e_dobradica = (sentido.dobradica == LadoPorta::Esquerda) == a_mais_a_esquerda;
    let (dobradica, outra_ponta) = if a_e_dobradica { (a, b) } else { (b, a) };
    let esquerda_da_sala = (n_sala.1, -n_sala.0);
    let dobradica_a_esquerda =
        proj(dobradica, esquerda_da_sala) > proj(outra_ponta, esquerda_da_sala);
    let abre = if sentido.abre_para_referencia {
        n
    } else {
        (-n.0, -n.1)
    };
    let folha_para_dentro = proj(PontoPlanta::novo(abre.0, abre.1), n_sala) > 0.0;
    (dobradica_a_esquerda, folha_para_dentro)
}

#[test]
fn distancia_nos_seis_casos() {
    // Cozinha, linha 1: a distância 100 dá posicao 3175 (4075 − 100 − 800).
    let mut p = cozinha_e_corredor(&SEIS[0], 0.0, &[]);
    let comum = p.comum;
    porta_em(&mut p, comum, 475.0);
    let id = abertura_id(&p);
    let alvo = alvo_no(&p, COZ);
    mexer(&mut p, &alvo, id, so_distancia(100.0));
    confere(
        abertura(&p, id).posicao,
        3175.0,
        "cozinha, distância 100: posicao",
    );

    // Digitar 1000 de cada lado, nos seis casos, a 0, 90 e 213 graus. A face lê 1000. A porta fica
    // no lugar do mundo: da cozinha, de x = 2200 a 3000 (4000 − 1000 − 800 = 2200); do corredor, de
    // 1000 a 1800 (x do corredor é o x do mundo). Girada, cada ponta é a do caso sem giro passada
    // por `girar`: a conta não usa `ParedeDaFace`.
    for graus in [0.0, 90.0, 213.0] {
        for caso in SEIS {
            for (toque, esquerda_do_mundo, lado) in
                [(COZ, 2200.0, "cozinha"), (CORR, 1000.0, "corredor")]
            {
                let mut p = cozinha_e_corredor(&caso, graus, &[]);
                let comum = p.comum;
                porta_em(&mut p, comum, posicao_da_porta(&caso));
                let id = abertura_id(&p);
                let alvo = face_no(&p, toque, graus).alvo;
                mexer(&mut p, &alvo, id, so_distancia(1000.0));
                confere(
                    distancia_lida(&p, &alvo, id),
                    1000.0,
                    &format!("{lado}, {caso:?}, {graus} graus: a face lê 1000"),
                );
                let esquerda = (esquerda_do_mundo, caso.eixo);
                let direita = (esquerda_do_mundo + 800.0, caso.eixo);
                confere_pontas(
                    &p,
                    id,
                    [girar_par(esquerda, graus), girar_par(direita, graus)],
                    &format!("{lado}, {caso:?}, {graus} graus: pontas no mundo"),
                );
            }
        }
    }
}

#[test]
fn largura_mantem_a_borda_esquerda_de_quem_olha() {
    // Cozinha, linha 1: porta com distância 2800 (posicao 475). Largura 900 sozinha dá posicao 375
    // (4075 − 2800 − 900). A distância não muda.
    let mut p = cozinha_e_corredor(&SEIS[0], 0.0, &[]);
    let comum = p.comum;
    porta_em(&mut p, comum, 475.0);
    let id = abertura_id(&p);
    let alvo = alvo_no(&p, COZ);
    mexer(&mut p, &alvo, id, so_largura(900.0));
    let ab = abertura(&p, id);
    confere(ab.posicao, 375.0, "cozinha: posicao com largura 900");
    confere(ab.largura, 900.0, "cozinha: largura");
    confere(
        distancia_lida(&p, &alvo, id),
        2800.0,
        "cozinha: a distância fica 2800",
    );

    // Corredor, a mesma parede e a mesma largura: a parede cresce para a direita de quem olha, e a
    // distância 400 (−75 + 475) fica. A posicao é 475 (400 − (−75)).
    let mut p = cozinha_e_corredor(&SEIS[0], 0.0, &[]);
    let comum = p.comum;
    porta_em(&mut p, comum, 475.0);
    let id = abertura_id(&p);
    let alvo = alvo_no(&p, CORR);
    mexer(&mut p, &alvo, id, so_largura(900.0));
    confere(
        abertura(&p, id).posicao,
        475.0,
        "corredor: posicao com largura 900",
    );
    confere(
        distancia_lida(&p, &alvo, id),
        400.0,
        "corredor: a distância fica 400",
    );
}

#[test]
fn distancia_que_nao_cabe_recusa_sem_deslocar() {
    // Sala em T, lado esquerdo: espaço de 75 a 2425 mm na parede comum. Porta de 800: a distância
    // vai de 0 a 1550. Uma janela de 400 em 1000 mm (posicao) sobra para a sobreposição.
    let mut s = sala_em_t();
    let comum = s.comum;
    let esquerda = alvo_em(&s, comum, (1000.0, 50.0));
    porta_em(&mut s, comum, 1525.0);
    let porta = abertura_id(&s);
    inserir_abertura(
        &mut s,
        comum,
        TipoAbertura::Janela,
        1000.0,
        400.0,
        1200.0,
        900.0,
    );
    confere(
        distancia_lida(&s, &esquerda, porta),
        100.0,
        "porta de 1525: distância 100",
    );
    let antes = s.projeto.clone();

    // Recusas, sem deslocar: a porta fica onde estava. Largura 2500 é maior que a face inteira
    // (2350): recusada antes de procurar a parede, com ou sem distância digitada junto.
    assert_eq!(
        recusa(&mut s, &esquerda, porta, so_largura(2500.0)),
        "Uma porta de 2500 mm não cabe nesta parede, que tem 2350 mm."
    );
    assert!(s.projeto == antes, "largura 2500: projeto idêntico");
    assert_eq!(
        recusa(
            &mut s,
            &esquerda,
            porta,
            MudancaDaAbertura {
                distancia: Some(1550.0),
                largura: Some(2500.0),
                ..Default::default()
            }
        ),
        "Uma porta de 2500 mm não cabe nesta parede, que tem 2350 mm."
    );
    assert!(
        s.projeto == antes,
        "distância 1550 e largura 2500: projeto idêntico"
    );
    assert_eq!(
        recusa(&mut s, &esquerda, porta, so_distancia(f64::NAN)),
        "A distância precisa estar entre 0 e 1550 mm."
    );
    assert_eq!(
        recusa(&mut s, &esquerda, porta, so_distancia(-100.0)),
        "Com essa distância a porta não cabe: neste trecho da parede, ela pode ficar de 0 a 1550 mm do canto esquerdo."
    );
    assert_eq!(
        recusa(&mut s, &esquerda, porta, so_distancia(1000.0)),
        "Essa posição fica sobre outra abertura da parede."
    );
    assert_eq!(
        recusa(&mut s, &esquerda, porta, so_distancia(1551.0)),
        "Com essa distância a porta não cabe: neste trecho da parede, ela pode ficar de 0 a 1550 mm do canto esquerdo."
    );
    assert!(s.projeto == antes, "recusas: projeto idêntico");

    // Cabe no limite: 1550 dá posicao 75, e a porta fica no espaço.
    mexer(&mut s, &esquerda, porta, so_distancia(1550.0));
    confere(abertura(&s, porta).posicao, 75.0, "distância 1550: posicao");
    confere(
        distancia_lida(&s, &esquerda, porta),
        1550.0,
        "distância 1550 lida",
    );
}

/// Abertura nova na parede, com a borda 575 do canto esquerdo (a borda mais perto do início de P1).
fn abertura_nova(
    p: &mut Planta,
    parede: Id<Parede>,
    tipo: TipoAbertura,
    largura: f64,
    sentido: Option<SentidoAbertura>,
    detalhe: Option<modelo::DetalheDaEsquadria>,
) -> Id<Abertura> {
    p.projeto
        .transacao("abertura de teste", |tx| {
            Ok(tx.inserir(Abertura {
                parede,
                tipo,
                posicao: 575.0,
                largura,
                altura: 1000.0,
                peitoril: 900.0,
                sentido,
                detalhe,
                fase: Fase::Existente,
                etiquetas: vec![],
            }))
        })
        .expect("abertura de teste")
        .0
}

#[test]
fn porta_dupla_sem_sentido_continua_sem() {
    // Paredes em linha (Centro, Centro: a referência muda de uma para a outra), P1 → P0. A distância 3800
    // leva para P0 (as duas formam uma face). A porta de duas folhas, sem sentido, continua sem.
    let dupla = modelo::DetalheDaEsquadria {
        folha: modelo::TipoDeFolha::Giro,
        folhas: 2,
        material: None,
        acabamento: String::new(),
        codigo: None,
    };
    let mut p = paredes_em_linha(LadoReferencia::Centro, LadoReferencia::Centro);
    let (p0, p1) = (p.paredes[3], p.comum);
    let porta = abertura_nova(&mut p, p1, TipoAbertura::Porta, 1600.0, None, Some(dupla));
    let alvo = alvo_em(&p, p1, (5000.0, 50.0));
    definir_abertura(&mut p.projeto, p.nivel, &alvo, porta, &so_distancia(3800.0))
        .expect("a porta vai para P0");
    assert_eq!(abertura(&p, porta).parede, p0, "a porta está em P0");
    assert_eq!(
        abertura(&p, porta).sentido,
        None,
        "porta de duas folhas sem sentido continua sem"
    );

    // Janela com sentido gravado: inverte ao trocar de parede.
    let sentido = SentidoAbertura {
        dobradica: LadoPorta::Esquerda,
        abre_para_referencia: true,
    };
    let mut p = paredes_em_linha(LadoReferencia::Centro, LadoReferencia::Centro);
    let (p0, p1) = (p.paredes[3], p.comum);
    let janela = abertura_nova(
        &mut p,
        p1,
        TipoAbertura::Janela,
        1200.0,
        Some(sentido),
        None,
    );
    let alvo = alvo_em(&p, p1, (5000.0, 50.0));
    definir_abertura(
        &mut p.projeto,
        p.nivel,
        &alvo,
        janela,
        &so_distancia(3800.0),
    )
    .expect("a janela vai para P0");
    assert_eq!(abertura(&p, janela).parede, p0, "a janela está em P0");
    assert_eq!(
        abertura(&p, janela).sentido,
        Some(SentidoAbertura {
            dobradica: LadoPorta::Direita,
            abre_para_referencia: false,
        }),
        "a janela com sentido inverte"
    );

    // Porta de giro de uma folha, sem detalhe nem sentido: ganha o padrão desenhado, invertido.
    let mut p = paredes_em_linha(LadoReferencia::Centro, LadoReferencia::Centro);
    let (p0, p1) = (p.paredes[3], p.comum);
    let giro = abertura_nova(&mut p, p1, TipoAbertura::Porta, 800.0, None, None);
    let alvo = alvo_em(&p, p1, (5000.0, 50.0));
    definir_abertura(&mut p.projeto, p.nivel, &alvo, giro, &so_distancia(3800.0))
        .expect("a porta de giro vai para P0");
    assert_eq!(abertura(&p, giro).parede, p0, "a porta de giro está em P0");
    assert_eq!(
        abertura(&p, giro).sentido,
        Some(SentidoAbertura {
            dobradica: LadoPorta::Direita,
            abre_para_referencia: false,
        }),
        "porta de giro sem sentido ganha o padrão invertido"
    );
}

#[test]
fn abertura_passa_para_a_parede_em_linha() {
    // Os lados (Esquerdo, Direito), (Centro, Centro) e (Direito, Esquerdo) põem as duas paredes no
    // mesmo plano: formam uma face só. Com os outros pares, o plano muda (degrau) e a face de P1 é
    // só ela (3425 mm): nesses, a porta não passa de uma parede para a outra.
    let pares = [
        (LadoReferencia::Esquerdo, LadoReferencia::Direito),
        (LadoReferencia::Centro, LadoReferencia::Centro),
        (LadoReferencia::Direito, LadoReferencia::Esquerdo),
    ];
    let sentidos = [
        SentidoAbertura {
            dobradica: LadoPorta::Esquerda,
            abre_para_referencia: true,
        },
        SentidoAbertura {
            dobradica: LadoPorta::Direita,
            abre_para_referencia: false,
        },
    ];
    for (lado_p0, lado_p1) in pares {
        for sentido in sentidos {
            let onde = format!("P0 {lado_p0:?}, P1 {lado_p1:?}, {sentido:?}");
            let mut p = paredes_em_linha(lado_p0, lado_p1);
            let (p0, p1) = (p.paredes[3], p.comum);
            // Porta em P1 com a borda 500 mm do canto esquerdo (posicao 575).
            let id = porta_com_sentido(&mut p, p1, 575.0, sentido);
            let alvo = alvo_em(&p, p1, (5000.0, 50.0));
            assert_eq!(
                face(&p.projeto, p.nivel, &alvo)
                    .expect("a face existe")
                    .paredes
                    .len(),
                2,
                "{onde}: as duas paredes formam uma face"
            );
            confere(
                distancia_lida(&p, &alvo, id),
                500.0,
                &format!("{onde}: distância 500"),
            );
            let na_sala = porta_vista_da_sala(&p.projeto, id, (0.0, 1.0));

            // Três metros passam da emenda: recusa, com o intervalo de 0 a 2625.
            let antes = p.projeto.clone();
            assert_eq!(
                recusa(&mut p, &alvo, id, so_distancia(3000.0)),
                "Com essa distância a porta não cabe: neste trecho da parede, ela pode ficar de 0 a 2625 mm do canto esquerdo.",
                "{onde}: recusa na emenda"
            );
            assert!(p.projeto == antes, "{onde}: recusa com projeto idêntico");

            // 4000 leva a porta para P0: posicao 1125 (5925 − 4000 − 800).
            mexer(&mut p, &alvo, id, so_distancia(4000.0));
            let em_p0 = abertura(&p, id);
            assert_eq!(em_p0.parede, p0, "{onde}: foi para P0");
            confere(em_p0.posicao, 1125.0, &format!("{onde}: posicao em P0"));
            // Dobradiça e lado da folha, vistos da sala, continuam os mesmos.
            assert_eq!(
                porta_vista_da_sala(&p.projeto, id, (0.0, 1.0)),
                na_sala,
                "{onde}: a folha continua no mesmo lado da sala (em P0)"
            );
            // O sentido inverte se a referência das duas paredes é diferente.
            let inverte =
                (lado_p0 != LadoReferencia::Direito) != (lado_p1 == LadoReferencia::Direito);
            let esperado = if inverte {
                SentidoAbertura {
                    dobradica: match sentido.dobradica {
                        LadoPorta::Esquerda => LadoPorta::Direita,
                        LadoPorta::Direita => LadoPorta::Esquerda,
                    },
                    abre_para_referencia: !sentido.abre_para_referencia,
                }
            } else {
                sentido
            };
            assert_eq!(em_p0.sentido, Some(esperado), "{onde}: sentido em P0");

            // De volta para P1, com 1000: o sentido volta ao original, e o mundo não muda.
            mexer(&mut p, &alvo, id, so_distancia(1000.0));
            let de_volta = abertura(&p, id);
            assert_eq!(de_volta.parede, p1, "{onde}: voltou para P1");
            confere(de_volta.posicao, 1075.0, &format!("{onde}: posicao em P1"));
            assert_eq!(de_volta.sentido, Some(sentido), "{onde}: sentido de volta");
            assert_eq!(
                porta_vista_da_sala(&p.projeto, id, (0.0, 1.0)),
                na_sala,
                "{onde}: a folha continua no mesmo lado da sala (de volta)"
            );
        }
    }
}

#[test]
fn confirmar_tira_so_a_marca_do_campo() {
    let mut p = cozinha_e_corredor(&SEIS[0], 0.0, &[]);
    let comum = p.comum;
    // Janela com as marcas de altura e de peitoril, e uma etiqueta da obra que não é marca.
    let id = p
        .projeto
        .transacao("janela com marcas", |tx| {
            let marca_altura = tx.inserir(Etiqueta {
                nome: ETIQUETA_A_DEFINIR_ALTURA.into(),
                cor: [0, 0, 0],
                visivel: true,
            });
            let marca_peitoril = tx.inserir(Etiqueta {
                nome: ETIQUETA_A_DEFINIR_PEITORIL.into(),
                cor: [0, 0, 0],
                visivel: true,
            });
            let obra = tx.inserir(Etiqueta {
                nome: "Obra".into(),
                cor: [0, 0, 0],
                visivel: true,
            });
            Ok(tx.inserir(Abertura {
                parede: comum,
                tipo: TipoAbertura::Janela,
                posicao: 1000.0,
                largura: 1200.0,
                altura: 1200.0,
                peitoril: 900.0,
                sentido: None,
                detalhe: None,
                fase: Fase::Existente,
                etiquetas: vec![marca_altura, marca_peitoril, obra],
            }))
        })
        .expect("janela com marcas")
        .0;
    let alvo = alvo_no(&p, COZ);
    let nomes = |p: &Planta| -> Vec<String> {
        abertura(p, id)
            .etiquetas
            .iter()
            .map(|e| {
                p.projeto
                    .etiquetas()
                    .obter(*e)
                    .expect("a etiqueta existe")
                    .nome
                    .clone()
            })
            .collect()
    };
    assert_eq!(
        nomes(&p),
        vec![
            ETIQUETA_A_DEFINIR_ALTURA,
            ETIQUETA_A_DEFINIR_PEITORIL,
            "Obra"
        ]
    );

    // Confirmar a altura com o mesmo valor: sai só a marca da altura.
    mexer(&mut p, &alvo, id, so_altura(1200.0));
    assert_eq!(nomes(&p), vec![ETIQUETA_A_DEFINIR_PEITORIL, "Obra"]);
    confere(abertura(&p, id).altura, 1200.0, "altura confirmada");
    confere(abertura(&p, id).posicao, 1000.0, "a posição não muda");

    // Confirmar o peitoril: sai a marca dele; a de obra fica.
    mexer(
        &mut p,
        &alvo,
        id,
        MudancaDaAbertura {
            peitoril: Some(900.0),
            ..Default::default()
        },
    );
    assert_eq!(nomes(&p), vec!["Obra"]);

    // Sem marca e com os mesmos valores, nada muda.
    assert_eq!(
        recusa(&mut p, &alvo, id, so_altura(1200.0)),
        "Essa medida já é essa."
    );
}

#[test]
fn altura_acima_do_topo_recusa() {
    // Parede de 2700. Janela com peitoril 900 e altura 1200.
    let mut p = cozinha_e_corredor(&SEIS[0], 0.0, &[]);
    let comum = p.comum;
    janela_em(&mut p, comum, 1000.0, 1200.0, 1200.0, 900.0);
    let id = abertura_id(&p);
    let alvo = alvo_no(&p, COZ);
    let antes = p.projeto.clone();
    assert_eq!(
        recusa(&mut p, &alvo, id, so_altura(1900.0)),
        "A abertura (peitoril 900 + altura 1900 = 2800 mm) passa do topo da parede (2700 mm)."
    );
    assert_eq!(
        recusa(
            &mut p,
            &alvo,
            id,
            MudancaDaAbertura {
                peitoril: Some(1000.0),
                altura: Some(1800.0),
                ..Default::default()
            }
        ),
        "A abertura (peitoril 1000 + altura 1800 = 2800 mm) passa do topo da parede (2700 mm)."
    );
    assert!(p.projeto == antes, "recusas: projeto idêntico");
    // No topo exato (900 + 1800 = 2700), passa.
    mexer(&mut p, &alvo, id, so_altura(1800.0));
    confere(abertura(&p, id).altura, 1800.0, "altura no topo exato");
}

#[test]
fn obra_que_ja_passa_do_limite_pode_ser_corrigida() {
    // (a) Vão de 2750 numa parede de 2700 (a parede comum da cozinha). Mudar a distância passa.
    let mut p = cozinha_e_corredor(&SEIS[0], 0.0, &[]);
    let comum = p.comum;
    inserir_abertura(&mut p, comum, TipoAbertura::Vao, 475.0, 800.0, 2750.0, 0.0);
    let id = abertura_id(&p);
    let alvo = alvo_no(&p, COZ);
    definir_abertura(&mut p.projeto, p.nivel, &alvo, id, &so_distancia(2700.0))
        .expect("mudar a distância de uma abertura que já passa do topo");
    confere(distancia_lida(&p, &alvo, id), 2700.0, "distância nova");

    // Baixar a altura para 2720 passa (a abertura continua passando, mas não piorou).
    definir_abertura(&mut p.projeto, p.nivel, &alvo, id, &so_altura(2720.0))
        .expect("baixar a altura passa");
    confere(abertura(&p, id).altura, 2720.0, "altura baixada");

    // Subir para 2760 é recusado com a frase do topo, e o projeto fica como estava.
    let antes = p.projeto.clone();
    let erro = definir_abertura(&mut p.projeto, p.nivel, &alvo, id, &so_altura(2760.0))
        .expect_err("subir a altura passa do topo");
    assert_eq!(
        erro,
        "A abertura (peitoril 0 + altura 2760 = 2760 mm) passa do topo da parede (2700 mm)."
    );
    assert!(p.projeto == antes, "recusa do topo: projeto idêntico");

    // (b) Vão de 2500 numa face de 2350 (sala em T, lado esquerdo), com a marca de altura.
    let mut s = sala_em_t();
    let comum = s.comum;
    let (id, marca) = s
        .projeto
        .transacao("vão maior que a face", |tx| {
            let marca = tx.inserir(Etiqueta {
                nome: ETIQUETA_A_DEFINIR_ALTURA.into(),
                cor: [0, 0, 0],
                visivel: true,
            });
            let id = tx.inserir(Abertura {
                parede: comum,
                tipo: TipoAbertura::Vao,
                posicao: 100.0,
                largura: 2500.0,
                altura: 2000.0,
                peitoril: 0.0,
                sentido: None,
                detalhe: None,
                fase: Fase::Existente,
                etiquetas: vec![marca],
            });
            Ok((id, marca))
        })
        .expect("vão de teste")
        .0;
    let alvo = alvo_em(&s, comum, (1200.0, 40.0));

    // Confirmar a altura (a mesma) passa e tira a marca, mesmo com a abertura mais larga que a face.
    definir_abertura(&mut s.projeto, s.nivel, &alvo, id, &so_altura(2000.0))
        .expect("confirmar a altura passa");
    assert!(
        !abertura(&s, id).etiquetas.contains(&marca),
        "confirmar tira a marca da altura"
    );

    // Mudar a largura para outro valor ainda grande é recusado.
    let antes = s.projeto.clone();
    let erro = definir_abertura(&mut s.projeto, s.nivel, &alvo, id, &so_largura(2450.0))
        .expect_err("largura maior que a face é recusada");
    assert_eq!(
        erro,
        "Um vão de 2450 mm não cabe nesta parede, que tem 2350 mm."
    );
    assert!(s.projeto == antes, "recusa da largura: projeto idêntico");
}

#[test]
fn parede_mais_baixa_recusa_porta_e_ponto() {
    // Paredes em linha (Centro, Centro): P0 a 1100 e P1 a 2700. Porta de 2100 e ponto de 1500 mm
    // de altura, em P1, levados para P0: os dois são recusados, e o projeto fica como estava.
    let mut p = paredes_em_linha(LadoReferencia::Centro, LadoReferencia::Centro);
    let (p0, p1) = (p.paredes[3], p.comum);
    p.projeto
        .transacao("P0 mais baixa", |tx| {
            tx.alterar(p0, |w| w.altura = 1100.0)?;
            Ok(())
        })
        .expect("P0 a 1100");
    let alvo = alvo_em(&p, p1, (5000.0, 50.0));

    inserir_abertura(&mut p, p1, TipoAbertura::Porta, 575.0, 2100.0, 2100.0, 0.0);
    let porta = abertura_id(&p);
    let antes = p.projeto.clone();
    let erro = definir_abertura(&mut p.projeto, p.nivel, &alvo, porta, &so_distancia(3550.0))
        .expect_err("a porta não passa para a parede de 1100");
    assert_eq!(
        erro,
        "A abertura (peitoril 0 + altura 2100 = 2100 mm) passa do topo da parede (1100 mm)."
    );
    assert!(p.projeto == antes, "porta recusada: projeto idêntico");

    let ponto = inserir_ponto(
        &mut p.projeto,
        p.nivel,
        &alvo,
        TipoDePonto::TomadaBaixa,
        1500.0,
        Some(1500.0),
    )
    .expect("o ponto cabe em P1")
    .0;
    let antes = p.projeto.clone();
    let erro = mover_ponto(&mut p.projeto, p.nivel, &alvo, ponto, 3800.0)
        .expect_err("o ponto não passa para a parede de 1100");
    assert_eq!(erro, "A altura precisa estar entre 0 e 1100 mm.");
    assert!(p.projeto == antes, "ponto recusado: projeto idêntico");
}

#[test]
fn redigitar_a_distancia_do_ponto_e_a_mesma_medida() {
    // Ponto com posição fracionária, numa parede a 30 graus: a distância que a face mostra, digitada
    // de volta, é a mesma medida e é recusada.
    let mut p = cozinha_e_corredor(&SEIS[0], 30.0, &[]);
    let alvo = face_no(&p, COZ, 30.0).alvo;
    // 300,37 mm: a posição guardada fica fracionária. Com 300 mm ela sairia inteira, e a prova
    // não distinguiria comparar a posição de comparar a medida.
    let (id, _) = inserir_ponto(
        &mut p.projeto,
        p.nivel,
        &alvo,
        TipoDePonto::TomadaBaixa,
        300.37,
        None,
    )
    .expect("o ponto cabe na parede");
    let (_, posicao, _) = apoio_de_parede(&ponto(&p.projeto, id));
    assert!(
        (posicao - posicao.round()).abs() > 1e-3,
        "a posição guardada é fracionária (lida {posicao})"
    );
    let mostrada =
        distancia_do_ponto(&p.projeto, p.nivel, &alvo, id).expect("a face mostra o ponto");
    assert!(
        (mostrada - 300.37).abs() <= 1e-6,
        "a face lê 300,37 (lido {mostrada})"
    );
    // O Windows grava a posição com menos casas: 3774,63 é a mesma medida, mas não é o mesmo f64
    // que a face recalcula (3774,630000000001). Só a comparação com tolerância recusa a redigitação.
    p.projeto
        .transacao("posição gravada com menos casas", |tx| {
            tx.alterar(id, |q| {
                if let ApoioDoPonto::Parede { posicao, .. } = &mut q.apoio {
                    *posicao = 3774.63;
                }
            })
        })
        .expect("gravar a posição");
    let antes = p.projeto.clone();
    let erro = mover_ponto(&mut p.projeto, p.nivel, &alvo, id, mostrada)
        .expect_err("redigitar a mesma distância é recusado");
    assert_eq!(erro, "Essa medida já é essa.");
    assert!(p.projeto == antes, "recusa: projeto idêntico");
}

#[test]
fn largura_mostrada_numa_face_girada_e_aceita() {
    // A tela mostra a largura arredondada a 1e-6: digitada de volta, num lado girado 30 graus, é
    // aceita para o ponto. Passar dela é recusado, e a mensagem diz a largura, sem a folga.
    let mut p = cozinha_e_corredor(&SEIS[0], 30.0, &[]);
    let alvo = face_no(&p, COZ, 30.0).alvo;
    let largura = face(&p.projeto, p.nivel, &alvo).expect("a face").largura;
    let mostrada = (largura * 1e6).round() / 1e6;
    inserir_ponto(
        &mut p.projeto,
        p.nivel,
        &alvo,
        TipoDePonto::TomadaBaixa,
        mostrada,
        None,
    )
    .expect("a largura mostrada cabe");
    let erro = inserir_ponto(
        &mut p.projeto,
        p.nivel,
        &alvo,
        TipoDePonto::TomadaBaixa,
        largura + 1.0,
        None,
    )
    .expect_err("passar da largura é recusado");
    assert_eq!(erro, "A distância precisa estar entre 0 e 4000 mm.");
}

/// Uma abertura da obra e a face que a contém: o toque fica no meio dela, 50 mm de cada lado.
fn abertura_com_face(projeto: &Projeto, nivel: Id<Nivel>) -> Option<(Id<Abertura>, AlvoDaFace)> {
    for (id, ab) in projeto.aberturas().iter() {
        let w = projeto.paredes().obter(ab.parede)?;
        let (dx, dy) = (w.fim.x - w.inicio.x, w.fim.y - w.inicio.y);
        let c = dx.hypot(dy);
        if c < 1.0 {
            continue;
        }
        let (ux, uy) = (dx / c, dy / c);
        let s = ab.posicao + ab.largura / 2.0;
        let (mx, my) = (w.inicio.x + ux * s, w.inicio.y + uy * s);
        for lado in [50.0, -50.0] {
            let toque = pt(mx - uy * lado, my + ux * lado);
            if let Some(alvo) = face_no_toque(projeto, nivel, ab.parede, toque) {
                let contem = face(projeto, nivel, &alvo)
                    .is_ok_and(|f| f.aberturas.iter().any(|a| a.id == id));
                if contem {
                    return Some((id, alvo));
                }
            }
        }
    }
    None
}

#[test]
fn obra_do_windows_so_muda_a_abertura_pedida() {
    let pasta = concat!(env!("CARGO_MANIFEST_DIR"), "/../web/testes/dados");
    let caminho = std::path::Path::new(pasta).join("obra-com-moveis.axarq");
    let antes =
        arquivo::Documento::abrir_somente_leitura(&caminho, arquivo::Configuracao::padrao())
            .unwrap_or_else(|e| panic!("abrir obra-com-moveis.axarq: {e}"))
            .projeto;
    // Projeto sem nível: as paredes sem nível valem para o nível dado (como em `pe_direito_sem_comodo`).
    let nivel: Id<Nivel> = Id::novo();
    let (id, alvo) = abertura_com_face(&antes, nivel).expect("a obra tem uma abertura numa face");
    let altura_antiga = antes
        .aberturas()
        .obter(id)
        .expect("a abertura existe")
        .altura;

    let mut depois = antes.clone();
    definir_abertura(
        &mut depois,
        nivel,
        &alvo,
        id,
        &so_altura(altura_antiga - 100.0),
    )
    .expect("mudar a altura da abertura");

    assert!(depois.paredes() == antes.paredes(), "paredes iguais");
    assert!(depois.moveis() == antes.moveis(), "móveis iguais");
    assert!(depois.chapas() == antes.chapas(), "chapas iguais");
    for (outra, ab) in antes.aberturas().iter() {
        if outra != id {
            assert!(
                depois.aberturas().obter(outra) == Some(ab),
                "outra abertura igual"
            );
        }
    }
    let nova = depois.aberturas().obter(id).expect("a abertura existe");
    let velha = antes.aberturas().obter(id).expect("a abertura existe");
    confere(nova.altura, altura_antiga - 100.0, "a altura pedida");
    assert!(
        nova.parede == velha.parede
            && nova.posicao == velha.posicao
            && nova.largura == velha.largura
            && nova.peitoril == velha.peitoril,
        "posição, largura, peitoril e parede da abertura ficam"
    );

    // Mudar a distância da mesma abertura em 10 mm, para o lado em que cabe: só ela muda, e a
    // distância lida de volta é a digitada.
    let d0 = face(&antes, nivel, &alvo)
        .expect("a face existe")
        .aberturas
        .iter()
        .find(|a| a.id == id)
        .expect("a abertura está na face")
        .distancia;
    let (movida, pedida) = [10.0, -10.0]
        .into_iter()
        .find_map(|delta| {
            let mut teste = antes.clone();
            definir_abertura(&mut teste, nivel, &alvo, id, &so_distancia(d0 + delta))
                .ok()
                .map(|_| (teste, d0 + delta))
        })
        .expect("a distância cabe 10 mm para um lado ou para o outro");
    assert!(
        movida.paredes() == antes.paredes(),
        "distância: paredes iguais"
    );
    assert!(
        movida.moveis() == antes.moveis(),
        "distância: móveis iguais"
    );
    assert!(
        movida.chapas() == antes.chapas(),
        "distância: chapas iguais"
    );
    for (outra, ab) in antes.aberturas().iter() {
        if outra != id {
            assert!(
                movida.aberturas().obter(outra) == Some(ab),
                "distância: outra abertura igual"
            );
        }
    }
    let lida = face(&movida, nivel, &alvo)
        .expect("a face existe")
        .aberturas
        .iter()
        .find(|a| a.id == id)
        .expect("a abertura está na face")
        .distancia;
    confere(lida, pedida, "a distância lida é a digitada");
}

// ---------------------------------------------------------------------------------------------
// P1c: pontos de instalação na parede.

/// Os tipos que ficam na parede (luz de teto e ralo são recusados).
const TIPOS_DE_PAREDE: [TipoDePonto; 17] = [
    TipoDePonto::TomadaBaixa,
    TipoDePonto::TomadaMedia,
    TipoDePonto::TomadaAlta,
    TipoDePonto::TomadaDeUsoEspecifico,
    TipoDePonto::Interruptor,
    TipoDePonto::InterruptorParalelo,
    TipoDePonto::LuzDeParede,
    TipoDePonto::Arandela,
    TipoDePonto::AguaFria,
    TipoDePonto::AguaQuente,
    TipoDePonto::Esgoto,
    TipoDePonto::Gas,
    TipoDePonto::ArCondicionado,
    TipoDePonto::Dados,
    TipoDePonto::Tv,
    TipoDePonto::RegistroDeAgua,
    TipoDePonto::RegistroDeGas,
];

/// O ponto `id` do projeto, copiado.
fn ponto(projeto: &Projeto, id: Id<Ponto>) -> Ponto {
    projeto.pontos().obter(id).cloned().expect("o ponto existe")
}

/// Parede, `s` e `lado_referencia` de um ponto de parede.
fn apoio_de_parede(ponto: &Ponto) -> (Id<Parede>, f64, bool) {
    match ponto.apoio {
        ApoioDoPonto::Parede {
            parede,
            posicao,
            lado_referencia,
        } => (parede, posicao, lado_referencia),
        _ => panic!("o ponto devia estar numa parede"),
    }
}

/// Distância do ponto `id` como a face da tela a lê (`None` se a face não o mostra).
fn distancia_do_ponto(
    projeto: &Projeto,
    nivel: Id<Nivel>,
    alvo: &AlvoDaFace,
    id: Id<Ponto>,
) -> Option<f64> {
    face(projeto, nivel, alvo)
        .expect("a face existe")
        .pontos
        .iter()
        .find(|x| x.id == id)
        .map(|x| x.distancia)
}

/// Altura do ponto `id` como a face a lê (`None` se a face não o mostra).
fn altura_na_face(
    projeto: &Projeto,
    nivel: Id<Nivel>,
    alvo: &AlvoDaFace,
    id: Id<Ponto>,
) -> Option<Option<f64>> {
    face(projeto, nivel, alvo)
        .expect("a face existe")
        .pontos
        .iter()
        .find(|x| x.id == id)
        .map(|x| x.altura)
}

/// Uma operação gravou `registro`, que é o único passo do histórico: desfazer devolve `antes`,
/// e refazer devolve `depois`.
fn um_passo(projeto: &mut Projeto, registro: Registro, antes: &Projeto, depois: &Projeto) {
    let mut historico = Historico::novo(10);
    historico.registrar(registro);
    historico.desfazer(projeto).expect("desfazer");
    assert!(
        projeto == antes,
        "desfazer: o projeto volta a ser o de antes"
    );
    assert!(!historico.pode_desfazer(), "a operação é um passo só");
    historico.refazer(projeto).expect("refazer");
    assert!(
        projeto == depois,
        "refazer: o projeto volta a ser o de depois"
    );
}

#[test]
fn ponto_nos_seis_casos() {
    // Um ponto a 300 mm do canto esquerdo de cada lado: o `s` e o `lado_referencia` da tabela. Em
    // 0, 90 e 213 graus, o lugar no mundo é o do caso sem giro, passado por `girar`.
    for graus in [0.0, 90.0, 213.0] {
        for caso in SEIS {
            for (toque, outro, esperado, lado) in [
                (COZ, CORR, caso.coz, "cozinha"),
                (CORR, COZ, caso.corr, "corredor"),
            ] {
                let mut sem_giro = cozinha_e_corredor(&caso, 0.0, &[]);
                let alvo_sem = alvo_no(&sem_giro, toque);
                let id_sem = ponto_a_300(&mut sem_giro, &alvo_sem);
                let (par_sem, s_sem, _) = apoio_de_parede(&ponto(&sem_giro.projeto, id_sem));
                let esperado_no_mundo = girar_par(no_mundo(&sem_giro, par_sem, s_sem), graus);

                let mut p = cozinha_e_corredor(&caso, graus, &[]);
                let alvo = face_no(&p, toque, graus).alvo;
                let id = ponto_a_300(&mut p, &alvo);
                let (parede, s, referencia) = apoio_de_parede(&ponto(&p.projeto, id));
                let onde = format!("{lado}, {caso:?}, {graus} graus");
                assert_eq!(parede, p.comum, "{onde}: parede");
                confere(s, esperado.ponto_s, &format!("{onde}: s do ponto"));
                assert_eq!(referencia, esperado.referencia, "{onde}: lado_referencia");
                let (x, y) = no_mundo(&p, parede, s);
                confere_ponto(
                    (x, y),
                    esperado_no_mundo,
                    &format!("{onde}: lugar no mundo"),
                );
                confere(
                    distancia_do_ponto(&p.projeto, p.nivel, &alvo, id)
                        .expect("a face mostra o ponto"),
                    300.0,
                    &format!("{onde}: a face lê 300"),
                );
                let alvo_outro = face_no(&p, outro, graus).alvo;
                assert_eq!(
                    distancia_do_ponto(&p.projeto, p.nivel, &alvo_outro, id),
                    None,
                    "{onde}: o outro lado não mostra o ponto"
                );
            }
        }
    }
}

#[test]
fn ponto_bate_com_a_planta_do_cad2d() {
    // O símbolo do ponto na planta fica do lado do cômodo que o ponto serve: acima da linha do
    // eixo da parede comum na cozinha, abaixo dela no corredor.
    for caso in SEIS {
        for (toque, do_lado_de_cima) in [(COZ, true), (CORR, false)] {
            let mut p = cozinha_e_corredor(&caso, 0.0, &[]);
            let alvo = alvo_no(&p, toque);
            let (id, _) = inserir_ponto(
                &mut p.projeto,
                p.nivel,
                &alvo,
                TipoDePonto::TomadaBaixa,
                300.0,
                None,
            )
            .expect("o ponto cabe na parede");
            let vista = cad2d::vistas::gerar_planta(
                &p.projeto,
                cad2d::vistas::Escopo::Nivel(Some(p.nivel)),
                &ParametrosVista::default(),
            );
            // Só o símbolo (camada PONTOS). O rótulo de texto do ponto fica em outra camada e não
            // entra aqui: a posição dele está no relatório da P1c.
            let alturas: Vec<f64> = vista
                .documento
                .modelo
                .iter()
                .filter(|e| vista.origens.get(&e.id) == Some(&id.uuid()))
                .filter(|e| e.comuns.camada == camadas::PONTOS)
                .filter_map(cad2d::documento::envolver_entidade)
                .map(|c| (c.min.y + c.max.y) / 2.0)
                .collect();
            assert!(!alturas.is_empty(), "{caso:?}: o símbolo aparece na planta");
            for y in alturas {
                if do_lado_de_cima {
                    assert!(y > caso.eixo, "{caso:?}: símbolo da cozinha em y = {y}");
                } else {
                    assert!(y < caso.eixo, "{caso:?}: símbolo do corredor em y = {y}");
                }
            }
        }
    }
}

#[test]
fn ponto_sem_altura_nunca_ganha_uma() {
    // Nenhum tipo de parede ganha uma altura pelo tipo: "tomada baixa" continua sem altura.
    let mut p = cozinha_e_corredor(&SEIS[0], 0.0, &[]);
    let alvo = alvo_no(&p, COZ);
    for tipo in TIPOS_DE_PAREDE {
        let (id, _) =
            inserir_ponto(&mut p.projeto, p.nivel, &alvo, tipo, 300.0, None).expect("o ponto cabe");
        assert_eq!(ponto(&p.projeto, id).altura, None, "{tipo:?}: no projeto");
        assert_eq!(
            altura_na_face(&p.projeto, p.nivel, &alvo, id),
            Some(None),
            "{tipo:?}: na face"
        );
    }
}

#[test]
fn mover_ponto_entre_paredes_em_linha() {
    // Face de baixo com duas paredes em linha: P1 (x de 0 a 3425 da face) e P0 (de 3425 a 5850).
    // Movendo o ponto da P1 para a P0, a parede e o `lado_referencia` mudam; o ponto continua no
    // mesmo lado do cômodo.
    let mut p = paredes_em_linha(LadoReferencia::Centro, LadoReferencia::Centro);
    let (p0, p1) = (p.paredes[3], p.paredes[4]);
    let baixo = alvo_no(&p, (5000.0, 50.0));
    let (id, _) = inserir_ponto(
        &mut p.projeto,
        p.nivel,
        &baixo,
        TipoDePonto::Interruptor,
        1000.0,
        Some(1100.0),
    )
    .expect("o ponto cabe na P1");
    let fa = face(&p.projeto, p.nivel, &baixo).expect("a face");
    let (parede_1, _, referencia_1) = apoio_de_parede(&ponto(&p.projeto, id));
    assert_eq!(parede_1, p1, "começa na P1");
    assert_eq!(referencia_1, parede_da(&fa, p1).referencia, "lado da P1");
    confere(
        distancia_do_ponto(&p.projeto, p.nivel, &baixo, id).expect("a face mostra o ponto"),
        1000.0,
        "P1: a face lê 1000",
    );

    let antes = p.projeto.clone();
    let registro = mover_ponto(&mut p.projeto, p.nivel, &baixo, id, 4000.0).expect("cabe na P0");
    let depois = p.projeto.clone();
    let (parede_0, _, referencia_0) = apoio_de_parede(&ponto(&p.projeto, id));
    assert_eq!(parede_0, p0, "depois de 4000 mm, o ponto está na P0");
    assert_eq!(referencia_0, parede_da(&fa, p0).referencia, "lado da P0");
    assert_ne!(
        referencia_0, referencia_1,
        "a P0 é do outro lado da referência"
    );
    confere(
        distancia_do_ponto(&p.projeto, p.nivel, &baixo, id).expect("a face mostra o ponto"),
        4000.0,
        "P0: a face lê 4000",
    );
    assert_eq!(
        ponto(&p.projeto, id).altura,
        Some(1100.0),
        "a altura do ponto não muda ao mudar de parede"
    );
    um_passo(&mut p.projeto, registro, &antes, &depois);
}

#[test]
fn alterar_pelo_direito_leva_o_ponto_para_a_parede_da_linha() {
    // Duas paredes em linha: o ponto da P1 vai para a P0 medido do canto direito. A 4000 do esquerdo está na P0
    // (a 1850 do direito de uma face de 5850); a altura não muda.
    let mut p = paredes_em_linha(LadoReferencia::Centro, LadoReferencia::Centro);
    let (p0, p1) = (p.paredes[3], p.paredes[4]);
    let baixo = alvo_no(&p, (5000.0, 50.0));
    let (id, _) = inserir_ponto(
        &mut p.projeto,
        p.nivel,
        &baixo,
        TipoDePonto::Interruptor,
        1000.0,
        Some(1100.0),
    )
    .expect("o ponto cabe na P1");
    let fa = face(&p.projeto, p.nivel, &baixo).expect("a face");
    let (parede_1, _, _) = apoio_de_parede(&ponto(&p.projeto, id));
    assert_eq!(parede_1, p1, "começa na P1");

    let antes = p.projeto.clone();
    let mudanca = mudanca_do_ponto(
        Some(fa.largura - 4000.0),
        Canto::Direito,
        AlturaDoPonto::Manter,
    );
    let registro =
        alterar_ponto(&mut p.projeto, p.nivel, &baixo, id, &mudanca).expect("cabe na P0");
    let depois = p.projeto.clone();
    let (parede_0, _, _) = apoio_de_parede(&ponto(&p.projeto, id));
    assert_eq!(
        parede_0, p0,
        "a 4000 do esquerdo, medida do direito, cai na P0"
    );
    confere(
        distancia_do_ponto(&p.projeto, p.nivel, &baixo, id).expect("a face mostra o ponto"),
        4000.0,
        "a face lê 4000 do canto esquerdo",
    );
    assert_eq!(
        ponto(&p.projeto, id).altura,
        Some(1100.0),
        "a altura não muda ao trocar de parede"
    );
    um_passo(&mut p.projeto, registro, &antes, &depois);
}

#[test]
fn altura_do_ponto_e_marca() {
    let mut p = cozinha_e_corredor(&SEIS[0], 0.0, &[]);
    let alvo = alvo_no(&p, COZ);
    let marca = p
        .projeto
        .transacao("marca", |tx| {
            Ok(tx.inserir(Etiqueta {
                nome: ETIQUETA_A_DEFINIR_ALTURA.into(),
                cor: [0, 0, 0],
                visivel: true,
            }))
        })
        .expect("marca")
        .0;
    let (id, _) = inserir_ponto(
        &mut p.projeto,
        p.nivel,
        &alvo,
        TipoDePonto::TomadaBaixa,
        300.0,
        None,
    )
    .expect("o ponto cabe");
    p.projeto
        .transacao("marca no ponto", |tx| {
            tx.alterar(id, |q| q.etiquetas = vec![marca])
        })
        .expect("marca no ponto");

    definir_altura_do_ponto(&mut p.projeto, id, Some(300.0)).expect("define a altura");
    let q = ponto(&p.projeto, id);
    assert_eq!(q.altura, Some(300.0), "a altura gravada é a digitada");
    assert!(q.etiquetas.is_empty(), "definir a altura tira a marca");

    definir_altura_do_ponto(&mut p.projeto, id, None).expect("volta a ser a definir");
    assert_eq!(ponto(&p.projeto, id).altura, None, "None fica None");
    assert_eq!(
        definir_altura_do_ponto(&mut p.projeto, id, None),
        Err("Essa medida já é essa.".to_owned()),
        "repetir é recusado"
    );
}

#[test]
fn recusas_do_ponto() {
    let mut p = cozinha_e_corredor(&SEIS[0], 0.0, &[]);
    let alvo = alvo_no(&p, COZ);
    let corredor = alvo_no(&p, CORR);
    let antes = p.projeto.clone();

    // Tipo que não fica na parede.
    assert_eq!(
        inserir_ponto(
            &mut p.projeto,
            p.nivel,
            &alvo,
            TipoDePonto::Ralo,
            300.0,
            None
        )
        .map(|_| ()),
        Err("Ralo não fica na parede.".to_owned())
    );
    assert_eq!(
        inserir_ponto(
            &mut p.projeto,
            p.nivel,
            &alvo,
            TipoDePonto::LuzDeTeto,
            300.0,
            None
        )
        .map(|_| ()),
        Err("Ponto de luz no teto não fica na parede.".to_owned())
    );
    assert!(p.projeto == antes, "tipo recusado: projeto idêntico");

    // Distância fora da face (4000 mm) e não finita.
    for distancia in [-1.0, 4001.0, f64::NAN] {
        assert_eq!(
            inserir_ponto(
                &mut p.projeto,
                p.nivel,
                &alvo,
                TipoDePonto::TomadaBaixa,
                distancia,
                None
            )
            .map(|_| ()),
            Err("A distância precisa estar entre 0 e 4000 mm.".to_owned())
        );
    }
    assert!(p.projeto == antes, "distância recusada: projeto idêntico");

    // Altura acima da parede (2700 mm).
    assert_eq!(
        inserir_ponto(
            &mut p.projeto,
            p.nivel,
            &alvo,
            TipoDePonto::TomadaBaixa,
            300.0,
            Some(2701.0)
        )
        .map(|_| ()),
        Err("A altura precisa estar entre 0 e 2700 mm.".to_owned())
    );
    assert!(p.projeto == antes, "altura recusada: projeto idêntico");

    // Um ponto de parede para as recusas de mover e de altura.
    let (id, _) = inserir_ponto(
        &mut p.projeto,
        p.nivel,
        &alvo,
        TipoDePonto::TomadaBaixa,
        300.0,
        None,
    )
    .expect("o ponto cabe");
    // Um ponto de piso, para a recusa de altura de quem não está numa parede.
    let comodo = comodo_no(&p, COZ);
    let piso = p
        .projeto
        .transacao("ponto de piso", |tx| {
            Ok(tx.inserir(Ponto {
                tipo: TipoDePonto::Tv,
                apoio: ApoioDoPonto::Piso {
                    comodo,
                    ponto: PontoPlanta::novo(2000.0, 1500.0),
                },
                altura: None,
                cano: Vec::new(),
                potencia_w: None,
                comandos: Vec::new(),
                circuito: None,
                observacao: String::new(),
                fase: Fase::Existente,
                etiquetas: vec![],
            }))
        })
        .expect("ponto de piso")
        .0;
    let antes = p.projeto.clone();

    assert_eq!(
        mover_ponto(&mut p.projeto, p.nivel, &corredor, id, 300.0),
        Err("Esse ponto não está nesta parede.".to_owned()),
        "mover pela face de outro lado"
    );
    assert_eq!(
        mover_ponto(&mut p.projeto, p.nivel, &alvo, id, 5000.0),
        Err("A distância precisa estar entre 0 e 4000 mm.".to_owned()),
        "mover para fora da face"
    );
    assert_eq!(
        definir_altura_do_ponto(&mut p.projeto, id, Some(2701.0)),
        Err("A altura precisa estar entre 0 e 2700 mm.".to_owned()),
        "altura acima da parede"
    );
    assert_eq!(
        definir_altura_do_ponto(&mut p.projeto, piso, Some(1000.0)),
        Err("Esse ponto não está numa parede.".to_owned()),
        "altura de ponto de piso"
    );
    assert_eq!(
        definir_altura_do_ponto(&mut p.projeto, Id::novo(), Some(1000.0)),
        Err("O ponto não existe mais.".to_owned()),
        "altura de Id que não existe"
    );
    assert_eq!(
        mover_ponto(&mut p.projeto, p.nivel, &alvo, Id::novo(), 300.0),
        Err("O ponto não existe mais.".to_owned()),
        "mover Id que não existe"
    );
    assert_eq!(
        apagar_ponto(&mut p.projeto, Id::novo()),
        Err("O ponto não existe mais.".to_owned()),
        "apagar Id que não existe"
    );
    assert!(p.projeto == antes, "recusas: projeto idêntico");
}

/// Mudança de um ponto: a distância (`None` se não muda), do `canto`, e a altura pedida.
fn mudanca_do_ponto(distancia: Option<f64>, canto: Canto, altura: AlturaDoPonto) -> MudancaDoPonto {
    MudancaDoPonto {
        distancia,
        canto,
        altura,
    }
}

#[test]
fn ponto_pelo_canto_direito_conta_da_borda() {
    // Face de 4000 mm: a 700 do direito é a 3300 do esquerdo; a 0 do direito, a 4000; a 4000 do
    // direito, a 0. A face lê sempre a distância do canto esquerdo.
    for (de_direita, lida) in [(700.0, 3300.0), (0.0, 4000.0), (4000.0, 0.0)] {
        let mut p = cozinha_e_corredor(&SEIS[0], 0.0, &[]);
        let alvo = alvo_no(&p, COZ);
        let (id, _) = inserir_ponto_com(
            &mut p.projeto,
            p.nivel,
            &alvo,
            TipoDePonto::TomadaBaixa,
            de_direita,
            Canto::Direito,
            None,
        )
        .expect("o ponto cabe na face");
        confere(
            distancia_do_ponto(&p.projeto, p.nivel, &alvo, id).expect("a face mostra o ponto"),
            lida,
            &format!("{de_direita} mm do direito"),
        );
    }
}

#[test]
fn ponto_pelo_direito_nao_aparece_do_outro_lado() {
    // Sala com divisória: o ponto medido do direito da cozinha não aparece na face do corredor.
    let mut p = cozinha_e_corredor(&SEIS[0], 0.0, &[]);
    let coz = alvo_no(&p, COZ);
    let corr = alvo_no(&p, CORR);
    let (id, _) = inserir_ponto_com(
        &mut p.projeto,
        p.nivel,
        &coz,
        TipoDePonto::TomadaBaixa,
        700.0,
        Canto::Direito,
        None,
    )
    .expect("o ponto cabe na cozinha");
    confere(
        distancia_do_ponto(&p.projeto, p.nivel, &coz, id).expect("a face da cozinha mostra"),
        3300.0,
        "cozinha: 700 do direito",
    );
    assert_eq!(
        distancia_do_ponto(&p.projeto, p.nivel, &corr, id),
        None,
        "o corredor não mostra o ponto"
    );
}

#[test]
fn ponto_pelo_direito_em_paredes_em_linha() {
    // Duas paredes em linha na face de baixo, com as pontas na ordem do ajudante e com as pontas
    // trocadas. A 700 do direito, o ponto cai na parede cujo trecho contém o x; na emenda exata,
    // cai em uma delas e a distância lida é a pedida.
    let c = LadoReferencia::Centro;
    let invertida = planta(
        &[
            (pt(0.0, 0.0), pt(0.0, 3000.0), c, 150.0),
            (pt(0.0, 3000.0), pt(6000.0, 3000.0), c, 150.0),
            (pt(6000.0, 3000.0), pt(6000.0, 0.0), c, 150.0),
            (pt(2500.0, 0.0), pt(0.0, 0.0), c, 150.0),
            (pt(6000.0, 0.0), pt(2500.0, 0.0), c, 150.0),
        ],
        4,
        2700.0,
        0.0,
    );
    for mut p in [paredes_em_linha(c, c), invertida] {
        let baixo = alvo_no(&p, (5000.0, 50.0));
        let fa = face(&p.projeto, p.nivel, &baixo).expect("a face");
        assert_eq!(fa.paredes.len(), 2, "as duas paredes estão na mesma face");
        let (esq, dir) = (fa.paredes[0], fa.paredes[1]);
        let emenda = esq.x1;
        confere(dir.x0, emenda, "as duas paredes se encontram na emenda");

        let x = fa.largura - 700.0;
        let dona = fa
            .paredes
            .iter()
            .find(|w| x >= w.x0 && x <= w.x1)
            .expect("uma parede cobre o x")
            .parede;
        let (id, _) = inserir_ponto_com(
            &mut p.projeto,
            p.nivel,
            &baixo,
            TipoDePonto::Interruptor,
            700.0,
            Canto::Direito,
            None,
        )
        .expect("o ponto cabe");
        let (parede, _, _) = apoio_de_parede(&ponto(&p.projeto, id));
        assert_eq!(parede, dona, "cai na parede do trecho que contém o x");
        confere(
            distancia_do_ponto(&p.projeto, p.nivel, &baixo, id).expect("a face mostra o ponto"),
            x,
            "lida do esquerdo: largura menos 700",
        );

        let (id, _) = inserir_ponto_com(
            &mut p.projeto,
            p.nivel,
            &baixo,
            TipoDePonto::Interruptor,
            fa.largura - emenda,
            Canto::Direito,
            None,
        )
        .expect("o ponto cabe na emenda");
        let (parede, _, _) = apoio_de_parede(&ponto(&p.projeto, id));
        assert!(
            parede == esq.parede || parede == dir.parede,
            "na emenda, cai em uma das duas paredes"
        );
        confere(
            distancia_do_ponto(&p.projeto, p.nivel, &baixo, id).expect("a face mostra o ponto"),
            emenda,
            "na emenda, a distância lida é a pedida",
        );
    }
}

#[test]
fn ponto_pelo_direito_fora_da_face_recusa() {
    let mut p = cozinha_e_corredor(&SEIS[0], 0.0, &[]);
    let alvo = alvo_no(&p, COZ);
    let id = ponto_a_300(&mut p, &alvo);
    let antes = p.projeto.clone();
    let faixa = "A distância precisa estar entre 0 e 4000 mm.";

    for distancia in [4001.0, -1.0] {
        assert_eq!(
            inserir_ponto_com(
                &mut p.projeto,
                p.nivel,
                &alvo,
                TipoDePonto::TomadaBaixa,
                distancia,
                Canto::Direito,
                None,
            )
            .map(|_| ()),
            Err(faixa.to_owned()),
            "inserir, {distancia} do direito"
        );
        assert_eq!(
            alterar_ponto(
                &mut p.projeto,
                p.nivel,
                &alvo,
                id,
                &mudanca_do_ponto(Some(distancia), Canto::Direito, AlturaDoPonto::Manter),
            )
            .map(|_| ()),
            Err(faixa.to_owned()),
            "alterar, {distancia} do direito"
        );
    }
    assert!(p.projeto == antes, "distância recusada: projeto idêntico");
}

#[test]
fn alterar_distancia_e_altura_num_passo() {
    let mut p = cozinha_e_corredor(&SEIS[0], 0.0, &[]);
    let alvo = alvo_no(&p, COZ);
    let id = ponto_a_300(&mut p, &alvo);
    let antes = p.projeto.clone();

    let mudanca = mudanca_do_ponto(
        Some(1000.0),
        Canto::Esquerdo,
        AlturaDoPonto::Definir(1200.0),
    );
    let registro =
        alterar_ponto(&mut p.projeto, p.nivel, &alvo, id, &mudanca).expect("os dois valores valem");
    let depois = p.projeto.clone();
    confere(
        distancia_do_ponto(&p.projeto, p.nivel, &alvo, id).expect("a face mostra o ponto"),
        1000.0,
        "a face lê 1000",
    );
    assert_eq!(
        ponto(&p.projeto, id).altura,
        Some(1200.0),
        "a altura é 1200"
    );
    um_passo(&mut p.projeto, registro, &antes, &depois);
}

#[test]
fn alterar_so_uma_parte_deixa_a_outra() {
    let mut p = cozinha_e_corredor(&SEIS[0], 0.0, &[]);
    let alvo = alvo_no(&p, COZ);
    let (com_altura, _) = inserir_ponto(
        &mut p.projeto,
        p.nivel,
        &alvo,
        TipoDePonto::TomadaBaixa,
        300.0,
        Some(1100.0),
    )
    .expect("o ponto cabe");
    let sem_altura = ponto_a_300(&mut p, &alvo);

    // Só a altura: a posição gravada fica bit a bit igual.
    let (parede, posicao, lado) = apoio_de_parede(&ponto(&p.projeto, com_altura));
    alterar_ponto(
        &mut p.projeto,
        p.nivel,
        &alvo,
        com_altura,
        &mudanca_do_ponto(None, Canto::Esquerdo, AlturaDoPonto::Definir(1500.0)),
    )
    .expect("muda só a altura");
    let (parede_depois, posicao_depois, lado_depois) =
        apoio_de_parede(&ponto(&p.projeto, com_altura));
    assert_eq!(parede_depois, parede, "só a altura: a parede fica");
    assert_eq!(
        posicao_depois.to_bits(),
        posicao.to_bits(),
        "só a altura: a posição fica bit a bit igual"
    );
    assert_eq!(lado_depois, lado, "só a altura: o lado fica");
    assert_eq!(ponto(&p.projeto, com_altura).altura, Some(1500.0));

    // Só a distância: a altura fica, e um ponto sem altura continua sem.
    alterar_ponto(
        &mut p.projeto,
        p.nivel,
        &alvo,
        sem_altura,
        &mudanca_do_ponto(Some(1000.0), Canto::Esquerdo, AlturaDoPonto::Manter),
    )
    .expect("muda só a distância");
    assert_eq!(
        ponto(&p.projeto, sem_altura).altura,
        None,
        "None continua None"
    );
    alterar_ponto(
        &mut p.projeto,
        p.nivel,
        &alvo,
        com_altura,
        &mudanca_do_ponto(Some(1000.0), Canto::Esquerdo, AlturaDoPonto::Manter),
    )
    .expect("muda só a distância");
    assert_eq!(
        ponto(&p.projeto, com_altura).altura,
        Some(1500.0),
        "só a distância: a altura fica"
    );
    confere(
        distancia_do_ponto(&p.projeto, p.nivel, &alvo, com_altura).expect("a face mostra"),
        1000.0,
        "só a distância: a face lê 1000",
    );
}

#[test]
fn definir_a_altura_nos_limites() {
    let mut p = cozinha_e_corredor(&SEIS[0], 0.0, &[]);
    let alvo = alvo_no(&p, COZ);
    let id = ponto_a_300(&mut p, &alvo);
    let faixa = "A altura precisa estar entre 0 e 2700 mm.";

    for h in [0.0, 2700.0] {
        alterar_ponto(
            &mut p.projeto,
            p.nivel,
            &alvo,
            id,
            &mudanca_do_ponto(None, Canto::Esquerdo, AlturaDoPonto::Definir(h)),
        )
        .unwrap_or_else(|e| panic!("{h} mm vale: {e}"));
        assert_eq!(ponto(&p.projeto, id).altura, Some(h), "{h} mm gravado");
    }
    let antes = p.projeto.clone();
    for h in [2701.0, -1.0, f64::NAN] {
        assert_eq!(
            alterar_ponto(
                &mut p.projeto,
                p.nivel,
                &alvo,
                id,
                &mudanca_do_ponto(None, Canto::Esquerdo, AlturaDoPonto::Definir(h)),
            )
            .map(|_| ()),
            Err(faixa.to_owned()),
            "{h} mm recusa"
        );
    }
    assert!(p.projeto == antes, "altura recusada: projeto idêntico");
}

#[test]
fn a_definir_volta_a_altura_para_none() {
    let mut p = cozinha_e_corredor(&SEIS[0], 0.0, &[]);
    let alvo = alvo_no(&p, COZ);
    let (com_altura, _) = inserir_ponto(
        &mut p.projeto,
        p.nivel,
        &alvo,
        TipoDePonto::TomadaBaixa,
        300.0,
        Some(1100.0),
    )
    .expect("o ponto cabe");
    let sem_altura = ponto_a_300(&mut p, &alvo);
    let a_definir = mudanca_do_ponto(None, Canto::Esquerdo, AlturaDoPonto::ADefinir);

    assert_eq!(
        alterar_ponto(&mut p.projeto, p.nivel, &alvo, sem_altura, &a_definir).map(|_| ()),
        Err("Essa medida já é essa.".to_owned()),
        "ponto que já é None"
    );
    alterar_ponto(&mut p.projeto, p.nivel, &alvo, com_altura, &a_definir)
        .expect("a altura volta a ser a definir");
    assert_eq!(ponto(&p.projeto, com_altura).altura, None, "vira None");
    assert_eq!(
        alterar_ponto(&mut p.projeto, p.nivel, &alvo, com_altura, &a_definir).map(|_| ()),
        Err("Essa medida já é essa.".to_owned()),
        "repetir é recusado"
    );
}

#[test]
fn definir_com_a_mesma_altura_tira_a_marca() {
    let mut p = cozinha_e_corredor(&SEIS[0], 0.0, &[]);
    let alvo = alvo_no(&p, COZ);
    let marca = p
        .projeto
        .transacao("marca", |tx| {
            Ok(tx.inserir(Etiqueta {
                nome: ETIQUETA_A_DEFINIR_ALTURA.into(),
                cor: [0, 0, 0],
                visivel: true,
            }))
        })
        .expect("marca")
        .0;
    let (id, _) = inserir_ponto(
        &mut p.projeto,
        p.nivel,
        &alvo,
        TipoDePonto::TomadaBaixa,
        300.0,
        Some(1100.0),
    )
    .expect("o ponto cabe");
    p.projeto
        .transacao("marca no ponto", |tx| {
            tx.alterar(id, |q| q.etiquetas = vec![marca])
        })
        .expect("marca no ponto");

    // Manter não mexe na marca: a distância muda e a marca fica.
    alterar_ponto(
        &mut p.projeto,
        p.nivel,
        &alvo,
        id,
        &mudanca_do_ponto(Some(1000.0), Canto::Esquerdo, AlturaDoPonto::Manter),
    )
    .expect("muda a distância");
    assert!(
        ponto(&p.projeto, id).etiquetas.contains(&marca),
        "manter: a marca fica"
    );

    // Definir o mesmo valor, com a marca, é mudança válida: tira a marca.
    alterar_ponto(
        &mut p.projeto,
        p.nivel,
        &alvo,
        id,
        &mudanca_do_ponto(None, Canto::Esquerdo, AlturaDoPonto::Definir(1100.0)),
    )
    .expect("mesma altura, com marca, vale");
    assert!(
        ponto(&p.projeto, id).etiquetas.is_empty(),
        "definir tira a marca"
    );
    assert_eq!(ponto(&p.projeto, id).altura, Some(1100.0));
}

#[test]
fn medida_que_ja_e_a_gravada_recusa() {
    let mut p = cozinha_e_corredor(&SEIS[0], 0.0, &[]);
    let alvo = alvo_no(&p, COZ);
    let corredor = alvo_no(&p, CORR);
    let id = ponto_a_300(&mut p, &alvo);
    let antes = p.projeto.clone();

    assert_eq!(
        alterar_ponto(
            &mut p.projeto,
            p.nivel,
            &alvo,
            id,
            &MudancaDoPonto::default()
        )
        .map(|_| ()),
        Err("Digite uma medida.".to_owned()),
        "nada pedido"
    );
    assert_eq!(
        alterar_ponto(
            &mut p.projeto,
            p.nivel,
            &alvo,
            id,
            &mudanca_do_ponto(Some(300.0), Canto::Esquerdo, AlturaDoPonto::Manter),
        )
        .map(|_| ()),
        Err("Essa medida já é essa.".to_owned()),
        "a mesma distância do esquerdo"
    );
    assert_eq!(
        alterar_ponto(
            &mut p.projeto,
            p.nivel,
            &alvo,
            id,
            &mudanca_do_ponto(Some(3700.0), Canto::Direito, AlturaDoPonto::Manter),
        )
        .map(|_| ()),
        Err("Essa medida já é essa.".to_owned()),
        "3700 do direito dá os mesmos 300 do esquerdo"
    );
    assert_eq!(
        alterar_ponto(
            &mut p.projeto,
            p.nivel,
            &corredor,
            id,
            &mudanca_do_ponto(Some(300.0), Canto::Esquerdo, AlturaDoPonto::Manter),
        )
        .map(|_| ()),
        Err("Esse ponto não está nesta parede.".to_owned()),
        "pela face de outro lado"
    );
    assert_eq!(
        alterar_ponto(
            &mut p.projeto,
            p.nivel,
            &alvo,
            Id::novo(),
            &mudanca_do_ponto(Some(300.0), Canto::Esquerdo, AlturaDoPonto::Manter),
        )
        .map(|_| ()),
        Err("O ponto não existe mais.".to_owned()),
        "Id que não existe"
    );
    assert!(p.projeto == antes, "recusas: projeto idêntico");
}

#[test]
fn tipos_que_nao_ficam_na_parede_recusam_pelo_direito() {
    let mut p = cozinha_e_corredor(&SEIS[0], 0.0, &[]);
    let alvo = alvo_no(&p, COZ);
    let antes = p.projeto.clone();
    assert_eq!(
        inserir_ponto_com(
            &mut p.projeto,
            p.nivel,
            &alvo,
            TipoDePonto::Ralo,
            300.0,
            Canto::Direito,
            None,
        )
        .map(|_| ()),
        Err("Ralo não fica na parede.".to_owned())
    );
    assert_eq!(
        inserir_ponto_com(
            &mut p.projeto,
            p.nivel,
            &alvo,
            TipoDePonto::LuzDeTeto,
            300.0,
            Canto::Direito,
            None,
        )
        .map(|_| ()),
        Err("Ponto de luz no teto não fica na parede.".to_owned())
    );
    assert!(p.projeto == antes, "tipo recusado: projeto idêntico");
}

#[test]
fn ponto_em_nivel_com_cota() {
    // Nível a 2800 mm: a altura do ponto é do piso do nível e é gravada como foi digitada, e a
    // posição na parede é a mesma do nível 0.
    let mut com_cota = cozinha_e_corredor_com(&SEIS[0], 0.0, &[], 2700.0, 2800.0);
    let mut sem_cota = cozinha_e_corredor_com(&SEIS[0], 0.0, &[], 2700.0, 0.0);
    let mut resultados = Vec::new();
    for p in [&mut com_cota, &mut sem_cota] {
        let alvo = alvo_no(p, COZ);
        let (id, _) = inserir_ponto(
            &mut p.projeto,
            p.nivel,
            &alvo,
            TipoDePonto::TomadaMedia,
            300.0,
            Some(1100.0),
        )
        .expect("o ponto cabe");
        let (_, s, _) = apoio_de_parede(&ponto(&p.projeto, id));
        assert_eq!(
            ponto(&p.projeto, id).altura,
            Some(1100.0),
            "1100 gravado como 1100"
        );
        assert_eq!(
            altura_na_face(&p.projeto, p.nivel, &alvo, id),
            Some(Some(1100.0))
        );
        resultados.push(s);
    }
    confere(resultados[0], resultados[1], "s igual com e sem cota");
    confere(resultados[0], 3775.0, "s da tabela, cozinha, linha 1");
}

#[test]
fn ponto_no_projeto_sem_nivel() {
    // O projeto do Windows: as paredes não têm nível. Coloca um ponto numa parede e confere que
    // ele aparece na face e que apagar devolve o projeto idêntico ao de antes.
    let pasta = concat!(env!("CARGO_MANIFEST_DIR"), "/../web/testes/dados");
    let caminho = std::path::Path::new(pasta).join("obra-com-moveis.axarq");
    let mut projeto =
        arquivo::Documento::abrir_somente_leitura(&caminho, arquivo::Configuracao::padrao())
            .unwrap_or_else(|e| panic!("abrir obra-com-moveis.axarq: {e}"))
            .projeto;
    let nivel: Id<Nivel> = Id::novo();
    let antes = projeto.clone();

    let (alvo, meio) = projeto
        .paredes()
        .iter()
        .find_map(|(parede, w)| {
            let (dx, dy) = (w.fim.x - w.inicio.x, w.fim.y - w.inicio.y);
            let c = dx.hypot(dy);
            if c < 1.0 {
                return None;
            }
            let (ux, uy) = (dx / c, dy / c);
            let (mx, my) = (w.inicio.x + ux * c / 2.0, w.inicio.y + uy * c / 2.0);
            let toque = PontoPlanta::novo(mx - uy * 50.0, my + ux * 50.0);
            let alvo = face_no_toque(&projeto, nivel, parede, toque)?;
            let fa = face(&projeto, nivel, &alvo).ok()?;
            Some((alvo, fa.largura / 2.0))
        })
        .expect("a obra tem uma parede com face");

    let (id, registro) = inserir_ponto(
        &mut projeto,
        nivel,
        &alvo,
        TipoDePonto::TomadaBaixa,
        meio,
        None,
    )
    .expect("o ponto cabe no meio da parede");
    confere(
        distancia_do_ponto(&projeto, nivel, &alvo, id).expect("a face mostra o ponto"),
        meio,
        "o ponto no meio da face",
    );
    let depois = projeto.clone();
    um_passo(&mut projeto, registro, &antes, &depois);
    // Depois do refazer o projeto é o de depois: apagar o ponto leva de volta ao de antes.
    apagar_ponto(&mut projeto, id).expect("apaga o ponto");
    assert!(projeto == antes, "apagar: o projeto volta a ser o de antes");
}

#[test]
fn um_passo_de_desfazer_por_operacao() {
    let mut p = cozinha_e_corredor(&SEIS[0], 0.0, &[]);
    let alvo = alvo_no(&p, COZ);

    let antes = p.projeto.clone();
    let (id, registro) = inserir_ponto(
        &mut p.projeto,
        p.nivel,
        &alvo,
        TipoDePonto::TomadaBaixa,
        300.0,
        None,
    )
    .expect("colocar");
    let depois = p.projeto.clone();
    um_passo(&mut p.projeto, registro, &antes, &depois);

    let antes = p.projeto.clone();
    let registro = mover_ponto(&mut p.projeto, p.nivel, &alvo, id, 1000.0).expect("mover");
    let depois = p.projeto.clone();
    um_passo(&mut p.projeto, registro, &antes, &depois);

    let antes = p.projeto.clone();
    let registro = definir_altura_do_ponto(&mut p.projeto, id, Some(1200.0)).expect("altura");
    let depois = p.projeto.clone();
    um_passo(&mut p.projeto, registro, &antes, &depois);

    let antes = p.projeto.clone();
    let registro = apagar_ponto(&mut p.projeto, id).expect("apagar");
    let depois = p.projeto.clone();
    um_passo(&mut p.projeto, registro, &antes, &depois);
}

// ---------------------------------------------------------------------------------------------
// P2b: a distância medida do canto direito, e aplicar sem tirar as marcas "A DEFINIR".

/// Modo com a distância medida do canto direito (as marcas saem como sempre).
fn do_direito() -> croqui::elevacao::ModoDaMudanca {
    croqui::elevacao::ModoDaMudanca {
        canto: croqui::elevacao::Canto::Direito,
        manter_marcas: false,
    }
}

/// Como `mexer`, com o modo.
fn mexer_com(
    p: &mut Planta,
    alvo: &AlvoDaFace,
    id: Id<Abertura>,
    mudanca: MudancaDaAbertura,
    modo: croqui::elevacao::ModoDaMudanca,
) {
    croqui::elevacao::definir_abertura_com(&mut p.projeto, p.nivel, alvo, id, &mudanca, modo)
        .expect("a mudança cabe");
}

/// Como `recusa`, com o modo.
fn recusa_com(
    p: &mut Planta,
    alvo: &AlvoDaFace,
    id: Id<Abertura>,
    mudanca: MudancaDaAbertura,
    modo: croqui::elevacao::ModoDaMudanca,
) -> String {
    croqui::elevacao::definir_abertura_com(&mut p.projeto, p.nivel, alvo, id, &mudanca, modo)
        .expect_err("a mudança é recusada")
}

/// Distância da borda direita da abertura ao canto direito da face, como a face lê agora.
fn distancia_pela_direita(p: &Planta, alvo: &AlvoDaFace, id: Id<Abertura>) -> f64 {
    let largura_da_face = face(&p.projeto, p.nivel, alvo)
        .expect("a face existe")
        .largura;
    largura_da_face - distancia_lida(p, alvo, id) - abertura(p, id).largura
}

/// Nomes das etiquetas da abertura `id`.
fn nomes_das_etiquetas(p: &Planta, id: Id<Abertura>) -> Vec<String> {
    abertura(p, id)
        .etiquetas
        .iter()
        .map(|e| {
            p.projeto
                .etiquetas()
                .obter(*e)
                .expect("a etiqueta existe")
                .nome
                .clone()
        })
        .collect()
}

/// Janela de 1200 × 1200, peitoril 900, com as marcas "A DEFINIR" de altura e de peitoril.
fn janela_com_marcas(p: &mut Planta, parede: Id<Parede>) -> Id<Abertura> {
    p.projeto
        .transacao("janela com as duas marcas", |tx| {
            let marca_altura = tx.inserir(Etiqueta {
                nome: ETIQUETA_A_DEFINIR_ALTURA.into(),
                cor: [0, 0, 0],
                visivel: true,
            });
            let marca_peitoril = tx.inserir(Etiqueta {
                nome: ETIQUETA_A_DEFINIR_PEITORIL.into(),
                cor: [0, 0, 0],
                visivel: true,
            });
            Ok(tx.inserir(Abertura {
                parede,
                tipo: TipoAbertura::Janela,
                posicao: 1000.0,
                largura: 1200.0,
                altura: 1200.0,
                peitoril: 900.0,
                sentido: None,
                detalhe: None,
                fase: Fase::Existente,
                etiquetas: vec![marca_altura, marca_peitoril],
            }))
        })
        .expect("janela com marcas")
        .0
}

#[test]
fn distancia_pelo_canto_direito_nas_seis_montagens() {
    // Nas seis montagens e nos dois lados da parede comum: medida pela direita, a face lê o mesmo
    // número (largura − distância − largura da abertura = 1000).
    for caso in SEIS {
        for (toque, lado) in [(COZ, "cozinha"), (CORR, "corredor")] {
            let mut p = cozinha_e_corredor(&caso, 0.0, &[]);
            let comum = p.comum;
            porta_em(&mut p, comum, posicao_da_porta(&caso));
            let id = abertura_id(&p);
            let alvo = alvo_no(&p, toque);
            mexer_com(&mut p, &alvo, id, so_distancia(1000.0), do_direito());
            confere(
                distancia_pela_direita(&p, &alvo, id),
                1000.0,
                &format!("{lado}, {caso:?}: medida pela direita"),
            );
        }
    }
}

#[test]
fn distancia_pelo_canto_direito_com_largura_nova_juntas() {
    // Face de 4000 (cozinha), porta de 800 indo para 900 de largura, com 1000 pela direita: a borda
    // esquerda fica em 4000 − 1000 − 900 = 2100, e a distância pela direita continua 1000.
    let mut p = cozinha_e_corredor(&SEIS[0], 0.0, &[]);
    let comum = p.comum;
    porta_em(&mut p, comum, 475.0);
    let id = abertura_id(&p);
    let alvo = alvo_no(&p, COZ);
    mexer_com(
        &mut p,
        &alvo,
        id,
        MudancaDaAbertura {
            distancia: Some(1000.0),
            largura: Some(900.0),
            ..Default::default()
        },
        do_direito(),
    );
    confere(abertura(&p, id).largura, 900.0, "largura nova");
    confere(
        distancia_lida(&p, &alvo, id),
        2100.0,
        "distância pela esquerda",
    );
    confere(
        distancia_pela_direita(&p, &alvo, id),
        1000.0,
        "pela direita",
    );
}

#[test]
fn distancia_que_nao_cabe_diz_o_canto_pedido() {
    // Cozinha de 4000, porta de 800: a faixa é de 0 a 3200 nos dois cantos. Pela esquerda, a frase
    // é a de sempre; pela direita, a mesma faixa com "do canto direito.".
    let mut p = cozinha_e_corredor(&SEIS[0], 0.0, &[]);
    let comum = p.comum;
    porta_em(&mut p, comum, 475.0);
    let id = abertura_id(&p);
    let alvo = alvo_no(&p, COZ);
    let antes = p.projeto.clone();

    assert_eq!(
        recusa(&mut p, &alvo, id, so_distancia(3300.0)),
        "Com essa distância a porta não cabe: neste trecho da parede, ela pode ficar de 0 a 3200 mm do canto esquerdo."
    );
    assert_eq!(
        recusa_com(&mut p, &alvo, id, so_distancia(3300.0), do_direito()),
        "Com essa distância a porta não cabe: neste trecho da parede, ela pode ficar de 0 a 3200 mm do canto direito."
    );
    assert!(p.projeto == antes, "recusas pela direita: projeto idêntico");

    // Os números da faixa, digitados de volta pela direita, são aceitos: 0 põe a borda em 3200 e
    // 3200 põe a borda em 0.
    mexer_com(&mut p, &alvo, id, so_distancia(0.0), do_direito());
    confere(
        distancia_lida(&p, &alvo, id),
        3200.0,
        "0 pela direita: borda em 3200",
    );
    mexer_com(&mut p, &alvo, id, so_distancia(3200.0), do_direito());
    confere(
        distancia_lida(&p, &alvo, id),
        0.0,
        "3200 pela direita: borda em 0",
    );
}

#[test]
fn distancia_negativa_ou_nan_pela_direita_recusa_sem_mudar() {
    let mut p = cozinha_e_corredor(&SEIS[0], 0.0, &[]);
    let comum = p.comum;
    porta_em(&mut p, comum, 475.0);
    let id = abertura_id(&p);
    let alvo = alvo_no(&p, COZ);
    let antes = p.projeto.clone();
    assert_eq!(
        recusa_com(&mut p, &alvo, id, so_distancia(-5.0), do_direito()),
        "A distância precisa estar entre 0 e 3200 mm."
    );
    assert!(
        p.projeto == antes,
        "distância −5 pela direita: projeto idêntico"
    );
    assert_eq!(
        recusa_com(&mut p, &alvo, id, so_distancia(f64::NAN), do_direito()),
        "A distância precisa estar entre 0 e 3200 mm."
    );
    assert!(
        p.projeto == antes,
        "distância NaN pela direita: projeto idêntico"
    );
}

#[test]
fn manter_marcas_muda_o_valor_e_deixa_as_duas_marcas() {
    let mut p = cozinha_e_corredor(&SEIS[0], 0.0, &[]);
    let comum = p.comum;
    let id = janela_com_marcas(&mut p, comum);
    let alvo = alvo_no(&p, COZ);
    let manter = croqui::elevacao::ModoDaMudanca {
        canto: croqui::elevacao::Canto::Esquerdo,
        manter_marcas: true,
    };
    mexer_com(&mut p, &alvo, id, so_altura(1100.0), manter);
    confere(
        abertura(&p, id).altura,
        1100.0,
        "altura nova com manter_marcas",
    );
    assert_eq!(
        nomes_das_etiquetas(&p, id),
        vec![ETIQUETA_A_DEFINIR_ALTURA, ETIQUETA_A_DEFINIR_PEITORIL],
        "as duas marcas ficam"
    );

    // Depois, a mesma altura sem manter: só a marca da altura sai.
    mexer(&mut p, &alvo, id, so_altura(1100.0));
    assert_eq!(
        nomes_das_etiquetas(&p, id),
        vec![ETIQUETA_A_DEFINIR_PEITORIL],
        "sem manter, a altura confirmada tira só a sua marca"
    );
}

#[test]
fn manter_marcas_com_valores_iguais_recusa() {
    let mut p = cozinha_e_corredor(&SEIS[0], 0.0, &[]);
    let comum = p.comum;
    let id = janela_com_marcas(&mut p, comum);
    let alvo = alvo_no(&p, COZ);
    let manter = croqui::elevacao::ModoDaMudanca {
        canto: croqui::elevacao::Canto::Esquerdo,
        manter_marcas: true,
    };
    let antes = p.projeto.clone();
    assert_eq!(
        recusa_com(&mut p, &alvo, id, so_altura(1200.0), manter),
        "Essa medida já é essa."
    );
    assert!(
        p.projeto == antes,
        "valores iguais com manter_marcas: projeto idêntico"
    );
}

#[test]
fn distancia_pelo_canto_direito_desfaz_e_refaz() {
    let mut p = cozinha_e_corredor(&SEIS[0], 0.0, &[]);
    let comum = p.comum;
    porta_em(&mut p, comum, 475.0);
    let id = abertura_id(&p);
    let alvo = alvo_no(&p, COZ);
    let mut historico = Historico::novo(100);
    let antes = p.projeto.clone();
    let registro = croqui::elevacao::definir_abertura_com(
        &mut p.projeto,
        p.nivel,
        &alvo,
        id,
        &so_distancia(1000.0),
        do_direito(),
    )
    .expect("a distância pela direita cabe");
    historico.registrar(registro);
    let depois = p.projeto.clone();
    historico
        .desfazer(&mut p.projeto)
        .expect("desfazer a distância pela direita");
    assert!(p.projeto == antes, "desfazer volta ao projeto de antes");
    historico
        .refazer(&mut p.projeto)
        .expect("refazer a distância pela direita");
    assert!(p.projeto == depois, "refazer volta ao projeto de depois");
}

#[test]
fn faixa_assimetrica_pela_direita_espelha_a_da_esquerda() {
    // Face de 5850, como `face` lê. P1 cobre de 0 a 3425
    // dela; P0 cobre de 3425 a 5850. Porta de 800 em P0 (posição 500): a faixa da borda esquerda é
    // só a de P0, de 3425 (encosta na emenda) a 5850 − 800 = 5050.
    // Pela direita, a mesma faixa é espelhada: lo_dir = 5850 − 800 − 5050 = 0 e
    // hi_dir = 5850 − 800 − 3425 = 1625, do canto direito.
    // A distância digitada pela direita para 3300 pela esquerda é 5850 − 800 − 3300 = 1750.
    let mut p = paredes_em_linha(LadoReferencia::Centro, LadoReferencia::Centro);
    let p0 = p.paredes[3];
    inserir_abertura(&mut p, p0, TipoAbertura::Porta, 500.0, 800.0, 2100.0, 0.0);
    let id = abertura_id(&p);
    let alvo = alvo_em(&p, p0, (1000.0, 50.0));
    let largura_da_face = face(&p.projeto, p.nivel, &alvo)
        .expect("a face existe")
        .largura;
    confere(largura_da_face, 5850.0, "a face tem 5850 mm");
    let antes = p.projeto.clone();

    assert_eq!(
        recusa(&mut p, &alvo, id, so_distancia(3300.0)),
        "Com essa distância a porta não cabe: neste trecho da parede, ela pode ficar de 3425 a 5050 mm do canto esquerdo."
    );
    assert_eq!(
        recusa_com(&mut p, &alvo, id, so_distancia(1750.0), do_direito()),
        "Com essa distância a porta não cabe: neste trecho da parede, ela pode ficar de 0 a 1625 mm do canto direito."
    );
    assert!(p.projeto == antes, "recusas: projeto idêntico");

    // Os dois limites da frase da direita, digitados de volta, são aceitos. 0 põe a borda esquerda
    // em 5850 − 800 − 0 = 5050; 1625 põe em 5850 − 800 − 1625 = 3425.
    mexer_com(&mut p, &alvo, id, so_distancia(0.0), do_direito());
    confere(
        distancia_lida(&p, &alvo, id),
        5050.0,
        "0 pela direita: borda esquerda em 5050",
    );
    mexer_com(&mut p, &alvo, id, so_distancia(1625.0), do_direito());
    confere(
        distancia_lida(&p, &alvo, id),
        3425.0,
        "1625 pela direita: borda esquerda em 3425",
    );
}

#[test]
fn distancia_pela_direita_maior_que_a_face_recusa_sem_mudar() {
    // Cozinha de 4000 (`SEIS[0]`), porta de 800: pela direita, a distância vai de 0 a 4000 − 800 =
    // 3200. Digitar 4300 deixa a borda esquerda em −1100 (fora da face), e a recusa diz a faixa, com
    // os limites 0 e 3200 (`conferir` cita só os limites, não o número digitado).
    let mut p = cozinha_e_corredor(&SEIS[0], 0.0, &[]);
    let comum = p.comum;
    porta_em(&mut p, comum, 475.0);
    let id = abertura_id(&p);
    let alvo = alvo_no(&p, COZ);
    let antes = p.projeto.clone();
    assert_eq!(
        recusa_com(&mut p, &alvo, id, so_distancia(4300.0), do_direito()),
        "A distância precisa estar entre 0 e 3200 mm."
    );
    assert!(
        p.projeto == antes,
        "distância 4300 pela direita: projeto idêntico"
    );
}

#[test]
fn canto_direito_sem_distancia_mantem_a_borda_esquerda() {
    // Cozinha, linha 1: porta com distância 2800 da borda esquerda. Canto direito pedido, sem
    // distância digitada, e largura 900: o canto não tem efeito, a borda esquerda fica em 2800.
    let mut p = cozinha_e_corredor(&SEIS[0], 0.0, &[]);
    let comum = p.comum;
    porta_em(&mut p, comum, 475.0);
    let id = abertura_id(&p);
    let alvo = alvo_no(&p, COZ);
    let modo = croqui::elevacao::ModoDaMudanca {
        canto: croqui::elevacao::Canto::Direito,
        manter_marcas: false,
    };
    croqui::elevacao::definir_abertura_com(
        &mut p.projeto,
        p.nivel,
        &alvo,
        id,
        &so_largura(900.0),
        modo,
    )
    .expect("a largura cabe");
    confere(
        abertura(&p, id).largura,
        900.0,
        "canto direito sem distância: largura",
    );
    confere(
        distancia_lida(&p, &alvo, id),
        2800.0,
        "canto direito sem distância: a borda esquerda fica em 2800",
    );
}

#[test]
fn largura_maior_que_a_face_recusa_com_a_frase_da_parede_mesmo_pelo_direito() {
    // Sala em T, lado esquerdo: face de 2350 mm. Largura 2500 pela direita, com distância 100: a
    // recusa é a da largura (não cabe nesta parede, que tem 2350 mm), não a da distância.
    let mut s = sala_em_t();
    let comum = s.comum;
    let esquerda = alvo_em(&s, comum, (1000.0, 50.0));
    porta_em(&mut s, comum, 1525.0);
    let porta = abertura_id(&s);
    let antes = s.projeto.clone();
    let modo = croqui::elevacao::ModoDaMudanca {
        canto: croqui::elevacao::Canto::Direito,
        manter_marcas: false,
    };
    let erro = croqui::elevacao::definir_abertura_com(
        &mut s.projeto,
        s.nivel,
        &esquerda,
        porta,
        &MudancaDaAbertura {
            distancia: Some(100.0),
            largura: Some(2500.0),
            ..Default::default()
        },
        modo,
    )
    .expect_err("a mudança é recusada");
    assert_eq!(
        erro,
        "Uma porta de 2500 mm não cabe nesta parede, que tem 2350 mm."
    );
    assert!(s.projeto == antes, "recusa: projeto idêntico");
}

#[test]
fn o_caminho_da_tubulacao_sobrevive_a_distancia_e_a_altura() {
    // O cano não depende da posição nem da altura: mudar as duas na mesma parede o deixa igual.
    let mut p = cozinha_e_corredor(&SEIS[0], 0.0, &[]);
    let alvo = alvo_no(&p, COZ);
    let (id, _) = inserir_ponto(
        &mut p.projeto,
        p.nivel,
        &alvo,
        TipoDePonto::AguaFria,
        300.0,
        Some(900.0),
    )
    .expect("o ponto cabe");
    let cano = vec![
        CaminhoDoCano {
            trechos: vec![
                TrechoDoCano {
                    sentido: SentidoDoCano::Cima,
                    comprimento: Some(500.0),
                },
                TrechoDoCano {
                    sentido: SentidoDoCano::Inicio,
                    comprimento: Some(800.0),
                },
                TrechoDoCano {
                    sentido: SentidoDoCano::Cima,
                    comprimento: None,
                },
            ],
        },
        CaminhoDoCano {
            trechos: vec![TrechoDoCano {
                sentido: SentidoDoCano::Baixo,
                comprimento: None,
            }],
        },
    ];
    p.projeto
        .transacao("cano do ponto", |tx| {
            tx.alterar(id, |q| q.cano = cano.clone())
        })
        .expect("o cano grava");
    let parede_antes = apoio_de_parede(&ponto(&p.projeto, id)).0;

    let fa = face(&p.projeto, p.nivel, &alvo).expect("a face");
    let mudanca = mudanca_do_ponto(
        Some(fa.largura / 2.0),
        Canto::Esquerdo,
        AlturaDoPonto::Manter,
    );
    alterar_ponto(&mut p.projeto, p.nivel, &alvo, id, &mudanca).expect("muda a distância");
    assert_eq!(
        apoio_de_parede(&ponto(&p.projeto, id)).0,
        parede_antes,
        "a distância fica na mesma parede"
    );
    assert_eq!(
        ponto(&p.projeto, id).cano,
        cano,
        "mudar a distância não mexe no cano"
    );

    definir_altura_do_ponto(&mut p.projeto, id, Some(1000.0)).expect("define a altura");
    assert_eq!(ponto(&p.projeto, id).altura, Some(1000.0));
    assert_eq!(
        ponto(&p.projeto, id).cano,
        cano,
        "mudar a altura não mexe no cano"
    );
}

// ---- O caminho da tubulação (Q2): a face como quem olha a vê, e o que se grava. ----

fn caminho(trechos: &[(croqui::elevacao::LadoDoTrecho, Option<f64>)]) -> CaminhoNaFace {
    trechos
        .iter()
        .map(|&(lado, comprimento)| TrechoNaFace { lado, comprimento })
        .collect()
}

fn caminho_gravado(trechos: &[(SentidoDoCano, Option<f64>)]) -> CaminhoDoCano {
    CaminhoDoCano {
        trechos: trechos
            .iter()
            .map(|&(sentido, comprimento)| TrechoDoCano {
                sentido,
                comprimento,
            })
            .collect(),
    }
}

/// Ponto de tomada na face `alvo`, a `distancia` do canto esquerdo, com `altura`.
fn ponto_na_face(
    p: &mut Planta,
    alvo: &AlvoDaFace,
    distancia: f64,
    altura: Option<f64>,
) -> Id<Ponto> {
    inserir_ponto(
        &mut p.projeto,
        p.nivel,
        alvo,
        TipoDePonto::TomadaBaixa,
        distancia,
        altura,
    )
    .expect("o ponto cabe na face")
    .0
}

/// O ponto `id` como a face da tela o lê.
fn pf(p: &Planta, alvo: &AlvoDaFace, id: Id<Ponto>) -> PontoDaFace {
    face(&p.projeto, p.nivel, alvo)
        .expect("a face existe")
        .pontos
        .into_iter()
        .find(|x| x.id == id)
        .expect("a face mostra o ponto")
}

fn faixas_lidas(p: &Planta, alvo: &AlvoDaFace, id: Id<Ponto>) -> Vec<Vec<TrechoDaFaixa>> {
    let fa = face(&p.projeto, p.nivel, alvo).expect("a face existe");
    let ponto = fa
        .pontos
        .iter()
        .find(|x| x.id == id)
        .expect("a face mostra o ponto");
    match faixas_do_ponto(&fa, ponto) {
        FaixasDoPonto::Faixas(v) => v,
        outro => panic!("esperava as faixas, veio {outro:?}"),
    }
}

fn gravar_cano(
    p: &mut Planta,
    alvo: &AlvoDaFace,
    id: Id<Ponto>,
    cano: &[CaminhoNaFace],
) -> Registro {
    definir_cano_do_ponto(&mut p.projeto, p.nivel, alvo, id, cano).expect("o cano grava")
}

fn gravado(p: &Planta, id: Id<Ponto>) -> Vec<CaminhoDoCano> {
    ponto(&p.projeto, id).cano
}

fn trecho(
    lado: croqui::elevacao::LadoDoTrecho,
    de: (f64, f64),
    ate: (f64, f64),
    fim: FimDoTrecho,
    curva: Option<f64>,
) -> TrechoDaFaixa {
    TrechoDaFaixa {
        lado,
        de,
        ate,
        fim,
        curva,
    }
}

#[test]
fn pedir_cano_grava_o_sentido_da_parede_e_le_a_mesma_curva() {
    // Cozinha que não cresce (SEIS[0]) e que cresce (SEIS[3]): a direita vira `inicio` ou `fim`.
    let pedido = [caminho(&[
        (Cima, Some(500.0)),
        (Direita, Some(800.0)),
        (Cima, None),
    ])];
    for (caso, sentido_gravado) in [
        (&SEIS[0], SentidoDoCano::Inicio),
        (&SEIS[3], SentidoDoCano::Fim),
    ] {
        let mut p = cozinha_e_corredor(caso, 0.0, &[]);
        let alvo = alvo_no(&p, COZ);
        let id = ponto_na_face(&mut p, &alvo, 300.0, Some(1100.0));
        let antes = p.projeto.clone();
        let registro = gravar_cano(&mut p, &alvo, id, &pedido);
        let depois = p.projeto.clone();
        assert_eq!(
            gravado(&p, id),
            vec![caminho_gravado(&[
                (SentidoDoCano::Cima, Some(500.0)),
                (sentido_gravado, Some(800.0)),
                (SentidoDoCano::Cima, None),
            ])],
            "{caso:?}: o gravado"
        );
        assert_eq!(
            faixas_lidas(&p, &alvo, id),
            vec![vec![
                trecho(Cima, (300.0, 1100.0), (300.0, 1600.0), Curva, Some(1600.0)),
                trecho(
                    Direita,
                    (300.0, 1600.0),
                    (1100.0, 1600.0),
                    Curva,
                    Some(1100.0)
                ),
                trecho(Cima, (1100.0, 1600.0), (1100.0, 2700.0), Borda, None),
            ]],
            "{caso:?}: as curvas na face"
        );
        um_passo(&mut p.projeto, registro, &antes, &depois);
    }
}

#[test]
fn cano_nos_seis_casos_e_nos_dois_lados_le_o_que_foi_pedido() {
    let pedido = [
        caminho(&[(Esquerda, None)]),
        caminho(&[(Direita, Some(200.0)), (Cima, None)]),
    ];
    for caso in &SEIS {
        for toque in [COZ, CORR] {
            let mut p = cozinha_e_corredor(caso, 0.0, &[]);
            com_porta_e_pontos(&mut p, caso);
            let fa = face_no(&p, toque, 0.0);
            let id = fa.pontos[0].id;
            gravar_cano(&mut p, &fa.alvo, id, &pedido);
            assert_eq!(
                pf(&p, &fa.alvo, id).cano,
                pedido.to_vec(),
                "{caso:?} no toque {toque:?}"
            );
        }
    }
}

#[test]
fn mover_na_mesma_parede_mantem_o_cano_e_a_curva_muda() {
    let pedido = [caminho(&[
        (Cima, Some(500.0)),
        (Direita, Some(800.0)),
        (Cima, None),
    ])];
    let mut p = cozinha_e_corredor(&SEIS[0], 0.0, &[]);
    let alvo = alvo_no(&p, COZ);
    let id = ponto_na_face(&mut p, &alvo, 300.0, Some(1100.0));
    gravar_cano(&mut p, &alvo, id, &pedido);
    let antes = gravado(&p, id);
    mover_ponto(&mut p.projeto, p.nivel, &alvo, id, 1000.0).expect("muda na mesma parede");
    assert_eq!(gravado(&p, id), antes, "o gravado não muda");
    assert_eq!(
        faixas_lidas(&p, &alvo, id)[0][1].curva,
        Some(1800.0),
        "a segunda curva vai para 1800"
    );
}

#[test]
fn mover_entre_paredes_em_linha_troca_so_o_sentido_deitado() {
    let pedido = [
        caminho(&[(Cima, None)]),
        caminho(&[(Baixo, Some(300.0)), (Direita, Some(400.0)), (Baixo, None)]),
    ];
    // Nos três pares, o `crescente` das duas paredes é diferente, então a troca acontece. Nos
    // pares (Esquerdo, Direito) as duas `referencia` são iguais; a troca vem só do `crescente`.
    let pares = [
        (LadoReferencia::Esquerdo, LadoReferencia::Direito),
        (LadoReferencia::Centro, LadoReferencia::Centro),
        (LadoReferencia::Direito, LadoReferencia::Esquerdo),
    ];
    for (lado_p0, lado_p1) in pares {
        let onde = format!("P0 {lado_p0:?}, P1 {lado_p1:?}");
        let mut p = paredes_em_linha(lado_p0, lado_p1);
        let p0 = p.paredes[3];
        let baixo = alvo_no(&p, (5000.0, 50.0));
        let id = ponto_na_face(&mut p, &baixo, 1000.0, Some(1100.0));
        gravar_cano(&mut p, &baixo, id, &pedido);
        let na_p1 = gravado(&p, id);
        let antes = p.projeto.clone();
        let registro =
            mover_ponto(&mut p.projeto, p.nivel, &baixo, id, 4000.0).expect("cabe na P0");
        let depois = p.projeto.clone();
        assert_eq!(
            apoio_de_parede(&ponto(&p.projeto, id)).0,
            p0,
            "{onde}: foi para P0"
        );
        let trocado = |s: SentidoDoCano| match s {
            SentidoDoCano::Inicio => SentidoDoCano::Fim,
            SentidoDoCano::Fim => SentidoDoCano::Inicio,
            outro => outro,
        };
        let esperado: Vec<CaminhoDoCano> = na_p1
            .iter()
            .map(|c| CaminhoDoCano {
                trechos: c
                    .trechos
                    .iter()
                    .map(|t| TrechoDoCano {
                        sentido: trocado(t.sentido),
                        comprimento: t.comprimento,
                    })
                    .collect(),
            })
            .collect();
        assert_eq!(
            gravado(&p, id),
            esperado,
            "{onde}: só o sentido deitado troca"
        );
        assert_eq!(
            pf(&p, &baixo, id).cano,
            pedido.to_vec(),
            "{onde}: a face lê o pedido"
        );
        um_passo(&mut p.projeto, registro, &antes, &depois);
        mover_ponto(&mut p.projeto, p.nivel, &baixo, id, 1000.0).expect("volta para a P1");
        assert_eq!(
            gravado(&p, id),
            na_p1,
            "{onde}: voltar devolve o gravado do começo"
        );
    }
}

#[test]
fn mover_na_planta_invertida_nao_troca_o_sentido() {
    // As duas paredes vão para o mesmo lado (mesmo `crescente`): nada troca.
    let c = LadoReferencia::Centro;
    let mut p = planta(
        &[
            (pt(0.0, 0.0), pt(0.0, 3000.0), c, 150.0),
            (pt(0.0, 3000.0), pt(6000.0, 3000.0), c, 150.0),
            (pt(6000.0, 3000.0), pt(6000.0, 0.0), c, 150.0),
            (pt(2500.0, 0.0), pt(0.0, 0.0), c, 150.0),
            (pt(6000.0, 0.0), pt(2500.0, 0.0), c, 150.0),
        ],
        4,
        2700.0,
        0.0,
    );
    let pedido = [caminho(&[
        (Baixo, Some(300.0)),
        (Direita, Some(400.0)),
        (Baixo, None),
    ])];
    let baixo = alvo_no(&p, (5000.0, 50.0));
    let id = ponto_na_face(&mut p, &baixo, 1000.0, Some(1100.0));
    gravar_cano(&mut p, &baixo, id, &pedido);
    let antes = gravado(&p, id);
    let fa = face(&p.projeto, p.nivel, &baixo).expect("a face");
    let outra = *fa
        .paredes
        .iter()
        .find(|w| w.parede != p.comum)
        .expect("a outra parede está na face");
    mover_ponto(
        &mut p.projeto,
        p.nivel,
        &baixo,
        id,
        (outra.x0 + outra.x1) / 2.0,
    )
    .expect("cabe na outra parede");
    assert_eq!(
        apoio_de_parede(&ponto(&p.projeto, id)).0,
        outra.parede,
        "foi para a outra parede"
    );
    assert_eq!(gravado(&p, id), antes, "nada troca");
}

#[test]
fn trocar_o_lado_de_referencia_a_mao_nao_muda_o_cano_nem_a_face() {
    // Parede de Esquerdo para Direito, com o eixo levado 150 mm (a geometria de SEIS[2]), e o
    // ponto com o `lado_referencia` que `criar.rs` daria. O cano e a face ficam iguais.
    let mut p = cozinha_e_corredor(&SEIS[0], 0.0, &[]);
    let alvo = alvo_no(&p, COZ);
    let id = ponto_na_face(&mut p, &alvo, 300.0, Some(1100.0));
    gravar_cano(
        &mut p,
        &alvo,
        id,
        &[caminho(&[
            (Cima, Some(500.0)),
            (Direita, Some(800.0)),
            (Cima, None),
        ])],
    );
    let cano_antes = gravado(&p, id);
    let cano_na_face_antes = pf(&p, &alvo, id).cano;
    let faixas_antes = faixas_lidas(&p, &alvo, id);
    let comum = p.comum;
    p.projeto
        .transacao("trocar à mão", |tx| {
            tx.alterar(comum, |w: &mut Parede| {
                w.lado_referencia = LadoReferencia::Direito;
                w.inicio.y -= 150.0;
                w.fim.y -= 150.0;
            })?;
            tx.alterar(id, |q| {
                if let ApoioDoPonto::Parede {
                    lado_referencia, ..
                } = &mut q.apoio
                {
                    *lado_referencia = false;
                }
            })
        })
        .expect("a troca à mão grava");
    assert_eq!(gravado(&p, id), cano_antes, "o cano gravado não muda");
    let alvo_depois = alvo_no(&p, COZ);
    assert_eq!(
        pf(&p, &alvo_depois, id).cano,
        cano_na_face_antes,
        "a face lê o mesmo caminho"
    );
    assert_eq!(faixas_lidas(&p, &alvo_depois, id), faixas_antes);
}

#[test]
fn duas_paredes_em_linha_na_face_de_4000_acham_a_curva_certa() {
    // A de (4075,0) a (1500,0) e B na outra ponta; o ponto a 2000 é em A. Nas duas direções de B.
    let c = LadoReferencia::Centro;
    for b in [
        (pt(1500.0, 0.0), pt(-75.0, 0.0)),
        (pt(-75.0, 0.0), pt(1500.0, 0.0)),
    ] {
        let mut p = planta(
            &[
                (pt(-75.0, 0.0), pt(-75.0, 3000.0), c, 150.0),
                (pt(-75.0, 3000.0), pt(4075.0, 3000.0), c, 150.0),
                (pt(4075.0, 3000.0), pt(4075.0, 0.0), c, 150.0),
                (pt(4075.0, 0.0), pt(1500.0, 0.0), c, 150.0),
                (b.0, b.1, c, 150.0),
            ],
            3,
            2700.0,
            0.0,
        );
        let baixo = alvo_no(&p, (3000.0, 50.0));
        let fa = face(&p.projeto, p.nivel, &baixo).expect("a face");
        confere(fa.largura, 4000.0, "a face de baixo tem 4000");
        assert_eq!(fa.paredes.len(), 2, "A e B formam a face");
        let id = ponto_na_face(&mut p, &baixo, 2000.0, Some(1100.0));
        assert_eq!(
            apoio_de_parede(&ponto(&p.projeto, id)).0,
            p.paredes[3],
            "o ponto a 2000 está em A"
        );
        gravar_cano(
            &mut p,
            &baixo,
            id,
            &[caminho(&[(Direita, Some(1000.0)), (Cima, None)])],
        );
        assert_eq!(
            faixas_lidas(&p, &baixo, id),
            vec![vec![
                trecho(
                    Direita,
                    (2000.0, 1100.0),
                    (3000.0, 1100.0),
                    Curva,
                    Some(3000.0)
                ),
                trecho(Cima, (3000.0, 1100.0), (3000.0, 2700.0), Borda, None),
            ]]
        );
        gravar_cano(&mut p, &baixo, id, &[caminho(&[(Direita, None)])]);
        assert_eq!(
            faixas_lidas(&p, &baixo, id),
            vec![vec![trecho(
                Direita,
                (2000.0, 1100.0),
                (4000.0, 1100.0),
                Borda,
                None
            )]]
        );
    }
}

#[test]
fn caminho_que_passa_da_face_e_aceito_e_para_ali() {
    let mut p = cozinha_e_corredor(&SEIS[0], 0.0, &[]);
    let alvo = alvo_no(&p, COZ);
    let id = ponto_na_face(&mut p, &alvo, 300.0, Some(1100.0));
    let casos = [
        (
            caminho(&[(Direita, Some(5000.0)), (Cima, None)]),
            vec![trecho(
                Direita,
                (300.0, 1100.0),
                (4000.0, 1100.0),
                Passa,
                Some(5300.0),
            )],
        ),
        (
            caminho(&[(Baixo, Some(1300.0)), (Direita, None)]),
            vec![trecho(
                Baixo,
                (300.0, 1100.0),
                (300.0, 0.0),
                Passa,
                Some(-200.0),
            )],
        ),
        (
            caminho(&[(Cima, Some(1600.0)), (Direita, None)]),
            vec![
                trecho(Cima, (300.0, 1100.0), (300.0, 2700.0), Curva, Some(2700.0)),
                trecho(Direita, (300.0, 2700.0), (4000.0, 2700.0), Borda, None),
            ],
        ),
        (
            caminho(&[(Cima, None), (Direita, None)]),
            vec![trecho(Cima, (300.0, 1100.0), (300.0, 2700.0), Falta, None)],
        ),
    ];
    for (cano, esperado) in casos {
        gravar_cano(&mut p, &alvo, id, &[cano]);
        assert_eq!(faixas_lidas(&p, &alvo, id), vec![esperado]);
    }
}

#[test]
fn ponto_sem_altura_ou_fora_da_face_nao_tem_faixa() {
    let mut p = cozinha_e_corredor(&SEIS[0], 0.0, &[]);
    let alvo = alvo_no(&p, COZ);
    let sem = ponto_na_face(&mut p, &alvo, 300.0, None);
    gravar_cano(&mut p, &alvo, sem, &[caminho(&[(Cima, None)])]);
    let fa = face(&p.projeto, p.nivel, &alvo).expect("a face");
    assert_eq!(
        faixas_do_ponto(&fa, &pf(&p, &alvo, sem)),
        FaixasDoPonto::SemAltura
    );

    let topo = ponto_na_face(&mut p, &alvo, 300.0, Some(2700.0));
    gravar_cano(&mut p, &alvo, topo, &[caminho(&[(Cima, None)])]);
    assert_eq!(
        faixas_lidas(&p, &alvo, topo),
        vec![vec![trecho(
            Cima,
            (300.0, 2700.0),
            (300.0, 2700.0),
            Borda,
            None
        )]]
    );

    // Altura acima do pé-direito, montada à mão (o modelo não é chamado).
    let mut alto = pf(&p, &alvo, topo);
    alto.altura = Some(3000.0);
    assert_eq!(faixas_do_ponto(&fa, &alto), FaixasDoPonto::ForaDaFace);
}

#[test]
fn recusas_do_cano_com_a_frase_inteira_e_projeto_identico() {
    let mut p = cozinha_e_corredor(&SEIS[0], 0.0, &[]);
    let alvo = alvo_no(&p, COZ);
    let id = ponto_na_face(&mut p, &alvo, 300.0, Some(1100.0));
    let medida = "A medida da tubulação vai de 1 a 100000 mm.";
    let curva = "A curva da tubulação só vira para o lado.";
    let cinco_curvas = caminho(&[
        (Cima, Some(100.0)),
        (Direita, Some(100.0)),
        (Cima, Some(100.0)),
        (Direita, Some(100.0)),
        (Cima, Some(100.0)),
        (Direita, None),
    ]);
    let recusas: Vec<(Vec<CaminhoNaFace>, &str)> = vec![
        (vec![caminho(&[(Cima, Some(0.0)), (Direita, None)])], medida),
        (
            vec![caminho(&[(Cima, Some(-5.0)), (Direita, None)])],
            medida,
        ),
        (
            vec![caminho(&[(Cima, Some(f64::NAN)), (Direita, None)])],
            medida,
        ),
        (
            vec![caminho(&[(Cima, Some(f64::INFINITY)), (Direita, None)])],
            medida,
        ),
        (
            vec![caminho(&[(Cima, Some(100001.0)), (Direita, None)])],
            medida,
        ),
        (vec![caminho(&[(Cima, Some(500.0)), (Cima, None)])], curva),
        (vec![caminho(&[(Cima, Some(500.0)), (Baixo, None)])], curva),
        (
            vec![cinco_curvas],
            "O caminho da tubulação aceita até 4 curvas.",
        ),
        (
            vec![
                caminho(&[(Cima, None)]),
                caminho(&[(Cima, Some(500.0)), (Direita, None)]),
            ],
            "Só um caminho da tubulação sai de cada lado.",
        ),
        (
            vec![caminho(&[(Cima, None), (Direita, Some(800.0))])],
            "O último trecho da tubulação vai até a borda e não tem medida.",
        ),
        (vec![Vec::new()], "O caminho da tubulação está vazio."),
    ];
    let antes = p.projeto.clone();
    for (cano, frase) in &recusas {
        let erro = definir_cano_do_ponto(&mut p.projeto, p.nivel, &alvo, id, cano)
            .expect_err("tem de recusar");
        assert_eq!(erro, *frase);
        assert!(p.projeto == antes, "{frase}: o projeto fica igual");
    }

    // Ponto do outro lado da parede.
    let corr = alvo_no(&p, CORR);
    let do_outro = ponto_na_face(&mut p, &corr, 300.0, None);
    let antes = p.projeto.clone();
    let erro = definir_cano_do_ponto(
        &mut p.projeto,
        p.nivel,
        &alvo,
        do_outro,
        &[caminho(&[(Cima, None)])],
    )
    .expect_err("tem de recusar");
    assert_eq!(erro, "Esse ponto não está nesta parede.");
    assert!(p.projeto == antes, "outro lado: projeto igual");

    // Ponto de piso (Ralo): não está em nenhuma parede da face.
    let comodo = comodo_no(&p, COZ);
    let ralo = Ponto {
        tipo: TipoDePonto::Ralo,
        apoio: ApoioDoPonto::Piso {
            comodo,
            ponto: PontoPlanta::novo(2000.0, 1000.0),
        },
        altura: None,
        cano: Vec::new(),
        potencia_w: None,
        comandos: Vec::new(),
        circuito: None,
        observacao: String::new(),
        fase: Fase::Existente,
        etiquetas: Vec::new(),
    };
    let (ralo_id, _) = p
        .projeto
        .transacao("ralo de teste", |tx| Ok(tx.inserir(ralo)))
        .expect("o ralo de teste");
    let antes = p.projeto.clone();
    let erro = definir_cano_do_ponto(
        &mut p.projeto,
        p.nivel,
        &alvo,
        ralo_id,
        &[caminho(&[(Cima, None)])],
    )
    .expect_err("tem de recusar");
    assert_eq!(erro, "Esse ponto não está nesta parede.");
    assert!(p.projeto == antes, "ralo: projeto igual");

    // O mesmo cano de novo.
    gravar_cano(&mut p, &alvo, id, &[caminho(&[(Cima, None)])]);
    let antes = p.projeto.clone();
    let erro = definir_cano_do_ponto(
        &mut p.projeto,
        p.nivel,
        &alvo,
        id,
        &[caminho(&[(Cima, None)])],
    )
    .expect_err("tem de recusar");
    assert_eq!(erro, "A tubulação já é essa.");
    assert!(p.projeto == antes, "mesmo cano: projeto igual");

    // Os limites e as quatro curvas passam.
    let quatro_curvas = caminho(&[
        (Cima, Some(100.0)),
        (Direita, Some(100.0)),
        (Cima, Some(100.0)),
        (Direita, Some(100.0)),
        (Cima, None),
    ]);
    gravar_cano(&mut p, &alvo, id, &[quatro_curvas]);
    gravar_cano(
        &mut p,
        &alvo,
        id,
        &[caminho(&[(Esquerda, Some(1.0)), (Cima, None)])],
    );
    gravar_cano(
        &mut p,
        &alvo,
        id,
        &[caminho(&[(Direita, Some(100000.0)), (Cima, None)])],
    );
}

#[test]
fn lista_vazia_tira_o_caminho_e_desfazer_devolve() {
    let mut p = cozinha_e_corredor(&SEIS[0], 0.0, &[]);
    let alvo = alvo_no(&p, COZ);
    let id = ponto_na_face(&mut p, &alvo, 300.0, Some(1100.0));
    gravar_cano(&mut p, &alvo, id, &[caminho(&[(Cima, None)])]);
    let antes = p.projeto.clone();
    let registro = gravar_cano(&mut p, &alvo, id, &[]);
    let depois = p.projeto.clone();
    assert!(gravado(&p, id).is_empty(), "o caminho saiu");
    assert!(
        pf(&p, &alvo, id).cano.is_empty(),
        "a face não mostra caminho"
    );
    um_passo(&mut p.projeto, registro, &antes, &depois);
}

#[test]
fn cima_vem_antes_de_baixo_e_projeto_antigo_e_lido_assim() {
    let mut p = cozinha_e_corredor(&SEIS[0], 0.0, &[]);
    let alvo = alvo_no(&p, COZ);
    let id = ponto_na_face(&mut p, &alvo, 300.0, Some(1100.0));
    gravar_cano(
        &mut p,
        &alvo,
        id,
        &[caminho(&[(Baixo, None)]), caminho(&[(Cima, None)])],
    );
    assert_eq!(gravado(&p, id)[0].trechos[0].sentido, SentidoDoCano::Cima);
    assert_eq!(pf(&p, &alvo, id).cano[0][0].lado, Cima);

    // Projeto que já traz `baixo, cima` gravado: a face lê `cima` primeiro.
    p.projeto
        .transacao("cano antigo", |tx| {
            tx.alterar(id, |q| {
                q.cano = vec![
                    caminho_gravado(&[(SentidoDoCano::Baixo, None)]),
                    caminho_gravado(&[(SentidoDoCano::Cima, None)]),
                ]
            })
        })
        .expect("o cano antigo grava");
    let lido = pf(&p, &alvo, id).cano;
    assert_eq!(lido[0][0].lado, Cima, "lido com cima primeiro");
    assert_eq!(lido[1][0].lado, Baixo);
}

// ---- Q2b: curva na borda, esquerda, troca de lado pela operação real, emenda. ----

/// As faixas de um ponto montado à mão na face `fa` (já lida), a `distancia` e `altura`.
fn faixas_a_mao(
    fa: &Face,
    distancia: f64,
    altura: f64,
    cano: Vec<CaminhoNaFace>,
) -> Vec<Vec<TrechoDaFaixa>> {
    let ponto = PontoDaFace {
        id: Id::novo(),
        parede: fa.paredes[0].parede,
        tipo: TipoDePonto::TomadaBaixa,
        fase: Fase::Existente,
        distancia,
        altura: Some(altura),
        cano,
    };
    match faixas_do_ponto(fa, &ponto) {
        FaixasDoPonto::Faixas(v) => v,
        outro => panic!("esperava as faixas, veio {outro:?}"),
    }
}

#[test]
fn curva_perto_da_borda_com_meio_decimo_e_presa_a_ela() {
    // Face montada à mão, com 4000,37 de largura (a conta só lê a largura e o pé-direito).
    let p = cozinha_e_corredor(&SEIS[0], 0.0, &[]);
    let mut larga = face_no(&p, COZ, 0.0);
    larga.largura = 4000.37;
    assert_eq!(
        faixas_a_mao(
            &larga,
            600.0,
            1100.0,
            vec![caminho(&[(Direita, Some(3400.4)), (Cima, None)])]
        ),
        vec![vec![
            trecho(
                Direita,
                (600.0, 1100.0),
                (4000.37, 1100.0),
                Curva,
                Some(4000.37)
            ),
            trecho(Cima, (4000.37, 1100.0), (4000.37, 2700.0), Borda, None),
        ]],
        "3400,4 mostrado: é curva, presa à borda, e o trecho seguinte existe"
    );
    assert_eq!(
        faixas_a_mao(
            &larga,
            600.0,
            1100.0,
            vec![caminho(&[(Direita, Some(3400.5)), (Cima, None)])]
        ),
        vec![vec![trecho(
            Direita,
            (600.0, 1100.0),
            (4000.37, 1100.0),
            Passa,
            Some(4000.5)
        )]],
        "3400,5 (0,13 mm a mais) passa"
    );

    let fa = face_no(&p, COZ, 0.0);
    let para_baixo = faixas_a_mao(
        &fa,
        300.0,
        1100.0,
        vec![caminho(&[(Baixo, Some(1100.04)), (Direita, None)])],
    );
    assert_eq!(
        para_baixo,
        vec![vec![
            trecho(Baixo, (300.0, 1100.0), (300.0, 0.0), Curva, Some(0.0)),
            trecho(Direita, (300.0, 0.0), (4000.0, 0.0), Borda, None),
        ]]
    );
    let c = para_baixo[0][0].curva.expect("tem curva");
    assert!(
        c == 0.0 && c.is_sign_positive(),
        "a curva sai +0,0 e não -0,0: {c}"
    );
    let passa = faixas_a_mao(
        &fa,
        300.0,
        1100.0,
        vec![caminho(&[(Baixo, Some(1100.06)), (Direita, None)])],
    );
    assert_eq!(passa[0][0].fim, Passa, "1100,06 para baixo passa");
    assert!((passa[0][0].curva.expect("curva") + 0.06).abs() < 1e-9);
}

#[test]
fn esquerda_e_bordas_exatas_na_face_de_4000() {
    let p = cozinha_e_corredor(&SEIS[0], 0.0, &[]);
    let fa = face_no(&p, COZ, 0.0);
    let ler = |c: CaminhoNaFace| faixas_a_mao(&fa, 300.0, 1100.0, vec![c]);
    assert_eq!(
        ler(caminho(&[(Esquerda, Some(200.0)), (Cima, None)])),
        vec![vec![
            trecho(
                Esquerda,
                (300.0, 1100.0),
                (100.0, 1100.0),
                Curva,
                Some(100.0)
            ),
            trecho(Cima, (100.0, 1100.0), (100.0, 2700.0), Borda, None),
        ]]
    );
    assert_eq!(
        ler(caminho(&[(Esquerda, None)])),
        vec![vec![trecho(
            Esquerda,
            (300.0, 1100.0),
            (0.0, 1100.0),
            Borda,
            None
        )]]
    );
    let exata = ler(caminho(&[(Esquerda, Some(300.0)), (Cima, None)]));
    assert_eq!(
        exata,
        vec![vec![
            trecho(Esquerda, (300.0, 1100.0), (0.0, 1100.0), Curva, Some(0.0)),
            trecho(Cima, (0.0, 1100.0), (0.0, 2700.0), Borda, None),
        ]]
    );
    assert!(exata[0][0].curva.expect("curva").is_sign_positive());
    assert_eq!(
        ler(caminho(&[(Esquerda, Some(500.0)), (Cima, None)])),
        vec![vec![trecho(
            Esquerda,
            (300.0, 1100.0),
            (0.0, 1100.0),
            Passa,
            Some(-200.0)
        )]]
    );
    assert_eq!(
        ler(caminho(&[(Baixo, Some(1100.0)), (Direita, None)])),
        vec![vec![
            trecho(Baixo, (300.0, 1100.0), (300.0, 0.0), Curva, Some(0.0)),
            trecho(Direita, (300.0, 0.0), (4000.0, 0.0), Borda, None),
        ]]
    );
    assert_eq!(
        ler(caminho(&[(Direita, Some(3700.0)), (Cima, None)])),
        vec![vec![
            trecho(
                Direita,
                (300.0, 1100.0),
                (4000.0, 1100.0),
                Curva,
                Some(4000.0)
            ),
            trecho(Cima, (4000.0, 1100.0), (4000.0, 2700.0), Borda, None),
        ]]
    );
}

/// Desenha um traço reto de `criar_paredes` como o `croqui.rs` faz (tolerância 3, encaixe 15).
fn desenhar_sala(
    projeto: &mut Projeto,
    traco: &[PontoPlanta],
    onde: croqui::criar::Onde,
    croqui: &mut std::collections::BTreeSet<Id<Parede>>,
) -> Result<(), String> {
    let (feito, _) = croqui::criar::criar_paredes(
        projeto,
        traco,
        3.0,
        15.0,
        onde,
        &croqui::criar::Pincel::default(),
        croqui,
    )?;
    croqui.extend(feito.paredes.iter().copied());
    Ok(())
}

fn sala_de(x0: f64, y0: f64, w: f64, h: f64) -> Vec<PontoPlanta> {
    vec![
        PontoPlanta::novo(x0, y0),
        PontoPlanta::novo(x0 + w, y0),
        PontoPlanta::novo(x0 + w, y0 + h),
        PontoPlanta::novo(x0, y0 + h),
        PontoPlanta::novo(x0, y0),
    ]
}

#[test]
fn trocar_o_lado_pela_operacao_real_mantem_o_cano_e_a_face_lida_na_sala() {
    let (mut p, amb, nivel) = croqui::criar::projeto_novo("Lado");
    let parede = p
        .transacao("parede solta", |tx| {
            Ok(tx.inserir(Parede {
                ambiente: amb,
                nivel: Some(nivel),
                inicio: PontoPlanta::novo(0.0, 0.0),
                fim: PontoPlanta::novo(4000.0, 0.0),
                espessura: 150.0,
                altura: 2700.0,
                lado_referencia: LadoReferencia::Esquerdo,
                fase: Fase::Existente,
                etiquetas: vec![],
                material_face_esquerda: None,
                material_face_direita: None,
            }))
        })
        .expect("a parede")
        .0;
    let cano = vec![caminho_gravado(&[
        (SentidoDoCano::Cima, Some(500.0)),
        (SentidoDoCano::Inicio, Some(800.0)),
        (SentidoDoCano::Cima, None),
    ])];
    let pid = p
        .transacao("ponto", |tx| {
            Ok(tx.inserir(Ponto {
                tipo: TipoDePonto::TomadaBaixa,
                apoio: ApoioDoPonto::Parede {
                    parede,
                    posicao: 300.0,
                    lado_referencia: false,
                },
                altura: Some(1100.0),
                cano: cano.clone(),
                potencia_w: None,
                comandos: Vec::new(),
                circuito: None,
                observacao: String::new(),
                fase: Fase::Existente,
                etiquetas: vec![],
            }))
        })
        .expect("o ponto")
        .0;

    let mut croqui = std::collections::BTreeSet::new();
    croqui.insert(parede);
    let onde = croqui::criar::Onde {
        ambiente: Some(amb),
        nivel: Some(nivel),
    };
    desenhar_sala(
        &mut p,
        &sala_de(0.0, -3000.0, 4000.0, 3000.0),
        onde,
        &mut croqui,
    )
    .expect("a sala");

    assert_eq!(
        p.paredes().obter(parede).expect("a parede").lado_referencia,
        LadoReferencia::Direito,
        "a parede virou Direito"
    );
    let depois = ponto(&p, pid);
    assert!(apoio_de_parede(&depois).2, "o ponto virou true");
    assert_eq!(depois.cano, cano, "o cano gravado fica igual");

    let alvo = face_no_toque(&p, nivel, parede, PontoPlanta::novo(2000.0, -50.0))
        .expect("a sala acha a face da parede");
    let fa = face(&p, nivel, &alvo).expect("a face da sala");
    let lido = fa
        .pontos
        .iter()
        .find(|x| x.id == pid)
        .expect("a face da sala mostra o ponto")
        .cano
        .clone();
    assert_eq!(
        lido,
        vec![vec![
            TrechoNaFace {
                lado: Cima,
                comprimento: Some(500.0)
            },
            TrechoNaFace {
                lado: Esquerda,
                comprimento: Some(800.0)
            },
            TrechoNaFace {
                lado: Cima,
                comprimento: None
            },
        ]],
        "a face da sala lê cima 500, esquerda 800, cima"
    );
}

#[test]
fn emenda_mantem_a_parede_do_ponto_e_o_gravado() {
    let pedido = [
        caminho(&[(Cima, None)]),
        caminho(&[(Baixo, Some(300.0)), (Direita, Some(400.0)), (Baixo, None)]),
    ];
    // Vindo da P1 (1000) para a emenda (3425): fica na P1.
    let mut p = paredes_em_linha(LadoReferencia::Centro, LadoReferencia::Centro);
    let p1 = p.comum;
    let baixo = alvo_no(&p, (5000.0, 50.0));
    let id = ponto_na_face(&mut p, &baixo, 1000.0, Some(1100.0));
    gravar_cano(&mut p, &baixo, id, &pedido);
    let antes = gravado(&p, id);
    mover_ponto(&mut p.projeto, p.nivel, &baixo, id, 3425.0).expect("na emenda");
    assert_eq!(
        apoio_de_parede(&ponto(&p.projeto, id)).0,
        p1,
        "3425 vindo da P1 fica na P1"
    );
    assert_eq!(gravado(&p, id), antes, "gravado igual (P1 -> emenda)");
    assert_eq!(
        pf(&p, &baixo, id).cano,
        pedido.to_vec(),
        "a face lê o pedido"
    );

    // Vindo da P0 (4000) para a emenda (3425): fica na P0.
    let mut p = paredes_em_linha(LadoReferencia::Centro, LadoReferencia::Centro);
    let p0_b = p.paredes[3];
    let baixo = alvo_no(&p, (5000.0, 50.0));
    let id = ponto_na_face(&mut p, &baixo, 1000.0, Some(1100.0));
    gravar_cano(&mut p, &baixo, id, &pedido);
    mover_ponto(&mut p.projeto, p.nivel, &baixo, id, 4000.0).expect("cabe na P0");
    assert_eq!(
        apoio_de_parede(&ponto(&p.projeto, id)).0,
        p0_b,
        "4000 está na P0"
    );
    let antes = gravado(&p, id);
    mover_ponto(&mut p.projeto, p.nivel, &baixo, id, 3425.0).expect("na emenda");
    assert_eq!(
        apoio_de_parede(&ponto(&p.projeto, id)).0,
        p0_b,
        "3425 vindo da P0 fica na P0"
    );
    assert_eq!(gravado(&p, id), antes, "gravado igual (P0 -> emenda)");
    assert_eq!(
        pf(&p, &baixo, id).cano,
        pedido.to_vec(),
        "a face lê o pedido"
    );
}

#[test]
fn lista_vazia_em_ponto_sem_cano_e_a_mesma_medida() {
    let mut p = cozinha_e_corredor(&SEIS[0], 0.0, &[]);
    let alvo = alvo_no(&p, COZ);
    let id = ponto_na_face(&mut p, &alvo, 300.0, Some(1100.0));
    let antes = p.projeto.clone();
    let erro =
        definir_cano_do_ponto(&mut p.projeto, p.nivel, &alvo, id, &[]).expect_err("tem de recusar");
    assert_eq!(erro, "A tubulação já é essa.");
    assert!(p.projeto == antes, "projeto idêntico");
}

#[test]
fn inserir_com_cano_grava_os_dois_lados_e_desfazer_tira_o_ponto() {
    for caso in [&SEIS[0], &SEIS[3]] {
        let mut p = cozinha_e_corredor(caso, 0.0, &[]);
        let alvo = alvo_no(&p, COZ);
        let antes = p.projeto.clone();
        let (id, registro) = inserir_ponto_com_cano(
            &mut p.projeto,
            p.nivel,
            &alvo,
            TipoDePonto::TomadaBaixa,
            300.0,
            Canto::Esquerdo,
            Some(1100.0),
            &[caminho(&[(Cima, None)]), caminho(&[(Baixo, None)])],
        )
        .expect("o ponto com os dois caminhos grava");
        let depois = p.projeto.clone();
        assert_eq!(
            gravado(&p, id),
            vec![
                caminho_gravado(&[(SentidoDoCano::Cima, None)]),
                caminho_gravado(&[(SentidoDoCano::Baixo, None)]),
            ],
            "{caso:?}: o gravado"
        );
        assert_eq!(
            pf(&p, &alvo, id).cano,
            vec![caminho(&[(Cima, None)]), caminho(&[(Baixo, None)])],
            "{caso:?}: a face lê os dois"
        );
        um_passo(&mut p.projeto, registro, &antes, &depois);
    }
}

#[test]
fn inserir_com_cano_invalido_recusa_com_a_frase_e_nada_muda() {
    for caso in [&SEIS[0], &SEIS[3]] {
        let mut p = cozinha_e_corredor(caso, 0.0, &[]);
        let alvo = alvo_no(&p, COZ);
        let antes = p.projeto.clone();
        let erro = inserir_ponto_com_cano(
            &mut p.projeto,
            p.nivel,
            &alvo,
            TipoDePonto::TomadaBaixa,
            300.0,
            Canto::Esquerdo,
            Some(1100.0),
            &[caminho(&[(Cima, Some(0.0)), (Direita, None)])],
        )
        .expect_err("tem de recusar");
        assert_eq!(erro, "A medida da tubulação vai de 1 a 100000 mm.");
        assert!(p.projeto == antes, "{caso:?}: projeto igual");
    }
}

#[test]
fn inserir_com_cano_fora_de_ordem_grava_o_sentido_certo_nos_dois_lados_da_parede() {
    // Os caminhos entram fora de ordem ([Direita] antes de [Cima, Esquerda, Cima]) e saem na ordem de cima, baixo,
    // esquerda e direita. A cozinha (COZ) vê a parede comum com `crescente` falso; o corredor (CORR), verdadeiro.
    let caso = &SEIS[0];
    for (toque, crescente, gravado_esquerda, gravado_direita) in [
        (COZ, false, SentidoDoCano::Fim, SentidoDoCano::Inicio),
        (CORR, true, SentidoDoCano::Inicio, SentidoDoCano::Fim),
    ] {
        let mut p = cozinha_e_corredor(caso, 0.0, &[]);
        let alvo = alvo_no(&p, toque);
        let antes = p.projeto.clone();
        let (id, registro) = inserir_ponto_com_cano(
            &mut p.projeto,
            p.nivel,
            &alvo,
            TipoDePonto::TomadaBaixa,
            300.0,
            Canto::Esquerdo,
            Some(1100.0),
            &[
                caminho(&[(Direita, None)]),
                caminho(&[(Cima, Some(500.0)), (Esquerda, Some(200.0)), (Cima, None)]),
            ],
        )
        .expect("o ponto com os dois caminhos fora de ordem grava");
        let depois = p.projeto.clone();
        let parede = parede_da(
            &face(&p.projeto, p.nivel, &alvo).expect("a face existe"),
            p.comum,
        );
        assert_eq!(
            parede.crescente, crescente,
            "{toque:?}: o crescente da parede nesta face"
        );
        assert_eq!(
            gravado(&p, id),
            vec![
                caminho_gravado(&[
                    (SentidoDoCano::Cima, Some(500.0)),
                    (gravado_esquerda, Some(200.0)),
                    (SentidoDoCano::Cima, None),
                ]),
                caminho_gravado(&[(gravado_direita, None)]),
            ],
            "{toque:?}: o gravado sai na ordem de cima, baixo, esquerda e direita, com o sentido da parede"
        );
        assert_eq!(
            pf(&p, &alvo, id).cano,
            vec![
                caminho(&[(Cima, Some(500.0)), (Esquerda, Some(200.0)), (Cima, None)]),
                caminho(&[(Direita, None)]),
            ],
            "{toque:?}: a face lê os lados como foram pedidos"
        );
        um_passo(&mut p.projeto, registro, &antes, &depois);
    }
}

// ---------------------------------------------------------------------------------------------
// E1b: apagar um ponto ligado por eletroduto leva o eletroduto, e o inverso devolve o projeto.

#[test]
fn apagar_ponto_ligado_leva_o_eletroduto_e_o_inverso_devolve_o_projeto() {
    let mut p = cozinha_e_corredor(&SEIS[0], 0.0, &[]);
    let alvo = alvo_no(&p, COZ);
    let (a, _) = inserir_ponto(
        &mut p.projeto,
        p.nivel,
        &alvo,
        TipoDePonto::TomadaBaixa,
        300.0,
        None,
    )
    .expect("colocar o primeiro ponto");
    let (b, _) = inserir_ponto(
        &mut p.projeto,
        p.nivel,
        &alvo,
        TipoDePonto::TomadaMedia,
        900.0,
        None,
    )
    .expect("colocar o segundo ponto");
    p.projeto
        .transacao("ligar", |tx| {
            tx.inserir(modelo::Eletroduto {
                a,
                b,
                percurso: modelo::PercursoDoEletroduto::Teto,
                flecha: 0.0,
                estado: modelo::EstadoDoEletroduto::Sugerido,
            });
            Ok::<_, modelo::Erro>(())
        })
        .expect("ligar os dois pontos");
    let antes = p.projeto.clone();
    let registro = apagar_ponto(&mut p.projeto, a).expect("apaga o ponto ligado");
    assert!(!p.projeto.pontos().contem(a));
    assert!(
        p.projeto.eletrodutos().is_empty(),
        "o eletroduto sai com o ponto"
    );
    p.projeto
        .aplicar(&registro.inverso())
        .expect("o inverso aplica");
    assert!(p.projeto == antes, "o inverso devolve o projeto igual");
}

/// Apagar a parede pelo `itens::apagar` (o caminho do iPad), com o ponto dela ligado a um ponto de
/// piso de um cômodo. O cômodo que tem piso, forro ou ponto não sai com a parede: fica como estava,
/// com aviso (regra do `plano_do_grupo`). O ponto da parede e o eletroduto saem; o inverso devolve
/// o projeto igual.
#[test]
fn apagar_parede_com_ponto_ligado_a_piso_de_comodo_fica_o_comodo_com_aviso() {
    let mut p = modelo::Projeto::novo("apagar parede");
    let ((sul, comodo, ponto_parede, ponto_piso), _) = p
        .transacao("sala", |tx| {
            let nivel = tx.inserir(modelo::Nivel {
                nome: "Térreo".to_owned(),
                elevacao: 0.0,
                pe_direito: 2700.0,
                ordem: 0,
                etiquetas: vec![],
            });
            let amb = tx.inserir(modelo::Ambiente {
                nome: "Sala".to_owned(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: Some(nivel),
                etiquetas: vec![],
                codigo: 1,
            });
            let parede = |a: (f64, f64), b: (f64, f64)| modelo::Parede {
                ambiente: amb,
                nivel: None,
                inicio: PontoPlanta::novo(a.0, a.1),
                fim: PontoPlanta::novo(b.0, b.1),
                espessura: 150.0,
                altura: 2700.0,
                lado_referencia: LadoReferencia::Centro,
                fase: Fase::Existente,
                etiquetas: vec![],
                material_face_esquerda: None,
                material_face_direita: None,
            };
            let sul = tx.inserir(parede((0.0, 0.0), (4000.0, 0.0)));
            tx.inserir(parede((4000.0, 0.0), (4000.0, 3000.0)));
            tx.inserir(parede((4000.0, 3000.0), (0.0, 3000.0)));
            tx.inserir(parede((0.0, 3000.0), (0.0, 0.0)));
            // O cômodo leva o contorno que o programa detecta nas paredes (a face interna): só ele é
            // afetado quando a parede some.
            let contorno_da_sala = tx
                .projeto()
                .detectar_contornos_de_ambiente(amb)
                .into_iter()
                .next()
                .expect("a sala tem contorno");
            let comodo = tx.inserir(modelo::Comodo {
                nome: "Sala".to_owned(),
                nivel,
                ambiente: Some(amb),
                contorno: contorno_da_sala,
                pe_direito: None,
                etiquetas: vec![],
                medidas_travadas: Vec::new(),
            });
            let ponto_parede = tx.inserir(modelo::Ponto {
                tipo: TipoDePonto::LuzDeParede,
                apoio: ApoioDoPonto::Parede {
                    parede: sul,
                    posicao: 1000.0,
                    lado_referencia: true,
                },
                altura: Some(1200.0),
                cano: Vec::new(),
                potencia_w: None,
                comandos: Vec::new(),
                circuito: None,
                observacao: String::new(),
                fase: Fase::Existente,
                etiquetas: vec![],
            });
            let ponto_piso = tx.inserir(modelo::Ponto {
                tipo: TipoDePonto::TomadaBaixa,
                apoio: ApoioDoPonto::Piso {
                    comodo,
                    ponto: PontoPlanta::novo(2000.0, 1500.0),
                },
                altura: None,
                cano: Vec::new(),
                potencia_w: None,
                comandos: Vec::new(),
                circuito: None,
                observacao: String::new(),
                fase: Fase::Existente,
                etiquetas: vec![],
            });
            tx.inserir(modelo::Eletroduto {
                a: ponto_parede,
                b: ponto_piso,
                percurso: modelo::PercursoDoEletroduto::Teto,
                flecha: 0.0,
                estado: modelo::EstadoDoEletroduto::Sugerido,
            });
            Ok::<_, modelo::Erro>((sul, comodo, ponto_parede, ponto_piso))
        })
        .unwrap();
    let antes = p.clone();
    let (apagado, registro) =
        croqui::itens::apagar(&mut p, croqui::itens::Item::Parede(sul)).expect("apaga a parede");
    assert!(!p.paredes().contem(sul));
    assert!(
        p.comodos().contem(comodo),
        "o cômodo com ponto no piso fica"
    );
    assert!(
        p.pontos().contem(ponto_piso),
        "o ponto de piso do cômodo que fica também fica"
    );
    assert!(
        !p.pontos().contem(ponto_parede),
        "o ponto da parede apagada sai"
    );
    assert!(
        p.eletrodutos().is_empty(),
        "o eletroduto sai junto com o ponto da parede"
    );
    assert!(
        apagado
            .avisos
            .iter()
            .any(|a| a.contains("ficou como estava")),
        "avisa que o cômodo ficou como estava: {:?}",
        apagado.avisos
    );
    p.aplicar(&registro.inverso()).expect("o inverso aplica");
    assert!(p == antes, "o inverso devolve o projeto igual");
}
