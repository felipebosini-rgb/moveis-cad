//! Modelo livre (etapa 1B): o objeto de modelo livre guardado no projeto, com a geometria do núcleo
//! SketchCraft em seções, sem o pacote `modelo` depender do núcleo.
//!
//! A geometria é o JSON do núcleo, dividido em seções: cada campo de primeiro nível dele é uma
//! seção. Se o valor é um objeto JSON (`vertices`, `edges`, `faces`, `groups`, `materials`...), a
//! seção é uma [`Secao::Tabela`] chave -> valor; senão é uma [`Secao::Valor`] (`next_id`,
//! `active_group`, `units`...). No JSON, a geometria é um objeto só: `"formato"` e, depois, uma
//! chave por seção. O texto é o do núcleo (objeto aninhado normal), com o `formato` a mais.
//!
//! **Representação do valor (medida, PR 1B).** Cada célula e cada seção simples guarda o **texto
//! JSON canônico** (compacto, chaves em ordem) num `Arc<str>` ([`ValorLivre`]). A alternativa era
//! guardar um `serde_json::Value` atrás de um `Arc`: com 200 mil entidades, o `Value` ocupa 152 MiB
//! reais (cerca de 800 B por entidade) contra 21,3 MiB do texto (ver a medição em
//! `modelo_livre/tests/medicao.rs` e o relatório). O JSON do arquivo e do diário continua igual: o
//! `Serialize` reparseia o texto para o escritor, e [`GeometriaLivre::escrever_json`] escreve o
//! texto direto, sem reparsear, num escritor qualquer. É o conteúdo de `modelos_livres/<id>.json`,
//! que o salvar grava assim (ver `arquivo`).
//!
//! **Igualdade.** Dois valores são iguais quando o texto canônico é igual. Isso é a igualdade do
//! JSON, com uma exceção: `-0.0` e `0.0` têm textos diferentes e são diferentes aqui (antes eram
//! iguais como `Value`). Na geometria é inofensivo (o núcleo grava os dois zeros de forma
//! distinta, e a troca só do sinal do zero gera um registro a mais, nunca um registro a menos).
//!
//! **O que este pacote confere e o que não confere.** Aqui: o formato, a forma (seções, valores),
//! os tetos de elementos, de bytes JSON e de profundidade, o ambiente, as etiquetas, o nome e a
//! posição. O conteúdo geométrico (se o núcleo aceita a malha, se a topologia fecha, se a
//! coordenada está na faixa) é do `modelo_livre`, que é quem sabe o que o núcleo espera. Por isso
//! este pacote não importa o núcleo.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::sync::Arc;

use serde::de::Error as ErroDeSerializacao;
use serde::ser::{Error as _, SerializeMap};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;
use uuid::Uuid;

use crate::ambiente::Ambiente;
use crate::apresentacao::Etiqueta;
use crate::catalogo::Material;
use crate::geometria::Transformacao;
use crate::id::Id;

/// Prefixo do nome, na tabela `materials` do núcleo, da entrada que representa um material do projeto.
pub const PREFIXO_DO_MATERIAL_DO_PROJETO: &str = "mat-projeto:";

/// O nome, na tabela `materials` do núcleo, do material `id` do projeto: o prefixo e o UUID com hífens, minúsculo.
pub fn nome_do_material_do_projeto(id: Id<Material>) -> String {
    format!("{PREFIXO_DO_MATERIAL_DO_PROJETO}{}", id.uuid())
}

/// O material do projeto que um nome da tabela `materials` representa. `None` sem o prefixo ou com um UUID que não
/// seja a forma que [`nome_do_material_do_projeto`] escreve (minúsculo, com hífens): a conta é refeita e comparada.
pub fn material_do_projeto_pelo_nome(nome: &str) -> Option<Id<Material>> {
    let resto = nome.strip_prefix(PREFIXO_DO_MATERIAL_DO_PROJETO)?;
    let uuid = Uuid::parse_str(resto).ok()?;
    let id = Id::de_uuid(uuid);
    (nome_do_material_do_projeto(id) == nome).then_some(id)
}

/// Põe em `achados` os materiais do projeto citados no texto JSON: cada ocorrência do prefixo seguida de 36 bytes.
fn citar_materiais_no_texto(texto: &str, achados: &mut BTreeSet<Id<Material>>) {
    for (inicio, _) in texto.match_indices(PREFIXO_DO_MATERIAL_DO_PROJETO) {
        // `get` e não fatia direta: os 36 bytes podem cair no meio de um caractere
        let fim = inicio + PREFIXO_DO_MATERIAL_DO_PROJETO.len() + 36;
        if let Some(id) = texto
            .get(inicio..fim)
            .and_then(material_do_projeto_pelo_nome)
        {
            achados.insert(id);
        }
    }
}

/// Versão da geometria guardada (o `formato` do JSON). Muda só junto com a conversão do núcleo
/// (o que o `modelo_livre` grava e lê); um `formato` diferente deste é recusado.
pub const FORMATO_GEOMETRIA_LIVRE: u32 = 1;

/// Teto de elementos de um modelo livre: as entradas de todas as tabelas somadas, mais um por
/// seção simples. Acima disto o objeto não entra no projeto.
pub const MAX_ELEMENTOS_DO_MODELO_LIVRE: usize = 2_000_000;

/// Teto de bytes JSON da geometria de um objeto (o que o arquivo grava em `modelos_livres/<id>.json`,
/// compacto). Fica abaixo do limite de 32 MiB por entrada do iPad (e de 64 MiB por entrada do
/// pacote, no computador): um objeto que passa daqui não entra no projeto.
pub const MAX_BYTES_DO_MODELO_LIVRE: usize = 24 * 1024 * 1024;

/// Teto de bytes JSON somados de todos os modelos livres do projeto (a soma das entradas
/// `modelos_livres/<id>.json`).
///
/// **Conta do iPad** (`web::LIMITES_IPAD`): o total de JSON do arquivo é 64 MiB
/// (`max_total_json`), e o `projeto.json` pode ter 32 MiB (`max_entrada_json`). Sobram 32 MiB, mas o
/// `manifesto.json` também conta no total, com a reserva de 4 KiB de `arquivo::RESERVA_DO_MANIFESTO`.
/// Logo: 64 MiB − 32 MiB − 4 KiB = 32 MiB − 4 KiB. Os desenhos 2D (`desenhos/<id>.json`) também são
/// JSON do mesmo total e não entram nesta conta: a tela que insere desenho confere isso (ver
/// `arquivo::ocupacao_json_com_desenho`), mas um modelo livre que entra depois não é conferido contra
/// os desenhos.
///
/// Recusado só quando uma transação do usuário **aumenta** a soma acima deste teto. Desfazer,
/// refazer e recuperação não conferem a soma (ver `validacao`): abrir um projeto que já passa daqui
/// não recusa, e voltar a um estado que já foi aceito também não.
pub const MAX_BYTES_DOS_MODELOS_LIVRES: usize = 32 * 1024 * 1024 - 4 * 1024;

/// Profundidade máxima de um valor da geometria (um valor escalar tem profundidade zero; cada
/// array ou objeto aninhado soma um).
pub const MAX_PROFUNDIDADE_DO_MODELO_LIVRE: usize = 64;

/// Valor de uma célula ou de uma seção simples: o texto JSON canônico (compacto, chaves em ordem)
/// num `Arc<str>`. Clonar é barato; a igualdade é a do texto (ver a documentação do módulo).
#[derive(Clone, Debug)]
pub struct ValorLivre(Arc<str>);

impl ValorLivre {
    /// Valor a partir de um JSON. Escrever um `Value` como texto não falha.
    pub fn novo(valor: Value) -> Self {
        let texto = serde_json::to_string(&valor).expect("um Value sempre se escreve como JSON");
        ValorLivre(Arc::from(texto))
    }

    /// O texto JSON canônico guardado.
    pub fn texto(&self) -> &str {
        &self.0
    }

    /// O JSON guardado, como árvore. Falha só se o texto não for JSON (não acontece com um valor
    /// que passou por [`novo`](Self::novo) ou pela leitura).
    pub fn valor(&self) -> Result<Value, serde_json::Error> {
        serde_json::from_str(&self.0)
    }
}

impl PartialEq for ValorLivre {
    fn eq(&self, outro: &Self) -> bool {
        Arc::ptr_eq(&self.0, &outro.0) || self.0 == outro.0
    }
}

/// A igualdade do texto é total, então vale `Eq`. Com ele, o `Arc<BTreeMap>` de cada tabela da geometria
/// (`Secao::Tabela`) compara o ponteiro antes de percorrer as células: a mesma geometria sai igual sem custo.
impl Eq for ValorLivre {}

impl Serialize for ValorLivre {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        if s.is_human_readable() {
            // JSON: o texto volta a ser a árvore, e o arquivo e o diário ficam aninhados.
            let valor = serde_json::from_str::<Value>(&self.0).map_err(S::Error::custom)?;
            valor.serialize(s)
        } else {
            // O contador de bytes (`tamanho`) não é legível por humanos: conta o texto como ele
            // fica na memória, que é o que a estimativa do histórico precisa.
            s.serialize_bytes(self.0.as_bytes())
        }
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
    pub fn de_json(valor: Value) -> Self {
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
                .any(|v| texto_passa_da_profundidade(v.texto())),
            Secao::Valor(v) => texto_passa_da_profundidade(v.texto()),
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

    /// Quantos bytes de JSON a geometria ocupa no arquivo (compacto, a conta é a da escrita, sem
    /// guardar o texto).
    pub fn bytes_json(&self) -> usize {
        let mut contagem = Contagem(0);
        // Escrever num contador nunca falha; se um dia falhar, vale o que já foi contado.
        let _ = self.escrever_json(&mut contagem);
        contagem.0
    }

    /// Escreve a geometria como JSON compacto, com o texto canônico de cada célula (sem reparsear).
    /// É o conteúdo de `modelos_livres/<id>.json`. As chaves saem em ordem alfabética, `formato`
    /// incluído, como a árvore `Value` as escreve: os bytes são os mesmos que o salvar gravava pela
    /// árvore.
    pub fn escrever_json<W: io::Write>(&self, w: &mut W) -> io::Result<()> {
        w.write_all(b"{")?;
        let mut primeira = true;
        let mut formato_escrito = false;
        for (nome, secao) in &self.secoes {
            if !formato_escrito && nome.as_str() > "formato" {
                self.escrever_formato(w, &mut primeira)?;
                formato_escrito = true;
            }
            separar_chave(w, &mut primeira)?;
            serde_json::to_writer(&mut *w, nome)?;
            w.write_all(b":")?;
            match secao {
                Secao::Tabela(tabela) => {
                    w.write_all(b"{")?;
                    for (i, (chave, valor)) in tabela.iter().enumerate() {
                        if i > 0 {
                            w.write_all(b",")?;
                        }
                        serde_json::to_writer(&mut *w, chave)?;
                        w.write_all(b":")?;
                        w.write_all(valor.texto().as_bytes())?;
                    }
                    w.write_all(b"}")?;
                }
                Secao::Valor(valor) => w.write_all(valor.texto().as_bytes())?,
            }
        }
        if !formato_escrito {
            self.escrever_formato(w, &mut primeira)?;
        }
        w.write_all(b"}")
    }

    /// A chave `formato`, com a vírgula antes se não é a primeira.
    fn escrever_formato<W: io::Write>(&self, w: &mut W, primeira: &mut bool) -> io::Result<()> {
        separar_chave(w, primeira)?;
        write!(w, "\"formato\":{}", self.formato)
    }

    /// O JSON compacto da geometria, em bytes (ver [`escrever_json`](Self::escrever_json)).
    pub fn json_compacto(&self) -> Vec<u8> {
        let mut bytes = Vec::new();
        // Escrever num `Vec` não falha.
        let _ = self.escrever_json(&mut bytes);
        bytes
    }

    /// Se algum valor da geometria passa de [`MAX_PROFUNDIDADE_DO_MODELO_LIVRE`].
    pub fn passa_da_profundidade(&self) -> bool {
        self.secoes.values().any(Secao::passa_da_profundidade)
    }

    /// Os materiais do projeto que a geometria cita: as chaves da tabela `materials` e as ocorrências do prefixo no
    /// texto dos valores de `definitions` (os componentes têm tabela própria, em qualquer profundidade). Pode trazer
    /// material a mais, nunca a menos; não analisa o JSON.
    pub fn materiais_do_projeto(&self) -> BTreeSet<Id<Material>> {
        let mut achados = BTreeSet::new();
        if let Some(Secao::Tabela(tabela)) = self.secoes.get("materials") {
            achados.extend(
                tabela
                    .keys()
                    .filter_map(|k| material_do_projeto_pelo_nome(k)),
            );
        }
        match self.secoes.get("definitions") {
            Some(Secao::Tabela(tabela)) => {
                for valor in tabela.values() {
                    citar_materiais_no_texto(valor.texto(), &mut achados);
                }
            }
            Some(Secao::Valor(valor)) => citar_materiais_no_texto(valor.texto(), &mut achados),
            None => {}
        }
        achados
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

/// Escreve a vírgula que separa uma chave da anterior (nenhuma antes da primeira).
fn separar_chave<W: io::Write>(w: &mut W, primeira: &mut bool) -> io::Result<()> {
    if !*primeira {
        w.write_all(b",")?;
    }
    *primeira = false;
    Ok(())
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

/// Se o texto JSON canônico tem um objeto ou array aninhado no nível
/// [`MAX_PROFUNDIDADE_DO_MODELO_LIVRE`] ou mais fundo (um escalar nunca passa; cada array ou
/// objeto consome um nível). Anda pelo texto sem reparsear: conta os colchetes abertos, ignorando
/// o que está dentro de textos entre aspas.
fn texto_passa_da_profundidade(texto: &str) -> bool {
    let mut abertos = 0usize;
    let mut dentro_de_texto = false;
    let mut escapado = false;
    for byte in texto.bytes() {
        if dentro_de_texto {
            if escapado {
                escapado = false;
            } else if byte == b'\\' {
                escapado = true;
            } else if byte == b'"' {
                dentro_de_texto = false;
            }
            continue;
        }
        match byte {
            b'"' => dentro_de_texto = true,
            b'{' | b'[' => {
                if abertos >= MAX_PROFUNDIDADE_DO_MODELO_LIVRE {
                    return true;
                }
                abertos += 1;
            }
            b'}' | b']' => abertos = abertos.saturating_sub(1),
            _ => {}
        }
    }
    false
}
