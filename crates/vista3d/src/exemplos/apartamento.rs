//! O apartamento de teste: a cena **pesada** do PR 4 (simplificação de malhas, recorte pela visão,
//! 50 luzes e modo de compatibilidade).
//!
//! Medidas em mm, Z para cima. O apartamento ocupa `[0, 10000] × [0, 7000] × [0, 2700]`:
//!
//! - **sala e cozinha** (`x` de 0 a 6000), com a janela de 3 m na parede esquerda (a mesma
//!   orientação da cozinha de teste: o norte do projeto é 90°, o sol entra por ela), sofá, mesa de
//!   centro, estante, mesa de jantar com 4 cadeiras e a bancada da cozinha na parede do fundo;
//! - **dois quartos** (`x` de 6000 a 10000), um em cada metade de `y`, com cama, criados e armário;
//!   a porta da sala para os quartos fica em `y` de 3000 a 3900 e a dos quartos entre si em
//!   `x` de 7500 a 8400.
//!
//! A mobília são **chapas** (`ReferenciaObjeto::Chapa`, ~80 caixas, o ambiente incluído): nunca ganham níveis. As
//! **decorações** são 12 superfícies orgânicas (esculturas e vasos importados fictícios: esfera
//! deformada por ondas de várias frequências, malha indexada e fechada) que dividem entre si
//! `triangulos_de_decoracao` triângulos: o PR 4 pede ~2 milhões; [`apartamento_de_teste`] usa
//! [`TRIANGULOS_DO_APARTAMENTO`] (1,92 milhão), o que deixa a cena inteira em ~2,0 milhões de
//! triângulos e o buffer de vértices (108 B por triângulo, sem índice) em ~215 MB, abaixo do limite de
//! 256 MiB de um buffer nos limites "downlevel" do Slint. Mais que ~2,4 milhões de triângulos numa
//! cena não cabe num buffer só (o programa precisaria repartir a malha em blocos; fica pendente).
//!
//! As **50 luzes** ([`luzes_do_apartamento`]): 40 spots de teto em grade (4 deles com sombra) e 10
//! lâmpadas pontuais (abajures e luminárias).

use modelo::{Id, Transformacao};

use crate::camera::CameraVista;
use crate::cena::{
    Aparencia, CenaVista, IdAparencia, MalhaMundo, PapelIa, ReferenciaObjeto, TipoIa,
};
use crate::matematica::V3;
use crate::realista::sol::{Data, LocalEHora, OpcoesSol, OrigemDoSol};
use crate::realista::{Luz, OpcoesRealista, QualidadeRealista};

/// Largura (X), profundidade (Y) e pé-direito (Z) do apartamento, em mm.
pub const LARGURA_DO_APARTAMENTO_MM: f64 = 10_000.0;
pub const PROFUNDIDADE_DO_APARTAMENTO_MM: f64 = 7_000.0;
pub const ALTURA_DO_APARTAMENTO_MM: f64 = 2_700.0;
/// Quantas decorações pesadas a cena tem.
pub const DECORACOES_DO_APARTAMENTO: usize = 12;
/// Triângulos de decoração da cena padrão (soma das 12 decorações).
pub const TRIANGULOS_DO_APARTAMENTO: usize = 1_920_000;
/// Quantas luzes [`luzes_do_apartamento`] devolve.
pub const LUZES_DO_APARTAMENTO: usize = 50;

/// Esfera de raio `raio` deformada por ondas de baixa, média e alta frequência (de 12 % do raio a
/// 1 %), malha indexada e fechada com `aneis × 2·aneis` quadriláteros. `semente` desloca as fases:
/// duas decorações com sementes diferentes não são cópias uma da outra (o cache de níveis é por
/// conteúdo, e o teste da bancada não pode contar com um acerto de cache que a vida real não dá).
fn superficie_organica(
    centro: V3,
    raio: f64,
    aneis: u32,
    semente: u32,
    cor: [u8; 4],
    aparencia: IdAparencia,
) -> MalhaMundo {
    let aneis = aneis.max(3);
    let setores = aneis * 2;
    let s = f64::from(semente);
    let r_em = |teta: f64, fi: f64| {
        raio * (1.0
            + 0.12 * (3.0 * teta + 0.7 * s).sin() * (2.0 * fi + 0.3 * s).cos()
            + 0.05 * (7.0 * teta + 1.3 * s).sin() * (5.0 * fi).sin()
            + 0.02 * (19.0 * teta + 0.2 * s).sin() * (23.0 * fi + 0.9 * s).cos()
            + 0.01 * (47.0 * teta).sin() * (41.0 * fi + s).sin())
    };
    let ponto = |teta: f64, fi: f64| {
        let r = r_em(teta, fi);
        [
            centro[0] + r * teta.sin() * fi.cos(),
            centro[1] + r * teta.sin() * fi.sin(),
            centro[2] + r * teta.cos(),
        ]
    };
    let mut m = MalhaMundo::default();
    m.posicoes.reserve((2 + (aneis - 1) * setores) as usize);
    m.posicoes.push(ponto(0.0, 0.0));
    for i in 1..aneis {
        let teta = std::f64::consts::PI * f64::from(i) / f64::from(aneis);
        for j in 0..setores {
            let fi = std::f64::consts::TAU * f64::from(j) / f64::from(setores);
            m.posicoes.push(ponto(teta, fi));
        }
    }
    m.posicoes.push(ponto(std::f64::consts::PI, 0.0));
    let sul = (m.posicoes.len() - 1) as u32;
    let v = |i: u32, j: u32| 1 + (i - 1) * setores + (j % setores);
    m.triangulos.reserve((2 * setores * (aneis - 1)) as usize);
    for j in 0..setores {
        m.triangulos.push([0, v(1, j), v(1, j + 1)]);
    }
    for i in 1..aneis - 1 {
        for j in 0..setores {
            m.triangulos.push([v(i, j), v(i + 1, j), v(i + 1, j + 1)]);
            m.triangulos.push([v(i, j), v(i + 1, j + 1), v(i, j + 1)]);
        }
    }
    for j in 0..setores {
        m.triangulos
            .push([sul, v(aneis - 1, j + 1), v(aneis - 1, j)]);
    }
    m.cores = vec![cor; m.triangulos.len()];
    m.aparencias = vec![aparencia; m.triangulos.len()];
    m
}

/// O número de anéis que dá cerca de `triangulos` triângulos (`4·aneis²` aproximadamente).
fn aneis_para(triangulos: usize) -> u32 {
    ((triangulos as f64 / 4.0).sqrt().round() as u32).max(3)
}

struct Montagem {
    cena: CenaVista,
    madeira: IdAparencia,
    tecido: IdAparencia,
    bancada: IdAparencia,
    cor_de: Vec<IdAparencia>,
}

impl Montagem {
    /// Caixa do móvel (chapa), de `mn` a `mx` em mm.
    fn chapa(&mut self, nome: &str, mn: V3, mx: V3, material: IdAparencia) -> u32 {
        let cor = self
            .cena
            .aparencia(material)
            .map_or([200, 200, 200, 255], |a| a.cor_base);
        let t = Transformacao::translacao(mn[0], mn[1], mn[2]);
        let malha =
            MalhaMundo::caixa_orientada(&t, mx[0] - mn[0], mx[1] - mn[1], mx[2] - mn[2], cor)
                .com_aparencia(material);
        self.cena.adicionar(
            ReferenciaObjeto::Chapa {
                chapa: Id::novo(),
                movel: Id::novo(),
            },
            nome.to_string(),
            malha,
        )
    }

    /// Caixa do ambiente (parede, piso, teto): decoração do ambiente, nunca simplificada porque
    /// tem 12 triângulos.
    fn ambiente(&mut self, nome: &str, mn: V3, mx: V3, material: IdAparencia) {
        let id = self.chapa(nome, mn, mx, material);
        self.cena.definir_papel(
            id,
            PapelIa {
                grupo: nome.to_string(),
                tipo: TipoIa::Ambiente,
            },
        );
    }
}

/// O apartamento de teste com [`TRIANGULOS_DO_APARTAMENTO`] triângulos de decoração.
pub fn apartamento_de_teste() -> CenaVista {
    apartamento_com(TRIANGULOS_DO_APARTAMENTO)
}

/// O apartamento com `triangulos_de_decoracao` triângulos no total, repartidos igualmente pelas
/// [`DECORACOES_DO_APARTAMENTO`] decorações (os testes usam poucos mil por decoração).
pub fn apartamento_com(triangulos_de_decoracao: usize) -> CenaVista {
    let mut cena = CenaVista::vazia();
    let mut ap = |nome: &str, cor: [u8; 3], rug: f32, met: f32| {
        cena.adicionar_aparencia(Aparencia::opaca(nome, cor, rug, met))
    };
    let parede = ap("Parede", [238, 234, 226], 0.9, 0.0);
    let piso = ap("Piso", [196, 170, 138], 0.5, 0.0);
    let madeira = ap("Madeira", [150, 108, 70], 0.55, 0.0);
    let tecido = ap("Tecido", [96, 112, 138], 0.9, 0.0);
    let bancada = ap("Bancada", [58, 58, 62], 0.3, 0.0);
    // Uma cor por decoração.
    let paleta: [[u8; 3]; DECORACOES_DO_APARTAMENTO] = [
        [196, 74, 58],
        [74, 130, 96],
        [210, 178, 84],
        [92, 98, 176],
        [176, 120, 168],
        [120, 170, 190],
        [206, 140, 90],
        [140, 140, 150],
        [90, 150, 70],
        [220, 120, 130],
        [70, 90, 100],
        [180, 90, 50],
    ];
    let cor_de: Vec<IdAparencia> = paleta
        .iter()
        .enumerate()
        .map(|(i, c)| ap(&format!("Decoração {}", i + 1), *c, 0.45, 0.0))
        .collect();
    let mut m = Montagem {
        cena,
        madeira,
        tecido,
        bancada,
        cor_de,
    };
    let (l, p, h) = (
        LARGURA_DO_APARTAMENTO_MM,
        PROFUNDIDADE_DO_APARTAMENTO_MM,
        ALTURA_DO_APARTAMENTO_MM,
    );
    let e = 100.0;

    // ---------- ambiente ----------
    m.ambiente("Piso", [0.0, 0.0, -50.0], [l, p, 0.0], piso);
    m.ambiente("Teto", [0.0, 0.0, h], [l, p, h + 50.0], parede);
    m.ambiente("Parede da frente", [0.0, -e, 0.0], [l, 0.0, h], parede);
    m.ambiente("Parede do fundo", [0.0, p, 0.0], [l, p + e, h], parede);
    m.ambiente("Parede direita", [l, 0.0, 0.0], [l + e, p, h], parede);
    // Parede esquerda com a janela de y 1500 a 4500, z 900 a 2400.
    m.ambiente(
        "Parede esquerda 1",
        [-e, 0.0, 0.0],
        [0.0, 1500.0, h],
        parede,
    );
    m.ambiente("Parede esquerda 2", [-e, 4500.0, 0.0], [0.0, p, h], parede);
    m.ambiente(
        "Parede esquerda 3",
        [-e, 1500.0, 0.0],
        [0.0, 4500.0, 900.0],
        parede,
    );
    m.ambiente(
        "Parede esquerda 4",
        [-e, 1500.0, 2400.0],
        [0.0, 4500.0, h],
        parede,
    );
    // Divisória sala/quartos (x = 6000) com a porta em y de 3000 a 3900, z até 2100.
    m.ambiente(
        "Divisória 1",
        [6000.0, 0.0, 0.0],
        [6000.0 + e, 3000.0, h],
        parede,
    );
    m.ambiente(
        "Divisória 2",
        [6000.0, 3900.0, 0.0],
        [6000.0 + e, p, h],
        parede,
    );
    m.ambiente(
        "Divisória 3",
        [6000.0, 3000.0, 2100.0],
        [6000.0 + e, 3900.0, h],
        parede,
    );
    // Divisória entre os quartos (y = 3500), porta em x de 7500 a 8400.
    m.ambiente(
        "Divisória 4",
        [6000.0 + e, 3500.0, 0.0],
        [7500.0, 3500.0 + e, h],
        parede,
    );
    m.ambiente(
        "Divisória 5",
        [8400.0, 3500.0, 0.0],
        [l, 3500.0 + e, h],
        parede,
    );
    m.ambiente(
        "Divisória 6",
        [7500.0, 3500.0, 2100.0],
        [8400.0, 3500.0 + e, h],
        parede,
    );

    // ---------- sala ----------
    let (madeira, tecido, bancada) = (m.madeira, m.tecido, m.bancada);
    // Sofá: assento, encosto e dois braços.
    m.chapa(
        "Sofá assento",
        [1200.0, 400.0, 0.0],
        [3200.0, 1300.0, 420.0],
        tecido,
    );
    m.chapa(
        "Sofá encosto",
        [1200.0, 250.0, 420.0],
        [3200.0, 450.0, 900.0],
        tecido,
    );
    m.chapa(
        "Sofá braço 1",
        [1100.0, 250.0, 0.0],
        [1200.0, 1300.0, 650.0],
        tecido,
    );
    m.chapa(
        "Sofá braço 2",
        [3200.0, 250.0, 0.0],
        [3300.0, 1300.0, 650.0],
        tecido,
    );
    // Mesa de centro, tapete (fino) e estante com TV na parede da divisória.
    m.chapa(
        "Mesa de centro",
        [1700.0, 1900.0, 0.0],
        [2700.0, 2500.0, 400.0],
        madeira,
    );
    m.chapa(
        "Tapete",
        [1000.0, 1700.0, 0.0],
        [3400.0, 2900.0, 12.0],
        tecido,
    );
    m.chapa(
        "Rack",
        [5500.0, 1500.0, 0.0],
        [5950.0, 3000.0, 500.0],
        madeira,
    );
    m.chapa(
        "TV",
        [5900.0, 1700.0, 700.0],
        [5950.0, 2800.0, 1400.0],
        bancada,
    );
    // Estante alta.
    for k in 0..5 {
        let z = 300.0 + 400.0 * f64::from(k);
        m.chapa(
            &format!("Estante prateleira {}", k + 1),
            [300.0, 5200.0, z],
            [1500.0, 5500.0, z + 20.0],
            madeira,
        );
    }
    m.chapa(
        "Estante lateral 1",
        [300.0, 5200.0, 0.0],
        [320.0, 5500.0, 2100.0],
        madeira,
    );
    m.chapa(
        "Estante lateral 2",
        [1480.0, 5200.0, 0.0],
        [1500.0, 5500.0, 2100.0],
        madeira,
    );
    // Mesa de jantar e cadeiras.
    m.chapa(
        "Mesa de jantar",
        [2800.0, 4300.0, 720.0],
        [4400.0, 5100.0, 760.0],
        madeira,
    );
    for (k, (x, y)) in [
        (2900.0, 4350.0),
        (4250.0, 4350.0),
        (2900.0, 4950.0),
        (4250.0, 4950.0),
    ]
    .into_iter()
    .enumerate()
    {
        m.chapa(
            &format!("Pé da mesa {}", k + 1),
            [x, y, 0.0],
            [x + 60.0, y + 60.0, 720.0],
            madeira,
        );
    }
    for k in 0..4 {
        let x = 2950.0 + 400.0 * f64::from(k);
        m.chapa(
            &format!("Cadeira assento {}", k + 1),
            [x, 3750.0, 420.0],
            [x + 350.0, 4100.0, 450.0],
            tecido,
        );
        m.chapa(
            &format!("Cadeira encosto {}", k + 1),
            [x, 3750.0, 450.0],
            [x + 350.0, 3780.0, 900.0],
            tecido,
        );
        m.chapa(
            &format!("Cadeira base {}", k + 1),
            [x + 150.0, 3880.0, 0.0],
            [x + 200.0, 3930.0, 420.0],
            madeira,
        );
    }
    // Cozinha: balcão e bancada na parede do fundo, armários aéreos.
    for k in 0..6 {
        let x = 600.0 + 600.0 * f64::from(k);
        m.chapa(
            &format!("Balcão módulo {}", k + 1),
            [x, 6400.0, 100.0],
            [x + 596.0, 7000.0, 860.0],
            madeira,
        );
        m.chapa(
            &format!("Aéreo módulo {}", k + 1),
            [x, 6650.0, 1450.0],
            [x + 596.0, 7000.0, 2150.0],
            madeira,
        );
    }
    m.chapa(
        "Bancada",
        [590.0, 6380.0, 860.0],
        [4210.0, 7000.0, 900.0],
        bancada,
    );
    m.chapa(
        "Rodapé do balcão",
        [600.0, 6440.0, 0.0],
        [4200.0, 6960.0, 100.0],
        bancada,
    );

    // ---------- quartos ----------
    for (nome, y0) in [("A", 0.0), ("B", 3500.0)] {
        let yc = y0 + 1750.0;
        m.chapa(
            &format!("Cama {nome} colchão"),
            [7000.0, yc - 800.0, 300.0],
            [9000.0, yc + 800.0, 550.0],
            tecido,
        );
        m.chapa(
            &format!("Cama {nome} estrado"),
            [7000.0, yc - 800.0, 0.0],
            [9000.0, yc + 800.0, 300.0],
            madeira,
        );
        m.chapa(
            &format!("Cama {nome} cabeceira"),
            [9000.0, yc - 850.0, 0.0],
            [9100.0, yc + 850.0, 1100.0],
            madeira,
        );
        for (k, dy) in [-1100.0, 1000.0].into_iter().enumerate() {
            m.chapa(
                &format!("Criado {nome} {}", k + 1),
                [9000.0, yc + dy, 0.0],
                [9450.0, yc + dy + 100.0 + 250.0, 450.0],
                madeira,
            );
        }
        // Armário com 4 portas.
        for k in 0..4 {
            let x = 6300.0 + 500.0 * f64::from(k);
            let (ya, yb) = if nome == "A" {
                (50.0, 650.0)
            } else {
                (3550.0, 4150.0)
            };
            m.chapa(
                &format!("Armário {nome} porta {}", k + 1),
                [x, ya, 0.0],
                [x + 496.0, yb, 2300.0],
                madeira,
            );
        }
    }

    // ---------- decorações pesadas ----------
    let cada = (triangulos_de_decoracao / DECORACOES_DO_APARTAMENTO).max(12);
    let aneis = aneis_para(cada);
    // (nome, centro no chão, raio): 5 na sala, 1 na cozinha, 3 em cada quarto.
    let lugares: [(&str, V3, f64); DECORACOES_DO_APARTAMENTO] = [
        ("Escultura da sala", [4800.0, 800.0, 0.0], 450.0),
        ("Vaso da janela", [350.0, 1000.0, 0.0], 300.0),
        ("Vaso da estante", [400.0, 5400.0, 2100.0], 150.0),
        ("Peça da mesa de centro", [2200.0, 2200.0, 400.0], 180.0),
        ("Escultura do canto", [5400.0, 6300.0, 0.0], 500.0),
        ("Fruteira da cozinha", [1500.0, 6700.0, 900.0], 180.0),
        ("Vaso do quarto A", [6500.0, 2900.0, 0.0], 320.0),
        ("Luminária do quarto A", [9600.0, 3000.0, 0.0], 260.0),
        ("Escultura do quarto A", [7000.0, 400.0, 0.0], 380.0),
        ("Vaso do quarto B", [6500.0, 6500.0, 0.0], 340.0),
        ("Escultura do quarto B", [9500.0, 6400.0, 0.0], 400.0),
        ("Peça do quarto B", [9600.0, 3700.0, 0.0], 250.0),
    ];
    for (i, (nome, base, raio)) in lugares.into_iter().enumerate() {
        let centro = [base[0], base[1], base[2] + raio];
        let ap = m.cor_de[i];
        let cor = m
            .cena
            .aparencia(ap)
            .map_or([200, 200, 200, 255], |a| a.cor_base);
        let malha = superficie_organica(centro, raio, aneis, i as u32 + 1, cor, ap);
        let id = m.cena.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            nome.to_string(),
            malha,
        );
        m.cena.definir_papel(
            id,
            PapelIa {
                grupo: nome.to_string(),
                tipo: TipoIa::Decoracao,
            },
        );
    }
    m.cena
}

/// As 50 luzes do apartamento: 40 spots de teto em grade 8 × 5 (4 com sombra, um por canto da sala)
/// e 10 lâmpadas pontuais (abajures e luminárias).
pub fn luzes_do_apartamento() -> Vec<Luz> {
    let mut v = Vec::with_capacity(LUZES_DO_APARTAMENTO);
    for i in 0..8 {
        for j in 0..5 {
            let x = 625.0 + 1250.0 * f64::from(i);
            let y = 700.0 + 1400.0 * f64::from(j);
            let mut l = Luz::spot(
                [x, y, ALTURA_DO_APARTAMENTO_MM - 10.0],
                [0.0, 0.0, -1.0],
                70.0,
                0.4,
                450.0,
                3000.0,
            );
            l.sombra = matches!((i, j), (1, 1) | (1, 3) | (6, 1) | (6, 3));
            v.push(l);
        }
    }
    let lampadas = [
        [900.0, 1000.0, 1100.0],
        [3600.0, 1000.0, 1100.0],
        [500.0, 5700.0, 1500.0],
        [3600.0, 4700.0, 1800.0],
        [5600.0, 6600.0, 1400.0],
        [9500.0, 1000.0, 700.0],
        [9500.0, 2500.0, 700.0],
        [9500.0, 4500.0, 700.0],
        [9500.0, 6000.0, 700.0],
        [6400.0, 3450.0, 1500.0],
    ];
    for p in lampadas {
        v.push(Luz::pontual(p, 350.0, 2700.0));
    }
    v
}

/// A câmera da sala: olho perto da janela, olhando a sala toda e a porta dos quartos, campo de
/// visão de 60°. Boa parte da cena (quartos, cozinha) fica fora do quadro ou atrás de parede.
pub fn camera_do_apartamento() -> CameraVista {
    CameraVista {
        olho: [500.0, 300.0, 1500.0],
        alvo: [4500.0, 3200.0, 900.0],
        cima: [0.0, 0.0, 1.0],
        projecao: crate::Projecao::Perspectiva {
            campo_de_visao: 60.0,
        },
        perto: 100.0,
        longe: 50_000.0,
    }
}

/// Uma câmera de dentro do quarto A, olhando para a porta: a sala quase toda fica fora do quadro.
pub fn camera_do_quarto_do_apartamento() -> CameraVista {
    CameraVista {
        olho: [9700.0, 3200.0, 1500.0],
        alvo: [6000.0, 700.0, 1000.0],
        cima: [0.0, 0.0, 1.0],
        projecao: crate::Projecao::Perspectiva {
            campo_de_visao: 60.0,
        },
        perto: 100.0,
        longe: 50_000.0,
    }
}

/// As opções do apartamento: o sol de São Paulo às 15 h (mesmo lugar da cozinha de teste), as
/// [`luzes_do_apartamento`] acesas e o céu a 35 %.
pub fn opcoes_do_apartamento(qualidade: QualidadeRealista) -> OpcoesRealista {
    OpcoesRealista {
        qualidade,
        sol: OpcoesSol {
            origem: OrigemDoSol::Geografica(LocalEHora {
                data: Data {
                    ano: 2026,
                    mes: 6,
                    dia: 21,
                },
                hora_local: 15.0,
                fuso_horas: -3.0,
                latitude_graus: -23.55,
                longitude_graus: -46.63,
            }),
            norte_graus: 90.0,
            ..OpcoesSol::default()
        },
        intensidade_ceu: 0.35,
        exposicao_ev: 12.0,
        luzes: luzes_do_apartamento(),
        // Fixture da fase A: o padrão do app liga a luz indireta (M8); quem a testa liga aqui.
        luz_indireta: false,
        ..OpcoesRealista::default()
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn a_cena_tem_as_12_decoracoes_pesadas_e_as_chapas_leves() {
        let c = apartamento_com(12 * 4_000);
        let decoracoes: Vec<_> = c
            .objetos
            .iter()
            .filter(|o| matches!(o.referencia, ReferenciaObjeto::Decoracao { .. }))
            .collect();
        assert_eq!(decoracoes.len(), DECORACOES_DO_APARTAMENTO);
        for d in &decoracoes {
            let n = d.malha.triangulos.len();
            assert!((3_500..=4_500).contains(&n), "{}: {n} triângulos", d.nome);
            assert!(
                d.malha
                    .triangulos
                    .iter()
                    .flatten()
                    .all(|&i| (i as usize) < d.malha.posicoes.len())
            );
        }
        let chapas = c.objetos.len() - decoracoes.len();
        assert!(chapas >= 70, "{chapas} peças de mobília e ambiente");
        assert_eq!(luzes_do_apartamento().len(), LUZES_DO_APARTAMENTO);
    }

    #[test]
    fn a_cena_padrao_tem_cerca_de_2_milhoes_de_triangulos_e_cabe_no_buffer() {
        // Só a conta (gerar 1,9 milhão de triângulos em depuração é lento): 4·aneis² por decoração.
        let por_decoracao = TRIANGULOS_DO_APARTAMENTO / DECORACOES_DO_APARTAMENTO;
        let aneis = u64::from(aneis_para(por_decoracao));
        let tri = (2 * (2 * aneis) * (aneis - 1)) * DECORACOES_DO_APARTAMENTO as u64;
        assert!((1_800_000..=2_000_000).contains(&tri), "{tri}");
        // 108 bytes por triângulo (32 B de vértice + 12 B de dados, três vértices, sem índice).
        let bytes = (tri + 5_000) * 108;
        assert!(bytes < 256 * 1024 * 1024, "{bytes} bytes");
    }
}
