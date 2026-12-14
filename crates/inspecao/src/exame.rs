//! Motor determinístico de exame de blocos 3D (regras B01–B18).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::io::Cursor;
use std::sync::Arc;

use image::ImageReader;
use importador::cena::{Cena, No};
use importador::{Acompanhamento, CodigoDeOcorrencia, Ocorrencia};
use modelo::ParteDaMalha;
use serde_json::{Value, json};

use crate::{
    Achado, Codigo, Correcao, Gravidade, Laudo, MAX_ACHADOS_POR_LAUDO, RegrasDeInspecao,
    ResumoDoLaudo,
};

/// Menor maior-lado plausível para um móvel, em mm. Abaixo disso o objeto está PEQUENO demais.
const MENOR_PLAUSIVEL_MM: f64 = 50.0;
/// Maior maior-lado plausível para um móvel, em mm. Acima disso o objeto está GRANDE demais.
const MAIOR_PLAUSIVEL_MM: f64 = 10_000.0;

/// Ordem fixa de preferência quando o objeto está PEQUENO demais: metro lido como mm, centímetro
/// lido como mm, polegada lida como mm e, por último, ×100.
const ORDEM_SE_PEQUENO: [f64; 4] = [1000.0, 10.0, 25.4, 100.0];

/// Ordem fixa de preferência quando o objeto está GRANDE demais: centímetro lido como metro,
/// milímetro lido como metro, polegada lida como metro e, por último, ×0,1.
const ORDEM_SE_GRANDE: [f64; 4] = [0.01, 0.001, 0.0254, 0.1];

/// Lado em que o objeto erra a escala: PEQUENO demais (maior lado abaixo do mínimo do exame) ou
/// GRANDE demais (acima do máximo). Quem decide é o chamador, com os mesmos limites que disparam
/// o B06.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DesvioDeEscala {
    Pequeno,
    Grande,
}

/// Fator de escala que o B06 sugere para um maior lado (em mm, como lido), ou `None`.
///
/// Regra determinística, sem comparar distâncias entre candidatos: percorre a ordem fixa do
/// `desvio` (`ORDEM_SE_PEQUENO` ou `ORDEM_SE_GRANDE`) e devolve o primeiro fator cujo resultado
/// cai em 50 a 10 000 mm. Se nenhum cai, `None`.
///
/// Alcance real: na faixa de 50 a 10 000 mm, ×1000 e ×10 cobrem todo o trecho de objetos pequenos
/// com sugestão, e ×0,01 e ×0,001 cobrem o de objetos grandes. Por isso ×25,4 e ×100 (e
/// ×0,0254 e ×0,1) nunca são escolhidos aqui: ficam na ordem como preferência explícita.
///
/// Ambiguidade registrada: polegada e centímetro não se separam pelo valor. Polegada lida como mm
/// de 94,49 dá 944,9 mm com ×10, e a ordem prefere ×10 (cm). Do mesmo modo, polegada lida como
/// metro de 39 370 dá 393,7 mm com ×0,01, e a ordem prefere ×0,01 (cm).
pub fn fator_de_escala_sugerido(maior_lado_mm: f64, desvio: DesvioDeEscala) -> Option<f64> {
    let ordem: &[f64] = match desvio {
        DesvioDeEscala::Pequeno => &ORDEM_SE_PEQUENO,
        DesvioDeEscala::Grande => &ORDEM_SE_GRANDE,
    };
    ordem
        .iter()
        .copied()
        .find(|&fator| (MENOR_PLAUSIVEL_MM..=MAIOR_PLAUSIVEL_MM).contains(&(maior_lado_mm * fator)))
}

/// Executa o exame completo de `cena` + `ocorrencias` conforme `regras`.
pub(crate) fn executar_exame(
    cena: &Cena,
    ocorrencias: &[Ocorrencia],
    regras: &RegrasDeInspecao,
    acomp: &Acompanhamento,
) -> Laudo {
    let mut acumulador = Acumulador::default();
    let mm = cena.mm_por_unidade;

    // 1. Identifica nós ocultos (B15) e nós com matriz inválida / luz (para não falsar B13).
    let mut nos_ocultos = vec![false; cena.nos.len()];
    for (idx, no) in cena.nos.iter().enumerate() {
        if no_esta_oculto(no) {
            nos_ocultos[idx] = true;
            acumulador.adicionar(Achado {
                codigo: Codigo::B15,
                gravidade: Gravidade::Informacao,
                parte: Some(ParteDaMalha {
                    no: idx,
                    corpo: None,
                }),
                quantidade: 1,
                medida: None,
                correcao: Correcao::Automatica,
                dados_extras: None,
            });
        }
    }

    let mut nos_com_matriz_invalida = vec![false; cena.nos.len()];
    let mut nos_com_luz = vec![false; cena.nos.len()];
    let mut b10_por_ocorrencia = false;

    // 2. Processa ocorrências estruturadas trazidas pelos leitores (Q1a).
    for oc in ocorrencias {
        let parte = oc.no.map(|no| ParteDaMalha { no, corpo: None });
        match oc.codigo {
            CodigoDeOcorrencia::VerticeNaoFinito => {
                acumulador.adicionar(Achado {
                    codigo: Codigo::B01,
                    gravidade: Gravidade::Bloqueante,
                    parte,
                    quantidade: oc.quantidade.max(1),
                    medida: None,
                    correcao: Correcao::Automatica,
                    dados_extras: Some(json!({ "origem": "vertice" })),
                });
            }
            CodigoDeOcorrencia::MatrizNaoFinita => {
                if let Some(n) = oc.no
                    && let Some(slot) = nos_com_matriz_invalida.get_mut(n)
                {
                    *slot = true;
                }
                acumulador.adicionar(Achado {
                    codigo: Codigo::B01,
                    gravidade: Gravidade::Bloqueante,
                    parte,
                    quantidade: oc.quantidade.max(1),
                    medida: None,
                    correcao: Correcao::Automatica,
                    dados_extras: Some(json!({ "origem": "matriz" })),
                });
            }
            CodigoDeOcorrencia::UvNaoFinita => {
                acumulador.adicionar(Achado {
                    codigo: Codigo::B01,
                    gravidade: Gravidade::Atencao,
                    parte,
                    quantidade: oc.quantidade.max(1),
                    medida: None,
                    correcao: Correcao::Automatica,
                    dados_extras: Some(json!({ "origem": "uv" })),
                });
            }
            CodigoDeOcorrencia::TexturaNaoAchada | CodigoDeOcorrencia::TexturaNaoDecodifica => {
                b10_por_ocorrencia = true;
                acumulador.adicionar(Achado {
                    codigo: Codigo::B10,
                    gravidade: Gravidade::Atencao,
                    parte: None,
                    quantidade: oc.quantidade.max(1),
                    medida: None,
                    correcao: Correcao::Nenhuma,
                    dados_extras: None,
                });
            }
            CodigoDeOcorrencia::TexturaAcimaDoLimite => {
                acumulador.adicionar(Achado {
                    codigo: Codigo::B11,
                    gravidade: Gravidade::Atencao,
                    parte: None,
                    quantidade: oc.quantidade.max(1),
                    medida: None,
                    correcao: Correcao::Automatica,
                    dados_extras: None,
                });
            }
            CodigoDeOcorrencia::LuzEmbutida => {
                if let Some(n) = oc.no
                    && let Some(slot) = nos_com_luz.get_mut(n)
                {
                    *slot = true;
                }
                acumulador.adicionar(Achado {
                    codigo: Codigo::B14,
                    gravidade: Gravidade::Atencao,
                    parte,
                    quantidade: oc.quantidade.max(1),
                    medida: None,
                    correcao: Correcao::Automatica,
                    dados_extras: oc.dados.clone(),
                });
            }
            CodigoDeOcorrencia::EmissaoNoMaterial => {
                acumulador.adicionar(Achado {
                    codigo: Codigo::B14,
                    gravidade: Gravidade::Atencao,
                    parte,
                    quantidade: oc.quantidade.max(1),
                    medida: None,
                    correcao: Correcao::Automatica,
                    dados_extras: oc.dados.clone(),
                });
            }
            CodigoDeOcorrencia::NoOculto => {
                if let Some(n) = oc.no
                    && !nos_ocultos.get(n).copied().unwrap_or(false)
                {
                    if let Some(slot) = nos_ocultos.get_mut(n) {
                        *slot = true;
                    }
                    acumulador.adicionar(Achado {
                        codigo: Codigo::B15,
                        gravidade: Gravidade::Informacao,
                        parte: Some(ParteDaMalha { no: n, corpo: None }),
                        quantidade: oc.quantidade.max(1),
                        medida: None,
                        correcao: Correcao::Automatica,
                        dados_extras: None,
                    });
                }
            }
            CodigoDeOcorrencia::TransparenciaNoMaterial
            | CodigoDeOcorrencia::IndiceForaDoIntervalo
            | CodigoDeOcorrencia::TrianguloDescartado => {}
        }
    }

    // 3. Percorre nós visíveis: B01 (direto), B02/B02i, B03, B04/B04i, B05/B05a, coleta vértices P99.
    let mut malhas_usadas = vec![false; cena.malhas.len()];
    let mut materiais_usados = vec![false; cena.materiais.len()];
    let mut total_triangulos_visiveis: u64 = 0;

    let mut xs: Vec<f64> = Vec::new();
    let mut ys: Vec<f64> = Vec::new();
    let mut zs: Vec<f64> = Vec::new();
    // Vértices únicos por nó para o exame B17 (só se houver nós visíveis com geometria).
    let mut vertices_por_no: Vec<(usize, Vec<[f64; 3]>)> = Vec::new();

    for (idx_no, no) in cena.nos.iter().enumerate() {
        if acomp.cancelado() {
            break;
        }
        if nos_ocultos[idx_no] {
            // Recursos usados apenas por nós ocultos já são cobertos pelo B15, não contam como lixo B13.
            if let Some(m) = no.malha {
                if let Some(slot) = malhas_usadas.get_mut(m) {
                    *slot = true;
                }
                if let Some(malha) = cena.malhas.get(m) {
                    for tri in &malha.triangulos {
                        if let Some(mat) = tri.material
                            && let Some(slot) = materiais_usados.get_mut(mat)
                        {
                            *slot = true;
                        }
                    }
                }
            }
            continue;
        }

        // B05 / B05a: determinante da matriz global do nó (só para nós com malha).
        let Some(idx_malha) = no.malha else {
            continue;
        };
        let Some(malha) = cena.malhas.get(idx_malha) else {
            continue;
        };
        malhas_usadas[idx_malha] = true;

        let parte = Some(ParteDaMalha {
            no: idx_no,
            corpo: None,
        });

        let det = determinante_3x3(&no.matriz_global);
        let no_achatado = det.is_finite() && det.abs() < 1e-12;
        let no_espelhado = det.is_finite() && !no_achatado && det < 0.0;
        if no_achatado {
            acumulador.adicionar(Achado {
                codigo: Codigo::B05a,
                gravidade: Gravidade::Grave,
                parte,
                quantidade: 1,
                medida: Some(det),
                correcao: Correcao::Nenhuma,
                dados_extras: None,
            });
        } else if no_espelhado {
            acumulador.adicionar(Achado {
                codigo: Codigo::B05,
                gravidade: Gravidade::Atencao,
                parte,
                quantidade: 1,
                medida: Some(det),
                correcao: Correcao::Automatica,
                dados_extras: None,
            });
        }

        let mut verts_nao_finitos_no: u64 = 0;
        let mut uvs_nao_finitas_no: u64 = 0;
        let mut degenerados_no: u64 = 0;
        let mut micro_no: u64 = 0;
        let mut duplicados_no: u64 = 0;

        let mut vistos_tri: HashSet<[[u64; 3]; 3]> = HashSet::new();
        let mut vistos_vert: HashSet<[u64; 3]> = HashSet::new();
        let mut verts_unicos_no: Vec<[f64; 3]> = Vec::new();
        let mut tris_locais_validos: Vec<[[f64; 3]; 3]> = Vec::new();

        for tri in &malha.triangulos {
            total_triangulos_visiveis += 1;
            if let Some(m) = tri.material
                && let Some(slot) = materiais_usados.get_mut(m)
            {
                *slot = true;
            }

            let mut tem_vert_ruim = false;
            for p in &tri.posicoes {
                if p.iter().any(|c| !c.is_finite()) {
                    verts_nao_finitos_no += 1;
                    tem_vert_ruim = true;
                }
            }
            if let Some(uvs) = &tri.uvs {
                for uv in uvs {
                    if uv.iter().any(|c| !c.is_finite()) {
                        uvs_nao_finitas_no += 1;
                    }
                }
            }
            if tem_vert_ruim {
                continue;
            }

            let w0 = transformar_mm(&no.matriz_global, tri.posicoes[0], mm);
            let w1 = transformar_mm(&no.matriz_global, tri.posicoes[1], mm);
            let w2 = transformar_mm(&no.matriz_global, tri.posicoes[2], mm);
            if !ponto_finito(w0) || !ponto_finito(w1) || !ponto_finito(w2) {
                verts_nao_finitos_no += 1;
                continue;
            }

            // Vértices únicos do nó para P99 e B17.
            for wp in [w0, w1, w2] {
                let chave = [wp[0].to_bits(), wp[1].to_bits(), wp[2].to_bits()];
                if vistos_vert.insert(chave) {
                    xs.push(wp[0]);
                    ys.push(wp[1]);
                    zs.push(wp[2]);
                    verts_unicos_no.push(wp);
                }
            }

            // B02 / B02i: degenerados e micro-triângulos (quando o nó não é achatado B05a).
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
            let repetido = b0 == b1 || b1 == b2 || b2 == b0;
            let area = area_triangulo(w0, w1, w2);

            if !no_achatado {
                if repetido || area == 0.0 {
                    degenerados_no += 1;
                    continue;
                } else if area < regras.area_minima_mm2 {
                    micro_no += 1;
                }
            } else if repetido {
                continue;
            }

            // B03: triângulos duplicados exatos no mesmo nó (qualquer ordem dos vértices).
            let mut chave_tri = [b0, b1, b2];
            chave_tri.sort_unstable();
            if !vistos_tri.insert(chave_tri) {
                duplicados_no += 1;
                continue;
            }

            // Guarda em espaço local escalado (positivo) para B04/B04i (evita falso B04 em B05).
            if !no_achatado && !no_espelhado && malha.triangulos.len() <= 500_000 {
                tris_locais_validos.push([w0, w1, w2]);
            }
        }

        if verts_nao_finitos_no > 0 && !acumulador.ja_tem(Codigo::B01, parte) {
            acumulador.adicionar(Achado {
                codigo: Codigo::B01,
                gravidade: Gravidade::Bloqueante,
                parte,
                quantidade: verts_nao_finitos_no,
                medida: None,
                correcao: Correcao::Automatica,
                dados_extras: Some(json!({ "origem": "vertice" })),
            });
        }
        if uvs_nao_finitas_no > 0 && !acumulador.ja_tem(Codigo::B01, parte) {
            acumulador.adicionar(Achado {
                codigo: Codigo::B01,
                gravidade: Gravidade::Atencao,
                parte,
                quantidade: uvs_nao_finitas_no,
                medida: None,
                correcao: Correcao::Automatica,
                dados_extras: Some(json!({ "origem": "uv" })),
            });
        }
        if degenerados_no > 0 {
            acumulador.adicionar(Achado {
                codigo: Codigo::B02,
                gravidade: Gravidade::Atencao,
                parte,
                quantidade: degenerados_no,
                medida: None,
                correcao: Correcao::Automatica,
                dados_extras: None,
            });
        }
        if micro_no > 0 {
            acumulador.adicionar(Achado {
                codigo: Codigo::B02i,
                gravidade: Gravidade::Informacao,
                parte,
                quantidade: micro_no,
                medida: Some(regras.area_minima_mm2),
                correcao: Correcao::Nenhuma,
                dados_extras: None,
            });
        }
        if duplicados_no > 0 {
            acumulador.adicionar(Achado {
                codigo: Codigo::B03,
                gravidade: Gravidade::Atencao,
                parte,
                quantidade: duplicados_no,
                medida: None,
                correcao: Correcao::Automatica,
                dados_extras: None,
            });
        }

        // B04 / B04i: fechamento e orientação após solda de vértices.
        if !tris_locais_validos.is_empty() {
            let (b04_qtd, b04i_qtd) = examinar_orientacao(&tris_locais_validos, regras.solda_mm);
            if b04_qtd > 0 {
                acumulador.adicionar(Achado {
                    codigo: Codigo::B04,
                    gravidade: Gravidade::Atencao,
                    parte,
                    quantidade: b04_qtd,
                    medida: None,
                    correcao: Correcao::Automatica,
                    dados_extras: None,
                });
            }
            if b04i_qtd > 0 {
                acumulador.adicionar(Achado {
                    codigo: Codigo::B04i,
                    gravidade: Gravidade::Informacao,
                    parte,
                    quantidade: b04i_qtd,
                    medida: None,
                    correcao: Correcao::Nenhuma,
                    dados_extras: None,
                });
            }
        }

        if !verts_unicos_no.is_empty() {
            vertices_por_no.push((idx_no, verts_unicos_no));
        }
    }

    // 4. B16: bloco sem nenhum triângulo visível.
    if total_triangulos_visiveis == 0 {
        acumulador.adicionar(Achado {
            codigo: Codigo::B16,
            gravidade: Gravidade::Bloqueante,
            parte: None,
            quantidade: 1,
            medida: Some(0.0),
            correcao: Correcao::Nenhuma,
            dados_extras: None,
        });
    }

    // 5. B12: polígonos demais.
    if total_triangulos_visiveis > regras.triangulos_max {
        acumulador.adicionar(Achado {
            codigo: Codigo::B12,
            gravidade: Gravidade::Atencao,
            parte: None,
            quantidade: total_triangulos_visiveis,
            medida: Some(total_triangulos_visiveis as f64),
            correcao: Correcao::PedeConfirmacao,
            dados_extras: None,
        });
    }

    // 6. Caixa P99, B06, B07 e B17.
    let caixa_p99_mm = calcular_caixa_p99(&mut xs, &mut ys, &mut zs);
    if let Some(caixa) = caixa_p99_mm {
        let dx = (caixa[3] - caixa[0]).abs();
        let dy = (caixa[4] - caixa[1]).abs();
        let dz = (caixa[5] - caixa[2]).abs();
        let maior_lado = dx.max(dy).max(dz);

        if maior_lado > regras.maior_lado_mm
            || (maior_lado > 0.0 && maior_lado < regras.menor_lado_mm)
        {
            let desvio = if maior_lado > regras.maior_lado_mm {
                DesvioDeEscala::Grande
            } else {
                DesvioDeEscala::Pequeno
            };
            let fator = fator_de_escala_sugerido(maior_lado, desvio);
            acumulador.adicionar(Achado {
                codigo: Codigo::B06,
                gravidade: Gravidade::Atencao,
                parte: None,
                quantidade: 1,
                medida: Some(maior_lado),
                correcao: Correcao::PedeConfirmacao,
                dados_extras: fator.map(|f| json!({ "fator_sugerido": f })),
            });
        }

        let centro = [
            0.5 * (caixa[0] + caixa[3]),
            0.5 * (caixa[1] + caixa[4]),
            0.5 * (caixa[2] + caixa[5]),
        ];
        let distancia =
            (centro[0] * centro[0] + centro[1] * centro[1] + centro[2] * centro[2]).sqrt();
        if distancia > regras.longe_da_origem_mm {
            acumulador.adicionar(Achado {
                codigo: Codigo::B07,
                gravidade: Gravidade::Atencao,
                parte: None,
                quantidade: 1,
                medida: Some(distancia),
                correcao: Correcao::Automatica,
                dados_extras: Some(json!({ "centro_mm": centro })),
            });
        }

        // B17: vértices fora da caixa P99 expandida 10x (ou +1000 mm, o maior).
        let margem_x = (dx * 10.0).max(1_000.0);
        let margem_y = (dy * 10.0).max(1_000.0);
        let margem_z = (dz * 10.0).max(1_000.0);
        for (idx_no, verts) in &vertices_por_no {
            let mut perdidos: u64 = 0;
            let mut pior_dist: f64 = 0.0;
            for p in verts {
                let fora_x = (caixa[0] - p[0]).max(p[0] - caixa[3]).max(0.0);
                let fora_y = (caixa[1] - p[1]).max(p[1] - caixa[4]).max(0.0);
                let fora_z = (caixa[2] - p[2]).max(p[2] - caixa[5]).max(0.0);
                if fora_x > margem_x || fora_y > margem_y || fora_z > margem_z {
                    perdidos += 1;
                    let d = (fora_x * fora_x + fora_y * fora_y + fora_z * fora_z).sqrt();
                    pior_dist = pior_dist.max(d);
                }
            }
            if perdidos > 0 {
                acumulador.adicionar(Achado {
                    codigo: Codigo::B17,
                    gravidade: Gravidade::Atencao,
                    parte: Some(ParteDaMalha {
                        no: *idx_no,
                        corpo: None,
                    }),
                    quantidade: perdidos,
                    medida: Some(pior_dist),
                    correcao: Correcao::PedeConfirmacao,
                    dados_extras: None,
                });
            }
        }
    }

    // 7. Materiais (B08 e B09) e texturas usadas.
    let mut texturas_usadas = vec![false; cena.texturas.len()];
    let mut transparentes: u64 = 0;
    let mut menor_opacidade: f64 = 1.0;
    let mut cores_invalidas: u64 = 0;

    for (idx_mat, mat) in cena.materiais.iter().enumerate() {
        let usado = materiais_usados.get(idx_mat).copied().unwrap_or(false);
        if usado
            && let Some(t) = mat.textura_cor_base
            && let Some(slot) = texturas_usadas.get_mut(t)
        {
            *slot = true;
        }
        if usado && mat.opacidade < 0.99 && !mat.vidro {
            transparentes += 1;
            menor_opacidade = menor_opacidade.min(mat.opacidade);
        }
        if mat
            .cor_base
            .iter()
            .any(|&c| !c.is_finite() || !(0.0..=1.0).contains(&c))
        {
            cores_invalidas += 1;
        }
    }
    if transparentes > 0 {
        acumulador.adicionar(Achado {
            codigo: Codigo::B08,
            gravidade: Gravidade::Atencao,
            parte: None,
            quantidade: transparentes,
            medida: Some(menor_opacidade),
            correcao: Correcao::Automatica,
            dados_extras: None,
        });
    }
    if cores_invalidas > 0 {
        acumulador.adicionar(Achado {
            codigo: Codigo::B09,
            gravidade: Gravidade::Grave,
            parte: None,
            quantidade: cores_invalidas,
            medida: None,
            correcao: Correcao::Automatica,
            dados_extras: None,
        });
    }

    // 8. Texturas: soma de bytes únicos, B10 (falha de decodificação) e B11 (gigante).
    let mut bytes_de_textura: u64 = 0;
    let mut imagens_contadas: HashSet<usize> = HashSet::new();
    let mut texturas_corrompidas: u64 = 0;
    let mut texturas_gigantes: u64 = 0;
    let mut maior_medida_b11: f64 = 0.0;

    for (idx_tex, tex) in cena.texturas.iter().enumerate() {
        let Some(bytes) = tex.bytes.as_ref() else {
            if !b10_por_ocorrencia && texturas_usadas.get(idx_tex).copied().unwrap_or(false) {
                texturas_corrompidas += 1;
            }
            continue;
        };
        let ptr = Arc::as_ptr(bytes) as *const u8 as usize;
        if !imagens_contadas.insert(ptr) {
            continue;
        }
        let tamanho = bytes.len() as u64;
        bytes_de_textura += tamanho;

        let dimensoes = ImageReader::new(Cursor::new(bytes.as_ref()))
            .with_guessed_format()
            .ok()
            .and_then(|r| r.into_dimensions().ok());
        match dimensoes {
            None => {
                texturas_corrompidas += 1;
            }
            Some((largura, altura)) => {
                let maior_lado = largura.max(altura);
                if maior_lado > regras.lado_max_px || tamanho > regras.bytes_max_textura {
                    texturas_gigantes += 1;
                    maior_medida_b11 = maior_medida_b11.max(maior_lado as f64);
                }
            }
        }
    }
    if texturas_corrompidas > 0 {
        acumulador.adicionar(Achado {
            codigo: Codigo::B10,
            gravidade: Gravidade::Atencao,
            parte: None,
            quantidade: texturas_corrompidas,
            medida: None,
            correcao: Correcao::Nenhuma,
            dados_extras: None,
        });
    }
    if texturas_gigantes > 0 {
        acumulador.adicionar(Achado {
            codigo: Codigo::B11,
            gravidade: Gravidade::Atencao,
            parte: None,
            quantidade: texturas_gigantes,
            medida: Some(maior_medida_b11),
            correcao: Correcao::Automatica,
            dados_extras: None,
        });
    }

    // 9. B13: recursos sem uso, nós folha vazios e profundidade excessiva (só se houver geometria).
    if total_triangulos_visiveis > 0 {
        let malhas_sem_uso = malhas_usadas.iter().filter(|&&u| !u).count() as u64;
        let materiais_sem_uso = materiais_usados.iter().filter(|&&u| !u).count() as u64;
        let texturas_sem_uso = texturas_usadas.iter().filter(|&&u| !u).count() as u64;
        let nos_folha_vazios = cena
            .nos
            .iter()
            .enumerate()
            .filter(|(i, n)| {
                !nos_ocultos[*i]
                    && !nos_com_matriz_invalida[*i]
                    && !nos_com_luz[*i]
                    && n.malha.is_none()
                    && n.filhos.is_empty()
            })
            .count() as u64;
        let prof_max = profundidade_maxima(&cena.nos, &cena.raizes);
        let excesso_prof = u64::from(prof_max > regras.profundidade_max);
        let total_lixo =
            malhas_sem_uso + materiais_sem_uso + texturas_sem_uso + nos_folha_vazios + excesso_prof;
        if total_lixo > 0 {
            acumulador.adicionar(Achado {
                codigo: Codigo::B13,
                gravidade: Gravidade::Informacao,
                parte: None,
                quantidade: total_lixo,
                medida: (prof_max > regras.profundidade_max).then_some(prof_max as f64),
                correcao: Correcao::Automatica,
                dados_extras: Some(json!({
                    "malhas_sem_uso": malhas_sem_uso,
                    "materiais_sem_uso": materiais_sem_uso,
                    "texturas_sem_uso": texturas_sem_uso,
                    "nos_folha_vazios": nos_folha_vazios,
                    "profundidade_max": prof_max,
                })),
            });
        }
    }

    // 10. Consolida, limita a 1000 achados e monta resumo determinístico.
    let achados = acumulador.finalizar();
    let mut resumo = ResumoDoLaudo {
        triangulos: total_triangulos_visiveis,
        bytes_de_textura,
        caixa_p99_mm,
        ..ResumoDoLaudo::default()
    };
    for a in &achados {
        match a.gravidade {
            Gravidade::Informacao => resumo.informacao += 1,
            Gravidade::Atencao => resumo.atencao += 1,
            Gravidade::Grave => resumo.grave += 1,
            Gravidade::Bloqueante => resumo.bloqueante += 1,
        }
    }

    Laudo {
        versao_das_regras: regras.versao,
        mm_por_unidade: mm,
        achados,
        resumo,
    }
}

type ChaveAchado = (Codigo, Option<(usize, Option<usize>)>);

#[derive(Default)]
struct Acumulador {
    mapa: BTreeMap<ChaveAchado, Achado>,
}

impl Acumulador {
    fn chave(
        codigo: Codigo,
        parte: Option<ParteDaMalha>,
    ) -> (Codigo, Option<(usize, Option<usize>)>) {
        (codigo, parte.map(|p| (p.no, p.corpo)))
    }

    fn ja_tem(&self, codigo: Codigo, parte: Option<ParteDaMalha>) -> bool {
        self.mapa.contains_key(&Self::chave(codigo, parte))
    }

    fn adicionar(&mut self, novo: Achado) {
        let chave = Self::chave(novo.codigo, novo.parte);
        self.mapa
            .entry(chave)
            .and_modify(|existente| {
                existente.quantidade = existente.quantidade.saturating_add(novo.quantidade);
                if novo.gravidade > existente.gravidade {
                    existente.gravidade = novo.gravidade;
                }
                if let Some(m) = novo.medida {
                    existente.medida = Some(existente.medida.map_or(m, |a| a.max(m)));
                }
                if existente.dados_extras.is_none() {
                    existente.dados_extras = novo.dados_extras.clone();
                }
            })
            .or_insert(novo);
    }

    fn finalizar(self) -> Vec<Achado> {
        let mut todos: Vec<Achado> = self.mapa.into_values().collect();
        if todos.len() <= MAX_ACHADOS_POR_LAUDO {
            return todos;
        }
        // Mantém os primeiros e agrega o excedente por código em `parte: None`.
        let excedente = todos.split_off(MAX_ACHADOS_POR_LAUDO - Codigo::TODOS.len());
        let mut agregados: BTreeMap<Codigo, Achado> = BTreeMap::new();
        for a in excedente {
            agregados
                .entry(a.codigo)
                .and_modify(|e| {
                    e.quantidade = e.quantidade.saturating_add(a.quantidade);
                    if a.gravidade > e.gravidade {
                        e.gravidade = a.gravidade;
                    }
                })
                .or_insert(Achado { parte: None, ..a });
        }
        todos.extend(agregados.into_values());
        todos.sort_by_key(|a| (a.codigo, a.parte.map(|p| (p.no, p.corpo))));
        todos
    }
}

pub(crate) fn no_esta_oculto(no: &No) -> bool {
    no.extras
        .as_ref()
        .and_then(|e| e.get("skp"))
        .and_then(|s| s.get("visivel"))
        .and_then(Value::as_bool)
        == Some(false)
}

pub(crate) fn determinante_3x3(m: &[f64; 16]) -> f64 {
    m[0] * (m[5] * m[10] - m[9] * m[6]) - m[4] * (m[1] * m[10] - m[9] * m[2])
        + m[8] * (m[1] * m[6] - m[5] * m[2])
}

pub(crate) fn transformar_mm(m: &[f64; 16], p: [f64; 3], mm: f64) -> [f64; 3] {
    let x = m[0] * p[0] + m[4] * p[1] + m[8] * p[2] + m[12];
    let y = m[1] * p[0] + m[5] * p[1] + m[9] * p[2] + m[13];
    let z = m[2] * p[0] + m[6] * p[1] + m[10] * p[2] + m[14];
    [x * mm, y * mm, z * mm]
}

fn ponto_finito(p: [f64; 3]) -> bool {
    p[0].is_finite() && p[1].is_finite() && p[2].is_finite()
}

pub(crate) fn area_triangulo(a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> f64 {
    let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let ac = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    let cx = ab[1] * ac[2] - ab[2] * ac[1];
    let cy = ab[2] * ac[0] - ab[0] * ac[2];
    let cz = ab[0] * ac[1] - ab[1] * ac[0];
    0.5 * (cx * cx + cy * cy + cz * cz).sqrt()
}

/// Caixa P99 (mm, no mundo) da cena, pela mesma regra do exame (o B17 a usa depois das correções,
/// para que a caixa esteja no referencial da cena; o laudo guarda a caixa de antes do B07
/// recentrar). Como em `executar_exame` (cabeçalho do laço de nós e a coleta de vértices):
/// nós ocultos ficam de fora; os vértices são únicos **por nó**; um triângulo com vértice não
/// finito (no arquivo ou no mundo) sai inteiro. Se a regra mudar lá, mude aqui.
pub fn caixa_p99_da_cena(cena: &Cena) -> Option<[f64; 6]> {
    let mm = cena.mm_por_unidade;
    if !(mm.is_finite() && mm > 0.0) {
        return None;
    }
    let (mut xs, mut ys, mut zs) = (Vec::new(), Vec::new(), Vec::new());
    for no in &cena.nos {
        if no_esta_oculto(no) {
            continue;
        }
        let Some(malha) = no.malha.and_then(|i| cena.malhas.get(i)) else {
            continue;
        };
        let mut vistos: HashSet<[u64; 3]> = HashSet::new();
        for tri in &malha.triangulos {
            if tri
                .posicoes
                .iter()
                .any(|p| p.iter().any(|c| !c.is_finite()))
            {
                continue;
            }
            let mundo = tri
                .posicoes
                .map(|p| transformar_mm(&no.matriz_global, p, mm));
            if mundo.iter().any(|&w| !ponto_finito(w)) {
                continue;
            }
            for w in mundo {
                if vistos.insert([w[0].to_bits(), w[1].to_bits(), w[2].to_bits()]) {
                    xs.push(w[0]);
                    ys.push(w[1]);
                    zs.push(w[2]);
                }
            }
        }
    }
    calcular_caixa_p99(&mut xs, &mut ys, &mut zs)
}

fn calcular_caixa_p99(xs: &mut [f64], ys: &mut [f64], zs: &mut [f64]) -> Option<[f64; 6]> {
    let n = xs.len();
    if n == 0 {
        return None;
    }
    xs.sort_unstable_by(f64::total_cmp);
    ys.sort_unstable_by(f64::total_cmp);
    zs.sort_unstable_by(f64::total_cmp);
    let (lo, hi) = if n <= 4 {
        (0, n - 1)
    } else {
        let lo = ((n - 1) as f64 * 0.01).floor() as usize;
        let hi = ((n - 1) as f64 * 0.99).floor() as usize;
        (lo.min(n - 1), hi.max(lo).min(n - 1))
    };
    Some([xs[lo], ys[lo], zs[lo], xs[hi], ys[hi], zs[hi]])
}

fn profundidade_maxima(nos: &[No], raizes: &[usize]) -> usize {
    let mut maxima = 0usize;
    let mut pilha: Vec<(usize, usize)> = raizes.iter().map(|&r| (r, 1)).collect();
    while let Some((idx, prof)) = pilha.pop() {
        maxima = maxima.max(prof);
        if let Some(no) = nos.get(idx) {
            for &filho in &no.filhos {
                pilha.push((filho, prof + 1));
            }
        }
    }
    maxima
}

/// Resultado de B04/B04i para os triângulos (em mm) de um nó:
/// devolve `(triangulos_em_componentes_b04, triangulos_em_componentes_b04i)`.
pub(crate) fn examinar_orientacao(tris: &[[[f64; 3]; 3]], solda_mm: f64) -> (u64, u64) {
    let componentes = componentes_orientacao(tris, solda_mm);
    let mut b04 = 0u64;
    let mut b04i = 0u64;
    for comp in componentes {
        if comp.fechada && (comp.volume_negativo || comp.inconsistente) {
            b04 += comp.triangulos.len() as u64;
        } else if !comp.fechada && comp.inconsistente {
            b04i += comp.triangulos.len() as u64;
        }
    }
    (b04, b04i)
}

pub(crate) struct ComponenteOrientacao {
    pub triangulos: Vec<usize>,
    pub fechada: bool,
    pub volume_negativo: bool,
    pub inconsistente: bool,
}

/// Solda vértices com tolerância `solda_mm`, separa em componentes conexas por aresta
/// compartilhada e analisa fechamento, volume com sinal e consistência de orientação.
pub(crate) fn componentes_orientacao(
    tris: &[[[f64; 3]; 3]],
    solda_mm: f64,
) -> Vec<ComponenteOrientacao> {
    let inv = if solda_mm > 0.0 && solda_mm.is_finite() {
        1.0 / solda_mm
    } else {
        100.0
    };
    let mut mapa_vert: HashMap<(i64, i64, i64), u32> = HashMap::new();
    let mut proximo_id = 0u32;

    let mut tris_soldados: Vec<(usize, [u32; 3])> = Vec::with_capacity(tris.len());
    for (idx, t) in tris.iter().enumerate() {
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
            tris_soldados.push((idx, ids));
        }
    }

    // Mapeia aresta não-direcionada -> lista de (posicao_em_tris_soldados, direcao_canonica).
    let mut arestas: HashMap<(u32, u32), Vec<(usize, bool)>> = HashMap::new();
    for (pos, &(_, ids)) in tris_soldados.iter().enumerate() {
        for (a, b) in [(ids[0], ids[1]), (ids[1], ids[2]), (ids[2], ids[0])] {
            let (chave, direto) = if a < b {
                ((a, b), true)
            } else {
                ((b, a), false)
            };
            arestas.entry(chave).or_default().push((pos, direto));
        }
    }

    // Adjacência por aresta compartilhada.
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); tris_soldados.len()];
    for lista in arestas.values() {
        if lista.len() >= 2 {
            let primeiro = lista[0].0;
            for &(outro, _) in &lista[1..] {
                adj[primeiro].push(outro);
                adj[outro].push(primeiro);
            }
        }
    }

    let mut visitado = vec![false; tris_soldados.len()];
    let mut resultado = Vec::new();
    for inicio in 0..tris_soldados.len() {
        if visitado[inicio] {
            continue;
        }
        visitado[inicio] = true;
        let mut fila = vec![inicio];
        let mut comp_pos = Vec::new();
        while let Some(u) = fila.pop() {
            comp_pos.push(u);
            for &v in &adj[u] {
                if !visitado[v] {
                    visitado[v] = true;
                    fila.push(v);
                }
            }
        }

        let mut arestas_comp: BTreeSet<(u32, u32)> = BTreeSet::new();
        let mut volume6 = 0.0f64;
        let mut triangulos = Vec::with_capacity(comp_pos.len());

        for &pos in &comp_pos {
            let (idx_orig, ids) = tris_soldados[pos];
            triangulos.push(idx_orig);
            for (a, b) in [(ids[0], ids[1]), (ids[1], ids[2]), (ids[2], ids[0])] {
                arestas_comp.insert(if a < b { (a, b) } else { (b, a) });
            }
            let [p0, p1, p2] = tris[idx_orig];
            // dot(p0, cross(p1, p2))
            let cx = p1[1] * p2[2] - p1[2] * p2[1];
            let cy = p1[2] * p2[0] - p1[0] * p2[2];
            let cz = p1[0] * p2[1] - p1[1] * p2[0];
            volume6 += p0[0] * cx + p0[1] * cy + p0[2] * cz;
        }

        let mut fechada = !arestas_comp.is_empty();
        let mut inconsistente = false;
        for chave in arestas_comp {
            let Some(lista) = arestas.get(&chave) else {
                continue;
            };
            if lista.len() != 2 {
                fechada = false;
            }
            if lista.len() == 2 && lista[0].1 == lista[1].1 {
                inconsistente = true;
            }
        }

        resultado.push(ComponenteOrientacao {
            triangulos,
            fechada,
            volume_negativo: volume6 < -1e-6,
            inconsistente,
        });
    }

    resultado
}
