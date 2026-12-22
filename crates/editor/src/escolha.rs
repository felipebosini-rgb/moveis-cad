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

/// Intervalo, em segundos, em que um clique seguinte ainda conta como sequência (duplo, triplo).
pub const INTERVALO_DE_CLIQUE_S: f64 = 0.5;

/// Raio, em pixels lógicos, dentro do qual o clique seguinte ainda é do mesmo lugar.
pub const RAIO_DE_CLIQUE_PX: f64 = 6.0;

/// O último clique da vista: quando (segundos do relógio do app), onde, e quantos seguidos ele fechou (1 a 3).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UltimoClique {
    pub quando_s: f64,
    pub pos: (f64, f64),
    pub contagem: u8,
}

/// A contagem do clique que acaba de acontecer. Conta a sequência: o simples é 1, o duplo 2, o triplo 3. Um quarto
/// clique seguido recomeça em 1. Fora do intervalo de tempo, longe do lugar ou sem clique antes, recomeça em 1.
/// Função pura: o relógio entra como número (segundos), e o teste não depende do tempo real.
pub fn contar_clique(ultimo: Option<UltimoClique>, agora_s: f64, pos: (f64, f64)) -> UltimoClique {
    let seguido = ultimo.filter(|u| {
        let dt = agora_s - u.quando_s;
        let dist = ((pos.0 - u.pos.0).powi(2) + (pos.1 - u.pos.1).powi(2)).sqrt();
        (0.0..=INTERVALO_DE_CLIQUE_S).contains(&dt) && dist <= RAIO_DE_CLIQUE_PX && u.contagem < 3
    });
    let contagem = seguido.map_or(1, |u| u.contagem + 1);
    UltimoClique {
        quando_s: agora_s,
        pos,
        contagem,
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn passo(ultimo: Option<UltimoClique>, t: f64, p: (f64, f64)) -> UltimoClique {
        contar_clique(ultimo, t, p)
    }

    #[test]
    fn simples_duplo_triplo_e_recomeca_no_quarto() {
        let a = passo(None, 10.0, (100.0, 100.0));
        assert_eq!(a.contagem, 1);
        let b = passo(Some(a), 10.2, (101.0, 100.0));
        assert_eq!(b.contagem, 2);
        let c = passo(Some(b), 10.4, (100.0, 102.0));
        assert_eq!(c.contagem, 3);
        let d = passo(Some(c), 10.6, (100.0, 100.0));
        assert_eq!(d.contagem, 1, "o quarto recomeça");
    }

    #[test]
    fn longe_no_tempo_ou_no_lugar_recomeca() {
        let a = passo(None, 10.0, (100.0, 100.0));
        assert_eq!(
            passo(Some(a), 10.0 + INTERVALO_DE_CLIQUE_S + 0.01, (100.0, 100.0)).contagem,
            1
        );
        assert_eq!(
            passo(Some(a), 10.1, (100.0 + RAIO_DE_CLIQUE_PX + 1.0, 100.0)).contagem,
            1
        );
    }

    #[test]
    fn relogio_que_volta_ou_nan_recomeca() {
        let a = passo(None, 10.0, (1.0, 1.0));
        assert_eq!(
            passo(Some(a), 9.0, (1.0, 1.0)).contagem,
            1,
            "o tempo não volta"
        );
        assert_eq!(passo(Some(a), f64::NAN, (1.0, 1.0)).contagem, 1);
    }

    #[test]
    fn duas_sequencias_seguidas_contam_do_zero_de_novo() {
        let mut u = None;
        let mut contagens = Vec::new();
        for i in 0..6 {
            let x = passo(u, 10.0 + i as f64 * 0.1, (5.0, 5.0));
            contagens.push(x.contagem);
            u = Some(x);
        }
        assert_eq!(contagens, vec![1, 2, 3, 1, 2, 3]);
    }
}
