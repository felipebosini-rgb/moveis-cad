//! A cena comum a todos os formatos: nós, malhas, materiais, texturas e a medição de
//! chapa por nó e por corpo solto.
//!
//! Todos os leitores ([`crate::gltf`], [`crate::obj`], [`crate::collada`],
//! [`crate::tres_ds`], [`crate::fbx`]) devolvem uma [`Cena`]. Os leitores novos montam uma
//! [`CenaBruta`] (nós na ordem do arquivo, com filhos por índice) e entregam a
//! [`montar`], que confere limites e hierarquia, põe os nós em pré-ordem, calcula as
//! matrizes globais e mede.
//!
//! # Unidades
//!
//! Os triângulos das [`Malha`]s e as matrizes ficam nas unidades do arquivo.
//! [`Cena::mm_por_unidade`] diz quantos milímetros vale cada unidade; a medição
//! ([`No::candidata`], [`Corpo::candidata`]) é feita em milímetros, depois de aplicar a
//! matriz global do nó.
//!
//! # Corpos soltos
//!
//! Um móvel que vem como um objeto só (uma malha com vários painéis) é separado em
//! corpos soltos por [`crate::candidatas::separar_corpos`], e cada corpo é medido.
//! [`No::corpos`] fica vazio quando a malha é um corpo só (nesse caso [`No::candidata`]
//! é a medição do corpo). Com dois ou mais corpos, traz todos, em ordem do menor índice
//! de triângulo, e [`No::candidata`] é `None`: a medição da malha inteira não vale para
//! uma montagem (duas chapas encostadas e coplanares, por exemplo, dariam uma chapa
//! só, de comprimento somado). Os corpos que são chapas trazem a sua candidata.

mod erro;
pub(crate) mod matriz;
mod medir;
mod montar;

pub use erro::{ErroCena, ProblemaHierarquia};
pub use montar::montar;

pub(crate) use medir::medir_nos;

use crate::candidatas::{Candidata, Tolerancias, Triangulo};
use serde_json::Value;

/// Opções da leitura.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Opcoes {
    /// Tolerâncias usadas na medição de cada nó com malha.
    pub tolerancias: Tolerancias,
    /// Limites de segurança.
    pub limites: Limites,
    /// Quantos milímetros vale uma unidade do arquivo quando o formato não informa a unidade
    /// (OBJ, 3DS e FBX sem `UnitScaleFactor`). Padrão da biblioteca (`Opcoes::default()`):
    /// 1,0, milímetro. O editor passa 10,0 ao FBX sem unidade (o centímetro do próprio FBX) e
    /// 1,0 aos outros formatos; quem chama a biblioteca direto escolhe o seu. Use 1000,0 para
    /// metros, 10,0 para centímetros, 25,4 para polegadas.
    pub mm_por_unidade_padrao: f64,
}

impl Default for Opcoes {
    fn default() -> Self {
        Self {
            tolerancias: Tolerancias::default(),
            limites: Limites::default(),
            mm_por_unidade_padrao: 1.0,
        }
    }
}

/// Limites de segurança contra arquivos grandes demais (ou maliciosos).
///
/// Passar de qualquer um deles dá o erro `LimiteExcedido` do formato (por exemplo
/// [`crate::gltf::ErroGltf::LimiteExcedido`]). Os padrões são generosos para modelos
/// de móveis.
///
/// # Memória
///
/// O teto aproximado de memória da leitura é a soma de duas parcelas, que ficam vivas ao
/// mesmo tempo enquanto as malhas são lidas:
///
/// - os triângulos lidos, `size_of::<Triangulo>() × max_triangulos_lidos × 2`: cada
///   triângulo ocupa 144 bytes e o vetor pode chegar a ocupar o dobro ao crescer (com os
///   padrões, cerca de 1,1 GB no pior caso);
/// - os dados descomprimidos do glTF com `EXT_meshopt_compression` (ver abaixo), no máximo
///   `min(tamanho_max_bytes − tamanho do arquivo, 64 × tamanho do arquivo)` (com os padrões,
///   até 1 GiB menos o arquivo).
///
/// Quem lê arquivo **não confiável** (baixado, enviado por terceiros) deve apertar os limites
/// conforme a máquina, pensando nas duas parcelas.
///
/// No glTF com `EXT_meshopt_compression`, os bufferViews comprimidos que os acessores lidos
/// usam são descomprimidos. O total descomprimido de **todos** os bufferViews, somado, é
/// cobrado de `tamanho_max_bytes` (menos o arquivo) e do teto de 64 vezes o tamanho do
/// arquivo, e a conferência vem antes de cada alocação. Cada bufferView também passa pela
/// proporção do seu modo: `ATTRIBUTES` no máximo 64 bytes descomprimidos por byte comprimido;
/// `TRIANGLES`, `3 × byteStride`; `INDICES`, `byteStride`. Um arquivo cujo total passa desse
/// teto (por exemplo, vários bufferViews sobre a mesma região comprimida) dá `LimiteExcedido`.
/// Cada bufferView é reservado uma vez (sem cópia) e preenchido. Os bufferViews comprimidos
/// que nenhum acessor lido usa não são descomprimidos.
///
/// Além disso, os acessores que não têm `bufferView` (valem zero) são cobrados de um
/// orçamento igual ao tamanho do arquivo em bytes, e os elementos de acessores esparsos
/// verificados são limitados por `max_triangulos_lidos`: assim um arquivo minúsculo não
/// consegue pedir memória ou tempo desproporcionais.
///
/// A struct é `#[non_exhaustive]`: use `Limites::default()` e mude os campos.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct Limites {
    /// Tamanho máximo do arquivo, em bytes. Padrão: 1 GiB. Nos formatos com arquivos
    /// externos, a soma do arquivo principal e dos externos não passa disso. No glTF com
    /// `EXT_meshopt_compression`, os dados descomprimidos dos bufferViews comprimidos
    /// também entram nessa soma (e são cobrados antes de cada descompressão), e o total
    /// deles não passa de 64 vezes o tamanho do arquivo.
    pub tamanho_max_bytes: usize,
    /// Número máximo de nós no arquivo. Padrão: 100 mil.
    pub max_nos: usize,
    /// Máximo de triângulos lidos, somando todas as malhas do arquivo (cada malha
    /// conta uma vez). Padrão: 4 milhões. O mesmo valor limita o total de elementos
    /// de acessores esparsos verificados na leitura (contados a cada acessor aberto), e
    /// a soma dos triângulos (`count / 3`) dos bufferViews comprimidos descomprimidos nos
    /// modos TRIANGLES e INDICES.
    pub max_triangulos_lidos: usize,
    /// Máximo de triângulos somados em todas as medições, isto é, a soma, por nó com
    /// malha, dos triângulos da malha (uma malha usada por 10 nós conta 10 vezes). Os
    /// triângulos de um nó com mais de um corpo solto contam duas vezes (na medição da
    /// malha inteira do nó e na dos corpos). Padrão: 20 milhões.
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

/// O eixo do espaço do arquivo que aponta para cima.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Eixo {
    /// O eixo X.
    X,
    /// O eixo Y (glTF, OBJ por convenção, Collada `Y_UP`).
    Y,
    /// O eixo Z (3DS, Collada `Z_UP`).
    Z,
}

/// O formato do arquivo de onde a cena foi lida.
///
/// O enum é `#[non_exhaustive]`: novos formatos podem surgir nas próximas etapas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Formato {
    /// glTF 2.0 binário (`.glb`).
    Glb,
    /// glTF 2.0 em JSON (`.gltf`), com buffers em arquivos externos ou embutidos.
    Gltf,
    /// Wavefront OBJ.
    Obj,
    /// Collada (`.dae`).
    Collada,
    /// 3D Studio (`.3ds`).
    TresDs,
    /// Autodesk FBX, binário ou ASCII (`.fbx`).
    Fbx,
    /// SketchUp (`.skp`). Este pacote não lê o formato: quem lê é o pacote `leitor_skp`
    /// (que depende deste). [`crate::ler_bytes`] recusa com [`crate::ErroImportacao::SkpPeloLeitorSkp`].
    Skp,
}

/// Resultado da leitura de um arquivo: a cena com as medições.
#[derive(Debug, Clone, PartialEq)]
pub struct Cena {
    /// O formato do arquivo lido.
    pub formato: Formato,
    /// Nós alcançáveis a partir das raízes, em pré-ordem (pai antes dos filhos, filhos
    /// na ordem do arquivo).
    pub nos: Vec<No>,
    /// Índices (em `nos`) das raízes da cena, na ordem do arquivo.
    pub raizes: Vec<usize>,
    /// Todas as malhas do arquivo, na ordem do arquivo.
    pub malhas: Vec<Malha>,
    /// Todos os materiais do arquivo, na ordem do arquivo.
    pub materiais: Vec<Material>,
    /// Todas as texturas do arquivo, na ordem do arquivo.
    pub texturas: Vec<Textura>,
    /// Quantos milímetros vale uma unidade do arquivo (1000 no glTF; a unidade do
    /// Collada convertida; `UnitScaleFactor` no FBX; [`Opcoes::mm_por_unidade_padrao`]
    /// no OBJ e no 3DS).
    pub mm_por_unidade: f64,
    /// Falso quando a unidade não veio do arquivo, e sim de
    /// [`Opcoes::mm_por_unidade_padrao`]: as medidas valem só se a suposição estiver certa.
    pub unidade_informada: bool,
    /// O eixo que aponta para cima no espaço do arquivo (convenção do formato ou, no
    /// Collada, o `up_axis` do arquivo).
    pub eixo_para_cima: Eixo,
    /// Avisos para o usuário, em português (no máximo 100; o que se repete vai
    /// agregado com contagem).
    pub avisos: Vec<String>,
    /// Programa que gerou o arquivo, quando o arquivo diz.
    pub gerador: Option<String>,
    /// Dados extras do arquivo.
    pub extras: Option<Value>,
}

/// Um nó da cena.
#[derive(Debug, Clone, PartialEq)]
pub struct No {
    /// Índice do nó na ordem do arquivo (no glTF, `nodes[indice_origem]`).
    pub indice_origem: usize,
    /// Nome do nó.
    pub nome: Option<String>,
    /// Índice (em [`Cena::nos`]) do pai; `None` nas raízes.
    pub pai: Option<usize>,
    /// Índices (em [`Cena::nos`]) dos filhos, na ordem do arquivo.
    pub filhos: Vec<usize>,
    /// Transformação local, 4x4 em ordem coluna-maior, em unidades do arquivo.
    pub matriz_local: [f64; 16],
    /// Produto das matrizes locais desde a raiz (4x4, coluna-maior, em unidades do
    /// arquivo).
    pub matriz_global: [f64; 16],
    /// Índice (em [`Cena::malhas`]) da malha do nó.
    pub malha: Option<usize>,
    /// Dados extras do nó.
    pub extras: Option<Value>,
    /// Medição de chapa da malha do nó já na posição global, em milímetros, quando a
    /// malha é um corpo só. `None` se o nó não tem malha, se a malha não é uma
    /// candidata a chapa ou se ela tem dois ou mais corpos soltos (então a medição da
    /// malha inteira não vale e as candidatas estão em [`No::corpos`]).
    pub candidata: Option<Candidata>,
    /// Corpos soltos da malha, quando são dois ou mais, cada um com a sua candidata;
    /// vazio quando a malha é um corpo só (ou não há malha), caso em que
    /// [`No::candidata`] é a medição. Em ordem do menor índice de triângulo.
    pub corpos: Vec<Corpo>,
}

/// Um corpo solto de uma malha: um grupo de triângulos ligados entre si e separado
/// dos demais (por exemplo, um painel de um móvel que veio como um objeto só).
#[derive(Debug, Clone, PartialEq)]
pub struct Corpo {
    /// Índices dos triângulos do corpo em [`Malha::triangulos`], crescentes.
    pub triangulos: Vec<usize>,
    /// Medição de chapa do corpo, em milímetros; `None` se não é uma candidata.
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
    /// matriz global do nó e [`Cena::mm_por_unidade`].
    ///
    /// Cada triângulo traz `material` (índice em [`Cena::materiais`]) quando tem
    /// material. `uvs` só vêm quando o material do triângulo tem textura de cor base e
    /// a textura não tem transformação que mude a direção de U (rotação, escala
    /// negativa ou diferente entre os eixos, `texCoord` sobrescrito). No glTF são as
    /// coordenadas do `TEXCOORD_n` pedido pela textura (`texCoord`, padrão 0), se a
    /// primitiva o tiver. Sem material, com material liso ou nesses casos, `uvs` é
    /// `None`, e o veio não é deduzido (em vez de ser deduzido errado).
    pub triangulos: Vec<Triangulo>,
    /// Dados extras da malha.
    pub extras: Option<Value>,
}

/// Um material.
#[derive(Debug, Clone, PartialEq)]
pub struct Material {
    /// Nome do material.
    pub nome: Option<String>,
    /// Cor base (RGBA, 0 a 1); `[1, 1, 1, 1]` se o arquivo não informa.
    ///
    /// Em `Formato::Skp` (leitor de .skp), a cor é **linear**, como o glTF, e não é multiplicador da
    /// textura: com `textura_cor_base`, `cor_base` é a cor do material (a textura leva a imagem). Quem
    /// desenha não deve multiplicar uma pela outra. Quem mostra na tela tem de converter para sRGB antes.
    pub cor_base: [f64; 4],
    /// Índice (em [`Cena::texturas`]) da textura de cor base.
    pub textura_cor_base: Option<usize>,
    /// Dados extras do material.
    pub extras: Option<Value>,
}

/// Uma textura referenciada por materiais.
#[derive(Debug, Clone, PartialEq)]
pub struct Textura {
    /// Nome da textura (ou da imagem), se o arquivo der.
    pub nome: Option<String>,
    /// Nome ou caminho do arquivo de imagem, como está escrito no arquivo do modelo;
    /// `None` se a imagem está embutida (ou o arquivo não diz).
    pub arquivo: Option<String>,
}

/// Um nó como os leitores novos o entregam: filhos por índice (na ordem de
/// [`CenaBruta::nos`]) e ainda sem matriz global nem medição.
#[derive(Debug, Clone, PartialEq)]
pub struct NoBruto {
    /// Nome do nó.
    pub nome: Option<String>,
    /// Índices (em [`CenaBruta::nos`]) dos filhos, na ordem do arquivo.
    pub filhos: Vec<usize>,
    /// Transformação local, 4x4 em ordem coluna-maior, em unidades do arquivo.
    pub matriz_local: [f64; 16],
    /// Índice (em [`CenaBruta::malhas`]) da malha do nó.
    pub malha: Option<usize>,
    /// Dados extras do nó.
    pub extras: Option<Value>,
}

/// A cena como os leitores novos a entregam a [`montar`]: nós na ordem do arquivo, com
/// filhos por índice, e sem medições.
#[derive(Debug, Clone, PartialEq)]
pub struct CenaBruta {
    /// O formato do arquivo lido.
    pub formato: Formato,
    /// Os nós, na ordem do arquivo (a posição vira [`No::indice_origem`]).
    pub nos: Vec<NoBruto>,
    /// Índices (em `nos`) das raízes, na ordem do arquivo.
    pub raizes: Vec<usize>,
    /// As malhas, na ordem do arquivo.
    pub malhas: Vec<Malha>,
    /// Os materiais, na ordem do arquivo.
    pub materiais: Vec<Material>,
    /// As texturas, na ordem do arquivo.
    pub texturas: Vec<Textura>,
    /// Veja [`Cena::mm_por_unidade`].
    pub mm_por_unidade: f64,
    /// Veja [`Cena::unidade_informada`].
    pub unidade_informada: bool,
    /// Veja [`Cena::eixo_para_cima`].
    pub eixo_para_cima: Eixo,
    /// Veja [`Cena::avisos`]; [`montar`] corta em 100.
    pub avisos: Vec<String>,
    /// Programa que gerou o arquivo, quando o arquivo diz.
    pub gerador: Option<String>,
    /// Dados extras do arquivo.
    pub extras: Option<Value>,
}
