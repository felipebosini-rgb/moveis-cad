//! Escolha por CPU no modo de edição do modelo livre (etapa 2A): o que o clique pega, sem GPU, para ter teste com
//! câmera fixa.
//!
//! Ordem: a **ponta** do objeto em edição (até 7 px lógicos), depois a **aresta** (até 7 px, sem as `soft`), e
//! depois a **face** sob o cursor, a mais perto da câmera de tudo o que está na cena. O que está escondido atrás de
//! geometria não conta, inclusive atrás de outro objeto da cena; o que o corte 3D retirou também não. Se a face mais
//! perto é de outro objeto, a escolha é esse objeto (clicar no móvel da frente é clicar no móvel).

use modelo_livre::AlvoRef;

use crate::fita::escondido;
use crate::inferencia::{
    Acerto, AlvoDaCaptura, Contexto, EstadoDaInferencia, candidatos, com_contexto, ordenar,
    primeiro_acerto,
};

/// O que o clique escolheu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Escolha {
    /// Um alvo do objeto em edição (ponta, aresta, face ou instância).
    Alvo(AlvoRef),
    /// Outro objeto da cena, pelo id da cena.
    Outro(u32),
    /// Nada (fundo).
    Nada,
}

/// Escolhe o que está sob o cursor (ver a documentação do módulo).
pub fn escolher(ctx: &Contexto, cursor: (f64, f64)) -> Escolha {
    com_contexto(ctx, cursor, |snap, proj, raio| {
        // Ponta e aresta do objeto em edição, sem o que está escondido.
        let mut cands = Vec::new();
        candidatos(
            ctx,
            &EstadoDaInferencia::default(),
            snap,
            proj,
            raio,
            cursor,
            false,
            &mut cands,
        );
        cands.retain(|c| !c.verificar || !escondido(snap, c.ponto));
        ordenar(&mut cands);
        if let Some(c) = cands.first()
            && let AlvoDaCaptura::DoObjeto(a) = c.alvo
        {
            return Escolha::Alvo(a);
        }
        match primeiro_acerto(ctx, raio) {
            Some(Acerto {
                alvo: AlvoDaCaptura::DoObjeto(a),
                ..
            }) => Escolha::Alvo(a),
            Some(Acerto {
                alvo: AlvoDaCaptura::OutroObjeto(id),
                ..
            }) => Escolha::Outro(id),
            _ => Escolha::Nada,
        }
    })
    .unwrap_or(Escolha::Nada)
}
