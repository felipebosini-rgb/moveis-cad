//! A cena como a vista 3D e o editor a enxergam: uma lista de objetos selecionáveis, cada um
//! com malha de triângulos e arestas **em coordenadas do mundo, em `f64`** (milímetros,
//! Z para cima).
//!
//! Monta a partir de um [`Projeto`](modelo::Projeto): cada chapa vira uma caixa (a posição do
//! móvel composta com a da chapa) e cada decoração importada
//! ([`ObjetoMalha`](modelo::ObjetoMalha)) vira uma malha. As cenas importadas não ficam no
//! projeto (o `modelo` só guarda o [`Recurso`](modelo::Recurso)); quem chama passa as cenas lidas
//! por recurso.
//!
//! Cada objeto recebe um **id numérico** (`u32`, a partir de 1; 0 é "nada") que é a cor do
//! pixel na imagem de id. [`ReferenciaObjeto`] diz de que objeto do projeto ele veio.
//!
//! Cada triângulo tem uma **cor** (usada pelos modos de modelagem e pelo Maquete) e, opcional,
//! um **índice de aparência** ([`IdAparencia`]) numa tabela da cena ([`CenaVista::aparencias`]).
//! A aparência é o material metal-rugosidade (o modelo PBR do glTF) que o modo Realista usa. Quem
//! não preenche aparências continua funcionando: o índice 0 quer dizer "só a cor".
//!
//! **Texturas** (modo Realista): cada [`Aparencia`] pode apontar para uma [`TexturaCena`] da tabela
//! [`CenaVista::texturas`] (gerada por código ou foto do catálogo). Os **UV** vão **em mm** na malha
//! ([`MalhaMundo::uvs`]) e a GPU divide pelo tamanho físico da textura; com isso a escala é real e o
//! **veio** segue o [`Veio`](modelo::Veio) da chapa (ver [`MalhaMundo::caixa_orientada_veio`]).
//! Malha sem UV usa projeção por caixa (o eixo dominante da normal). O sombreado é por face.

use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::Arc;

use modelo::{Chapa, Id, Transformacao};

use crate::matematica::Caixa3;
use crate::realista::texturas::TexturaCena;

mod consulta;
mod contorno;
mod geometria_da_obra;
mod importada;
mod malha;
mod materiais;
mod montar;
mod parede;
mod tipos;

pub use importada::{
    ParteImportada, PartesEmQuarentena, PartesOcultas, caixa_da_decoracao,
    caixa_p99_no_espaco_da_vista, cena_vista_de_importada, impressao_confere, impressao_da_parte,
    partes_da_importada, partes_em_quarentena_validas, partes_ocultas_validas,
    posicao_do_modelo_livre, rotacao_do_eixo_para_cima,
};
pub use malha::{ANGULO_ARESTA_GRAUS, EixoLocal, MalhaMundo, TrianguloDeSopa, projecao_por_caixa};
pub use materiais::{
    ChavesDasTexturas, ImagensDoCatalogo, cor_na_cena, padrao_pelo_nome, preparar_cores_das_fotos,
    tamanho_padrao_da_foto,
};
pub use parede::ParedesADemolir;
pub use tipos::{
    Aparencia, CenasImportadas, ChaveCena, FerragemDesenhadaNaCena, FerragemNaCena, GrupoInterno,
    IdAparencia, MalhaDoModeloLivre, MalhasDoModeloLivre, PapelIa, RUGOSIDADE_PADRAO_CHAPA,
    RUGOSIDADE_PADRAO_DECORACAO, ReferenciaObjeto, TipoIa, VeioAparencia, VersaoDoRecurso,
};

pub(crate) use geometria_da_obra::malha_laje;

#[cfg(test)]
use crate::matematica::{V3, cruz, dot, normalizar, subtrair};
#[cfg(test)]
use crate::realista::texturas::fnv1a64;
#[cfg(test)]
use contorno::{arestas_de, sobre_o_trecho, sobre_o_trecho_com_folga};
#[cfg(test)]
use geometria_da_obra::recortes_da_parede;
#[cfg(test)]
use importada::{
    TrechoDeNo, grupos_internos, grupos_internos_e_pares, malha_da_decoracao, nome_da_peca,
};
#[cfg(test)]
use importador::Cena as CenaImportada;
#[cfg(test)]
use malha::MontadorDeMalha;
#[cfg(test)]
use materiais::{
    COR_METAL, COR_PADRAO_CHAPA, COR_PADRAO_PAREDE, cor_de_nome, cor_do_material, mapas_da_foto,
    texturas_sem_cor,
};
#[cfg(test)]
use modelo::{
    ImpressaoDaParte, LadoReferencia, Material, Medida, Movel, ObjetoMalha, PadraoMaterial, Parede,
    ParteDaMalha, Pilar, PontoPlanta, Projeto, Recurso, TipoMaterial, Veio, Viga,
};
#[cfg(test)]
use std::collections::{BTreeSet, HashMap};

/// Índice de uma malha-base compartilhada em [`CenaVista::malhas_base`] (instanciamento GPU).
pub type IdMalhaBase = u32;

/// Referência de instância de uma decoração à sua malha-base em [`CenaVista::malhas_base`].
///
/// Quando presente em [`ObjetoVista::instancia`] e duas ou mais decorações ativas apontam para a
/// mesma `base`, o renderizador GPU sobe a malha-base uma única vez e desenha todas as cópias por
/// instanciamento (uma matriz por cópia). Chapas de móveis nunca usam instanciamento.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InstanciaDeMalha {
    /// Índice em [`CenaVista::malhas_base`].
    pub base: IdMalhaBase,
    /// Transformação rígida do espaço local da malha-base para o mundo (mm).
    pub transformacao: Transformacao,
}

/// Uma peça (um nó do arquivo) de uma decoração importada: o nome e os triângulos dela na malha do objeto.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PecaDoObjeto {
    /// O nome do nó ou, se ele não tem, o do primeiro pai com nome. Vazio se nenhum tem.
    pub nome: String,
    pub triangulos: Range<u32>,
    /// O nó do arquivo que gerou estes triângulos: o índice dele em `nos` (é o `no` do índice de blocos).
    pub no: u32,
}

/// Um objeto selecionável da cena.
#[derive(Clone, Debug, PartialEq)]
pub struct ObjetoVista {
    /// Id numérico (a partir de 1) = cor na imagem de id.
    pub id: u32,
    pub referencia: ReferenciaObjeto,
    pub nome: String,
    pub malha: MalhaMundo,
    pub caixa: Caixa3,
    /// Grupo e tipo para os passes da IA; `None` = a regra padrão pela [`ReferenciaObjeto`] (uma
    /// chapa é uma peça de móvel, uma decoração é uma decoração de grupo próprio).
    pub papel: Option<PapelIa>,
    /// Medidas **reais** da peça, em mm, no sistema local dela: chapa = `[comprimento, largura,
    /// espessura]`. `None` = só vale a caixa do mundo ([`caixa`](Self::caixa)).
    pub dimensoes_mm: Option<[f64; 3]>,
    /// A chapa que "carrega" o objeto, quando ele se move ou se oculta junto com ela (o puxador e
    /// o desenho da dobradiça com a porta, o da corrediça com a lateral da gaveta; ver
    /// [`CenaVista::acrescentar_ferragens_desenhadas`]). `None` nos outros objetos. Campo próprio,
    /// e não um mapa na cena, porque o `filtrada` copia os objetos com o campo sem renumerar nada.
    pub portadora: Option<Id<Chapa>>,
    /// Malha-base e transformação local → mundo quando o objeto é uma decoração que pode ser
    /// instanciada na GPU. `None` para chapas, ferragens ou objetos sem malha-base compartilhada.
    /// A regra das cópias está em [`CenaVista::malhas_base`].
    pub instancia: Option<InstanciaDeMalha>,
    /// As arestas soltas da malha (pares de índices em `malha.posicoes`), só de modelo livre: a linha sem face que
    /// o Sombreado e o Realista desenham e que o clique por fora pega. Vazio nos outros objetos.
    pub soltas: Vec<[u32; 2]>,
    /// Quanto (mm) os vértices **montados para a GPU** saem do lugar, na direção da normal de cada
    /// triângulo; 0 = nenhum. Só lê este campo quem monta vértices para a placa de vídeo e para o Realista
    /// (a BVH da luz indireta, pela cópia de [`crate::montagem::cena_do_desenho`]). A malha fica exata: a
    /// medida, a vista 2D do corte, a fita, a seleção por raio, a caixa e a exportação usam a malha. Hoje só a
    /// face "A demolir" usa (2 mm), para não piscar sobre a face nova (ver [`crate::reforma`]).
    pub afastamento_do_desenho_mm: f64,
    /// Dica para o desenho: as cópias rígidas de trechos desta malha (ver [`GrupoInterno`]). O desenho
    /// confere cada cópia antes de usar. Vazio em quem não é decoração de cópia única.
    pub grupos_internos: Vec<GrupoInterno>,
    /// As peças de uma decoração importada, em ordem, cobrindo a malha inteira; vazio nos outros objetos.
    /// Só o teto de triângulos usa: as cópias do mesmo modelo dividem a lista.
    pub pecas: Arc<[PecaDoObjeto]>,
    /// Marcado para ser desenhado esmaecido: mistura-se com o fundo (55 %), e onde a face dele coincide com a de
    /// outro objeto, o outro aparece (o recuo, em `shader.wgsl`). Só o desenho lê este campo: malha, medida, fita,
    /// corte 2D e exportação não mudam. No Realista e na exportação o objeto sai com a cor cheia; quem o tira da
    /// cena é o `editor` (`preparar_cena_para_exportacao`). Limite: só os 16 primeiros esmaecidos com malha (triângulos ou instância)
    /// valem; os demais saem como objeto comum (`gpu/esmaecer.rs`, `tratados`). O recuo é de ~2 mm perto e maior
    /// longe (22 mm a 30 m, com o plano perto em 40). Dois esmaecidos coincidentes entre si podem piscar (limite).
    pub esmaecido: bool,
}

/// Todos os objetos desenháveis. O id de cada um é a posição na lista mais 1.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CenaVista {
    pub objetos: Vec<ObjetoVista>,
    /// Tabela de aparências: o [`IdAparencia`] `n` (a partir de 1) é `aparencias[n - 1]`.
    pub aparencias: Vec<Aparencia>,
    /// Texturas (geradas ou fotos), indexadas por [`Aparencia::textura_cor`].
    pub texturas: Vec<TexturaCena>,
    /// Medidas reais de cada grupo ([`PapelIa::grupo`]) no sistema do próprio grupo, em mm:
    /// `[largura (X), profundidade (Y), altura (Z)]`. Um móvel girado no ambiente tem as medidas
    /// dele, não as da caixa do mundo. Grupo ausente: vale a caixa do mundo das peças dele.
    pub dimensoes_dos_grupos: BTreeMap<String, [f64; 3]>,
    /// Malhas-base de decorações no espaço local (mm), referenciadas por
    /// [`ObjetoVista::instancia`] para instanciamento na GPU. `CenaVista::montar` só registra a
    /// malha-base com 2 ou mais cópias; [`filtrada`](Self::filtrada) e o teto de triângulos copiam
    /// as bases e podem deixar 1 ou nenhuma cópia, por isso quem desenha confere a quantidade.
    pub malhas_base: Vec<MalhaMundo>,
}

#[cfg(test)]
mod testes;

#[cfg(test)]
mod testes_parede;

/// As texturas de decorações importadas (a imagem do modelo, vinda do importador): uma textura por
/// imagem, a aparência com `textura_cor`, os UV normalizados e a cor do material como reserva.
#[cfg(test)]
mod testes_texturas_de_decoracao;

#[cfg(test)]
mod testes_estrutura_na_planta;

#[cfg(test)]
mod testes_movel_em_nivel_elevado;

#[cfg(test)]
mod testes_cor_na_cena;
