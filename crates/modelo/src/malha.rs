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
    /// do arquivo (para OBJ e 3DS, milímetro). Precisa ser finito e maior que zero. Ausente
    /// no JSON vale `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mm_por_unidade: Option<f64>,
}
