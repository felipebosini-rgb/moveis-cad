//! Cena comum aos testes do `croqui_movel` (`criar.rs`, `lugar.rs`, `igual_ao_windows.rs` e
//! `ate_o_corte.rs`): a sala interna de x 0..4000 e y 0..3000, com as quatro paredes de 150 mm, lado
//! Centro, eixos em x = −75 e 4075 (ou o `x` dado), y = −75 e 3075, altura 2700.

#![allow(dead_code)]

use catalogo::CatalogoDaEmpresa;
use chapas::geometria::caixa_envolvente;
use croqui::elevacao::{Face, face, face_no_toque};
use croqui_movel::Retangulo;
use modelo::{
    Ambiente, Comodo, Fase, Id, LadoReferencia, Movel, Nivel, Parede, PontoPlanta, Projeto,
};
use modelo::{
    Chapa, Fitas, ItemFerragem, Medida, Origem, Papel, RegraFuracao, Transformacao, Veio,
};

pub const TOL: f64 = 1e-3;

pub fn perto(a: f64, b: f64) -> bool {
    (a - b).abs() < TOL
}

pub fn parede(amb: Id<Ambiente>, a: (f64, f64), b: (f64, f64)) -> Parede {
    Parede {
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
    }
}

/// De qual ambiente é o cômodo da sala: o da parede, um outro, ou nenhum.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ComodoDe {
    Sala,
    Outro,
    Nenhum,
}

pub struct Cena {
    pub projeto: Projeto,
    pub amb: Id<Ambiente>,
    pub nivel: Id<Nivel>,
    /// A parede de baixo (y = 0 por dentro), de oeste para leste.
    pub baixo: Id<Parede>,
    /// A parede de cima (y = 3000 por dentro).
    pub cima: Id<Parede>,
}

pub fn cena(elevacao: f64) -> Cena {
    cena_com(elevacao, ComodoDe::Sala)
}

pub fn cena_com(elevacao: f64, comodo: ComodoDe) -> Cena {
    sala(elevacao, comodo, 4075.0)
}

/// A sala com o eixo da parede da direita em `x_direita` (o interior vai até `x_direita − 75`).
pub fn sala(elevacao: f64, comodo: ComodoDe, x_direita: f64) -> Cena {
    let mut projeto = Projeto::novo("teste");
    let ((nivel, amb, baixo, cima), _) = projeto
        .transacao("montar", |tx| {
            let nivel = tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao,
                pe_direito: 2700.0,
                ordem: 0,
                etiquetas: vec![],
            });
            let amb = tx.inserir(Ambiente {
                codigo: 0,
                nome: "Sala".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: Some(nivel),
                etiquetas: vec![],
            });
            let baixo = tx.inserir(parede(amb, (-75.0, -75.0), (x_direita, -75.0)));
            tx.inserir(parede(amb, (x_direita, -75.0), (x_direita, 3075.0)));
            let cima = tx.inserir(parede(amb, (x_direita, 3075.0), (-75.0, 3075.0)));
            tx.inserir(parede(amb, (-75.0, 3075.0), (-75.0, -75.0)));
            Ok((nivel, amb, baixo, cima))
        })
        .expect("cena");
    let contorno = projeto.detectar_contornos_de_ambiente(amb);
    projeto
        .transacao("cômodo", |tx| {
            let ambiente = match comodo {
                ComodoDe::Sala => Some(amb),
                ComodoDe::Outro => Some(tx.inserir(Ambiente {
                    codigo: 1,
                    nome: "Outro".into(),
                    pe_direito: 2700.0,
                    ordem: 1,
                    nivel: Some(nivel),
                    etiquetas: vec![],
                })),
                ComodoDe::Nenhum => None,
            };
            Ok(tx.inserir(Comodo {
                nome: "Sala".into(),
                nivel,
                ambiente,
                contorno: contorno[0].clone(),
                pe_direito: None,
                etiquetas: vec![],
                medidas_travadas: vec![],
            }))
        })
        .expect("cômodo");
    Cena {
        projeto,
        amb,
        nivel,
        baixo,
        cima,
    }
}

/// A face de frente de `p`, vista pelo toque em `(x, y)`.
pub fn face_de(c: &Cena, p: Id<Parede>, x: f64, y: f64) -> Face {
    let alvo = face_no_toque(&c.projeto, c.nivel, p, PontoPlanta::novo(x, y)).expect("toque");
    face(&c.projeto, c.nivel, &alvo).expect("face")
}

pub fn ret(x0: f64, x1: f64, z0: f64, z1: f64) -> Retangulo {
    Retangulo { x0, x1, z0, z1 }
}

/// Os cantos de todas as chapas do móvel, no mundo (a posição do móvel já aplicada).
pub fn cantos_no_mundo(projeto: &Projeto, movel: Id<Movel>) -> Vec<[f64; 3]> {
    let m = projeto.obter(movel).expect("móvel");
    let mut v = Vec::new();
    for (_, ch) in projeto.chapas_do_movel(movel) {
        let b = caixa_envolvente(ch).expect("caixa da chapa");
        for x in [b.min[0].mm(), b.max[0].mm()] {
            for y in [b.min[1].mm(), b.max[1].mm()] {
                for z in [b.min[2].mm(), b.max[2].mm()] {
                    v.push(m.posicao.aplicar([x, y, z]));
                }
            }
        }
    }
    v
}

/// A caixa das chapas do móvel no mundo: `[xmin, xmax, ymin, ymax, zmin, zmax]`.
pub fn caixa_no_mundo(projeto: &Projeto, movel: Id<Movel>) -> [f64; 6] {
    let mut b = [
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
    ];
    for p in cantos_no_mundo(projeto, movel) {
        for k in 0..3 {
            b[2 * k] = b[2 * k].min(p[k]);
            b[2 * k + 1] = b[2 * k + 1].max(p[k]);
        }
    }
    b
}

/// Um material de chapa de 2750 x 1850 mm, para o catálogo dos testes.
pub fn chapa(codigo: &str, nome: &str, espessura_mm: i32, veio: bool) -> modelo::Material {
    modelo::Material {
        nome: nome.into(),
        codigo: codigo.into(),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: modelo::TipoMaterial::Chapa {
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

pub fn fita(codigo: &str) -> modelo::Material {
    modelo::Material {
        nome: "Fita branca".into(),
        codigo: codigo.into(),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: modelo::TipoMaterial::Fita {
            largura: Medida::de_decimos(220),
            espessura: Medida::de_um(450),
            combina_com: None,
        },
        cor: None,
        textura: None,
        aparencia: None,
    }
}

pub fn item(codigo: &str, regra: RegraFuracao) -> ItemFerragem {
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

/// O catálogo da empresa dos testes de `igual_ao_windows.rs` e `ate_o_corte.rs`, igual ao de
/// `crates/editor/tests/encaixe.rs`.
pub fn catalogo() -> CatalogoDaEmpresa {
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

/// Anda com as pontas das paredes que estão em `y = de` para `y = para`: a parede de baixo e as
/// pontas das vizinhas (as duas paredes laterais). Imita `mover_parede_de_baixo` de `criar.rs`.
pub fn mover_linha_y(projeto: &mut Projeto, de: f64, para: f64) {
    let ids: Vec<Id<Parede>> = projeto.paredes().iter().map(|(id, _)| id).collect();
    projeto
        .transacao("mover a parede", |tx| {
            for id in ids {
                tx.alterar(id, |p: &mut Parede| {
                    if p.inicio.y == de {
                        p.inicio.y = para;
                    }
                    if p.fim.y == de {
                        p.fim.y = para;
                    }
                })?;
            }
            Ok(())
        })
        .expect("mover a parede");
}

/// Como `mover_linha_y`, para as pontas que estão em `x = de`.
pub fn mover_linha_x(projeto: &mut Projeto, de: f64, para: f64) {
    let ids: Vec<Id<Parede>> = projeto.paredes().iter().map(|(id, _)| id).collect();
    projeto
        .transacao("mover a parede", |tx| {
            for id in ids {
                tx.alterar(id, |p: &mut Parede| {
                    if p.inicio.x == de {
                        p.inicio.x = para;
                    }
                    if p.fim.x == de {
                        p.fim.x = para;
                    }
                })?;
            }
            Ok(())
        })
        .expect("mover a parede");
}

/// Uma planta de teste: o projeto, o nível e as paredes na ordem dada.
pub struct Planta {
    pub projeto: Projeto,
    pub nivel: Id<Nivel>,
    pub paredes: Vec<Id<Parede>>,
}

/// Um nível (elevação 0, pé-direito 2700), um ambiente com as paredes dadas `(início, fim, lado,
/// espessura)` e um cômodo por contorno detectado. Copiado de `lugar.rs`.
pub fn planta(paredes: &[(PontoPlanta, PontoPlanta, LadoReferencia, f64)]) -> Planta {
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
                    elevacao: 0.0,
                    pe_direito: 2700.0,
                    ordem: 0,
                    etiquetas: vec![],
                },
            )?;
            tx.inserir_com_id(
                ambiente,
                Ambiente {
                    codigo: 0,
                    nome: "Sala".into(),
                    pe_direito: 2700.0,
                    ordem: 0,
                    nivel: Some(nivel),
                    etiquetas: vec![],
                },
            )?;
            for (a, b, lado, espessura) in paredes {
                ids.push(tx.inserir(Parede {
                    ambiente,
                    nivel: None,
                    inicio: *a,
                    fim: *b,
                    espessura: *espessura,
                    altura: 2700.0,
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
        .transacao("cômodos", |tx| {
            for c in contornos.iter() {
                tx.inserir(Comodo {
                    nome: "Cômodo".into(),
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
        paredes: ids,
    }
}

/// Sentido da parede de baixo: de oeste para leste, ou de leste para oeste.
#[derive(Clone, Copy, Debug)]
pub enum Sentido {
    OesteLeste,
    LesteOeste,
}

/// Gira `(x, y)` em `graus` em torno da origem.
pub fn girar(x: f64, y: f64, graus: f64) -> (f64, f64) {
    let (s, c) = graus.to_radians().sin_cos();
    (x * c - y * s, x * s + y * c)
}

/// `girar` como ponto de planta.
pub fn pt(x: f64, y: f64, graus: f64) -> PontoPlanta {
    let (a, b) = girar(x, y, graus);
    PontoPlanta::novo(a, b)
}

/// Onde fica o eixo da parede de baixo para a face de dentro ficar em y = 0 (copiado de `lugar.rs`).
fn eixo_de_baixo(sentido: Sentido, lado: LadoReferencia) -> f64 {
    match (sentido, lado) {
        (_, LadoReferencia::Centro) => -75.0,
        (Sentido::OesteLeste, LadoReferencia::Esquerdo) => 0.0,
        (Sentido::OesteLeste, LadoReferencia::Direito) => -150.0,
        (Sentido::LesteOeste, LadoReferencia::Esquerdo) => -150.0,
        (Sentido::LesteOeste, LadoReferencia::Direito) => 0.0,
    }
}

/// A sala de `comum` com a parede de baixo do caso (sentido e lado), girada `graus`. Com
/// `corredor`, o corredor embaixo (y −1350..−150). A parede de baixo é a última da lista, e com
/// corredor é `paredes[4]`; sem, `paredes[3]`. Copiado de `lugar.rs`.
pub fn sala_girada(sentido: Sentido, lado: LadoReferencia, graus: f64, corredor: bool) -> Planta {
    let g = |x: f64, y: f64| pt(x, y, graus);
    let c = LadoReferencia::Centro;
    let e = eixo_de_baixo(sentido, lado);
    let base_y = if corredor { -1425.0 } else { e };
    let mut paredes = vec![
        (g(-75.0, base_y), g(-75.0, 3075.0), c, 150.0),
        (g(4075.0, base_y), g(4075.0, 3075.0), c, 150.0),
        (g(-75.0, 3075.0), g(4075.0, 3075.0), c, 150.0),
    ];
    if corredor {
        paredes.push((g(-75.0, -1425.0), g(4075.0, -1425.0), c, 150.0));
    }
    let (a, b) = match sentido {
        Sentido::OesteLeste => (g(-75.0, e), g(4075.0, e)),
        Sentido::LesteOeste => (g(4075.0, e), g(-75.0, e)),
    };
    paredes.push((a, b, lado, 150.0));
    planta(&paredes)
}

/// O pedido de inserção do editor para o ponto de partida, sem larguras (o de fábrica), com os
/// materiais e as ferragens do `catalogo()` dos testes.
pub fn pedido_de_partida(partida: editor::PontoDePartida) -> editor::PedidoDeInsercao {
    editor::PedidoDeInsercao {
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

/// Um móvel livre (sem receita) de dois tampos de 800 x 560 x 18 mm, na parede de baixo da `cena`.
/// O de baixo fica no piso (z 0 a 18) e o de cima a 852 (topo a 870). A origem é a frente esquerda,
/// em x 3500 e y 560, com o móvel girado 180° em torno de z: de pé e de costas para a parede, como
/// um balcão. Contas à mão: distância 500 (4000 − 3500), largura 800, altura 870, profundidade 560,
/// afastamento 0 (a frente em y 560 e a traseira na parede, y 0).
pub fn movel_livre(c: &mut Cena) -> Id<Movel> {
    let (amb, baixo) = (c.amb, c.baixo);
    let mm = |v: f64| Medida::de_mm(v).expect("mm");
    let (id, _) = c
        .projeto
        .transacao("móvel livre", |tx| {
            let material = tx.inserir(chapa("MDF-B18", "MDF Branco 18", 18, false));
            let movel = tx.inserir_movel(Movel {
                ambiente: amb,
                nome: "Livre".into(),
                posicao: Transformacao {
                    translacao: [3500.0, 560.0, 0.0],
                    rotacao: [[-1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, 1.0]],
                },
                receita: None,
                ajustes: vec![],
                encostado_em: Some(baixo),
                etiquetas: vec![],
                numero: 0,
                proximo_numero_peca: 1,
                bancada: None,
            });
            for z in [0.0, 852.0] {
                tx.inserir(Chapa {
                    numero: 0,
                    movel,
                    nome: None,
                    origem: Origem::Manual,
                    papel: Papel::Tampo,
                    comprimento: mm(800.0),
                    largura: mm(560.0),
                    espessura: mm(18.0),
                    material,
                    veio: Veio::Indiferente,
                    fitas: Fitas::default(),
                    usinagens: vec![],
                    posicao: Transformacao {
                        translacao: [0.0, 0.0, z],
                        ..Transformacao::identidade()
                    },
                    etiquetas: vec![],
                });
            }
            Ok(movel)
        })
        .expect("móvel livre");
    id
}

/// Um balcão em L do editor (o ponto de partida `BalcaoEmL`, com as chapas dele), de costas para a
/// parede de baixo da `cena`, com a origem em x 3500 e y 560 (distância 500 do canto esquerdo) e o
/// móvel girado 180° em torno de z, como `movel_livre`. De onde vêm os números (receita do editor,
/// lidas com a receita e as chapas dela): trecho A de 1500 de largura, 560 de profundidade e 720 de
/// altura, com pés de 100, ao longo da parede; trecho B de 1000 de largura, 560 de profundidade,
/// saindo do lado direito de quem olha para a frente, com a régua do canto de 50 (B vai até 1050 à
/// frente de A). Contas à mão: largura 1500 (só o A passa da régua); profundidade 560 + 1050 = 1610;
/// altura 820 (do piso, com os pés, ao topo); afastamento 0 (a traseira de A encosta na parede).
pub fn balcao_em_l(c: &mut Cena) -> Id<Movel> {
    let mut s = editor::Sessao::com_projeto(c.projeto.clone());
    let id = s
        .inserir_movel_de_partida(
            &pedido_de_partida(editor::PontoDePartida::BalcaoEmL),
            &catalogo(),
        )
        .expect("o editor insere o balcão em L");
    c.projeto = s.projeto().clone();
    let baixo = c.baixo;
    c.projeto
        .transacao("balcão em L de costas para a parede", |tx| {
            tx.alterar(id, |m: &mut Movel| {
                m.posicao = Transformacao {
                    translacao: [3500.0, 560.0, 0.0],
                    rotacao: [[-1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, 1.0]],
                };
                m.encostado_em = Some(baixo);
            })?;
            Ok(())
        })
        .expect("o balcão em L fica na parede");
    id
}
