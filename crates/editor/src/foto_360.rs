//! A foto 360°: de onde ela é tirada (o ponto de vista), em mm, `f64`, Z para cima.
//!
//! A foto sai do olho da pessoa, se ele está num cômodo e num lugar livre; senão, sai do lugar
//! mais livre do cômodo escolhido (ou do cômodo que a câmera aponta). Sempre a
//! [`ALTURA_DO_OLHO_MM`] do piso do cômodo, ou a 80 % do pé-direito se ele for mais baixo.
//!
//! Sem tela e sem GPU: a conta só lê o [`Projeto`] e a [`CenaVista`] e devolve um
//! [`PontoDeVista`] ou um [`SemPonto`].
//!
//! # Obstáculos (regra 7)
//!
//! Na faixa de altura do olho (de 300 a 1900 mm acima do piso do cômodo), conta o que cruza a
//! faixa: `min.z < topo && max.z > base`.
//!
//! - Móvel nosso (chapa e bancada): se algum objeto do mesmo móvel cruza a faixa, todos contam,
//!   inclusive base e tampo fora da faixa. Cada objeto vira o fecho convexo dos vértices dele.
//! - Parede e pilar que cruzam a faixa: fecho convexo de cada um.
//! - Decoração, modelo livre e escada que cruzam a faixa: células ocupadas pelos triângulos
//!   projetados. Se os dois lados da caixa têm até 3000 mm, contam todos os triângulos (a
//!   silhueta). Se algum lado passa de 3000 mm, só contam os triângulos que cruzam a faixa.
//!
//! # Limite conhecido
//!
//! Um bloco maciço com algum lado acima de 3000 mm só conta pelas faces de lado: as tampas
//! (piso e teto) não cruzam a faixa, e não podem bloquear a laje nem o telhado de uma casa
//! importada. Por isso um bloco desses, sozinho, não lota o cômodo.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use modelo::{Comodo, Id, Nivel, PontoPlanta, Projeto, ponto_no_poligono};
use vista3d::cena::CenaVista;
use vista3d::{CameraVista, V3};

mod obstaculos;

use obstaculos::{
    Faixa, Grade, distancia_a_segmento, distancia_ao_fecho, distancia_ponto_triangulo,
    obstaculos_na_faixa,
};

/// Altura dos olhos de quem tira a foto, em mm do piso do cômodo (o teto é 80 % do pé-direito).
pub const ALTURA_DO_OLHO_MM: f64 = 1600.0;
/// Folga mínima, em mm, entre o ponto da foto e qualquer aresta, obstáculo ou célula ocupada.
pub const FOLGA_DO_OLHO_MM: f64 = 300.0;

/// Pé-direito usado quando o do cômodo não é finito ou não é maior que zero.
const PE_DIREITO_PADRAO_MM: f64 = 2700.0;
/// Diferença de distância abaixo disso é empate.
const TOLERANCIA_MM: f64 = 1e-6;
/// Comprimento do vetor de direção do ponto da foto, em mm.
const COMPRIMENTO_DA_DIRECAO_MM: f64 = 1000.0;
const ROTULO_SEM_NOME: &str = "Cômodo sem nome";

/// Um cômodo da lista da foto: o id dele e o rótulo que a tela mostra.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComodoDaFoto {
    pub id: Id<Comodo>,
    pub rotulo: String,
}

/// De onde veio o ponto da foto.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origem {
    /// O olho da câmera, já dentro de um cômodo e livre.
    Camera,
    /// O lugar mais livre do cômodo.
    MeioDoComodo,
    /// O projeto não tem cômodo desenhado: a posição da câmera.
    SemComodo,
}

/// Onde a foto é tirada e para onde ela olha.
#[derive(Debug, Clone, PartialEq)]
pub struct PontoDeVista {
    pub olho: V3,
    pub alvo: V3,
    pub comodo: Option<Id<Comodo>>,
    pub origem: Origem,
    pub altura_mm: f64,
}

/// Por que não há ponto de vista.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SemPonto {
    /// O cômodo escolhido não tem nenhum lugar livre para a foto.
    SemEspaco { comodo: Id<Comodo> },
    /// A câmera está dentro de um móvel (sem cômodo desenhado).
    CameraNoMovel,
}

impl fmt::Display for SemPonto {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SemPonto::SemEspaco { .. } => f.write_str(
                "Não há espaço livre neste cômodo para a foto 360°. Escolha outro cômodo ou afaste os móveis.",
            ),
            SemPonto::CameraNoMovel => f.write_str(
                "A câmera está dentro de um móvel. Afaste a câmera e abra de novo.",
            ),
        }
    }
}

/// Um cômodo válido (nível existe e contorno com 3 pontos ou mais) e o que a conta precisa dele.
struct Valido {
    id: Id<Comodo>,
    /// O nome sem espaços nas pontas; vazio vira "Cômodo sem nome".
    rotulo: String,
    nivel: Id<Nivel>,
    nivel_nome: String,
    elevacao: f64,
    ordem: u32,
    pe: f64,
    contorno: Vec<PontoPlanta>,
}

/// O que a conta de um cômodo precisa: o contorno, a malha e os obstáculos dele.
struct Mapa {
    contorno: Vec<PontoPlanta>,
    grade: Grade,
    /// Fechos convexos dos móveis, paredes e pilares que cruzam a faixa.
    fechos: Vec<Vec<[f64; 2]>>,
    /// Centros das células ocupadas da malha.
    celulas: Vec<[f64; 2]>,
}

/// Os cômodos que a foto pode usar, na ordem da lista. Nomes repetidos no mesmo nível ganham
/// número (`Quarto (1)`, `Quarto (2)`); com vários níveis, o nível vai no fim.
pub fn comodos_da_foto(projeto: &Projeto) -> Vec<ComodoDaFoto> {
    let validos = validos(projeto);
    let niveis: BTreeSet<Id<Nivel>> = validos.iter().map(|v| v.nivel).collect();
    let varios_niveis = niveis.len() >= 2;
    let mut repeticoes: BTreeMap<(Id<Nivel>, String), usize> = BTreeMap::new();
    for v in &validos {
        *repeticoes.entry((v.nivel, v.rotulo.clone())).or_insert(0) += 1;
    }
    let mut numero: BTreeMap<(Id<Nivel>, String), usize> = BTreeMap::new();
    validos
        .iter()
        .map(|v| {
            let chave = (v.nivel, v.rotulo.clone());
            let repetido = repeticoes[&chave] >= 2;
            let mut rotulo = v.rotulo.clone();
            if repetido {
                let n = numero.entry(chave).or_insert(0);
                *n += 1;
                rotulo = format!("{rotulo} ({n})");
            }
            if varios_niveis {
                rotulo = format!("{rotulo} ({})", v.nivel_nome);
            }
            ComodoDaFoto { id: v.id, rotulo }
        })
        .collect()
}

/// O ponto de vista da foto 360°. `escolhido` é o cômodo que o usuário pediu (se não existir,
/// vale como `None`).
pub fn ponto_de_vista(
    projeto: &Projeto,
    cena: &CenaVista,
    camera: &CameraVista,
    escolhido: Option<Id<Comodo>>,
) -> Result<PontoDeVista, SemPonto> {
    let validos = validos(projeto);
    if validos.is_empty() {
        return ponto_sem_comodo(projeto, cena, camera);
    }
    let olho_idx = if finito3(camera.olho) {
        olho_no_comodo(cena, &validos, camera.olho)
    } else {
        None
    };
    let idx = escolher_comodo(&validos, escolhido, olho_idx, camera);
    let v = &validos[idx];
    let altura = ALTURA_DO_OLHO_MM.min(0.8 * v.pe);
    let (x, y, origem) = if olho_idx == Some(idx) {
        (camera.olho[0], camera.olho[1], Origem::Camera)
    } else {
        let mapa = mapa_do_comodo(cena, v);
        let p = melhor_ponto(&mapa).ok_or(SemPonto::SemEspaco { comodo: v.id })?;
        (p[0], p[1], Origem::MeioDoComodo)
    };
    let olho = [x, y, v.elevacao + altura];
    Ok(PontoDeVista {
        olho,
        alvo: alvo_a_partir(olho, direcao_em_planta(camera)),
        comodo: Some(v.id),
        origem,
        altura_mm: altura,
    })
}

/// A frase que a tela mostra sobre o ponto da foto, com a altura em metros (duas casas, vírgula).
pub fn frase_do_ponto(ponto: &PontoDeVista) -> String {
    let altura = format!("{:.2} m", ponto.altura_mm / 1000.0).replace('.', ",");
    match ponto.origem {
        Origem::Camera => {
            format!("A foto será tirada de onde a câmera está, na altura dos olhos ({altura}).")
        }
        Origem::MeioDoComodo => {
            format!("A foto será tirada do meio do cômodo, na altura dos olhos ({altura}).")
        }
        Origem::SemComodo => format!(
            "Este projeto não tem cômodo desenhado. A foto será tirada de onde a câmera está, na altura dos olhos ({altura})."
        ),
    }
}

/// Os cômodos válidos, na ordem da lista: elevação do nível, ordem do nível, rótulo limpo e id.
fn validos(projeto: &Projeto) -> Vec<Valido> {
    let mut lista: Vec<Valido> = projeto
        .comodos()
        .iter()
        .filter(|(_, c)| c.contorno.len() >= 3)
        .filter_map(|(id, c)| {
            let nivel = projeto.niveis().obter(c.nivel)?;
            Some(Valido {
                id,
                rotulo: rotulo_base(&c.nome),
                nivel: c.nivel,
                nivel_nome: nivel.nome.clone(),
                elevacao: nivel.elevacao,
                ordem: nivel.ordem,
                pe: pe_seguro(projeto.pe_direito_efetivo(id)),
                contorno: c.contorno.clone(),
            })
        })
        .collect();
    lista.sort_by(|a, b| {
        a.elevacao
            .total_cmp(&b.elevacao)
            .then(a.ordem.cmp(&b.ordem))
            .then_with(|| a.rotulo.cmp(&b.rotulo))
            .then(a.id.cmp(&b.id))
    });
    lista
}

/// O pé-direito que vale: o do cômodo (ou do nível), se é finito e maior que zero; senão 2700.
fn pe_seguro(pe: Option<f64>) -> f64 {
    match pe {
        Some(p) if p.is_finite() && p > 0.0 => p,
        _ => PE_DIREITO_PADRAO_MM,
    }
}

/// O nome do cômodo sem espaços nas pontas; vazio vira "Cômodo sem nome".
fn rotulo_base(nome: &str) -> String {
    let limpo = nome.trim();
    if limpo.is_empty() {
        ROTULO_SEM_NOME.to_string()
    } else {
        limpo.to_string()
    }
}

/// Sem cômodo: a posição da câmera, na altura do olho a partir do nível mais baixo (ou 0).
/// A câmera está num móvel se cai dentro de um fecho (regra 10) ou de um triângulo de peça.
fn ponto_sem_comodo(
    projeto: &Projeto,
    cena: &CenaVista,
    camera: &CameraVista,
) -> Result<PontoDeVista, SemPonto> {
    let elevacao = projeto
        .vista()
        .nivel_mais_baixo()
        .and_then(|id| projeto.niveis().obter(id))
        .map(|n| n.elevacao)
        .filter(|e| e.is_finite())
        .unwrap_or(0.0);
    let x = finito_ou_zero(camera.olho[0]);
    let y = finito_ou_zero(camera.olho[1]);
    let ob = obstaculos_na_faixa(cena, Faixa::do_nivel(elevacao), None);
    let p = [x, y];
    let dentro_de_fecho = ob.fechos.iter().any(|f| distancia_ao_fecho(f, p) <= 0.0);
    let dentro_de_peca = ob
        .triangulos
        .iter()
        .any(|t| distancia_ponto_triangulo(p, *t) <= 0.0);
    if dentro_de_fecho || dentro_de_peca {
        return Err(SemPonto::CameraNoMovel);
    }
    let olho = [x, y, elevacao + ALTURA_DO_OLHO_MM];
    Ok(PontoDeVista {
        olho,
        alvo: alvo_a_partir(olho, direcao_em_planta(camera)),
        comodo: None,
        origem: Origem::SemComodo,
        altura_mm: ALTURA_DO_OLHO_MM,
    })
}

/// O cômodo que a câmera usa para a foto: o escolhido, se é válido; senão o do olho; senão o do
/// alvo; senão o de contorno mais próximo do alvo. Sempre devolve um índice de `validos`.
fn escolher_comodo(
    validos: &[Valido],
    escolhido: Option<Id<Comodo>>,
    olho: Option<usize>,
    camera: &CameraVista,
) -> usize {
    if let Some(i) = escolhido.and_then(|id| validos.iter().position(|v| v.id == id)) {
        return i;
    }
    if let Some(i) = olho {
        return i;
    }
    let alvo = camera.alvo;
    let alvo_finito = finito3(alvo);
    if alvo_finito && let Some(i) = comodo_de_um_ponto(validos, alvo[0], alvo[1], alvo[2]) {
        return i;
    }
    let distancias: Vec<f64> = validos
        .iter()
        .map(|v| {
            if alvo_finito {
                distancia_as_arestas(&v.contorno, alvo[0], alvo[1])
            } else {
                f64::INFINITY
            }
        })
        .collect();
    let menor = distancias.iter().copied().fold(f64::INFINITY, f64::min);
    let candidatos: Vec<usize> = (0..validos.len())
        .filter(|&i| distancias[i] <= menor + TOLERANCIA_MM)
        .collect();
    escolher_por_elevacao(validos, &candidatos, alvo[2]).unwrap_or(0)
}

/// O cômodo do olho (regra 3): o da altura e da posição do olho, desde que o olho esteja entre
/// o piso e o teto dele e a 300 mm ou mais de qualquer obstáculo ou aresta.
fn olho_no_comodo(cena: &CenaVista, validos: &[Valido], olho: V3) -> Option<usize> {
    let i = comodo_de_um_ponto(validos, olho[0], olho[1], olho[2])?;
    let v = &validos[i];
    if !(v.elevacao <= olho[2] && olho[2] <= v.elevacao + v.pe) {
        return None;
    }
    let mapa = mapa_do_comodo(cena, v);
    (distancia_livre(&mapa, olho[0], olho[1]) >= FOLGA_DO_OLHO_MM).then_some(i)
}

/// O cômodo de um ponto (regra 2): entre os que contêm `(x, y)`, o de maior elevação que não
/// passa de `z`; se todos passam, o de menor elevação.
fn comodo_de_um_ponto(validos: &[Valido], x: f64, y: f64, z: f64) -> Option<usize> {
    let candidatos: Vec<usize> = (0..validos.len())
        .filter(|&i| ponto_no_poligono(PontoPlanta { x, y }, &validos[i].contorno))
        .collect();
    escolher_por_elevacao(validos, &candidatos, z)
}

/// Entre os candidatos, o de maior elevação que não passa de `z`; se todos passam, o de menor.
/// Empate de elevação: o de menor id.
fn escolher_por_elevacao(validos: &[Valido], candidatos: &[usize], z: f64) -> Option<usize> {
    let ate_z = candidatos
        .iter()
        .copied()
        .filter(|&i| validos[i].elevacao <= z)
        .min_by(|&a, &b| mais_alto_primeiro(&validos[a], &validos[b]));
    ate_z.or_else(|| {
        candidatos
            .iter()
            .copied()
            .min_by(|&a, &b| mais_baixo_primeiro(&validos[a], &validos[b]))
    })
}

fn mais_alto_primeiro(a: &Valido, b: &Valido) -> Ordering {
    b.elevacao.total_cmp(&a.elevacao).then(a.id.cmp(&b.id))
}

fn mais_baixo_primeiro(a: &Valido, b: &Valido) -> Ordering {
    a.elevacao.total_cmp(&b.elevacao).then(a.id.cmp(&b.id))
}

/// A malha e os obstáculos de um cômodo, com a faixa de altura dele.
fn mapa_do_comodo(cena: &CenaVista, v: &Valido) -> Mapa {
    let grade = Grade::do_contorno(&v.contorno);
    let ob = obstaculos_na_faixa(cena, Faixa::do_nivel(v.elevacao), Some(&grade));
    Mapa {
        contorno: v.contorno.clone(),
        grade,
        fechos: ob.fechos,
        celulas: ob.celulas,
    }
}

/// O ponto da malha com a maior distância livre (regra 5). Empate (até 1e-6 mm) vai ao mais
/// perto do centro da caixa do contorno; depois, ao de menor y e depois de menor x. `None` se a
/// maior distância é zero ou não há ponto dentro.
fn melhor_ponto(mapa: &Mapa) -> Option<[f64; 2]> {
    let pontos: Vec<([f64; 2], f64)> = mapa
        .grade
        .pontos_dentro(&mapa.contorno)
        .into_iter()
        .map(|p| (p, distancia_livre(mapa, p[0], p[1])))
        .collect();
    let maior = pontos
        .iter()
        .map(|&(_, d)| d)
        .fold(f64::NEG_INFINITY, f64::max);
    if maior.is_nan() || maior <= 0.0 {
        return None;
    }
    let (cx, cy) = (mapa.grade.centro_x, mapa.grade.centro_y);
    let dist2 = |p: &[f64; 2]| (p[0] - cx).powi(2) + (p[1] - cy).powi(2);
    pontos
        .iter()
        .filter(|(_, d)| *d >= maior - TOLERANCIA_MM)
        .map(|(p, _)| *p)
        .min_by(|a, b| {
            dist2(a)
                .total_cmp(&dist2(b))
                .then(a[1].total_cmp(&b[1]))
                .then(a[0].total_cmp(&b[0]))
        })
}

/// A distância livre (regra 6): a menor entre as arestas do contorno, os fechos e as células.
fn distancia_livre(mapa: &Mapa, x: f64, y: f64) -> f64 {
    let p = [x, y];
    let mut menor = distancia_as_arestas(&mapa.contorno, x, y);
    for fecho in &mapa.fechos {
        menor = menor.min(distancia_ao_fecho(fecho, p));
    }
    for c in &mapa.celulas {
        menor = menor.min((x - c[0]).hypot(y - c[1]));
    }
    menor
}

/// A direção da foto em planta: o giro horizontal da câmera, unitário. Se é nula, o `cima` em
/// planta; se também é nulo, (0, 1).
fn direcao_em_planta(camera: &CameraVista) -> [f64; 2] {
    unitario(
        camera.alvo[0] - camera.olho[0],
        camera.alvo[1] - camera.olho[1],
    )
    .or_else(|| unitario(camera.cima[0], camera.cima[1]))
    .unwrap_or([0.0, 1.0])
}

fn unitario(x: f64, y: f64) -> Option<[f64; 2]> {
    let comprimento = x.hypot(y);
    (comprimento.is_finite() && comprimento > TOLERANCIA_MM)
        .then(|| [x / comprimento, y / comprimento])
}

/// O alvo: 1000 mm à frente do olho, na mesma altura.
fn alvo_a_partir(olho: V3, direcao: [f64; 2]) -> V3 {
    [
        olho[0] + COMPRIMENTO_DA_DIRECAO_MM * direcao[0],
        olho[1] + COMPRIMENTO_DA_DIRECAO_MM * direcao[1],
        olho[2],
    ]
}

fn finito3(p: V3) -> bool {
    p.iter().all(|c| c.is_finite())
}

fn finito_ou_zero(v: f64) -> f64 {
    if v.is_finite() { v } else { 0.0 }
}

/// A distância de um ponto às arestas do contorno fechado.
fn distancia_as_arestas(contorno: &[PontoPlanta], x: f64, y: f64) -> f64 {
    let n = contorno.len();
    (0..n)
        .map(|i| {
            let a = contorno[i];
            let b = contorno[(i + 1) % n];
            distancia_a_segmento([a.x, a.y], [b.x, b.y], [x, y])
        })
        .fold(f64::INFINITY, f64::min)
}

mod cena;
pub use crate::sessao::{Foto360, PlanoDaFoto360};
pub(crate) use cena::completar_cena;

#[cfg(test)]
mod testes;
