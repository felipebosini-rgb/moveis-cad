//! O tamponamento por trecho na sessão (motor 11): marcar e tirar um lado, e o material e o
//! avanço comuns do trecho. Cada ação é **um passo** de desfazer
//! ([`EdicaoDoMovel::Tamponamento`] e [`EdicaoDoMovel::TamponamentoDoTrecho`]). A tela pergunta
//! antes com [`Sessao::tamponamentos_do_trecho`], que diz o que pode ser marcado e por quê; a
//! validação do modelo recusa de novo o que sobrar (com a mesma frase, de outro jeito).

use modelo::{
    Base, Id, LadoDoTamponamento, Material, Medida, Movel, Receita, Tamponamento, lados_de_canto,
    nome_do_trecho,
};

use super::Sessao;
use crate::movel::{EdicaoDoMovel, ErroEdicao, ResultadoDaEdicao};

/// Um lado do trecho, como a tela o mostra.
#[derive(Clone, Debug, PartialEq)]
pub struct EstadoDoTamponamento {
    pub lado: LadoDoTamponamento,
    /// O trecho tem o tamponamento nesse lado.
    pub marcado: bool,
    /// Pode ser marcado (falso no lado de canto e no inferior fora de móvel suspenso).
    pub permitido: bool,
    /// Por que não pode ser marcado (a frase); `None` se pode.
    pub motivo: Option<String>,
}

/// Por que o lado `lado` do trecho `trecho` não pode levar tamponamento, se não pode.
fn motivo_do_lado(r: &Receita, trecho: usize, lado: LadoDoTamponamento) -> Option<String> {
    let t = r.trechos.get(trecho)?;
    let canto = lados_de_canto(r, trecho);
    let no_canto = match lado {
        LadoDoTamponamento::Esquerdo => canto[0],
        LadoDoTamponamento::Direito => canto[1],
        LadoDoTamponamento::Superior | LadoDoTamponamento::Inferior => false,
    };
    if no_canto {
        return Some(format!(
            "o lado {} do trecho {} encosta no canto e não leva tamponamento",
            lado.descricao(),
            nome_do_trecho(trecho)
        ));
    }
    if lado == LadoDoTamponamento::Inferior && !matches!(t.caixa.base, Base::Suspenso) {
        return Some(
            "o tamponamento inferior só vai em móvel suspenso (aéreo); \
             com pés ou rodapé, o rodapé ocupa o lugar"
                .into(),
        );
    }
    None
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
            let motivo = motivo_do_lado(r, trecho, lado);
            EstadoDoTamponamento {
                lado,
                marcado: t.acabamentos.do_lado(lado).is_some(),
                permitido: motivo.is_none(),
                motivo,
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
        let tamponamento = if estado.marcado {
            None
        } else {
            if let Some(motivo) = estado.motivo {
                return Err(ErroEdicao::Tamponamento(motivo));
            }
            Some(Tamponamento {
                material: None,
                avanco_frontal: None,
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
