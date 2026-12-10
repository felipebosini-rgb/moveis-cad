//! Parte comum dos dois codecs do cadmpeg (3DM e STEP): decodifica o arquivo para o IR e
//! converte cada corpo em triângulos. Malhas de render guardadas no arquivo têm prioridade;
//! sem elas, as faces são trianguladas pelo `cadmpeg-tessellate`.

use crate::analise::Analise;
use cadmpeg_core::ReadSeek;
use cadmpeg_core::decode::DecodeDepth;
use cadmpeg_ir::CadIr;
use cadmpeg_ir::codec::{Codec, CodecBackend, DecodeOptions};
use cadmpeg_ir::tessellation::{Meshed, Tessellation};
use cadmpeg_tessellate::{Options, Tessellator};
use std::collections::HashMap;

/// Marca de etapa no stderr, só quando a variável AVALIACAO_ETAPAS está definida (diagnóstico).
fn etapa(texto: &str) {
    if std::env::var_os("AVALIACAO_ETAPAS").is_some() {
        eprintln!("[etapa {:?}] {texto}", std::time::SystemTime::now());
    }
}

/// Decodifica `bytes` com um codec do cadmpeg e devolve o IR e as perdas relatadas (código e
/// mensagem, por perda).
pub fn decodificar<C: CodecBackend>(codec: &C, bytes: &[u8]) -> Result<(CadIr, Vec<String>), String>
where
    C: Codec,
{
    etapa("decodificar: início");
    let mut leitor = std::io::Cursor::new(bytes);
    let opcoes = DecodeOptions {
        depth: DecodeDepth::Geometry,
        ..DecodeOptions::default()
    };
    let resultado = codec
        .decode(&mut leitor as &mut dyn ReadSeek, &opcoes)
        .map_err(|e| format!("{e}"))?;
    let perdas: Vec<String> = resultado
        .report()
        .losses
        .iter()
        .map(|p| format!("{}: {}", p.code, p.message))
        .collect();
    let (ir, _relatorio, _fidelidade) = resultado.into_parts();
    etapa("decodificar: fim");
    Ok((ir, perdas))
}

/// Triângulos de uma malha guardada no arquivo, já aplicado o transform do corpo (se houver).
fn triangulos_da_malha(
    malha: &Tessellation,
    transformar: impl Fn([f64; 3]) -> [f64; 3],
) -> Vec<[[f64; 3]; 3]> {
    let pontos: Vec<[f64; 3]> = malha
        .vertices()
        .iter()
        .map(|p| transformar([p.x, p.y, p.z]))
        .collect();
    malha
        .triangles()
        .iter()
        .filter_map(|[a, b, c]| {
            let pa = pontos.get(*a as usize)?;
            let pb = pontos.get(*b as usize)?;
            let pc = pontos.get(*c as usize)?;
            Some([*pa, *pb, *pc])
        })
        .collect()
}

/// Analisa o IR de um codec do cadmpeg. `malhas_de_render` liga o uso das malhas guardadas
/// (o 3DM e o STEP têm; a triangulação própria entra quando não há malha).
pub fn analisar(ir: &CadIr, perdas: Vec<String>) -> Analise {
    let mut analise = Analise {
        unidade: "mm (IR do cadmpeg, normalizado em milímetros)".to_string(),
        up_axis: format!("{:?}", ir.up_axis),
        ..Analise::default()
    };
    if !perdas.is_empty() {
        // Perdas agrupadas pelo texto (sem números): cada grupo traz a contagem e um exemplo.
        let mut por_texto: std::collections::BTreeMap<String, (usize, String)> = Default::default();
        for p in &perdas {
            let chave: String = p.chars().filter(|c| !c.is_ascii_digit()).take(90).collect();
            let entrada = por_texto.entry(chave).or_insert((0, p.clone()));
            entrada.0 += 1;
        }
        for (n, exemplo) in por_texto.values().take(6) {
            analise.observacoes.push(format!("perda x{n}: {}", exemplo.chars().take(400).collect::<String>()));
        }
    }

    // Face -> casca -> região -> corpo, pelas arenas do IR.
    let regiao_da_casca: HashMap<_, _> = ir
        .geometry
        .shells
        .iter()
        .map(|s| (&s.id, &s.region))
        .collect();
    let corpo_da_regiao: HashMap<_, _> = ir
        .geometry
        .regions
        .iter()
        .map(|r| (&r.id, &r.body))
        .collect();
    let mut faces_do_corpo: HashMap<_, Vec<_>> = HashMap::new();
    for face in &ir.geometry.faces {
        let corpo = regiao_da_casca
            .get(&face.shell)
            .and_then(|r| corpo_da_regiao.get(r));
        if let Some(corpo) = corpo {
            faces_do_corpo.entry(*corpo).or_default().push(&face.id);
        }
    }

    // Malhas guardadas: as que dizem de qual corpo são; o resto são objetos soltos.
    let mut malhas_do_corpo: HashMap<_, Vec<&Tessellation>> = HashMap::new();
    let mut malhas_soltas: Vec<&Tessellation> = Vec::new();
    for malha in &ir.model.tessellations {
        match &malha.of {
            Meshed::Body { body, .. } => malhas_do_corpo.entry(body).or_default().push(malha),
            _ => malhas_soltas.push(malha),
        }
    }

    etapa("analisar: início (corpos e triangulação)");
    let mut tessellator = Tessellator::new(ir, Options::default());
    let (mut via_malha, mut via_triangulacao) = (0usize, 0usize);
    for corpo in &ir.geometry.bodies {
        analise.solidos += 1;
        if let Some(malhas) = malhas_do_corpo.get(&corpo.id) {
            via_malha += 1;
            // Transform do corpo: aplicado se o corpo traz um posicionamento.
            let triangulos: Vec<_> = malhas
                .iter()
                .flat_map(|m| {
                    triangulos_da_malha(m, |p| match &corpo.transform {
                        Some(t) => t
                            .apply_point(cadmpeg_ir::math::Point3::new(p[0], p[1], p[2]))
                            .map_or(p, |q| [q.x, q.y, q.z]),
                        None => p,
                    })
                })
                .collect();
            if triangulos.is_empty() {
                analise.motivo("malha de render sem triângulos");
            } else {
                analise.convertidos += 1;
                analise.objetos.push(crate::analise::Objeto { triangulos });
            }
            continue;
        }
        let faces = faces_do_corpo.get(&corpo.id).cloned().unwrap_or_default();
        if faces.is_empty() {
            analise.motivo("corpo sem faces no IR");
            continue;
        }
        via_triangulacao += 1;
        etapa(&format!("corpo triangulado pelo tessellate: {} faces", faces.len()));
        let mut triangulos = Vec::new();
        let mut recusou = false;
        for resultado in tessellator.faces(&faces) {
            match resultado {
                Ok(malha) => {
                    for [a, b, c] in malha.triangles {
                        let (Some(pa), Some(pb), Some(pc)) = (
                            malha.positions.get(a),
                            malha.positions.get(b),
                            malha.positions.get(c),
                        ) else {
                            recusou = true;
                            analise.motivo("triângulo com índice fora da malha da face");
                            continue;
                        };
                        triangulos.push([
                            [pa.x, pa.y, pa.z],
                            [pb.x, pb.y, pb.z],
                            [pc.x, pc.y, pc.z],
                        ]);
                    }
                }
                Err(motivo) => {
                    recusou = true;
                    analise.motivo(format!("face recusada: {motivo}"));
                }
            }
        }
        if recusou || triangulos.is_empty() {
            if !recusou {
                analise.motivo("corpo sem triângulos");
            }
        } else {
            analise.convertidos += 1;
            analise.objetos.push(crate::analise::Objeto { triangulos });
        }
    }

    etapa("analisar: fim");
    let n_soltas = malhas_soltas.len();
    for malha in malhas_soltas {
        analise.solidos += 1;
        let triangulos = triangulos_da_malha(malha, |p| p);
        if triangulos.is_empty() {
            analise.motivo("malha solta sem triângulos");
        } else {
            analise.convertidos += 1;
            analise.objetos.push(crate::analise::Objeto { triangulos });
        }
    }
    analise.observacoes.push(format!(
        "origem dos corpos: malha guardada no arquivo x{via_malha}, triangulada pelo cadmpeg-tessellate x{via_triangulacao}; malhas soltas no IR x{}",
        n_soltas
    ));
    analise
}
