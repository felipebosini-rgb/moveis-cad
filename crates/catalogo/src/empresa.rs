//! O catálogo da empresa: as chapas, fitas e ferragens que ela usa, fora de qualquer projeto.
//!
//! O projeto guarda **cópias** dos itens que usa, com a revisão (ver o modelo do projeto);
//! mudar o catálogo não altera projeto antigo. Este tipo é o catálogo "vivo", gravado em JSON
//! pelo programa e alimentado pela planilha ([`crate::planilha`]).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use modelo::{Conferencia, ItemFerragem, Material, Projeto, TipoMaterial};
use serde::{Deserialize, Serialize};

use crate::tabelas::{RascunhoDeTabela, regra_com_tabelas, tabelas_da_regra};

/// Versão do formato do arquivo JSON do catálogo. Sobe quando o formato muda de um jeito que
/// um programa antigo leria errado.
pub const VERSAO_DO_FORMATO: u32 = 1;

/// Nome do sistema de orçamento nos `codigos_externos` (o Marcenaria App).
pub const SISTEMA_MARCENARIA_APP: &str = "marcenaria_app";

/// O catálogo da empresa.
///
/// Chapas e fitas são [`Material`]s e dividem o mesmo espaço de códigos; as ferragens têm o
/// delas. O código é a chave: dois itens do mesmo espaço não têm o mesmo código.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CatalogoDaEmpresa {
    #[serde(default = "versao_atual")]
    pub versao: u32,
    pub materiais: Vec<Material>,
    pub itens: Vec<ItemFerragem>,
    /// A última revisão dos itens que **saíram** do catálogo (chave `m:<código>` para chapa e
    /// fita, `f:<código>` para ferragem). Se o código voltar, a revisão continua dali e nunca
    /// se repete o par código e revisão com outro conteúdo. Vazio enquanto nada saiu.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub revisoes_de_removidos: BTreeMap<String, u32>,
}

fn versao_atual() -> u32 {
    VERSAO_DO_FORMATO
}

impl Default for CatalogoDaEmpresa {
    fn default() -> Self {
        CatalogoDaEmpresa {
            versao: VERSAO_DO_FORMATO,
            materiais: Vec::new(),
            itens: Vec::new(),
            revisoes_de_removidos: BTreeMap::new(),
        }
    }
}

/// Por que o catálogo não pôde ser lido ou não vale.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ErroCatalogo {
    /// O JSON está estragado.
    JsonInvalido(String),
    /// O arquivo foi gravado por uma versão mais nova do programa.
    VersaoNova { do_arquivo: u32, conhecida: u32 },
    /// O conteúdo não vale (código repetido, regra de furação impossível...).
    Invalido(String),
}

impl fmt::Display for ErroCatalogo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroCatalogo::JsonInvalido(m) => write!(f, "o catálogo está estragado: {m}"),
            ErroCatalogo::VersaoNova {
                do_arquivo,
                conhecida,
            } => write!(
                f,
                "o catálogo foi gravado por uma versão mais nova do programa (formato \
                 {do_arquivo}; esta versão entende até o {conhecida})"
            ),
            ErroCatalogo::Invalido(m) => write!(f, "o catálogo não vale: {m}"),
        }
    }
}

impl std::error::Error for ErroCatalogo {}

impl CatalogoDaEmpresa {
    /// Lê o catálogo do JSON e confere o conteúdo.
    pub fn de_json(texto: &str) -> Result<Self, ErroCatalogo> {
        let c: CatalogoDaEmpresa =
            serde_json::from_str(texto).map_err(|e| ErroCatalogo::JsonInvalido(e.to_string()))?;
        if c.versao > VERSAO_DO_FORMATO {
            return Err(ErroCatalogo::VersaoNova {
                do_arquivo: c.versao,
                conhecida: VERSAO_DO_FORMATO,
            });
        }
        c.validar().map_err(ErroCatalogo::Invalido)?;
        Ok(c)
    }

    /// O JSON do catálogo, legível (uma linha por campo).
    pub fn para_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("o catálogo sempre vira JSON")
    }

    /// O material de código dado (chapa ou fita).
    pub fn material(&self, codigo: &str) -> Option<&Material> {
        self.materiais.iter().find(|m| m.codigo == codigo)
    }

    /// O item de ferragem de código dado.
    pub fn item(&self, codigo: &str) -> Option<&ItemFerragem> {
        self.itens.iter().find(|i| i.codigo == codigo)
    }

    /// As chapas, na ordem do catálogo.
    pub fn chapas(&self) -> impl Iterator<Item = &Material> {
        self.materiais.iter().filter(|m| m.e_chapa())
    }

    /// As fitas, na ordem do catálogo.
    pub fn fitas(&self) -> impl Iterator<Item = &Material> {
        self.materiais.iter().filter(|m| m.e_fita())
    }

    /// Os sistemas de código que algum item usa (chapa, fita ou ferragem), sem repetir, em ordem
    /// alfabética pela chave ([`chave_do_sistema`]). Um sistema com código em branco não conta.
    /// A grafia é a que os itens usam; dois itens com grafias diferentes da mesma chave dão duas
    /// entradas (quem mostra a lista escolhe a do catálogo).
    pub fn sistemas(&self) -> Vec<String> {
        let nomes: BTreeSet<&str> = self
            .materiais
            .iter()
            .map(|m| &m.codigos_externos)
            .chain(self.itens.iter().map(|i| &i.codigos_externos))
            .flat_map(|mapa| {
                mapa.iter()
                    .filter(|(_, codigo)| !codigo.trim().is_empty())
                    .map(|(sistema, _)| sistema.as_str())
            })
            .collect();
        let mut lista: Vec<String> = nomes.into_iter().map(str::to_owned).collect();
        lista.sort_by(|a, b| {
            chave_do_sistema(a)
                .cmp(&chave_do_sistema(b))
                .then_with(|| a.cmp(b))
        });
        lista
    }

    /// Marca (ou desmarca, com `None`) a conferência da furação da ferragem de código dado. A
    /// revisão e o resto do item não mudam. Código inexistente e ferragem que não fura
    /// ([`crate::ficha::fura`]: sem usinagem ou tubo do cabideiro) são recusados, com a frase que
    /// a tela mostra.
    pub fn definir_conferencia(
        &mut self,
        codigo: &str,
        conferencia: Option<Conferencia>,
    ) -> Result<(), String> {
        let item = self
            .itens
            .iter_mut()
            .find(|i| i.codigo == codigo)
            .ok_or_else(|| format!("o código {codigo:?} não está no catálogo"))?;
        if !crate::ficha::fura(&item.regra) {
            return Err(format!(
                "a ferragem {:?} não fura nada: não há furação a conferir",
                item.nome
            ));
        }
        item.conferido_em = conferencia;
        Ok(())
    }

    /// Troca as tabelas da regra do item de código dado (a profundidade do tambor e as de
    /// quantidade), no formato da tela ([`tabelas_da_regra`]). Igual ao que já está, `Ok(false)`
    /// sem validar nada: catálogo antigo com valor fora dos limites abre e fecha sem erro. Mudou:
    /// a revisão sobe, a conferência se apaga e o resto do item não muda (`Ok(true)`). Código
    /// inexistente, ferragem sem tabela e linha recusada devolvem `Err` e não mudam nada.
    pub fn editar_tabelas(
        &mut self,
        codigo: &str,
        rascunho: &[RascunhoDeTabela],
    ) -> Result<bool, String> {
        let item = self
            .itens
            .iter_mut()
            .find(|i| i.codigo == codigo)
            .ok_or_else(|| format!("o código {codigo:?} não está no catálogo"))?;
        if tabelas_da_regra(&item.regra).is_empty() {
            return Err(format!(
                "a ferragem {:?} não tem tabela a editar",
                item.nome
            ));
        }
        if rascunho == tabelas_da_regra(&item.regra).as_slice() {
            return Ok(false);
        }
        let regra = regra_com_tabelas(&item.regra, rascunho)?;
        if regra == item.regra {
            return Ok(false);
        }
        let mut novo = item.clone();
        novo.regra = regra;
        validar_item(&novo)?;
        novo.revisao = item.revisao.saturating_add(1);
        novo.conferido_em = None;
        *item = novo;
        Ok(true)
    }

    /// Quem conferiu por último: o `por` da conferência de data mais recente. Empate de data: a
    /// última na ordem do catálogo.
    pub fn ultimo_conferente(&self) -> Option<&str> {
        self.itens
            .iter()
            .filter_map(|i| i.conferido_em.as_ref())
            .max_by(|a, b| a.data.cmp(&b.data))
            .map(|c| c.por.as_str())
    }

    /// Confere o catálogo inteiro: códigos não vazios e sem repetição, fita que combina com
    /// uma chapa que existe, e cada item aceito pelo modelo do projeto (a mesma conferência
    /// que a transação faz ao copiar o item para o projeto).
    pub fn validar(&self) -> Result<(), String> {
        let mut vistos = BTreeSet::new();
        for m in &self.materiais {
            if m.codigo.trim().is_empty() {
                return Err(format!("o material {:?} está sem código", m.nome));
            }
            if !vistos.insert(m.codigo.as_str()) {
                return Err(format!(
                    "o código {:?} aparece em mais de um material",
                    m.codigo
                ));
            }
            if let TipoMaterial::Fita {
                combina_com: Some(chapa),
                ..
            } = &m.tipo
                && !self.chapas().any(|c| &c.codigo == chapa)
            {
                return Err(format!(
                    "a fita {:?} combina com {chapa:?}, que não é uma chapa do catálogo",
                    m.codigo
                ));
            }
            validar_material(m).map_err(|e| format!("material {:?}: {e}", m.codigo))?;
        }
        let mut vistos = BTreeSet::new();
        for i in &self.itens {
            if i.codigo.trim().is_empty() {
                return Err(format!("a ferragem {:?} está sem código", i.nome));
            }
            if !vistos.insert(i.codigo.as_str()) {
                return Err(format!(
                    "o código {:?} aparece em mais de uma ferragem",
                    i.codigo
                ));
            }
            validar_item(i).map_err(|e| format!("ferragem {:?}: {e}", i.codigo))?;
        }
        Ok(())
    }
}

/// A chave com que dois nomes de sistema de código são o mesmo sistema: sem espaço nas pontas,
/// com os espaços repetidos juntados, em minúsculas e sem acento. Parênteses e pontuação ficam:
/// `Leo (SP)` e `Leo (Campinas)` são sistemas diferentes. (Não é a [`normalizar`] da planilha, que
/// apaga os parênteses.)
///
/// [`normalizar`]: crate::planilha::normalizar
pub fn chave_do_sistema(nome: &str) -> String {
    nome.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
        .chars()
        .map(sem_acento)
        .collect()
}

/// A letra sem acento (minúscula; quem chama já a pôs em minúscula).
pub(crate) fn sem_acento(c: char) -> char {
    match c {
        'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        c => c,
    }
}

/// A chave que é o Marcenaria App (`marcenaria app` ou `marcenaria_app`): a que vale
/// [`SISTEMA_MARCENARIA_APP`] na planilha.
pub fn e_marcenaria_app(chave: &str) -> bool {
    chave == "marcenaria app" || chave == SISTEMA_MARCENARIA_APP
}

/// Os códigos de um item em outros sistemas, em ordem de sistema (pela chave), como "Leo (SP) L-1".
/// O Marcenaria App aparece com o nome dele. `None` se o item não tem nenhum.
pub fn texto_dos_codigos_externos(codigos: &BTreeMap<String, String>) -> Option<String> {
    let mut pares: Vec<(&String, &String)> = codigos
        .iter()
        .filter(|(_, codigo)| !codigo.trim().is_empty())
        .collect();
    if pares.is_empty() {
        return None;
    }
    pares.sort_by(|(a, _), (b, _)| {
        chave_do_sistema(a)
            .cmp(&chave_do_sistema(b))
            .then_with(|| a.cmp(b))
    });
    Some(
        pares
            .iter()
            .map(|(sistema, codigo)| format!("{} {codigo}", nome_do_sistema(sistema)))
            .collect::<Vec<_>>()
            .join(", "),
    )
}

/// O nome de um sistema como a pessoa o lê (o Marcenaria App tem o nome dele).
pub fn nome_do_sistema(sistema: &str) -> &str {
    if e_marcenaria_app(&chave_do_sistema(sistema)) {
        "Marcenaria App"
    } else {
        sistema
    }
}

/// Mesma medida de material: chapa com a mesma espessura, comprimento, largura e veio; fita com a
/// mesma largura e espessura. Outro tipo não tem medida que compare. É a regra que decide se um
/// código de outro sistema vale para o item (a planilha e o `editor` usam esta mesma).
pub fn mesma_medida_material(a: &Material, b: &Material) -> bool {
    match (&a.tipo, &b.tipo) {
        (
            TipoMaterial::Chapa {
                espessura: e1,
                comprimento: c1,
                largura: l1,
                tem_veio: v1,
                ..
            },
            TipoMaterial::Chapa {
                espessura: e2,
                comprimento: c2,
                largura: l2,
                tem_veio: v2,
                ..
            },
        ) => e1 == e2 && c1 == c2 && l1 == l2 && v1 == v2,
        (
            TipoMaterial::Fita {
                largura: l1,
                espessura: e1,
                ..
            },
            TipoMaterial::Fita {
                largura: l2,
                espessura: e2,
                ..
            },
        ) => l1 == l2 && e1 == e2,
        (TipoMaterial::Outro, TipoMaterial::Outro) => true,
        _ => false,
    }
}

/// Mesma ferragem quanto à medida: regra de furação, unidade e peças por unidade.
pub fn mesma_medida_ferragem(a: &ItemFerragem, b: &ItemFerragem) -> bool {
    a.regra == b.regra && a.unidade == b.unidade && a.pecas_por_unidade == b.pecas_por_unidade
}

/// O modelo do projeto aceita este material? (Insere num projeto de rascunho.)
pub fn validar_material(material: &Material) -> Result<(), String> {
    let mut rascunho = Projeto::novo("validação");
    rascunho
        .transacao("validar", |tx| {
            tx.inserir(material.clone());
            Ok(())
        })
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// O modelo do projeto aceita este item de ferragem (medidas e tabelas da regra)?
pub fn validar_item(item: &ItemFerragem) -> Result<(), String> {
    let mut rascunho = Projeto::novo("validação");
    rascunho
        .transacao("validar", |tx| {
            tx.inserir(item.clone());
            Ok(())
        })
        .map(|_| ())
        .map_err(|e| e.to_string())
}
