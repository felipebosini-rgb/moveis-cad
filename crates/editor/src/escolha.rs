//! Escolha por CPU no modo de edição do modelo livre (etapa 2A): o que o clique pega, sem GPU, para ter teste com
//! câmera fixa.
//!
//! Ordem: a **ponta** do objeto em edição (até 7 px lógicos), depois a **aresta** (até 7 px, sem as `soft`), e
//! depois a **face** sob o cursor, a mais perto da câmera de tudo o que está na cena. O que está escondido atrás de
//! geometria não conta, inclusive atrás de outro objeto da cena; o que o corte 3D retirou também não. Se a face mais
//! perto é de outro objeto, a escolha é esse objeto (clicar no móvel da frente é clicar no móvel).

use modelo_livre::AlvoRef;

use crate::inferencia::{
    Acerto, AlvoDaCaptura, Captura, Contexto, EstadoDaInferencia, TipoCaptura, candidatos,
    com_contexto, escondido_no_modo, ordenar, ponto_objeto_de_mundo, primeiro_acerto,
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
    escolher_com_captura(ctx, cursor).0
}

/// A escolha e, quando ela é um alvo do objeto em edição, a captura do mesmo lugar: o ponto onde a marca do
/// cursor fica (a ponta, o ponto mais perto da aresta, ou o ponto da face), o tipo e o alvo. É a mesma conta do
/// clique: a marca da tela e o clique não podem divergir (ver `edicao_livre_ui`).
pub fn escolher_com_captura(ctx: &Contexto, cursor: (f64, f64)) -> (Escolha, Option<Captura>) {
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
        // Ordena e para no primeiro que está visível: a oclusão só se testa até achar o vencedor (I1). É o mesmo
        // resultado de filtrar tudo e pegar o primeiro, porque a ordem é total.
        ordenar(&mut cands);
        let visivel = cands
            .iter()
            .find(|c| !c.verificar || !escondido_no_modo(ctx, snap, c.ponto));
        if let Some(c) = visivel
            && let AlvoDaCaptura::DoObjeto(a) = c.alvo
        {
            let captura = Captura {
                ponto: c.ponto,
                ponto_objeto: c
                    .exato
                    .unwrap_or_else(|| ponto_objeto_de_mundo(&ctx.transformacao, c.ponto)),
                tipo: c.tipo,
                alvo: AlvoDaCaptura::DoObjeto(a),
                distancia_px: c.px,
                projetada: false,
            };
            return (Escolha::Alvo(a), Some(captura));
        }
        match primeiro_acerto(ctx, raio) {
            Some(Acerto {
                ponto,
                alvo: AlvoDaCaptura::DoObjeto(a),
            }) => {
                let captura = Captura {
                    ponto,
                    ponto_objeto: ponto_objeto_de_mundo(&ctx.transformacao, ponto),
                    tipo: TipoCaptura::Face,
                    alvo: AlvoDaCaptura::DoObjeto(a),
                    distancia_px: 0.0,
                    projetada: false,
                };
                (Escolha::Alvo(a), Some(captura))
            }
            Some(Acerto {
                alvo: AlvoDaCaptura::OutroObjeto(id),
                ..
            }) => (Escolha::Outro(id), None),
            _ => (Escolha::Nada, None),
        }
    })
    .unwrap_or((Escolha::Nada, None))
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

/// A aresta do objeto em edição sob o cursor para a borracha (B5): só arestas, sem as escondidas e sem as `soft`
/// (`candidatos` já não as dá). A ponta não atrapalha: a primeira aresta visível da ordem vale, mesmo com uma ponta
/// mais perto. `None` se nenhuma aresta está a 7 px.
pub fn aresta_sob_o_cursor(ctx: &Contexto, cursor: (f64, f64)) -> Option<AlvoRef> {
    com_contexto(ctx, cursor, |snap, proj, raio| {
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
        ordenar(&mut cands);
        cands
            .iter()
            .filter(|c| c.tipo == TipoCaptura::Aresta)
            .find(|c| !c.verificar || !escondido_no_modo(ctx, snap, c.ponto))
            .and_then(|c| match c.alvo {
                AlvoDaCaptura::DoObjeto(a @ AlvoRef::Aresta(_)) => Some(a),
                _ => None,
            })
    })
    .flatten()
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
