//! O tamponamento por trecho na sessão (motor 11): marcar e tirar um lado, e o material e o
//! avanço comuns do trecho. Cada ação é **um passo** de desfazer
//! ([`EdicaoDoMovel::Tamponamento`] e [`EdicaoDoMovel::TamponamentoDoTrecho`]). A tela pergunta
//! antes com [`Sessao::tamponamentos_do_trecho`], que diz o que pode ser marcado e por quê; a
//! validação do modelo recusa de novo o que sobrar (com a mesma frase, de outro jeito).

use modelo::{
    AVANCO_FRONTAL_MAXIMO_MM, Id, LadoDoTamponamento, Material, Medida, Movel,
    RecusaDoTamponamento, Tamponamento, recusa_do_tamponamento,
};

use super::Sessao;
use crate::movel::{EdicaoDoMovel, ErroEdicao, ResultadoDaEdicao};

/// A frase do avanço fora de 0 a 100 mm (a que a sessão e a tela dizem).
pub const FRASE_AVANCO_FORA_DA_FAIXA: &str = "o avanço do tamponamento fica entre 0 e 100 mm";

/// Um lado do trecho, como a tela o mostra.
#[derive(Clone, Debug, PartialEq)]
pub struct EstadoDoTamponamento {
    pub lado: LadoDoTamponamento,
    /// O trecho tem o tamponamento nesse lado.
    pub marcado: bool,
    /// Pode ser marcado (falso no lado de canto e no inferior fora de móvel suspenso).
    pub permitido: bool,
    /// Por que não pode ser marcado (a frase do modelo); `None` se pode.
    pub motivo: Option<String>,
    /// O motivo em poucas palavras, para a linha de lados ("canto", "só em aéreo"); `None` se
    /// pode.
    pub resumo: Option<&'static str>,
}

impl Sessao {
    /// Os quatro lados do trecho `trecho` do móvel `movel` (esquerdo, direito, superior, inferior),
    /// com o que está marcado e o que pode ser. `None` se o móvel não tem receita ou o trecho não
    /// existe.
    pub fn tamponamentos_do_trecho(
        &self,
        movel: Id<Movel>,
        trecho: usize,
    ) -> Option<[EstadoDoTamponamento; 4]> {
        let r = self.projeto.obter(movel)?.receita.as_ref()?;
        let t = r.trechos.get(trecho)?;
        Some(LadoDoTamponamento::TODOS.map(|lado| {
            let recusa = recusa_do_tamponamento(r, trecho, lado);
            EstadoDoTamponamento {
                lado,
                marcado: t.acabamentos.do_lado(lado).is_some(),
                permitido: recusa.is_none(),
                motivo: recusa.map(|x| x.to_string()),
                resumo: recusa.map(RecusaDoTamponamento::resumo),
            }
        }))
    }

    /// Marca o lado (com o material da frente e o avanço padrão) ou, se ele já está marcado, tira.
    /// Um passo de desfazer. Recusa, sem mudar nada, o lado que não pode ser marcado.
    pub fn alternar_tamponamento(
        &mut self,
        movel: Id<Movel>,
        trecho: usize,
        lado: LadoDoTamponamento,
    ) -> Result<ResultadoDaEdicao, ErroEdicao> {
        let estado = self
            .tamponamentos_do_trecho(movel, trecho)
            .ok_or(ErroEdicao::TrechoInexistente(trecho))?[lado.indice()]
        .clone();
        // O lado novo leva o material e o avanço de um lado já marcado do trecho (o que a tela
        // mostra), para não sair com outra chapa ou outro avanço que os outros.
        let comum = self
            .projeto
            .obter(movel)
            .and_then(|m| m.receita.as_ref())
            .and_then(|r| r.trechos.get(trecho))
            .and_then(|t| t.acabamentos.primeiro_marcado());
        let tamponamento = if estado.marcado {
            None
        } else {
            if let Some(motivo) = estado.motivo {
                return Err(ErroEdicao::Tamponamento(motivo));
            }
            Some(Tamponamento {
                material: comum.and_then(|t| t.material),
                avanco_frontal: comum.and_then(|t| t.avanco_frontal),
            })
        };
        self.editar_movel(
            movel,
            EdicaoDoMovel::Tamponamento {
                trecho,
                lado,
                tamponamento,
            },
        )
    }

    /// Muda o material (`None` = o da frente) e o avanço (`None` = o padrão) de **todos** os lados
    /// marcados do trecho, num passo de desfazer. Recusa, sem mudar nada, se nenhum lado está
    /// marcado.
    pub fn aplicar_tamponamento_do_trecho(
        &mut self,
        movel: Id<Movel>,
        trecho: usize,
        material: Option<Id<Material>>,
        avanco_frontal: Option<Medida>,
    ) -> Result<ResultadoDaEdicao, ErroEdicao> {
        // Conferido aqui, com a frase da sessão (e não a do modelo, com o campo e o UUID).
        if avanco_frontal.is_some_and(|a| !(0.0..=AVANCO_FRONTAL_MAXIMO_MM).contains(&a.mm())) {
            return Err(ErroEdicao::Tamponamento(FRASE_AVANCO_FORA_DA_FAIXA.into()));
        }
        self.editar_movel(
            movel,
            EdicaoDoMovel::TamponamentoDoTrecho {
                trecho,
                material,
                avanco_frontal,
            },
        )
    }
}
