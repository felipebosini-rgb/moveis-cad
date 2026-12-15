//! Leitura de arquivos glTF 2.0: binários (`.glb`) e em JSON com pasta (`.gltf`).
//!
//! [`ler_glb`] (`.glb` sem arquivos externos), [`ler_glb_com_recursos`] (`.glb` com
//! buffers externos) e [`ler_gltf`] (`.gltf`) recebem os bytes de um arquivo e devolvem
//! uma [`Cena`] (o tipo comum a todos os formatos, veja [`crate::cena`]): a árvore de
//! nós (com as matrizes local e global), as malhas de triângulos, os materiais, as
//! texturas e, para cada nó com malha, a medição de chapa
//! ([`crate::candidatas::Candidata`]) feita por [`crate::candidatas::medir`]: no nó,
//! quando a malha é um corpo só; em [`crate::cena::No::corpos`], quando tem mais de um
//! corpo solto. Quem tem só o caminho do arquivo usa [`crate::ler_arquivo`], que
//! detecta o formato e escolhe a função certa.
//!
//! # O que é lido
//!
//! - Contêiner GLB (magic `glTF`, versão 2, bloco JSON e bloco BIN opcional).
//! - Contêiner `.gltf`: JSON puro (com BOM opcional), por [`ler_gltf`].
//! - Buffer 0 sem `uri` num `.glb` (o bloco BIN). Buffers com `uri` são resolvidos por
//!   [`ler_gltf`] e [`ler_glb_com_recursos`]: `data:` com base64 ou caminho relativo
//!   (com `%XX` decodificado) lido por [`crate::recursos::Recursos`]. [`ler_glb`], que
//!   não tem de onde ler, dá [`ErroGltf::BufferExternoNaoSuportado`].
//! - Buffer sem `uri` no `.gltf` dá [`ErroGltf::BufferSemDados`]; buffer externo menor
//!   que o `byteLength` dá erro e maior é aceito (só o `byteLength` é usado).
//! - Acessores com `byteOffset`, `byteStride`, `normalized` e acessores esparsos
//!   (inclusive sem `bufferView`, que parte de zeros).
//! - Primitivas de triângulos (modo 4), faixa (5) e leque (6). Pontos e linhas
//!   (0 a 3) e primitivas sem `POSITION` são ignorados, assim como câmeras e animações.
//! - Compressão e quantização (veja a seção seguinte): `EXT_meshopt_compression` e
//!   `KHR_mesh_quantization`.
//! - Nós com `matrix` (afim: última linha (0, 0, 0, 1)) ou `translation`/`rotation`/
//!   `scale` (composição T·R·S).
//! - UVs: só para triângulos cujo material tem textura de cor base, do `TEXCOORD_n`
//!   que a textura pede (`texCoord`, padrão 0). Veja [`Malha::triangulos`]. São entregues
//!   como estão no arquivo (a origem da textura é em cima, a convenção da cena).
//! - Imagens das texturas (PNG ou JPEG): embutidas (`bufferView` ou `data:`) ou externas,
//!   lidas por `recursos` (com o orçamento de bytes do arquivo). Veja [`Textura::bytes`].
//!
//! # Compressão e quantização
//!
//! - `EXT_meshopt_compression`: os bufferViews comprimidos que os acessores lidos usam são
//!   descomprimidos antes da leitura, pelo decodificador próprio em Rust puro (sem C e sem
//!   dependência no núcleo): codec de vértices versão 0 (`0xa0`), triângulos (`0xe1`),
//!   sequência de índices (`0xd1`) e os filtros `OCTAHEDRAL`, `QUATERNION` e `EXPONENTIAL`,
//!   conforme o Apêndice A e o Apêndice B da especificação. Cabeçalhos fora da especificação
//!   (por exemplo `0xa1`) são recusados. O bufferView é lido do próprio buffer (o "reserva",
//!   com os dados já descomprimidos) quando a extensão não é obrigatória e esse buffer tem
//!   dados; um buffer marcado `fallback: true` não é lido. Senão é descomprimido, e o buffer
//!   da extensão precisa ter dados (`uri` ou o BIN do `.glb`). Erro do decodificador,
//!   layout inconsistente ou modo/filtro desconhecido dão [`ErroGltf::DadoInvalido`]; nunca
//!   pânico.
//! - `KHR_mesh_quantization`: POSITION (VEC3) e TEXCOORD_n (VEC2) podem ser inteiros de 8 ou
//!   16 bits. Com `normalized`, valem `max(c/127, -1)`, `c/255`, `max(c/32767, -1)` ou
//!   `c/65535`; sem `normalized`, o próprio inteiro (a escala de dequantização costuma vir
//!   no nó, que já é aplicado). Sem a extensão declarada, inteiros em POSITION e TEXCOORD
//!   continuam recusados. Os NORMAL não são lidos pela medição, então não são conferidos.
//!
//! # O que é recusado
//!
//! Recursos que, se fossem ignorados, fariam a medição sair errada dão erro
//! ([`ErroGltf::RecursoNaoSuportado`]) em vez de um resultado enganoso: nó com `skin`;
//! malha com alvos de morfologia (morph targets) quando algum peso padrão
//! (`mesh.weights` ou `node.weights`) é diferente de zero (com pesos zero ou sem
//! pesos a geometria não muda e a leitura segue); nó com `EXT_mesh_gpu_instancing`.
//! Só os nós da cena padrão são verificados. Matriz que não é afim, raiz da cena que é
//! filha de outro nó e índice de triângulo `normalized` também dão erro. Draco obrigatório
//! (`extensionsRequired`) dá [`ErroGltf::DracoNaoSuportado`] ("exporte sem Draco (ou com
//! meshopt)"). O nome antigo `MESHOPT_compression` num bufferView dá
//! [`ErroGltf::RecursoNaoSuportado`]: exporte com `EXT_meshopt_compression`.
//!
//! # Unidades e convenções
//!
//! O glTF é sempre em metros ([`Cena::mm_por_unidade`] vale 1000 e o eixo para cima é
//! Y). As matrizes ([`No::matriz_local`], [`No::matriz_global`]) e os triângulos das
//! malhas ficam nas unidades do arquivo, em ordem coluna-maior. A medição da candidata
//! é feita em milímetros, depois de aplicar a matriz global.
//!
//! # Segurança contra arquivos corrompidos
//!
//! A leitura não entra em pânico, recursão infinita ou laço infinito por causa dos
//! bytes recebidos: todo deslocamento e tamanho é calculado com aritmética conferida,
//! o intervalo de bytes de cada acessor é conferido antes de qualquer alocação, a
//! árvore de nós é percorrida sem recursão, e os [`Limites`] cortam arquivos
//! grandes demais. A memória usada é limitada pelos [`Limites`] e pelo tamanho do
//! arquivo (acessores sem `bufferView` são cobrados de um orçamento igual ao tamanho
//! do arquivo); veja o teto aproximado na documentação de [`Limites`]. Uma extensão que o arquivo declare como obrigatória
//! (`extensionsRequired`) e que ainda não seja suportada faz a leitura falhar, em vez de
//! devolver geometria errada. Só `EXT_meshopt_compression` e `KHR_mesh_quantization` são
//! suportadas como obrigatórias.
//!
//! # Decisões
//!
//! - O comprimento total do cabeçalho GLB precisa ser igual ao tamanho dos bytes.
//! - `matrix` tem prioridade sobre `translation`/`rotation`/`scale` se ambos existirem.
//! - Os índices de todo o arquivo (nós, malhas, materiais, texturas, cenas) são
//!   conferidos, mesmo os de itens fora da cena padrão. Já os acessores só são
//!   conferidos se a malha é lida (malhas com só pontos/linhas não são).
//! - `Cena::nos` está em pré-ordem (pai antes dos filhos, filhos na ordem do arquivo).
//! - Uma malha é lida uma vez por malha do arquivo, e não por nó; as medições é que
//!   são feitas por nó (cada um com a sua matriz global).
//! - Em `EXT_meshopt_compression`, o byteOffset/byteLength do bufferView core só localizam
//!   o reserva: o bufferView descomprimido começa no primeiro elemento, e os seus bytes são
//!   `count × byteStride` (que precisa bater com o byteLength do bufferView). Antes de
//!   alocar, confere-se que os dados comprimidos podem produzir esse tamanho, e só então ele
//!   é cobrado do orçamento. Descomprimem-se só os bufferViews que os acessores lidos usam:
//!   um bufferView comprimido de animação, por exemplo, não é lido nem decodificado.
//! - `KHR_mesh_quantization` declarada só em `extensionsUsed` (sem `extensionsRequired`) é
//!   aceita de propósito: o leitor entende a extensão, então a declaração obrigatória é só
//!   uma exigência de quem produz o arquivo para leitores que não a entendem.
//! - O nome antigo `MESHOPT_compression` não é suportado (erro claro), em vez de ser lido
//!   como o nome novo.

mod acessor;
mod buffers;
mod cena;
mod erro;
mod glb;
mod json;
mod malha;
mod meshopt;
mod uri;

pub use crate::cena::{Cena, Limites, Malha, Material, No, Opcoes, ProblemaHierarquia};
pub use erro::ErroGltf;

use crate::Acompanhamento;
use crate::cena::{CodigoDeOcorrencia, Ocorrencia, ordenar_ocorrencias};
use crate::cena::{Eixo, Formato, Textura};
use crate::recursos::Recursos;
use std::sync::Arc;
use uri::{Endereco, interpretar};

/// O glTF é sempre em metros; a medição é em milímetros.
const MM_POR_METRO: f64 = 1000.0;

/// Lê um arquivo `.glb` (glTF 2.0 binário) a partir dos seus bytes.
///
/// Devolve a cena padrão do arquivo com a medição de chapa de cada nó com malha
/// (ver [`No::candidata`]). Para bytes corrompidos o resultado é um [`ErroGltf`], não um
/// pânico. A memória usada fica limitada pelos [`Limites`] e pelo tamanho do arquivo
/// (veja o teto aproximado na documentação de [`Limites`]); quem lê arquivo não
/// confiável deve apertar os limites.
pub fn ler_glb(bytes: &[u8], opcoes: &Opcoes) -> Result<Cena, ErroGltf> {
    ler_glb_interno(bytes, None, opcoes, &Acompanhamento::default())
}

/// O que as duas portas de entrada têm em comum: o arquivo principal já foi aberto.
struct Entrada<'a> {
    formato: Formato,
    /// O texto JSON (sem BOM nem NUL de preenchimento).
    json: &'a [u8],
    /// O bloco BIN do `.glb`, se houver.
    bin: Option<&'a [u8]>,
    /// Tamanho do arquivo principal inteiro, em bytes.
    tamanho_principal: usize,
    /// De onde vêm os buffers com `uri`; `None` recusa buffer externo (`ler_glb`).
    recursos: Option<&'a dyn Recursos>,
}

fn conferir_tamanho(bytes: &[u8], limites: &Limites) -> Result<(), ErroGltf> {
    if bytes.len() > limites.tamanho_max_bytes {
        return Err(ErroGltf::LimiteExcedido {
            limite: "o tamanho do arquivo, em bytes,",
            valor: bytes.len() as u64,
            maximo: limites.tamanho_max_bytes as u64,
        });
    }
    Ok(())
}

fn ler_glb_interno(
    bytes: &[u8],
    recursos: Option<&dyn Recursos>,
    opcoes: &Opcoes,
    acomp: &Acompanhamento,
) -> Result<Cena, ErroGltf> {
    if acomp.cancelado() {
        return Err(ErroGltf::Cancelado);
    }
    conferir_tamanho(bytes, &opcoes.limites)?;
    let glb = glb::separar(bytes)?;
    // Alguns exportadores preenchem o bloco JSON com NUL (e não com espaços).
    let mut texto = glb.json;
    while let [resto @ .., 0] = texto {
        texto = resto;
    }
    ler_cena(
        Entrada {
            formato: Formato::Glb,
            json: texto,
            bin: glb.bin,
            tamanho_principal: bytes.len(),
            recursos,
        },
        opcoes,
        acomp,
    )
}

fn ler_cena(
    entrada: Entrada<'_>,
    opcoes: &Opcoes,
    acomp: &Acompanhamento,
) -> Result<Cena, ErroGltf> {
    if acomp.cancelado() {
        return Err(ErroGltf::Cancelado);
    }
    acomp.etapa("Lendo o arquivo", 0);
    let limites = &opcoes.limites;
    let raiz: json::Raiz =
        serde_json::from_slice(entrada.json).map_err(|e| ErroGltf::JsonInvalido(e.to_string()))?;
    if acomp.cancelado() {
        return Err(ErroGltf::Cancelado);
    }

    for extensao in &raiz.extensions_required {
        match extensao.as_str() {
            "EXT_meshopt_compression" | "KHR_mesh_quantization" => {}
            "KHR_draco_mesh_compression" => return Err(ErroGltf::DracoNaoSuportado),
            outra => return Err(ErroGltf::ExtensaoObrigatoriaNaoSuportada(outra.to_string())),
        }
    }
    // Um buffer `fallback` com `uri` não é lido pelo leitor (ver `buffers::carregar`), então
    // não conta como externo não suportado.
    if entrada.recursos.is_none()
        && let Some(buffer) = raiz
            .buffers
            .iter()
            .position(|b| b.uri.is_some() && !b.e_reserva_de_fallback())
    {
        return Err(ErroGltf::BufferExternoNaoSuportado { buffer });
    }
    if raiz.nodes.len() > limites.max_nos {
        return Err(ErroGltf::LimiteExcedido {
            limite: "o número de nós",
            valor: raiz.nodes.len() as u64,
            maximo: limites.max_nos as u64,
        });
    }
    validar_indices(&raiz)?;

    // Buffers com `uri` (data: ou arquivo externo); os demais são o bloco BIN (só o
    // buffer 0 do `.glb`) ou ficam sem dados.
    // O teto dos dados descomprimidos dos bufferViews comprimidos é calculado sobre os
    // bytes do arquivo (principal e externos lidos), ver `meshopt::orcamento`.
    let (externos, bytes_externos) = match entrada.recursos {
        Some(recursos) => buffers::carregar(
            &raiz.buffers,
            recursos,
            entrada.tamanho_principal,
            limites.tamanho_max_bytes,
        )?,
        None => (vec![None; raiz.buffers.len()], 0),
    };
    let orcamento = meshopt::orcamento(
        limites.tamanho_max_bytes,
        entrada.tamanho_principal + bytes_externos,
    );
    let buffers: Vec<Option<&[u8]>> = externos
        .iter()
        .enumerate()
        .map(|(i, externo)| match externo {
            Some(bytes) => Some(bytes.as_slice()),
            None if i == 0
                && raiz.buffers[0].uri.is_none()
                && !raiz.buffers[0].e_reserva_de_fallback() =>
            {
                entrada.bin
            }
            None => None,
        })
        .collect();
    let lidas = malha::visoes_lidas(&raiz);
    if acomp.cancelado() {
        return Err(ErroGltf::Cancelado);
    }
    let descomprimidas = meshopt::descomprimir(&raiz, &buffers, orcamento, limites, &lidas)?;
    if acomp.cancelado() {
        return Err(ErroGltf::Cancelado);
    }
    // As imagens das texturas: as embutidas (`data:` e `bufferView`) e as externas, pedidas a
    // `recursos` com o que sobra do orçamento de bytes do arquivo.
    let mut avisos = Vec::new();
    let mut ocorrencias = Vec::new();
    let mut orcamento_imagens = limites
        .tamanho_max_bytes
        .saturating_sub(entrada.tamanho_principal + bytes_externos);
    let imagens = imagens_do_arquivo(
        &raiz,
        &buffers,
        entrada.recursos,
        &mut orcamento_imagens,
        &mut avisos,
        &mut ocorrencias,
        acomp,
    )?;

    let dados = acessor::Dados {
        raiz: &raiz,
        buffers,
        descomprimidas: &descomprimidas,
        limite_esparso: limites.max_triangulos_lidos,
        usado_esparso: std::cell::Cell::new(0),
        limite_zeros: entrada.tamanho_principal,
        usado_zeros: std::cell::Cell::new(0),
    };
    let (malhas, nao_finitos_malhas) = malha::ler_malhas(&dados, limites, acomp)?;
    if acomp.cancelado() {
        return Err(ErroGltf::Cancelado);
    }
    let (mut nos, raizes) = cena::percorrer(&raiz, &mut avisos, &mut ocorrencias)?;

    // Registra vértices/UVs não finitos por nó que usa a malha (ou `no: None` se a malha não for usada).
    let mut malha_usada = vec![false; malhas.len()];
    for (idx_no, no) in nos.iter().enumerate() {
        if let Some(m) = no.malha {
            if let Some(usada) = malha_usada.get_mut(m) {
                *usada = true;
            }
            if let Some(nf) = nao_finitos_malhas.get(m) {
                if nf.vertices > 0 {
                    ocorrencias.push(Ocorrencia {
                        codigo: CodigoDeOcorrencia::VerticeNaoFinito,
                        no: Some(idx_no),
                        quantidade: nf.vertices,
                        dados: None,
                    });
                }
                if nf.uvs > 0 {
                    ocorrencias.push(Ocorrencia {
                        codigo: CodigoDeOcorrencia::UvNaoFinita,
                        no: Some(idx_no),
                        quantidade: nf.uvs,
                        dados: None,
                    });
                }
            }
        }
    }
    for (m, nf) in nao_finitos_malhas.iter().enumerate() {
        if !malha_usada[m] {
            if nf.vertices > 0 {
                ocorrencias.push(Ocorrencia {
                    codigo: CodigoDeOcorrencia::VerticeNaoFinito,
                    no: None,
                    quantidade: nf.vertices,
                    dados: None,
                });
            }
            if nf.uvs > 0 {
                ocorrencias.push(Ocorrencia {
                    codigo: CodigoDeOcorrencia::UvNaoFinita,
                    no: None,
                    quantidade: nf.uvs,
                    dados: None,
                });
            }
        }
    }

    // Luzes embutidas (`KHR_lights_punctual`): lê só para registrar, nunca vira luz na cena.
    let eixo_para_cima = eixo_para_cima_do_gltf(&raiz);
    registrar_luzes_gltf(&raiz, &nos, eixo_para_cima, &mut ocorrencias);
    let medicao_incompleta =
        crate::cena::medir_nos(&mut nos, &malhas, MM_POR_METRO, opcoes, acomp)?;

    let mut materiais = Vec::with_capacity(raiz.materials.len());
    for (i, mat_json) in raiz.materials.iter().enumerate() {
        let mat = material_de(mat_json);
        if mat.opacidade < 0.99 {
            ocorrencias.push(Ocorrencia {
                codigo: CodigoDeOcorrencia::TransparenciaNoMaterial,
                no: None,
                quantidade: 1,
                dados: Some(serde_json::json!({
                    "material": i,
                    "opacidade": mat.opacidade,
                })),
            });
        }
        if let Some(ef) = mat_json.emissive_factor
            && ef.iter().any(|&c| c.is_finite() && c > 0.0)
        {
            ocorrencias.push(Ocorrencia {
                codigo: CodigoDeOcorrencia::EmissaoNoMaterial,
                no: None,
                quantidade: 1,
                dados: Some(serde_json::json!({
                    "material": i,
                    "emissao": ef,
                })),
            });
        }
        materiais.push(mat);
    }

    let mut texturas: Vec<Textura> = raiz
        .textures
        .iter()
        .map(|t| textura_de(t, &raiz, &imagens))
        .collect();
    crate::imagens::validar(&mut texturas, &mut avisos, &mut ocorrencias);

    // Restaura referência a textura sem bytes (ex.: OBJ com `map_Kd` cuja imagem não estava
    // presente) gravada em `material.extras.axiordos.textura_ausente` pela versão limpa.
    for mat in &mut materiais {
        if mat.textura_cor_base.is_none()
            && let Some(nome_ausente) = mat
                .extras
                .as_ref()
                .and_then(|e| e.get("axiordos"))
                .and_then(|a| a.get("textura_ausente"))
                .and_then(serde_json::Value::as_str)
        {
            let idx = texturas.len();
            texturas.push(Textura {
                nome: (!nome_ausente.is_empty()).then(|| nome_ausente.to_owned()),
                arquivo: None,
                bytes: None,
            });
            mat.textura_cor_base = Some(idx);
        }
    }

    ordenar_ocorrencias(&mut ocorrencias);

    let (gerador, extras) = match raiz.asset {
        Some(asset) => (asset.generator, asset.extras),
        None => (None, None),
    };
    Ok(Cena {
        formato: entrada.formato,
        nos,
        raizes,
        malhas,
        materiais,
        texturas,
        mm_por_unidade: MM_POR_METRO,
        unidade_informada: true,
        eixo_para_cima,
        avisos,
        ocorrencias,
        gerador,
        extras,
        medicao_incompleta,
    })
}

/// Lê um arquivo `.gltf` (glTF 2.0 em JSON) a partir dos seus bytes, pedindo os buffers
/// e imagens externos a `recursos`.
///
/// O JSON pode começar com BOM UTF-8. Cada buffer tem uma `uri`: `data:` com base64 ou
/// caminho relativo (com `%XX` decodificado), pedido a `recursos`; esquemas como
/// `http:` e `file:` dão [`ErroGltf::UriInvalida`]. A soma do tamanho do arquivo com
/// os arquivos externos não passa de [`Limites::tamanho_max_bytes`]. Um buffer sem
/// `uri` dá [`ErroGltf::BufferSemDados`] (o `.gltf` não tem bloco BIN).
pub fn ler_gltf(bytes: &[u8], recursos: &dyn Recursos, opcoes: &Opcoes) -> Result<Cena, ErroGltf> {
    ler_gltf_acompanhado(bytes, recursos, opcoes, &Acompanhamento::default())
}

/// Como [`ler_gltf`], com cancelamento e progresso de `acomp` (veja [`crate::Acompanhamento`]).
pub fn ler_gltf_acompanhado(
    bytes: &[u8],
    recursos: &dyn Recursos,
    opcoes: &Opcoes,
    acomp: &Acompanhamento,
) -> Result<Cena, ErroGltf> {
    if acomp.cancelado() {
        return Err(ErroGltf::Cancelado);
    }
    conferir_tamanho(bytes, &opcoes.limites)?;
    let texto = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    ler_cena(
        Entrada {
            formato: Formato::Gltf,
            json: texto,
            bin: None,
            tamanho_principal: bytes.len(),
            recursos: Some(recursos),
        },
        opcoes,
        acomp,
    )
}

/// Lê um arquivo `.glb` como [`ler_glb`], mas resolvendo buffers com `uri` (`data:` ou
/// arquivo externo, como em [`ler_gltf`]) por `recursos`. O buffer 0 sem `uri` continua
/// sendo o bloco BIN do `.glb`.
pub fn ler_glb_com_recursos(
    bytes: &[u8],
    recursos: &dyn Recursos,
    opcoes: &Opcoes,
) -> Result<Cena, ErroGltf> {
    ler_glb_com_recursos_acompanhado(bytes, recursos, opcoes, &Acompanhamento::default())
}

/// Como [`ler_glb_com_recursos`], com cancelamento e progresso de `acomp`.
pub fn ler_glb_com_recursos_acompanhado(
    bytes: &[u8],
    recursos: &dyn Recursos,
    opcoes: &Opcoes,
    acomp: &Acompanhamento,
) -> Result<Cena, ErroGltf> {
    ler_glb_interno(bytes, Some(recursos), opcoes, acomp)
}

/// Confere os índices que não são de nós: malhas -> materiais e materiais -> texturas.
fn validar_indices(raiz: &json::Raiz) -> Result<(), ErroGltf> {
    for primitiva in raiz.meshes.iter().flat_map(|m| &m.primitives) {
        if let Some(m) = primitiva.material.filter(|m| *m >= raiz.materials.len()) {
            return Err(ErroGltf::IndiceForaDoIntervalo {
                o_que: "material",
                indice: m,
                total: raiz.materials.len(),
            });
        }
    }
    for material in &raiz.materials {
        let textura = material
            .pbr_metallic_roughness
            .as_ref()
            .and_then(|p| p.base_color_texture.as_ref())
            .map(|t| t.index);
        if let Some(t) = textura.filter(|t| *t >= raiz.textures.len()) {
            return Err(ErroGltf::IndiceForaDoIntervalo {
                o_que: "textura",
                indice: t,
                total: raiz.textures.len(),
            });
        }
    }
    cena::validar_indices(raiz)
}

/// Linear para sRGB (IEC 61966-2-1). Valores fora de 0..1 ou não finitos são preservados
/// para que a inspeção (B09) possa detectá-los e corrigi-los explicitamente.
fn srgb(linear: f64) -> f64 {
    if !linear.is_finite() || !(0.0..=1.0).contains(&linear) {
        return linear;
    }
    if linear <= 0.003_130_8 {
        linear * 12.92
    } else {
        1.055 * linear.powf(1.0 / 2.4) - 0.055
    }
}

/// A textura do glTF: o nome é o da textura ou, na falta, o da imagem; o arquivo é a
/// `uri` da imagem, se não for um `data:` (imagem embutida) nem faltar; os bytes são os da
/// imagem (veja [`imagens_do_arquivo`]).
fn textura_de(
    textura: &json::TexturaJson,
    raiz: &json::Raiz,
    imagens: &[Option<Arc<[u8]>>],
) -> Textura {
    let indice = textura.source.filter(|&i| i < raiz.images.len());
    let imagem = indice.map(|i| &raiz.images[i]);
    Textura {
        nome: textura
            .name
            .clone()
            .or_else(|| imagem.and_then(|i| i.name.clone())),
        arquivo: imagem
            .and_then(|i| i.uri.as_deref())
            .filter(|uri| {
                !uri.trim_start()
                    .get(..5)
                    .is_some_and(|c| c.eq_ignore_ascii_case("data:"))
            })
            .map(str::to_string),
        bytes: indice.and_then(|i| imagens.get(i)?.clone()),
    }
}

/// As imagens das texturas do glTF, por índice de imagem (só as que alguma textura usa; as
/// demais ficam `None`): a `data:` (já decodificada da `uri`), a do `bufferView` (um trecho do
/// buffer já lido) ou a externa, pedida a `recursos`. Sem `recursos` (`ler_glb`) a externa não é
/// lida, com aviso. Falha vira aviso e `None`.
fn imagens_do_arquivo(
    raiz: &json::Raiz,
    buffers: &[Option<&[u8]>],
    recursos: Option<&dyn Recursos>,
    orcamento: &mut usize,
    avisos: &mut Vec<String>,
    ocorrencias: &mut Vec<Ocorrencia>,
    acomp: &Acompanhamento,
) -> Result<Vec<Option<Arc<[u8]>>>, ErroGltf> {
    let mut usadas = vec![false; raiz.images.len()];
    for i in raiz.textures.iter().filter_map(|t| t.source) {
        if let Some(u) = usadas.get_mut(i) {
            *u = true;
        }
    }
    let mut cota = crate::imagens::Cota::nova(orcamento);
    let mut saida = Vec::with_capacity(raiz.images.len());
    for (imagem, usada) in raiz.images.iter().zip(usadas) {
        if acomp.cancelado() {
            return Err(ErroGltf::Cancelado);
        }
        if !usada {
            saida.push(None);
            continue;
        }
        let nome = imagem
            .name
            .clone()
            .unwrap_or_else(|| "sem nome".to_string());
        if let Some(visao) = imagem.buffer_view {
            let bytes = bytes_do_bufferview(raiz, visao, buffers);
            if bytes.is_none() {
                avisos.push(format!(
                    "A imagem embutida \"{nome}\" não pôde ser lida (o trecho do buffer é inválido ou está comprimido); o material fica só com a cor."
                ));
                ocorrencias.push(Ocorrencia {
                    codigo: CodigoDeOcorrencia::TexturaNaoDecodifica,
                    no: None,
                    quantidade: 1,
                    dados: None,
                });
            }
            saida.push(bytes);
            continue;
        }
        let Some(uri) = imagem.uri.as_deref() else {
            saida.push(None);
            continue;
        };
        let bytes = match interpretar(uri) {
            Ok(Endereco::Embutido(bytes)) => Some(Arc::from(bytes)),
            Ok(Endereco::Caminho(arquivo)) => match recursos {
                Some(recursos) => cota.ler(recursos, &arquivo, avisos, ocorrencias),
                None => {
                    avisos.push(format!(
                        "A imagem \"{nome}\" é um arquivo externo, que não é lido nesta abertura do .glb; o material fica só com a cor."
                    ));
                    ocorrencias.push(Ocorrencia {
                        codigo: CodigoDeOcorrencia::TexturaNaoAchada,
                        no: None,
                        quantidade: 1,
                        dados: None,
                    });
                    None
                }
            },
            Err(_) => {
                avisos.push(format!(
                    "A imagem \"{nome}\" tem um endereço que não é lido; o material fica só com a cor."
                ));
                ocorrencias.push(Ocorrencia {
                    codigo: CodigoDeOcorrencia::TexturaNaoAchada,
                    no: None,
                    quantidade: 1,
                    dados: None,
                });
                None
            }
        };
        saida.push(bytes);
    }
    Ok(saida)
}

/// O trecho de um bufferView (`None` se não cabe no buffer, se o buffer não tem dados ou se o
/// bufferView é comprimido por `EXT_meshopt_compression`, que não é descomprimido aqui).
fn bytes_do_bufferview(
    raiz: &json::Raiz,
    visao: usize,
    buffers: &[Option<&[u8]>],
) -> Option<Arc<[u8]>> {
    let v = raiz.buffer_views.get(visao)?;
    if v.extensions.is_some() {
        return None;
    }
    let buffer = (*buffers.get(v.buffer)?)?;
    let fim = v.byte_offset.checked_add(v.byte_length)?;
    // Uma cópia só: o `Arc` sai direto do trecho do buffer.
    buffer.get(v.byte_offset..fim).map(Arc::from)
}

/// O `baseColorFactor` é linear (especificação do glTF). A cena guarda a cor como se vê na
/// tela (sRGB), então a conversão é feita aqui; o alfa não muda.
fn material_de(material: &json::MaterialJson) -> Material {
    let pbr = material.pbr_metallic_roughness.as_ref();
    let axiordos = material
        .extras
        .as_ref()
        .and_then(|e| e.get("axiordos"))
        .and_then(serde_json::Value::as_object);

    let cor_axiordos = axiordos
        .and_then(|a| a.get("cor_base"))
        .and_then(serde_json::Value::as_array)
        .filter(|arr| arr.len() == 4)
        .and_then(|arr| {
            Some([
                arr[0].as_f64()?,
                arr[1].as_f64()?,
                arr[2].as_f64()?,
                arr[3].as_f64()?,
            ])
        });

    let cor_base = cor_axiordos.unwrap_or_else(|| {
        pbr.and_then(|p| p.base_color_factor)
            .map_or([1.0; 4], |[r, g, b, a]| [srgb(r), srgb(g), srgb(b), a])
    });

    let opacidade = axiordos
        .and_then(|a| a.get("opacidade"))
        .and_then(serde_json::Value::as_f64)
        .filter(|v| v.is_finite())
        .map(|v| v.clamp(0.0, 1.0))
        .unwrap_or_else(|| {
            // Pela especificação glTF, alphaMode ausente é OPAQUE: o alfa do
            // baseColorFactor só conta com BLEND (ou MASK).
            let alfa_conta = matches!(material.alpha_mode.as_deref(), Some("BLEND" | "MASK"));
            if !alfa_conta {
                return 1.0;
            }
            let a = pbr.and_then(|p| p.base_color_factor).map_or(1.0, |c| c[3]);
            if a.is_finite() {
                a.clamp(0.0, 1.0)
            } else {
                1.0
            }
        });

    let vidro = axiordos
        .and_then(|a| a.get("vidro"))
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);

    Material {
        nome: material.name.clone(),
        cor_base,
        textura_cor_base: pbr
            .and_then(|p| p.base_color_texture.as_ref())
            .map(|t| t.index),
        opacidade,
        vidro,
        extras: material.extras.clone(),
    }
}

/// O eixo "para cima" do arquivo: o que o exportador do Axiordos grava em `asset.extras`; sem ele,
/// Y (a convenção do glTF).
fn eixo_para_cima_do_gltf(raiz: &json::Raiz) -> Eixo {
    match raiz
        .asset
        .as_ref()
        .and_then(|a| a.extras.as_ref())
        .and_then(|e| e.get("axiordos"))
        .and_then(|a| a.get("eixo_para_cima"))
        .and_then(serde_json::Value::as_str)
    {
        Some("z") => Eixo::Z,
        Some("x") => Eixo::X,
        _ => Eixo::Y,
    }
}

/// Leva um ponto do espaço do arquivo (em mm, com o eixo "para cima" do arquivo) a Z para cima,
/// como a vista e o editor enxergam a peça. A mesma conta de `matriz_de_unidade_e_eixo` da vista.
fn para_z_para_cima(p: [f64; 3], eixo: Eixo) -> [f64; 3] {
    match eixo {
        Eixo::Z => p,
        // Y para cima: (x, y, z) -> (x, -z, y).
        Eixo::Y => [p[0], -p[2], p[1]],
        // X para cima: (x, y, z) -> (y, z, x).
        Eixo::X => [p[1], p[2], p[0]],
    }
}

/// Marca dos dados de luz (`"eixos"`) que dizem que a `posicao_mm` já está em Z para cima. Laudo
/// sem a marca é o gravado antes dela (posição nos eixos do glTF, Y para cima).
pub const EIXOS_Z_PARA_CIMA: &str = "z_para_cima";

/// Registra luzes de `KHR_lights_punctual` como ocorrências `LuzEmbutida` (sem criar luzes na cena).
///
/// A posição sai em mm com Z para cima (o eixo do arquivo, ver [`para_z_para_cima`]), com a marca
/// [`EIXOS_Z_PARA_CIMA`]. A intensidade
/// é a do arquivo, **sem conversão**, e só existe no dado se o arquivo a informa (candela em luz
/// pontual e em spot; em luz direcional é lux). Quem usa decide o que fazer sem o valor. Em spot
/// sai também o ângulo externo do cone (radianos; o padrão do glTF, `π/4`, se o arquivo não diz).
fn registrar_luzes_gltf(
    raiz: &json::Raiz,
    nos: &[No],
    eixo_para_cima: Eixo,
    ocorrencias: &mut Vec<Ocorrencia>,
) {
    let luzes = raiz
        .extensions
        .as_ref()
        .and_then(|e| e.get("KHR_lights_punctual"))
        .and_then(|k| k.get("lights"))
        .and_then(serde_json::Value::as_array);
    for (idx_no, no) in nos.iter().enumerate() {
        let Some(no_json) = raiz.nodes.get(no.indice_origem) else {
            continue;
        };
        let Some(indice_luz) = no_json
            .extensions
            .as_ref()
            .and_then(|e| e.get("KHR_lights_punctual"))
            .and_then(|k| k.get("light"))
            .and_then(serde_json::Value::as_u64)
            .map(|i| i as usize)
        else {
            continue;
        };
        let luz = luzes.and_then(|ls| ls.get(indice_luz));
        let m = no.matriz_global;
        let posicao_mm = para_z_para_cima(
            [
                m[12] * MM_POR_METRO,
                m[13] * MM_POR_METRO,
                m[14] * MM_POR_METRO,
            ],
            eixo_para_cima,
        );
        let cor = luz
            .and_then(|l| l.get("color"))
            .cloned()
            .unwrap_or_else(|| serde_json::json!([1.0, 1.0, 1.0]));
        let tipo = luz
            .and_then(|l| l.get("type"))
            .and_then(serde_json::Value::as_str)
            .unwrap_or("point");
        let mut dados = serde_json::json!({
            "posicao_mm": posicao_mm,
            "eixos": EIXOS_Z_PARA_CIMA,
            "cor": cor,
            "tipo": tipo,
        });
        if let Some(intensidade) = luz
            .and_then(|l| l.get("intensity"))
            .and_then(serde_json::Value::as_f64)
        {
            dados["intensidade"] = serde_json::json!(intensidade);
        }
        if tipo == "spot" {
            let angulo = luz
                .and_then(|l| l.get("spot"))
                .and_then(|s| s.get("outerConeAngle"))
                .and_then(serde_json::Value::as_f64)
                .unwrap_or(std::f64::consts::FRAC_PI_4);
            dados["angulo_externo_rad"] = serde_json::json!(angulo);
        }
        ocorrencias.push(Ocorrencia {
            codigo: CodigoDeOcorrencia::LuzEmbutida,
            no: Some(idx_no),
            quantidade: 1,
            dados: Some(dados),
        });
    }
}
