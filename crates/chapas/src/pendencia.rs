//! Pendência: o que o motor não conseguiu resolver. Não é pânico nem erro: o motor gera o
//! que der e relata.

use std::fmt;

use modelo::Alvo;
use serde::{Deserialize, Serialize};

/// Tipo da pendência (código fixo).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CodigoPendencia {
    /// Divisão, item ou peça com medida zero ou negativa (receita impossível).
    MedidaImpossivel,
    /// Item de catálogo ou material que a receita, o padrão ou um ajuste cita e não existe.
    ItemAusente,
    /// Item de catálogo com regra de furação de outro modelo.
    RegraErrada,
    /// A regra não serve à geometria (por exemplo, espessura sem profundidade de tambor).
    RegraNaoServe,
    /// As chapas de uma junção não se encostam.
    SemContato,
    /// Ferragem que colide com outra e não achou lugar deslizando pelo passo de 32 mm.
    ColisaoSemSolucao,
    /// Junção da caixa curta demais para qualquer ferragem longe das pontas (ver
    /// [`arranjo`](crate::motor::arranjo)).
    JuncaoCurta,
    /// Nenhum comprimento de corrediça cabe na profundidade interna.
    CorredicaNaoCabe,
    /// Frente que cita vão inexistente ou cobre um gaveteiro junto com outros vãos.
    FrenteInvalida,
    /// Dobradiça cadastrada para outra sobreposição de porta.
    DobradicaSobreposicao,
    /// Ajuste que não pôde ser aplicado (combinação inválida, material errado, medida
    /// negativa).
    AjusteIgnorado,
    /// Peça gerada maior que a chapa inteira do material (contando veio e refilo): a mesma
    /// conta da verificação `CH001`.
    MaiorQueAChapa,
    /// Parte da receita que o motor do MVP ainda não constrói.
    NaoImplementado,
    /// Tabela de quantidade do item (dobradiças, minifix) sem faixa para a medida: a
    /// ferragem não foi colocada (nunca vira "zero" em silêncio).
    TabelaNaoCobre,
    /// A receita gera peças sobrepostas (itens incompatíveis no mesmo vão, frente sobre
    /// gaveteiro, duas frentes sobre o mesmo vão): a peça conflitante não foi gerada. A
    /// verificação `CH024` acusa o mesmo como erro.
    ReceitaEmConflito,
    /// Divisão de vão sem partes, ou só com partes fixas que não somam o vão.
    DivisaoInvalida,
    /// A regra do item não pôde ser aplicada às chapas na hora de usinar (passo 5), ou o item
    /// saiu do catálogo depois de planejada a ferragem: ela não foi gravada (sairia sem furo).
    /// A verificação `CH023` acusa a ferragem prevista que falta.
    FerragemNaoAplicada,
    /// A receita foi atendida de outro jeito, que ainda se fabrica (por exemplo, o fundo para
    /// embaixo da travessa traseira estreita demais para o rasgo). Só informa.
    ReceitaAdaptada,
    /// Uma chapa suprimida por ajuste levou junto a ferragem que a unia a outra peça que
    /// continua no projeto (a dobradiça da porta, a corrediça da gaveta). Só explica o erro que
    /// a verificação dá por isso (`CH021`, `CH022`).
    SuprimidaLevouFerragem,
}

/// Uma pendência relatada pelo motor.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pendencia {
    pub codigo: CodigoPendencia,
    /// A chapa ou ferragem envolvida (pela chave estável), quando há uma.
    pub alvo: Option<Alvo>,
    /// Frase em português que diz o que aconteceu.
    pub mensagem: String,
}

impl Pendencia {
    /// `alvo`: a chave da chapa ([`Chave`](modelo::Chave)) ou da ferragem
    /// ([`ChaveFerragem`](modelo::ChaveFerragem)) envolvida, ou `None::<Alvo>`.
    pub fn nova(
        codigo: CodigoPendencia,
        alvo: Option<impl Into<Alvo>>,
        mensagem: impl Into<String>,
    ) -> Self {
        Pendencia {
            codigo,
            alvo: alvo.map(Into::into),
            mensagem: mensagem.into(),
        }
    }
}

impl fmt::Display for Pendencia {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.alvo {
            Some(c) => write!(f, "{c}: {}", self.mensagem),
            None => f.write_str(&self.mensagem),
        }
    }
}
