//! Objetos de malha importados e recursos (texturas e malhas guardadas uma vez só).

use serde::{Deserialize, Serialize};

use crate::ambiente::Ambiente;
use crate::apresentacao::Etiqueta;
use crate::geometria::Transformacao;
use crate::id::Id;

/// Textura ou malha guardada uma vez só no arquivo, identificada pelo próprio conteúdo
/// (fica em `recursos/<hash>.<extensao>` dentro do pacote).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Recurso {
    /// Impressão digital do conteúdo em hexadecimal (o algoritmo é do pacote `arquivo`).
    pub hash: String,
    /// Extensão sem ponto, que também diz o tipo (`png`, `jpg`, `glb`...).
    pub extensao: String,
    /// Nome do arquivo de onde veio.
    pub nome_original: String,
}

/// Eixo local de um objeto.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Eixo {
    X,
    Y,
    Z,
}

/// Dicas de chapa vindas do plugin do SketchUp. Geram só uma sugestão: o objeto de malha nunca
/// vira chapa sozinho.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DicasChapa {
    pub comprimento: f64,
    pub largura: f64,
    pub espessura: f64,
    /// Nome do material como veio do plugin.
    pub material: Option<String>,
    /// Eixo local da malha que corresponde à espessura.
    pub eixo_espessura: Eixo,
}

/// Uma parte da cena importada: um nó com malha ou um corpo solto dele. Os índices são os da
/// cena lida do recurso (`Cena::nos` e `No::corpos` do pacote `importador`), então só valem
/// para a mesma unidade ([`ObjetoMalha::mm_por_unidade`]) com que a cena foi lida.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ParteDaMalha {
    /// Índice do nó em `Cena::nos`.
    pub no: usize,
    /// Índice do corpo solto em `No::corpos`; `None` = a malha inteira do nó (todos os
    /// corpos, se houver mais de um).
    pub corpo: Option<usize>,
}

/// Menor `mm_por_unidade` aceito (um micrômetro por unidade do arquivo).
pub const MM_POR_UNIDADE_MINIMO: f64 = 1e-6;
/// Maior `mm_por_unidade` aceito (um milhão de metros por unidade): além disso a cena é
/// degenerada (coordenadas que estouram a precisão).
pub const MM_POR_UNIDADE_MAXIMO: f64 = 1e9;
/// Quantas partes ocultas (e impressões) um objeto de malha pode ter: acima disso o arquivo é
/// tratado como hostil. Um modelo de 100 mil nós com 10 corpos cada cabe.
pub const MAX_PARTES_OCULTAS: usize = 1_000_000;

/// A impressão de uma parte oculta, gravada na importação: o que a parte era **naquela** leitura
/// do modelo. Os índices de [`ParteDaMalha`] dependem do algoritmo e dos parâmetros do
/// importador; ao abrir o projeto, se a leitura de hoje não der a mesma impressão, a parte
/// **não** é escondida (melhor mostrar a decoração duplicada sobre a chapa do que sumir com
/// outra peça) e o programa avisa.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImpressaoDaParte {
    /// A parte oculta a que a impressão pertence.
    pub parte: ParteDaMalha,
    /// Quantos triângulos tem o nó (ou o corpo solto).
    pub triangulos: u32,
    /// Caixa da parte no mundo (mínimo x, y, z e máximo x, y, z), em décimos de milímetro, com
    /// o eixo para cima e a unidade já aplicados e a posição do objeto fora.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caixa: Option<[i64; 6]>,
}

/// Modelo importado (glTF, OBJ, Collada, 3DS ou plugin do SketchUp), guardado como recurso.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ObjetoMalha {
    pub ambiente: Id<Ambiente>,
    /// A malha (.glb) guardada no arquivo.
    pub recurso: Id<Recurso>,
    pub nome: String,
    pub posicao: Transformacao,
    pub dicas: Option<DicasChapa>,
    pub etiquetas: Vec<Id<Etiqueta>>,
    /// Partes do modelo que **não** aparecem nem entram na seleção: as que viraram chapa na
    /// importação (a decoração é só o resto). Vazio = o modelo inteiro. Ausente no JSON vale
    /// vazio.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub partes_ocultas: Vec<ParteDaMalha>,
    /// Quantos milímetros vale uma unidade do arquivo, quando a pessoa escolheu a unidade
    /// (OBJ e 3DS não dizem a unidade; glTF e Collada dizem e não entram aqui). `None` = a
    /// do arquivo (para OBJ e 3DS, milímetro). Precisa estar entre [`MM_POR_UNIDADE_MINIMO`] e
    /// [`MM_POR_UNIDADE_MAXIMO`]. Ausente
    /// no JSON vale `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mm_por_unidade: Option<f64>,
    /// A impressão de cada parte de [`ObjetoMalha::partes_ocultas`] no momento da importação
    /// (ver [`ImpressaoDaParte`]). Ausente no JSON vale vazio (projetos antigos): as partes sem
    /// impressão são escondidas como sempre. No máximo [`MAX_PARTES_OCULTAS`], sem partes
    /// repetidas.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub impressoes_das_partes: Vec<ImpressaoDaParte>,
}
