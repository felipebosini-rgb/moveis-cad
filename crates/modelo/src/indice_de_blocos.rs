//! Índice de blocos do arquiteto: a lista de blocos de uma remessa, com nome, material, contorno em
//! planta e altura de cada um. Guardado como recurso JSON, conferido ao ler, e a marcação de blocos
//! (`pode_marcar`) respeita a árvore: o bloco e o que o contém não ficam marcados juntos.

use std::collections::HashSet;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::geometria::PontoPlanta;

/// Versão do formato do índice de blocos. Só a versão 1 existe.
pub const VERSAO_DO_INDICE: u32 = 1;
/// Quantos blocos cabem num índice.
pub const MAX_BLOCOS_DO_INDICE: usize = 100_000;
/// Quantos bytes cabem no JSON de um índice. Um arquivo montado por fora não pode encher a memória
/// antes de o teto de blocos ser conferido.
pub const MAX_BYTES_DO_INDICE: usize = 64 * 1024 * 1024;
/// Quantos pontos tem, no máximo, o contorno de um bloco.
pub const MAX_PONTOS_DO_CONTORNO: usize = 64;
/// Quantos caracteres cabem em cada texto de um bloco.
pub const MAX_CARACTERES_DO_BLOCO: usize = 300;
/// Quantos caracteres cabem na impressão da geometria de um bloco.
const MAX_CARACTERES_DA_IMPRESSAO: usize = 64;

/// Material do bloco como veio do arquivo: nome e cor RGB.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MaterialDoBloco {
    /// Nome do material.
    pub nome: String,
    /// Cor RGB, de 0 a 255 em cada canal.
    pub cor: [u8; 3],
}

/// Um bloco do arquiteto.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BlocoDoArquiteto {
    /// Índice do nó na cena da malha guardada.
    pub no: u32,
    /// Posição, em `IndiceDeBlocos::blocos`, do bloco que contém este.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pai: Option<u32>,
    /// Nome do bloco. Pode ser vazio.
    pub nome: String,
    /// Identificador global do bloco no arquivo de origem.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guid: Option<String>,
    /// Definição do bloco no arquivo de origem.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub definicao: Option<String>,
    /// Etiqueta do bloco no arquivo de origem.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub etiqueta: Option<String>,
    /// Material do bloco, se o arquivo tem.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<MaterialDoBloco>,
    /// Contorno convexo em planta, em mm, no sistema do arquivo original. De 1 a 64 pontos finitos.
    pub contorno: Vec<PontoPlanta>,
    /// Altura mínima do bloco, em mm, no sistema do arquivo original.
    pub z_min: f64,
    /// Altura máxima do bloco, em mm, no sistema do arquivo original.
    pub z_max: f64,
    /// Quantos triângulos a geometria do bloco tem.
    pub triangulos: u32,
    /// Impressão da geometria, de 1 a 64 caracteres.
    pub impressao: String,
}

/// O índice de blocos de uma remessa.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct IndiceDeBlocos {
    /// Precisa ser [`VERSAO_DO_INDICE`].
    pub versao: u32,
    /// Os blocos, com o pai sempre antes do filho.
    pub blocos: Vec<BlocoDoArquiteto>,
}

/// Motivo de um índice de blocos que não se lê ou não confere.
#[derive(Clone, Debug, PartialEq)]
pub enum ErroDoIndice {
    /// O JSON não se lê.
    Json(String),
    /// A versão não é a que este programa conhece.
    Versao { encontrada: u32 },
    /// Um bloco (ou o índice inteiro, se `bloco` é `None`) não confere.
    Invalido {
        bloco: Option<usize>,
        motivo: &'static str,
    },
}

impl fmt::Display for ErroDoIndice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroDoIndice::Json(motivo) => write!(f, "índice de blocos ilegível: {motivo}"),
            ErroDoIndice::Versao { encontrada } => {
                write!(
                    f,
                    "versão do índice de blocos não reconhecida: {encontrada}"
                )
            }
            ErroDoIndice::Invalido {
                bloco: Some(i),
                motivo,
            } => write!(f, "bloco {i} do índice de blocos inválido: {motivo}"),
            ErroDoIndice::Invalido {
                bloco: None,
                motivo,
            } => write!(f, "índice de blocos inválido: {motivo}"),
        }
    }
}

impl std::error::Error for ErroDoIndice {}

/// Por que um bloco não pode ser marcado agora.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConflitoDeMarca {
    /// O índice não existe no índice de blocos.
    NaoExiste,
    /// Um bloco que contém este já está marcado (a posição dele em `blocos`).
    AncestralMarcado(u32),
    /// Um bloco que está dentro deste já está marcado (a posição dele em `blocos`).
    DescendenteMarcado(u32),
}

/// Cabeçalho lido antes do resto, para recusar outra versão sem ler o resto.
#[derive(Deserialize)]
struct SoAVersao {
    versao: u64,
}

fn invalido(bloco: Option<usize>, motivo: &'static str) -> ErroDoIndice {
    ErroDoIndice::Invalido { bloco, motivo }
}

fn texto_do_bloco(i: usize, texto: &str) -> Result<(), ErroDoIndice> {
    if texto.chars().count() > MAX_CARACTERES_DO_BLOCO || texto.chars().any(char::is_control) {
        return Err(invalido(
            Some(i),
            "texto longo demais ou com caractere de controle",
        ));
    }
    Ok(())
}

fn conferir_bloco(
    i: usize,
    b: &BlocoDoArquiteto,
    no_anterior: Option<u32>,
) -> Result<(), ErroDoIndice> {
    if no_anterior.is_some_and(|no| b.no <= no) {
        return Err(invalido(Some(i), "nó fora de ordem"));
    }
    if b.pai.is_some_and(|pai| pai as usize >= i) {
        return Err(invalido(Some(i), "o pai precisa vir antes do bloco"));
    }
    texto_do_bloco(i, &b.nome)?;
    for texto in [&b.guid, &b.definicao, &b.etiqueta].into_iter().flatten() {
        texto_do_bloco(i, texto)?;
    }
    if let Some(material) = &b.material {
        texto_do_bloco(i, &material.nome)?;
    }
    if b.contorno.is_empty() || b.contorno.len() > MAX_PONTOS_DO_CONTORNO {
        return Err(invalido(Some(i), "contorno fora de 1 a 64 pontos"));
    }
    if !b
        .contorno
        .iter()
        .all(|p| p.x.is_finite() && p.y.is_finite())
    {
        return Err(invalido(Some(i), "contorno com número que não é finito"));
    }
    if !b.z_min.is_finite() || !b.z_max.is_finite() || b.z_min > b.z_max {
        return Err(invalido(Some(i), "altura inválida"));
    }
    let caracteres = b.impressao.chars().count();
    if !(1..=MAX_CARACTERES_DA_IMPRESSAO).contains(&caracteres) {
        return Err(invalido(Some(i), "impressão fora de 1 a 64 caracteres"));
    }
    Ok(())
}

impl IndiceDeBlocos {
    /// Um índice novo, na versão atual, já conferido.
    pub fn novo(blocos: Vec<BlocoDoArquiteto>) -> Result<Self, ErroDoIndice> {
        let indice = IndiceDeBlocos {
            versao: VERSAO_DO_INDICE,
            blocos,
        };
        indice.conferir()?;
        Ok(indice)
    }

    /// Confere a versão, o tamanho, a ordem dos nós, a árvore, os textos, o contorno, a altura e a
    /// impressão de cada bloco. Índice sem bloco vale.
    pub fn conferir(&self) -> Result<(), ErroDoIndice> {
        if self.versao != VERSAO_DO_INDICE {
            return Err(ErroDoIndice::Versao {
                encontrada: self.versao,
            });
        }
        if self.blocos.len() > MAX_BLOCOS_DO_INDICE {
            return Err(invalido(None, "blocos demais"));
        }
        let mut no_anterior = None;
        for (i, b) in self.blocos.iter().enumerate() {
            conferir_bloco(i, b, no_anterior)?;
            no_anterior = Some(b.no);
        }
        Ok(())
    }

    /// O JSON compacto do índice. Os mesmos dados dão sempre os mesmos bytes. Confere antes (assim
    /// `NaN` nunca é gravado) e recusa o que passa de [`MAX_BYTES_DO_INDICE`].
    pub fn para_json(&self) -> Result<Vec<u8>, ErroDoIndice> {
        self.conferir()?;
        let bytes = serde_json::to_vec(self).map_err(|e| ErroDoIndice::Json(e.to_string()))?;
        if bytes.len() > MAX_BYTES_DO_INDICE {
            return Err(invalido(None, "índice grande demais"));
        }
        Ok(bytes)
    }

    /// Lê o índice. Recusa antes de ler o que passa de [`MAX_BYTES_DO_INDICE`]. A versão é lida
    /// antes do resto: versão diferente de [`VERSAO_DO_INDICE`] vira [`ErroDoIndice::Versao`],
    /// mesmo que o resto não se leia. Depois confere com [`Self::conferir`].
    pub fn de_json(bytes: &[u8]) -> Result<Self, ErroDoIndice> {
        if bytes.len() > MAX_BYTES_DO_INDICE {
            return Err(invalido(None, "índice grande demais"));
        }
        let SoAVersao { versao } =
            serde_json::from_slice(bytes).map_err(|e| ErroDoIndice::Json(e.to_string()))?;
        if versao != u64::from(VERSAO_DO_INDICE) {
            return Err(ErroDoIndice::Versao {
                encontrada: u32::try_from(versao).unwrap_or(u32::MAX),
            });
        }
        let indice: IndiceDeBlocos =
            serde_json::from_slice(bytes).map_err(|e| ErroDoIndice::Json(e.to_string()))?;
        indice.conferir()?;
        Ok(indice)
    }

    /// Os pais do bloco, do mais próximo ao mais alto. Vazio se o bloco não existe ou não tem pai.
    pub fn ancestrais(&self, bloco: u32) -> Vec<u32> {
        let mut saida = Vec::new();
        let mut atual = self.blocos.get(bloco as usize).and_then(|b| b.pai);
        while let Some(pai) = atual {
            // Índice conferido não tem ciclo; a conta para mesmo assim.
            if saida.len() >= self.blocos.len() {
                break;
            }
            saida.push(pai);
            atual = self.blocos.get(pai as usize).and_then(|b| b.pai);
        }
        saida
    }

    /// O bloco mais alto da árvore que contém este. É ele mesmo se não tem pai. `None` se o bloco
    /// não existe.
    pub fn mais_alto(&self, bloco: u32) -> Option<u32> {
        self.blocos.get(bloco as usize)?;
        Some(self.ancestrais(bloco).last().copied().unwrap_or(bloco))
    }

    /// Os blocos que estão logo dentro deste, em ordem crescente.
    pub fn filhos(&self, bloco: u32) -> Vec<u32> {
        self.blocos
            .iter()
            .enumerate()
            .filter(|(_, b)| b.pai == Some(bloco))
            .filter_map(|(i, _)| u32::try_from(i).ok())
            .collect()
    }

    /// Se o bloco pode ser marcado, dado o que já está marcado. Marcar de novo um já marcado é
    /// `Ok`. Não pode marcar junto um bloco e outro que o contém ou que está dentro dele.
    pub fn pode_marcar(&self, marcados: &[u32], bloco: u32) -> Result<(), ConflitoDeMarca> {
        if self.blocos.get(bloco as usize).is_none() {
            return Err(ConflitoDeMarca::NaoExiste);
        }
        let marcados: HashSet<u32> = marcados.iter().copied().collect();
        if marcados.contains(&bloco) {
            return Ok(());
        }
        if let Some(ancestral) = self
            .ancestrais(bloco)
            .into_iter()
            .find(|a| marcados.contains(a))
        {
            return Err(ConflitoDeMarca::AncestralMarcado(ancestral));
        }
        // Em ordem crescente: o primeiro marcado é o de menor número.
        if let Some(descendente) = self
            .descendentes(bloco)
            .into_iter()
            .find(|d| marcados.contains(d))
        {
            return Err(ConflitoDeMarca::DescendenteMarcado(descendente));
        }
        Ok(())
    }

    /// Todos os blocos que estão dentro deste, em qualquer nível, em ordem crescente. Uma passada:
    /// o pai vem sempre antes do filho, então só falta saber se o pai está dentro do bloco.
    fn descendentes(&self, bloco: u32) -> Vec<u32> {
        let mut dentro = vec![false; self.blocos.len()];
        let mut saida = Vec::new();
        for (i, b) in self.blocos.iter().enumerate().skip(bloco as usize + 1) {
            let esta_dentro = b.pai.is_some_and(|pai| {
                pai == bloco || dentro.get(pai as usize).copied().unwrap_or(false)
            });
            if let Some(marca) = dentro.get_mut(i) {
                *marca = esta_dentro;
            }
            saida.extend(u32::try_from(i).ok().filter(|_| esta_dentro));
        }
        saida
    }
}
