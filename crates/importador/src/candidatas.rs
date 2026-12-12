//! Sugestão de peças-chapa: medição de candidatas a painel de MDF.
//!
//! [`medir`] recebe uma malha de triângulos (em milímetros) e decide se ela é uma
//! "peça plana de espessura constante" (ou quase: com rebaixos), devolvendo as
//! medidas, os eixos, o material dominante e o veio quando houver.
//!
//! A medição não depende do sentido (ordem dos vértices) dos triângulos: só usa
//! normais sem sinal, então malhas espelhadas dão o mesmo resultado.
//!
//! # Princípio
//!
//! Erro silencioso é pior que `None`: uma medida errada apresentada como certa custa
//! material cortado. Na dúvida (montagem, peça com laterais inclinadas além da
//! tolerância, espessura maior que a largura) a resposta é `None`.
//!
//! # Decisões de projeto
//!
//! - Triângulos de área ~0 são descartados. Os que não são degenerados mas têm menor
//!   altura menor que a tolerância linear ("lascas", típicas de T-junções com ruído
//!   de f32) não votam na escolha das direções e não reprovam direção alguma; só
//!   entram nas alturas, no casco e (quando paralelos ou laterais) nas áreas.
//! - Antes de qualquer cálculo os triângulos são ordenados por uma chave total que
//!   não depende da ordem de entrada nem do sentido (área decrescente, normal
//!   canonizada, vértices, material, UVs). Depois de uma checagem barata das
//!   direções candidatas (que já descarta esferas e afins), as faces duplicadas
//!   (mesmos três vértices dentro da tolerância linear, em qualquer ordem) são
//!   removidas, para a área não ser somada em dobro. O agrupamento de normais usa
//!   a lista ainda com duplicatas: isso só pondera os grupos.
//! - Normais candidatas: agrupadas a menos de sinal dentro da tolerância angular (a
//!   única função dela); só as 64 direções de maior área acumulada são testadas.
//! - Uma direção serve se todo triângulo é paralelo (extensão ao longo dela menor ou
//!   igual à tolerância linear) ou lateral (menor altura do triângulo projetado no
//!   plano perpendicular menor ou igual à tolerância linear); se existe área de face
//!   nos dois planos externos e alguma lateral; se as faces paralelas em planos
//!   intermediários somam no máximo a menor área externa; e se a menor área externa
//!   é pelo menos metade da maior.
//! - Se mais de uma direção serve, vale a de menor espessura (a diferença precisa
//!   passar da tolerância linear). Em empate vale a direção canonizada
//!   lexicograficamente menor (compara x, depois y, depois z).
//! - Depois de medir o retângulo envolvente: se a espessura passa da largura mais a
//!   tolerância linear, não é chapa (`None`). A malha também precisa ser um corpo só
//!   (vértices a menos da tolerância linear são o mesmo vértice) e sem contato com
//!   outra peça: depois de soldar os vértices e remover as faces duplicadas, nenhuma
//!   aresta pode ser usada por mais de 2 triângulos (as lascas não entram na conta).
//!   Sem isso, duas chapas coplanares encostadas virariam uma de comprimento somado e
//!   duas laterais face a face, uma de espessura dobrada.
//! - Em empate de lados (quadrado) ou de retângulos de mesma área (círculo
//!   poligonal), vale o eixo canônico lexicograficamente menor.
//! - Canonização de sinal: a primeira componente cujo módulo está no máximo (dentro
//!   de 1e-9) fica positiva.
//! - Eixos: `eixo_espessura` e `eixo_comprimento` são canonizados e
//!   `eixo_largura = eixo_espessura x eixo_comprimento`. Assim a matriz de colunas
//!   `[comprimento, largura, espessura]` tem determinante +1 (triedro de mão direita).
//!   O sinal do eixo da largura não é canônico: ele é consequência dos outros dois.
//! - Tolerâncias inválidas (não finitas, negativas, angular >= 45 graus ou veio >= 90
//!   graus) resultam em `None`.
//!
//! # Limitações conhecidas
//!
//! - Duas chapas que se tocam por um vértice ou aresta contam como um corpo só.
//! - A tolerância linear vale em mm: converta com [`transformar`] antes de medir.

mod conexo;
mod corpos;
mod espessura;
mod grade;
mod preparo;
mod retangulo;
mod solda;
mod veio;
mod vetor;

pub use corpos::separar_corpos;

use conexo::{arestas_com_no_maximo_dois_triangulos, corpo_unico};
use espessura::{
    Analise, Classe, analisar, base_do_plano, direcao_serve_geometricamente, direcoes_candidatas,
};
use retangulo::{Retangulo, casco_convexo, retangulo_minimo};
use vetor::{Vetor3, canonizar, comparar_total, cruz, escala, finito, normalizar, ponto, soma};

use std::collections::BTreeMap;

/// Um triângulo da malha, já no espaço de destino, em milímetros.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Triangulo {
    /// Posições dos três vértices.
    pub posicoes: [[f64; 3]; 3],
    /// Coordenadas de textura por vértice, se houver.
    pub uvs: Option<[[f64; 2]; 3]>,
    /// Se [`uvs`](Self::uvs) pode ser usado para deduzir a direção do veio da chapa.
    ///
    /// É `true` por padrão. No `.skp`, triângulos com pintura herdada da instância e
    /// projeção padrão mantêm [`uvs`](Self::uvs) para desenhar a textura na vista 3D, mas
    /// recebem `false` aqui para não deduzir veio a partir da projeção padrão.
    pub uv_para_veio: bool,
    /// Índice do material no arquivo, se houver.
    pub material: Option<usize>,
}

/// Tolerâncias da medição.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tolerancias {
    /// Tolerância linear, em milímetros (planos, espessura mínima, áreas).
    pub linear_mm: f64,
    /// Tolerância angular para paralelo/perpendicular, em graus.
    pub angular_graus: f64,
    /// Tolerância para concordância das direções do veio, em graus.
    pub veio_graus: f64,
}

impl Default for Tolerancias {
    fn default() -> Self {
        Self {
            linear_mm: 0.03,
            angular_graus: 0.05,
            veio_graus: 0.5,
        }
    }
}

/// Uma peça sugerida como chapa, com as medidas da caixa orientada.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Candidata {
    /// Lado maior do retângulo envolvente da face grande, em mm.
    pub comprimento_mm: f64,
    /// Lado menor do retângulo envolvente da face grande, em mm.
    pub largura_mm: f64,
    /// Espessura, em mm.
    pub espessura_mm: f64,
    /// Eixo do comprimento (unitário, no espaço dos triângulos, sinal canonizado).
    pub eixo_comprimento: [f64; 3],
    /// Eixo da largura (unitário): `eixo_espessura x eixo_comprimento`, de modo que
    /// `(comprimento, largura, espessura)` forma um triedro de mão direita
    /// (determinante +1).
    pub eixo_largura: [f64; 3],
    /// Eixo da espessura (unitário, sinal canonizado).
    pub eixo_espessura: [f64; 3],
    /// Centro da caixa orientada (comprimento x largura x espessura).
    pub centro: [f64; 3],
    /// O contorno é um retângulo exato, sem furo passante, chanfro nem recorte: a área
    /// bate com comprimento x largura e toda face lateral está sobre um dos quatro
    /// lados do retângulo.
    pub retangular: bool,
    /// Sem rebaixo: só existem faces paralelas nos dois planos externos e as duas
    /// têm a mesma área.
    pub espessura_constante: bool,
    /// Material dominante das faces grandes (`None` se a maior área é sem material).
    pub material: Option<usize>,
    /// Direção do veio, se as texturas permitirem deduzir.
    pub veio: Option<Veio>,
}

/// Direção do veio da madeira.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Veio {
    /// Eixo unitário do veio, no plano da face (perpendicular ao eixo da espessura).
    /// Vale a menos de sinal; vem canonizado.
    pub direcao: [f64; 3],
    /// De onde a direção foi deduzida.
    pub origem: OrigemVeio,
}

/// Origem da informação de veio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrigemVeio {
    /// Direção em que a coordenada de textura U cresce.
    TexturaU,
}

/// Tolerâncias já convertidas para o que as funções internas usam.
struct Tol {
    linear: f64,
    angular_rad: f64,
    cos_angular: f64,
    veio_cos: f64,
}

impl Tol {
    fn nova(t: &Tolerancias) -> Option<Self> {
        let valido = t.linear_mm.is_finite()
            && t.linear_mm >= 0.0
            && t.angular_graus.is_finite()
            && (0.0..45.0).contains(&t.angular_graus)
            && t.veio_graus.is_finite()
            && (0.0..90.0).contains(&t.veio_graus);
        if !valido {
            return None;
        }
        let angular = t.angular_graus.to_radians();
        Some(Self {
            linear: t.linear_mm,
            angular_rad: angular,
            cos_angular: angular.cos(),
            veio_cos: t.veio_graus.to_radians().cos(),
        })
    }
}

/// Triângulo não degenerado, com normal unitária (sem sinal definido) e área.
struct Util<'a> {
    tri: &'a Triangulo,
    normal: Vetor3,
    normal_canonica: Vetor3,
    area: f64,
    /// Menor altura do triângulo menor que a tolerância linear.
    lasca: bool,
    /// Vértices em ordem lexicográfica (chave de ordenação independente do sentido).
    chave: [Vetor3; 3],
}

/// Tolerância relativa para comparar áreas na disputa de material.
const EPS_AREA_MATERIAL: f64 = 1e-9;

/// Material de maior área somada entre as faces dadas. A área sem material entra na
/// disputa: se for a maior, o resultado é `None`. Empate entre materiais: menor
/// índice; empate entre um material e "sem material": o material.
fn material_dominante(faces: &[&Util<'_>]) -> Option<usize> {
    let mut areas: BTreeMap<usize, f64> = BTreeMap::new();
    let mut sem_material = 0.0;
    for u in faces {
        match u.tri.material {
            Some(m) => *areas.entry(m).or_insert(0.0) += u.area,
            None => sem_material += u.area,
        }
    }
    let mut melhor: Option<(usize, f64)> = None;
    for (m, a) in areas {
        // Ordem crescente de índice: só troca se for maior de fato.
        if melhor.is_none_or(|(_, ma)| a > ma * (1.0 + EPS_AREA_MATERIAL)) {
            melhor = Some((m, a));
        }
    }
    match melhor {
        Some((m, a)) if sem_material <= a * (1.0 + EPS_AREA_MATERIAL) => Some(m),
        _ => None,
    }
}

/// Toda face lateral está, dentro da tolerância linear, sobre um dos quatro lados do
/// retângulo (coordenadas `(a, b)` do plano da face).
fn laterais_sobre_os_lados(
    uteis: &[Util<'_>],
    classes: &[Classe],
    retangulo: &Retangulo,
    base: (Vetor3, Vetor3),
    tol: &Tol,
) -> bool {
    uteis
        .iter()
        .zip(classes)
        .filter(|(_, c)| **c == Classe::Lateral)
        .all(|(u, _)| {
            let coordenadas = u.tri.posicoes.map(|p| {
                let (x, y) = (ponto(p, base.0), ponto(p, base.1));
                (
                    x * retangulo.u[0] + y * retangulo.u[1],
                    x * retangulo.v[0] + y * retangulo.v[1],
                )
            });
            let sobre = |valor: fn(&(f64, f64)) -> f64, alvo: f64| {
                coordenadas
                    .iter()
                    .all(|c| (valor(c) - alvo).abs() <= tol.linear)
            };
            sobre(|c| c.0, retangulo.min_u)
                || sobre(|c| c.0, retangulo.max_u)
                || sobre(|c| c.1, retangulo.min_v)
                || sobre(|c| c.1, retangulo.max_v)
        })
}

/// Entre as direções que servem, a de menor espessura (ver documentação do módulo).
fn escolher_direcao(mut validas: Vec<Analise>, tol: &Tol) -> Option<Analise> {
    validas.sort_by(|a, b| comparar_total(a.direcao, b.direcao));
    let mut escolhida: Option<Analise> = None;
    for analise in validas {
        let melhor = escolhida
            .as_ref()
            .is_none_or(|atual| analise.espessura() < atual.espessura() - tol.linear);
        if melhor {
            escolhida = Some(analise);
        }
    }
    escolhida
}

/// Mede a malha e decide se é uma candidata a chapa. Ver a documentação do módulo.
///
/// Devolve `None` quando a malha não é uma peça plana (nem com rebaixos), é uma
/// montagem, tem vários corpos ou arestas com mais de dois triângulos (peças
/// fundidas), está vazia, tem posições não finitas ou as
/// tolerâncias são inválidas.
pub fn medir(triangulos: &[Triangulo], tol: &Tolerancias) -> Option<Candidata> {
    let tol = Tol::nova(tol)?;
    let uteis = preparo::preparar(triangulos, &tol)?;
    if uteis.iter().all(|u| u.lasca) {
        return None;
    }

    // Direção de espessura: entre as que servem, a de menor espessura.
    // A checagem barata vem antes de remover as duplicatas (que custa uma busca
    // espacial): malhas que não são chapa, como esferas, saem sem pagar por ela.
    let direcoes: Vec<Vetor3> = direcoes_candidatas(&uteis, &tol)
        .into_iter()
        .filter(|d| direcao_serve_geometricamente(&uteis, *d, &tol))
        .collect();
    if direcoes.is_empty() {
        return None;
    }
    let uteis = preparo::remover_duplicatas(uteis, &tol);
    let validas: Vec<Analise> = direcoes
        .into_iter()
        .filter_map(|d| analisar(&uteis, d, &tol))
        .collect();
    let analise = escolher_direcao(validas, &tol)?;
    let d = analise.direcao;
    let espessura = analise.espessura();

    // Retângulo envolvente de área mínima no plano perpendicular a `d`.
    let base = base_do_plano(d)?;
    let (a, b) = base;
    let pontos: Vec<[f64; 2]> = uteis
        .iter()
        .flat_map(|u| u.tri.posicoes)
        .map(|p| [ponto(p, a), ponto(p, b)])
        .collect();
    let casco = casco_convexo(pontos);
    let retangulo = retangulo_minimo(&casco)?;
    let medidas = retangulo.medidas();
    let (comprimento, largura) = (medidas.comprimento, medidas.largura);
    if !(comprimento > 0.0 && largura > 0.0) {
        return None;
    }
    // Uma chapa tem a espessura como menor medida.
    if espessura > largura + tol.linear {
        return None;
    }
    // Uma chapa é um corpo só, e sem contato com outra peça: nenhuma aresta com mais
    // de dois triângulos.
    if !corpo_unico(&uteis, &tol) || !arestas_com_no_maximo_dois_triangulos(&uteis, &tol) {
        return None;
    }

    let no_plano = |e: [f64; 2]| normalizar(soma(escala(a, e[0]), escala(b, e[1])));
    let eixo_espessura = canonizar(d);
    let eixo_comprimento = canonizar(no_plano(medidas.eixo_comprimento)?);
    // Triedro de mão direita: largura = espessura x comprimento.
    let eixo_largura = normalizar(cruz(eixo_espessura, eixo_comprimento))?;
    let centro = soma(
        soma(escala(a, medidas.centro[0]), escala(b, medidas.centro[1])),
        escala(d, 0.5 * (analise.h0 + analise.h1)),
    );

    let maior_area_externa = analise.area_h0.max(analise.area_h1);
    let retangular = (maior_area_externa - comprimento * largura).abs()
        <= tol.linear * (comprimento + largura)
        && laterais_sobre_os_lados(&uteis, &analise.classes, &retangulo, base, &tol);
    let espessura_constante = !analise.tem_intermediaria
        && (analise.area_h0 - analise.area_h1).abs() <= tol.linear * 2.0 * (comprimento + largura);

    // Faces externas (planos h0 e h1), com os respectivos materiais e UVs.
    let externas: Vec<&Util<'_>> = uteis
        .iter()
        .zip(&analise.classes)
        .filter(|(_, c)| matches!(c, Classe::Plano0 | Classe::Plano1))
        .map(|(u, _)| u)
        .collect();
    let material = material_dominante(&externas);
    let do_material: Vec<&Util<'_>> = externas
        .iter()
        .copied()
        .filter(|u| u.tri.material == material)
        .collect();
    let veio = veio::estimar(&do_material, eixo_espessura, &tol);

    let resultado = Candidata {
        comprimento_mm: comprimento,
        largura_mm: largura,
        espessura_mm: espessura,
        eixo_comprimento,
        eixo_largura,
        eixo_espessura,
        centro,
        retangular,
        espessura_constante,
        material,
        veio,
    };
    let finitos = [
        resultado.comprimento_mm,
        resultado.largura_mm,
        resultado.espessura_mm,
    ]
    .iter()
    .all(|x| x.is_finite())
        && finito(resultado.centro)
        && finito(resultado.eixo_comprimento)
        && finito(resultado.eixo_largura);
    finitos.then_some(resultado)
}

/// Aplica uma matriz 4x4 em ordem coluna-maior (como no glTF) às posições e
/// multiplica o resultado por `mm_por_unidade` (glTF em metros = `1000.0`). UVs e
/// material passam intactos.
///
/// Serve para o importador levar os triângulos do espaço local do nó ao espaço de
/// destino (com escala acumulada) antes de [`medir`]. Só a parte afim da matriz é
/// usada (a última linha é ignorada). O sentido dos vértices não é alterado, mesmo
/// com matriz de determinante negativo (espelho), pois [`medir`] não depende dele.
pub fn transformar(
    triangulos: &[Triangulo],
    matriz: &[f64; 16],
    mm_por_unidade: f64,
) -> Vec<Triangulo> {
    let aplicar = |p: [f64; 3]| -> [f64; 3] {
        let linha = |i: usize| {
            (matriz[i] * p[0] + matriz[4 + i] * p[1] + matriz[8 + i] * p[2] + matriz[12 + i])
                * mm_por_unidade
        };
        [linha(0), linha(1), linha(2)]
    };
    triangulos
        .iter()
        .map(|t| Triangulo {
            posicoes: t.posicoes.map(aplicar),
            ..*t
        })
        .collect()
}
