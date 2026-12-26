//! Correções automáticas seguras de blocos 3D (Q2).
//!
//! Aplica apenas achados marcados com [`Correcao::Automatica`], de forma determinística e
//! idempotente, respeitando a decisão de só marcar `muda_o_visual = true` para os códigos
//! que alteram a aparência visual (`B01`, `B03`, `B04`, `B05`, `B08`, `B09`, `B11`).

use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Cursor;
use std::sync::Arc;

use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{ImageFormat, ImageReader};
use importador::CodigoDeOcorrencia;
use importador::cena::{Cena, Malha, Material, No, Textura};
use modelo::ParteDaMalha;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::exame::{
    area_triangulo, componentes_orientacao, determinante_3x3, no_esta_oculto, transformar_mm,
};
use crate::{Codigo, Correcao, Laudo, RegrasDeInspecao};

/// Registro de uma correção automática aplicada sobre a cena.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CorrecaoFeita {
    pub codigo: Codigo,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parte: Option<ParteDaMalha>,
    pub quantidade: u64,
    /// Verdadeiro apenas quando a correção pode mudar o aspecto visual do bloco
    /// (`B01`, `B03`, `B04`, `B05`, `B08`, `B09`, `B11`). O projeto guarda só a impressão digital do arquivo recebido.
    pub muda_o_visual: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dados_extras: Option<Value>,
}

/// Retorna se uma correção automática do `codigo` muda o aspecto visual do bloco (Decisão 1).
pub const fn codigo_muda_o_visual(codigo: Codigo) -> bool {
    matches!(
        codigo,
        Codigo::B01
            | Codigo::B03
            | Codigo::B04
            | Codigo::B05
            | Codigo::B08
            | Codigo::B09
            | Codigo::B11
    )
}

/// Aplica todas as correções seguras ([`Correcao::Automatica`]) listadas em `laudo` sobre uma
/// cópia de `cena`, devolvendo a cena corrigida e o registro de correções feitas. A cópia é a
/// única cena nova: `cena` fica como estava.
pub fn corrigir(
    cena: &Cena,
    laudo: &Laudo,
    regras: &RegrasDeInspecao,
) -> (Cena, Vec<CorrecaoFeita>) {
    let (saida, feitas, _) = corrigir_com_mapa_de_nos(cena.clone(), laudo, regras);
    (saida, feitas)
}

/// Como [`corrigir`], e também devolve o mapa dos nós: para cada índice de nó de `cena`, o índice
/// do mesmo nó na cena corrigida, ou `None` quando o nó saiu (nós ocultos do B15 e nós vazios do
/// B13). Os índices que o laudo de `cena` usa (por exemplo, `ParteDaMalha::no`) são remapeados por
/// este mapa antes de ir à cena corrigida.
///
/// Consome `cena` e a corrige no lugar, para não ter duas cenas grandes na memória ao mesmo
/// tempo. Quem ainda precisa da cena original deve chamar [`corrigir`], que trabalha sobre uma
/// cópia.
pub fn corrigir_com_mapa_de_nos(
    cena: Cena,
    laudo: &Laudo,
    regras: &RegrasDeInspecao,
) -> (Cena, Vec<CorrecaoFeita>, Vec<Option<usize>>) {
    let mut mapa_nos: Vec<Option<usize>> = (0..cena.nos.len()).map(Some).collect();
    let mut saida = cena;
    let mut feitas: Vec<CorrecaoFeita> = Vec::new();

    let tem_auto = |cod: Codigo| {
        laudo
            .achados
            .iter()
            .any(|a| a.codigo == cod && a.correcao == Correcao::Automatica)
    };

    // 1. B01: remove triângulos com vértices não finitos e limpa UVs não finitas.
    if tem_auto(Codigo::B01) {
        let mut removidos = 0u64;
        for malha in &mut saida.malhas {
            let antes = malha.triangulos.len();
            malha.triangulos.retain_mut(|tri| {
                if tri
                    .posicoes
                    .iter()
                    .any(|p| p.iter().any(|c| !c.is_finite()))
                {
                    return false;
                }
                if let Some(uvs) = &tri.uvs
                    && uvs.iter().any(|uv| uv.iter().any(|c| !c.is_finite()))
                {
                    tri.uvs = None;
                    removidos += 1;
                }
                true
            });
            removidos += (antes - malha.triangulos.len()) as u64;
        }
        let ocs_antes = saida.ocorrencias.len();
        saida.ocorrencias.retain(|o| {
            !matches!(
                o.codigo,
                CodigoDeOcorrencia::VerticeNaoFinito
                    | CodigoDeOcorrencia::UvNaoFinita
                    | CodigoDeOcorrencia::MatrizNaoFinita
            )
        });
        let ocs_removidas = (ocs_antes - saida.ocorrencias.len()) as u64;
        let qtd = removidos.max(ocs_removidas);
        if qtd > 0 {
            feitas.push(CorrecaoFeita {
                codigo: Codigo::B01,
                parte: None,
                quantidade: qtd,
                muda_o_visual: codigo_muda_o_visual(Codigo::B01),
                dados_extras: None,
            });
        }
    }

    // 2. B02: remove triângulos degenerados exatos (área == 0 ou vértices repetidos bit a bit).
    if tem_auto(Codigo::B02) {
        let mm = saida.mm_por_unidade;
        // Mapeia cada malha a um nó representativo não achatado para medir área em mm.
        let mut matriz_da_malha: HashMap<usize, [f64; 16]> = HashMap::new();
        for no in &saida.nos {
            if let Some(m) = no.malha {
                let det = determinante_3x3(&no.matriz_global);
                if det.is_finite() && det.abs() >= 1e-12 {
                    matriz_da_malha.entry(m).or_insert(no.matriz_global);
                }
            }
        }
        let mut removidos = 0u64;
        for (idx_m, malha) in saida.malhas.iter_mut().enumerate() {
            let Some(&mat) = matriz_da_malha.get(&idx_m) else {
                continue;
            };
            let antes = malha.triangulos.len();
            malha.triangulos.retain(|tri| {
                let b0 = [
                    tri.posicoes[0][0].to_bits(),
                    tri.posicoes[0][1].to_bits(),
                    tri.posicoes[0][2].to_bits(),
                ];
                let b1 = [
                    tri.posicoes[1][0].to_bits(),
                    tri.posicoes[1][1].to_bits(),
                    tri.posicoes[1][2].to_bits(),
                ];
                let b2 = [
                    tri.posicoes[2][0].to_bits(),
                    tri.posicoes[2][1].to_bits(),
                    tri.posicoes[2][2].to_bits(),
                ];
                if b0 == b1 || b1 == b2 || b2 == b0 {
                    return false;
                }
                let w0 = transformar_mm(&mat, tri.posicoes[0], mm);
                let w1 = transformar_mm(&mat, tri.posicoes[1], mm);
                let w2 = transformar_mm(&mat, tri.posicoes[2], mm);
                area_triangulo(w0, w1, w2) > 0.0
            });
            removidos += (antes - malha.triangulos.len()) as u64;
        }
        if removidos > 0 {
            feitas.push(CorrecaoFeita {
                codigo: Codigo::B02,
                parte: None,
                quantidade: removidos,
                muda_o_visual: codigo_muda_o_visual(Codigo::B02),
                dados_extras: None,
            });
        }
    }

    // 3. B03: remove triângulos duplicados exatos dentro da mesma malha.
    if tem_auto(Codigo::B03) {
        let mut removidos = 0u64;
        for malha in &mut saida.malhas {
            let mut vistos: HashSet<[[u64; 3]; 3]> = HashSet::new();
            let antes = malha.triangulos.len();
            malha.triangulos.retain(|tri| {
                let mut chave = [
                    [
                        tri.posicoes[0][0].to_bits(),
                        tri.posicoes[0][1].to_bits(),
                        tri.posicoes[0][2].to_bits(),
                    ],
                    [
                        tri.posicoes[1][0].to_bits(),
                        tri.posicoes[1][1].to_bits(),
                        tri.posicoes[1][2].to_bits(),
                    ],
                    [
                        tri.posicoes[2][0].to_bits(),
                        tri.posicoes[2][1].to_bits(),
                        tri.posicoes[2][2].to_bits(),
                    ],
                ];
                chave.sort_unstable();
                vistos.insert(chave)
            });
            removidos += (antes - malha.triangulos.len()) as u64;
        }
        if removidos > 0 {
            feitas.push(CorrecaoFeita {
                codigo: Codigo::B03,
                parte: None,
                quantidade: removidos,
                muda_o_visual: codigo_muda_o_visual(Codigo::B03),
                dados_extras: None,
            });
        }
    }

    // 4. B05: desespelha nós com determinante negativo mantendo vértices do mundo idênticos.
    if tem_auto(Codigo::B05) {
        let mut nos_corrigidos = 0u64;
        let total_nos = saida.nos.len();
        for idx_no in 0..total_nos {
            let det = determinante_3x3(&saida.nos[idx_no].matriz_global);
            if !(det.is_finite() && det.abs() >= 1e-12 && det < 0.0) {
                continue;
            }
            let Some(idx_malha) = saida.nos[idx_no].malha else {
                continue;
            };
            // Garante malha exclusiva se compartilhada por outro nó.
            let compartilhada = saida
                .nos
                .iter()
                .enumerate()
                .any(|(j, n)| j != idx_no && n.malha == Some(idx_malha));
            let alvo_malha = if compartilhada {
                let copia = saida.malhas[idx_malha].clone();
                saida.malhas.push(copia);
                let novo = saida.malhas.len() - 1;
                saida.nos[idx_no].malha = Some(novo);
                novo
            } else {
                idx_malha
            };

            // Espelha X local e inverte a ordem dos vértices dos triângulos.
            for tri in &mut saida.malhas[alvo_malha].triangulos {
                for p in &mut tri.posicoes {
                    p[0] = -p[0];
                }
                tri.posicoes.swap(1, 2);
                if let Some(uvs) = tri.uvs.as_mut() {
                    uvs.swap(1, 2);
                }
            }

            // Nega coluna 0 de matriz_local e matriz_global (det fica positivo, mundo igual).
            for k in 0..3 {
                saida.nos[idx_no].matriz_local[k] = -saida.nos[idx_no].matriz_local[k];
                saida.nos[idx_no].matriz_global[k] = -saida.nos[idx_no].matriz_global[k];
            }
            // Se houver filhos diretos, compensa na linha 0 da matriz local deles para manter seu global.
            let filhos = saida.nos[idx_no].filhos.clone();
            for filho in filhos {
                for col in 0..4 {
                    saida.nos[filho].matriz_local[col * 4] =
                        -saida.nos[filho].matriz_local[col * 4];
                }
            }
            nos_corrigidos += 1;
        }
        if nos_corrigidos > 0 {
            feitas.push(CorrecaoFeita {
                codigo: Codigo::B05,
                parte: None,
                quantidade: nos_corrigidos,
                muda_o_visual: codigo_muda_o_visual(Codigo::B05),
                dados_extras: None,
            });
        }
    }

    // 5. B04: corrige orientação de componentes fechadas (nunca em malha aberta).
    if tem_auto(Codigo::B04) {
        let mm = saida.mm_por_unidade;
        let mut triangulos_corrigidos = 0u64;
        for idx_no in 0..saida.nos.len() {
            if no_esta_oculto(&saida.nos[idx_no]) {
                continue;
            }
            let Some(idx_malha) = saida.nos[idx_no].malha else {
                continue;
            };
            let det = determinante_3x3(&saida.nos[idx_no].matriz_global);
            if !det.is_finite() || det.abs() < 1e-12 || det < 0.0 {
                continue;
            }
            let mat = saida.nos[idx_no].matriz_global;
            let tris_mm: Vec<[[f64; 3]; 3]> = saida.malhas[idx_malha]
                .triangulos
                .iter()
                .map(|t| {
                    [
                        transformar_mm(&mat, t.posicoes[0], mm),
                        transformar_mm(&mat, t.posicoes[1], mm),
                        transformar_mm(&mat, t.posicoes[2], mm),
                    ]
                })
                .collect();
            let comps = componentes_orientacao(&tris_mm, regras.solda_mm);
            let precisa = comps
                .iter()
                .any(|c| c.fechada && (c.volume_negativo || c.inconsistente));
            if !precisa {
                continue;
            }
            // Garante malha exclusiva se compartilhada.
            let compartilhada = saida
                .nos
                .iter()
                .enumerate()
                .any(|(j, n)| j != idx_no && n.malha == Some(idx_malha));
            let alvo_malha = if compartilhada {
                let copia = saida.malhas[idx_malha].clone();
                saida.malhas.push(copia);
                let novo = saida.malhas.len() - 1;
                saida.nos[idx_no].malha = Some(novo);
                novo
            } else {
                idx_malha
            };

            let invertidos = corrigir_componentes_fechadas(
                &mut saida.malhas[alvo_malha],
                &tris_mm,
                regras.solda_mm,
            );
            triangulos_corrigidos += invertidos;
        }
        if triangulos_corrigidos > 0 {
            feitas.push(CorrecaoFeita {
                codigo: Codigo::B04,
                parte: None,
                quantidade: triangulos_corrigidos,
                muda_o_visual: codigo_muda_o_visual(Codigo::B04),
                dados_extras: None,
            });
        }
    }

    // 6. B07: recentra a cena na origem e grava o deslocamento em mm em extras.axiordos.
    if let Some(achado_b07) = laudo
        .achados
        .iter()
        .find(|a| a.codigo == Codigo::B07 && a.correcao == Correcao::Automatica)
        && let Some(centro) = achado_b07
            .dados_extras
            .as_ref()
            .and_then(|d| d.get("centro_mm"))
            .and_then(Value::as_array)
            .filter(|a| a.len() == 3)
            .and_then(|a| Some([a[0].as_f64()?, a[1].as_f64()?, a[2].as_f64()?]))
        && saida.mm_por_unidade.is_finite()
        && saida.mm_por_unidade > 0.0
    {
        let du = [
            centro[0] / saida.mm_por_unidade,
            centro[1] / saida.mm_por_unidade,
            centro[2] / saida.mm_por_unidade,
        ];
        for &r in &saida.raizes {
            if let Some(no) = saida.nos.get_mut(r) {
                no.matriz_local[12] -= du[0];
                no.matriz_local[13] -= du[1];
                no.matriz_local[14] -= du[2];
            }
        }
        for no in &mut saida.nos {
            no.matriz_global[12] -= du[0];
            no.matriz_global[13] -= du[1];
            no.matriz_global[14] -= du[2];
        }
        inserir_extra_axiordos(&mut saida.extras, "deslocamento_mm", json!(centro));
        feitas.push(CorrecaoFeita {
            codigo: Codigo::B07,
            parte: None,
            quantidade: 1,
            muda_o_visual: codigo_muda_o_visual(Codigo::B07),
            dados_extras: Some(json!({ "deslocamento_mm": centro })),
        });
    }

    // 7. B08: converte materiais transparentes usados para o nosso vidro (`vidro = true`).
    if tem_auto(Codigo::B08) {
        let mut convertidos = 0u64;
        for mat in &mut saida.materiais {
            if mat.opacidade < 0.99 && !mat.vidro {
                mat.vidro = true;
                convertidos += 1;
            }
        }
        if convertidos > 0 {
            feitas.push(CorrecaoFeita {
                codigo: Codigo::B08,
                parte: None,
                quantidade: convertidos,
                muda_o_visual: codigo_muda_o_visual(Codigo::B08),
                dados_extras: None,
            });
        }
    }

    // 8. B09: limita canais de cor_base a 0..1 (não finito vira 0.8 cinza).
    if tem_auto(Codigo::B09) {
        let mut ajustados = 0u64;
        for mat in &mut saida.materiais {
            let mut mudou = false;
            for c in &mut mat.cor_base {
                if !c.is_finite() {
                    *c = 0.8;
                    mudou = true;
                } else if *c < 0.0 || *c > 1.0 {
                    *c = c.clamp(0.0, 1.0);
                    mudou = true;
                }
            }
            if mudou {
                ajustados += 1;
            }
        }
        if ajustados > 0 {
            feitas.push(CorrecaoFeita {
                codigo: Codigo::B09,
                parte: None,
                quantidade: ajustados,
                muda_o_visual: codigo_muda_o_visual(Codigo::B09),
                dados_extras: None,
            });
        }
    }

    // 9. B11: reduz texturas gigantes para `lado_reduzido_px` no maior lado.
    if tem_auto(Codigo::B11) {
        let mut cache: HashMap<usize, Arc<[u8]>> = HashMap::new();
        let mut reduzidas = 0u64;
        for tex in &mut saida.texturas {
            let Some(bytes) = tex.bytes.as_ref() else {
                continue;
            };
            let ptr = Arc::as_ptr(bytes) as *const u8 as usize;
            if let Some(ja) = cache.get(&ptr) {
                tex.bytes = Some(Arc::clone(ja));
                continue;
            }
            let dim = ImageReader::new(Cursor::new(bytes.as_ref()))
                .with_guessed_format()
                .ok()
                .and_then(|r| r.into_dimensions().ok());
            let precisa = dim.is_some_and(|(w, h)| {
                w.max(h) > regras.lado_max_px || bytes.len() as u64 > regras.bytes_max_textura
            });
            if !precisa {
                continue;
            }
            if let Ok(img) = image::load_from_memory(bytes) {
                let redimensionada = img.resize(
                    regras.lado_reduzido_px,
                    regras.lado_reduzido_px,
                    FilterType::Triangle,
                );
                let mut saida_bytes = Vec::new();
                let e_jpeg = bytes.starts_with(&[0xFF, 0xD8, 0xFF]);
                let ok = if e_jpeg {
                    let rgb = redimensionada.to_rgb8();
                    let mut enc = JpegEncoder::new_with_quality(&mut saida_bytes, 90);
                    enc.encode_image(&rgb).is_ok()
                } else {
                    let mut cur = Cursor::new(&mut saida_bytes);
                    redimensionada.write_to(&mut cur, ImageFormat::Png).is_ok()
                };
                if ok {
                    let novo_arc: Arc<[u8]> = Arc::from(saida_bytes);
                    cache.insert(ptr, Arc::clone(&novo_arc));
                    tex.bytes = Some(novo_arc);
                    reduzidas += 1;
                }
            }
        }
        saida
            .ocorrencias
            .retain(|o| o.codigo != CodigoDeOcorrencia::TexturaAcimaDoLimite);
        if reduzidas > 0 {
            feitas.push(CorrecaoFeita {
                codigo: Codigo::B11,
                parte: None,
                quantidade: reduzidas,
                muda_o_visual: codigo_muda_o_visual(Codigo::B11),
                dados_extras: None,
            });
        }
    }

    // 10. B14: luz/emissão já não entra na cena; limpa ocorrências preservando dados no laudo/registro.
    if tem_auto(Codigo::B14) {
        let mut removidas = 0u64;
        let mut dados_luzes: Vec<Value> = Vec::new();
        saida.ocorrencias.retain(|o| {
            if matches!(
                o.codigo,
                CodigoDeOcorrencia::LuzEmbutida | CodigoDeOcorrencia::EmissaoNoMaterial
            ) {
                removidas += o.quantidade.max(1);
                if let Some(d) = &o.dados {
                    dados_luzes.push(d.clone());
                }
                false
            } else {
                true
            }
        });
        if removidas > 0 {
            feitas.push(CorrecaoFeita {
                codigo: Codigo::B14,
                parte: None,
                quantidade: removidas,
                muda_o_visual: codigo_muda_o_visual(Codigo::B14),
                dados_extras: (!dados_luzes.is_empty()).then_some(Value::Array(dados_luzes)),
            });
        }
    }

    // 11. B15: remove nós ocultos do SketchUp.
    let mut ocultos_removidos = 0u64;
    if tem_auto(Codigo::B15) {
        ocultos_removidos = remover_nos_ocultos(&mut saida, &mut mapa_nos);
        saida
            .ocorrencias
            .retain(|o| o.codigo != CodigoDeOcorrencia::NoOculto);
        if ocultos_removidos > 0 {
            feitas.push(CorrecaoFeita {
                codigo: Codigo::B15,
                parte: None,
                quantidade: ocultos_removidos,
                muda_o_visual: codigo_muda_o_visual(Codigo::B15),
                dados_extras: None,
            });
        }
    }

    // 12. B13 (ou compactação após B15): remove malhas, materiais, texturas sem uso e folhas vazias.
    if tem_auto(Codigo::B13) || ocultos_removidos > 0 {
        let lixo_removido = compactar_recursos_sem_uso(&mut saida, &mut mapa_nos);
        if tem_auto(Codigo::B13) && lixo_removido > 0 {
            feitas.push(CorrecaoFeita {
                codigo: Codigo::B13,
                parte: None,
                quantidade: lixo_removido,
                muda_o_visual: codigo_muda_o_visual(Codigo::B13),
                dados_extras: None,
            });
        }
    }

    (saida, feitas, mapa_nos)
}

fn inserir_extra_axiordos(extras: &mut Option<Value>, chave: &str, valor: Value) {
    let raiz = extras.get_or_insert_with(|| Value::Object(Map::new()));
    if !raiz.is_object() {
        *raiz = Value::Object(Map::new());
    }
    let obj = raiz.as_object_mut().expect("objeto");
    let axi = obj
        .entry("axiordos")
        .or_insert_with(|| Value::Object(Map::new()));
    if !axi.is_object() {
        *axi = Value::Object(Map::new());
    }
    axi.as_object_mut()
        .expect("axiordos")
        .insert(chave.to_string(), valor);
}

/// Torna a orientação consistente e com volume positivo em todas as componentes fechadas de `malha`.
fn corrigir_componentes_fechadas(
    malha: &mut Malha,
    tris_mm: &[[[f64; 3]; 3]],
    solda_mm: f64,
) -> u64 {
    let inv = if solda_mm > 0.0 && solda_mm.is_finite() {
        1.0 / solda_mm
    } else {
        100.0
    };
    let mut mapa_vert: HashMap<(i64, i64, i64), u32> = HashMap::new();
    let mut proximo_id = 0u32;
    let mut ids_por_tri: Vec<Option<[u32; 3]>> = Vec::with_capacity(tris_mm.len());

    for t in tris_mm {
        let mut ids = [0u32; 3];
        for (k, p) in t.iter().enumerate() {
            let chave = (
                (p[0] * inv).round() as i64,
                (p[1] * inv).round() as i64,
                (p[2] * inv).round() as i64,
            );
            ids[k] = *mapa_vert.entry(chave).or_insert_with(|| {
                let id = proximo_id;
                proximo_id += 1;
                id
            });
        }
        if ids[0] != ids[1] && ids[1] != ids[2] && ids[2] != ids[0] {
            ids_por_tri.push(Some(ids));
        } else {
            ids_por_tri.push(None);
        }
    }

    // Constrói mapa de arestas para BFS de orientação consistente.
    let mut arestas: HashMap<(u32, u32), Vec<(usize, bool)>> = HashMap::new();
    for (idx, maybe_ids) in ids_por_tri.iter().enumerate() {
        let Some(ids) = maybe_ids else {
            continue;
        };
        for (a, b) in [(ids[0], ids[1]), (ids[1], ids[2]), (ids[2], ids[0])] {
            let (chave, direto) = if a < b {
                ((a, b), true)
            } else {
                ((b, a), false)
            };
            arestas.entry(chave).or_default().push((idx, direto));
        }
    }

    let comps = componentes_orientacao(tris_mm, solda_mm);
    let mut total_invertidos = 0u64;

    for comp in comps {
        if !comp.fechada || (!comp.volume_negativo && !comp.inconsistente) {
            continue;
        }
        // 1. Propaga orientação consistente por BFS dentro da componente fechada.
        let mut invertido: HashMap<usize, bool> = HashMap::new();
        let mut fila: VecDeque<usize> = VecDeque::new();
        if let Some(&primeiro) = comp.triangulos.first() {
            invertido.insert(primeiro, false);
            fila.push_back(primeiro);
        }
        while let Some(u) = fila.pop_front() {
            let u_inv = invertido[&u];
            let Some(ids_u) = ids_por_tri[u] else {
                continue;
            };
            for (a, b) in [
                (ids_u[0], ids_u[1]),
                (ids_u[1], ids_u[2]),
                (ids_u[2], ids_u[0]),
            ] {
                let (chave, dir_u_orig) = if a < b {
                    ((a, b), true)
                } else {
                    ((b, a), false)
                };
                let dir_u = if u_inv { !dir_u_orig } else { dir_u_orig };
                if let Some(lista) = arestas.get(&chave)
                    && lista.len() == 2
                {
                    let (v, dir_v_orig) = if lista[0].0 == u { lista[1] } else { lista[0] };
                    if let std::collections::hash_map::Entry::Vacant(e) = invertido.entry(v) {
                        // Vizinhos consistentes percorrem a aresta compartilhada em sentidos opostos.
                        let v_inv = dir_v_orig == dir_u;
                        e.insert(v_inv);
                        fila.push_back(v);
                    }
                }
            }
        }

        // 2. Calcula volume com sinal após a orientação consistente.
        let mut volume6 = 0.0f64;
        for &idx in &comp.triangulos {
            let inv_tri = invertido.get(&idx).copied().unwrap_or(false);
            let [p0, mut p1, mut p2] = tris_mm[idx];
            if inv_tri {
                std::mem::swap(&mut p1, &mut p2);
            }
            let cx = p1[1] * p2[2] - p1[2] * p2[1];
            let cy = p1[2] * p2[0] - p1[0] * p2[2];
            let cz = p1[0] * p2[1] - p1[1] * p2[0];
            volume6 += p0[0] * cx + p0[1] * cy + p0[2] * cz;
        }
        let inverter_tudo = volume6 < 0.0;

        for &idx in &comp.triangulos {
            let inv_tri = invertido.get(&idx).copied().unwrap_or(false) ^ inverter_tudo;
            if inv_tri {
                let tri = &mut malha.triangulos[idx];
                tri.posicoes.swap(1, 2);
                if let Some(uvs) = tri.uvs.as_mut() {
                    uvs.swap(1, 2);
                }
                total_invertidos += 1;
            }
        }
    }

    total_invertidos
}

/// Remove nós ocultos (`extras.skp.visivel == false`) e remapeia índices de pai/filhos/raízes.
fn remover_nos_ocultos(cena: &mut Cena, mapa_nos: &mut [Option<usize>]) -> u64 {
    let manter: Vec<bool> = cena.nos.iter().map(|n| !no_esta_oculto(n)).collect();
    let removidos = manter.iter().filter(|&&m| !m).count() as u64;
    if removidos == 0 {
        return 0;
    }
    let filtro = aplicar_filtro_nos(cena, &manter);
    compor_mapa_de_nos(mapa_nos, &filtro);
    removidos
}

/// Leva o mapa "nó original -> nó atual" para depois de um filtro de nós (`filtro`: "nó atual ->
/// nó novo", ou `None` quando o nó sai).
fn compor_mapa_de_nos(mapa_nos: &mut [Option<usize>], filtro: &[Option<usize>]) {
    for m in mapa_nos.iter_mut() {
        *m = m.and_then(|j| filtro.get(j).copied().flatten());
    }
}

/// Remove nós folha vazios e compacta malhas, materiais e texturas sem uso.
fn compactar_recursos_sem_uso(cena: &mut Cena, mapa_nos: &mut [Option<usize>]) -> u64 {
    let mut total_removido = 0u64;

    // 1. Remove nós folha vazios iterativamente (mantendo ao menos a cena consistente).
    let mut manter_no = vec![true; cena.nos.len()];
    loop {
        let mut mudou = false;
        for i in 0..cena.nos.len() {
            if !manter_no[i] {
                continue;
            }
            let tem_filho_vivo = cena.nos[i].filhos.iter().any(|&f| manter_no[f]);
            if cena.nos[i].malha.is_none() && !tem_filho_vivo {
                manter_no[i] = false;
                total_removido += 1;
                mudou = true;
            }
        }
        if !mudou {
            break;
        }
    }
    if manter_no.iter().any(|&m| !m) {
        let filtro = aplicar_filtro_nos(cena, &manter_no);
        compor_mapa_de_nos(mapa_nos, &filtro);
    }

    // 2. Compacta malhas usadas.
    let mut malha_usada = vec![false; cena.malhas.len()];
    for no in &cena.nos {
        if let Some(m) = no.malha
            && let Some(slot) = malha_usada.get_mut(m)
        {
            *slot = true;
        }
    }
    let mut mapa_malha: Vec<Option<usize>> = vec![None; cena.malhas.len()];
    let mut novas_malhas: Vec<Malha> = Vec::new();
    for (i, malha) in std::mem::take(&mut cena.malhas).into_iter().enumerate() {
        if malha_usada[i] {
            mapa_malha[i] = Some(novas_malhas.len());
            novas_malhas.push(malha);
        } else {
            total_removido += 1;
        }
    }
    cena.malhas = novas_malhas;
    for no in &mut cena.nos {
        no.malha = no.malha.and_then(|m| mapa_malha.get(m).copied().flatten());
    }

    // 3. Compacta materiais usados.
    let mut mat_usado = vec![false; cena.materiais.len()];
    for malha in &cena.malhas {
        for tri in &malha.triangulos {
            if let Some(m) = tri.material
                && let Some(slot) = mat_usado.get_mut(m)
            {
                *slot = true;
            }
        }
    }
    let mut mapa_mat: Vec<Option<usize>> = vec![None; cena.materiais.len()];
    let mut novos_mats: Vec<Material> = Vec::new();
    for (i, mat) in std::mem::take(&mut cena.materiais).into_iter().enumerate() {
        if mat_usado[i] {
            mapa_mat[i] = Some(novos_mats.len());
            novos_mats.push(mat);
        } else {
            total_removido += 1;
        }
    }
    cena.materiais = novos_mats;
    for malha in &mut cena.malhas {
        for tri in &mut malha.triangulos {
            tri.material = tri
                .material
                .and_then(|m| mapa_mat.get(m).copied().flatten());
        }
    }

    // 4. Compacta texturas usadas.
    let mut tex_usada = vec![false; cena.texturas.len()];
    for mat in &cena.materiais {
        if let Some(t) = mat.textura_cor_base
            && let Some(slot) = tex_usada.get_mut(t)
        {
            *slot = true;
        }
    }
    let mut mapa_tex: Vec<Option<usize>> = vec![None; cena.texturas.len()];
    let mut novas_texs: Vec<Textura> = Vec::new();
    for (i, tex) in std::mem::take(&mut cena.texturas).into_iter().enumerate() {
        if tex_usada[i] {
            mapa_tex[i] = Some(novas_texs.len());
            novas_texs.push(tex);
        } else {
            total_removido += 1;
        }
    }
    cena.texturas = novas_texs;
    for mat in &mut cena.materiais {
        mat.textura_cor_base = mat
            .textura_cor_base
            .and_then(|t| mapa_tex.get(t).copied().flatten());
    }

    total_removido
}

fn aplicar_filtro_nos(cena: &mut Cena, manter: &[bool]) -> Vec<Option<usize>> {
    let mut mapa: Vec<Option<usize>> = vec![None; cena.nos.len()];
    let mut novos: Vec<No> = Vec::new();
    for (i, no) in std::mem::take(&mut cena.nos).into_iter().enumerate() {
        if manter[i] {
            mapa[i] = Some(novos.len());
            novos.push(no);
        }
    }
    for no in &mut novos {
        no.pai = no.pai.and_then(|p| mapa.get(p).copied().flatten());
        no.filhos = no
            .filhos
            .iter()
            .filter_map(|&f| mapa.get(f).copied().flatten())
            .collect();
    }
    let novas_raizes: Vec<usize> = cena
        .raizes
        .iter()
        .filter_map(|&r| mapa.get(r).copied().flatten())
        .collect();
    // Se um nó filho sobreviveu cujo pai foi removido, ele vira raiz.
    let mut raizes_final = novas_raizes;
    for (idx, no) in novos.iter().enumerate() {
        if no.pai.is_none() && !raizes_final.contains(&idx) {
            raizes_final.push(idx);
        }
    }
    cena.nos = novos;
    cena.raizes = raizes_final;
    for oc in &mut cena.ocorrencias {
        if let Some(n) = oc.no {
            oc.no = mapa.get(n).copied().flatten();
        }
    }
    mapa
}

/// Remove triângulos com vértices muito longe do corpo principal do bloco (`B17`),
/// mediante confirmação explícita do usuário na importação.
///
/// `caixa_mm` é a caixa P99 **no referencial desta cena** (ver [`crate::caixa_p99_da_cena`]):
/// depois do B07 a cena já foi recentrada, e a caixa do laudo (de antes) não serve. Usa a margem
/// `max(10 × dimensão, 1000 mm)` do exame `B17`. Quando `parte_alvo` é `Some`, aplica apenas ao
/// nó indicado; quando `None`, aplica a todos os nós visíveis. Devolve a cena atualizada e quantos
/// triângulos foram removidos.
pub fn remover_pontos_perdidos_b17(
    cena: &Cena,
    caixa_mm: [f64; 6],
    parte_alvo: Option<ParteDaMalha>,
) -> (Cena, u64) {
    let mut saida = cena.clone();
    let caixa = caixa_mm;
    let dx = (caixa[3] - caixa[0]).abs();
    let dy = (caixa[4] - caixa[1]).abs();
    let dz = (caixa[5] - caixa[2]).abs();
    let margem_x = (dx * 10.0).max(1_000.0);
    let margem_y = (dy * 10.0).max(1_000.0);
    let margem_z = (dz * 10.0).max(1_000.0);
    let mm = saida.mm_por_unidade;
    if !(mm.is_finite() && mm > 0.0) {
        return (saida, 0);
    }

    let mut removidos = 0u64;
    let total_nos = saida.nos.len();
    for idx_no in 0..total_nos {
        if let Some(p) = parte_alvo
            && p.no != idx_no
        {
            continue;
        }
        if no_esta_oculto(&saida.nos[idx_no]) {
            continue;
        }
        let Some(idx_malha) = saida.nos[idx_no].malha else {
            continue;
        };
        let mat = saida.nos[idx_no].matriz_global;
        let fora = |p: [f64; 3]| {
            let w = transformar_mm(&mat, p, mm);
            if !w[0].is_finite() || !w[1].is_finite() || !w[2].is_finite() {
                return true;
            }
            let fx = (caixa[0] - w[0]).max(w[0] - caixa[3]).max(0.0);
            let fy = (caixa[1] - w[1]).max(w[1] - caixa[4]).max(0.0);
            let fz = (caixa[2] - w[2]).max(w[2] - caixa[5]).max(0.0);
            fx > margem_x || fy > margem_y || fz > margem_z
        };
        let tem_perdido = saida.malhas[idx_malha]
            .triangulos
            .iter()
            .any(|t| t.posicoes.iter().any(|&p| fora(p)));
        if !tem_perdido {
            continue;
        }
        let compartilhada = saida
            .nos
            .iter()
            .enumerate()
            .any(|(j, n)| j != idx_no && n.malha == Some(idx_malha));
        let alvo_malha = if compartilhada {
            let copia = saida.malhas[idx_malha].clone();
            saida.malhas.push(copia);
            let novo = saida.malhas.len() - 1;
            saida.nos[idx_no].malha = Some(novo);
            novo
        } else {
            idx_malha
        };
        let antes = saida.malhas[alvo_malha].triangulos.len();
        saida.malhas[alvo_malha]
            .triangulos
            .retain(|t| !t.posicoes.iter().any(|&p| fora(p)));
        removidos += (antes - saida.malhas[alvo_malha].triangulos.len()) as u64;
    }

    (saida, removidos)
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::inspecionar;
    use crate::sinteticos::gerar_colecao_padrao;
    use importador::recursos::SemRecursos;
    use importador::{Formato, Opcoes, ler_bytes};

    /// `corrigir` (sobre cópia) e `corrigir_com_mapa_de_nos` (consome a cena) devem dar o mesmo
    /// resultado em cada bloco sintético que abre, e a cena original de `corrigir` fica intacta.
    /// Só os `.glb` são abertos aqui; os `.obj` ficam de fora deste teste.
    #[test]
    fn corrigir_e_corrigir_com_mapa_dao_o_mesmo_resultado_em_cada_bloco() {
        let regras = RegrasDeInspecao::padrao();
        // Os bytes da imagem de cada textura: o `Debug` de `Textura` mostra só o tamanho.
        let bytes_das_texturas =
            |c: &Cena| -> Vec<_> { c.texturas.iter().map(|t| t.bytes.clone()).collect() };
        let mut abertos = 0;
        for bloco in gerar_colecao_padrao() {
            if !bloco.nome_arquivo.ends_with(".glb") {
                continue;
            }
            let Ok(cena) = ler_bytes(Formato::Glb, &bloco.bytes, &SemRecursos, &Opcoes::default())
            else {
                continue;
            };
            abertos += 1;
            let laudo = inspecionar(&cena, &regras);
            let original = cena.clone();

            let (por_copia, feitas_copia) = corrigir(&cena, &laudo, &regras);
            // Pelo texto, e não por `==`: há blocos com coordenada NaN, que nunca é igual a si mesma.
            assert!(
                format!("{cena:?}") == format!("{original:?}"),
                "{}: a cena original mudou",
                bloco.nome_arquivo
            );
            assert!(
                bytes_das_texturas(&cena) == bytes_das_texturas(&original),
                "{}: os bytes das texturas da cena original mudaram",
                bloco.nome_arquivo
            );

            let (por_mapa, feitas_mapa, mapa_nos) =
                corrigir_com_mapa_de_nos(cena.clone(), &laudo, &regras);
            assert!(
                format!("{por_copia:?}") == format!("{por_mapa:?}"),
                "{}: cena diferente",
                bloco.nome_arquivo
            );
            assert!(
                bytes_das_texturas(&por_copia) == bytes_das_texturas(&por_mapa),
                "{}: os bytes das texturas são diferentes",
                bloco.nome_arquivo
            );
            assert_eq!(
                format!("{feitas_copia:?}"),
                format!("{feitas_mapa:?}"),
                "{}: correções diferentes",
                bloco.nome_arquivo
            );

            // O mapa tem um item por nó da cena original, e cada nó que sobrevive aponta para um
            // nó da cena corrigida, sem dois nós originais no mesmo.
            assert_eq!(
                mapa_nos.len(),
                original.nos.len(),
                "{}: o mapa de nós não tem um item por nó original",
                bloco.nome_arquivo
            );
            let mut usados = std::collections::BTreeSet::new();
            for j in mapa_nos.iter().flatten() {
                assert!(
                    *j < por_mapa.nos.len(),
                    "{}: o mapa aponta para o nó {j}, fora da cena corrigida",
                    bloco.nome_arquivo
                );
                assert!(
                    usados.insert(*j),
                    "{}: o nó {j} da cena corrigida aparece duas vezes no mapa",
                    bloco.nome_arquivo
                );
            }
        }
        assert_eq!(abertos, 18, "blocos .glb sintéticos que abrem");
    }
}
