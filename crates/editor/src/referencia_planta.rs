//! Desenho de referência da planta importada, levado para milímetros (M10).
//!
//! O reconhecimento põe as paredes em milímetros (unidade × escala do desenho), mas não converte
//! desenho (não depende do `cad2d`). Quem aplica a proposta passa o desenho original por aqui, com
//! o fator de [`reconhecimento::EstadoConferenciaPlanta::fator_para_mm`], e só então ele entra no
//! projeto como `AX-REF-DWG`.

use cad2d::comandos::transformacao::{Similaridade, transformar_entidade};
use modelo::Documento2D;

/// Cópia de `doc` com as entidades do modelo multiplicadas por `fator` (a partir da origem) e a
/// unidade em milímetros. Entidade que a transformação não aceita fica como está. Folhas e blocos
/// não são convertidos aqui.
pub fn referencia_em_mm(doc: &Documento2D, fator: f64) -> Documento2D {
    let mut saida = doc.clone();
    if (fator - 1.0).abs() > f64::EPSILON {
        let escala = Similaridade {
            escala: fator,
            ..Similaridade::IDENTIDADE
        };
        saida.modelo = doc
            .modelo
            .iter()
            .map(|e| transformar_entidade(e, &escala).unwrap_or_else(|| e.clone()))
            .collect();
    }
    saida.unidade = 4;
    saida
}
