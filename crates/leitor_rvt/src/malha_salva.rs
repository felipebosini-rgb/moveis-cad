//! Segunda passada: a malha que o Revit salvou, para conferir as paredes calculadas ([`conferir`], o
//! padrão, que desenha pela malha só as que ela contradiz na altura ou na espessura) ou para desenhar todas
//! ([`aplicar`], que também pega as lajes de patamar de escada).
//!
//! A `rvt` calcula o contorno da parede pelo eixo e pelas regras de encontro, e às vezes erra. O
//! arquivo também guarda a malha 3D que o Revit desenhou por último, e a exportação só a usa em quem
//! saiu como caixa e em algumas paredes de uma camada. Aqui a mesma função pública da biblioteca é
//! chamada de novo, só para essas peças.
//!
//! Como a passada não deixa o modelo pela metade:
//!
//! 1. As candidatas são **copiadas** para um modelo pequeno (o recorte), marcadas lá como caixa, que
//!    é o que a biblioteca aceita trocar. O modelo de verdade não é tocado e não é copiado inteiro.
//! 2. A biblioteca trabalha no recorte. Erro, panic ou limite de tamanho no meio: o recorte é jogado
//!    fora.
//! 3. Só depois que ela termina bem, o corpo e as propriedades de quem **recebeu** malha passam para o
//!    modelo: de todas em [`aplicar`], e em [`conferir`] só das paredes contraditas, depois de comparar
//!    todas. Quem não recebeu nunca foi mexido.
//!
//! # A regra da conferência
//!
//! O corpo calculado e a malha são medidos no mesmo referencial, na direção da parede calculada:
//!
//! - O corpo calculado é medido **depois** dos recortes que o IFC manda fazer nele: o perfil editado da
//!   parede e o vão que outra peça abre nela (ver [`recortar_medidas`]). A malha já vem recortada.
//! - **Altura ou espessura:** base, topo ou espessura a mais de [`TOLERANCIA_MM`]. Só esta parede troca o
//!   cálculo pela malha: nos pares medidos, a malha acerta onde o cálculo errou muito mais que o contrário.
//! - **Comprimento, em corpo de uma peça só:** qualquer ponta a mais de [`TOLERANCIA_MM`]. O IFC do
//!   Revit traz nessas paredes o próprio desenho salvo, então a ponta tem de ser a mesma.
//! - **Comprimento, em corpo de camadas** que terminam em lugares diferentes ([`FONTE_CAMADAS`]): só a
//!   malha que **passa** da ponta calculada. A malha termina reta, na primeira camada que para, e o
//!   IFC do Revit leva as outras adiante: parar antes é a repartição normal do canto, e em 2024
//!   acontece em mais da metade delas. Passar da ponta não tem essa explicação.
//!
//! Precisão e cobertura medidas: `docs/leitor-rvt-resultado-v031.md`.
//!
//! A malha já vem com os furos de portas e janelas. Por isso [`soltar_vaos`] tira do IFC o corte
//! (`IfcRelVoidsElement`) dessas peças e devolve o vínculo, que vai para o relatório.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::panic::{AssertUnwindSafe, catch_unwind};

use rvt::control::CancelToken;
use rvt::ifc::IfcModel;
use rvt::ifc::body_geometry::{body_mesh, element_body};
use rvt::ifc::entities::{
    BrepTriangle, Extrusion, IfcBooleanOp, IfcEntity, ProfileDef, PropertySet, PropertyValue,
    SolidShape,
};
use rvt::ifc::saved_meshes::SAVED_MESH_BODY_SOURCE;

use crate::relatorio::{MotivoDeConferir, VinculoDeVao};
use crate::{fonte_de_forma, texto_do_panic};

/// Diferença de altura ou de espessura, em mm, acima da qual a malha e o cálculo discordam.
pub(crate) const TOLERANCIA_MM: f64 = 5.0;
/// `BodySource` da laje de patamar que a `rvt` calcula.
const FONTE_LAJE_DE_PATAMAR: &str = "partition_landing_slab";
/// `BodySource` da parede calculada em camadas, que podem terminar em lugares diferentes.
const FONTE_CAMADAS: &str = "partition_wall_centreline_layer_joins";
/// `BodySource` de quem saiu como a caixa do registro: o que a biblioteca aceita trocar por malha.
const FONTE_CAIXA: &str = "partition_element_record_bbox";
const MM_POR_PE: f64 = 304.8;

/// O que [`aplicar`] fez.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct Passada {
    /// Índices, no modelo, das peças que passaram a ter a malha salva.
    pub convertidas: BTreeSet<usize>,
    /// Das convertidas, as **paredes** em que a malha difere do corpo calculado em mais de
    /// [`TOLERANCIA_MM`] na base, no topo ou na espessura.
    pub divergentes: BTreeSet<usize>,
}

/// O que [`conferir`] achou. Índices no modelo, só de paredes.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct Conferencia {
    /// Paredes calculadas que têm malha salva e puderam ser comparadas com ela.
    pub conferidas: BTreeSet<usize>,
    /// Das conferidas, as que diferem da malha: o motivo e a maior diferença dele, em mm inteiros.
    pub divergentes: BTreeMap<usize, (MotivoDeConferir, u32)>,
    /// Paredes em que a medição deu panic, com o texto técnico: ficaram sem conferência.
    pub falhas: BTreeMap<usize, String>,
    /// Das divergentes, as de altura ou espessura: passaram a ser desenhadas pela malha.
    pub trocadas: Passada,
    /// As de altura ou espessura que ficaram com o cálculo, porque a malha não serve para desenhar.
    pub sem_troca: BTreeSet<usize>,
}

/// Por que a segunda passada não valeu. O modelo ficou como estava.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Parada {
    /// A leitura foi cancelada (tempo esgotado).
    Cancelada,
    /// A biblioteca deu erro, panic ou passou de um limite no meio (texto técnico).
    Falhou(String),
}

/// O elemento é parede (`IfcWall` ou `IfcWallStandardCase`).
pub(crate) fn e_parede(tipo: &str) -> bool {
    tipo.eq_ignore_ascii_case("IFCWALL") || tipo.eq_ignore_ascii_case("IFCWALLSTANDARDCASE")
}

/// Põe a malha salva nas paredes e nas lajes de patamar de `modelo`.
///
/// `passada` é a função da biblioteca (os testes põem outra): recebe o recorte, com as candidatas
/// marcadas como caixa, e troca o corpo de quem tem malha. Com erro, panic ou cancelamento, `modelo`
/// sai exatamente como entrou.
pub(crate) fn aplicar(
    modelo: &mut IfcModel,
    cancelar: &CancelToken,
    passada: impl FnOnce(&mut IfcModel) -> Result<(), String>,
) -> Result<Passada, Parada> {
    let candidatas = candidatas(modelo);
    if candidatas.is_empty() {
        return Ok(Passada::default());
    }
    let recorte = passar(modelo, &candidatas, cancelar, passada)?;
    Ok(devolver(modelo, &candidatas, recorte, |_| true))
}

/// Compara cada parede calculada de `modelo` com a malha salva, e desenha pela malha só as que ela
/// contradiz na altura ou na espessura ([`trocadas`](Conferencia::trocadas)). As outras não mudam.
/// `passada` é como em [`aplicar`]; com erro, panic ou cancelamento, `modelo` sai exatamente como entrou.
/// Panic ao medir uma parede só tira a conferência dela ([`falhas`](Conferencia::falhas)).
pub(crate) fn conferir(
    modelo: &mut IfcModel,
    cancelar: &CancelToken,
    passada: impl FnOnce(&mut IfcModel) -> Result<(), String>,
) -> Result<Conferencia, Parada> {
    conferir_com(modelo, cancelar, passada, diferenca)
}

/// [`conferir`] com a medição de cada parede em `medir` (os testes põem outra).
fn conferir_com(
    modelo: &mut IfcModel,
    cancelar: &CancelToken,
    passada: impl FnOnce(&mut IfcModel) -> Result<(), String>,
    medir: impl Fn(&IfcEntity, &[Recorte], &SolidShape) -> Medicao,
) -> Result<Conferencia, Parada> {
    let mut candidatas = candidatas(modelo);
    candidatas.retain(|&indice| {
        matches!(&modelo.entities[indice], IfcEntity::BuildingElement { ifc_type, .. } if e_parede(ifc_type))
    });
    let mut feito = Conferencia::default();
    if candidatas.is_empty() {
        return Ok(feito);
    }
    let recorte = passar(modelo, &candidatas, cancelar, passada)?;
    let recortes = recortes_das_paredes(modelo);
    // A biblioteca só acrescenta entidades no fim: as candidatas continuam nas primeiras posições.
    for (&indice, nova) in candidatas.iter().zip(&recorte.entities) {
        if cancelar.is_cancelled() {
            return Err(Parada::Cancelada);
        }
        let calculada = &modelo.entities[indice];
        let recortes = recortes.get(&indice).map_or(&[][..], Vec::as_slice);
        let Some(malha) = malha_recebida(calculada, nova) else {
            continue;
        };
        let diferenca = match sem_cair(|| medir(calculada, recortes, malha)) {
            Ok(Some(diferenca)) => diferenca,
            Ok(None) => continue,
            Err(texto) => {
                feito.falhas.insert(indice, texto);
                continue;
            }
        };
        feito.conferidas.insert(indice);
        if let Some(achada) = diferenca {
            feito.divergentes.insert(indice, achada);
        }
    }
    let trocar: BTreeSet<usize> = feito
        .divergentes
        .iter()
        .filter(|(_, (motivo, _))| *motivo == MotivoDeConferir::AlturaOuEspessura)
        .map(|(&indice, _)| indice)
        .collect();
    feito.trocadas = devolver(modelo, &candidatas, recorte, |indice| {
        trocar.contains(&indice)
    });
    // Todas divergem, pela medida da conferência. A de `devolver` não conta os recortes da parede.
    feito
        .trocadas
        .divergentes
        .clone_from(&feito.trocadas.convertidas);
    feito.sem_troca = &trocar - &feito.trocadas.convertidas;
    Ok(feito)
}

/// Roda `f` e troca um panic pelo texto dele.
fn sem_cair<T>(f: impl FnOnce() -> T) -> Result<T, String> {
    catch_unwind(AssertUnwindSafe(f))
        .map_err(|carga| format!("panic: {}", texto_do_panic(carga.as_ref())))
}

/// Copia as candidatas para um recorte e roda a passada da biblioteca nele. `modelo` não muda.
fn passar(
    modelo: &IfcModel,
    candidatas: &[usize],
    cancelar: &CancelToken,
    passada: impl FnOnce(&mut IfcModel) -> Result<(), String>,
) -> Result<IfcModel, Parada> {
    let mut recorte = recortar(modelo, candidatas);
    // O recorte é descartado no erro, então um panic no meio não deixa nada quebrado para trás.
    let resultado = sem_cair(|| passada(&mut recorte));
    if cancelar.is_cancelled() {
        return Err(Parada::Cancelada);
    }
    match resultado {
        Ok(Ok(())) => Ok(recorte),
        Ok(Err(texto)) | Err(texto) => Err(Parada::Falhou(texto)),
    }
}

/// A malha que `nova` (a cópia no recorte) recebeu da biblioteca. `None` quando não recebeu, ou quando
/// não é a cópia de `original`.
fn malha_recebida<'a>(original: &IfcEntity, nova: &'a IfcEntity) -> Option<&'a SolidShape> {
    let IfcEntity::BuildingElement { type_guid: tag, .. } = original else {
        return None;
    };
    match nova {
        IfcEntity::BuildingElement {
            type_guid,
            property_set,
            solid_shape: Some(malha),
            ..
        } if type_guid == tag
            && fonte_de_forma(property_set.as_ref()) == Some(SAVED_MESH_BODY_SOURCE) =>
        {
            Some(malha)
        }
        _ => None,
    }
}

/// Uma peça medida na direção da parede, em mm.
#[derive(Debug, Clone, Copy)]
struct Medidas {
    /// Onde a parede começa e acaba, no eixo dela.
    pontas: [f64; 2],
    espessura: f64,
    base: f64,
    topo: f64,
}

impl Medidas {
    /// `atravessado` é a direção da espessura, em planta.
    fn de(vertices: &[[f64; 3]], [nx, ny]: [f64; 2]) -> Self {
        let faixa = |medir: &dyn Fn(&[f64; 3]) -> f64| {
            vertices
                .iter()
                .map(medir)
                .fold([f64::INFINITY, f64::NEG_INFINITY], |[menor, maior], v| {
                    [menor.min(v), maior.max(v)]
                })
                .map(|v| v * MM_POR_PE)
        };
        let [de, ate] = faixa(&|p| p[0] * nx + p[1] * ny);
        let [base, topo] = faixa(&|p| p[2]);
        Self {
            pontas: faixa(&|p| p[1] * nx - p[0] * ny),
            espessura: ate - de,
            base,
            topo,
        }
    }
}

/// Até quantas bordas, somadas em todas as verticais, [`recortar_medidas`] examina numa parede. Uma de
/// verdade fica muito abaixo; um arquivo estragado não prende a leitura.
const CONTAS_MAXIMAS: usize = 50_000_000;

/// Um recorte que atravessa a parede: o contorno dele no referencial da peça, em pés.
type Recorte = Vec<[f64; 3]>;

/// Os recortes que atravessam cada parede e não têm porta nem janela dentro, por índice da parede: o
/// perfil editado e o vão de outra peça. O vão de porta e janela não muda a base, o topo nem as pontas.
fn recortes_das_paredes(modelo: &IfcModel) -> HashMap<usize, Vec<Recorte>> {
    let mut recortes: HashMap<usize, Vec<Recorte>> = HashMap::new();
    for entidade in &modelo.entities {
        let (IfcEntity::WallProfileOpening {
            host,
            outline_feet,
            axis_turn_radians,
            ..
        }
        | IfcEntity::WallCutOpening {
            host,
            outline_feet,
            axis_turn_radians,
            recess: false,
            ..
        }) = entidade
        else {
            continue;
        };
        if outline_feet.len() < 3 {
            continue;
        }
        let (sen, cos) = axis_turn_radians.sin_cos();
        recortes.entry(*host).or_default().push(
            outline_feet
                .iter()
                .map(|&(ao_longo, z)| [ao_longo * cos, ao_longo * sen, z])
                .collect(),
        );
    }
    recortes
}

/// Faixas de altura que um polígono em pé, `(ao longo, z)`, ocupa na vertical de `x`.
fn faixas_em(poligono: &[[f64; 2]], x: f64) -> Vec<[f64; 2]> {
    let mut alturas: Vec<f64> = poligono
        .iter()
        .zip(poligono.iter().cycle().skip(1))
        .filter(|(a, b)| (a[0] > x) != (b[0] > x))
        .map(|(a, b)| a[1] + (b[1] - a[1]) * (x - a[0]) / (b[0] - a[0]))
        .collect();
    alturas.sort_by(f64::total_cmp);
    alturas
        .as_chunks::<2>()
        .0
        .iter()
        .map(|par| [par[0], par[1]])
        .collect()
}

/// Base, topo e pontas do que sobra do corpo depois dos recortes. A vista lateral da parede é medida em
/// verticais logo ao lado de cada vértice do corpo e dos recortes: entre dois vértices as bordas são
/// retas, então os extremos estão ali. `None` quando não sobra nada, ou quando a conta passaria de
/// [`CONTAS_MAXIMAS`].
fn recortar_medidas(
    medidas: Medidas,
    vertices: &[[f64; 3]],
    triangulos: &[[u32; 3]],
    recortes: &[Recorte],
    [nx, ny]: [f64; 2],
) -> Option<Medidas> {
    /// Distância da vertical ao vértice, e a menor sobra que conta, em mm.
    const FRESTA_MM: f64 = 0.1;
    let de_lado = |p: &[f64; 3]| [(p[1] * nx - p[0] * ny) * MM_POR_PE, p[2] * MM_POR_PE];
    let corpo: Vec<[[f64; 2]; 3]> = triangulos
        .iter()
        .map(|t| t.map(|i| de_lado(&vertices[i as usize])))
        .collect();
    let recortes: Vec<Vec<[f64; 2]>> = recortes
        .iter()
        .map(|recorte| recorte.iter().map(de_lado).collect())
        .collect();
    let mut verticais: Vec<f64> = corpo
        .iter()
        .flatten()
        .chain(recortes.iter().flatten())
        .flat_map(|p| [p[0] - FRESTA_MM, p[0] + FRESTA_MM])
        .collect();
    verticais.sort_by(f64::total_cmp);
    verticais.dedup_by(|a, b| (*a - *b).abs() < FRESTA_MM / 2.0);
    let bordas = 3 * corpo.len() + recortes.iter().map(Vec::len).sum::<usize>();
    if verticais.len().saturating_mul(bordas) > CONTAS_MAXIMAS {
        return None;
    }

    let mut sobra: Option<Medidas> = None;
    for x in verticais {
        let mut cheias: Vec<[f64; 2]> = corpo.iter().flat_map(|t| faixas_em(t, x)).collect();
        for [de, ate] in recortes.iter().flat_map(|recorte| faixas_em(recorte, x)) {
            cheias = cheias
                .into_iter()
                .flat_map(|[base, topo]| [[base, topo.min(de)], [base.max(ate), topo]])
                .filter(|[base, topo]| topo - base > FRESTA_MM)
                .collect();
        }
        for [base, topo] in cheias.into_iter().filter(|[b, t]| t - b > FRESTA_MM) {
            let m = sobra.get_or_insert(Medidas {
                pontas: [x, x],
                base,
                topo,
                ..medidas
            });
            m.pontas = [m.pontas[0].min(x), m.pontas[1].max(x)];
            m.base = m.base.min(base);
            m.topo = m.topo.max(topo);
        }
    }
    sobra
}

/// O resultado de medir uma parede: `None` = não deu para medir; `Some(None)` = confere.
type Medicao = Option<Option<(MotivoDeConferir, u32)>>;

/// Onde a malha difere do corpo calculado da parede, pela regra do topo do arquivo.
fn diferenca(calculada: &IfcEntity, recortes: &[Recorte], malha: &SolidShape) -> Medicao {
    let IfcEntity::BuildingElement { property_set, .. } = calculada else {
        return None;
    };
    let corpo = body_mesh(element_body(calculada, &[])?)?;
    let triangulos = corpo.triangles.iter().copied();
    let normal = normal_da_maior_face(&corpo.vertices, triangulos)?;
    let mut calculado = Medidas::de(&corpo.vertices, normal);
    let mut atravessado = normal;
    // Num pedaço mais curto que grosso a maior face é a da ponta: vale a direção em que a peça mede
    // o mais perto da espessura que o cálculo usou.
    if let Some(espessura) = espessura_declarada(property_set.as_ref()) {
        let virado = [-normal[1], normal[0]];
        let outro = Medidas::de(&corpo.vertices, virado);
        let longe = |m: &Medidas| (m.espessura - espessura * MM_POR_PE).abs();
        if longe(&outro) < longe(&calculado) {
            (calculado, atravessado) = (outro, virado);
        }
    }
    if !recortes.is_empty() {
        calculado = recortar_medidas(
            calculado,
            &corpo.vertices,
            &corpo.triangles,
            recortes,
            atravessado,
        )?;
    }
    let salva = Medidas::de(vertices_da_malha(malha)?.0, atravessado);

    let secao = [
        salva.base - calculado.base,
        salva.topo - calculado.topo,
        salva.espessura - calculado.espessura,
    ]
    .map(f64::abs)
    .into_iter()
    .fold(0.0, f64::max);
    // Quanto a malha passa da ponta calculada, em cada ponta. Negativo: para antes.
    let mut pontas = [
        calculado.pontas[0] - salva.pontas[0],
        salva.pontas[1] - calculado.pontas[1],
    ];
    if fonte_de_forma(property_set.as_ref()) != Some(FONTE_CAMADAS) {
        pontas = pontas.map(f64::abs);
    }
    let comprimento = pontas[0].max(pontas[1]);
    if !(secao.is_finite() && comprimento.is_finite()) {
        return None;
    }
    Some(if secao > TOLERANCIA_MM {
        Some((MotivoDeConferir::AlturaOuEspessura, secao.round() as u32))
    } else if comprimento > TOLERANCIA_MM {
        Some((MotivoDeConferir::Comprimento, comprimento.round() as u32))
    } else {
        None
    })
}

/// Índices das peças que podem trocar o corpo calculado pela malha salva: paredes e lajes de patamar
/// com lugar, origem de forma declarada e um ElementId (o `Tag`) que é só delas.
///
/// Tag repetida (pedaços da mesma peça, cópias de escada de vários pavimentos) fica de fora: a malha
/// é da peça inteira e não se sabe de qual pedaço. Quem é desenhado pelas partes também.
fn candidatas(modelo: &IfcModel) -> Vec<usize> {
    let mut por_tag: HashMap<&str, usize> = HashMap::new();
    let mut inteiros: HashSet<usize> = HashSet::new();
    for entidade in &modelo.entities {
        match entidade {
            IfcEntity::BuildingElement {
                type_guid: Some(tag),
                ..
            } => *por_tag.entry(tag).or_default() += 1,
            IfcEntity::Aggregate { whole, .. } => {
                inteiros.insert(*whole);
            }
            _ => {}
        }
    }
    modelo
        .entities
        .iter()
        .enumerate()
        .filter(|(indice, entidade)| {
            let IfcEntity::BuildingElement {
                ifc_type,
                type_guid: Some(tag),
                location_feet: Some(_),
                property_set,
                representation_map_index: None,
                ..
            } = entidade
            else {
                return false;
            };
            let Some(fonte) = fonte_de_forma(property_set.as_ref()) else {
                return false;
            };
            fonte != SAVED_MESH_BODY_SOURCE
                && (e_parede(ifc_type) || fonte == FONTE_LAJE_DE_PATAMAR)
                && tag.parse::<u64>().is_ok()
                && por_tag.get(tag.as_str()) == Some(&1)
                && !inteiros.contains(indice)
        })
        .map(|(indice, _)| indice)
        .collect()
}

/// Copia as candidatas para um modelo só delas, na mesma ordem, marcadas como caixa.
fn recortar(modelo: &IfcModel, candidatas: &[usize]) -> IfcModel {
    let mut entities: Vec<IfcEntity> = candidatas
        .iter()
        .map(|&indice| modelo.entities[indice].clone())
        .collect();
    for entidade in &mut entities {
        let IfcEntity::BuildingElement {
            property_set: Some(conjunto),
            ..
        } = entidade
        else {
            continue;
        };
        for propriedade in &mut conjunto.properties {
            match propriedade.name.as_str() {
                "BodySource" => propriedade.value = PropertyValue::Text(FONTE_CAIXA.into()),
                "ProfileResolved" => propriedade.value = PropertyValue::Boolean(false),
                _ => {}
            }
        }
    }
    IfcModel {
        entities,
        ..IfcModel::default()
    }
}

/// Passa para o modelo o corpo e as propriedades de quem recebeu no recorte uma malha que dá para
/// desenhar, só dos índices que `quais` aceita.
fn devolver(
    modelo: &mut IfcModel,
    candidatas: &[usize],
    recorte: IfcModel,
    quais: impl Fn(usize) -> bool,
) -> Passada {
    let mut feito = Passada::default();
    // A biblioteca só acrescenta entidades no fim: as candidatas continuam nas primeiras posições.
    for (&indice, nova) in candidatas.iter().zip(recorte.entities) {
        let serve = malha_recebida(&modelo.entities[indice], &nova).is_some_and(da_para_desenhar);
        if !serve || !quais(indice) {
            continue;
        }
        let IfcEntity::BuildingElement {
            property_set: conjunto_novo,
            solid_shape: Some(malha),
            ..
        } = nova
        else {
            continue;
        };
        let IfcEntity::BuildingElement {
            ifc_type,
            property_set,
            extrusion,
            solid_shape,
            ..
        } = &mut modelo.entities[indice]
        else {
            continue;
        };
        if e_parede(ifc_type) {
            let calculado = match (&*solid_shape, &*extrusion) {
                (Some(solido), _) => caixa_do_solido(solido),
                (None, Some(extrusao)) => caixa_da_extrusao(extrusao),
                (None, None) => None,
            };
            if diverge(
                calculado,
                espessura_declarada(property_set.as_ref()),
                &malha,
            ) {
                feito.divergentes.insert(indice);
            }
        }
        *solid_shape = Some(malha);
        *property_set = conjunto_novo;
        feito.convertidas.insert(indice);
    }
    feito
}

/// Para a parede que **já saiu da exportação** com a malha (a que era caixa, ou a que a biblioteca
/// levanta por causa de uma parede cortina): a malha difere do corpo que o registro dava, que
/// continua em `extrusion`.
pub(crate) fn malha_da_exportacao_diverge(entidade: &IfcEntity) -> bool {
    match entidade {
        IfcEntity::BuildingElement {
            solid_shape: Some(malha),
            extrusion: Some(extrusao),
            property_set,
            ..
        } => diverge(
            caixa_da_extrusao(extrusao),
            espessura_declarada(property_set.as_ref()),
            malha,
        ),
        _ => false,
    }
}

/// Base, topo ou espessura da malha a mais de [`TOLERANCIA_MM`] do corpo calculado. `espessura` é a
/// que o cálculo usou, em pés. O comprimento não entra: a malha divide o canto de outro jeito, e por
/// isso ele é sempre "a conferir". O que não se sabe medir conta como divergente.
fn diverge(calculado: Option<Caixa>, espessura: Option<f64>, malha: &SolidShape) -> bool {
    let (Some(calculado), Some(espessura), Some(caixa)) =
        (calculado, espessura, caixa_do_solido(malha))
    else {
        return true;
    };
    let longe = |a: f64, b: f64| ((a - b) * MM_POR_PE).abs() > TOLERANCIA_MM;
    longe(calculado.min[2], caixa.min[2])
        || longe(calculado.max[2], caixa.max[2])
        || !larguras_em_planta(malha)
            .is_some_and(|larguras| larguras.iter().any(|&largura| !longe(largura, espessura)))
}

/// A malha tem triângulos, todos com vértice que existe, e só coordenadas finitas. Com uma que não seja, a
/// `rvt` recusa escrever o IFC inteiro.
fn da_para_desenhar(malha: &SolidShape) -> bool {
    vertices_da_malha(malha).is_some_and(|(vertices, triangulos)| {
        !triangulos.is_empty()
            && triangulos.iter().all(|t| {
                [t.0, t.1, t.2]
                    .iter()
                    .all(|&i| (i as usize) < vertices.len())
            })
            && vertices.iter().flatten().all(|v| v.is_finite())
    })
}

/// Vértices e triângulos de uma forma que já é malha.
fn vertices_da_malha(malha: &SolidShape) -> Option<(&[[f64; 3]], &[BrepTriangle])> {
    match malha {
        SolidShape::TriangulatedFaceSet {
            vertices_feet,
            triangles,
        }
        | SolidShape::FacetedBrep {
            vertices_feet,
            triangles,
        } => Some((vertices_feet, triangles)),
        _ => None,
    }
}

/// Largura da malha em planta, em pés, nas duas direções da parede: a da normal da maior face em pé e
/// a perpendicular a ela. São as duas porque, num pedaço curto, a maior face é a da ponta. O
/// referencial da peça não serve: a `rvt` nem sempre o gira com a parede.
fn larguras_em_planta(malha: &SolidShape) -> Option<[f64; 2]> {
    let (vertices, triangulos) = vertices_da_malha(malha)?;
    let [nx, ny] = normal_da_maior_face(vertices, triangulos.iter().map(|t| [t.0, t.1, t.2]))?;
    let largura = |[x, y]: [f64; 2]| {
        let (menor, maior) = vertices
            .iter()
            .map(|p| p[0] * x + p[1] * y)
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(menor, maior), d| {
                (menor.min(d), maior.max(d))
            });
        maior - menor
    };
    Some([largura([nx, ny]), largura([-ny, nx])])
}

/// Normal, em planta, da direção com mais área em pé. `None` sem face em pé ou com índice inválido.
fn normal_da_maior_face(
    vertices: &[[f64; 3]],
    triangulos: impl IntoIterator<Item = [u32; 3]>,
) -> Option<[f64; 2]> {
    // Área em pé por direção (de 0,1 em 0,1 grau, sem sentido), com a normal do maior triângulo.
    let mut por_direcao: BTreeMap<i64, (f64, f64, [f64; 2])> = BTreeMap::new();
    for t in triangulos {
        let [a, b, c] = t.map(|i| vertices.get(i as usize).copied());
        let (a, b, c) = (a?, b?, c?);
        let (u, v): ([f64; 3], [f64; 3]) = (
            std::array::from_fn(|i| b[i] - a[i]),
            std::array::from_fn(|i| c[i] - a[i]),
        );
        let normal = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        let plana = normal[0].hypot(normal[1]);
        if plana <= 0.0 || normal[2].abs() > 0.01 * plana {
            continue;
        }
        let graus = normal[1].atan2(normal[0]).to_degrees().rem_euclid(180.0);
        let direcao = [normal[0] / plana, normal[1] / plana];
        let faixa = por_direcao
            .entry((graus * 10.0).round() as i64 % 1800)
            .or_insert((0.0, plana, direcao));
        faixa.0 += plana;
        if plana > faixa.1 {
            (faixa.1, faixa.2) = (plana, direcao);
        }
    }
    por_direcao
        .into_values()
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, _, normal)| normal)
}

/// A espessura que a `rvt` usou na parede (propriedade `Thickness`), em pés.
fn espessura_declarada(conjunto: Option<&PropertySet>) -> Option<f64> {
    conjunto?
        .properties
        .iter()
        .find_map(|propriedade| match propriedade.value {
            PropertyValue::LengthFeet(pes) | PropertyValue::PositiveLengthFeet(pes)
                if propriedade.name == "Thickness" =>
            {
                Some(pes)
            }
            _ => None,
        })
}

/// Caixa alinhada ao referencial da peça, em pés.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Caixa {
    min: [f64; 3],
    max: [f64; 3],
}

impl Caixa {
    fn de_pontos(pontos: impl IntoIterator<Item = [f64; 3]>) -> Option<Self> {
        pontos
            .into_iter()
            .map(|ponto| Self {
                min: ponto,
                max: ponto,
            })
            .reduce(Self::unir)
    }

    fn unir(self, outra: Self) -> Self {
        Self {
            min: std::array::from_fn(|i| self.min[i].min(outra.min[i])),
            max: std::array::from_fn(|i| self.max[i].max(outra.max[i])),
        }
    }
}

/// Caixa de um sólido, para comparar com a malha. `None` para as formas que parede não usa. Na
/// diferença (parede menos o recorte), é a caixa do corpo antes do recorte.
fn caixa_do_solido(solido: &SolidShape) -> Option<Caixa> {
    match solido {
        SolidShape::TriangulatedFaceSet { vertices_feet, .. }
        | SolidShape::FacetedBrep { vertices_feet, .. } => {
            Caixa::de_pontos(vertices_feet.iter().copied())
        }
        SolidShape::ExtrudedArea(extrusao) => caixa_da_extrusao(extrusao),
        SolidShape::PlacedExtrusion {
            profile,
            origin_feet,
            axis,
            ref_direction,
            depth_feet,
        } => {
            let z = unitario(*axis)?;
            let ao_longo: f64 = (0..3).map(|i| ref_direction[i] * z[i]).sum();
            let x = unitario(std::array::from_fn(|i| ref_direction[i] - ao_longo * z[i]))?;
            let y = [
                z[1] * x[2] - z[2] * x[1],
                z[2] * x[0] - z[0] * x[2],
                z[0] * x[1] - z[1] * x[0],
            ];
            let pontos = pontos_do_perfil(profile)?;
            Caixa::de_pontos([0.0, *depth_feet].into_iter().flat_map(|w| {
                pontos.iter().map(move |&(u, v)| {
                    std::array::from_fn(|i| origin_feet[i] + u * x[i] + v * y[i] + w * z[i])
                })
            }))
        }
        SolidShape::Compound(partes) => partes
            .iter()
            .map(caixa_do_solido)
            .reduce(|a, b| Some(a?.unir(b?)))?,
        SolidShape::BooleanResult {
            op: IfcBooleanOp::Difference,
            operand_a,
            ..
        } => caixa_do_solido(operand_a),
        SolidShape::BooleanResult {
            op: IfcBooleanOp::Union,
            operand_a,
            operand_b,
        } => Some(caixa_do_solido(operand_a)?.unir(caixa_do_solido(operand_b)?)),
        _ => None,
    }
}

/// Caixa da extrusão vertical: o perfil no plano, de Z zero até a altura.
fn caixa_da_extrusao(extrusao: &Extrusion) -> Option<Caixa> {
    let retangulo = ProfileDef::Rectangle {
        width_feet: extrusao.width_feet,
        depth_feet: extrusao.depth_feet,
    };
    let pontos = pontos_do_perfil(extrusao.profile_override.as_ref().unwrap_or(&retangulo))?;
    Caixa::de_pontos(
        [0.0, extrusao.height_feet]
            .into_iter()
            .flat_map(|z| pontos.iter().map(move |&(x, y)| [x, y, z])),
    )
}

/// Pontos que dão a caixa do perfil (o retângulo do IFC é centrado na origem). `None` para os perfis
/// de aço, que parede não usa.
fn pontos_do_perfil(perfil: &ProfileDef) -> Option<Vec<(f64, f64)>> {
    match perfil {
        ProfileDef::Rectangle {
            width_feet,
            depth_feet,
        } => {
            let (x, y) = (width_feet / 2.0, depth_feet / 2.0);
            Some(vec![(-x, -y), (x, -y), (x, y), (-x, y)])
        }
        ProfileDef::ArbitraryClosed { points }
        | ProfileDef::ArbitraryWithVoids { points, .. }
        | ProfileDef::IndexedPolyCurve { points, .. } => Some(points.clone()),
        ProfileDef::IndexedPolyCurveWithVoids { outer, .. } => Some(outer.points.clone()),
        _ => None,
    }
}

fn unitario(v: [f64; 3]) -> Option<[f64; 3]> {
    let norma = v.iter().map(|c| c * c).sum::<f64>().sqrt();
    (norma.is_finite() && norma > 0.0).then(|| v.map(|c| c / norma))
}

/// Tira do IFC os cortes (`IfcRelVoidsElement`) das peças de `em_malha` (GlobalIds) e devolve o
/// vínculo de cada um: peça, vão e o que preenche o vão. O vão e a ligação dele com a porta
/// (`IfcRelFillsElement`) continuam no IFC.
///
/// O IFC é o que a `rvt` acabou de escrever: uma entidade por linha, `#12=TIPO(...);`. A remoção é
/// feita no próprio `ifc`, sem cópia.
pub(crate) fn soltar_vaos(ifc: &mut Vec<u8>, em_malha: &HashSet<&str>) -> Vec<VinculoDeVao> {
    if em_malha.is_empty() {
        return Vec::new();
    }
    // 1ª volta: as relações. (hospedeiro, vão, trecho da linha) e vão -> preenchimentos.
    let mut cortes: Vec<(u64, u64, std::ops::Range<usize>)> = Vec::new();
    let mut preenchem: BTreeMap<u64, Vec<u64>> = BTreeMap::new();
    let mut inicio = 0;
    for linha in ifc.split_inclusive(|&b| b == b'\n') {
        let trecho = inicio..inicio + linha.len();
        inicio = trecho.end;
        match relacao(linha) {
            Some((Relacao::Corta, peca, vao)) => cortes.push((peca, vao, trecho)),
            Some((Relacao::Preenche, vao, peca)) => preenchem.entry(vao).or_default().push(peca),
            None => {}
        }
    }
    if cortes.is_empty() {
        return Vec::new();
    }
    // 2ª volta: o GlobalId de cada peça citada.
    let citadas: HashSet<u64> = cortes
        .iter()
        .flat_map(|(peca, vao, _)| [*peca, *vao])
        .chain(preenchem.values().flatten().copied())
        .collect();
    let mut global_ids: HashMap<u64, String> = HashMap::with_capacity(citadas.len());
    for linha in ifc.split(|&b| b == b'\n') {
        if let Some((id, resto)) = numero_da_linha(linha)
            && citadas.contains(&id)
            && let Some(global_id) = primeiro_texto(resto)
        {
            global_ids.insert(id, global_id);
        }
    }
    let global_id = |id: u64| global_ids.get(&id).cloned().unwrap_or_default();

    let mut vinculos = Vec::new();
    let mut tirar: Vec<std::ops::Range<usize>> = Vec::new();
    for (peca, vao, trecho) in cortes {
        let Some(hospedeiro) = global_ids
            .get(&peca)
            .filter(|global_id| em_malha.contains(global_id.as_str()))
        else {
            continue;
        };
        tirar.push(trecho);
        let mut anotar = |preenchimento: Option<String>| {
            vinculos.push(VinculoDeVao {
                hospedeiro: hospedeiro.clone(),
                vao: global_id(vao),
                preenchimento,
            });
        };
        match preenchem.get(&vao) {
            Some(pecas) => pecas.iter().for_each(|&id| anotar(Some(global_id(id)))),
            None => anotar(None),
        }
    }
    remover_trechos(ifc, &tirar);
    vinculos
}

/// Remove de `bytes` os trechos (em ordem, sem sobreposição), deslizando o resto para o começo.
fn remover_trechos(bytes: &mut Vec<u8>, trechos: &[std::ops::Range<usize>]) {
    let Some(primeiro) = trechos.first() else {
        return;
    };
    let mut destino = primeiro.start;
    for (k, trecho) in trechos.iter().enumerate() {
        let fim = trechos.get(k + 1).map_or(bytes.len(), |t| t.start);
        bytes.copy_within(trecho.end..fim, destino);
        destino += fim - trecho.end;
    }
    bytes.truncate(destino);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Relacao {
    /// `IfcRelVoidsElement`: (peça, vão).
    Corta,
    /// `IfcRelFillsElement`: (vão, peça que o preenche).
    Preenche,
}

/// A relação de vão da linha, com os números das duas pontas na ordem em que o IFC os traz.
fn relacao(linha: &[u8]) -> Option<(Relacao, u64, u64)> {
    let (_, corpo) = numero_da_linha(linha)?;
    let qual = if corpo.starts_with(b"IFCRELVOIDSELEMENT(") {
        Relacao::Corta
    } else if corpo.starts_with(b"IFCRELFILLSELEMENT(") {
        Relacao::Preenche
    } else {
        return None;
    };
    // As pontas são os dois últimos argumentos: `...,#10,#20);`. O nome e a descrição vêm antes.
    let texto = std::str::from_utf8(corpo).ok()?;
    let mut argumentos = texto.trim_end().strip_suffix(");")?.rsplit(',');
    let ultimo = argumentos.next()?.trim().strip_prefix('#')?.parse().ok()?;
    let penultimo = argumentos.next()?.trim().strip_prefix('#')?.parse().ok()?;
    Some((qual, penultimo, ultimo))
}

/// `#12=RESTO`: o número e o resto da linha.
pub(crate) fn numero_da_linha(linha: &[u8]) -> Option<(u64, &[u8])> {
    let resto = linha.strip_prefix(b"#")?;
    let digitos = resto.iter().take_while(|b| b.is_ascii_digit()).count();
    let numero = std::str::from_utf8(&resto[..digitos]).ok()?.parse().ok()?;
    Some((numero, resto[digitos..].strip_prefix(b"=")?))
}

/// O primeiro argumento, quando é um texto simples (o GlobalId): `TIPO('texto',...`.
fn primeiro_texto(corpo: &[u8]) -> Option<String> {
    let abre = corpo.iter().position(|&b| b == b'(')?;
    let texto = corpo[abre + 1..].strip_prefix(b"'")?;
    let fecha = texto.iter().position(|&b| b == b'\'')?;
    String::from_utf8(texto[..fecha].to_vec()).ok()
}

#[cfg(test)]
mod testes {
    use super::*;
    use rvt::ifc::entities::Property;
    use rvt::ifc::step_writer::{StepOptions, element_global_ids, write_step_with_options};

    /// Elemento de 10 x 0,5 x 10 pés (comprimento em X, espessura em Y), com o corpo calculado.
    fn peca(tipo: &str, tag: &str, fonte: &str) -> IfcEntity {
        let texto = |nome: &str, valor: &str| Property {
            name: nome.into(),
            value: PropertyValue::Text(valor.into()),
        };
        IfcEntity::BuildingElement {
            ifc_type: tipo.into(),
            name: format!("peca {tag}, com 'aspas' e (parênteses)"),
            type_guid: Some(tag.into()),
            predefined_type: None,
            storey_index: None,
            material_index: None,
            property_set: Some(PropertySet {
                name: "RvtElementRecordGeometry".into(),
                properties: vec![
                    texto("BodySource", fonte),
                    Property {
                        name: "ProfileResolved".into(),
                        value: PropertyValue::Boolean(true),
                    },
                    Property {
                        name: "Thickness".into(),
                        value: PropertyValue::LengthFeet(0.5),
                    },
                    texto("ProfileSource", "sketch"),
                ],
            }),
            location_feet: Some([100.0, 50.0, 3.0]),
            rotation_radians: None,
            extrusion: Some(Extrusion::rectangle(10.0, 0.5, 10.0)),
            host_element_index: None,
            material_layer_set_index: None,
            material_profile_set_index: None,
            solid_shape: None,
            representation_map_index: None,
        }
    }

    fn parede(tag: &str) -> IfcEntity {
        peca("IFCWALL", tag, "partition_wall_centreline")
    }

    /// Porta de 4 x 8 pés no meio da peça `hospedeiro`: o vão dela é maior que o furo da malha.
    fn porta(tag: &str, hospedeiro: usize) -> IfcEntity {
        let mut porta = peca("IFCDOOR", tag, "saved_graphics_mesh");
        if let IfcEntity::BuildingElement {
            extrusion,
            host_element_index,
            ..
        } = &mut porta
        {
            *extrusion = Some(Extrusion::rectangle(4.0, 0.5, 8.0));
            *host_element_index = Some(hospedeiro);
        }
        porta
    }

    fn modelo(entities: Vec<IfcEntity>) -> IfcModel {
        IfcModel {
            entities,
            ..IfcModel::default()
        }
    }

    /// Malha feita de caixas `[mínimo, máximo]`.
    fn caixas(partes: &[[[f64; 3]; 2]]) -> SolidShape {
        let mut vertices_feet = Vec::new();
        let mut triangles = Vec::new();
        for [a, b] in partes {
            let n = vertices_feet.len() as u32;
            for z in [a[2], b[2]] {
                vertices_feet.extend([
                    [a[0], a[1], z],
                    [b[0], a[1], z],
                    [b[0], b[1], z],
                    [a[0], b[1], z],
                ]);
            }
            for [p, q, r, s] in [
                [0, 3, 2, 1],
                [4, 5, 6, 7],
                [0, 1, 5, 4],
                [1, 2, 6, 5],
                [2, 3, 7, 6],
                [3, 0, 4, 7],
            ] {
                triangles.push(BrepTriangle(n + p, n + q, n + r));
                triangles.push(BrepTriangle(n + p, n + r, n + s));
            }
        }
        SolidShape::TriangulatedFaceSet {
            vertices_feet,
            triangles,
        }
    }

    /// A parede de [`peca`] como o Revit a salva: já com o furo da porta, de 3 x 7 pés.
    fn malha_furada() -> SolidShape {
        caixas(&[
            [[-5.0, -0.25, 0.0], [-1.5, 0.25, 10.0]],
            [[1.5, -0.25, 0.0], [5.0, 0.25, 10.0]],
            [[-1.5, -0.25, 7.0], [1.5, 0.25, 10.0]],
        ])
    }

    /// Faz com o recorte o que a `rvt` faz: troca o corpo de quem tem malha e anota a recusa no resto.
    fn trocar(recorte: &mut IfcModel, com_malha: &[&str], malha: &SolidShape) {
        for entidade in &mut recorte.entities {
            let IfcEntity::BuildingElement {
                type_guid: Some(tag),
                property_set: Some(conjunto),
                solid_shape,
                ..
            } = entidade
            else {
                panic!("o recorte só tem as candidatas");
            };
            assert_eq!(fonte_de_forma(Some(conjunto)), Some(FONTE_CAIXA));
            assert!(
                conjunto
                    .properties
                    .iter()
                    .any(|p| p.name == "ProfileResolved"
                        && matches!(p.value, PropertyValue::Boolean(false)))
            );
            if com_malha.contains(&tag.as_str()) {
                *solid_shape = Some(malha.clone());
                conjunto.properties.retain(|p| p.name != "ProfileSource");
                for propriedade in &mut conjunto.properties {
                    if propriedade.name == "BodySource" {
                        propriedade.value = PropertyValue::Text(SAVED_MESH_BODY_SOURCE.into());
                    }
                }
            } else {
                conjunto.properties.push(Property {
                    name: "SavedMeshRefusal".into(),
                    value: PropertyValue::Text("no_saved_graphics".into()),
                });
            }
        }
    }

    fn retrato(modelo: &IfcModel) -> String {
        format!("{modelo:?}")
    }

    fn fonte(modelo: &IfcModel, indice: usize) -> &str {
        match &modelo.entities[indice] {
            IfcEntity::BuildingElement { property_set, .. } => {
                fonte_de_forma(property_set.as_ref()).unwrap_or_default()
            }
            _ => "",
        }
    }

    #[test]
    fn so_quem_recebe_malha_muda_e_repetir_nao_muda_nada() {
        let mut m = modelo(vec![
            parede("1"),
            parede("2"),
            peca("IFCSLAB", "3", FONTE_LAJE_DE_PATAMAR),
            peca("IFCSLAB", "4", "partition_floor_sketch"),
            IfcEntity::ElementPropertySet {
                element: 0,
                set: PropertySet {
                    name: "Qto_WallBaseQuantities".into(),
                    properties: vec![Property {
                        name: "NetVolume".into(),
                        value: PropertyValue::VolumeCubicFeet(39.5),
                    }],
                },
            },
        ]);
        if let IfcEntity::BuildingElement {
            material_layer_set_index,
            storey_index,
            ..
        } = &mut m.entities[0]
        {
            (*material_layer_set_index, *storey_index) = (Some(7), Some(1));
        }
        let antes = m.clone();
        let feito = aplicar(&mut m, &CancelToken::new(), |r| {
            assert_eq!(r.entities.len(), 3, "a laje comum não é candidata");
            trocar(r, &["1", "3"], &malha_furada());
            Ok(())
        })
        .expect("a passada termina");
        assert_eq!(feito.convertidas, BTreeSet::from([0, 2]));
        assert!(feito.divergentes.is_empty());
        assert_eq!(fonte(&m, 0), SAVED_MESH_BODY_SOURCE);
        assert_eq!(fonte(&m, 2), SAVED_MESH_BODY_SOURCE);
        // Sem malha: igual ao que era, inclusive sem a recusa que a biblioteca anotou no recorte.
        // As quantidades (índice 4) também ficam.
        for sem_malha in [1, 3, 4] {
            assert_eq!(
                format!("{:?}", m.entities[sem_malha]),
                format!("{:?}", antes.entities[sem_malha])
            );
        }
        assert!(matches!(
            m.entities[0],
            IfcEntity::BuildingElement {
                material_layer_set_index: Some(7),
                storey_index: Some(1),
                extrusion: Some(_),
                ..
            }
        ));

        let uma_vez = retrato(&m);
        let de_novo = aplicar(&mut m, &CancelToken::new(), |r| {
            assert_eq!(r.entities.len(), 1, "quem já tem malha não volta");
            trocar(r, &["1", "3"], &malha_furada());
            Ok(())
        })
        .expect("a passada termina");
        assert!(de_novo.convertidas.is_empty());
        assert_eq!(retrato(&m), uma_vez);
    }

    #[test]
    fn erro_ou_panic_no_meio_deixa_o_modelo_como_estava() {
        let mut m = modelo(vec![parede("1"), parede("2")]);
        let antes = retrato(&m);
        let erro = aplicar(&mut m, &CancelToken::new(), |r| {
            trocar(r, &["1"], &malha_furada());
            Err("fluxo ilegível".into())
        });
        assert_eq!(erro, Err(Parada::Falhou("fluxo ilegível".into())));
        assert_eq!(retrato(&m), antes);

        let panico = aplicar(&mut m, &CancelToken::new(), |r| {
            trocar(r, &["1"], &malha_furada());
            panic!("no meio")
        });
        assert_eq!(panico, Err(Parada::Falhou("panic: no meio".into())));
        assert_eq!(retrato(&m), antes);
    }

    #[test]
    fn cancelamento_no_meio_nao_e_falha_e_nao_muda_o_modelo() {
        let mut m = modelo(vec![parede("1")]);
        let antes = retrato(&m);
        for termina_bem in [true, false] {
            let cancelar = CancelToken::new();
            let resultado = aplicar(&mut m, &cancelar, |r| {
                trocar(r, &["1"], &malha_furada());
                cancelar.cancel();
                termina_bem.then_some(()).ok_or("Cancelled".into())
            });
            assert_eq!(resultado, Err(Parada::Cancelada));
            assert_eq!(retrato(&m), antes);
        }
    }

    #[test]
    fn tag_repetida_peca_feita_de_partes_e_peca_sem_lugar_ficam_de_fora() {
        let mut sem_lugar = parede("5");
        if let IfcEntity::BuildingElement { location_feet, .. } = &mut sem_lugar {
            *location_feet = None;
        }
        let m = modelo(vec![
            // Pedaços da mesma parede, e o patamar copiado nos andares de cima.
            parede("1"),
            parede("1"),
            peca("IFCSLAB", "2", FONTE_LAJE_DE_PATAMAR),
            peca("IFCSLAB", "2", FONTE_LAJE_DE_PATAMAR),
            parede("3"),
            parede("4"),
            sem_lugar,
            parede("sem número"),
            peca("IFCWALL", "6", SAVED_MESH_BODY_SOURCE),
            IfcEntity::Aggregate {
                whole: 5,
                parts: vec![4],
            },
        ]);
        assert_eq!(candidatas(&m), vec![4]);
    }

    #[test]
    fn sem_candidata_a_biblioteca_nem_e_chamada() {
        let mut m = modelo(vec![peca("IFCSLAB", "4", "partition_floor_sketch")]);
        let feito = aplicar(&mut m, &CancelToken::new(), |_| {
            panic!("não era para chamar")
        });
        assert_eq!(feito, Ok(Passada::default()));
    }

    #[test]
    fn divergencia_mede_base_topo_e_espessura_e_ignora_o_comprimento() {
        let mm = |v: f64| v / MM_POR_PE;
        let caso = |min: [f64; 3], max: [f64; 3]| {
            let mut m = modelo(vec![parede("1")]);
            let feito = aplicar(&mut m, &CancelToken::new(), |r| {
                trocar(r, &["1"], &caixas(&[[min, max]]));
                Ok(())
            })
            .expect("a passada termina");
            assert_eq!(feito.convertidas.len(), 1);
            feito.divergentes.contains(&0)
        };
        assert!(!caso([-5.0, -0.25, 0.0], [5.0, 0.25, 10.0]));
        assert!(!caso([-7.0, -0.25, 0.0], [5.0, 0.25, 10.0]), "comprimento");
        assert!(!caso([-5.0, -0.25, 0.0], [5.0, 0.25, 10.0 + mm(4.9)]));
        assert!(
            caso([-5.0, -0.25, 0.0], [5.0, 0.25, 10.0 + mm(5.1)]),
            "topo"
        );
        assert!(caso([-5.0, -0.25, mm(-5.1)], [5.0, 0.25, 10.0]), "base");
        assert!(!caso([-5.0, -0.25, 0.0], [5.0, 0.25 + mm(4.9), 10.0]));
        assert!(
            caso([-5.0, -0.25, 0.0], [5.0, 0.25 + mm(5.1), 10.0]),
            "espessura"
        );
        // Parede ao longo de Y num referencial que não gira com ela, e pedaço mais curto que grosso.
        assert!(!caso([-0.25, -5.0, 0.0], [0.25, 5.0, 10.0]));
        assert!(!caso([0.0, -0.25, 0.0], [0.1, 0.25, 10.0]));
    }

    /// Confere uma parede de 10 x 0,5 x 10 pés, calculada em `fonte`, contra a malha dada.
    fn conferir_uma(fonte: &str, malha: &SolidShape) -> Option<(MotivoDeConferir, u32)> {
        let mut m = modelo(vec![peca("IFCWALL", "1", fonte)]);
        let antes = retrato(&m);
        let feito = conferir(&mut m, &CancelToken::new(), |r| {
            trocar(r, &["1"], malha);
            Ok(())
        })
        .expect("a passada termina");
        assert_eq!(feito.conferidas, BTreeSet::from([0]));
        let achada = feito.divergentes.get(&0).copied();
        // Só a altura e a espessura trocam o cálculo pela malha.
        let trocou = achada.is_some_and(|(m, _)| m == MotivoDeConferir::AlturaOuEspessura);
        assert_eq!(retrato(&m) != antes, trocou);
        assert_eq!(feito.trocadas.convertidas.contains(&0), trocou);
        achada
    }

    #[test]
    fn conferencia_aponta_altura_espessura_e_a_ponta_que_o_canto_nao_explica() {
        use MotivoDeConferir::{AlturaOuEspessura, Comprimento};
        const UMA_PECA: &str = "partition_wall_centreline";
        let mm = |v: f64| v / MM_POR_PE;
        // Folgas da malha, em mm: começo e fim no comprimento, espessura, base e topo.
        let caso = |fonte: &str, [de, ate, espessura, base, topo]: [f64; 5]| {
            let malha = caixas(&[[
                [-5.0 - mm(de), -0.25, mm(base)],
                [5.0 + mm(ate), 0.25 + mm(espessura), 10.0 + mm(topo)],
            ]]);
            conferir_uma(fonte, &malha)
        };
        for fonte in [UMA_PECA, FONTE_CAMADAS] {
            assert_eq!(caso(fonte, [0.0; 5]), None);
            assert_eq!(caso(fonte, [4.9; 5]), None);
            let secao = Some((AlturaOuEspessura, 300));
            assert_eq!(caso(fonte, [0.0, 0.0, 300.0, 0.0, 0.0]), secao);
            assert_eq!(
                caso(fonte, [0.0, 0.0, -100.0, 0.0, 0.0]).map(|d| d.1),
                Some(100)
            );
            assert_eq!(caso(fonte, [0.0, 0.0, 0.0, -300.0, 0.0]), secao);
            assert_eq!(caso(fonte, [0.0, 0.0, 0.0, 0.0, -300.0]), secao);
            // A altura vale antes do comprimento, mesmo menor que ele.
            assert_eq!(caso(fonte, [900.0, 0.0, 0.0, 0.0, 300.0]), secao);
            // Passar da ponta calculada nunca é a repartição do canto.
            assert_eq!(
                caso(fonte, [13.0, 0.0, 0.0, 0.0, 0.0]),
                Some((Comprimento, 13))
            );
            assert_eq!(
                caso(fonte, [-200.0, 13.0, 0.0, 0.0, 0.0]).map(|d| d.0),
                Some(Comprimento)
            );
        }
        // Parar antes é o normal da parede em camadas, e erro na de uma peça só.
        assert_eq!(caso(FONTE_CAMADAS, [-200.0, -90.0, 0.0, 0.0, 0.0]), None);
        assert_eq!(
            caso(UMA_PECA, [-200.0, -90.0, 0.0, 0.0, 0.0]),
            Some((Comprimento, 200))
        );
        // O furo da porta não é diferença: a malha já vem furada.
        assert_eq!(conferir_uma(UMA_PECA, &malha_furada()), None);
    }

    #[test]
    fn conferencia_mede_na_direcao_da_parede() {
        // Pedaço mais curto que grosso: a maior face é a da ponta, e a espessura continua sendo a
        // que o cálculo usou.
        let mut curta = parede("1");
        if let IfcEntity::BuildingElement { extrusion, .. } = &mut curta {
            *extrusion = Some(Extrusion::rectangle(0.1, 0.5, 10.0));
        }
        // Parede ao longo de Y num referencial que não gira com ela.
        let mut virada = parede("2");
        if let IfcEntity::BuildingElement { extrusion, .. } = &mut virada {
            *extrusion = Some(Extrusion::rectangle(0.5, 10.0, 10.0));
        }
        let m = modelo(vec![curta, virada]);
        let conferir_com = |curta: SolidShape, virada: SolidShape| {
            conferir(&mut m.clone(), &CancelToken::new(), |r| {
                trocar(r, &["1"], &curta);
                let IfcEntity::BuildingElement {
                    solid_shape,
                    property_set: Some(conjunto),
                    ..
                } = &mut r.entities[1]
                else {
                    panic!("parede");
                };
                *solid_shape = Some(virada);
                conjunto.properties[0].value = PropertyValue::Text(SAVED_MESH_BODY_SOURCE.into());
                Ok(())
            })
            .expect("a passada termina")
            .divergentes
        };
        let iguais = conferir_com(
            caixas(&[[[-0.05, -0.25, 0.0], [0.05, 0.25, 10.0]]]),
            caixas(&[[[-0.25, -5.0, 0.0], [0.25, 5.0, 10.0]]]),
        );
        assert!(iguais.is_empty(), "{iguais:?}");
        let mais_longas = conferir_com(
            caixas(&[[[-0.05, -0.25, 0.0], [1.05, 0.25, 10.0]]]),
            caixas(&[[[-0.25, -5.0, 0.0], [0.25, 6.0, 10.0]]]),
        );
        let um_pe = (MotivoDeConferir::Comprimento, 305);
        assert_eq!(mais_longas, BTreeMap::from([(0, um_pe), (1, um_pe)]));
    }

    /// Os recortes que o IFC manda fazer na parede calculada entram na medida: a malha já os traz.
    #[test]
    fn conferencia_mede_a_parede_depois_dos_recortes() {
        const VIRADA: f64 = 0.7;
        let perfil = |outline_feet: Vec<(f64, f64)>| IfcEntity::WallProfileOpening {
            host: 0,
            tag: "1".into(),
            name: "perfil".into(),
            outline_feet,
            axis_turn_radians: VIRADA,
            plane_offset_feet: 0.0,
            thickness_feet: 0.5,
        };
        let vao = |outline_feet: Vec<(f64, f64)>, recess: bool| IfcEntity::WallCutOpening {
            host: 0,
            number: 1,
            tag: "9".into(),
            name: "vão".into(),
            cutter_global_id: None,
            reference_from: 0,
            outline_feet,
            axis_turn_radians: VIRADA,
            plane_offset_feet: 0.0,
            thickness_feet: 0.5,
            recess,
            quantities: false,
        };
        let faixa = |de: f64, ate: f64, base: f64, topo: f64| {
            vec![(de, base), (ate, base), (ate, topo), (de, topo)]
        };
        // A parede de 10 x 0,5 x 10 pés, virada em planta no próprio referencial.
        let (sen, cos) = VIRADA.sin_cos();
        let virar = |x: f64, y: f64| (x * cos - y * sen, x * sen + y * cos);
        let mut virada = parede("1");
        if let IfcEntity::BuildingElement { extrusion, .. } = &mut virada {
            let mut corpo = Extrusion::rectangle(10.0, 0.5, 10.0);
            corpo.profile_override = Some(ProfileDef::ArbitraryClosed {
                points: [(-5.0, -0.25), (5.0, -0.25), (5.0, 0.25), (-5.0, 0.25)]
                    .map(|(x, y)| virar(x, y))
                    .to_vec(),
            });
            *extrusion = Some(corpo);
        }
        let conferir_com = |recortes: Vec<IfcEntity>, de: f64, ate: f64, base: f64, topo: f64| {
            let SolidShape::TriangulatedFaceSet {
                mut vertices_feet,
                triangles,
            } = caixas(&[[[de, -0.25, base], [ate, 0.25, topo]]])
            else {
                panic!("malha");
            };
            for p in &mut vertices_feet {
                (p[0], p[1]) = virar(p[0], p[1]);
            }
            let malha = SolidShape::TriangulatedFaceSet {
                vertices_feet,
                triangles,
            };
            let mut entidades = vec![virada.clone()];
            entidades.extend(recortes);
            let feito = conferir(&mut modelo(entidades), &CancelToken::new(), |r| {
                trocar(r, &["1"], &malha);
                Ok(())
            })
            .expect("a passada termina");
            (
                feito.conferidas.len(),
                feito.divergentes.get(&0).map(|d| d.0),
            )
        };
        let confere = (1, None);
        let altura = (1, Some(MotivoDeConferir::AlturaOuEspessura));
        let comprimento = (1, Some(MotivoDeConferir::Comprimento));
        assert_eq!(conferir_com(vec![], -5.0, 5.0, 0.0, 10.0), confere);
        // Topo rebaixado no comprimento todo.
        let rebaixo = || perfil(faixa(-6.0, 6.0, 8.0, 11.0));
        assert_eq!(conferir_com(vec![rebaixo()], -5.0, 5.0, 0.0, 8.0), confere);
        assert_eq!(conferir_com(vec![rebaixo()], -5.0, 5.0, 0.0, 10.0), altura);
        // Vão de outra peça que tira a parte de baixo inteira: sobra a faixa de cima.
        let baixo = |raso| vao(faixa(-5.0, 5.0, 0.0, 9.5), raso);
        assert_eq!(
            conferir_com(vec![baixo(false)], -5.0, 5.0, 9.5, 10.0),
            confere
        );
        assert_eq!(
            conferir_com(vec![baixo(true)], -5.0, 5.0, 9.5, 10.0),
            altura
        );
        // Recorte de uma ponta, em altura inteira.
        let ponta = || perfil(faixa(3.0, 6.0, -1.0, 11.0));
        assert_eq!(conferir_com(vec![ponta()], -5.0, 3.0, 0.0, 10.0), confere);
        assert_eq!(
            conferir_com(vec![ponta()], -5.0, 5.0, 0.0, 10.0),
            comprimento
        );
        // Oitão: os dois cantos saem, a cumeeira fica. E furo no meio não muda medida nenhuma.
        let oitao = vec![
            perfil(vec![(-5.0, 6.0), (0.0, 10.0), (-5.0, 10.0)]),
            perfil(vec![(0.0, 10.0), (5.0, 6.0), (5.0, 10.0)]),
            vao(faixa(-1.0, 1.0, 2.0, 4.0), false),
        ];
        assert_eq!(conferir_com(oitao, -5.0, 5.0, 0.0, 10.0), confere);
        // Não sobrou parede: não há o que conferir.
        let tudo = perfil(faixa(-6.0, 6.0, -1.0, 11.0));
        assert_eq!(conferir_com(vec![tudo], -5.0, 5.0, 0.0, 10.0), (0, None));
    }

    /// Das paredes conferidas, só a contradita na altura ou na espessura passa a ser desenhada pela malha,
    /// com as propriedades dela, como no modo que desenha todas.
    #[test]
    fn conferencia_troca_so_a_parede_contradita_na_altura_ou_na_espessura() {
        let baixa = caixas(&[[[-5.0, -0.25, 0.0], [5.0, 0.25, 7.0]]]);
        let comprida = caixas(&[[[-5.0, -0.25, 0.0], [5.0 + 40.0 / MM_POR_PE, 0.25, 10.0]]]);
        let mut m = modelo(vec![
            parede("1"),
            parede("2"),
            parede("3"),
            parede("4"),
            peca("IFCSLAB", "5", FONTE_LAJE_DE_PATAMAR),
            IfcEntity::ElementPropertySet {
                element: 1,
                set: PropertySet {
                    name: "Qto_WallBaseQuantities".into(),
                    properties: vec![Property {
                        name: "NetVolume".into(),
                        value: PropertyValue::VolumeCubicFeet(35.0),
                    }],
                },
            },
        ]);
        let antes = m.clone();
        // A 1 confere, a 2 é mais baixa, a 3 é mais comprida e a 4 não tem malha.
        let passada = |r: &mut IfcModel| {
            let copia = r.clone();
            trocar(r, &["1"], &malha_furada());
            for (indice, tag, malha) in [(1, "2", &baixa), (2, "3", &comprida)] {
                let mut com_esta = copia.clone();
                trocar(&mut com_esta, &[tag], malha);
                r.entities[indice] = com_esta.entities.swap_remove(indice);
            }
            Ok(())
        };
        let feito = conferir(&mut m, &CancelToken::new(), passada).expect("a passada termina");
        assert_eq!(feito.conferidas, BTreeSet::from([0, 1, 2]));
        assert_eq!(
            feito.divergentes,
            BTreeMap::from([
                (1, (MotivoDeConferir::AlturaOuEspessura, 914)),
                (2, (MotivoDeConferir::Comprimento, 40)),
            ])
        );
        assert_eq!(feito.trocadas.convertidas, BTreeSet::from([1]));
        assert_eq!(feito.trocadas.divergentes, BTreeSet::from([1]));
        assert!(feito.sem_troca.is_empty());
        for igual in [0, 2, 3, 4, 5] {
            assert_eq!(
                format!("{:?}", m.entities[igual]),
                format!("{:?}", antes.entities[igual])
            );
        }

        // A trocada sai igual à do modo que desenha todas pela malha.
        let mut todas = antes;
        aplicar(&mut todas, &CancelToken::new(), passada).expect("a passada termina");
        assert_eq!(
            format!("{:?}", m.entities[1]),
            format!("{:?}", todas.entities[1])
        );
        assert_eq!(fonte(&m, 1), SAVED_MESH_BODY_SOURCE);
    }

    /// A malha que a biblioteca não conseguiria escrever não entra: a parede fica com o cálculo.
    #[test]
    fn malha_que_nao_da_para_desenhar_nao_entra() {
        type Mexer<'a> = &'a dyn Fn(&mut Vec<[f64; 3]>, &mut Vec<BrepTriangle>);
        // Topo a 7 pés, e o cálculo a 10: contradita na altura.
        let com = |mexer: Mexer| {
            let mut malha = caixas(&[[[-5.0, -0.25, 0.0], [5.0, 0.25, 7.0]]]);
            if let SolidShape::TriangulatedFaceSet {
                vertices_feet,
                triangles,
            } = &mut malha
            {
                mexer(vertices_feet, triangles);
            }
            malha
        };
        assert!(da_para_desenhar(&com(&|_, _| {})));
        for ruim in [
            com(&|vertices, _| vertices.push([f64::NAN, 0.0, 1.0])),
            com(&|_, triangulos| triangulos.push(BrepTriangle(0, 1, 8))),
            com(&|_, triangulos| triangulos.clear()),
        ] {
            let mut m = modelo(vec![parede("1")]);
            let antes = retrato(&m);
            let passada = |r: &mut IfcModel| {
                trocar(r, &["1"], &ruim);
                Ok(())
            };
            let feito = conferir(&mut m, &CancelToken::new(), passada).expect("a passada termina");
            assert_eq!(
                feito.divergentes,
                BTreeMap::from([(0, (MotivoDeConferir::AlturaOuEspessura, 914))])
            );
            assert_eq!(feito.trocadas, Passada::default());
            assert_eq!(feito.sem_troca, BTreeSet::from([0]));
            assert_eq!(retrato(&m), antes);
            let todas = aplicar(&mut m, &CancelToken::new(), passada);
            assert_eq!(todas, Ok(Passada::default()));
            assert_eq!(retrato(&m), antes);
        }
    }

    #[test]
    fn conferencia_que_confere_nao_mexe_no_modelo_e_separa_quem_nao_tem_malha() {
        let mut com_a_caixa = parede("5");
        if let IfcEntity::BuildingElement { extrusion, .. } = &mut com_a_caixa {
            *extrusion = None;
        }
        let mut m = modelo(vec![
            parede("1"),
            parede("2"),
            peca("IFCSLAB", "3", FONTE_LAJE_DE_PATAMAR),
            peca("IFCWALL", "4", SAVED_MESH_BODY_SOURCE),
            com_a_caixa,
        ]);
        let antes = retrato(&m);
        let feito = conferir(&mut m, &CancelToken::new(), |r| {
            assert_eq!(
                r.entities.len(),
                3,
                "a laje e a parede que já é malha não entram"
            );
            trocar(r, &["1", "5"], &malha_furada());
            Ok(())
        });
        // A 2 não tem malha, e a 5 não tem corpo calculado que se possa medir: nenhuma foi conferida.
        assert_eq!(
            feito,
            Ok(Conferencia {
                conferidas: [0].into(),
                ..Conferencia::default()
            })
        );
        assert_eq!(retrato(&m), antes);

        // Falha no meio: nem a parede que a malha já contradizia muda.
        let baixa = caixas(&[[[-5.0, -0.25, 0.0], [5.0, 0.25, 7.0]]]);
        assert_eq!(
            conferir(&mut m, &CancelToken::new(), |r| {
                trocar(r, &["1", "5"], &baixa);
                Err("fluxo ilegível".into())
            }),
            Err(Parada::Falhou("fluxo ilegível".into()))
        );
        assert_eq!(retrato(&m), antes);
        assert_eq!(
            conferir(&mut m, &CancelToken::new(), |_| panic!("no meio")),
            Err(Parada::Falhou("panic: no meio".into()))
        );
        let cancelar = CancelToken::new();
        assert_eq!(
            conferir(&mut m, &cancelar, |r| {
                trocar(r, &["1", "5"], &baixa);
                cancelar.cancel();
                Ok(())
            }),
            Err(Parada::Cancelada)
        );
        assert_eq!(retrato(&m), antes);
        let mut so_laje = modelo(vec![peca("IFCSLAB", "3", FONTE_LAJE_DE_PATAMAR)]);
        assert_eq!(
            conferir(&mut so_laje, &CancelToken::new(), |_| panic!(
                "não era para chamar"
            )),
            Ok(Conferencia::default())
        );
    }

    /// O que mede é a biblioteca (`body_mesh`) e conta nossa: um panic ali não derruba o projeto.
    #[test]
    fn panic_ao_medir_uma_parede_so_tira_a_conferencia_dela() {
        let mut m = modelo(vec![parede("1"), parede("2"), parede("3")]);
        let antes = retrato(&m);
        let feito = conferir_com(
            &mut m,
            &CancelToken::new(),
            |r| {
                trocar(r, &["1", "2", "3"], &malha_furada());
                Ok(())
            },
            |calculada, recortes, malha| {
                if matches!(calculada, IfcEntity::BuildingElement { type_guid: Some(tag), .. } if tag == "2")
                {
                    panic!("índice fora da malha");
                }
                diferenca(calculada, recortes, malha)
            },
        );
        assert_eq!(
            feito,
            Ok(Conferencia {
                conferidas: [0, 2].into(),
                divergentes: BTreeMap::new(),
                falhas: [(1, "panic: índice fora da malha".to_string())].into(),
                ..Conferencia::default()
            })
        );
        assert_eq!(retrato(&m), antes);
    }

    #[test]
    fn largura_vale_para_parede_na_diagonal() {
        let SolidShape::TriangulatedFaceSet {
            mut vertices_feet,
            triangles,
        } = malha_furada()
        else {
            panic!("malha");
        };
        let (sen, cos) = 33.3f64.to_radians().sin_cos();
        for p in &mut vertices_feet {
            *p = [p[0] * cos - p[1] * sen, p[0] * sen + p[1] * cos, p[2]];
        }
        let [espessura, comprimento] = larguras_em_planta(&SolidShape::TriangulatedFaceSet {
            vertices_feet,
            triangles,
        })
        .expect("mede");
        assert!((espessura - 0.5).abs() < 1e-9, "{espessura}");
        assert!((comprimento - 10.0).abs() < 1e-9, "{comprimento}");
    }

    #[test]
    fn caixa_das_formas_que_a_parede_usa() {
        let extrusao = Extrusion::rectangle(10.0, 0.5, 10.0);
        let esperada = Caixa {
            min: [-5.0, -0.25, 0.0],
            max: [5.0, 0.25, 10.0],
        };
        // O mesmo corpo como vista lateral extrudada na espessura.
        let de_lado = SolidShape::PlacedExtrusion {
            profile: ProfileDef::ArbitraryClosed {
                points: vec![(-5.0, 0.0), (5.0, 0.0), (5.0, 10.0), (-5.0, 10.0)],
            },
            origin_feet: [0.0, 0.25, 0.0],
            axis: [0.0, -1.0, 0.0],
            ref_direction: [1.0, 0.0, 0.0],
            depth_feet: 0.5,
        };
        assert_eq!(caixa_do_solido(&de_lado), Some(esperada));
        assert_eq!(caixa_da_extrusao(&extrusao), Some(esperada));
        assert_eq!(caixa_do_solido(&malha_furada()), Some(esperada));
        assert_eq!(
            caixa_do_solido(&SolidShape::Compound(vec![de_lado.clone(), malha_furada()])),
            Some(esperada)
        );
        assert_eq!(
            caixa_do_solido(&SolidShape::BooleanResult {
                op: IfcBooleanOp::Difference,
                operand_a: Box::new(SolidShape::ExtrudedArea(extrusao)),
                operand_b: Box::new(caixas(&[[[-9.0; 3], [9.0; 3]]])),
            }),
            Some(esperada)
        );
        assert_eq!(caixa_do_solido(&SolidShape::Compound(vec![])), None);
    }

    fn escrever(modelo: &IfcModel) -> Vec<u8> {
        let opcoes = StepOptions { timestamp: Some(0) };
        write_step_with_options(modelo, &opcoes).into_bytes()
    }

    /// Volume de cada parede do IFC, em pés cúbicos, com os vãos que o IFC manda cortar.
    fn volumes(ifc: Vec<u8>) -> HashMap<String, f64> {
        let opcoes = leitor_ifc::Opcoes {
            gerar_geometria: true,
            // Os testes deste binário leem ao mesmo tempo.
            leituras_simultaneas_maximas: usize::MAX,
            ..leitor_ifc::Opcoes::default()
        };
        let lido = leitor_ifc::ler_bytes(ifc, &opcoes).expect("o leitor_ifc abre o IFC");
        let mut soma: HashMap<String, f64> = HashMap::new();
        for malha in lido.malhas.iter().filter(|m| m.tipo_ifc == "IFCWALL") {
            let volume: f64 = malha
                .indices
                .as_chunks::<3>()
                .0
                .iter()
                .map(|t| {
                    let [a, b, c] = [t[0], t[1], t[2]].map(|i| malha.ponto_mm(i as usize));
                    let origem = malha.caixa_mm.minimo;
                    let [a, b, c] =
                        [a, b, c].map(|p| [0, 1, 2].map(|k| (p[k] - origem[k]) / MM_POR_PE));
                    (a[0] * (b[1] * c[2] - b[2] * c[1])
                        + a[1] * (b[2] * c[0] - b[0] * c[2])
                        + a[2] * (b[0] * c[1] - b[1] * c[0]))
                        / 6.0
                })
                .sum();
            *soma.entry(malha.global_id.clone()).or_default() += volume;
        }
        soma
    }

    /// O IFC inteiro, do modelo à geometria: a parede em malha fica só com o furo dela, a calculada
    /// continua cortada pelo vão, e nenhum vínculo some.
    #[test]
    fn vao_nao_corta_duas_vezes_e_nenhum_vinculo_se_perde() {
        let mut m = modelo(vec![
            parede("1"),
            parede("2"),
            porta("10", 0),
            porta("20", 1),
        ]);
        let antes = escrever(&m);
        aplicar(&mut m, &CancelToken::new(), |r| {
            trocar(r, &["1"], &malha_furada());
            Ok(())
        })
        .expect("a passada termina");
        let ids: Vec<String> = element_global_ids(&m).into_iter().flatten().collect();

        let cortado_de_novo = escrever(&m);
        let mut ifc = cortado_de_novo.clone();
        let vinculos = soltar_vaos(&mut ifc, &HashSet::from([ids[0].as_str()]));

        assert_eq!(vinculos.len(), 1);
        assert_eq!(vinculos[0].hospedeiro, ids[0]);
        assert_eq!(vinculos[0].preenchimento.as_deref(), Some(ids[2].as_str()));
        assert_eq!(vinculos[0].vao.len(), 22);

        // Os vínculos de antes da passada são os do IFC final mais os do relatório. Pedir para soltar
        // as duas paredes é o jeito de ler os vínculos de um IFC.
        let todos = HashSet::from([ids[0].as_str(), ids[1].as_str()]);
        let ler = |ifc: &[u8]| BTreeSet::from_iter(soltar_vaos(&mut ifc.to_vec(), &todos));
        let mut depois = ler(&ifc);
        assert_eq!(depois.len(), 1, "a parede calculada mantém o corte");
        depois.extend(vinculos);
        assert_eq!(depois, ler(&antes));
        // Só a linha do corte saiu: o vão e a ligação dele com a porta ficam.
        let linhas = |ifc: &[u8]| ifc.iter().filter(|&&b| b == b'\n').count();
        assert_eq!(linhas(&ifc) + 1, linhas(&cortado_de_novo));
        let texto = String::from_utf8(ifc.clone()).expect("UTF-8");
        assert_eq!(texto.matches("IFCRELFILLSELEMENT(").count(), 2);
        assert_eq!(texto.matches("IFCOPENINGELEMENT(").count(), 2);

        // Malha: 10 x 0,5 x 10 menos 3 x 0,5 x 7. O vão da porta (4 x 8) tiraria mais.
        let perto = |a: f64, b: f64| (a - b).abs() < 0.01;
        let ruim = volumes(cortado_de_novo);
        assert!(perto(ruim[&ids[0]], 34.0), "cortada de novo: {ruim:?}");
        let bom = volumes(ifc);
        assert!(perto(bom[&ids[0]], 39.5), "só o furo da malha: {bom:?}");
        assert!(perto(bom[&ids[1]], 34.0), "calculada, com o vão: {bom:?}");
    }

    #[test]
    fn soltar_vaos_le_as_relacoes_do_texto() {
        let ifc = "ISO-10303-21;\n\
            #1=IFCWALL('P1',$,'a, #7,#8 IFCRELVOIDSELEMENT(',$);\n\
            #2=IFCWALL('P2',$,$,$);\n\
            #3=IFCOPENINGELEMENT('V3',$);\n\
            #4=IFCOPENINGELEMENT('V4',$);\n\
            #5=IFCDOOR('D5',$);\n\
            #6=IFCOPENINGELEMENT('V6',$);\n\
            #7=IFCRELVOIDSELEMENT('R7',#9,$,$,#1,#3);\n\
            #8=IFCRELFILLSELEMENT('R8',#9,$,$,#3,#5);\n\
            #10=IFCRELVOIDSELEMENT('R10',#9,$,$,#2,#4);\n\
            #11=IFCRELVOIDSELEMENT('R11',#9,$,$,#1,#6);\n\
            END-ISO-10303-21;";
        let mut bytes = ifc.as_bytes().to_vec();
        let vinculo = |vao: &str, preenchimento: Option<&str>| VinculoDeVao {
            hospedeiro: "P1".into(),
            vao: vao.into(),
            preenchimento: preenchimento.map(String::from),
        };
        assert_eq!(
            soltar_vaos(&mut bytes, &HashSet::from(["P1"])),
            vec![vinculo("V3", Some("D5")), vinculo("V6", None)]
        );
        let esperado: String = ifc
            .split_inclusive('\n')
            .filter(|l| !l.starts_with("#7=") && !l.starts_with("#11="))
            .collect();
        assert_eq!(String::from_utf8(bytes).expect("UTF-8"), esperado);

        let mut intacto = ifc.as_bytes().to_vec();
        assert!(soltar_vaos(&mut intacto, &HashSet::new()).is_empty());
        assert!(soltar_vaos(&mut intacto, &HashSet::from(["outra"])).is_empty());
        assert_eq!(intacto, ifc.as_bytes());
    }
}
