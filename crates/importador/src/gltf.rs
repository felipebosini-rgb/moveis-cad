//! Leitura de arquivos glTF 2.0 binários (`.glb`).
//!
//! [`ler_glb`] recebe os bytes de um arquivo e devolve uma [`Cena`]: a árvore de
//! nós (com as matrizes local e global), as malhas de triângulos, os materiais e,
//! para cada nó com malha, a medição de chapa ([`Candidata`]) feita por
//! [`crate::candidatas::medir`].
//!
//! # O que é lido
//!
//! - Contêiner GLB (magic `glTF`, versão 2, bloco JSON e bloco BIN opcional).
//! - Buffer 0 sem `uri` (o bloco BIN). Buffers com `uri` dão erro
//!   ([`ErroGltf::BufferExternoNaoSuportado`]): ficam para uma etapa posterior.
//! - Acessores com `byteOffset`, `byteStride`, `normalized` e acessores esparsos
//!   (inclusive sem `bufferView`, que parte de zeros).
//! - Primitivas de triângulos (modo 4), faixa (5) e leque (6). Pontos e linhas
//!   (0 a 3) e primitivas sem `POSITION` são ignorados, assim como câmeras e animações.
//! - Nós com `matrix` (afim: última linha (0, 0, 0, 1)) ou `translation`/`rotation`/
//!   `scale` (composição T·R·S).
//! - UVs: só para triângulos cujo material tem textura de cor base, do `TEXCOORD_n`
//!   que a textura pede (`texCoord`, padrão 0). Veja [`Malha::triangulos`].
//!
//! # O que é recusado
//!
//! Recursos que, se fossem ignorados, fariam a medição sair errada dão erro
//! ([`ErroGltf::RecursoNaoSuportado`]) em vez de um resultado enganoso: nó com `skin`;
//! malha com alvos de morfologia (morph targets) quando algum peso padrão
//! (`mesh.weights` ou `node.weights`) é diferente de zero (com pesos zero ou sem
//! pesos a geometria não muda e a leitura segue); nó com `EXT_mesh_gpu_instancing`.
//! Só os nós da cena padrão são verificados. Matriz que não é afim, raiz da cena que é
//! filha de outro nó e índice de triângulo `normalized` também dão erro.
//!
//! # Unidades e convenções
//!
//! O glTF é sempre em metros. As matrizes ([`No::matriz_local`], [`No::matriz_global`])
//! e os triângulos das malhas ficam nas unidades do arquivo, em ordem coluna-maior.
//! A medição da candidata é feita em milímetros, depois de aplicar a matriz global.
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
//! (`extensionsRequired`: Draco, meshopt, quantização...) e que ainda não seja
//! suportada faz a leitura falhar, em vez de devolver geometria errada.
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

mod acessor;
mod cena;
mod erro;
mod glb;
mod json;
mod malha;
mod matriz;

pub use erro::{ErroGltf, ProblemaHierarquia};

use crate::candidatas::{Candidata, Tolerancias, Triangulo};
use serde_json::Value;

/// Opções da leitura.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Opcoes {
    /// Tolerâncias usadas na medição de cada nó com malha.
    pub tolerancias: Tolerancias,
    /// Limites de segurança.
    pub limites: Limites,
}

/// Limites de segurança contra arquivos grandes demais (ou maliciosos).
///
/// Passar de qualquer um deles dá [`ErroGltf::LimiteExcedido`]. Os padrões são
/// generosos para modelos de móveis.
///
/// # Memória
///
/// O teto aproximado de memória da leitura é
/// `size_of::<Triangulo>() × max_triangulos_lidos × 2`: cada triângulo lido ocupa 144
/// bytes e o vetor pode chegar a ocupar o dobro ao crescer (com os padrões, cerca de
/// 1,1 GB no pior caso). Quem lê arquivo **não confiável** (baixado, enviado por
/// terceiros) deve apertar os limites conforme a máquina. Além disso, os acessores que
/// não têm `bufferView` (valem zero) são cobrados de um orçamento igual ao tamanho do
/// arquivo em bytes, e os elementos de acessores esparsos verificados são limitados por
/// `max_triangulos_lidos`: assim um arquivo minúsculo não consegue pedir memória ou
/// tempo desproporcionais.
///
/// A struct é `#[non_exhaustive]`: use `Limites::default()` e mude os campos.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct Limites {
    /// Tamanho máximo do arquivo, em bytes. Padrão: 1 GiB.
    pub tamanho_max_bytes: usize,
    /// Número máximo de nós no arquivo. Padrão: 100 mil.
    pub max_nos: usize,
    /// Máximo de triângulos lidos, somando todas as malhas do arquivo (cada malha
    /// conta uma vez). Padrão: 4 milhões. O mesmo valor limita o total de elementos
    /// de acessores esparsos verificados na leitura (contados a cada acessor aberto).
    pub max_triangulos_lidos: usize,
    /// Máximo de triângulos somados em todas as medições, isto é, a soma, por nó com
    /// malha, dos triângulos da malha (uma malha usada por 10 nós conta 10 vezes).
    /// Padrão: 20 milhões.
    pub max_triangulos_medidos: usize,
}

impl Default for Limites {
    fn default() -> Self {
        Self {
            tamanho_max_bytes: 1 << 30,
            max_nos: 100_000,
            max_triangulos_lidos: 4_000_000,
            max_triangulos_medidos: 20_000_000,
        }
    }
}

/// Resultado da leitura de um arquivo: a cena padrão com as medições.
#[derive(Debug, Clone, PartialEq)]
pub struct Cena {
    /// Nós alcançáveis a partir da cena padrão, em pré-ordem.
    pub nos: Vec<No>,
    /// Índices (em `nos`) das raízes da cena, na ordem do arquivo.
    pub raizes: Vec<usize>,
    /// Todas as malhas do arquivo, na ordem do arquivo (mesmo índice do glTF).
    pub malhas: Vec<Malha>,
    /// Todos os materiais do arquivo, na ordem do arquivo (mesmo índice do glTF).
    pub materiais: Vec<Material>,
    /// Programa que gerou o arquivo (`asset.generator`).
    pub gerador: Option<String>,
    /// Dados extras do arquivo (`asset.extras`).
    pub extras: Option<Value>,
}

/// Um nó da cena.
#[derive(Debug, Clone, PartialEq)]
pub struct No {
    /// Índice do nó no arquivo glTF (`nodes[indice_gltf]`).
    pub indice_gltf: usize,
    /// Nome do nó.
    pub nome: Option<String>,
    /// Índice (em [`Cena::nos`]) do pai; `None` nas raízes.
    pub pai: Option<usize>,
    /// Índices (em [`Cena::nos`]) dos filhos, na ordem do arquivo.
    pub filhos: Vec<usize>,
    /// Transformação local, 4x4 em ordem coluna-maior, em unidades do arquivo.
    pub matriz_local: [f64; 16],
    /// Produto das matrizes locais desde a raiz (4x4, coluna-maior, em metros).
    pub matriz_global: [f64; 16],
    /// Índice (em [`Cena::malhas`]) da malha do nó.
    pub malha: Option<usize>,
    /// Dados extras do nó (`extras`).
    pub extras: Option<Value>,
    /// Medição de chapa da malha do nó já na posição global, em milímetros.
    /// `None` se o nó não tem malha ou se a malha não é uma candidata a chapa.
    pub candidata: Option<Candidata>,
}

/// Uma malha de triângulos, no espaço local do nó, nas unidades do arquivo.
#[derive(Debug, Clone, PartialEq)]
pub struct Malha {
    /// Nome da malha.
    pub nome: Option<String>,
    /// Triângulos de todas as primitivas de triângulos da malha.
    ///
    /// Ficam em espaço local e nas unidades do arquivo (metros no glTF): são
    /// diferentes dos de [`crate::candidatas::Triangulo`] "já no espaço de destino, em
    /// milímetros" e só viram isso depois de [`crate::candidatas::transformar`] com a
    /// matriz global do nó e `mm_por_unidade = 1000`.
    ///
    /// Cada triângulo traz `material` (índice em [`Cena::materiais`]) quando a
    /// primitiva tem material. `uvs` só vêm quando o material da primitiva tem
    /// textura de cor base: são então as coordenadas do `TEXCOORD_n` pedido pela
    /// textura (`texCoord`, padrão 0), se a primitiva o tiver, e a textura não tem
    /// `KHR_texture_transform` que mude a direção de U (rotação, escala negativa ou
    /// diferente entre os eixos, `texCoord` sobrescrito). Sem material, com material
    /// liso ou nesses casos, `uvs` é `None`, e o veio não é deduzido (em vez de
    /// ser deduzido errado).
    pub triangulos: Vec<Triangulo>,
    /// Dados extras da malha (`extras`).
    pub extras: Option<Value>,
}

/// Um material.
#[derive(Debug, Clone, PartialEq)]
pub struct Material {
    /// Nome do material.
    pub nome: Option<String>,
    /// Cor base (RGBA, 0 a 1); `[1, 1, 1, 1]` se o arquivo não informa.
    pub cor_base: [f64; 4],
    /// Índice (no arquivo glTF) da textura de cor base.
    pub textura_cor_base: Option<usize>,
    /// Dados extras do material (`extras`).
    pub extras: Option<Value>,
}

/// Lê um arquivo `.glb` (glTF 2.0 binário) a partir dos seus bytes.
///
/// Devolve a cena padrão do arquivo com a medição de chapa de cada nó com malha
/// (ver [`No::candidata`]). Para bytes corrompidos o resultado é um [`ErroGltf`], não um
/// pânico. A memória usada fica limitada pelos [`Limites`] e pelo tamanho do arquivo
/// (veja o teto aproximado na documentação de [`Limites`]); quem lê arquivo não
/// confiável deve apertar os limites.
pub fn ler_glb(bytes: &[u8], opcoes: &Opcoes) -> Result<Cena, ErroGltf> {
    let limites = &opcoes.limites;
    if bytes.len() > limites.tamanho_max_bytes {
        return Err(ErroGltf::LimiteExcedido {
            limite: "o tamanho do arquivo, em bytes,",
            valor: bytes.len() as u64,
            maximo: limites.tamanho_max_bytes as u64,
        });
    }
    let glb = glb::separar(bytes)?;
    // Alguns exportadores preenchem o bloco JSON com NUL (e não com espaços).
    let mut texto = glb.json;
    while let [resto @ .., 0] = texto {
        texto = resto;
    }
    let raiz: json::Raiz =
        serde_json::from_slice(texto).map_err(|e| ErroGltf::JsonInvalido(e.to_string()))?;

    if let Some(extensao) = raiz.extensions_required.first() {
        return Err(ErroGltf::ExtensaoObrigatoriaNaoSuportada(extensao.clone()));
    }
    if let Some(buffer) = raiz.buffers.iter().position(|b| b.uri.is_some()) {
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

    let dados = acessor::Dados {
        raiz: &raiz,
        bin: glb.bin,
        limite_esparso: limites.max_triangulos_lidos,
        usado_esparso: std::cell::Cell::new(0),
        limite_zeros: bytes.len(),
        usado_zeros: std::cell::Cell::new(0),
    };
    let malhas = malha::ler_malhas(&dados, limites)?;
    let (mut nos, raizes) = cena::percorrer(&raiz)?;
    cena::medir_nos(&mut nos, &malhas, &opcoes.tolerancias, limites)?;

    let materiais = raiz.materials.iter().map(material_de).collect();
    let (gerador, extras) = match raiz.asset {
        Some(asset) => (asset.generator, asset.extras),
        None => (None, None),
    };
    Ok(Cena {
        nos,
        raizes,
        malhas,
        materiais,
        gerador,
        extras,
    })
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

fn material_de(material: &json::MaterialJson) -> Material {
    let pbr = material.pbr_metallic_roughness.as_ref();
    Material {
        nome: material.name.clone(),
        cor_base: pbr.and_then(|p| p.base_color_factor).unwrap_or([1.0; 4]),
        textura_cor_base: pbr
            .and_then(|p| p.base_color_texture.as_ref())
            .map(|t| t.index),
        extras: material.extras.clone(),
    }
}
