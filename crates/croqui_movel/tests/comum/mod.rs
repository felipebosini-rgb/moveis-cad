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
use modelo::{ItemFerragem, Medida, RegraFuracao};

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
