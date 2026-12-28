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
//! # Medição de modelos grandes
//!
//! Cópias de uma mesma malha com a mesma parte linear da matriz global (mesma rotação, escala e
//! espelho) são medidas uma vez e reaproveitadas, com o centro deslocado pela translação. O
//! orçamento [`Limites::max_triangulos_medidos`] conta o que foi medido e os índices dos corpos
//! de cada nó (cópias inclusive); passar dele para a medição e deixa [`Cena::medicao_incompleta`] dizendo quantos nós ficaram sem medição. Cancelar
//! a leitura (com [`crate::Acompanhamento`]) para a medição no próximo nó.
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
pub use montar::{montar, montar_acompanhado};

pub(crate) use medir::medir_nos;

use crate::candidatas::{Candidata, Tolerancias, Triangulo};
use serde_json::Value;
use std::fmt;
use std::sync::Arc;

/// Tamanho máximo, em bytes, de uma imagem de textura (codificada, PNG ou JPEG): 32 MiB. Uma
/// imagem maior não é carregada (a textura fica sem bytes, com um aviso).
pub const MAX_BYTES_POR_IMAGEM: usize = 32 << 20;
/// Total de bytes de imagens de texturas numa cena: 256 MiB. Passando dele, as imagens que vêm
/// depois não são carregadas (cada uma com um aviso). Conta cada imagem uma vez, mesmo que
/// várias texturas a usem.
pub const MAX_BYTES_DE_IMAGENS: usize = 256 << 20;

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

impl Opcoes {
    /// As opções do `.glb` que o próprio programa gravou: o padrão, com os limites de
    /// [`Limites::da_versao_limpa`]. Arquivo recebido de fora usa [`Opcoes::default`].
    pub fn da_versao_limpa() -> Self {
        Self {
            limites: Limites::da_versao_limpa(),
            ..Self::default()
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
    /// Orçamento de trabalho e de saída da medição de chapas, em unidades (um triângulo medido
    /// ou um índice de triângulo guardado valem 1; cada [`Corpo`] guardado vale mais 32, pelo
    /// custo fixo do próprio corpo). Conta três coisas: os triângulos de cada medição feita de
    /// fato (a malha do nó, na medição da peça inteira), os índices de triângulos que cada nó
    /// recebe nos seus corpos soltos e o custo fixo desses corpos. Um nó com um corpo só não
    /// guarda corpos, então a cópia dele pelo cache custa zero; uma cópia de malha com vários
    /// corpos paga tudo de novo, porque cada nó guarda os seus. Um nó com mais de um corpo solto
    /// conta duas vezes (na medição da malha inteira e na dos corpos). Passar do orçamento
    /// **não é erro**: a medição para e a cena sai com [`Cena::medicao_incompleta`]. Com o padrão,
    /// a saída da medição é estimada em cerca de 160 MB no pior caso (8 bytes por unidade).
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

/// Triângulos lidos do `.glb` que o próprio programa gravou (a versão limpa do projeto e da biblioteca).
/// Sobe de 4 milhões para 10 milhões em 28/12/2026, para caber o .skp de até 500 MB (ver
/// `leitor_skp::TRIANGULOS_MAXIMOS`). Arquivo recebido de fora continua no padrão de [`Limites::default`].
pub const TRIANGULOS_DA_VERSAO_LIMPA: usize = 10_000_000;

impl Limites {
    /// Os limites do `.glb` que o próprio programa gravou: o padrão, com `max_triangulos_lidos` de
    /// [`TRIANGULOS_DA_VERSAO_LIMPA`]. Arquivo recebido de fora usa [`Limites::default`].
    pub fn da_versao_limpa() -> Self {
        Self {
            max_triangulos_lidos: TRIANGULOS_DA_VERSAO_LIMPA,
            ..Self::default()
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

/// Código estruturado de uma ocorrência registrada durante a leitura do arquivo 3D.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum CodigoDeOcorrencia {
    /// Vértice com coordenada não finita (`NaN` ou infinito).
    VerticeNaoFinito,
    /// Coordenada de textura (UV) não finita (`NaN` ou infinito).
    UvNaoFinita,
    /// Matriz local ou global do nó com valor não finito (nó entrou como identidade sem malha).
    MatrizNaoFinita,
    /// Índice de vértice, material ou outro recurso fora do intervalo.
    IndiceForaDoIntervalo,
    /// Triângulo ou face descartado durante a leitura.
    TrianguloDescartado,
    /// Arquivo de textura não encontrado ou ilegível.
    TexturaNaoAchada,
    /// Bytes de textura corrompidos ou em formato que não é PNG nem JPEG.
    TexturaNaoDecodifica,
    /// Textura acima do limite de tamanho individual ou total da cena.
    TexturaAcimaDoLimite,
    /// Luz embutida no bloco (por exemplo `KHR_lights_punctual` do glTF); ignorada na cena.
    LuzEmbutida,
    /// Material com fator de emissão (`emissiveFactor` diferente de zero); ignorado na cena.
    EmissaoNoMaterial,
    /// Material com transparência (`opacidade < 0.99`).
    TransparenciaNoMaterial,
    /// Nó oculto (por exemplo oculto diretamente ou via etiqueta oculta no SketchUp).
    NoOculto,
}

/// Fato estruturado registrado pelo leitor durante a importação de um arquivo 3D.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Ocorrencia {
    /// O que foi encontrado durante a leitura.
    pub codigo: CodigoDeOcorrencia,
    /// Índice do nó em [`Cena::nos`] quando a ocorrência se refere a um nó específico.
    pub no: Option<usize>,
    /// Quantidade de elementos afetados (vértices, triângulos, texturas, nós...).
    pub quantidade: u64,
    /// Dados complementares opcionais (posição/cor/intensidade de luz, opacidade do material...).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dados: Option<Value>,
}

/// Ordena ocorrências de forma determinística por `(codigo, no)`.
pub(crate) fn ordenar_ocorrencias(ocorrencias: &mut [Ocorrencia]) {
    ocorrencias.sort_by_key(|o| (o.codigo, o.no));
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
    /// Ocorrências estruturadas registradas pelos leitores (ordenadas por código e nó).
    pub ocorrencias: Vec<Ocorrencia>,
    /// Programa que gerou o arquivo, quando o arquivo diz.
    pub gerador: Option<String>,
    /// Dados extras do arquivo.
    pub extras: Option<Value>,
    /// Quando a medição parou no limite [`Limites::max_triangulos_medidos`] (orçamento de
    /// triângulos medidos), os nós que ficaram sem medição; `None` se toda a cena foi medida.
    /// A cena sai assim mesmo, sem erro: as peças sem medição só não viram chapas sugeridas.
    pub medicao_incompleta: Option<MedicaoIncompleta>,
}

/// A medição de chapas parou no orçamento de triângulos (veja [`Cena::medicao_incompleta`]).
///
/// Os nós com malha que vêm depois do ponto em que a medição parou ficam sem
/// [`No::candidata`] e sem [`No::corpos`]. A conta é por nó com malha: o primeiro nó que
/// não coube no orçamento e todos os seguintes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MedicaoIncompleta {
    /// Quantos nós com malha não foram medidos.
    pub nos_sem_medir: usize,
    /// O orçamento de triângulos medidos que foi atingido ([`Limites::max_triangulos_medidos`]).
    pub limite: usize,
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
    /// `None`, e o veio não é deduzido (em vez de ser deduzido errado). No `.skp`, triângulos
    /// com pintura herdada da instância e projeção padrão mantêm `uvs` para a vista 3D, mas
    /// recebem `uv_para_veio = false` para não deduzir veio.
    ///
    /// **Convenção dos `uvs`** (a mesma em todos os formatos): `[u, v]` com a origem no canto
    /// **superior esquerdo** da imagem, como o glTF (`v = 0` é a linha de cima da imagem, e `v`
    /// cresce para baixo). OBJ, Collada, 3DS, FBX e .skp escrevem a origem embaixo (`v`
    /// cresce para cima): o leitor inverte `v` (`1 - v`) antes de entregar a cena. Repetição
    /// (valores fora de 0 a 1) vale como no arquivo, desde que o desenho repita a textura.
    pub triangulos: Vec<Triangulo>,
    /// Dados extras da malha.
    pub extras: Option<Value>,
}

/// Põe os `uvs` de todas as malhas na convenção do glTF (veja [`Malha::triangulos`]): inverte `v`
/// (`1 - v`). Os leitores de OBJ, Collada, 3DS, FBX e .skp chamam antes da montagem; quem lê um
/// formato novo com a origem da textura embaixo também deve chamar.
pub fn inverter_v_dos_uvs(malhas: &mut [Malha]) {
    for malha in malhas {
        for triangulo in &mut malha.triangulos {
            if let Some(uvs) = triangulo.uvs.as_mut() {
                for uv in uvs.iter_mut() {
                    uv[1] = 1.0 - uv[1];
                }
            }
        }
    }
}

/// Um material.
#[derive(Debug, Clone, PartialEq)]
pub struct Material {
    /// Nome do material.
    pub nome: Option<String>,
    /// Cor base (RGBA, 0 a 1, em **sRGB**: a cor como se vê na tela); `[1, 1, 1, 1]` se o arquivo
    /// não informa. Vale para todos os formatos: o glTF converte o `baseColorFactor` (linear pela
    /// especificação) na leitura, e o alfa não muda. Quem mostra na tela multiplica por 255.
    ///
    /// Com `textura_cor_base`, `cor_base` é a cor do material e **não** é multiplicador da textura:
    /// a textura leva a imagem. Quem desenha não deve multiplicar uma pela outra.
    pub cor_base: [f64; 4],
    /// Índice (em [`Cena::texturas`]) da textura de cor base.
    pub textura_cor_base: Option<usize>,
    /// Opacidade do material (0 = totalmente transparente, 1 = opaco; padrão 1).
    pub opacidade: f64,
    /// Verdadeiro quando o material foi convertido para o vidro padrão do Axiordos.
    pub vidro: bool,
    /// Dados extras do material.
    pub extras: Option<Value>,
}

/// Uma textura referenciada por materiais.
///
/// [`bytes`](Self::bytes) leva a imagem já codificada (PNG ou JPEG, como está no arquivo
/// ou no arquivo externo): quem desenha decodifica. É `None` quando a imagem não foi
/// achada, não é PNG nem JPEG, ou passou dos limites [`MAX_BYTES_POR_IMAGEM`] e
/// [`MAX_BYTES_DE_IMAGENS`]; nesses casos há um aviso na cena e o material vale só a cor.
/// Os bytes são compartilhados (`Arc`): uma imagem usada por várias texturas ocupa a
/// memória uma vez.
#[derive(Clone, PartialEq)]
pub struct Textura {
    /// Nome da textura (ou da imagem), se o arquivo der.
    pub nome: Option<String>,
    /// Nome ou caminho do arquivo de imagem, como está escrito no arquivo do modelo;
    /// `None` se a imagem está embutida (ou o arquivo não diz).
    pub arquivo: Option<String>,
    /// A imagem codificada (PNG ou JPEG); veja a documentação do tipo.
    pub bytes: Option<Arc<[u8]>>,
}

impl fmt::Debug for Textura {
    /// Sem os bytes da imagem (um mapa de milhões deles não cabe numa mensagem de erro):
    /// só o tamanho.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Textura")
            .field("nome", &self.nome)
            .field("arquivo", &self.arquivo)
            .field("bytes", &self.bytes.as_ref().map(|b| b.len()))
            .finish()
    }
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
    /// Ocorrências estruturadas registradas pelo leitor antes da montagem.
    pub ocorrencias: Vec<Ocorrencia>,
    /// Programa que gerou o arquivo, quando o arquivo diz.
    pub gerador: Option<String>,
    /// Dados extras do arquivo.
    pub extras: Option<Value>,
}
