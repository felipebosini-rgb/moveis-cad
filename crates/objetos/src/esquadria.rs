//! Esquadrias em 3D (PR 8 da biblioteca de objetos): a porta ou a janela que o vão da parede recebe,
//! com a folha do tipo dela. Função pura, sem tela nem disco.
//!
//! # Referencial
//!
//! Milímetros, na parede já alinhada como a cena alinha as paredes: `x` vai do início do vão até o
//! fim dele (ao longo do eixo da parede), `y` vai da face `-n` (y = 0) à face `+n` (y = espessura) e
//! `z` sobe a partir do peitoril (z = 0 é a base do vão). Quem chama soma a posição do vão e o
//! peitoril, e aplica a transformação da parede.
//!
//! # Lado da dobradiça
//!
//! A mesma regra da planta (`cad2d`, `planta::desenhar_porta_de_giro`): a dobradiça à esquerda, olhando
//! do lado de referência, fica no fim do eixo quando o lado de referência é `+n` (e vice-versa); a
//! folha abre para o lado de referência quando `abre_para_referencia`. Porta com mais de duas folhas
//! desenha duas, como a planta (giro em dupla, correr em dois trilhos).
//!
//! # Medidas hostis
//!
//! Batente e folha são reduzidos por regra escrita (ver as constantes). Se nem assim cabe uma folha
//! de [`FOLHA_MINIMA`], o vão recebe uma peça simples que ocupa o próprio vão. Nunca sai peça para fora
//! do vão, nem face invertida.

use importador::Formato;
use importador::candidatas::Triangulo;
use importador::cena::{Cena, Eixo, Malha, Material, No};
use modelo::{
    COORDENADA_MAXIMA, DetalheDaEsquadria, LadoPorta, SentidoAbertura, TipoAbertura, TipoDeFolha,
};

type P3 = [f64; 3];

/// Espessura máxima da folha, em mm (a da planta).
const FOLHA_MAX: f64 = 40.0;
/// Largura máxima do batente, em mm.
const MARCO_MAX: f64 = 50.0;
/// Folga entre a folha e o batente, e entre folhas, em mm.
const FOLGA: f64 = 2.0;
/// Folga entre duas peças que se encostariam (evita faces coincidentes), em mm.
const DELTA: f64 = 0.5;
/// Folga da porta até o piso, em mm.
const FOLGA_DO_PISO: f64 = 10.0;
/// Largura máxima do caixilho (perfil da folha de janela), em mm.
const CAIXILHO_MAX: f64 = 40.0;
/// Largura máxima do caixilho de cada lâmina de basculante, em mm: perfil fino, para o vidro ocupar ao
/// menos 70% da altura da lâmina em medida comum.
const CAIXILHO_DA_LAMINA_MAX: f64 = 12.0;
/// Espessura máxima do vidro, em mm.
const VIDRO_MAX: f64 = 6.0;
/// Sobreposição das folhas de correr em trilhos diferentes, em mm.
const SOBREPOSICAO: f64 = 60.0;
/// Fresta máxima das folhas que se abrem (maxim-ar, basculante e sanfonada), em graus.
const FRESTA_MAX_GRAUS: f64 = 10.0;
/// Dobradiça: largura no batente da folha, altura e saliência para fora da folha, em mm.
const DOBRADICA_LARGURA: f64 = 12.0;
const DOBRADICA_ALTURA: f64 = 40.0;
const DOBRADICA_SALIENCIA: f64 = 10.0;
/// Pino do eixo recuado (pivotante): lado do pino, em mm (limitado a um terço da altura da folha).
const PINO_LADO: f64 = 8.0;
/// Peça embutida na folha, para o encontro ser sólido e sem aresta comum, em mm (limitada à metade da
/// espessura da folha).
const EMBUTIDO: f64 = 1.0;
/// Menor largura ou altura de uma folha; abaixo disso o vão vira peça simples.
const FOLHA_MINIMA: f64 = 5.0;
/// Medida mínima de uma caixa, em mm: abaixo, a peça não sai.
const CAIXA_MINIMA: f64 = 1e-6;
/// Altura (mm) de uma lâmina de basculante acima da qual se acrescenta uma lâmina.
const LAMINA_POR: f64 = 100.0;

/// Material de uma peça: o que o desenho escolhe (o material do detalhe, o vidro, o metal).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Papel {
    /// Batente (marco) da esquadria.
    Marco,
    /// Folha, caixilho ou painel: o material do detalhe, ou branco.
    Folha,
    /// Vidro translúcido.
    Vidro,
    /// Dobradiça, maçaneta e pino.
    Metal,
}

/// Uma peça da esquadria: nome, papel e os triângulos (em mm, no referencial do vão).
#[derive(Clone, Debug, PartialEq)]
pub struct PecaDaEsquadria {
    pub nome: &'static str,
    pub papel: Papel,
    pub triangulos: Vec<[P3; 3]>,
}

/// A esquadria inteira. Vazia para um vão sem folha.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Esquadria {
    pub pecas: Vec<PecaDaEsquadria>,
}

impl Esquadria {
    /// Quantos triângulos a esquadria tem.
    pub fn triangulos(&self) -> usize {
        self.pecas.iter().map(|p| p.triangulos.len()).sum()
    }

    /// `true` se não há nada a desenhar (vão sem folha).
    pub fn e_vazia(&self) -> bool {
        self.pecas.is_empty()
    }
}

/// O que a função precisa: tipo da abertura, detalhe (folha e nº de folhas), medidas do vão, o sentido
/// e o lado de referência da parede (`referencia_positiva`: `true` se é `+n`).
#[derive(Clone, Copy, Debug)]
pub struct EntradaDaEsquadria<'a> {
    pub tipo: TipoAbertura,
    pub detalhe: Option<&'a DetalheDaEsquadria>,
    pub largura: f64,
    pub altura: f64,
    /// Espessura da parede, em mm.
    pub espessura: f64,
    pub sentido: Option<SentidoAbertura>,
    pub referencia_positiva: bool,
}

/// Medida que a função recusa.
#[derive(Clone, Debug, PartialEq)]
pub enum ErroDeEsquadria {
    NaoFinito { campo: &'static str },
    NaoPositivo { campo: &'static str },
    Absurda { campo: &'static str },
}

impl std::fmt::Display for ErroDeEsquadria {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ErroDeEsquadria::NaoFinito { campo } => {
                write!(f, "a {campo} da esquadria é um número que não vale")
            }
            ErroDeEsquadria::NaoPositivo { campo } => {
                write!(f, "a {campo} da esquadria precisa ser maior que zero")
            }
            ErroDeEsquadria::Absurda { campo } => {
                write!(f, "a {campo} da esquadria passa de 1.000 km")
            }
        }
    }
}

impl std::error::Error for ErroDeEsquadria {}

/// A malha da esquadria no referencial do vão (ver a documentação do módulo).
///
/// Vão sem folha dá esquadria vazia. Medida que não é finita, não é positiva ou passa de 1.000 km
/// é recusada com [`ErroDeEsquadria`].
pub fn esquadria(entrada: &EntradaDaEsquadria<'_>) -> Result<Esquadria, ErroDeEsquadria> {
    validar(entrada)?;
    if entrada.tipo == TipoAbertura::Vao {
        return Ok(Esquadria::default());
    }
    let (folha, folhas) = folha_e_numero(entrada);
    let vao = Vao::novo(entrada);
    let mut montagem = Montagem::default();
    let coube = if vao.area().largura() < FOLHA_MINIMA || vao.area().altura() < FOLHA_MINIMA {
        false
    } else {
        marco(&vao, &mut montagem);
        match folha {
            TipoDeFolha::Giro => giro(&vao, folhas, &mut montagem),
            TipoDeFolha::Correr => correr(&vao, folhas, &mut montagem),
            TipoDeFolha::Pivotante => pivotante(&vao, &mut montagem),
            TipoDeFolha::Fixa => fixa(&vao, folhas, &mut montagem),
            TipoDeFolha::Basculante => basculante(&vao, &mut montagem),
            TipoDeFolha::MaximAr => maxim_ar(&vao, folhas, &mut montagem),
            TipoDeFolha::Sanfonada => sanfonada(&vao, folhas, &mut montagem),
        }
    };
    if !coube {
        // Medida que não cabe nem reduzida: uma peça simples, que ocupa o próprio vão.
        montagem = Montagem::default();
        montagem.caixa(
            "Peça simples",
            Papel::Folha,
            Caixa {
                x: (0.0, vao.l),
                y: (vao.yc() - vao.t / 2.0, vao.yc() + vao.t / 2.0),
                z: (0.0, vao.h),
            },
            None,
        );
    }
    Ok(Esquadria {
        pecas: montagem.pecas,
    })
}

/// A esquadria como cena do importador (um nó e uma malha por peça), para o exame de inspeção e o GLB.
pub fn cena_da_esquadria(e: &Esquadria) -> Cena {
    // Só entram os materiais que alguma peça usa (sem material sobrando, o exame não acusa nada).
    let mut papeis: Vec<Papel> = Vec::new();
    for peca in &e.pecas {
        if !papeis.contains(&peca.papel) {
            papeis.push(peca.papel);
        }
    }
    let materiais: Vec<Material> = papeis.iter().map(|p| material_do_papel(*p)).collect();
    let identidade = [
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ];
    let mut nos = Vec::with_capacity(e.pecas.len());
    let mut malhas = Vec::with_capacity(e.pecas.len());
    for (i, peca) in e.pecas.iter().enumerate() {
        let material = papeis.iter().position(|p| *p == peca.papel);
        malhas.push(Malha {
            nome: Some(peca.nome.to_owned()),
            triangulos: peca
                .triangulos
                .iter()
                .map(|t| Triangulo {
                    posicoes: *t,
                    uvs: None,
                    uv_para_veio: true,
                    material,
                })
                .collect(),
            extras: None,
        });
        nos.push(No {
            indice_origem: i,
            nome: Some(peca.nome.to_owned()),
            pai: None,
            filhos: Vec::new(),
            matriz_local: identidade,
            matriz_global: identidade,
            malha: Some(i),
            extras: None,
            candidata: None,
            corpos: Vec::new(),
        });
    }
    let raizes = (0..nos.len()).collect();
    Cena {
        formato: Formato::Glb,
        nos,
        raizes,
        malhas,
        materiais,
        texturas: Vec::new(),
        mm_por_unidade: 1.0,
        unidade_informada: true,
        eixo_para_cima: Eixo::Z,
        avisos: Vec::new(),
        ocorrencias: Vec::new(),
        gerador: Some("Axiordos Arq".to_owned()),
        extras: None,
        medicao_incompleta: None,
    }
}

fn material_do_papel(papel: Papel) -> Material {
    let (nome, cor, vidro) = match papel {
        Papel::Marco | Papel::Folha => ("Esquadria", [0.95, 0.95, 0.94, 1.0], false),
        Papel::Vidro => ("Vidro", [0.80, 0.90, 0.92, 0.35], true),
        Papel::Metal => ("Metal", [0.75, 0.76, 0.78, 1.0], false),
    };
    Material {
        nome: Some(nome.to_owned()),
        cor_base: cor,
        textura_cor_base: None,
        opacidade: if vidro { 0.35 } else { 1.0 },
        vidro,
        extras: None,
    }
}

fn validar(e: &EntradaDaEsquadria<'_>) -> Result<(), ErroDeEsquadria> {
    for (campo, valor) in [
        ("largura", e.largura),
        ("altura", e.altura),
        ("espessura", e.espessura),
    ] {
        if !valor.is_finite() {
            return Err(ErroDeEsquadria::NaoFinito { campo });
        }
        if valor <= 0.0 {
            return Err(ErroDeEsquadria::NaoPositivo { campo });
        }
        if valor > COORDENADA_MAXIMA {
            return Err(ErroDeEsquadria::Absurda { campo });
        }
    }
    Ok(())
}

/// O tipo de folha e o nº de folhas a desenhar. Sem detalhe: porta é giro de uma folha, janela é correr
/// de duas. Porta de giro ou de correr tem no máximo duas folhas (a planta desenha duas).
fn folha_e_numero(e: &EntradaDaEsquadria<'_>) -> (TipoDeFolha, usize) {
    let porta = e.tipo == TipoAbertura::Porta;
    let (folha, n) = match e.detalhe {
        Some(d) => (d.folha, usize::from(d.folhas.clamp(1, 8))),
        None if porta => (TipoDeFolha::Giro, 1),
        None => (TipoDeFolha::Correr, 2),
    };
    let n = match folha {
        TipoDeFolha::Giro => n.min(2),
        TipoDeFolha::Correr if porta => n.min(2),
        TipoDeFolha::Basculante | TipoDeFolha::Pivotante => 1,
        _ => n,
    };
    (folha, n)
}

/// Uma caixa alinhada aos eixos (antes de qualquer giro).
#[derive(Clone, Copy, Debug)]
struct Caixa {
    x: (f64, f64),
    y: (f64, f64),
    z: (f64, f64),
}

impl Caixa {
    fn valida(&self) -> bool {
        [self.x, self.y, self.z]
            .iter()
            .all(|(a, b)| b - a > CAIXA_MINIMA)
    }
}

#[derive(Clone, Copy, Debug)]
enum Eixo2 {
    X,
    Z,
}

/// Um giro de `angulo` radianos em torno do eixo `eixo` que passa por `pivo`.
#[derive(Clone, Copy, Debug)]
struct Giro {
    eixo: Eixo2,
    pivo: P3,
    angulo: f64,
}

impl Giro {
    fn aplicar(&self, p: P3) -> P3 {
        let (s, c) = self.angulo.sin_cos();
        let (dx, dy, dz) = (
            p[0] - self.pivo[0],
            p[1] - self.pivo[1],
            p[2] - self.pivo[2],
        );
        match self.eixo {
            // Gira no plano y-z: o ponto abaixo do pivô (dz < 0) vai para +y quando o ângulo é positivo.
            Eixo2::X => [
                p[0],
                self.pivo[1] + dy * c - dz * s,
                self.pivo[2] + dy * s + dz * c,
            ],
            Eixo2::Z => [
                self.pivo[0] + dx * c - dy * s,
                self.pivo[1] + dx * s + dy * c,
                p[2],
            ],
        }
    }
}

fn girar(p: P3, giro: Option<Giro>) -> P3 {
    giro.map_or(p, |g| g.aplicar(p))
}

/// Os seis lados de uma caixa, cada um em dois triângulos, com a normal para fora.
fn triangulos_da_caixa(c: &Caixa, giro: Option<Giro>, saida: &mut Vec<[P3; 3]>) {
    let ((x0, x1), (y0, y1), (z0, z1)) = (c.x, c.y, c.z);
    let canto = |i: usize| -> P3 {
        girar(
            [
                if i & 1 == 0 { x0 } else { x1 },
                if i & 2 == 0 { y0 } else { y1 },
                if i & 4 == 0 { z0 } else { z1 },
            ],
            giro,
        )
    };
    let centro = girar([(x0 + x1) / 2.0, (y0 + y1) / 2.0, (z0 + z1) / 2.0], giro);
    const FACES: [[usize; 4]; 6] = [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ];
    for f in FACES {
        let pts = [canto(f[0]), canto(f[1]), canto(f[2]), canto(f[3])];
        poligono(&pts, centro, saida);
    }
}

/// Um quadrilátero plano e convexo, em dois triângulos, com a normal apontando para fora de `centro`.
fn poligono(pts: &[P3; 4], centro: P3, saida: &mut Vec<[P3; 3]>) {
    for i in 1..3 {
        let mut tri = [pts[0], pts[i], pts[i + 1]];
        let n = cruz(sub(tri[1], tri[0]), sub(tri[2], tri[0]));
        if n == [0.0; 3] {
            continue;
        }
        let meio = [
            (tri[0][0] + tri[1][0] + tri[2][0]) / 3.0,
            (tri[0][1] + tri[1][1] + tri[2][1]) / 3.0,
            (tri[0][2] + tri[1][2] + tri[2][2]) / 3.0,
        ];
        if dot(n, sub(meio, centro)) < 0.0 {
            tri.swap(1, 2);
        }
        saida.push(tri);
    }
}

fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cruz(a: P3, b: P3) -> P3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// As peças por nome e papel. Cada caixa entra na peça do mesmo nome e papel.
#[derive(Default)]
struct Montagem {
    pecas: Vec<PecaDaEsquadria>,
}

impl Montagem {
    fn caixa(&mut self, nome: &'static str, papel: Papel, c: Caixa, giro: Option<Giro>) {
        if !c.valida() {
            return;
        }
        let i = match self
            .pecas
            .iter()
            .position(|p| p.nome == nome && p.papel == papel)
        {
            Some(i) => i,
            None => {
                self.pecas.push(PecaDaEsquadria {
                    nome,
                    papel,
                    triangulos: Vec::new(),
                });
                self.pecas.len() - 1
            }
        };
        triangulos_da_caixa(&c, giro, &mut self.pecas[i].triangulos);
    }
}

/// Um retângulo de folha no plano da parede: de `xa` a `xb` e de `za` a `zb`.
#[derive(Clone, Copy, Debug)]
struct Retangulo {
    xa: f64,
    xb: f64,
    za: f64,
    zb: f64,
}

impl Retangulo {
    fn largura(&self) -> f64 {
        self.xb - self.xa
    }

    fn altura(&self) -> f64 {
        self.zb - self.za
    }
}

/// As medidas do vão, o batente, a área das folhas e o lado de abrir.
struct Vao {
    /// Largura, altura e espessura do vão.
    l: f64,
    h: f64,
    e: f64,
    porta: bool,
    /// Largura do batente (0: sem batente).
    marco: f64,
    /// Área das folhas: dentro do batente, com a folga.
    x0: f64,
    x1: f64,
    z0: f64,
    z1: f64,
    /// Espessura da folha.
    t: f64,
    /// A dobradiça à esquerda (olhando do lado de referência) fica no fim do eixo.
    dobradica_no_fim: bool,
    /// A folha abre para o lado `+y`.
    abre_alto: bool,
}

impl Vao {
    fn novo(e: &EntradaDaEsquadria<'_>) -> Self {
        let (l, h, ep) = (e.largura, e.altura, e.espessura);
        let porta = e.tipo == TipoAbertura::Porta;
        let marco = {
            let m = MARCO_MAX.min(l / 6.0).min(h / 6.0);
            if m >= 0.5 { m } else { 0.0 }
        };
        let (dobradica, para_referencia) = e.sentido.map_or((LadoPorta::Esquerda, true), |s| {
            (s.dobradica, s.abre_para_referencia)
        });
        let dobradica_no_fim = (dobradica == LadoPorta::Esquerda) == e.referencia_positiva;
        let abre_alto = para_referencia == e.referencia_positiva;
        // Espessura da folha: a da planta (no máximo), mas que cabe na parede: com folga na parede
        // estreita (parede de 20 mm) e sem engrossar com a parede (I4 da revisão do PR 8).
        let t = FOLHA_MAX.min((ep / 2.0 - 1.0).max(ep / 4.0));
        let x0 = marco + FOLGA;
        let x1 = l - marco - FOLGA;
        let (z0, z1) = if porta {
            (FOLGA_DO_PISO.min(h / 20.0), h - marco - FOLGA)
        } else {
            (marco + FOLGA, h - marco - FOLGA)
        };
        Vao {
            l,
            h,
            e: ep,
            porta,
            marco,
            x0,
            x1,
            z0,
            z1,
            t,
            dobradica_no_fim,
            abre_alto,
        }
    }

    fn yc(&self) -> f64 {
        self.e / 2.0
    }

    fn area(&self) -> Retangulo {
        Retangulo {
            xa: self.x0,
            xb: self.x1,
            za: self.z0,
            zb: self.z1,
        }
    }

    /// Lado de abrir em sinal: `+1` para `+y`, `-1` para `-y`.
    fn sinal_de_abrir(&self) -> f64 {
        if self.abre_alto { 1.0 } else { -1.0 }
    }

    /// Lado da dobradiça à esquerda da folha (no `xa`), como a planta a põe.
    fn dobradica_esquerda(&self) -> bool {
        !self.dobradica_no_fim
    }
}

/// O batente: montantes dos lados, verga e, nas janelas, peitoril. Cada peça fica dentro do vão, com
/// um meio milímetro de folga entre elas (sem faces coincidentes).
fn marco(v: &Vao, m: &mut Montagem) {
    if v.marco <= 0.0 {
        return;
    }
    let (mm, d) = (v.marco, DELTA);
    let y = (0.0, v.e);
    let borda = |x: (f64, f64), z: (f64, f64)| Caixa { x, y, z };
    m.caixa("Batente", Papel::Marco, borda((0.0, mm), (0.0, v.h)), None);
    m.caixa(
        "Batente",
        Papel::Marco,
        borda((v.l - mm, v.l), (0.0, v.h)),
        None,
    );
    m.caixa(
        "Batente",
        Papel::Marco,
        borda((mm + d, v.l - mm - d), (v.h - mm, v.h)),
        None,
    );
    if !v.porta {
        m.caixa(
            "Batente",
            Papel::Marco,
            borda((mm + d, v.l - mm - d), (0.0, mm)),
            None,
        );
    }
}

/// Folha de porta (uma peça sólida) ou de janela (caixilho com vidro), no retângulo `r`, centrada na
/// banda `yc` com a espessura da folha.
fn folha(v: &Vao, m: &mut Montagem, r: Retangulo, yc: f64, giro: Option<Giro>) {
    folha_de(v, m, r, yc, v.t, CAIXILHO_MAX, giro);
}

/// A folha de [`folha`] com a espessura `t` e a largura de caixilho até `cw_max` dadas (a lâmina de
/// basculante tem perfil mais fino).
fn folha_de(
    v: &Vao,
    m: &mut Montagem,
    r: Retangulo,
    yc: f64,
    t: f64,
    cw_max: f64,
    giro: Option<Giro>,
) {
    let (y0, y1) = (yc - t / 2.0, yc + t / 2.0);
    if v.porta {
        m.caixa(
            "Folha",
            Papel::Folha,
            Caixa {
                x: (r.xa, r.xb),
                y: (y0, y1),
                z: (r.za, r.zb),
            },
            giro,
        );
        return;
    }
    let cw = cw_max.min(r.largura() / 4.0).min(r.altura() / 4.0);
    let gt = VIDRO_MAX.min(t / 3.0);
    if cw >= 1.0 {
        // Quatro perfis; o de cima e o de baixo são da largura toda, os laterais ficam entre eles,
        // com meio milímetro de folga (sem faces coincidentes).
        let y = (y0, y1);
        m.caixa(
            "Caixilho",
            Papel::Folha,
            Caixa {
                x: (r.xa, r.xb),
                y,
                z: (r.zb - cw, r.zb),
            },
            giro,
        );
        m.caixa(
            "Caixilho",
            Papel::Folha,
            Caixa {
                x: (r.xa, r.xb),
                y,
                z: (r.za, r.za + cw),
            },
            giro,
        );
        m.caixa(
            "Caixilho",
            Papel::Folha,
            Caixa {
                x: (r.xa, r.xa + cw),
                y,
                z: (r.za + cw + DELTA, r.zb - cw - DELTA),
            },
            giro,
        );
        m.caixa(
            "Caixilho",
            Papel::Folha,
            Caixa {
                x: (r.xb - cw, r.xb),
                y,
                z: (r.za + cw + DELTA, r.zb - cw - DELTA),
            },
            giro,
        );
        // Vidro dentro do caixilho, com 1 mm de folga.
        m.caixa(
            "Vidro",
            Papel::Vidro,
            Caixa {
                x: (r.xa + cw + 1.0, r.xb - cw - 1.0),
                y: (yc - gt / 2.0, yc + gt / 2.0),
                z: (r.za + cw + 1.0, r.zb - cw - 1.0),
            },
            giro,
        );
    } else {
        m.caixa(
            "Vidro",
            Papel::Vidro,
            Caixa {
                x: (r.xa + DELTA, r.xb - DELTA),
                y: (yc - gt / 2.0, yc + gt / 2.0),
                z: (r.za + DELTA, r.zb - DELTA),
            },
            giro,
        );
    }
}

/// Dobradiças: duas placas no batente da folha, do lado de abrir. A saliência não passa da espessura
/// da parede.
fn dobradicas(v: &Vao, m: &mut Montagem, r: Retangulo, esquerda: bool) {
    let salto = ((v.e - v.t) / 2.0).min(DOBRADICA_SALIENCIA);
    if salto < 1.0 {
        return;
    }
    let lw = DOBRADICA_LARGURA.min(r.largura() / 4.0);
    let alt = DOBRADICA_ALTURA.min(r.altura() / 10.0);
    let x = if esquerda {
        (r.xa, r.xa + lw)
    } else {
        (r.xb - lw, r.xb)
    };
    let yc = v.yc();
    let face = yc + v.t / 2.0;
    let emb = EMBUTIDO.min(v.t / 2.0);
    let y = if v.sinal_de_abrir() > 0.0 {
        (face - emb, face + salto)
    } else {
        (2.0 * yc - face - salto, 2.0 * yc - face + emb)
    };
    for frac in [0.15, 0.85] {
        let z0 = r.za + r.altura() * frac - alt / 2.0;
        m.caixa(
            "Dobradiça",
            Papel::Metal,
            Caixa {
                x,
                y,
                z: (z0, z0 + alt),
            },
            None,
        );
    }
}

/// Maçaneta simples no lado livre da folha, de cada lado dela, sempre dentro da espessura da parede (a
/// esquadria inteira fica na caixa da parede, então a caixa da obra não muda). `direita`: o lado livre é
/// o da direita (a maçaneta fica no batente oposto à dobradiça, B1 da revisão do PR 8). A saliência
/// de fora e de dentro vai até a face da parede; o embutido não passa da metade da folha (M2).
fn macaneta(v: &Vao, m: &mut Montagem, r: Retangulo, direita: bool) {
    let saliencia = ((v.e - v.t) / 2.0).max(0.0);
    // Com a folha de 1/4 da espessura, as duas peças da maçaneta não se encostam (M2).
    let emb = EMBUTIDO.min(v.t / 4.0);
    let hw = 20.0_f64.min(r.largura() / 6.0);
    let hz = 15.0_f64.min(r.altura() / 8.0);
    if hw <= 0.0 || hz <= 0.0 {
        return;
    }
    let x = if direita {
        (r.xb - 2.0 * hw, r.xb - hw)
    } else {
        (r.xa + hw, r.xa + 2.0 * hw)
    };
    let zm = r.za + 0.45 * r.altura();
    let z = (zm - hz, zm + hz);
    let yc = v.yc();
    let (fundo, frente) = (yc - v.t / 2.0, yc + v.t / 2.0);
    m.caixa(
        "Maçaneta",
        Papel::Metal,
        Caixa {
            x,
            y: (frente - emb, frente + saliencia),
            z,
        },
        None,
    );
    m.caixa(
        "Maçaneta",
        Papel::Metal,
        Caixa {
            x,
            y: (fundo - saliencia, fundo + emb),
            z,
        },
        None,
    );
}

/// Giro: uma folha com dobradiça do lado certo (com maçaneta no lado livre, na porta); duas folhas
/// (dupla) com as dobradiças nos batentes de fora, como a planta.
fn giro(v: &Vao, n: usize, m: &mut Montagem) -> bool {
    if n <= 1 {
        let r = v.area();
        if r.largura() < FOLHA_MINIMA {
            return false;
        }
        folha(v, m, r, v.yc(), None);
        let esquerda = v.dobradica_esquerda();
        dobradicas(v, m, r, esquerda);
        if v.porta {
            macaneta(v, m, r, esquerda);
        }
        return true;
    }
    let meio = (v.x0 + v.x1) / 2.0;
    let a = Retangulo {
        xa: v.x0,
        xb: meio - FOLGA / 2.0,
        za: v.z0,
        zb: v.z1,
    };
    let b = Retangulo {
        xa: meio + FOLGA / 2.0,
        xb: v.x1,
        za: v.z0,
        zb: v.z1,
    };
    if a.largura() < FOLHA_MINIMA || b.largura() < FOLHA_MINIMA {
        return false;
    }
    for (r, esquerda) in [(a, true), (b, false)] {
        folha(v, m, r, v.yc(), None);
        dobradicas(v, m, r, esquerda);
        if v.porta {
            macaneta(v, m, r, esquerda);
        }
    }
    true
}

/// Correr: uma folha no meio, ou `n` folhas em dois trilhos paralelos (uma banda da parede por trilho),
/// sobrepostas no meio. Folhas do mesmo trilho lado a lado, com a folga entre elas.
fn correr(v: &Vao, n: usize, m: &mut Montagem) -> bool {
    if n <= 1 {
        let r = v.area();
        if r.largura() < FOLHA_MINIMA {
            return false;
        }
        folha(v, m, r, v.yc(), None);
        return true;
    }
    let w_total = v.x1 - v.x0;
    let sobreposicao = SOBREPOSICAO.min(w_total / 4.0);
    let zona = (w_total + sobreposicao) / 2.0;
    for k in 0..n {
        let trilho = k % 2;
        let i = k / 2;
        let no_trilho = if trilho == 0 { n.div_ceil(2) } else { n / 2 };
        let (za, zb) = if trilho == 0 {
            (v.x0, v.x0 + zona)
        } else {
            (v.x1 - zona, v.x1)
        };
        let largura = ((zb - za) - (no_trilho as f64 - 1.0) * FOLGA) / no_trilho as f64;
        if largura < FOLHA_MINIMA {
            return false;
        }
        let xa = za + i as f64 * (largura + FOLGA);
        let r = Retangulo {
            xa,
            xb: xa + largura,
            za: v.z0,
            zb: v.z1,
        };
        // Dois trilhos: uma banda de cada lado do meio da parede.
        let yc = if trilho == 0 {
            v.e / 4.0
        } else {
            3.0 * v.e / 4.0
        };
        folha(v, m, r, yc, None);
    }
    true
}

/// Pivotante: folha centrada, com o eixo recuado para dentro da largura (pinos no alto e no baixo).
fn pivotante(v: &Vao, m: &mut Montagem) -> bool {
    let r = v.area();
    if r.largura() < FOLHA_MINIMA {
        return false;
    }
    folha(v, m, r, v.yc(), None);
    let esquerda = v.dobradica_esquerda();
    let w = r.largura();
    let x_eixo = if esquerda {
        r.xa + 0.1 * w
    } else {
        r.xb - 0.1 * w
    };
    let x = (
        (x_eixo - PINO_LADO / 2.0).max(r.xa),
        (x_eixo + PINO_LADO / 2.0).min(r.xb),
    );
    let salto = ((v.e - v.t) / 2.0).min(DOBRADICA_SALIENCIA);
    let yc = v.yc();
    let y = (yc - v.t / 2.0 - salto, yc + v.t / 2.0 + salto);
    // Os pinos ficam dentro da folha e não se encostam: numa folha baixa, cada um ocupa um terço dela (M2).
    let pino = PINO_LADO.min(r.altura() / 3.0);
    m.caixa(
        "Pino",
        Papel::Metal,
        Caixa {
            x,
            y,
            z: (r.zb - pino, r.zb),
        },
        None,
    );
    m.caixa(
        "Pino",
        Papel::Metal,
        Caixa {
            x,
            y,
            z: (r.za, r.za + pino),
        },
        None,
    );
    if v.porta {
        macaneta(v, m, r, esquerda);
    }
    true
}

/// Fixa: só vidro, no vão do batente. Com `n` folhas (M7 da revisão do PR 8), `n` vidros separados por
/// montantes. Se os vidros ficariam finos demais, cai para um vidro só (limite registrado no relatório).
fn fixa(v: &Vao, n: usize, m: &mut Montagem) -> bool {
    let r = v.area();
    if r.largura() < FOLHA_MINIMA {
        return false;
    }
    let gt = VIDRO_MAX.min(v.t / 3.0);
    let yc = v.yc();
    let mw = if n > 1 {
        CAIXILHO_MAX.min(r.largura() / (4.0 * n as f64))
    } else {
        0.0
    };
    let vidro = (r.largura() - (n as f64 - 1.0) * mw) / n as f64;
    if n <= 1 || vidro < FOLHA_MINIMA || mw < 1.0 {
        m.caixa(
            "Vidro",
            Papel::Vidro,
            Caixa {
                x: (r.xa, r.xb),
                y: (yc - gt / 2.0, yc + gt / 2.0),
                z: (r.za, r.zb),
            },
            None,
        );
        return true;
    }
    for k in 0..n {
        let xa = r.xa + k as f64 * (vidro + mw);
        m.caixa(
            "Vidro",
            Papel::Vidro,
            Caixa {
                x: (xa + DELTA, xa + vidro - DELTA),
                y: (yc - gt / 2.0, yc + gt / 2.0),
                z: (r.za, r.zb),
            },
            None,
        );
        if k + 1 < n {
            m.caixa(
                "Montante",
                Papel::Folha,
                Caixa {
                    x: (xa + vidro, xa + vidro + mw),
                    y: (yc - v.t / 2.0, yc + v.t / 2.0),
                    z: (r.za, r.zb),
                },
                None,
            );
        }
    }
    true
}

/// Basculante: lâminas horizontais, uma em cima da outra. Cada lâmina é uma janela pequena (caixilho e
/// vidro, com perfil fino) que gira no próprio eixo horizontal, no meio dela (I3 da revisão do PR 8). A
/// fresta é de até 10 graus, a ponta de cima para o lado de abrir, e cabe na espessura da parede pelo
/// tamanho da própria lâmina, não pela altura do vão.
fn basculante(v: &Vao, m: &mut Montagem) -> bool {
    let r = v.area();
    let h = r.altura();
    let altura_da_lamina = |n: usize| (h - (n as f64 + 1.0) * FOLGA) / n as f64;
    let mut n = ((h / LAMINA_POR).floor() as usize).clamp(2, 12);
    while n > 1 && altura_da_lamina(n) < FOLHA_MINIMA {
        n -= 1;
    }
    let lamina = altura_da_lamina(n);
    if lamina < FOLHA_MINIMA || r.largura() < FOLHA_MINIMA {
        return false;
    }
    let tl = v.t.min(12.0);
    let angulo = fresta(v.e / 2.0 - tl / 2.0, lamina / 2.0);
    let giro_sinal = -v.sinal_de_abrir();
    for k in 0..n {
        let za = r.za + (k as f64 + 1.0) * FOLGA + k as f64 * lamina;
        let rk = Retangulo {
            xa: r.xa,
            xb: r.xb,
            za,
            zb: za + lamina,
        };
        folha_de(
            v,
            m,
            rk,
            v.yc(),
            tl,
            CAIXILHO_DA_LAMINA_MAX,
            Some(Giro {
                eixo: Eixo2::X,
                pivo: [0.0, v.yc(), za + lamina / 2.0],
                angulo: giro_sinal * angulo,
            }),
        );
    }
    true
}

/// Maxim-ar: `n` folhas lado a lado, cada uma com o eixo no alto. Fresta de até 10 graus, para fora.
fn maxim_ar(v: &Vao, n: usize, m: &mut Montagem) -> bool {
    let r = v.area();
    let w_total = r.largura();
    let largura = (w_total - (n as f64 - 1.0) * FOLGA) / n as f64;
    if largura < FOLHA_MINIMA {
        return false;
    }
    // Ao abrir, a borda de baixo da folha pode descer até a espessura da folha: o ângulo não passa do que
    // cabe entre a folha e o peitoril e a verga do vão (M2, folha baixa que afundava no piso).
    let margem = r.za.min(v.h - r.zb).max(0.0);
    let angulo =
        fresta(v.e / 2.0 - v.t / 2.0, r.altura()).min((margem / (v.t / 2.0)).min(1.0).asin());
    let sinal = v.sinal_de_abrir();
    let pivo = [0.0, v.yc(), r.zb];
    for k in 0..n {
        let xa = r.xa + k as f64 * (largura + FOLGA);
        let rk = Retangulo {
            xa,
            xb: xa + largura,
            za: r.za,
            zb: r.zb,
        };
        folha(
            v,
            m,
            rk,
            v.yc(),
            Some(Giro {
                eixo: Eixo2::X,
                pivo,
                angulo: sinal * angulo,
            }),
        );
    }
    true
}

/// Sanfonada: `n` painéis em zigue-zague leve, cada um girando um pouco em torno do eixo vertical, para
/// um lado e para o outro. A fresta cabe na espessura da parede e na largura do painel.
fn sanfonada(v: &Vao, n: usize, m: &mut Montagem) -> bool {
    let r = v.area();
    let s = r.largura() / n as f64;
    let t = v.t;
    // A ponta do painel, girado, não passa da parede: (s - folga) · tan(a) + t ≤ e (com o seno, a ponta
    // passava uns décimos de milímetro da parede).
    let mut angulo = FRESTA_MAX_GRAUS
        .to_radians()
        .min(((v.e - t) / (s - FOLGA)).max(0.0).atan());
    let mut w = ((s - FOLGA) - t * angulo.sin()) / angulo.cos();
    if w < FOLHA_MINIMA {
        angulo = 0.0;
        w = s - FOLGA;
    }
    if w < FOLHA_MINIMA {
        return false;
    }
    let yc = v.yc();
    for k in 0..n {
        let xc = r.xa + (k as f64 + 0.5) * s;
        let a = if k % 2 == 0 { angulo } else { -angulo };
        let giro = Some(Giro {
            eixo: Eixo2::Z,
            pivo: [xc, yc, 0.0],
            angulo: a,
        });
        let rp = Retangulo {
            xa: xc - w / 2.0,
            xb: xc + w / 2.0,
            za: r.za,
            zb: r.zb,
        };
        if v.porta {
            // Porta sanfonada segue opaca (I3 da revisão do PR 8).
            m.caixa(
                "Painel",
                Papel::Folha,
                Caixa {
                    x: (rp.xa, rp.xb),
                    y: (yc - t / 2.0, yc + t / 2.0),
                    z: (rp.za, rp.zb),
                },
                giro,
            );
        } else {
            // Janela sanfonada: cada painel é uma folha de janela, com caixilho e vidro (I3).
            folha(v, m, rp, yc, giro);
        }
    }
    true
}

/// A fresta: o ângulo, até [`FRESTA_MAX_GRAUS`], para que a ponta mais longe do eixo (a `comprimento`)
/// não saia da parede, que tem `meia_banda` de folga para cada lado do eixo.
fn fresta(meia_banda: f64, comprimento: f64) -> f64 {
    let limite = if comprimento > 0.0 {
        (meia_banda / comprimento).clamp(0.0, 1.0).asin()
    } else {
        0.0
    };
    FRESTA_MAX_GRAUS.to_radians().min(limite)
}
