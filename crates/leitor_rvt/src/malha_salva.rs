//! Segunda passada: paredes (e lajes de patamar de escada) pela malha que o Revit salvou.
//!
//! A `rvt` calcula o contorno da parede pelo eixo e pelas regras de encontro, e às vezes erra o
//! canto. O arquivo também guarda a malha 3D que o Revit desenhou por último, e a exportação só a usa
//! em quem saiu como caixa. Aqui a mesma função pública da biblioteca é chamada de novo, só para as
//! paredes e as lajes de patamar.
//!
//! Como a passada não deixa o modelo pela metade:
//!
//! 1. As candidatas são **copiadas** para um modelo pequeno (o recorte), marcadas lá como caixa, que
//!    é o que a biblioteca aceita trocar. O modelo de verdade não é tocado e não é copiado inteiro.
//! 2. A biblioteca trabalha no recorte. Erro, panic ou limite de tamanho no meio: o recorte é jogado
//!    fora.
//! 3. Só depois que ela termina bem, o corpo e as propriedades de quem **recebeu** malha passam para o
//!    modelo. Quem não recebeu nunca foi mexido.
//!
//! A malha já vem com os furos de portas e janelas. Por isso [`soltar_vaos`] tira do IFC o corte
//! (`IfcRelVoidsElement`) dessas peças e devolve o vínculo, que vai para o relatório.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::panic::{AssertUnwindSafe, catch_unwind};

use rvt::control::CancelToken;
use rvt::ifc::IfcModel;
use rvt::ifc::entities::{
    Extrusion, IfcBooleanOp, IfcEntity, ProfileDef, PropertySet, PropertyValue, SolidShape,
};
use rvt::ifc::saved_meshes::SAVED_MESH_BODY_SOURCE;

use crate::relatorio::VinculoDeVao;
use crate::{fonte_de_forma, texto_do_panic};

/// Diferença de altura ou de espessura, em mm, acima da qual a malha e o cálculo discordam.
pub(crate) const TOLERANCIA_MM: f64 = 5.0;
/// `BodySource` da laje de patamar que a `rvt` calcula.
const FONTE_LAJE_DE_PATAMAR: &str = "partition_landing_slab";
/// `BodySource` de quem saiu como a caixa do registro: o que a biblioteca aceita trocar por malha.
const FONTE_CAIXA: &str = "partition_element_record_bbox";
const MM_POR_PE: f64 = 304.8;

/// O que a segunda passada fez.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct Passada {
    /// Índices, no modelo, das peças que passaram a ter a malha salva.
    pub convertidas: BTreeSet<usize>,
    /// Das convertidas, as **paredes** em que a malha difere do corpo calculado em mais de
    /// [`TOLERANCIA_MM`] na base, no topo ou na espessura.
    pub divergentes: BTreeSet<usize>,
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
    let mut recorte = recortar(modelo, &candidatas);
    // O recorte é descartado no erro, então um panic no meio não deixa nada quebrado para trás.
    let resultado = catch_unwind(AssertUnwindSafe(|| passada(&mut recorte)));
    if cancelar.is_cancelled() {
        return Err(Parada::Cancelada);
    }
    match resultado {
        Ok(Ok(())) => {}
        Ok(Err(texto)) => return Err(Parada::Falhou(texto)),
        Err(carga) => {
            return Err(Parada::Falhou(format!(
                "panic: {}",
                texto_do_panic(carga.as_ref())
            )));
        }
    }
    Ok(devolver(modelo, &candidatas, recorte))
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

/// Passa para o modelo o corpo e as propriedades de quem recebeu malha no recorte.
fn devolver(modelo: &mut IfcModel, candidatas: &[usize], recorte: IfcModel) -> Passada {
    let mut feito = Passada::default();
    // A biblioteca só acrescenta entidades no fim: as candidatas continuam nas primeiras posições.
    for (&indice, nova) in candidatas.iter().zip(recorte.entities) {
        let IfcEntity::BuildingElement {
            type_guid: tag_novo,
            property_set: conjunto_novo,
            solid_shape: Some(malha),
            ..
        } = nova
        else {
            continue;
        };
        if fonte_de_forma(conjunto_novo.as_ref()) != Some(SAVED_MESH_BODY_SOURCE) {
            continue;
        }
        let IfcEntity::BuildingElement {
            ifc_type,
            type_guid,
            property_set,
            extrusion,
            solid_shape,
            ..
        } = &mut modelo.entities[indice]
        else {
            continue;
        };
        if *type_guid != tag_novo {
            continue;
        }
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

/// Largura da malha em planta, em pés, nas duas direções da parede: a da normal da maior face em pé e
/// a perpendicular a ela. São as duas porque, num pedaço curto, a maior face é a da ponta. O
/// referencial da peça não serve: a `rvt` nem sempre o gira com a parede.
fn larguras_em_planta(malha: &SolidShape) -> Option<[f64; 2]> {
    let (SolidShape::TriangulatedFaceSet {
        vertices_feet,
        triangles,
    }
    | SolidShape::FacetedBrep {
        vertices_feet,
        triangles,
    }) = malha
    else {
        return None;
    };
    // Área em pé por direção (de 0,1 em 0,1 grau, sem sentido), com a normal do maior triângulo.
    let mut por_direcao: BTreeMap<i64, (f64, f64, [f64; 2])> = BTreeMap::new();
    for t in triangles {
        let [a, b, c] = [t.0, t.1, t.2].map(|i| vertices_feet.get(i as usize).copied());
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
    let (_, _, [nx, ny]) = por_direcao
        .into_values()
        .max_by(|a, b| a.0.total_cmp(&b.0))?;
    let largura = |[x, y]: [f64; 2]| {
        let (menor, maior) = vertices_feet
            .iter()
            .map(|p| p[0] * x + p[1] * y)
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(menor, maior), d| {
                (menor.min(d), maior.max(d))
            });
        maior - menor
    };
    Some([largura([nx, ny]), largura([-ny, nx])])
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
fn numero_da_linha(linha: &[u8]) -> Option<(u64, &[u8])> {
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
    use rvt::ifc::entities::{BrepTriangle, Property};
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
            ..leitor_ifc::Opcoes::default()
        };
        let lido = leitor_ifc::ler_bytes(ifc, &opcoes).expect("o leitor_ifc abre o IFC");
        let mut soma: HashMap<String, f64> = HashMap::new();
        for malha in lido.malhas.iter().filter(|m| m.tipo_ifc == "IFCWALL") {
            let volume: f64 = malha
                .indices
                .chunks_exact(3)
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
