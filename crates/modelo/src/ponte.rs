//! A ponte com o arquiteto: o arquivo 3D que ele mandou (remessa), a ligação de cada bloco a um
//! móvel do projeto (item), as justificativas das diferenças e as aprovações.
//!
//! As tabelas guardam o que foi recebido e decidido. A conta do encaixe da malha travada e a
//! limpeza do que some estão em `transacao/ponte.rs`; as regras de cada campo, em
//! `validacao/ponte.rs`.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::desenho2d::Vetor3D;
use crate::geometria::Transformacao;
use crate::id::Id;
use crate::indice_de_blocos::{ErroDoIndice, IndiceDeBlocos};
use crate::malha::{ArquivoRecebido, Eixo, ObjetoMalha, Recurso};
use crate::medida::Medida;
use crate::movel::Movel;
use crate::projeto::{Projeto, VistaProjeto};

/// Extensão do recurso que guarda o índice de blocos (`recursos/<sha256>.json`).
pub const EXTENSAO_DO_INDICE: &str = "json";
/// Quantos caracteres cabem em nome de pessoa (quem mandou, quem conferiu).
pub const MAX_CARACTERES_DA_PESSOA: usize = 200;
/// Quantos caracteres cabem em texto livre da ponte (observação, justificativa).
pub const MAX_CARACTERES_DO_TEXTO_DA_PONTE: usize = 2_000;
/// Quantas remessas cabem no projeto.
pub const MAX_REMESSAS: usize = 200;

/// Arquivo 3D recebido do arquiteto, com o encaixe dele na obra.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Remessa {
    /// A impressão digital do arquivo que chegou.
    pub arquivo: ArquivoRecebido,
    /// Data do recebimento, AAAA-MM-DD, informada por quem importa.
    pub data: String,
    /// Quem mandou. Pode ser vazio.
    pub de_quem: String,
    /// Observação livre. Pode ser vazia e aceita quebra de linha.
    pub observacao: String,
    /// A remessa que esta substitui, se houver.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub substitui: Option<Id<Remessa>>,
    /// O objeto que mostra a malha deste arquivo. `None` quer dizer sem imagem.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub malha: Option<Id<ObjetoMalha>>,
    /// Em mm, nos eixos do projeto (Z para cima): ponto no arquivo original = ponto da malha guardada
    /// + deslocamento.
    pub deslocamento: Vetor3D,
    /// Leva o ponto do arquivo original (mm, Z para cima) à obra, em coordenadas absolutas. Só giro
    /// em Z.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encaixe: Option<Transformacao>,
    /// A malha fica presa ao encaixe. Só vale com `encaixe`.
    pub travada: bool,
    /// O recurso do índice de blocos (ver [`crate::IndiceDeBlocos`]).
    pub indice: Id<Recurso>,
    /// Quantos blocos o arquivo tem.
    pub quantidade_de_blocos: u32,
    /// Os blocos que a marcenaria marcou, em ordem crescente e sem repetição.
    pub blocos_da_marcenaria: Vec<u32>,
}

impl Remessa {
    /// Posição absoluta na obra da malha guardada: encaixe ∘ translação(deslocamento). `None` sem
    /// encaixe.
    pub fn posicao_da_malha_na_obra(&self) -> Option<Transformacao> {
        let d = self.deslocamento;
        self.encaixe
            .map(|encaixe| encaixe.compor(&Transformacao::translacao(d.x, d.y, d.z)))
    }

    /// Se o bloco (sua posição em `blocos`) foi marcado como marcenaria. Busca binária.
    pub fn e_da_marcenaria(&self, bloco: u32) -> bool {
        self.blocos_da_marcenaria.binary_search(&bloco).is_ok()
    }

    /// Confere a remessa contra o índice de blocos dela: a quantidade de blocos tem que ser a do
    /// índice, e nenhum bloco marcado pode estar dentro de outro marcado. Sem pânico.
    pub fn conferir_com_indice(&self, indice: &IndiceDeBlocos) -> Result<(), ErroDoIndice> {
        let n = indice.blocos.len();
        if self.quantidade_de_blocos as usize != n {
            return Err(ErroDoIndice::Invalido {
                bloco: None,
                motivo: "a quantidade de blocos não é a da remessa",
            });
        }
        let mut marcado = vec![false; n];
        for b in &self.blocos_da_marcenaria {
            if let Some(marca) = marcado.get_mut(*b as usize) {
                *marca = true;
            }
        }
        // `coberto[i]`: algum bloco que contém o `i` está marcado. Pai vem antes do filho.
        let mut coberto = vec![false; n];
        for (i, bloco) in indice.blocos.iter().enumerate() {
            let dentro_de_marcado = bloco.pai.is_some_and(|pai| {
                let p = pai as usize;
                marcado.get(p).copied().unwrap_or(false) || coberto.get(p).copied().unwrap_or(false)
            });
            if let Some(c) = coberto.get_mut(i) {
                *c = dentro_de_marcado;
            }
            if dentro_de_marcado && marcado.get(i).copied().unwrap_or(false) {
                return Err(ErroDoIndice::Invalido {
                    bloco: Some(i),
                    motivo: "bloco marcado dentro de outro marcado",
                });
            }
        }
        Ok(())
    }
}

/// Um bloco: a posição dele em `IndiceDeBlocos::blocos` da remessa.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct RefBloco {
    /// A remessa de onde o bloco vem.
    pub remessa: Id<Remessa>,
    /// A posição do bloco no índice da remessa.
    pub bloco: u32,
}

/// Um item da conferência: os blocos da remessa e os móveis do projeto que os representam.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ItemDaPonte {
    /// Pelo menos um bloco.
    pub blocos: Vec<RefBloco>,
    /// Os móveis do projeto que este item cobre. Pode ser vazio.
    pub moveis: Vec<Id<Movel>>,
}

/// De quem é a justificativa: um item, um móvel ou um bloco.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "alvo", rename_all = "snake_case")]
pub enum AlvoDaJustificativa {
    /// Um item da conferência.
    Item { item: Id<ItemDaPonte> },
    /// Um móvel do projeto.
    Movel { movel: Id<Movel> },
    /// Um bloco de uma remessa.
    Bloco { remessa: Id<Remessa>, bloco: u32 },
}

/// Qual é a diferença que a justificativa explica.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum TipoDeDiferenca {
    /// Medida fora da tolerância, num eixo.
    Medida { eixo: Eixo },
    /// Posição fora da tolerância, num eixo.
    Posicao { eixo: Eixo },
    /// Vão no conjunto.
    VaoNoConjunto,
    /// Falta fazer.
    FaltaFazer,
    /// Sobra no projeto (só para móvel).
    AMais,
    /// Sem bloco correspondente.
    SemBloco,
}

/// A justificativa de uma diferença, escrita por uma pessoa.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct JustificativaDaPonte {
    /// A quem a justificativa se refere.
    pub alvo: AlvoDaJustificativa,
    /// Qual diferença ela explica.
    pub diferenca: TipoDeDiferenca,
    /// A impressão dos valores comparados. Se mudar, a linha reabre para conferir.
    pub impressao: String,
    /// O texto da justificativa.
    pub texto: String,
    /// Data, AAAA-MM-DD.
    pub data: String,
    /// Quem escreveu.
    pub por: String,
}

/// Uma remessa como estava quando o arquiteto aprovou.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RemessaAprovada {
    /// A remessa aprovada. Pode não existir mais: a aprovação é um registro histórico.
    pub remessa: Id<Remessa>,
    /// O nome do arquivo na hora da aprovação.
    pub nome: String,
    /// O SHA-256 do arquivo na hora da aprovação.
    pub sha256: String,
}

/// Um móvel como estava quando o arquiteto aprovou. Pode não existir mais.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MovelAprovado {
    /// O móvel aprovado. Pode não existir mais.
    pub movel: Id<Movel>,
    /// O nome do móvel na hora da aprovação.
    pub nome: String,
    /// O número do móvel na hora da aprovação.
    pub numero: u32,
    /// A impressão da fabricação na hora da aprovação.
    pub impressao_de_fabricacao: String,
    /// A impressão do conferido na hora da aprovação.
    pub impressao_do_conferido: String,
}

/// A aprovação do arquiteto: o que foi aprovado, com qual tolerância e em qual versão das impressões.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AprovacaoDaPonte {
    /// Data da aprovação, AAAA-MM-DD.
    pub data: String,
    /// Quem aprovou.
    pub por: String,
    /// As remessas aprovadas. Pelo menos uma.
    pub remessas: Vec<RemessaAprovada>,
    /// Tolerância usada na conferência, de 0 a 1000 mm.
    pub tolerancia: Medida,
    /// A versão das impressões usada na conferência.
    pub versao_das_impressoes: u32,
    /// Os móveis aprovados.
    pub moveis: Vec<MovelAprovado>,
}

impl<'a> VistaProjeto<'a> {
    /// A remessa que mostra a malha, se ela é a referência de alguém.
    pub fn remessa_da_malha(self, malha: Id<ObjetoMalha>) -> Option<(Id<Remessa>, &'a Remessa)> {
        self.remessas().iter().find(|(_, r)| r.malha == Some(malha))
    }

    /// A mesma, só se está travada.
    pub fn remessa_travada_da_malha(
        self,
        malha: Id<ObjetoMalha>,
    ) -> Option<(Id<Remessa>, &'a Remessa)> {
        self.remessa_da_malha(malha).filter(|(_, r)| r.travada)
    }

    /// Se outra remessa a substitui.
    pub fn remessa_substituida(self, remessa: Id<Remessa>) -> bool {
        self.remessas()
            .iter()
            .any(|(_, r)| r.substitui == Some(remessa))
    }

    /// As malhas que mostram um arquivo do arquiteto (a `malha` de cada remessa). Sem remessa, vazio.
    pub fn malhas_do_arquiteto(self) -> BTreeSet<Id<ObjetoMalha>> {
        self.remessas()
            .iter()
            .filter_map(|(_, r)| r.malha)
            .collect()
    }
}

impl Projeto {
    /// Veja [`VistaProjeto::malhas_do_arquiteto`].
    pub fn malhas_do_arquiteto(&self) -> BTreeSet<Id<ObjetoMalha>> {
        self.vista().malhas_do_arquiteto()
    }

    /// A remessa que mostra a malha, se ela é a referência de alguém.
    pub fn remessa_da_malha(&self, malha: Id<ObjetoMalha>) -> Option<(Id<Remessa>, &Remessa)> {
        self.vista().remessa_da_malha(malha)
    }

    /// A mesma, só se está travada.
    pub fn remessa_travada_da_malha(
        &self,
        malha: Id<ObjetoMalha>,
    ) -> Option<(Id<Remessa>, &Remessa)> {
        self.vista().remessa_travada_da_malha(malha)
    }

    /// Se outra remessa a substitui.
    pub fn remessa_substituida(&self, remessa: Id<Remessa>) -> bool {
        self.vista().remessa_substituida(remessa)
    }
}
