//! Triangulação de um alvo, em mm, na frame da definição, e a transformação até o modelo.
//!
//! Ordem para um corpo: (1) a malha de render guardada no arquivo (a que o IR liga ao corpo, ou
//! a do Brep pela chave de origem); (2) o Brep, triangulado pelo `cadmpeg-tessellate`; (3) se
//! nada disso der, recusa com motivo. Coordenada absurda (fora de ±1e7 mm ou não finita) recusa
//! o alvo antes de triangular, porque o refinamento do tessellate cresce com ela.

use crate::estrutura::Alvo;
use crate::indice::Indice;
use cadmpeg_ir::CadIr;
use cadmpeg_ir::ids::{BodyId, FaceId};
use cadmpeg_ir::math::Point3;
use cadmpeg_ir::tessellation::Tessellation;
use cadmpeg_ir::topology::{EdgeCarrier, Face};
use cadmpeg_ir::transform::Transform;
use cadmpeg_tessellate::{Options, Tessellator};
use std::collections::HashMap;

/// Um triângulo: três pontos, em mm.
pub type Triangulo = [[f64; 3]; 3];

/// Maior coordenada aceita (mm). Acima disso o arquivo está estragado, não é peça.
pub const LIMITE_COORDENADA_MM: f64 = 1.0e7;

/// De onde veio a triangulação de um alvo.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Rota {
    MalhaDeRender,
    Brep,
    MalhaSolta,
    /// Malha de render sem corpo no IR (R1): objeto próprio, separado da malha solta na origem.
    RenderSemCorpo,
}

/// Resultado da triangulação de um alvo: a rota e os triângulos, na frame da definição.
pub type Resultado = Result<(Rota, Vec<Triangulo>), String>;

/// Recusa um conjunto de pontos com coordenada não finita ou acima de `LIMITE_COORDENADA_MM`.
pub fn verifica_pontos(pontos: impl IntoIterator<Item = [f64; 3]>) -> Result<(), String> {
    let mut maior = 0.0_f64;
    for ponto in pontos {
        if ponto.iter().any(|c| !c.is_finite()) {
            return Err("coordenada não finita (alvo recusado)".to_string());
        }
        maior = ponto.iter().fold(maior, |m, c| m.max(c.abs()));
    }
    if maior > LIMITE_COORDENADA_MM {
        return Err(format!(
            "coordenada fora da faixa de ±1e7 mm (maior |c| = {maior:.3e})"
        ));
    }
    Ok(())
}

/// Recusa uma malha de face cujo desvio de corda não é finito, ou cujos pontos estão fora da faixa.
pub fn verifica_malha_de_face(pontos: &[[f64; 3]], desvio: f64) -> Result<(), String> {
    if !desvio.is_finite() {
        return Err("desvio de corda não finito na malha de face".to_string());
    }
    verifica_pontos(pontos.iter().copied())
}

/// Aplica a transformação a cada ponto. Sem transformação, devolve os triângulos como estão.
pub fn transforma(
    transformacao: Option<Transform>,
    triangulos: &[Triangulo],
) -> Result<Vec<Triangulo>, String> {
    let Some(transformacao) = transformacao else {
        return Ok(triangulos.to_vec());
    };
    triangulos
        .iter()
        .map(|triangulo| {
            let mut saida = [[0.0; 3]; 3];
            for (i, ponto) in triangulo.iter().enumerate() {
                let q = transformacao
                    .apply_point(Point3::new(ponto[0], ponto[1], ponto[2]))
                    .ok_or_else(|| "transformação não finita (alvo recusado)".to_string())?;
                saida[i] = [q.x, q.y, q.z];
            }
            Ok(saida)
        })
        .collect()
}

/// Os triângulos de uma malha guardada, na frame da malha. Recusa coordenada absurda e índice
/// fora da lista de vértices (a malha inteira, nunca um pedaço). Malha vazia devolve vazio.
fn triangulos_da_malha(malha: &Tessellation) -> Result<Vec<Triangulo>, String> {
    let pontos: Vec<[f64; 3]> = malha.vertices().iter().map(|p| [p.x, p.y, p.z]).collect();
    verifica_pontos(pontos.iter().copied())?;
    let mut triangulos = Vec::with_capacity(malha.triangles().len());
    for [a, b, c] in malha.triangles() {
        match (
            pontos.get(a as usize),
            pontos.get(b as usize),
            pontos.get(c as usize),
        ) {
            (Some(pa), Some(pb), Some(pc)) => triangulos.push([*pa, *pb, *pc]),
            _ => return Err("triângulo com índice fora da lista de vértices da malha".to_string()),
        }
    }
    Ok(triangulos)
}

pub struct Triangulador<'a, 'i> {
    indice: &'i Indice<'a>,
    tessellator: Tessellator<'a>,
    cache: HashMap<String, Resultado>,
    /// Veredito de cada superfície, pcurve e curva já verificada (uma vez por id).
    geometria: HashMap<String, Result<(), String>>,
}

impl<'a, 'i> Triangulador<'a, 'i> {
    /// Triangulador do modelo `ir`, com o teto de vértices por face.
    pub fn new(ir: &'a CadIr, indice: &'i Indice<'a>, teto_vertices: usize) -> Self {
        let opcoes = Options {
            max_vertices: teto_vertices,
            ..Options::default()
        };
        Self {
            indice,
            tessellator: Tessellator::new(ir, opcoes),
            cache: HashMap::new(),
            geometria: HashMap::new(),
        }
    }

    /// Os triângulos do alvo (uma vez por alvo; as colocações repetidas reusam o resultado).
    pub fn triangulos(&mut self, alvo: Alvo<'a>) -> &Resultado {
        let chave = match alvo {
            Alvo::Corpo(corpo) => format!("corpo:{}", corpo.as_str()),
            Alvo::Malha(malha) | Alvo::RenderSemCorpo(malha) => {
                format!("malha:{}", malha.id.as_str())
            }
        };
        if !self.cache.contains_key(&chave) {
            let resultado = match alvo {
                Alvo::Corpo(corpo) => self.triangula_corpo(corpo),
                Alvo::Malha(malha) => triangula_malha_solta(malha),
                Alvo::RenderSemCorpo(malha) => triangula_render_sem_corpo(malha),
            };
            self.cache.insert(chave.clone(), resultado);
        }
        &self.cache[&chave]
    }

    /// Verifica a geometria de uma entrada (`chave`) uma vez: um polo ou ponto fora da faixa
    /// recusa o corpo antes do tessellate. `json` dá o objeto serializado.
    fn geometria_ok(
        &mut self,
        chave: String,
        json: impl FnOnce() -> serde_json::Value,
    ) -> Result<(), String> {
        if let Some(veredito) = self.geometria.get(&chave) {
            return veredito.clone();
        }
        let mut pontos = Vec::new();
        pontos_em_json(&json(), &mut pontos);
        let veredito =
            verifica_pontos(pontos).map_err(|motivo| format!("geometria do Brep: {motivo}"));
        self.geometria.insert(chave, veredito.clone());
        veredito
    }

    /// Verifica a geometria do Brep das faces: superfícies, pcurves dos laços e curvas das arestas.
    fn geometria_do_corpo(&mut self, faces: &[&'a Face]) -> Result<(), String> {
        let indice = self.indice;
        for face in faces {
            if let Some(superficie) = indice.superficies.get(&face.surface) {
                self.geometria_ok(format!("s:{}", face.surface.as_str()), || {
                    serde_json::to_value(superficie).unwrap_or_default()
                })?;
            }
        }
        for coedge in indice.coedges_das_faces(faces) {
            for uso in &coedge.pcurves {
                if let Some(pcurve) = indice.pcurvas.get(&uso.pcurve) {
                    self.geometria_ok(format!("p:{}", uso.pcurve.as_str()), || {
                        serde_json::to_value(pcurve).unwrap_or_default()
                    })?;
                }
            }
            let Some(aresta) = indice.arestas.get(&coedge.edge) else {
                continue;
            };
            let carregada = match &aresta.carrier {
                EdgeCarrier::Curve(id) | EdgeCarrier::Bounded(id, _) => {
                    indice.curvas.get(id).map(|curva| (id, curva))
                }
                _ => None,
            };
            if let Some((curva_id, curva)) = carregada {
                self.geometria_ok(format!("c:{}", curva_id.as_str()), || {
                    serde_json::to_value(curva).unwrap_or_default()
                })?;
            }
        }
        Ok(())
    }

    fn triangula_corpo(&mut self, corpo_id: &'a BodyId) -> Resultado {
        let indice = self.indice;
        let corpo = indice
            .corpos
            .get(corpo_id)
            .copied()
            .ok_or_else(|| "corpo ausente do IR".to_string())?;

        // 1. Malha de render guardada: a ligada ao corpo, ou a do Brep pela chave de origem.
        // Uma malha sem triângulos cai para o Brep; uma com coordenada absurda recusa o corpo.
        let mut malhas: Vec<&Tessellation> = indice
            .malhas_do_corpo
            .get(corpo_id)
            .cloned()
            .unwrap_or_default();
        for chave in indice.chaves_do_corpo.get(corpo_id).into_iter().flatten() {
            if let Some(de_render) = indice.malhas_de_render.get(chave) {
                malhas.extend(de_render.iter().copied());
            }
        }
        let mut de_render = Vec::new();
        for malha in &malhas {
            de_render.extend(triangulos_da_malha(malha)?);
        }
        if !de_render.is_empty() {
            return Ok((
                Rota::MalhaDeRender,
                transforma(corpo.transform, &de_render)?,
            ));
        }

        // D2: a extrusão do Rhino sem malha guardada tem no IR só as tampas (`….caps`): a lateral
        // é superfície procedural sem face, e o tessellate triangula faces do IR. Contar o corpo
        // seria volume errado, então recusa com o motivo.
        if corpo_id.as_str().ends_with(".caps") {
            return Err("extrusão sem malha guardada: só tampas".to_string());
        }

        // 2. O Brep, pelo tessellate.
        let faces: &[&'a Face] = match indice.faces_do_corpo.get(corpo_id) {
            Some(faces) => faces.as_slice(),
            None => &[],
        };
        if faces.is_empty() {
            return Err("corpo sem faces no IR (sem malha de render)".to_string());
        }
        self.geometria_do_corpo(faces)
            .map_err(|motivo| format!("corpo recusado antes de triangular: {motivo}"))?;
        verifica_pontos(indice.pontos_das_faces(faces))
            .map_err(|motivo| format!("corpo recusado antes de triangular: {motivo}"))?;
        let ids: Vec<&FaceId> = faces.iter().map(|face| &face.id).collect();
        let mut triangulos = Vec::new();
        let mut recusa: Option<String> = None;
        for resultado in self.tessellator.faces(&ids) {
            match resultado {
                Ok(malha) => {
                    let pontos: Vec<[f64; 3]> =
                        malha.positions.iter().map(|p| [p.x, p.y, p.z]).collect();
                    if let Err(motivo) = verifica_malha_de_face(&pontos, malha.deviation) {
                        recusa.get_or_insert(format!("face recusada: {motivo}"));
                        continue;
                    }
                    for [a, b, c] in malha.triangles {
                        match (pontos.get(a), pontos.get(b), pontos.get(c)) {
                            (Some(pa), Some(pb), Some(pc)) => triangulos.push([*pa, *pb, *pc]),
                            _ => {
                                recusa.get_or_insert(
                                    "triângulo com índice fora da malha da face".to_string(),
                                );
                            }
                        }
                    }
                }
                Err(motivo) => {
                    recusa.get_or_insert(format!("face recusada: {motivo}"));
                }
            }
        }
        if let Some(motivo) = recusa {
            return Err(motivo);
        }
        if triangulos.is_empty() {
            return Err("corpo sem triângulos".to_string());
        }
        Ok((Rota::Brep, transforma(corpo.transform, &triangulos)?))
    }
}

/// Recolhe todo objeto `{x, y}` (e `z`, se houver) de um JSON: são os pontos e polos da geometria.
fn pontos_em_json(valor: &serde_json::Value, saida: &mut Vec<[f64; 3]>) {
    match valor {
        serde_json::Value::Object(mapa) => {
            if let (Some(x), Some(y)) = (
                mapa.get("x").and_then(serde_json::Value::as_f64),
                mapa.get("y").and_then(serde_json::Value::as_f64),
            ) {
                let z = mapa
                    .get("z")
                    .and_then(serde_json::Value::as_f64)
                    .unwrap_or(0.0);
                saida.push([x, y, z]);
            }
            for filho in mapa.values() {
                pontos_em_json(filho, saida);
            }
        }
        serde_json::Value::Array(itens) => {
            for item in itens {
                pontos_em_json(item, saida);
            }
        }
        _ => {}
    }
}

fn triangula_malha_solta(malha: &Tessellation) -> Resultado {
    let triangulos = triangulos_da_malha(malha)?;
    if triangulos.is_empty() {
        return Err("malha solta sem triângulos".to_string());
    }
    Ok((Rota::MalhaSolta, triangulos))
}

fn triangula_render_sem_corpo(malha: &Tessellation) -> Resultado {
    let triangulos = triangulos_da_malha(malha)?;
    if triangulos.is_empty() {
        return Err("malha de render sem corpo sem triângulos".to_string());
    }
    Ok((Rota::RenderSemCorpo, triangulos))
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::indice::Indice;

    #[test]
    fn verifica_pontos_recusa_nao_finito_e_fora_da_faixa() {
        assert!(verifica_pontos([[1.0, 2.0, 3.0], [-9.9e6, 0.0, 9.9e6]]).is_ok());
        let nao_finito = verifica_pontos([[f64::NAN, 0.0, 0.0]]).unwrap_err();
        assert!(nao_finito.contains("não finita"), "{nao_finito}");
        let infinito = verifica_pontos([[0.0, f64::INFINITY, 0.0]]).unwrap_err();
        assert!(infinito.contains("não finita"), "{infinito}");
        let absurdo = verifica_pontos([[0.0, 0.0, 1.0e20]]).unwrap_err();
        assert!(absurdo.contains("fora da faixa de ±1e7 mm"), "{absurdo}");
        assert!(
            verifica_pontos([[1.0e7, 0.0, 0.0]]).is_ok(),
            "1e7 mm é o limite, aceito"
        );
        assert!(verifica_pontos([[1.0e7 + 1.0, 0.0, 0.0]]).is_err());
    }

    #[test]
    fn malha_de_face_com_desvio_nao_finito_e_recusada() {
        let pontos = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        assert!(verifica_malha_de_face(&pontos, 0.01).is_ok());
        for desvio in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let motivo = verifica_malha_de_face(&pontos, desvio).unwrap_err();
            assert!(motivo.contains("desvio de corda não finito"), "{motivo}");
        }
        let fora = verifica_malha_de_face(&[[1.0e21, 0.0, 0.0]], 0.01).unwrap_err();
        assert!(fora.contains("fora da faixa"), "{fora}");
    }

    #[test]
    fn transforma_sem_transformacao_devolve_os_triangulos_iguais() {
        let tri = [[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]];
        assert_eq!(transforma(None, &tri).unwrap(), tri.to_vec());
    }

    #[test]
    fn teto_de_vertices_chega_ao_tessellate() {
        let ir = cadmpeg_ir::examples::unit_cube().expect("cubo");
        let indice = Indice::new(&ir);
        let triangulador = Triangulador::new(&ir, &indice, 7);
        assert_eq!(triangulador.tessellator.options().max_vertices, 7);
        assert_eq!(
            Triangulador::new(&ir, &indice, crate::analise::TETO_VERTICES_PADRAO)
                .tessellator
                .options()
                .max_vertices,
            20_000
        );
    }
}
