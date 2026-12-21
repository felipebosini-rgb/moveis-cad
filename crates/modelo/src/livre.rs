//! Modelo livre (etapa 1B): o objeto de modelo livre guardado no projeto, com a geometria do núcleo
//! SketchCraft em seções, sem o pacote `modelo` depender do núcleo.
//!
//! A geometria é o JSON do núcleo, dividido em seções: cada campo de primeiro nível dele é uma
//! seção. Se o valor é um objeto JSON (`vertices`, `edges`, `faces`, `groups`, `materials`...), a
//! seção é uma [`Secao::Tabela`] chave -> valor; senão é uma [`Secao::Valor`] (`next_id`,
//! `active_group`, `units`...). No JSON, a geometria é um objeto só: `"formato"` e, depois, uma
//! chave por seção. O texto é o do núcleo (objeto aninhado normal), com o `formato` a mais.
//!
//! **Representação do valor.** Cada valor é um `serde_json::Value` atrás de um `Arc`
//! ([`ValorLivre`]). Clonar o objeto (o [`Tx`](crate::Tx) clona o "antes") custa o `Arc` de cada
//! seção, não a geometria; o que uma transação altera é copiado ao escrever (`Arc::make_mut`). A
//! escolha entre `Value` e texto JSON canônico foi medida pela memória por entidade (ver o
//! relatório do PR 1B em `modelo_livre`, medição com `--ignored`).
//!
//! **O que este pacote confere e o que não confere.** Aqui: o formato, a forma (seções, valores),
//! os tetos de elementos, de bytes JSON e de profundidade, o ambiente, as etiquetas, o nome e a
//! posição. O conteúdo geométrico (se o núcleo aceita a malha, se a topologia fecha, se a
//! coordenada está na faixa) é do `modelo_livre`, que é quem sabe o que o núcleo espera. Por isso
//! este pacote não importa o núcleo.

use std::collections::BTreeMap;
use std::io;
use std::sync::Arc;

use serde::de::Error as ErroDeSerializacao;
use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

use crate::ambiente::Ambiente;
use crate::apresentacao::Etiqueta;
use crate::geometria::Transformacao;
use crate::id::Id;

/// Versão da geometria guardada (o `formato` do JSON). Muda só junto com a conversão do núcleo
/// (o que o `modelo_livre` grava e lê); um `formato` diferente deste é recusado.
pub const FORMATO_GEOMETRIA_LIVRE: u32 = 1;

/// Teto de elementos de um modelo livre: as entradas de todas as tabelas somadas, mais um por
/// seção simples. Acima disto o objeto não entra no projeto.
pub const MAX_ELEMENTOS_DO_MODELO_LIVRE: usize = 2_000_000;

/// Teto de bytes JSON da geometria de um objeto (o que o arquivo grava em `modelos_livres/<id>.json`).
/// Cabe no limite de 64 MiB por entrada do pacote.
pub const MAX_BYTES_DO_MODELO_LIVRE: usize = 32 * 1024 * 1024;

/// Profundidade máxima de um valor da geometria (um valor escalar tem profundidade zero; cada
/// array ou objeto aninhado soma um).
pub const MAX_PROFUNDIDADE_DO_MODELO_LIVRE: usize = 64;

/// Valor de uma célula ou de uma seção simples: o JSON atrás de um `Arc`, para clonar sem copiar.
/// Igualdade: o mesmo `Arc` ou o mesmo JSON.
#[derive(Clone, Debug)]
pub struct ValorLivre(Arc<Value>);

impl ValorLivre {
    /// Valor a partir de um JSON.
    pub fn novo(valor: Value) -> Self {
        ValorLivre(Arc::new(valor))
    }

    /// O JSON guardado.
    pub fn json(&self) -> &Value {
        &self.0
    }
}

impl PartialEq for ValorLivre {
    fn eq(&self, outro: &Self) -> bool {
        Arc::ptr_eq(&self.0, &outro.0) || self.0 == outro.0
    }
}

impl Serialize for ValorLivre {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(s)
    }
}

impl<'de> Deserialize<'de> for ValorLivre {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Value::deserialize(d).map(ValorLivre::novo)
    }
}

/// Uma seção da geometria: uma tabela chave -> valor (o `Arc` deixa clonar a tabela inteira sem
/// copiar), ou um valor simples.
#[derive(Clone, Debug, PartialEq)]
pub enum Secao {
    Tabela(Arc<BTreeMap<String, ValorLivre>>),
    Valor(ValorLivre),
}

impl Secao {
    /// Quantos elementos a seção conta: as chaves de uma tabela, ou um para um valor simples.
    pub fn elementos(&self) -> usize {
        match self {
            Secao::Tabela(tabela) => tabela.len(),
            Secao::Valor(_) => 1,
        }
    }

    /// A seção a partir do JSON do núcleo: objeto vira tabela, o resto vira valor simples.
    fn de_json(valor: Value) -> Self {
        match valor {
            Value::Object(mapa) => Secao::Tabela(Arc::new(
                mapa.into_iter()
                    .map(|(chave, v)| (chave, ValorLivre::novo(v)))
                    .collect(),
            )),
            outro => Secao::Valor(ValorLivre::novo(outro)),
        }
    }

    /// Se algum valor da seção passa da profundidade máxima.
    fn passa_da_profundidade(&self) -> bool {
        match self {
            Secao::Tabela(tabela) => tabela
                .values()
                .any(|v| profundidade_passa(v.json(), MAX_PROFUNDIDADE_DO_MODELO_LIVRE)),
            Secao::Valor(v) => profundidade_passa(v.json(), MAX_PROFUNDIDADE_DO_MODELO_LIVRE),
        }
    }
}

impl Serialize for Secao {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Secao::Tabela(tabela) => {
                let mut mapa = s.serialize_map(Some(tabela.len()))?;
                for (chave, valor) in tabela.iter() {
                    mapa.serialize_entry(chave, valor)?;
                }
                mapa.end()
            }
            Secao::Valor(valor) => valor.serialize(s),
        }
    }
}

impl<'de> Deserialize<'de> for Secao {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Value::deserialize(d).map(Secao::de_json)
    }
}

/// A geometria de um modelo livre: a versão (`formato`) e as seções do núcleo.
#[derive(Clone, Debug, PartialEq)]
pub struct GeometriaLivre {
    pub formato: u32,
    pub secoes: BTreeMap<String, Secao>,
}

impl GeometriaLivre {
    /// Geometria vazia no formato atual.
    pub fn vazia() -> Self {
        GeometriaLivre {
            formato: FORMATO_GEOMETRIA_LIVRE,
            secoes: BTreeMap::new(),
        }
    }

    /// Quantos elementos a geometria tem (ver [`MAX_ELEMENTOS_DO_MODELO_LIVRE`]).
    pub fn elementos(&self) -> usize {
        self.secoes
            .values()
            .fold(0usize, |total, s| total.saturating_add(s.elementos()))
    }

    /// Quantos bytes de JSON a geometria ocupa no arquivo (a conta é a da escrita, sem guardar o texto).
    pub fn bytes_json(&self) -> usize {
        let mut contagem = Contagem(0);
        // Escrever num contador nunca falha; se um dia falhar, vale o que já foi contado.
        let _ = serde_json::to_writer(&mut contagem, self);
        contagem.0
    }

    /// Se algum valor da geometria passa de [`MAX_PROFUNDIDADE_DO_MODELO_LIVRE`].
    pub fn passa_da_profundidade(&self) -> bool {
        self.secoes.values().any(Secao::passa_da_profundidade)
    }

    /// Põe a seção `nome` (`Some`) ou tira (`None`).
    pub(crate) fn definir_secao(&mut self, nome: &str, secao: Option<Secao>) {
        match secao {
            Some(s) => {
                self.secoes.insert(nome.to_owned(), s);
            }
            None => {
                self.secoes.remove(nome);
            }
        }
    }

    /// Põe o valor da célula (`Some`) ou tira (`None`). Devolve `false` se a seção não existe ou
    /// não é tabela (quem chama confere antes).
    pub(crate) fn definir_celula(
        &mut self,
        nome: &str,
        chave: &str,
        valor: Option<ValorLivre>,
    ) -> bool {
        match self.secoes.get_mut(nome) {
            Some(Secao::Tabela(tabela)) => {
                let tabela = Arc::make_mut(tabela);
                match valor {
                    Some(v) => {
                        tabela.insert(chave.to_owned(), v);
                    }
                    None => {
                        tabela.remove(chave);
                    }
                }
                true
            }
            _ => false,
        }
    }
}

impl Serialize for GeometriaLivre {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut mapa = s.serialize_map(Some(1 + self.secoes.len()))?;
        mapa.serialize_entry("formato", &self.formato)?;
        for (nome, secao) in &self.secoes {
            mapa.serialize_entry(nome, secao)?;
        }
        mapa.end()
    }
}

impl<'de> Deserialize<'de> for GeometriaLivre {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let mut mapa: BTreeMap<String, Value> = BTreeMap::deserialize(d)?;
        let formato = mapa
            .remove("formato")
            .ok_or_else(|| D::Error::missing_field("formato"))?;
        let formato: u32 = serde_json::from_value(formato).map_err(D::Error::custom)?;
        let secoes = mapa
            .into_iter()
            .map(|(nome, valor)| (nome, Secao::de_json(valor)))
            .collect();
        Ok(GeometriaLivre { formato, secoes })
    }
}

/// Um objeto de modelo livre no projeto: onde está, como se chama, onde está colocado e a geometria.
///
/// No arquivo a geometria vai em entrada própria (`modelos_livres/<id>.json`); o resto fica no
/// `projeto.json`. Ver `arquivo`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ObjetoLivre {
    pub ambiente: Id<Ambiente>,
    pub nome: String,
    pub posicao: Transformacao,
    pub geometria: GeometriaLivre,
    /// Ausente no JSON vale vazia; vazia não é gravada.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub etiquetas: Vec<Id<Etiqueta>>,
}

/// Escritor que só conta os bytes.
struct Contagem(usize);

impl io::Write for Contagem {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0 = self.0.saturating_add(bytes.len());
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Se o valor JSON tem profundidade maior que `restante` (um escalar nunca passa; cada
/// array ou objeto consome um nível). A recursão para no teto, então não cresce sem limite.
fn profundidade_passa(valor: &Value, restante: usize) -> bool {
    match valor {
        Value::Array(itens) => {
            restante == 0 || itens.iter().any(|v| profundidade_passa(v, restante - 1))
        }
        Value::Object(mapa) => {
            restante == 0 || mapa.values().any(|v| profundidade_passa(v, restante - 1))
        }
        _ => false,
    }
}
