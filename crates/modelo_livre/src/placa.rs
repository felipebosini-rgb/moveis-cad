//! Peça do desenho livre como chapa (etapa 3A, V1a): para cada peça, diz se é uma placa retangular de espessura
//! constante, com medidas, posição, pintura e sentido do veio, ou por que não é. Só a conta: sem tela, sem projeto e
//! sem o limite de espessura da empresa (isso é do V1b).
//!
//! Metros no núcleo; a saída é em milímetros. As faces já estão no sistema do objeto.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use glam::DVec3;
use sketchcraft::components::Only;
use sketchcraft::geom;
use sketchcraft::model::{Id, Model};

use crate::alvos::AlvoRef;
use crate::juntar::{Escolhida, absorver_vazios, pecas_escolhidas};
use crate::peca_fechada;
use crate::seguro::ModeloLivre;
use crate::transformar::pecas_de;
use crate::veio;

/// Folga (m) para um vértice estar sobre um plano: o núcleo aceita 0,01 mm fora do plano, para cada lado.
const FOLGA_M: f64 = 2e-5;
/// Duas direções são a mesma quando `|a·b|` passa deste valor (cerca de 0,06 grau).
const MESMA_DIRECAO: f64 = 1.0 - 5e-7;
/// Espessura (m) abaixo da qual não há peça, só superfície (0,1 mm).
const ESPESSURA_MINIMA_M: f64 = 1e-4;
/// Cosseno mínimo entre a normal e a direção para cima para ela decidir qual lado é a frente.
const CIMA_MINIMO: f64 = 1e-3;
/// Distância (m) mínima entre o centro da peça e o do modelo, na direção da normal, para decidir o lado da frente.
const AFASTADO_MINIMO_M: f64 = 1e-3;
/// Diferença (m) abaixo da qual os dois lados são do mesmo tamanho (peça quadrada).
const QUADRADA_M: f64 = 1e-6;
/// Diferença (m) entre dois lados do contorno abaixo da qual vale o de menor par de ids.
const EMPATE_LADO_M: f64 = 1e-9;
/// Diferença relativa de área abaixo da qual dois grupos de direção empatam; entre eles, vale o mais próximo de `cima`.
const EMPATE_DIRECAO: f64 = 1e-6;
/// Diferença de |normal·cima| abaixo da qual vale a direção que apareceu primeiro.
const EMPATE_COSSENO: f64 = 1e-6;
/// Diferença de área (m²) entre os dois lados abaixo da qual vale o lado principal.
const EMPATE_LADO_M2: f64 = 1e-6;

/// Por que uma peça do desenho continua desenho.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MotivoDeFicar {
    Componente,
    Oculta,
    Bloqueada,
    NaoFechada,
    EspessuraVaria,
    BordaInclinada,
    Recortada,
}

impl fmt::Display for MotivoDeFicar {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let texto = match self {
            Self::Componente => "é um componente do desenho",
            Self::Oculta => "está oculta",
            Self::Bloqueada => "está bloqueada",
            Self::NaoFechada => {
                "não é uma peça fechada: falta uma face, ou ela se toca só por uma linha"
            }
            Self::EspessuraVaria => {
                "não tem espessura constante (tem rebaixo, degrau ou vazio); se são duas peças grudadas, agrupe cada uma"
            }
            Self::BordaInclinada => {
                "tem borda que não está a 90 graus (curva, chanfrada ou roliça)"
            }
            Self::Recortada => "o contorno não é um retângulo",
        };
        f.write_str(texto)
    }
}

/// A pintura que a chapa herda: o nome na tabela de materiais do modelo e se o veio corre no comprimento.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PinturaDaPlaca {
    pub material: String,
    pub veio_no_comprimento: bool,
}

/// Uma peça retangular de espessura constante, em milímetros, no sistema do objeto.
#[derive(Clone, Debug, PartialEq)]
pub struct PlacaPlana {
    /// Eixos unitários de mão direita: `eixo_comprimento × eixo_largura = normal`.
    pub eixo_comprimento: DVec3,
    pub eixo_largura: DVec3,
    /// Normal da face principal, para fora da peça.
    pub normal: DVec3,
    /// O canto da face PRINCIPAL em que o comprimento e a largura valem zero (mm).
    pub canto_mm: DVec3,
    pub comprimento_mm: f64,
    pub largura_mm: f64,
    pub espessura_mm: f64,
    /// `None`: nenhuma face grande pintada.
    pub pintura: Option<PinturaDaPlaca>,
    /// As faces grandes têm pinturas diferentes entre si (entre as pintadas).
    pub pinturas_diferentes: bool,
    /// Alguma face da peça tem uma pintura que a chapa não vai mostrar.
    pub perde_pintura: bool,
}

/// Uma peça do desenho: as faces dela (em ordem de id), ou a instância de componente.
#[derive(Clone, Debug, PartialEq)]
pub struct PecaDoDesenho {
    pub faces: Vec<u32>,
    pub instancia: Option<u32>,
    pub grupo: Option<u32>,
    /// Nome do grupo da peça; vazio se ela está solta. Na instância, o nome dela.
    pub nome: String,
    pub medida: Result<PlacaPlana, MotivoDeFicar>,
}

/// As peças do desenho: primeiro as de face (por menor id de face), depois as instâncias (por id). `cima` é a direção
/// para cima da obra, no sistema do objeto.
pub fn pecas_do_desenho(objeto: &ModeloLivre, cima: DVec3) -> Vec<PecaDoDesenho> {
    let m = objeto.modelo();
    // Um alvo por peça (a menor face dela): `pecas_escolhidas` acha cada peça pela face.
    let todas: Vec<u32> = m.faces.keys().copied().collect();
    let alvos: Vec<AlvoRef> = pecas_de(m, todas)
        .iter()
        .filter_map(|p| p.faces.iter().min().copied())
        .map(AlvoRef::Face)
        .collect();
    let mut pecas = pecas_escolhidas(m, &alvos);
    absorver_vazios(m, &mut pecas);
    // Peça de uma face só é face solta, não peça.
    pecas.retain(|p| p.faces.len() >= 2);
    pecas.sort_by_key(|p| p.faces.iter().next().copied());

    let visiveis = faces_visiveis(m);
    // A direção do veio só se calcula se alguma face tem material.
    let dirs = if m.faces.values().any(|f| f.material.is_some()) {
        veio::direcoes(m)
    } else {
        BTreeMap::new()
    };
    let centro_modelo = centro_do_modelo(m);

    let mut saida: Vec<PecaDoDesenho> = Vec::new();
    for p in &pecas {
        let medida = medir(m, p, visiveis.as_ref(), cima, centro_modelo, &dirs);
        saida.push(PecaDoDesenho {
            faces: p.faces.iter().copied().collect(),
            instancia: None,
            grupo: p.grupo,
            nome: nome_do_grupo(m, p.grupo),
            medida,
        });
    }
    // Instância de componente: não é face, então não tem medida; o grupo dela é o em que ela está.
    for (id, inst) in &m.instances {
        saida.push(PecaDoDesenho {
            faces: Vec::new(),
            instancia: Some(*id),
            grupo: inst.parent,
            nome: inst.name.clone(),
            medida: Err(MotivoDeFicar::Componente),
        });
    }
    saida
}

/// As faces visíveis do modelo. `None` quando o modelo passa do teto de cantos: aí `world_faces` vem vazia e a
/// visibilidade se pergunta face a face (ver `visivel`).
fn faces_visiveis(m: &Model) -> Option<BTreeSet<Id>> {
    if m.over_corner_budget() {
        return None;
    }
    Some(m.world_faces().iter().filter_map(|w| w.face).collect())
}

fn visivel(m: &Model, visiveis: Option<&BTreeSet<Id>>, face: Id) -> bool {
    match visiveis {
        Some(s) => s.contains(&face),
        None => face.checked_add(1).is_some_and(|hi| {
            m.world_faces_of(Only::Faces(face, hi))
                .iter()
                .any(|w| w.face == Some(face))
        }),
    }
}

fn nome_do_grupo(m: &Model, grupo: Option<Id>) -> String {
    grupo
        .and_then(|g| m.groups.get(&g))
        .map(|g| g.name.clone())
        .unwrap_or_default()
}

/// Por que a peça fica desenho, ou, se é placa, as medidas dela.
fn medir(
    m: &Model,
    p: &Escolhida,
    visiveis: Option<&BTreeSet<Id>>,
    cima: DVec3,
    centro_modelo: DVec3,
    dirs: &BTreeMap<Id, DVec3>,
) -> Result<PlacaPlana, MotivoDeFicar> {
    if p.faces.iter().any(|f| !visivel(m, visiveis, *f)) {
        return Err(MotivoDeFicar::Oculta);
    }
    if m.locked_by(p.grupo).is_some() {
        return Err(MotivoDeFicar::Bloqueada);
    }
    let fechada = peca_fechada::conferir(m, &p.faces).map_err(|_| MotivoDeFicar::NaoFechada)?;
    conta(m, &p.faces, &fechada.viradas, cima, centro_modelo, dirs)
}

/// Uma face da peça com o que a conta precisa: a normal (para fora, já virada), a área (m²), os laços (contorno
/// primeiro, depois os furos; cada vértice com o id e o ponto em metros) e a pintura.
struct FaceDaPeca {
    id: Id,
    normal: DVec3,
    area: f64,
    lacos: Vec<Vec<(Id, DVec3)>>,
    material: Option<String>,
}

impl FaceDaPeca {
    fn pontos(&self) -> impl Iterator<Item = DVec3> + '_ {
        self.lacos.iter().flatten().map(|(_, p)| *p)
    }
}

/// De que lado da peça está cada face em relação à espessura.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Lado {
    /// Face grande do alto (na direção da espessura).
    Alto,
    /// Face grande do baixo.
    Baixo,
    /// Face lateral: perpendicular à espessura.
    Borda,
    /// Paralela à espessura, mas não está num plano só (rebaixo, degrau ou vazio).
    Varia,
    /// Inclinada: nem paralela nem perpendicular à espessura.
    Inclinada,
}

fn conta(
    m: &Model,
    ids: &BTreeSet<Id>,
    viradas: &BTreeSet<Id>,
    cima: DVec3,
    centro_modelo: DVec3,
    dirs: &BTreeMap<Id, DVec3>,
) -> Result<PlacaPlana, MotivoDeFicar> {
    let faces = faces_da_peca(m, ids, viradas);
    // Sem face não há peça: a conferência de peça fechada já teria recusado.
    let n0 = direcao_da_espessura(&faces, cima).ok_or(MotivoDeFicar::NaoFechada)?;
    let (alto, baixo) = extremos(&faces, n0);
    let espessura = alto - baixo;
    if espessura <= ESPESSURA_MINIMA_M {
        return Err(MotivoDeFicar::EspessuraVaria);
    }
    let lados = classificar(&faces, n0, alto, baixo, espessura)?;

    let centro_peca = centro(caixa_de(faces.iter().flat_map(|f| f.pontos())));
    let normal = lado_da_frente(n0, cima, centro_peca, centro_modelo);
    // A face principal é a do alto se a normal aponta para o mesmo lado de n0; senão, a do baixo.
    let lado_principal = if normal.dot(n0) > 0.0 {
        Lado::Alto
    } else {
        Lado::Baixo
    };
    let mut da_principal: Vec<&FaceDaPeca> = Vec::new();
    let mut da_verso: Vec<&FaceDaPeca> = Vec::new();
    for (f, lado) in faces.iter().zip(&lados) {
        if *lado == lado_principal {
            da_principal.push(f);
        } else if *lado != Lado::Borda {
            da_verso.push(f);
        }
    }

    // Contorno: os lados que aparecem uma vez só entre as faces da principal (o comum a duas divide a face).
    let contorno = lados_de_contorno(&da_principal);
    let mut maior: Option<(f64, DVec3)> = None;
    for (a, b) in &contorno {
        let lado = *b - *a;
        let comprimento = lado.length();
        if maior.is_none_or(|(c, _)| comprimento > c + EMPATE_LADO_M) {
            maior = Some((comprimento, lado));
        }
    }
    let (_, lado_maior) = maior.ok_or(MotivoDeFicar::Recortada)?;
    let u = (lado_maior - normal * lado_maior.dot(normal)).normalize_or_zero();
    if u == DVec3::ZERO {
        return Err(MotivoDeFicar::Recortada);
    }
    let v = normal.cross(u);
    let pontos: Vec<DVec3> = da_principal.iter().flat_map(|f| f.pontos()).collect();
    let (u0, u1) = extensao(&pontos, u);
    let (v0, v1) = extensao(&pontos, v);
    // Retângulo: cada lado tem as duas pontas sobre a mesma linha do retângulo que o envolve.
    let linhas = [(u, u0), (u, u1), (v, v0), (v, v1)];
    let retangulo = contorno.iter().all(|(a, b)| {
        linhas.iter().any(|(eixo, valor)| {
            (a.dot(*eixo) - valor).abs() <= FOLGA_M && (b.dot(*eixo) - valor).abs() <= FOLGA_M
        })
    });
    if !retangulo {
        return Err(MotivoDeFicar::Recortada);
    }

    // Comprimento é o lado maior; se a peça é quadrada, o mais em pé.
    let lu = u1 - u0;
    let lv = v1 - v0;
    let base = if (lu - lv).abs() < QUADRADA_M {
        veio::mais_em_pe(u, v)
    } else if lu > lv {
        u
    } else {
        v
    };
    let eixo_comprimento = veio::com_sentido(base);
    let eixo_largura = normal.cross(eixo_comprimento);
    let comprimento = lu.max(lv);
    let largura = lu.min(lv);

    // O canto: o ponto da principal com menor comprimento e menor largura.
    let (c0, _) = extensao(&pontos, eixo_comprimento);
    let (w0, _) = extensao(&pontos, eixo_largura);
    let canto = pontos
        .iter()
        .copied()
        .min_by(|a, b| {
            let da = (a.dot(eixo_comprimento) - c0).powi(2) + (a.dot(eixo_largura) - w0).powi(2);
            let db = (b.dot(eixo_comprimento) - c0).powi(2) + (b.dot(eixo_largura) - w0).powi(2);
            da.total_cmp(&db)
        })
        .ok_or(MotivoDeFicar::Recortada)?;

    // Pintura: o material de maior área somada nas duas faces grandes (empate: o de maior área na principal).
    let escolha = material_da_chapa(&da_principal, &da_verso);
    let pintura = escolha.map(|(nome, na_principal)| {
        let lado = if na_principal {
            &da_principal
        } else {
            &da_verso
        };
        let veio_no_comprimento =
            veio_no_comprimento(lado, &nome, dirs, eixo_comprimento, eixo_largura);
        PinturaDaPlaca {
            material: nome,
            veio_no_comprimento,
        }
    });
    let grandes: BTreeSet<&str> = da_principal
        .iter()
        .chain(da_verso.iter())
        .filter_map(|f| f.material.as_deref())
        .collect();
    let pinturas_diferentes = grandes.len() > 1;
    let perde_pintura = faces.iter().any(|f| match f.material.as_deref() {
        None => false,
        Some(nome) => pintura.as_ref().is_none_or(|p| p.material != nome),
    });

    Ok(PlacaPlana {
        eixo_comprimento,
        eixo_largura,
        normal,
        canto_mm: canto * 1000.0,
        comprimento_mm: comprimento * 1000.0,
        largura_mm: largura * 1000.0,
        espessura_mm: espessura * 1000.0,
        pintura,
        pinturas_diferentes,
        perde_pintura,
    })
}

fn faces_da_peca(m: &Model, ids: &BTreeSet<Id>, viradas: &BTreeSet<Id>) -> Vec<FaceDaPeca> {
    let mut saida = Vec::new();
    for id in ids {
        let Some(face) = m.faces.get(id) else {
            continue;
        };
        let contorno = pontos_do_laco(m, &face.outer);
        let pts: Vec<DVec3> = contorno.iter().map(|(_, p)| *p).collect();
        let mut normal = geom::newell(&pts);
        if viradas.contains(id) {
            normal = -normal;
        }
        let mut lacos = vec![contorno];
        lacos.extend(face.holes.iter().map(|h| pontos_do_laco(m, h)));
        saida.push(FaceDaPeca {
            id: *id,
            normal,
            area: peca_fechada::area_pelo_contorno(m, face),
            lacos,
            material: face.material.clone(),
        });
    }
    saida
}

fn pontos_do_laco(m: &Model, laco: &[Id]) -> Vec<(Id, DVec3)> {
    laco.iter()
        .filter_map(|v| m.vertices.get(v).map(|vx| (*v, vx.p)))
        .collect()
}

/// A direção da espessura: junta as faces por direção (a 1ª de cada grupo é a referência). Ficam os grupos com área
/// até `EMPATE_DIRECAO` do maior (cada um comparado com o maior, para o empate não encadear); entre eles, o mais
/// próximo de `cima` (|normal·cima| maior, diferença acima de `EMPATE_COSSENO`); persistindo, o que apareceu primeiro.
/// A normal da maior face desse grupo é `n0` (empate: menor id).
fn direcao_da_espessura(faces: &[FaceDaPeca], cima: DVec3) -> Option<DVec3> {
    // (referência, soma das áreas, índice da maior face)
    let mut grupos: Vec<(DVec3, f64, usize)> = Vec::new();
    for (i, f) in faces.iter().enumerate() {
        match grupos
            .iter()
            .position(|g| f.normal.dot(g.0).abs() > MESMA_DIRECAO)
        {
            Some(k) => {
                let g = &mut grupos[k];
                g.1 += f.area;
                if f.area > faces[g.2].area {
                    g.2 = i;
                }
            }
            None => grupos.push((f.normal, f.area, i)),
        }
    }
    let maior_area = grupos.iter().map(|g| g.1).fold(f64::NEG_INFINITY, f64::max);
    let mut escolhido: Option<&(DVec3, f64, usize)> = None;
    for g in grupos
        .iter()
        .filter(|g| g.1 >= maior_area * (1.0 - EMPATE_DIRECAO))
    {
        escolhido = match escolhido {
            None => Some(g),
            Some(e) if g.0.dot(cima).abs() > e.0.dot(cima).abs() + EMPATE_COSSENO => Some(g),
            Some(e) => Some(e),
        };
    }
    escolhido.map(|g| faces[g.2].normal)
}

/// O alto e o baixo da peça na direção `n0`: a maior e a menor distância dos vértices.
fn extremos(faces: &[FaceDaPeca], n0: DVec3) -> (f64, f64) {
    faces
        .iter()
        .flat_map(|f| f.pontos())
        .map(|p| p.dot(n0))
        .fold((f64::NEG_INFINITY, f64::INFINITY), |(hi, lo), d| {
            (hi.max(d), lo.min(d))
        })
}

fn classificar(
    faces: &[FaceDaPeca],
    n0: DVec3,
    alto: f64,
    baixo: f64,
    espessura: f64,
) -> Result<Vec<Lado>, MotivoDeFicar> {
    let lados: Vec<Lado> = faces
        .iter()
        .map(|f| {
            let cos = f.normal.dot(n0).abs();
            if f.pontos().all(|p| (p.dot(n0) - alto).abs() <= FOLGA_M) {
                Lado::Alto
            } else if f.pontos().all(|p| (p.dot(n0) - baixo).abs() <= FOLGA_M) {
                Lado::Baixo
            } else if cos * espessura <= FOLGA_M {
                Lado::Borda
            } else if cos > MESMA_DIRECAO {
                Lado::Varia
            } else {
                Lado::Inclinada
            }
        })
        .collect();
    let tem = |l: Lado| lados.contains(&l);
    // Sem face do alto ou do baixo, ou com alguma inclinada: borda inclinada (vale também se há as duas).
    if !tem(Lado::Alto) || !tem(Lado::Baixo) || tem(Lado::Inclinada) {
        return Err(MotivoDeFicar::BordaInclinada);
    }
    if tem(Lado::Varia) {
        return Err(MotivoDeFicar::EspessuraVaria);
    }
    Ok(lados)
}

/// A normal para fora da peça (±`n0`): a que olha para cima; se a peça está em pé, a que se afasta do centro do
/// modelo; se nem isso decide, a frente do móvel (−Y, pelo `com_sentido`).
fn lado_da_frente(n0: DVec3, cima: DVec3, centro_peca: DVec3, centro_modelo: DVec3) -> DVec3 {
    let para_cima = n0.dot(cima);
    if para_cima.abs() >= CIMA_MINIMO {
        return if para_cima > 0.0 { n0 } else { -n0 };
    }
    let afasta = (centro_peca - centro_modelo).dot(n0);
    if afasta.abs() >= AFASTADO_MINIMO_M {
        return if afasta > 0.0 { n0 } else { -n0 };
    }
    -veio::com_sentido(n0)
}

/// Os lados do contorno da principal: os que aparecem uma vez só entre as faces dela, na ordem dos pares de ids.
fn lados_de_contorno(principal: &[&FaceDaPeca]) -> Vec<(DVec3, DVec3)> {
    let mut contagem: BTreeMap<(Id, Id), (usize, DVec3, DVec3)> = BTreeMap::new();
    for f in principal {
        for laco in &f.lacos {
            let n = laco.len();
            for (i, &(ia, pa)) in laco.iter().enumerate() {
                let (ib, pb) = laco[(i + 1) % n];
                let chave = (ia.min(ib), ia.max(ib));
                contagem
                    .entry(chave)
                    .and_modify(|e| e.0 += 1)
                    .or_insert((1, pa, pb));
            }
        }
    }
    contagem
        .into_values()
        .filter(|(c, _, _)| *c == 1)
        .map(|(_, a, b)| (a, b))
        .collect()
}

/// Menor e maior valor dos pontos sobre o eixo.
fn extensao(pontos: &[DVec3], eixo: DVec3) -> (f64, f64) {
    pontos
        .iter()
        .map(|p| p.dot(eixo))
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| {
            (lo.min(x), hi.max(x))
        })
}

/// Área (m²) de cada material pintado no lado, pelo nome.
fn areas_por_material<'a>(lado: &[&'a FaceDaPeca]) -> BTreeMap<&'a str, f64> {
    let mut areas: BTreeMap<&'a str, f64> = BTreeMap::new();
    for f in lado {
        if let Some(nome) = f.material.as_deref() {
            *areas.entry(nome).or_insert(0.0) += f.area;
        }
    }
    areas
}

/// A pintura da chapa: o material de maior área somada nas duas faces grandes. Empate na soma: o de maior área na
/// principal; persistindo, o nome em ordem alfabética. Devolve o nome e se o veio sai do lado da principal, que é o
/// lado em que esse material tem mais área (empate: principal).
fn material_da_chapa(principal: &[&FaceDaPeca], verso: &[&FaceDaPeca]) -> Option<(String, bool)> {
    let na_principal = areas_por_material(principal);
    let no_verso = areas_por_material(verso);
    let mut total: BTreeMap<&str, f64> = BTreeMap::new();
    for (nome, area) in na_principal.iter().chain(no_verso.iter()) {
        *total.entry(nome).or_insert(0.0) += area;
    }
    // Em ordem alfabética: o primeiro que persistir empatado fica.
    let mut melhor: Option<(&str, f64, f64)> = None;
    for (nome, soma) in total {
        let area_principal = na_principal.get(nome).copied().unwrap_or(0.0);
        let vence = match melhor {
            None => true,
            Some((_, soma_melhor, principal_melhor)) => {
                if soma > soma_melhor + EMPATE_LADO_M2 {
                    true
                } else if soma_melhor > soma + EMPATE_LADO_M2 {
                    false
                } else {
                    area_principal > principal_melhor + EMPATE_LADO_M2
                }
            }
        };
        if vence {
            melhor = Some((nome, soma, area_principal));
        }
    }
    let (nome, _, _) = melhor?;
    let area_verso = no_verso.get(nome).copied().unwrap_or(0.0);
    let area_principal = na_principal.get(nome).copied().unwrap_or(0.0);
    let veio_da_principal = area_verso <= area_principal + EMPATE_LADO_M2;
    Some((nome.to_string(), veio_da_principal))
}

/// O veio corre no comprimento se, na maior face do lado com essa pintura, `|d·comprimento| ≥ |d·largura|`. Face sem
/// direção conta como comprimento.
fn veio_no_comprimento(
    lado: &[&FaceDaPeca],
    nome: &str,
    dirs: &BTreeMap<Id, DVec3>,
    eixo_comprimento: DVec3,
    eixo_largura: DVec3,
) -> bool {
    let maior = lado
        .iter()
        .filter(|f| f.material.as_deref() == Some(nome))
        .fold(None::<&FaceDaPeca>, |melhor, f| match melhor {
            Some(m) if f.area <= m.area => Some(m),
            _ => Some(f),
        });
    let Some(face) = maior else {
        return true;
    };
    match dirs.get(&face.id) {
        Some(d) => d.dot(eixo_comprimento).abs() >= d.dot(eixo_largura).abs(),
        None => true,
    }
}

fn caixa_de(pontos: impl Iterator<Item = DVec3>) -> Option<(DVec3, DVec3)> {
    pontos.fold(None, |acc, p| {
        Some(match acc {
            None => (p, p),
            Some((lo, hi)) => (lo.min(p), hi.max(p)),
        })
    })
}

fn centro(caixa: Option<(DVec3, DVec3)>) -> DVec3 {
    caixa.map_or(DVec3::ZERO, |(lo, hi)| (lo + hi) * 0.5)
}

/// O centro da caixa de todas as faces do modelo.
fn centro_do_modelo(m: &Model) -> DVec3 {
    let pontos = m
        .faces
        .values()
        .flat_map(|f| f.outer.iter().chain(f.holes.iter().flatten()))
        .filter_map(|v| m.vertices.get(v))
        .map(|v| v.p);
    centro(caixa_de(pontos))
}
