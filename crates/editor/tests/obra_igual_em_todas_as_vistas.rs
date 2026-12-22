//! O mesmo lugar em todas as vistas (PR 1, complemento A): planta (cad2d), corte de prédio
//! (cad2d), 3D (vista3d) e IFC (texto STEP, com os placements compostos).
//!
//! Projeto com dois níveis: Térreo (elevação 0) e Superior (elevação 2800). No Superior, GIRADOS e
//! fora da origem: parede, viga, pilar, laje e um móvel livre com duas chapas. A escada reta sai do
//! Térreo e chega ao Superior.
//!
//! O lugar esperado de cada objeto é calculado aqui, à mão, a partir dos parâmetros dele (não a
//! partir de uma vista). Cada vista tem de dar esse lugar, com 1 mm de tolerância. Assim, se as
//! quatro vistas errarem do mesmo jeito, o teste falha.

use std::collections::HashMap;

use cad2d::documento::envolver_entidade;
use cad2d::vistas::{Escopo, Olhar, ParametrosVista, Vista, camadas, gerar_corte, gerar_planta};
use ifc::{exportar, guid_ifc, perfis_de_fabrica};
use modelo::{
    Ambiente, CaminhoDaEscada, Chapa, Escada, Fase, Fitas, Id, LadoReferencia, Laje, Material,
    Medida, Movel, Nivel, Origem, Papel, Parede, PerfilPilar, Pilar, PontoPlanta, Projeto,
    TipoDeEscada, TipoMaterial, Transformacao, Uuid, Veio, Viga,
};
use vista3d::{CenaVista, CenasImportadas, ReferenciaObjeto};

/// Tolerância de comparação, em mm.
const TOL: f64 = 1.0;
/// Elevação do nível Superior, em mm.
const COTA_SUPERIOR: f64 = 2800.0;
/// Metade do plano de corte (o plano passa a 5 m do começo da linha).
const MEIA_LINHA: f64 = 5000.0;
/// Instante da exportação IFC (só entra no cabeçalho).
const INSTANTE: i64 = 1_796_434_386;

fn mm(v: f64) -> Medida {
    Medida::de_mm(v).expect("medida de teste")
}

// ---- O projeto ---------------------------------------------------------------------------------

/// Os ids do que o teste confere, no projeto montado.
struct Obra {
    projeto: Projeto,
    terreo: Id<Nivel>,
    superior: Id<Nivel>,
    parede: Id<Parede>,
    viga: Id<Viga>,
    pilar: Id<Pilar>,
    laje: Id<Laje>,
    escada: Id<Escada>,
    movel: Id<Movel>,
    chapas: [Id<Chapa>; 2],
}

const PAREDE_A: [f64; 2] = [-2400.0, 1200.0];
const PAREDE_B: [f64; 2] = [-400.0, 3600.0];
const PAREDE_ESPESSURA: f64 = 150.0;
const PAREDE_ALTURA: f64 = 2600.0;

const VIGA_A: [f64; 2] = [1200.0, -1800.0];
const VIGA_B: [f64; 2] = [3800.0, 800.0];
const VIGA_LARGURA: f64 = 200.0;
const VIGA_ALTURA: f64 = 500.0;
const VIGA_BASE: f64 = 200.0;

const PILAR_CENTRO: [f64; 2] = [-1800.0, -1200.0];
const PILAR_LX: f64 = 300.0;
const PILAR_LY: f64 = 600.0;
const PILAR_GRAUS: f64 = 30.0;
const PILAR_ALTURA: f64 = 2600.0;

/// A laje é um retângulo girado 20 graus: centro, meio-lado ao longo de `u` e meio-lado ao longo de `v`.
const LAJE_CENTRO: [f64; 2] = [2500.0, 3000.0];
const LAJE_GRAUS: f64 = 20.0;
const LAJE_MEIO_U: f64 = 2000.0;
const LAJE_MEIO_V: f64 = 1250.0;
const LAJE_TOPO: f64 = 0.0;
const LAJE_ESPESSURA: f64 = 200.0;

const ESCADA_INICIO: [f64; 2] = [4000.0, -3000.0];
const ESCADA_GRAUS: f64 = 60.0;
const ESCADA_COMPRIMENTO: f64 = 2600.0;
const ESCADA_LARGURA: f64 = 1000.0;
/// Topo da escada no 3D e no IFC. São 16 espelhos e 15 pisos (`degraus: 16`, reta): o topo do último
/// piso fica em 15 x 175 = 2625. O último espelho sobe até a laje de chegada, que é outro objeto. Por
/// isso o topo é 2800 x 15 / 16, e não 2800. O IFC desenha um sólido por piso (PR 3, A/B), então
/// tem o mesmo topo que o 3D.
const ESCADA_TOPO_3D: f64 = COTA_SUPERIOR * 15.0 / 16.0;

/// O móvel: a origem dele está em (`MOVEL_X`, `MOVEL_Y`), girado 90 graus, a 300 mm do piso.
const MOVEL_X: f64 = -600.0;
const MOVEL_Y: f64 = -3800.0;
const MOVEL_GRAUS: f64 = 90.0;
const MOVEL_COTA: f64 = 300.0;
/// Chapa 1: 800 x 500 x 18 a partir da origem do móvel; chapa 2: 800 x 400 x 18, logo acima dela.
const CHAPA_1: (f64, f64) = (800.0, 500.0);
const CHAPA_2: (f64, f64) = (800.0, 400.0);
const CHAPA_ESPESSURA: f64 = 18.0;

fn obra() -> Obra {
    let mut projeto = Projeto::novo("Obra em dois níveis, girada");
    let (ids, _) = projeto
        .transacao("Montar", |tx| {
            let terreo = tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 2800.0,
                ordem: 0,
                etiquetas: vec![],
            });
            let superior = tx.inserir(Nivel {
                nome: "Superior".into(),
                elevacao: COTA_SUPERIOR,
                pe_direito: 2600.0,
                ordem: 1,
                etiquetas: vec![],
            });
            let amb_superior = tx.inserir(Ambiente {
                codigo: 0,
                nome: "Superior".into(),
                pe_direito: 2600.0,
                ordem: 1,
                nivel: Some(superior),
                etiquetas: vec![],
            });
            let material = tx.inserir(Material {
                nome: "MDF".into(),
                codigo: "MDF".into(),
                revisao: 1,
                codigos_externos: Default::default(),
                tipo: TipoMaterial::Chapa {
                    espessura: mm(CHAPA_ESPESSURA),
                    comprimento: mm(2750.0),
                    largura: mm(1850.0),
                    tem_veio: false,
                    refilo: mm(0.0),
                },
                cor: Some([200, 160, 110]),
                textura: None,
                aparencia: None,
            });
            let parede = tx.inserir(Parede {
                ambiente: amb_superior,
                nivel: None,
                inicio: PontoPlanta::novo(PAREDE_A[0], PAREDE_A[1]),
                fim: PontoPlanta::novo(PAREDE_B[0], PAREDE_B[1]),
                espessura: PAREDE_ESPESSURA,
                altura: PAREDE_ALTURA,
                lado_referencia: LadoReferencia::Centro,
                fase: Fase::Existente,
                etiquetas: vec![],
                material_face_esquerda: None,
                material_face_direita: None,
            });
            let viga = tx.inserir(Viga {
                nome: "Viga girada".into(),
                nivel: superior,
                ambiente: Some(amb_superior),
                material: None,
                inicio: PontoPlanta::novo(VIGA_A[0], VIGA_A[1]),
                fim: PontoPlanta::novo(VIGA_B[0], VIGA_B[1]),
                largura: VIGA_LARGURA,
                altura: VIGA_ALTURA,
                elevacao_base: VIGA_BASE,
                fase: Fase::Existente,
                etiquetas: vec![],
            });
            let pilar = tx.inserir(Pilar {
                nome: "Pilar girado".into(),
                nivel: superior,
                ambiente: Some(amb_superior),
                material: None,
                perfil: PerfilPilar::Retangular {
                    centro: PontoPlanta::novo(PILAR_CENTRO[0], PILAR_CENTRO[1]),
                    largura: PILAR_LX,
                    profundidade: PILAR_LY,
                    angulo_graus: PILAR_GRAUS,
                },
                elevacao_base: 0.0,
                altura: PILAR_ALTURA,
                fase: Fase::Existente,
                etiquetas: vec![],
            });
            let laje = tx.inserir(Laje {
                nome: "Laje girada".into(),
                nivel: superior,
                ambiente: Some(amb_superior),
                material: None,
                contorno: cantos_da_laje()
                    .iter()
                    .map(|p| PontoPlanta::novo(p[0], p[1]))
                    .collect(),
                aberturas: vec![],
                elevacao_topo: LAJE_TOPO,
                espessura: LAJE_ESPESSURA,
                fase: Fase::Existente,
                etiquetas: vec![],
            });
            let escada = tx.inserir(Escada {
                nivel_saida: terreo,
                nivel_chegada: superior,
                caminho: CaminhoDaEscada::Reta {
                    inicio: PontoPlanta::novo(ESCADA_INICIO[0], ESCADA_INICIO[1]),
                    fim: PontoPlanta::novo(fim_da_escada()[0], fim_da_escada()[1]),
                },
                largura: ESCADA_LARGURA,
                degraus: 16,
                tipo: TipoDeEscada::Escada,
                fase: Fase::Existente,
                etiquetas: vec![],
            });
            let movel = tx.inserir(Movel {
                proximo_numero_peca: 1,
                ambiente: amb_superior,
                nome: "Estante girada".into(),
                posicao: Transformacao::translacao(MOVEL_X, MOVEL_Y, MOVEL_COTA)
                    .compor(&Transformacao::rotacao_z(MOVEL_GRAUS)),
                receita: None,
                ajustes: vec![],
                encostado_em: None,
                etiquetas: vec![],
                numero: 0,
                bancada: None,
            });
            let chapa_1 = tx.inserir(Chapa {
                numero: 0,
                movel,
                nome: None,
                origem: Origem::Manual,
                papel: Papel::Outro("Teste".into()),
                comprimento: mm(CHAPA_1.0),
                largura: mm(CHAPA_1.1),
                espessura: mm(CHAPA_ESPESSURA),
                material,
                veio: Veio::Indiferente,
                fitas: Fitas::default(),
                usinagens: vec![],
                posicao: Transformacao::identidade(),
                etiquetas: vec![],
            });
            let chapa_2 = tx.inserir(Chapa {
                numero: 0,
                movel,
                nome: None,
                origem: Origem::Manual,
                papel: Papel::Outro("Teste".into()),
                comprimento: mm(CHAPA_2.0),
                largura: mm(CHAPA_2.1),
                espessura: mm(CHAPA_ESPESSURA),
                material,
                veio: Veio::Indiferente,
                fitas: Fitas::default(),
                usinagens: vec![],
                posicao: Transformacao::translacao(0.0, CHAPA_1.1, 0.0),
                etiquetas: vec![],
            });
            Ok((
                terreo, superior, parede, viga, pilar, laje, escada, movel, chapa_1, chapa_2,
            ))
        })
        .expect("montar a obra");
    let (terreo, superior, parede, viga, pilar, laje, escada, movel, chapa_1, chapa_2) = ids;
    Obra {
        projeto,
        terreo,
        superior,
        parede,
        viga,
        pilar,
        laje,
        escada,
        movel,
        chapas: [chapa_1, chapa_2],
    }
}

// ---- O que deve ser, calculado à mão ------------------------------------------------------------

/// Os 4 cantos de um retângulo de `largura` centrado no eixo de `a` a `b` (sentido de `a` para `b`).
fn retangulo_sobre_eixo(a: [f64; 2], b: [f64; 2], largura: f64) -> [[f64; 2]; 4] {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let comp = dx.hypot(dy);
    // Normal ao eixo, com meia largura.
    let n = [-dy / comp * largura / 2.0, dx / comp * largura / 2.0];
    [
        [a[0] + n[0], a[1] + n[1]],
        [b[0] + n[0], b[1] + n[1]],
        [b[0] - n[0], b[1] - n[1]],
        [a[0] - n[0], a[1] - n[1]],
    ]
}

/// Os 4 cantos de um retângulo `lx` x `ly` centrado em `c` e girado `graus` (anti-horário).
fn retangulo_girado(c: [f64; 2], graus: f64, lx: f64, ly: f64) -> [[f64; 2]; 4] {
    let (sin, cos) = graus.to_radians().sin_cos();
    [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(sx, sy)| {
        let (px, py) = (sx * lx / 2.0, sy * ly / 2.0);
        [c[0] + cos * px - sin * py, c[1] + sin * px + cos * py]
    })
}

/// Os 4 cantos da laje (contorno do projeto).
fn cantos_da_laje() -> [[f64; 2]; 4] {
    let (sin, cos) = LAJE_GRAUS.to_radians().sin_cos();
    let u = [LAJE_MEIO_U * cos, LAJE_MEIO_U * sin];
    let v = [-LAJE_MEIO_V * sin, LAJE_MEIO_V * cos];
    [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)].map(|(s1, s2)| {
        [
            LAJE_CENTRO[0] + s1 * u[0] + s2 * v[0],
            LAJE_CENTRO[1] + s1 * u[1] + s2 * v[1],
        ]
    })
}

/// Ponta final da escada: `ESCADA_COMPRIMENTO` na direção de `ESCADA_GRAUS`.
fn fim_da_escada() -> [f64; 2] {
    let (sin, cos) = ESCADA_GRAUS.to_radians().sin_cos();
    [
        ESCADA_INICIO[0] + ESCADA_COMPRIMENTO * cos,
        ESCADA_INICIO[1] + ESCADA_COMPRIMENTO * sin,
    ]
}

/// Caixa `[xmin, ymin, xmax, ymax]` de um conjunto de pontos.
fn caixa_xy(pontos: &[[f64; 2]]) -> [f64; 4] {
    let x = pontos.iter().map(|p| p[0]);
    let y = pontos.iter().map(|p| p[1]);
    [
        x.clone().fold(f64::INFINITY, f64::min),
        y.clone().fold(f64::INFINITY, f64::min),
        x.fold(f64::NEG_INFINITY, f64::max),
        y.fold(f64::NEG_INFINITY, f64::max),
    ]
}

/// O que cada elemento ocupa no mundo: caixa em planta e faixa de altura (z).
struct Esperado {
    xy: [f64; 4],
    z: [f64; 2],
}

impl Esperado {
    /// `[xmin, ymin, zmin, xmax, ymax, zmax]`, a ordem da caixa 3D e da IFC.
    fn seis(&self) -> [f64; 6] {
        [
            self.xy[0], self.xy[1], self.z[0], self.xy[2], self.xy[3], self.z[1],
        ]
    }
}

/// Os lugares esperados. Cada um sai das contas de cima, nunca de uma vista.
fn esperados() -> HashMap<&'static str, Esperado> {
    // Móvel: os cantos locais de cada chapa, levados ao mundo pela rotação e pela origem.
    let (sin, cos) = MOVEL_GRAUS.to_radians().sin_cos();
    let no_mundo = |x: f64, y: f64| [MOVEL_X + cos * x - sin * y, MOVEL_Y + sin * x + cos * y];
    let locais: Vec<[f64; 2]> = [
        (0.0, 0.0),
        (CHAPA_1.0, 0.0),
        (CHAPA_1.0, CHAPA_1.1 + CHAPA_2.1),
        (0.0, CHAPA_1.1 + CHAPA_2.1),
    ]
    .iter()
    .map(|&(x, y)| no_mundo(x, y))
    .collect();
    let mut mapa = HashMap::new();
    mapa.insert(
        "parede",
        Esperado {
            xy: caixa_xy(&retangulo_sobre_eixo(PAREDE_A, PAREDE_B, PAREDE_ESPESSURA)),
            z: [COTA_SUPERIOR, COTA_SUPERIOR + PAREDE_ALTURA],
        },
    );
    mapa.insert(
        "viga",
        Esperado {
            xy: caixa_xy(&retangulo_sobre_eixo(VIGA_A, VIGA_B, VIGA_LARGURA)),
            z: [
                COTA_SUPERIOR + VIGA_BASE,
                COTA_SUPERIOR + VIGA_BASE + VIGA_ALTURA,
            ],
        },
    );
    mapa.insert(
        "pilar",
        Esperado {
            xy: caixa_xy(&retangulo_girado(
                PILAR_CENTRO,
                PILAR_GRAUS,
                PILAR_LX,
                PILAR_LY,
            )),
            z: [COTA_SUPERIOR, COTA_SUPERIOR + PILAR_ALTURA],
        },
    );
    mapa.insert(
        "laje",
        Esperado {
            xy: caixa_xy(&cantos_da_laje()),
            z: [
                COTA_SUPERIOR + LAJE_TOPO - LAJE_ESPESSURA,
                COTA_SUPERIOR + LAJE_TOPO,
            ],
        },
    );
    mapa.insert(
        "escada",
        Esperado {
            xy: caixa_xy(&retangulo_sobre_eixo(
                ESCADA_INICIO,
                fim_da_escada(),
                ESCADA_LARGURA,
            )),
            z: [0.0, ESCADA_TOPO_3D],
        },
    );
    mapa.insert(
        "movel",
        Esperado {
            xy: caixa_xy(&locais),
            z: [
                COTA_SUPERIOR + MOVEL_COTA,
                COTA_SUPERIOR + MOVEL_COTA + CHAPA_ESPESSURA,
            ],
        },
    );
    mapa
}

// ---- Planta e corte (cad2d) ----------------------------------------------------------------------

/// A caixa em planta `[xmin, ymin, xmax, ymax]` da geometria que a planta tirou do objeto `uuid`.
/// Cotas e textos também levam a origem do objeto, mas não são o objeto: ficam de fora. `None` se a
/// planta não desenha o objeto.
fn caixa_na_planta(vistas: &[&Vista], uuid: Uuid) -> Option<[f64; 4]> {
    let mut caixa: Option<[f64; 4]> = None;
    for vista in vistas {
        for entidade in &vista.documento.modelo {
            if vista.origens.get(&entidade.id) != Some(&uuid) {
                continue;
            }
            if matches!(
                entidade.comuns.camada.as_str(),
                camadas::COTA | camadas::TEXTO
            ) {
                continue;
            }
            let Some(c) = envolver_entidade(entidade) else {
                continue;
            };
            let b = [c.min.x, c.min.y, c.max.x, c.max.y];
            caixa = Some(match caixa {
                None => b,
                Some(a) => [
                    a[0].min(b[0]),
                    a[1].min(b[1]),
                    a[2].max(b[2]),
                    a[3].max(b[3]),
                ],
            });
        }
    }
    caixa
}

/// A caixa `[h0, z0, h1, z1]` do que a camada desenha dentro da janela `esperada` (com folga). Um
/// corte de parede sai como 4 linhas da borda (cada uma com caixa de altura ou largura zero), então
/// a caixa é a união delas. Entidades que passam da janela (as linhas de nível, por exemplo) ficam
/// fora. `None` se a camada não desenha nada ali.
fn caixa_no_corte(vista: &Vista, camada: &str, esperada: [f64; 4]) -> Option<[f64; 4]> {
    const FOLGA: f64 = 50.0;
    let janela = [
        esperada[0] - FOLGA,
        esperada[1] - FOLGA,
        esperada[2] + FOLGA,
        esperada[3] + FOLGA,
    ];
    let mut caixa: Option<[f64; 4]> = None;
    for e in vista
        .documento
        .modelo
        .iter()
        .filter(|e| e.comuns.camada == camada)
    {
        let Some(c) = envolver_entidade(e) else {
            continue;
        };
        let b = [c.min.x, c.min.y, c.max.x, c.max.y];
        let dentro =
            b[0] >= janela[0] && b[1] >= janela[1] && b[2] <= janela[2] && b[3] <= janela[3];
        if !dentro {
            continue;
        }
        caixa = Some(match caixa {
            None => b,
            Some(a) => [
                a[0].min(b[0]),
                a[1].min(b[1]),
                a[2].max(b[2]),
                a[3].max(b[3]),
            ],
        });
    }
    caixa
}

fn perto(a: &[f64], b: &[f64]) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() <= TOL)
}

/// A linha de corte que passa por `meio` com a direção `dir` (unitária), de `MEIA_LINHA` para cada
/// lado. Assim `meio` cai a `MEIA_LINHA` do começo da linha, e `h` dele é `MEIA_LINHA`.
fn linha_de_corte(meio: [f64; 2], dir: [f64; 2]) -> (PontoPlanta, PontoPlanta) {
    (
        PontoPlanta::novo(meio[0] - dir[0] * MEIA_LINHA, meio[1] - dir[1] * MEIA_LINHA),
        PontoPlanta::novo(meio[0] + dir[0] * MEIA_LINHA, meio[1] + dir[1] * MEIA_LINHA),
    )
}

fn corte(projeto: &Projeto, meio: [f64; 2], dir: [f64; 2]) -> Vista {
    let (a, b) = linha_de_corte(meio, dir);
    gerar_corte(
        projeto,
        Escopo::Predio,
        a,
        b,
        Olhar::ParaEsquerda,
        &ParametrosVista::default(),
    )
}

/// Direção unitária de um ângulo.
fn dir_de(graus: f64) -> [f64; 2] {
    let (sin, cos) = graus.to_radians().sin_cos();
    [cos, sin]
}

// ---- 3D (vista3d) ------------------------------------------------------------------------------

/// A caixa `[xmin, ymin, zmin, xmax, ymax, zmax]` do objeto da cena que `pred` escolhe.
fn caixa_3d(cena: &CenaVista, pred: impl Fn(&ReferenciaObjeto) -> bool) -> Option<[f64; 6]> {
    let c = cena.objetos.iter().find(|o| pred(&o.referencia))?.caixa;
    Some([c.min[0], c.min[1], c.min[2], c.max[0], c.max[1], c.max[2]])
}

fn caixa_3d_do_movel(cena: &CenaVista, movel: Id<Movel>) -> [f64; 6] {
    let c = cena.so_do_movel(movel).caixa();
    [c.min[0], c.min[1], c.min[2], c.max[0], c.max[1], c.max[2]]
}

// ---- IFC (texto STEP) --------------------------------------------------------------------------

type M = [[f64; 4]; 4];

fn identidade() -> M {
    [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]
}

fn multiplica(a: &M, b: &M) -> M {
    let mut r = [[0.0; 4]; 4];
    for (i, linha) in r.iter_mut().enumerate() {
        for (j, valor) in linha.iter_mut().enumerate() {
            *valor = (0..4).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    r
}

fn aplica(m: &M, p: [f64; 3]) -> [f64; 3] {
    [0, 1, 2].map(|i| m[i][0] * p[0] + m[i][1] * p[1] + m[i][2] * p[2] + m[i][3])
}

fn aplica_vetor(m: &M, v: [f64; 3]) -> [f64; 3] {
    [0, 1, 2].map(|i| m[i][0] * v[0] + m[i][1] * v[1] + m[i][2] * v[2])
}

fn unitario(v: [f64; 3]) -> [f64; 3] {
    let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    v.map(|c| c / n)
}

fn produto(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// Uma matriz de eixos: colunas X, Y e Z; `origem` na última coluna.
fn eixos(origem: [f64; 3], z: [f64; 3], x: [f64; 3]) -> M {
    let z = unitario(z);
    let x = unitario(x);
    let y = produto(z, x);
    [
        [x[0], y[0], z[0], origem[0]],
        [x[1], y[1], z[1], origem[1]],
        [x[2], y[2], z[2], origem[2]],
        [0.0, 0.0, 0.0, 1.0],
    ]
}

/// Uma linha do STEP: um valor de argumento.
#[derive(Clone, Debug, PartialEq)]
enum V {
    Nulo,
    Num(f64),
    Ref(usize),
    Texto(String),
    Enum(String),
    Lista(Vec<V>),
    Ent(String, Vec<V>),
}

fn ler_enquanto(s: &[u8], i: &mut usize, aceita: impl Fn(u8) -> bool) -> String {
    let inicio = *i;
    while *i < s.len() && aceita(s[*i]) {
        *i += 1;
    }
    String::from_utf8_lossy(&s[inicio..*i]).into_owned()
}

fn ler_argumentos(s: &[u8], i: &mut usize) -> Vec<V> {
    let mut saida = Vec::new();
    if s[*i] == b')' {
        *i += 1;
        return saida;
    }
    loop {
        saida.push(ler_valor(s, i));
        match s[*i] {
            b',' => *i += 1,
            b')' => {
                *i += 1;
                return saida;
            }
            outro => panic!("argumento mal formado: {}", outro as char),
        }
    }
}

fn ler_valor(s: &[u8], i: &mut usize) -> V {
    while s[*i] == b' ' {
        *i += 1;
    }
    match s[*i] {
        b'$' | b'*' => {
            *i += 1;
            V::Nulo
        }
        b'#' => {
            *i += 1;
            V::Ref(
                ler_enquanto(s, i, |c| c.is_ascii_digit())
                    .parse()
                    .expect("referência"),
            )
        }
        b'\'' => {
            *i += 1;
            let mut texto = String::new();
            loop {
                if s[*i] == b'\'' {
                    if s.get(*i + 1) == Some(&b'\'') {
                        texto.push('\'');
                        *i += 2;
                        continue;
                    }
                    *i += 1;
                    break;
                }
                texto.push(s[*i] as char);
                *i += 1;
            }
            V::Texto(texto)
        }
        b'.' => {
            *i += 1;
            let nome = ler_enquanto(s, i, |c| c != b'.');
            *i += 1;
            V::Enum(nome)
        }
        b'(' => {
            *i += 1;
            V::Lista(ler_argumentos(s, i))
        }
        _ => {
            let token = ler_enquanto(s, i, |c| {
                c.is_ascii_alphanumeric() || matches!(c, b'.' | b'-' | b'+' | b'_')
            });
            if s.get(*i) == Some(&b'(') {
                *i += 1;
                V::Ent(token, ler_argumentos(s, i))
            } else {
                V::Num(token.parse().unwrap_or_else(|_| panic!("número: {token}")))
            }
        }
    }
}

/// As entidades do arquivo, pelo número.
struct Step {
    ents: HashMap<usize, (String, Vec<V>)>,
}

impl Step {
    fn ler(texto: &str) -> Step {
        let dados = texto.split_once("DATA;\n").expect("seção DATA").1;
        let mut ents = HashMap::new();
        for linha in dados.lines() {
            let Some(linha) = linha.strip_suffix(';') else {
                continue;
            };
            if linha == "ENDSEC" || linha.starts_with("END-ISO") {
                break;
            }
            let (numero, corpo) = linha.split_once('=').expect("#n=");
            let n: usize = numero[1..].parse().expect("número");
            let bytes = corpo.as_bytes();
            let mut i = 0;
            match ler_valor(bytes, &mut i) {
                V::Ent(nome, args) => {
                    ents.insert(n, (nome, args));
                }
                outro => panic!("entidade sem tipo: {outro:?}"),
            }
        }
        Step { ents }
    }

    fn ent(&self, v: &V) -> (&str, &[V]) {
        let V::Ref(n) = v else {
            panic!("esperava uma referência, veio {v:?}");
        };
        let (nome, args) = self
            .ents
            .get(n)
            .unwrap_or_else(|| panic!("#{n} não existe"));
        (nome.as_str(), args.as_slice())
    }

    fn numeros(v: &V) -> Vec<f64> {
        match v {
            V::Lista(xs) => xs
                .iter()
                .map(|x| match x {
                    V::Num(n) => *n,
                    outro => panic!("número esperado: {outro:?}"),
                })
                .collect(),
            outro => panic!("lista esperada: {outro:?}"),
        }
    }

    /// Um IFCCARTESIANPOINT ou um IFCDIRECTION (a referência), como vetor.
    fn vetor(&self, v: &V) -> Vec<f64> {
        let (_, args) = self.ent(v);
        Step::numeros(&args[0])
    }

    /// IFCAXIS2PLACEMENT3D (ou nulo, para a identidade).
    fn eixo3(&self, v: &V) -> M {
        if *v == V::Nulo {
            return identidade();
        }
        let (nome, args) = self.ent(v);
        assert_eq!(nome, "IFCAXIS2PLACEMENT3D");
        let p = self.vetor(&args[0]);
        let z = match &args[1] {
            V::Nulo => vec![0.0, 0.0, 1.0],
            r => self.vetor(r),
        };
        let x = match &args[2] {
            V::Nulo => vec![1.0, 0.0, 0.0],
            r => self.vetor(r),
        };
        eixos([p[0], p[1], p[2]], [z[0], z[1], z[2]], [x[0], x[1], x[2]])
    }

    /// IFCLOCALPLACEMENT, composto com o pai (ou nulo, para a identidade). É o lugar no mundo.
    fn colocacao(&self, v: &V) -> M {
        if *v == V::Nulo {
            return identidade();
        }
        let (nome, args) = self.ent(v);
        assert_eq!(nome, "IFCLOCALPLACEMENT");
        let proprio = self.eixo3(&args[1]);
        match &args[0] {
            V::Nulo => proprio,
            pai => multiplica(&self.colocacao(pai), &proprio),
        }
    }

    /// Os pontos (2D) de um perfil, no sistema do perfil.
    fn perfil(&self, v: &V) -> Vec<[f64; 2]> {
        let (nome, args) = self.ent(v);
        match nome {
            "IFCRECTANGLEPROFILEDEF" => {
                // (tipo, nome, posição 2D, dimensão x, dimensão y)
                let (cx, cy, dir) = match &args[2] {
                    V::Nulo => (0.0, 0.0, [1.0, 0.0]),
                    pos => {
                        let (_, pa) = self.ent(pos);
                        let p = self.vetor2(&pa[0]);
                        let d = match &pa[1] {
                            V::Nulo => vec![1.0, 0.0],
                            r => self.vetor2(r),
                        };
                        let n = d[0].hypot(d[1]);
                        (p[0], p[1], [d[0] / n, d[1] / n])
                    }
                };
                let perp = [-dir[1], dir[0]];
                let (hx, hy) = (
                    Step::numeros_de_real(&args[3]) / 2.0,
                    Step::numeros_de_real(&args[4]) / 2.0,
                );
                [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
                    .iter()
                    .map(|&(sx, sy)| {
                        let (px, py) = (sx * hx, sy * hy);
                        [
                            cx + dir[0] * px + perp[0] * py,
                            cy + dir[1] * px + perp[1] * py,
                        ]
                    })
                    .collect()
            }
            "IFCARBITRARYCLOSEDPROFILEDEF" | "IFCARBITRARYPROFILEDEFWITHVOIDS" => {
                let (_, curva) = self.ent(&args[2]);
                let V::Lista(pontos) = &curva[0] else {
                    panic!("IFCPOLYLINE sem lista");
                };
                pontos
                    .iter()
                    .map(|r| {
                        let p = self.vetor2(r);
                        [p[0], p[1]]
                    })
                    .collect()
            }
            outro => panic!("perfil não previsto no teste: {outro}"),
        }
    }

    fn vetor2(&self, v: &V) -> Vec<f64> {
        self.vetor(v)
    }

    fn numeros_de_real(v: &V) -> f64 {
        match v {
            V::Num(n) => *n,
            outro => panic!("real esperado: {outro:?}"),
        }
    }

    /// Os 8 vértices (ou o que o perfil der, nas duas faces) de um IFCEXTRUDEDAREASOLID, no
    /// sistema do próprio sólido.
    fn solido(&self, v: &V) -> Vec<[f64; 3]> {
        let (nome, args) = self.ent(v);
        assert_eq!(nome, "IFCEXTRUDEDAREASOLID");
        let pos = self.eixo3(&args[1]);
        let direcao = self.vetor(&args[2]);
        let direcao = [direcao[0], direcao[1], direcao[2]];
        let profundidade = Step::numeros_de_real(&args[3]);
        let mut pontos = Vec::new();
        for p in self.perfil(&args[0]) {
            let base = aplica(&pos, [p[0], p[1], 0.0]);
            let alto = aplica_vetor(&pos, direcao.map(|c| c * profundidade));
            pontos.push(base);
            pontos.push([base[0] + alto[0], base[1] + alto[1], base[2] + alto[2]]);
        }
        pontos
    }

    /// A caixa `[xmin, ymin, zmin, xmax, ymax, zmax]` do produto com esse GlobalId, no mundo.
    fn caixa_do_produto(&self, guid: &str) -> Option<[f64; 6]> {
        let (_, args) = self
            .ents
            .values()
            .find(|(_, a)| matches!(a.first(), Some(V::Texto(t)) if t == guid))?;
        // IfcProduct: 5 = ObjectPlacement, 6 = Representation.
        let m = match &args[5] {
            V::Ref(_) => self.colocacao(&args[5]),
            _ => identidade(),
        };
        let V::Ref(_) = &args[6] else {
            return None;
        };
        let (nome, forma) = self.ent(&args[6]);
        assert_eq!(nome, "IFCPRODUCTDEFINITIONSHAPE");
        let V::Lista(representacoes) = &forma[2] else {
            panic!("representações");
        };
        let mut caixa: Option<[f64; 6]> = None;
        for rep in representacoes {
            let (_, partes) = self.ent(rep);
            let V::Lista(itens) = &partes[3] else {
                panic!("itens da representação");
            };
            for item in itens {
                for p in self.solido(item) {
                    let q = aplica(&m, p);
                    caixa = Some(match caixa {
                        None => [q[0], q[1], q[2], q[0], q[1], q[2]],
                        Some(c) => [
                            c[0].min(q[0]),
                            c[1].min(q[1]),
                            c[2].min(q[2]),
                            c[3].max(q[0]),
                            c[4].max(q[1]),
                            c[5].max(q[2]),
                        ],
                    });
                }
            }
        }
        caixa
    }
}

/// O arquivo IFC do projeto, com o perfil completo de fábrica.
fn texto_ifc(projeto: &Projeto) -> String {
    let perfil = perfis_de_fabrica().remove(0);
    let e = exportar(projeto, &perfil, INSTANTE).expect("exportar o IFC");
    String::from_utf8(e.arquivos[ifc::NOME_DO_IFC].clone()).expect("ASCII")
}

fn guid(uuid: Uuid) -> String {
    guid_ifc(*uuid.as_bytes())
}

// ---- O teste -----------------------------------------------------------------------------------

/// Conta o que não bate. Cada divergência vira uma linha, com o valor obtido e o esperado.
fn conferir(erros: &mut Vec<String>, quem: &str, vista: &str, obtido: &[f64], esperado: &[f64]) {
    if !perto(obtido, esperado) {
        erros.push(format!(
            "{quem} em {vista}: obtido {obtido:.1?}, esperado {esperado:.1?}"
        ));
    }
}

/// Confere a caixa do corte de `quem` (`[h0, z0, h1, z1]`) com a esperada.
fn conferir_corte(
    erros: &mut Vec<String>,
    quem: &str,
    vista: &Vista,
    camada: &str,
    esperada: [f64; 4],
) {
    match caixa_no_corte(vista, camada, esperada) {
        Some(c) => conferir(erros, quem, "corte", &c, &esperada),
        None => erros.push(format!(
            "{quem} em corte: a camada {camada} não desenha nada no lugar"
        )),
    }
}

/// União de duas caixas de 6 valores (`[xmin, ymin, zmin, xmax, ymax, zmax]`).
fn unir6(a: [f64; 6], b: [f64; 6]) -> [f64; 6] {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[2].min(b[2]),
        a[3].max(b[3]),
        a[4].max(b[4]),
        a[5].max(b[5]),
    ]
}

/// A direção do corte perpendicular ao segmento `a`-`b`.
fn normal_de(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    let d = [b[0] - a[0], b[1] - a[1]];
    let n = d[0].hypot(d[1]);
    [-d[1] / n, d[0] / n]
}

fn meio_de(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]
}

#[test]
fn obra_girada_e_fora_do_zero_ocupa_o_mesmo_lugar_em_todas_as_vistas() {
    let o = obra();
    let p = &o.projeto;
    let esperado = esperados();
    let mut erros: Vec<String> = Vec::new();

    // ---- Planta: a do Superior e a do Térreo (a escada sai dele).
    let planta_superior = gerar_planta(
        p,
        Escopo::Nivel(Some(o.superior)),
        &ParametrosVista::default(),
    );
    let planta_terreo = gerar_planta(
        p,
        Escopo::Nivel(Some(o.terreo)),
        &ParametrosVista::default(),
    );
    let plantas = [&planta_superior, &planta_terreo];
    let uuids = [
        ("parede", o.parede.uuid()),
        ("viga", o.viga.uuid()),
        ("pilar", o.pilar.uuid()),
        ("laje", o.laje.uuid()),
        ("escada", o.escada.uuid()),
        ("movel", o.movel.uuid()),
    ];
    for (nome, uuid) in uuids {
        match caixa_na_planta(&plantas, uuid) {
            Some(c) => conferir(&mut erros, nome, "planta", &c, &esperado[nome].xy),
            None => erros.push(format!("{nome}: a planta não desenha o objeto")),
        }
    }

    // ---- 3D.
    let cena = CenaVista::montar(p, &CenasImportadas::new());
    let caixas_3d = [
        (
            "parede",
            caixa_3d(
                &cena,
                |r| matches!(r, ReferenciaObjeto::Parede { parede } if *parede == o.parede),
            ),
        ),
        (
            "viga",
            caixa_3d(
                &cena,
                |r| matches!(r, ReferenciaObjeto::Viga { viga } if *viga == o.viga),
            ),
        ),
        (
            "pilar",
            caixa_3d(
                &cena,
                |r| matches!(r, ReferenciaObjeto::Pilar { pilar } if *pilar == o.pilar),
            ),
        ),
        (
            "laje",
            caixa_3d(
                &cena,
                |r| matches!(r, ReferenciaObjeto::Laje { laje } if *laje == o.laje),
            ),
        ),
        (
            "escada",
            caixa_3d(
                &cena,
                |r| matches!(r, ReferenciaObjeto::Escada { escada } if *escada == o.escada),
            ),
        ),
    ];
    for (nome, caixa) in caixas_3d {
        match caixa {
            Some(c) => {
                conferir(&mut erros, nome, "3D", &c, &esperado[nome].seis());
            }
            None => erros.push(format!("{nome}: a cena 3D não tem o objeto")),
        }
    }
    let movel_3d = caixa_3d_do_movel(&cena, o.movel);
    conferir(
        &mut erros,
        "movel",
        "3D",
        &movel_3d,
        &esperado["movel"].seis(),
    );

    // ---- IFC: a caixa de cada produto, com os placements compostos. O móvel é a união das chapas.
    let texto = texto_ifc(p);
    let step = Step::ler(&texto);
    let produtos = [
        ("parede", o.parede.uuid()),
        ("viga", o.viga.uuid()),
        ("pilar", o.pilar.uuid()),
        ("laje", o.laje.uuid()),
        ("escada", o.escada.uuid()),
    ];
    for (nome, uuid) in produtos {
        match step.caixa_do_produto(&guid(uuid)) {
            Some(c) => conferir(&mut erros, nome, "IFC", &c, &esperado[nome].seis()),
            None => erros.push(format!("{nome}: o IFC não tem o produto")),
        }
    }
    let [chapa_1, chapa_2] = o.chapas;
    let c1 = step
        .caixa_do_produto(&guid(chapa_1.uuid()))
        .expect("chapa 1 no IFC");
    let c2 = step
        .caixa_do_produto(&guid(chapa_2.uuid()))
        .expect("chapa 2 no IFC");
    conferir(
        &mut erros,
        "movel",
        "IFC",
        &unir6(c1, c2),
        &esperado["movel"].seis(),
    );

    // ---- Corte de prédio: a linha passa pelo meio de cada objeto, na direção que o corta por inteiro
    // na largura dele (ver `linha_de_corte`). A caixa do corte é `[h0, z0, h1, z1]`.
    let z = |nome: &str| esperado[nome].z;

    // Parede: a linha é normal ao eixo, pelo meio; o corte tem a espessura da parede.
    let v = corte(
        p,
        meio_de(PAREDE_A, PAREDE_B),
        normal_de(PAREDE_A, PAREDE_B),
    );
    conferir_corte(
        &mut erros,
        "parede",
        &v,
        camadas::PAREDE,
        [
            MEIA_LINHA - PAREDE_ESPESSURA / 2.0,
            z("parede")[0],
            MEIA_LINHA + PAREDE_ESPESSURA / 2.0,
            z("parede")[1],
        ],
    );

    // Viga: a linha é normal ao eixo, pelo meio; o corte tem a largura da viga.
    let v = corte(p, meio_de(VIGA_A, VIGA_B), normal_de(VIGA_A, VIGA_B));
    conferir_corte(
        &mut erros,
        "viga",
        &v,
        camadas::VIGA,
        [
            MEIA_LINHA - VIGA_LARGURA / 2.0,
            z("viga")[0],
            MEIA_LINHA + VIGA_LARGURA / 2.0,
            z("viga")[1],
        ],
    );

    // Pilar: a linha segue o lado `lx` (girado com o pilar), pelo centro.
    let v = corte(p, PILAR_CENTRO, dir_de(PILAR_GRAUS));
    conferir_corte(
        &mut erros,
        "pilar",
        &v,
        camadas::PILAR,
        [
            MEIA_LINHA - PILAR_LX / 2.0,
            z("pilar")[0],
            MEIA_LINHA + PILAR_LX / 2.0,
            z("pilar")[1],
        ],
    );

    // Laje: a linha segue o lado `u` (girado com a laje), pelo centro: o corte tem 2 x LAJE_MEIO_U.
    let v = corte(p, LAJE_CENTRO, dir_de(LAJE_GRAUS));
    conferir_corte(
        &mut erros,
        "laje",
        &v,
        camadas::LAJE,
        [
            MEIA_LINHA - LAJE_MEIO_U,
            z("laje")[0],
            MEIA_LINHA + LAJE_MEIO_U,
            z("laje")[1],
        ],
    );

    // Escada: o corte sai ao longo da corrida (uma linha perpendicular não corta a escada: a
    // vista só desenha o que tem comprimento sobre a linha). Conferido: o trecho que a escada ocupa
    // na corrida, e a altura: do piso de saída até a cota de chegada (I6, PR 3: o último espelho
    // chega em 2800, como no corte de degraus).
    let fim = fim_da_escada();
    let comp = (fim[0] - ESCADA_INICIO[0]).hypot(fim[1] - ESCADA_INICIO[1]);
    let v = corte(p, meio_de(ESCADA_INICIO, fim), dir_de(ESCADA_GRAUS));
    let escada_no_corte = caixa_no_corte(
        &v,
        camadas::ESCADA,
        [
            MEIA_LINHA - comp / 2.0,
            f64::NEG_INFINITY,
            MEIA_LINHA + comp / 2.0,
            f64::INFINITY,
        ],
    );
    match escada_no_corte {
        Some(c) => {
            conferir(
                &mut erros,
                "escada",
                "corte (corrida)",
                &[c[0], c[2]],
                &[MEIA_LINHA - comp / 2.0, MEIA_LINHA + comp / 2.0],
            );
            conferir(
                &mut erros,
                "escada",
                "corte (altura)",
                &[c[1], c[3]],
                &[0.0, COTA_SUPERIOR],
            );
        }
        None => erros.push("escada em corte: a camada da escada não desenha nada".into()),
    }

    // Móvel: a linha segue o eixo Y do mundo (o X do móvel gira 90 graus), pelo meio do móvel.
    // O móvel tem 800 no X dele, que vira 800 no Y do mundo; o corte tem essa largura.
    let meio = [
        MOVEL_X - (CHAPA_1.1 + CHAPA_2.1) / 2.0,
        MOVEL_Y + CHAPA_1.0 / 2.0,
    ];
    let v = corte(p, meio, [0.0, 1.0]);
    conferir_corte(
        &mut erros,
        "movel",
        &v,
        camadas::MOVEL,
        [
            MEIA_LINHA - CHAPA_1.0 / 2.0,
            z("movel")[0],
            MEIA_LINHA + CHAPA_1.0 / 2.0,
            z("movel")[1],
        ],
    );

    assert!(
        erros.is_empty(),
        "{} divergência(s) entre as vistas:\n{}",
        erros.len(),
        erros.join("\n")
    );
}

// ---- Escadas em L, U e rampa, retas e giradas (PR 3, B) ------------------------------------------

/// Uma escada de teste, com o que cada vista tem de dar. Os números saem da conta à mão, em
/// coordenadas do próprio projeto (já giradas e deslocadas nos casos que pedem).
struct EscadaEsperada {
    nome: &'static str,
    caminho: CaminhoDaEscada,
    degraus: u32,
    tipo: TipoDeEscada,
    /// Cota do nível de chegada (o de saída é 0).
    cota_superior: f64,
    /// Caixa em planta `[xmin, ymin, xmax, ymax]` do que a escada ocupa.
    xy: [f64; 4],
    /// Cota mínima e máxima de cada objeto no 3D e no IFC.
    z: [f64; 2],
    /// Cada piso: o ponto do meio da aresta de frente (na linha do eixo) e a cota do topo.
    pisos: Vec<([f64; 2], f64)>,
    /// Contorno do patamar (vazio se a escada não tem) e a cota dele.
    patamar: Option<(Vec<[f64; 2]>, f64)>,
    /// Pontos que o corte tem de pôr na horizontal, além dos pisos: (ponto da planta, cota, meia
    /// largura no corte). Com meia largura 0 é um vértice (o perfil da rampa); com meia largura, é o
    /// canto de um lance de frente, a `meia` de cada lado do centro dele.
    no_corte: Vec<([f64; 2], f64, f64)>,
    /// Onde o corte corta a escada: o meio da linha e a direção.
    corte: ([f64; 2], [f64; 2]),
    /// Tipo de IFC (`PredefinedType`) que a escada tem de sair.
    predefinido: &'static str,
}

/// Rotação de `graus` em torno da origem, e depois o deslocamento `off`.
fn girar_e_deslocar(p: [f64; 2], graus: f64, off: [f64; 2]) -> [f64; 2] {
    let (sin, cos) = graus.to_radians().sin_cos();
    [
        off[0] + cos * p[0] - sin * p[1],
        off[1] + sin * p[0] + cos * p[1],
    ]
}

/// Os casos: reta, L com patamar igual à largura, L com patamar maior, L que vira para a direita,
/// U com começo e fim alinhados, rampa em L e um L girado e fora do zero. Os pisos de cada lance são
/// o comprimento útil dele dividido pela quantidade de pisos (n - 2 em L e U, n - 1 na reta).
fn casos_de_escada() -> Vec<EscadaEsperada> {
    let p = |x: f64, y: f64| PontoPlanta::novo(x, y);
    let pontos_de_l_w = |f: &dyn Fn([f64; 2]) -> [f64; 2]| -> Vec<[f64; 2]> {
        // Os vértices das peças do L de patamar igual à largura, para a caixa em planta.
        [
            [0.0, -500.0],
            [2500.0, -500.0],
            [2500.0, 500.0],
            [0.0, 500.0],
            [3500.0, -500.0],
            [3500.0, 500.0],
            [3500.0, 3000.0],
            [2500.0, 3000.0],
        ]
        .iter()
        .map(|q| f(*q))
        .collect()
    };
    let caixa = |pts: &[[f64; 2]]| {
        let mut b = [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ];
        for q in pts {
            b[0] = b[0].min(q[0]);
            b[1] = b[1].min(q[1]);
            b[2] = b[2].max(q[0]);
            b[3] = b[3].max(q[1]);
        }
        b
    };
    let identidade = |q: [f64; 2]| q;
    // L com patamar igual à largura: lances de 2500 úteis, 8 pisos cada (18 espelhos, 160 de espelho).
    let piso_l = 2500.0 / 8.0;
    let pisos_l_w: Vec<([f64; 2], f64)> = (1..=8)
        .map(|k| ([piso_l * f64::from(k), 0.0], 160.0 * f64::from(k)))
        .chain((1..=8).map(|k| {
            (
                [3000.0, 500.0 + piso_l * f64::from(k)],
                1440.0 + 160.0 * f64::from(k),
            )
        }))
        .collect();
    let patamar_l_w = vec![
        [2500.0, -500.0],
        [3500.0, -500.0],
        [3500.0, 500.0],
        [2500.0, 500.0],
    ];
    let l_w = EscadaEsperada {
        nome: "L com patamar igual à largura",
        caminho: CaminhoDaEscada::EmL {
            inicio: p(0.0, 0.0),
            canto: p(3000.0, 0.0),
            fim: p(3000.0, 3000.0),
            patamar: 1000.0,
        },
        degraus: 18,
        tipo: TipoDeEscada::Escada,
        cota_superior: 2880.0,
        xy: caixa(&pontos_de_l_w(&identidade)),
        z: [0.0, 2720.0],
        pisos: pisos_l_w.clone(),
        patamar: Some((patamar_l_w.clone(), 1440.0)),
        corte: ([0.0, 0.0], [1.0, 0.0]),
        no_corte: Vec::new(),
        predefinido: "QUARTER_TURN_STAIR",
    };

    // L com patamar maior que a largura (1400): lances de 2300 úteis, 8 pisos cada.
    let piso_p = 2300.0 / 8.0;
    let pisos_p: Vec<([f64; 2], f64)> = (1..=8)
        .map(|k| ([piso_p * f64::from(k), 0.0], 160.0 * f64::from(k)))
        .chain((1..=8).map(|k| {
            (
                [3000.0, 700.0 + piso_p * f64::from(k)],
                1440.0 + 160.0 * f64::from(k),
            )
        }))
        .collect();
    let patamar_p = vec![
        [2300.0, -500.0],
        [3500.0, -500.0],
        [3500.0, 700.0],
        [2500.0, 700.0],
        [2500.0, 500.0],
        [2300.0, 500.0],
    ];
    let l_p = EscadaEsperada {
        nome: "L com patamar maior que a largura",
        caminho: CaminhoDaEscada::EmL {
            inicio: p(0.0, 0.0),
            canto: p(3000.0, 0.0),
            fim: p(3000.0, 3000.0),
            patamar: 1400.0,
        },
        degraus: 18,
        tipo: TipoDeEscada::Escada,
        cota_superior: 2880.0,
        xy: caixa(&[
            [0.0, -500.0],
            [2300.0, -500.0],
            [3500.0, 3000.0],
            [2500.0, 3000.0],
            [0.0, 500.0],
            [3500.0, 700.0],
        ]),
        z: [0.0, 2720.0],
        pisos: pisos_p,
        patamar: Some((patamar_p, 1440.0)),
        corte: ([0.0, 0.0], [1.0, 0.0]),
        no_corte: Vec::new(),
        predefinido: "QUARTER_TURN_STAIR",
    };

    // L que vira para a direita: é o L de cima espelhado em y.
    let pisos_d: Vec<([f64; 2], f64)> = (1..=8)
        .map(|k| ([piso_l * f64::from(k), 0.0], 160.0 * f64::from(k)))
        .chain((1..=8).map(|k| {
            (
                [3000.0, -500.0 - piso_l * f64::from(k)],
                1440.0 + 160.0 * f64::from(k),
            )
        }))
        .collect();
    let l_d = EscadaEsperada {
        nome: "L que vira à direita",
        caminho: CaminhoDaEscada::EmL {
            inicio: p(0.0, 0.0),
            canto: p(3000.0, 0.0),
            fim: p(3000.0, -3000.0),
            patamar: 1000.0,
        },
        degraus: 18,
        tipo: TipoDeEscada::Escada,
        cota_superior: 2880.0,
        xy: caixa(&[
            [0.0, -500.0],
            [2500.0, -500.0],
            [3500.0, -500.0],
            [3500.0, -3000.0],
            [2500.0, -3000.0],
            [0.0, 500.0],
            [3500.0, 500.0],
        ]),
        z: [0.0, 2720.0],
        pisos: pisos_d,
        patamar: Some((
            vec![
                [2500.0, -500.0],
                [3500.0, -500.0],
                [3500.0, 500.0],
                [2500.0, 500.0],
            ],
            1440.0,
        )),
        corte: ([0.0, 0.0], [1.0, 0.0]),
        no_corte: Vec::new(),
        predefinido: "QUARTER_TURN_STAIR",
    };

    // U com começo e fim alinhados: os lances sobem em y, 1000 mm de vão entre eles.
    let pisos_u: Vec<([f64; 2], f64)> = (1..=8)
        .map(|k| ([0.0, piso_l * f64::from(k)], 160.0 * f64::from(k)))
        .chain((1..=8).map(|k| {
            (
                [1000.0, 2500.0 - piso_l * f64::from(k)],
                1440.0 + 160.0 * f64::from(k),
            )
        }))
        .collect();
    let u = EscadaEsperada {
        nome: "U com começo e fim alinhados",
        caminho: CaminhoDaEscada::EmU {
            inicio: p(0.0, 0.0),
            canto1: p(0.0, 3000.0),
            canto2: p(1000.0, 3000.0),
            fim: p(1000.0, 0.0),
            patamar: 1000.0,
        },
        degraus: 18,
        tipo: TipoDeEscada::Escada,
        cota_superior: 2880.0,
        xy: [-500.0, 0.0, 1500.0, 3500.0],
        z: [0.0, 2720.0],
        pisos: pisos_u,
        patamar: Some((
            vec![
                [-500.0, 2500.0],
                [1500.0, 2500.0],
                [1500.0, 3500.0],
                [-500.0, 3500.0],
            ],
            1440.0,
        )),
        corte: ([0.0, 0.0], [1.0, 0.0]),
        no_corte: Vec::new(),
        predefinido: "HALF_TURN_STAIR",
    };

    // Rampa em L: sobe nos lances (0 a 1440 e 1440 a 2880), com o patamar plano em 1440. Não tem
    // degrau. O 3D e o IFC vão 150 abaixo do piso de cada lance (z mínimo de -150).
    let rampa = EscadaEsperada {
        nome: "rampa em L",
        caminho: CaminhoDaEscada::EmL {
            inicio: p(0.0, 0.0),
            canto: p(3000.0, 0.0),
            fim: p(3000.0, 3000.0),
            patamar: 1000.0,
        },
        degraus: 18,
        tipo: TipoDeEscada::Rampa,
        cota_superior: 2880.0,
        xy: [0.0, -500.0, 3500.0, 3000.0],
        z: [-150.0, 2880.0],
        pisos: Vec::new(),
        patamar: Some((
            vec![
                [2500.0, -500.0],
                [3500.0, -500.0],
                [3500.0, 500.0],
                [2500.0, 500.0],
            ],
            1440.0,
        )),
        // Lance 1 de perfil: começo em (0, 0) a 0 e fim em (2500, 0) a 1440. Lance 2 de frente, com o
        // centro em x = 3000 e meia largura de 500 (o lance é perpendicular ao corte).
        no_corte: vec![
            ([0.0, 0.0], 0.0, 0.0),
            ([2500.0, 0.0], 1440.0, 0.0),
            ([3000.0, 1750.0], 1440.0, 500.0),
            ([3000.0, 1750.0], 2880.0, 500.0),
        ],
        corte: ([0.0, 0.0], [1.0, 0.0]),
        predefinido: "QUARTER_TURN_RAMP",
    };

    // Reta de 2800 com 16 espelhos (175): 15 pisos de 186,7. O último piso fica em 2625.
    let piso_r = 2800.0 / 15.0;
    let reta = EscadaEsperada {
        nome: "reta",
        caminho: CaminhoDaEscada::Reta {
            inicio: p(0.0, 0.0),
            fim: p(2800.0, 0.0),
        },
        degraus: 16,
        tipo: TipoDeEscada::Escada,
        cota_superior: 2800.0,
        xy: [0.0, -500.0, 2800.0, 500.0],
        z: [0.0, 2625.0],
        pisos: (1..=15)
            .map(|k| ([piso_r * f64::from(k), 0.0], 175.0 * f64::from(k)))
            .collect(),
        patamar: None,
        corte: ([0.0, 0.0], [1.0, 0.0]),
        no_corte: Vec::new(),
        predefinido: "STRAIGHT_RUN_STAIR",
    };

    // O L de patamar igual à largura girado 30 graus e deslocado (5000, -2000).
    let off = [5000.0, -2000.0];
    let g = 30.0;
    let t = |q: [f64; 2]| girar_e_deslocar(q, g, off);
    let l_girado = EscadaEsperada {
        nome: "L girado e fora do zero",
        caminho: CaminhoDaEscada::EmL {
            inicio: p(t([0.0, 0.0])[0], t([0.0, 0.0])[1]),
            canto: p(t([3000.0, 0.0])[0], t([3000.0, 0.0])[1]),
            fim: p(t([3000.0, 3000.0])[0], t([3000.0, 3000.0])[1]),
            patamar: 1000.0,
        },
        degraus: 18,
        tipo: TipoDeEscada::Escada,
        cota_superior: 2880.0,
        xy: caixa(&pontos_de_l_w(&t)),
        z: [0.0, 2720.0],
        pisos: pisos_l_w.iter().map(|(q, z)| (t(*q), *z)).collect(),
        patamar: Some((patamar_l_w.iter().map(|q| t(*q)).collect(), 1440.0)),
        corte: (t([0.0, 0.0]), [g.to_radians().cos(), g.to_radians().sin()]),
        no_corte: Vec::new(),
        predefinido: "QUARTER_TURN_STAIR",
    };

    vec![reta, l_w, l_p, l_d, u, rampa, l_girado]
}

/// Confere uma escada nas quatro vistas e junta as diferenças em `erros`.
fn conferir_escada(caso: &EscadaEsperada, erros: &mut Vec<String>) {
    let nome = caso.nome;
    let mut projeto = Projeto::novo("Escada de caso");
    let ((terreo, escada), _) = projeto
        .transacao("Montar", |tx| {
            let terreo = tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 2800.0,
                ordem: 0,
                etiquetas: vec![],
            });
            let superior = tx.inserir(Nivel {
                nome: "Superior".into(),
                elevacao: caso.cota_superior,
                pe_direito: 2600.0,
                ordem: 1,
                etiquetas: vec![],
            });
            let escada = tx.inserir(Escada {
                nivel_saida: terreo,
                nivel_chegada: superior,
                caminho: caso.caminho.clone(),
                largura: 1000.0,
                degraus: caso.degraus,
                tipo: caso.tipo,
                fase: Fase::Existente,
                etiquetas: vec![],
            });
            Ok((terreo, escada))
        })
        .expect("montar");
    let uuid = escada.uuid();
    let p = &projeto;

    // ---- Planta: a caixa, uma linha por piso e o contorno do patamar.
    let planta = gerar_planta(p, Escopo::Nivel(Some(terreo)), &ParametrosVista::default());
    let do_objeto = |v: &Vista, e: &modelo::Entidade2D| v.origens.get(&e.id) == Some(&uuid);
    // A caixa é a da escada (camada ESCADA). A linha de corte de 1500 (camada EIXO) passa 60 de
    // cada lado da escada, e não é o corpo dela.
    let mut caixa: Option<[f64; 4]> = None;
    for e in planta
        .documento
        .modelo
        .iter()
        .filter(|e| e.comuns.camada == camadas::ESCADA && do_objeto(&planta, e))
    {
        let Some(c) = envolver_entidade(e) else {
            continue;
        };
        let b = [c.min.x, c.min.y, c.max.x, c.max.y];
        caixa = Some(match caixa {
            None => b,
            Some(a) => [
                a[0].min(b[0]),
                a[1].min(b[1]),
                a[2].max(b[2]),
                a[3].max(b[3]),
            ],
        });
    }
    match caixa {
        Some(c) => conferir(erros, nome, "planta", &c, &caso.xy),
        None => erros.push(format!("{nome}: a planta não desenha a escada")),
    }
    // Os segmentos da escada na planta: as linhas de degrau e as arestas das polilinhas. Cada piso
    // tem de ter uma aresta que passa pelo ponto dele no eixo. O último degrau de um lance que acaba no
    // patamar é a aresta do patamar (MEN-5), que pode ser mais longa que o degrau: passa por ele também.
    let mut segmentos: Vec<((f64, f64), (f64, f64))> = Vec::new();
    for e in planta
        .documento
        .modelo
        .iter()
        .filter(|e| e.comuns.camada == camadas::ESCADA && do_objeto(&planta, e))
    {
        match &e.forma {
            modelo::Forma2D::Linha(l) => {
                segmentos.push(((l.inicio.x, l.inicio.y), (l.fim.x, l.fim.y)));
            }
            modelo::Forma2D::Polilinha(pl) => {
                let v: Vec<(f64, f64)> = pl.vertices.iter().map(|q| (q.x, q.y)).collect();
                for i in 0..v.len().saturating_sub(1) {
                    segmentos.push((v[i], v[i + 1]));
                }
                if pl.fechada && v.len() > 2 {
                    segmentos.push((v[v.len() - 1], v[0]));
                }
            }
            _ => {}
        }
    }
    let dist_ao_segmento = |q: (f64, f64), a: (f64, f64), b: (f64, f64)| {
        let (ex, ey) = (b.0 - a.0, b.1 - a.1);
        let den = ex * ex + ey * ey;
        let t = if den > 0.0 {
            (((q.0 - a.0) * ex + (q.1 - a.1) * ey) / den).clamp(0.0, 1.0)
        } else {
            0.0
        };
        (q.0 - a.0 - ex * t).hypot(q.1 - a.1 - ey * t)
    };
    for ([x, y], _) in &caso.pisos {
        if !segmentos
            .iter()
            .any(|&(a, b)| dist_ao_segmento((*x, *y), a, b) <= TOL)
        {
            erros.push(format!(
                "{nome}: a planta não tem o piso em ({x:.1}, {y:.1})"
            ));
        }
    }
    if let Some((contorno, _)) = &caso.patamar {
        let vertices: Vec<(f64, f64)> = planta
            .documento
            .modelo
            .iter()
            .filter(|e| e.comuns.camada == camadas::ESCADA && do_objeto(&planta, e))
            .flat_map(|e| match &e.forma {
                modelo::Forma2D::Polilinha(pl) => {
                    pl.vertices.iter().map(|v| (v.x, v.y)).collect::<Vec<_>>()
                }
                _ => Vec::new(),
            })
            .collect();
        for [x, y] in contorno {
            if !vertices
                .iter()
                .any(|(vx, vy)| (vx - x).abs() <= TOL && (vy - y).abs() <= TOL)
            {
                erros.push(format!(
                    "{nome}: a planta não tem a quina do patamar ({x:.1}, {y:.1})"
                ));
            }
        }
    }

    // ---- Corte: as cotas dos pisos e do patamar aparecem nas linhas da escada.
    let (meio, dir) = caso.corte;
    let vista_corte = corte(p, meio, dir);
    let mut cotas: Vec<f64> = Vec::new();
    // O projeto de cada caso tem uma escada só, então a camada inteira é dela.
    for e in vista_corte
        .documento
        .modelo
        .iter()
        .filter(|e| e.comuns.camada == camadas::ESCADA)
    {
        match &e.forma {
            modelo::Forma2D::Polilinha(pl) => cotas.extend(pl.vertices.iter().map(|v| v.y)),
            modelo::Forma2D::Linha(l) => {
                cotas.push(l.inicio.y);
                cotas.push(l.fim.y);
            }
            _ => {}
        }
    }
    let mut niveis: Vec<f64> = caso.pisos.iter().map(|(_, z)| *z).collect();
    if let Some((_, z)) = caso.patamar {
        niveis.push(z);
        if caso.tipo == TipoDeEscada::Escada {
            niveis.push(z - 150.0);
        }
    }
    if caso.tipo == TipoDeEscada::Rampa {
        niveis.push(caso.z[1]);
    }
    for z in niveis {
        if !cotas.iter().any(|c| (c - z).abs() <= TOL) {
            erros.push(format!("{nome}: o corte não tem a cota {z:.1}"));
        }
    }

    // ---- Corte: a posição horizontal. Cada piso, a quina do patamar e os pontos `no_corte` têm de cair
    // no x que a conta dá: a projeção sobre a linha de corte, contada do começo dela (IMP-4).
    let (inicio_corte, _) = linha_de_corte(meio, dir);
    let x_do_corte =
        |q: [f64; 2]| (q[0] - inicio_corte.x) * dir[0] + (q[1] - inicio_corte.y) * dir[1];
    let mut vertices_corte: Vec<(f64, f64)> = Vec::new();
    let mut meios_corte: Vec<(f64, f64)> = Vec::new();
    for e in vista_corte
        .documento
        .modelo
        .iter()
        .filter(|e| e.comuns.camada == camadas::ESCADA)
    {
        match &e.forma {
            modelo::Forma2D::Polilinha(pl) => {
                vertices_corte.extend(pl.vertices.iter().map(|v| (v.x, v.y)));
            }
            modelo::Forma2D::Linha(l) => {
                vertices_corte.push((l.inicio.x, l.inicio.y));
                vertices_corte.push((l.fim.x, l.fim.y));
                meios_corte.push((
                    (l.inicio.x + l.fim.x) / 2.0,
                    (l.inicio.y + l.fim.y) / 2.0,
                ));
            }
            _ => {}
        }
    }
    let tem_no_corte = |x: f64, z: f64| {
        let perto_de = |&(vx, vz): &(f64, f64)| (vx - x).abs() <= TOL && (vz - z).abs() <= TOL;
        vertices_corte.iter().any(perto_de) || meios_corte.iter().any(perto_de)
    };
    for ([x, y], z) in &caso.pisos {
        let xc = x_do_corte([*x, *y]);
        if !tem_no_corte(xc, *z) {
            erros.push(format!(
                "{nome}: o corte não põe o piso em x {xc:.1} na cota {z:.1}"
            ));
        }
    }
    if let Some((contorno, z)) = &caso.patamar {
        let xs: Vec<f64> = contorno.iter().map(|q| x_do_corte(*q)).collect();
        let x0 = xs.iter().copied().fold(f64::INFINITY, f64::min);
        let x1 = xs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        for x in [x0, x1] {
            if !tem_no_corte(x, *z) {
                erros.push(format!(
                    "{nome}: o corte não põe a quina do patamar em x {x:.1} na cota {z:.1}"
                ));
            }
        }
    }
    for (q, z, meia) in &caso.no_corte {
        let xc = x_do_corte(*q);
        let xs = if *meia > 0.0 {
            vec![xc - meia, xc + meia]
        } else {
            vec![xc]
        };
        for x in xs {
            if !tem_no_corte(x, *z) {
                erros.push(format!(
                    "{nome}: o corte não põe o ponto em x {x:.1} na cota {z:.1}"
                ));
            }
        }
    }

    // ---- 3D: a caixa, a quina de cada piso e a do patamar.
    let cena = CenaVista::montar(p, &CenasImportadas::new());
    match caixa_3d(
        &cena,
        |r| matches!(r, ReferenciaObjeto::Escada { escada: e } if *e == escada),
    ) {
        Some(c) => conferir(
            erros,
            nome,
            "3D",
            &c,
            &[
                caso.xy[0], caso.xy[1], caso.z[0], caso.xy[2], caso.xy[3], caso.z[1],
            ],
        ),
        None => erros.push(format!("{nome}: a cena 3D não tem a escada")),
    }
    if let Some(obj) = cena
        .objetos
        .iter()
        .find(|o| matches!(o.referencia, ReferenciaObjeto::Escada { escada: e } if e == escada))
    {
        let vs = &obj.malha.posicoes;
        let meia = 500.0;
        for ([x, y], z) in &caso.pisos {
            // A quina do piso: a 500 do eixo, na aresta de frente, no topo dele.
            let achou = vs.iter().any(|v| {
                (v[2] - z).abs() <= TOL
                    && (((v[0] - x).powi(2) + (v[1] - y).powi(2)).sqrt() - meia).abs() <= TOL
            });
            if !achou {
                erros.push(format!(
                    "{nome}: o 3D não tem a quina do piso em ({x:.1}, {y:.1}) a {z:.1}"
                ));
            }
        }
        if let Some((contorno, z)) = &caso.patamar {
            for [x, y] in contorno {
                let no_topo = vs.iter().any(|v| {
                    (v[0] - x).abs() <= TOL && (v[1] - y).abs() <= TOL && (v[2] - z).abs() <= TOL
                });
                if !no_topo {
                    erros.push(format!(
                        "{nome}: o 3D não tem a quina do patamar ({x:.1}, {y:.1})"
                    ));
                }
            }
        }
    }

    // ---- IFC: a caixa do produto e o tipo predefinido (STRAIGHT_RUN, QUARTER_TURN ou HALF_TURN).
    let texto = texto_ifc(p);
    let step = Step::ler(&texto);
    match step.caixa_do_produto(&guid(uuid)) {
        Some(c) => conferir(
            erros,
            nome,
            "IFC",
            &c,
            &[
                caso.xy[0], caso.xy[1], caso.z[0], caso.xy[2], caso.xy[3], caso.z[1],
            ],
        ),
        None => erros.push(format!("{nome}: o IFC não tem o produto")),
    }
    if !texto.contains(caso.predefinido) {
        erros.push(format!("{nome}: o IFC não tem o tipo {}", caso.predefinido));
    }
}

/// Cada caso de escada bate nas quatro vistas, com a conta feita à mão.
#[test]
fn escadas_em_l_u_rampa_e_girada_batem_em_todas_as_vistas() {
    let mut erros: Vec<String> = Vec::new();
    for caso in casos_de_escada() {
        conferir_escada(&caso, &mut erros);
    }
    assert!(
        erros.is_empty(),
        "{} divergência(s):\n{}",
        erros.len(),
        erros.join("\n")
    );
}
