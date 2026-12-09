//! Lateral à vista coberta por tamponamento (CH031, aviso).
//!
//! Uma lateral marcada à vista em `caixa.lateral_a_vista` com o tamponamento do mesmo lado
//! marcado no trecho fica escondida: a fita dela não aparece, e o aviso pede para desmarcar a
//! lateral à vista. Só avalia móvel com receita (o tamponamento é da receita). Vale pela marca
//! da receita, não pela chapa gerada: basta o tamponamento marcado para o aviso.

use modelo::{LadoDoTamponamento, Papel, RefObjeto, nome_do_trecho};

use super::achado::Codigo;
use super::saida::{Ocorrencias, Saida};
use super::vista::{Conferencia, Vista};

pub(super) fn conferir(_conf: &Conferencia<'_>, vista: &Vista<'_>, saida: &mut Saida<'_>) {
    let Some(receita) = vista.receita else {
        return;
    };
    let mut ocorrencias = Ocorrencias::default();
    for (indice, trecho) in receita.trechos.iter().enumerate() {
        let letra = nome_do_trecho(indice);
        for (posicao, lado, nome, papel) in [
            (
                0,
                LadoDoTamponamento::Esquerdo,
                "esquerda",
                Papel::LateralEsquerda,
            ),
            (
                1,
                LadoDoTamponamento::Direito,
                "direita",
                Papel::LateralDireita,
            ),
        ] {
            if !trecho.caixa.lateral_a_vista[posicao] || trecho.acabamentos.do_lado(lado).is_none()
            {
                continue;
            }
            // A lateral gerada do trecho, se saiu, é o objeto do achado (para a tela selecionar).
            let objetos: Vec<RefObjeto> = vista
                .chapas
                .iter()
                .filter(|(_, c)| {
                    c.papel == papel && c.chave().is_some_and(|k| usize::from(k.trecho) == indice)
                })
                .map(|(id, _)| RefObjeto::Chapa(*id))
                .collect();
            ocorrencias.adicionar(
                objetos,
                format!(
                    "a lateral {nome} do trecho {letra} está marcada à vista, mas está coberta \
                     por tamponamento: a fita dela fica escondida"
                ),
            );
        }
    }
    ocorrencias.emitir(
        saida,
        Codigo::LateralAVistaComTamponamento,
        vista.id,
        "Desmarque a lateral à vista ou aceite o aviso.",
    );
}
