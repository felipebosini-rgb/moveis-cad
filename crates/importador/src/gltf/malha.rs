//! Das primitivas do glTF aos triângulos de cada malha.

use super::acessor::{Componente, Dados, Leitor};
use super::erro::ErroGltf;
use super::json::{PrimitivaJson, Raiz};
use super::{Limites, Malha};
use crate::Acompanhamento;
use crate::candidatas::Triangulo;

/// Modo de desenho da primitiva que vira triângulos.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Modo {
    Triangulos,
    Faixa,
    Leque,
}

/// Lê todas as malhas do arquivo (uma vez cada), respeitando o limite de triângulos.
/// Contagem de valores não finitos encontrados ao ler uma malha glTF.
#[derive(Debug, Default, Clone, Copy)]
pub(super) struct NaoFinitosMalha {
    pub vertices: u64,
    pub uvs: u64,
}

pub(super) fn ler_malhas(
    dados: &Dados<'_>,
    limites: &Limites,
    acomp: &Acompanhamento,
) -> Result<(Vec<Malha>, Vec<NaoFinitosMalha>), ErroGltf> {
    let mut lidos = 0usize;
    let mut malhas = Vec::with_capacity(dados.raiz.meshes.len());
    let mut nao_finitos = Vec::with_capacity(dados.raiz.meshes.len());
    acomp.etapa("Lendo malhas", dados.raiz.meshes.len() as u64);
    for (m, malha) in dados.raiz.meshes.iter().enumerate() {
        if acomp.cancelado() {
            return Err(ErroGltf::Cancelado);
        }
        acomp.avancar(m as u64);
        let mut triangulos = Vec::new();
        let mut nf = NaoFinitosMalha::default();
        for (p, primitiva) in malha.primitives.iter().enumerate() {
            let onde = format!("primitiva {p} da malha {m}");
            ler_primitiva(
                dados,
                primitiva,
                &onde,
                limites,
                &mut lidos,
                &mut triangulos,
                &mut nf,
                acomp,
            )?;
        }
        malhas.push(Malha {
            nome: malha.name.clone(),
            triangulos,
            extras: malha.extras.clone(),
        });
        nao_finitos.push(nf);
    }
    Ok((malhas, nao_finitos))
}

#[allow(clippy::too_many_arguments)]
fn ler_primitiva(
    dados: &Dados<'_>,
    primitiva: &PrimitivaJson,
    onde: &str,
    limites: &Limites,
    lidos: &mut usize,
    saida: &mut Vec<Triangulo>,
    nao_finitos: &mut NaoFinitosMalha,
    acomp: &Acompanhamento,
) -> Result<(), ErroGltf> {
    let modo = match primitiva.mode.unwrap_or(4) {
        0..=3 => return Ok(()), // pontos e linhas não viram triângulos
        4 => Modo::Triangulos,
        5 => Modo::Faixa,
        6 => Modo::Leque,
        outro => {
            return Err(ErroGltf::DadoInvalido {
                onde: onde.to_string(),
                motivo: format!("o modo de desenho {outro} não existe"),
            });
        }
    };
    let Some(&indice_posicao) = primitiva.attributes.get("POSITION") else {
        return Ok(()); // sem posições não há o que desenhar
    };

    // Com KHR_mesh_quantization declarada, POSITION e TEXCOORD podem ser inteiros de 8 ou
    // 16 bits (normalizados ou não); sem ela, só FLOAT (e, para TEXCOORD, u8/u16 normalizado).
    let quantizado = dados.raiz.declara("KHR_mesh_quantization");
    let posicoes = Leitor::abrir(dados, indice_posicao)?;
    let posicao_valida = posicoes.componentes == 3
        && (posicoes.tipo == Componente::F32
            || (quantizado && inteiro_de_8_ou_16_bits(posicoes.tipo)));
    if !posicao_valida {
        let motivo = if quantizado {
            "POSITION deve ser FLOAT VEC3 ou VEC3 de inteiros de 8 ou 16 bits"
        } else {
            "POSITION deve ser FLOAT VEC3"
        };
        return Err(acessor_invalido(indice_posicao, motivo));
    }
    // UVs só servem para o veio da textura: só entram quando o material da primitiva
    // tem textura de cor base, do `TEXCOORD_n` pedido por ela, e sem transformação que
    // mude a direção de U.
    let uvs = match uv_da_primitiva(dados.raiz, primitiva) {
        Some(indice) => Some(abrir_uvs(dados, indice, posicoes.contagem, quantizado)?),
        None => None,
    };
    // Versão limpa: a primitiva marcada em `extras.axiordos.uv_sem_veio` tem UVs que não
    // servem para o veio (pintura herdada). Sem a marca, as UVs servem (`uv_para_veio = true`).
    let uv_sem_veio = primitiva
        .extras
        .as_ref()
        .and_then(|e| e.get("axiordos"))
        .and_then(|a| a.get("uv_sem_veio"))
        .and_then(|v| v.as_bool())
        == Some(true);
    let indices = match primitiva.indices {
        Some(indice) => {
            let leitor = Leitor::abrir(dados, indice)?;
            let tipo_valido = matches!(
                leitor.tipo,
                Componente::U8 | Componente::U16 | Componente::U32
            );
            if leitor.normalizado {
                return Err(acessor_invalido(
                    indice,
                    "índices não podem ser normalizados",
                ));
            }
            if leitor.componentes != 1 || !tipo_valido {
                return Err(acessor_invalido(
                    indice,
                    "os índices devem ser SCALAR de u8, u16 ou u32",
                ));
            }
            Some(leitor)
        }
        None => None,
    };

    let vertices = indices.as_ref().map_or(posicoes.contagem, |i| i.contagem);
    let quantos = match modo {
        Modo::Triangulos => vertices / 3,
        Modo::Faixa | Modo::Leque => vertices.saturating_sub(2),
    };
    // Confere o limite antes de gerar qualquer triângulo: a contagem pode ser enorme
    // (acessores esparsos sem bufferView não têm bytes que a limitem).
    let total = lidos.saturating_add(quantos);
    if total > limites.max_triangulos_lidos {
        return Err(ErroGltf::LimiteExcedido {
            limite: "o número de triângulos lidos",
            valor: total as u64,
            maximo: limites.max_triangulos_lidos as u64,
        });
    }
    *lidos = total;

    let vertice = |k: usize| -> Result<usize, ErroGltf> {
        let indice = match &indices {
            Some(leitor) => leitor.ler(k)?[0] as usize,
            None => k,
        };
        if indice >= posicoes.contagem {
            return Err(ErroGltf::IndiceForaDoIntervalo {
                o_que: "vértice",
                indice,
                total: posicoes.contagem,
            });
        }
        Ok(indice)
    };
    let ponto = |v: usize| -> Result<[f64; 3], ErroGltf> {
        let p = posicoes.ler(v)?;
        Ok([p[0], p[1], p[2]])
    };

    for i in 0..quantos {
        if i & 4095 == 0 && acomp.cancelado() {
            return Err(ErroGltf::Cancelado);
        }
        // Posição (na lista de vértices) dos três cantos do triângulo `i`.
        let cantos = match modo {
            Modo::Triangulos => [3 * i, 3 * i + 1, 3 * i + 2],
            // Na faixa, os triângulos ímpares invertem os dois últimos vértices
            // para manter o sentido.
            Modo::Faixa if i % 2 == 0 => [i, i + 1, i + 2],
            Modo::Faixa => [i, i + 2, i + 1],
            Modo::Leque => [0, i + 1, i + 2],
        };
        let v = [
            vertice(cantos[0])?,
            vertice(cantos[1])?,
            vertice(cantos[2])?,
        ];
        let uvs_do_triangulo = match &uvs {
            Some(leitor) => {
                let uv = |k: usize| -> Result<[f64; 2], ErroGltf> {
                    let e = leitor.ler(v[k])?;
                    Ok([e[0], e[1]])
                };
                Some([uv(0)?, uv(1)?, uv(2)?])
            }
            None => None,
        };
        let posicoes_tri = [ponto(v[0])?, ponto(v[1])?, ponto(v[2])?];
        for pt in &posicoes_tri {
            if pt.iter().any(|c| !c.is_finite()) {
                nao_finitos.vertices += 1;
            }
        }
        if let Some(uvs_tri) = &uvs_do_triangulo {
            for uv in uvs_tri {
                if uv.iter().any(|c| !c.is_finite()) {
                    nao_finitos.uvs += 1;
                }
            }
        }
        saida.push(Triangulo {
            posicoes: posicoes_tri,
            uvs: uvs_do_triangulo,
            uv_para_veio: !uv_sem_veio,
            material: primitiva.material,
        });
    }
    Ok(())
}

fn acessor_invalido(acessor: usize, motivo: &str) -> ErroGltf {
    ErroGltf::AcessorInvalido {
        acessor,
        motivo: motivo.to_string(),
    }
}

/// É inteiro de 8 ou 16 bits (os tipos que KHR_mesh_quantization admite para POSITION e
/// TEXCOORD).
fn inteiro_de_8_ou_16_bits(tipo: Componente) -> bool {
    matches!(
        tipo,
        Componente::I8 | Componente::U8 | Componente::I16 | Componente::U16
    )
}

/// O acessor das UVs que o veio da primitiva usa: o `TEXCOORD_n` pedido pela textura de cor
/// base do material, quando as UVs dessa textura são confiáveis (ver `uvs_sao_confiaveis`).
fn uv_da_primitiva(raiz: &Raiz, primitiva: &PrimitivaJson) -> Option<usize> {
    let material = primitiva.material.and_then(|m| raiz.materials.get(m))?;
    if let Some(textura) = material
        .pbr_metallic_roughness
        .as_ref()
        .and_then(|p| p.base_color_texture.as_ref())
        .filter(|t| t.uvs_sao_confiaveis())
    {
        return primitiva
            .attributes
            .get(&format!("TEXCOORD_{}", textura.tex_coord))
            .copied();
    }
    // Versão limpa: material que tinha textura sem bytes (`extras.axiordos.textura_ausente`)
    // preserva `TEXCOORD_0` para que o veio das chapas continue detectável na releitura.
    if material
        .extras
        .as_ref()
        .and_then(|e| e.get("axiordos"))
        .and_then(|a| a.get("textura_ausente"))
        .is_some()
    {
        return primitiva.attributes.get("TEXCOORD_0").copied();
    }
    None
}

/// Por bufferView (na ordem do arquivo), se algum acessor que o leitor abre o usa: dado,
/// índices, UVs do veio ou os bufferViews de um acessor esparso. Só esses são descomprimidos
/// (ver `meshopt`). Acompanha `ler_primitiva`: primitivas de pontos e linhas não abrem nada.
pub(super) fn visoes_lidas(raiz: &Raiz) -> Vec<bool> {
    let mut lidas = vec![false; raiz.buffer_views.len()];
    for malha in &raiz.meshes {
        for primitiva in &malha.primitives {
            if matches!(primitiva.mode, Some(0..=3)) {
                continue;
            }
            let Some(&posicao) = primitiva.attributes.get("POSITION") else {
                continue;
            };
            marcar_acessor(raiz, posicao, &mut lidas);
            if let Some(uvs) = uv_da_primitiva(raiz, primitiva) {
                marcar_acessor(raiz, uvs, &mut lidas);
            }
            if let Some(indices) = primitiva.indices {
                marcar_acessor(raiz, indices, &mut lidas);
            }
        }
    }
    lidas
}

fn marcar_acessor(raiz: &Raiz, indice: usize, lidas: &mut [bool]) {
    let Some(acessor) = raiz.accessors.get(indice) else {
        return;
    };
    let mut marcar = |visao: usize| {
        if let Some(lida) = lidas.get_mut(visao) {
            *lida = true;
        }
    };
    if let Some(visao) = acessor.buffer_view {
        marcar(visao);
    }
    if let Some(esparso) = &acessor.sparse {
        marcar(esparso.indices.buffer_view);
        marcar(esparso.values.buffer_view);
    }
}

/// Abre `TEXCOORD_0`: FLOAT VEC2, ou u8/u16 normalizado VEC2, com um elemento por vértice.
/// Com KHR_mesh_quantization (`quantizado`), também inteiros de 8 ou 16 bits, normalizados
/// ou não.
fn abrir_uvs<'a>(
    dados: &Dados<'a>,
    indice: usize,
    vertices: usize,
    quantizado: bool,
) -> Result<Leitor<'a>, ErroGltf> {
    let leitor = Leitor::abrir(dados, indice)?;
    let formato_valido = leitor.componentes == 2
        && match leitor.tipo {
            Componente::F32 => true,
            Componente::U8 | Componente::U16 => leitor.normalizado || quantizado,
            Componente::I8 | Componente::I16 => quantizado,
            _ => false,
        };
    if !formato_valido {
        let motivo = if quantizado {
            "as coordenadas de textura devem ser FLOAT VEC2 ou inteiros de 8 ou 16 bits VEC2"
        } else {
            "as coordenadas de textura devem ser FLOAT VEC2 ou u8/u16 VEC2 normalizado"
        };
        return Err(acessor_invalido(indice, motivo));
    }
    if leitor.contagem != vertices {
        return Err(acessor_invalido(
            indice,
            &format!(
                "as coordenadas de textura têm {} elementos, mas POSITION tem {vertices}",
                leitor.contagem
            ),
        ));
    }
    Ok(leitor)
}
