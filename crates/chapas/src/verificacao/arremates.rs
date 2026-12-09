//! Arremate contra parede e teto (CH032 e CH033, avisos).
//!
//! **CH032** (`ArremateLateralLargo`): arremate lateral (esquerdo ou direito) que fecha folga acima
//! de 150 mm: a régua larga empena. Vale pela marca da receita, como o CH031. O superior não tem
//! esse aviso.
//!
//! **CH033** (`ArremateSemRetorno`): a folga é menor que a espessura da chapa e o retorno é pedido
//! (`retorno` não é zero): o retorno não cabe entre o móvel e a parede (ou o teto), então a peça sai
//! sem retorno. A espessura vem da frente gerada do arremate (é o material que o motor usou); sem
//! frente, o motor já deu pendência e não há aviso.

use modelo::{
    LadoDoArremate, Medida, Papel, RETORNO_PADRAO_DO_ARREMATE, RefObjeto, nome_do_trecho,
};

use super::achado::Codigo;
use super::saida::{Ocorrencias, Saida};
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
            // A frente gerada do arremate (a peça de `Papel::Fechamento` no índice `lado * 2`), se
            // saiu: é o objeto dos achados e a fonte da espessura.
            let frente = vista.chapas.iter().find(|(_, c)| {
                c.papel == Papel::Fechamento
                    && c.chave().is_some_and(|k| {
                        usize::from(k.trecho) == indice
                            && usize::from(k.indice) == lado.indice() * 2
                    })
            });
            let objetos: Vec<RefObjeto> = frente
                .map(|(id, _)| vec![RefObjeto::Chapa(*id)])
                .unwrap_or_default();
            let folga = arremate.folga.mm();
            if lado != LadoDoArremate::Superior && folga > FOLGA_LATERAL_LARGA_MM {
                largos.adicionar(
                    objetos.clone(),
                    format!(
                        "o arremate {} do trecho {letra} fecha uma folga de {folga} mm: régua larga empena",
                        lado.descricao()
                    ),
                );
            }
            let retorno = arremate.retorno.unwrap_or(RETORNO_PADRAO_DO_ARREMATE);
            if let Some((_, c)) = frente
                && retorno > Medida::ZERO
                && arremate.folga < c.espessura
            {
                sem_retorno.adicionar(
                    objetos,
                    format!(
                        "a folga do arremate {} do trecho {letra} ({folga} mm) é menor que a espessura da chapa: sai sem retorno",
                        lado.descricao()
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
