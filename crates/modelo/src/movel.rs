//! Móvel e ferragem aplicada.

use serde::{Deserialize, Serialize};

use crate::ajuste::Ajuste;
use crate::ambiente::{Ambiente, Parede};
use crate::apresentacao::Etiqueta;
use crate::catalogo::{ItemFerragem, Material};
use crate::chapa::Chapa;
use crate::chave::{ChaveFerragem, Origem};
use crate::geometria::Transformacao;
use crate::id::Id;
use crate::medida::Medida;
use crate::receita::Receita;

/// Espessura padrão de uma bancada visual (tampo de pedra, quartzo ou porcelanato), em mm.
pub const ESPESSURA_BANCADA_PADRAO_MM: f64 = 40.0;

/// Bancada visual sobre um [`Movel`]: estritamente visual (não gera chapa, não entra em fabricação
/// nem em quantitativos).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BancadaVisual {
    /// Material visual da bancada (tipicamente um material do acervo, tipo `Outro`).
    pub material: Id<Material>,
    /// Espessura da bancada em mm (maior que zero; padrão [`ESPESSURA_BANCADA_PADRAO_MM`]).
    #[serde(
        default = "espessura_bancada_padrao",
        skip_serializing_if = "e_espessura_bancada_padrao"
    )]
    pub espessura_mm: f64,
    /// Avanço frontal em mm além da frente do móvel (não negativo; padrão `0.0`).
    #[serde(default, skip_serializing_if = "avanco_zero")]
    pub avanco_frontal_mm: f64,
}

impl BancadaVisual {
    /// Bancada visual com a espessura padrão ([`ESPESSURA_BANCADA_PADRAO_MM`]) e sem avanço frontal.
    pub const fn com_material(material: Id<Material>) -> Self {
        BancadaVisual {
            material,
            espessura_mm: ESPESSURA_BANCADA_PADRAO_MM,
            avanco_frontal_mm: 0.0,
        }
    }
}

fn espessura_bancada_padrao() -> f64 {
    ESPESSURA_BANCADA_PADRAO_MM
}

fn e_espessura_bancada_padrao(valor: &f64) -> bool {
    *valor == ESPESSURA_BANCADA_PADRAO_MM
}

fn avanco_zero(valor: &f64) -> bool {
    *valor == 0.0
}

/// Móvel de um ambiente: paramétrico (com receita) ou livre (só chapas manuais).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Movel {
    pub ambiente: Id<Ambiente>,
    pub nome: String,
    /// Posição e rotação no ambiente: leva o sistema do móvel para o do ambiente. A altura (Z) é
    /// relativa ao piso do nível do ambiente (ver `VistaProjeto::posicao_do_movel_na_obra`): o
    /// móvel acompanha o pavimento dele.
    pub posicao: Transformacao,
    /// `None` = móvel livre.
    pub receita: Option<Receita>,
    /// Ajustes manuais por chave de chapa ou ferragem, reaplicados a cada recálculo.
    /// Ajuste cuja chave deixou de existir (órfão) fica guardado e é aviso de verificação.
    pub ajustes: Vec<Ajuste>,
    /// Parede em que o móvel encosta; precisa ser do mesmo ambiente.
    pub encostado_em: Option<Id<Parede>>,
    pub etiquetas: Vec<Id<Etiqueta>>,
    /// Número fixo do móvel no projeto (1, 2, 3...), usado na numeração das peças na fábrica
    /// (`C-03-12`: ambiente, móvel, peça). Vem do contador
    /// [`Meta::proximo_numero_movel`](crate::Meta::proximo_numero_movel), que só cresce: o número
    /// **nunca é reaproveitado**, nem quando o móvel é apagado, e é único no projeto inteiro.
    /// Use [`Tx::inserir_movel`](crate::Tx::inserir_movel) para o móvel já nascer numerado.
    /// `0` = ainda sem número (móvel de arquivo antigo ou inserido por
    /// [`Tx::inserir`](crate::Tx::inserir)); [`Tx::numerar_moveis_sem_numero`](crate::Tx::numerar_moveis_sem_numero)
    /// dá o número. Ausente no JSON vale `0`, e `0` não é gravado.
    #[serde(default, skip_serializing_if = "numero_zero")]
    pub numero: u32,
    /// Próximo número fixo de peça livre neste móvel (ver [`Chapa::numero`](crate::Chapa::numero)).
    /// Só cresce: o número de uma peça nunca é reaproveitado, nem quando a chapa é removida. A
    /// validação exige `>= 1` e maior que o número de toda chapa do móvel. Ausente no JSON vale
    /// `1`, e `1` não é gravado. Quem mantém é a transação ([`Projeto::transacao`](crate::Projeto::transacao)).
    #[serde(
        default = "contador_inicial",
        skip_serializing_if = "contador_no_inicio"
    )]
    pub proximo_numero_peca: u32,
    /// Bancada visual sobre o móvel (estritamente visual: não gera chapa, não entra em fabricação
    /// nem em quantitativos). Ausente no JSON quando `None`, mantendo compatibilidade com arquivos
    /// antigos sem subir a versão do formato.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bancada: Option<BancadaVisual>,
}

pub(crate) fn numero_zero(numero: &u32) -> bool {
    *numero == 0
}

/// Valor inicial de um contador de números (o primeiro número é 1).
pub(crate) fn contador_inicial() -> u32 {
    1
}

/// O contador ainda está no valor inicial (e por isso não é gravado).
pub(crate) fn contador_no_inicio(contador: &u32) -> bool {
    *contador == 1
}

/// Uma ferragem física (uma dobradiça, um minifix, um puxador) aplicada a uma ou duas chapas.
///
/// As usinagens que ela exige ficam nas chapas, com
/// [`OrigemUsinagem::Ferragem`](crate::OrigemUsinagem::Ferragem) apontando para ela, e são
/// recalculadas pela regra de furação do item a partir destes campos.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FerragemAplicada {
    pub movel: Id<Movel>,
    pub item: Id<ItemFerragem>,
    /// Gerada pela receita (com [`ChaveFerragem`]) ou manual.
    pub origem: Origem<ChaveFerragem>,
    /// Chapas que a ferragem une: duas numa junção (a primeira é a peça fixa que recebe o
    /// furo de face — a lateral —, a segunda a que chega a ela — base, prateleira, lateral de
    /// gaveta; na dobradiça, a lateral do calço e depois a porta do caneco) e uma só para o
    /// puxador. A
    /// quantidade certa é assunto das verificações de fabricação, não da transação. As
    /// chapas podem ser de outro móvel (união entre módulos).
    pub chapas: Vec<Id<Chapa>>,
    /// Posição do centro da ferragem ao longo da junção, medida a partir do começo da área de
    /// contato entre as chapas (o pacote `chapas` define o começo e o sentido da junção para
    /// cada regra). No puxador, ao longo da borda de referência da regra.
    pub posicao: Medida,
    /// Distância da linha da ferragem até a borda de referência, quando o usuário a trocou à
    /// mão. `None` usa o valor da regra (por exemplo 22,5 mm do caneco, 37 mm do sistema 32).
    pub afastamento: Option<Medida>,
    /// Comprimento nominal escolhido para a ferragem que tem um (a corrediça: o maior da
    /// faixa da regra que cabe na profundidade interna). O motor de caixa preenche; `None`
    /// quando o modelo da regra não tem comprimento ou quando não se sabe (ferragem manual).
    /// Ausente no JSON vale `None`.
    #[serde(default)]
    pub comprimento_nominal: Option<Medida>,
    pub etiquetas: Vec<Id<Etiqueta>>,
}

impl FerragemAplicada {
    /// A chave estável, se a ferragem foi gerada pela receita.
    pub fn chave(&self) -> Option<&ChaveFerragem> {
        self.origem.chave()
    }
}
