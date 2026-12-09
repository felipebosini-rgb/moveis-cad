//! Arremate contra parede e teto (CH032 e CH033, avisos).
//!
//! **CH032** (`ArremateLateralLargo`): arremate lateral (esquerdo ou direito) que fecha folga acima
//! de 150 mm: a régua larga empena. Vale pela marca da receita, como o CH031. O superior não tem
//! esse aviso.
//!
//! **CH033** (`ArremateSemRetorno`): o arremate saiu com frente, o retorno é pedido (`retorno` não
//! é zero) e a peça do retorno não existe: o retorno não coube entre o móvel e a parede (ou o
//! teto). Olha-se o que o motor gerou, não a conta de novo: a espessura gerada pode vir de um ajuste
//! de material, e a folga é arredondada pelo motor. Sem frente, o motor já deu pendência e não há
//! aviso. Um ajuste do móvel que suprime o retorno também não dá aviso.

use modelo::{
    Alvo, LadoDoArremate, Medida, Mudanca, Papel, RETORNO_PADRAO_DO_ARREMATE, RefObjeto,
    nome_do_trecho,
};

use super::achado::Codigo;
use super::saida::{Ocorrencias, Saida};
use super::texto::mm;
use super::vista::{Conferencia, Vista};

/// Folga lateral acima da qual a régua empena (CH032), em mm.
const FOLGA_LATERAL_LARGA_MM: f64 = 150.0;

pub(super) fn conferir(_conf: &Conferencia<'_>, vista: &Vista<'_>, saida: &mut Saida<'_>) {
    let Some(receita) = vista.receita else {
        return;
    };
    let mut largos = Ocorrencias::default();
    let mut sem_retorno = Ocorrencias::default();
    for (indice, trecho) in receita.trechos.iter().enumerate() {
        let letra = nome_do_trecho(indice);
        for lado in LadoDoArremate::TODOS {
            let Some(arremate) = trecho.acabamentos.arremate_do_lado(lado) else {
                continue;
            };
            // As peças de `Papel::Fechamento` do lado que saíram: a frente (índice `lado * 2`) e o
            // retorno (`lado * 2 + 1`). A frente é o objeto dos achados.
            let peca = |parte: usize| {
                vista.chapas.iter().find(|(_, c)| {
                    c.papel == Papel::Fechamento
                        && c.chave().is_some_and(|k| {
                            usize::from(k.trecho) == indice
                                && usize::from(k.indice) == lado.indice() * 2 + parte
                        })
                })
            };
            let frente = peca(0);
            let retorno_gerado = peca(1);
            let objetos: Vec<RefObjeto> = frente
                .map(|(id, _)| vec![RefObjeto::Chapa(*id)])
                .unwrap_or_default();
            let folga_mm = arremate.folga.mm();
            if lado != LadoDoArremate::Superior && folga_mm > FOLGA_LATERAL_LARGA_MM {
                largos.adicionar(
                    objetos.clone(),
                    format!(
                        "o arremate {} do trecho {letra} fecha uma folga de {}: régua larga empena",
                        lado.descricao(),
                        mm(arremate.folga)
                    ),
                );
            }
            let retorno_pedido =
                arremate.retorno.unwrap_or(RETORNO_PADRAO_DO_ARREMATE) > Medida::ZERO;
            // Um ajuste do móvel que suprime o retorno (como em `juncoes.rs`) explica a falta dele:
            // o aviso não vale, porque o motor não deixou de gerar a peça por conta própria.
            let retorno_suprimido =
                vista
                    .movel
                    .ajustes
                    .iter()
                    .any(|a| match (&a.alvo, &a.mudanca) {
                        (Alvo::Chapa(k), Mudanca::Suprimir) => {
                            k.papel == Papel::Fechamento
                                && usize::from(k.trecho) == indice
                                && usize::from(k.indice) == lado.indice() * 2 + 1
                        }
                        _ => false,
                    });
            if frente.is_some() && retorno_pedido && retorno_gerado.is_none() && !retorno_suprimido
            {
                sem_retorno.adicionar(
                    objetos,
                    format!(
                        "a folga do arremate {} do trecho {letra} ({}) é menor que a espessura da chapa: sai sem retorno",
                        lado.descricao(),
                        mm(arremate.folga)
                    ),
                );
            }
        }
    }
    largos.emitir(
        saida,
        Codigo::ArremateLateralLargo,
        vista.id,
        "Use um tamponamento com prateleira ou um módulo de ajuste.",
    );
    sem_retorno.emitir(
        saida,
        Codigo::ArremateSemRetorno,
        vista.id,
        "Fixe com cola ou cantoneira.",
    );
}
