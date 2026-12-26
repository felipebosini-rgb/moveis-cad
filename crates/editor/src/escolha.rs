//! Escolha por CPU no modo de edição do modelo livre (etapa 2A): o que o clique pega, sem GPU, para ter teste com
//! câmera fixa.
//!
//! Ordem: a **ponta** do objeto em edição (até 7 px lógicos), depois a **aresta** (até 7 px, sem as `soft`), e
//! depois a **face** sob o cursor, a mais perto da câmera de tudo o que está na cena. O que está escondido atrás de
//! geometria não conta, inclusive atrás de outro objeto da cena; o que o corte 3D retirou também não. Se a face mais
//! perto é de outro objeto, a escolha é esse objeto (clicar no móvel da frente é clicar no móvel).
//!
//! **Grupo do usuário (`RegraDeGrupo`).** Com a regra ligada, um grupo do usuário inteiro vira um alvo só
//! (`Grupo(P)`), ou, com `Aberto(P)`, só o que é de P se escolhe e o resto é `Fora`. A conta de quem está sob o
//! cursor é a mesma; muda o que pode ser escolhido.

use modelo_livre::{AlvoRef, AlvosLivres};
use vista3d::Raio;
use vista3d::matematica::{V3, distancia};

use crate::inferencia::{
    Acerto, AlvoDaCaptura, Candidato, Captura, Contexto, EstadoDaInferencia, FaceSob, TipoCaptura,
    candidatos, com_contexto, escondido_no_modo, face_sob_com_regra, ordenar,
    ponto_objeto_de_mundo, primeiro_acerto,
};

/// O que o clique escolheu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Escolha {
    /// Um alvo do objeto em edição (ponta, aresta, face ou instância), ou um grupo do usuário (`Grupo`).
    Alvo(AlvoRef),
    /// Outro objeto da cena, pelo id da cena.
    Outro(u32),
    /// Um alvo do objeto que não é do grupo aberto: está sob o cursor, mas não se escolhe (só com `Aberto`).
    Fora(AlvoRef),
    /// A tampa do corte: tapa, mas não é alvo (só com grupo, `Fechados` ou `Aberto`).
    Tampa,
    /// Nada (fundo).
    Nada,
}

/// Que grupo do usuário manda no clique.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RegraDeGrupo {
    /// A chave está desligada: não há grupo fechado nem aberto (o de sempre).
    #[default]
    Desligada,
    /// Nenhum grupo aberto: o que é de um P vira `Grupo(P)`.
    Fechados,
    /// `P` aberto: só o que é de P se escolhe.
    Aberto(u32),
}

impl RegraDeGrupo {
    /// `true` se o alvo pode ser escolhido com esta regra.
    pub fn editavel(self, alvos: &AlvosLivres, a: AlvoRef) -> bool {
        match self {
            RegraDeGrupo::Desligada => true,
            RegraDeGrupo::Fechados => alvos.grupo_de_cima(a).is_none(),
            RegraDeGrupo::Aberto(p) => alvos.grupo_de_cima(a) == Some(p),
        }
    }
}

/// Dois alvos a menos disso (mm) são o mesmo ponto: a aresta comum de dois grupos encostados.
const TOLERANCIA_DO_EMPATE_MM: f64 = 0.001;

/// Escolhe o que está sob o cursor (ver a documentação do módulo).
pub fn escolher(ctx: &Contexto, cursor: (f64, f64)) -> Escolha {
    escolher_com_captura(ctx, cursor).0
}

/// A escolha e, quando ela é um alvo do objeto em edição, a captura do mesmo lugar: o ponto onde a marca do
/// cursor fica (a ponta, o ponto mais perto da aresta, ou o ponto da face), o tipo e o alvo. É a mesma conta do
/// clique: a marca da tela e o clique não podem divergir (ver `edicao_livre_ui`).
pub fn escolher_com_captura(ctx: &Contexto, cursor: (f64, f64)) -> (Escolha, Option<Captura>) {
    escolher_com_regra(ctx, RegraDeGrupo::Desligada, cursor)
}

/// A escolha com a regra de grupo (ver a documentação do módulo). Com `Desligada` faz exatamente o que
/// `escolher_com_captura` fazia antes da regra existir.
pub fn escolher_com_regra(
    ctx: &Contexto,
    regra: RegraDeGrupo,
    cursor: (f64, f64),
) -> (Escolha, Option<Captura>) {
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
        let visivel = |c: &Candidato| !c.verificar || !escondido_no_modo(ctx, snap, c.ponto);
        match regra {
            RegraDeGrupo::Desligada => {
                let primeiro = cands.iter().find(|c| visivel(c)).copied();
                if let Some(c) = primeiro
                    && let AlvoDaCaptura::DoObjeto(a) = c.alvo
                {
                    return (Escolha::Alvo(a), Some(captura_do_candidato(ctx, &c, a)));
                }
                match primeiro_acerto(ctx, raio) {
                    Some(Acerto {
                        ponto,
                        alvo: AlvoDaCaptura::DoObjeto(a),
                    }) => (
                        Escolha::Alvo(a),
                        Some(captura_de_face(ctx, ponto, AlvoDaCaptura::DoObjeto(a))),
                    ),
                    Some(Acerto {
                        alvo: AlvoDaCaptura::OutroObjeto(id),
                        ..
                    }) => (Escolha::Outro(id), None),
                    _ => (Escolha::Nada, None),
                }
            }
            RegraDeGrupo::Fechados => escolher_fechados(ctx, regra, &cands, &visivel, raio),
            RegraDeGrupo::Aberto(_) => escolher_aberto(ctx, regra, &cands, &visivel, raio),
        }
    })
    .unwrap_or((Escolha::Nada, None))
}

/// `Fechados`: o grupo de cima de P vira `Grupo(P)`; o resto fica como é.
fn escolher_fechados(
    ctx: &Contexto,
    regra: RegraDeGrupo,
    cands: &[Candidato],
    visivel: &dyn Fn(&Candidato) -> bool,
    raio: &Raio,
) -> (Escolha, Option<Captura>) {
    let face = face_sob_com_regra(ctx, regra, raio);
    let ac_face = match face {
        FaceSob::DoObjeto(ac) => Some(ac),
        _ => None,
    };
    let dono_face = ac_face
        .and_then(|ac| alvo_de(ac.alvo))
        .map(|a| dono(ctx.alvos, a));
    let grupo_face = ac_face
        .and_then(|ac| alvo_de(ac.alvo))
        .and_then(|a| ctx.alvos.grupo_de_cima(a));
    let primeiro = cands.iter().find(|c| visivel(c)).copied();
    if let Some(c) = primeiro
        && alvo_de(c.alvo).is_some()
    {
        let e = escolher_entre_empatados(ctx.alvos, cands, visivel, c, dono_face);
        let Some(a) = alvo_de(e.alvo) else {
            return (Escolha::Nada, None);
        };
        return match ctx.alvos.grupo_de_cima(a) {
            Some(p) => {
                // O ponto é o da face quando a face é do mesmo grupo; senão, o do candidato.
                let ponto = match ac_face {
                    Some(ac) if grupo_face == Some(p) => ac.ponto,
                    _ => e.ponto,
                };
                (
                    Escolha::Alvo(AlvoRef::Grupo(p)),
                    Some(captura_de_face(
                        ctx,
                        ponto,
                        AlvoDaCaptura::DoObjeto(AlvoRef::Grupo(p)),
                    )),
                )
            }
            None => (Escolha::Alvo(a), Some(captura_do_candidato(ctx, &e, a))),
        };
    }
    match face {
        FaceSob::Nada => (Escolha::Nada, None),
        FaceSob::Tampa => (Escolha::Tampa, None),
        FaceSob::Outro(id) => (Escolha::Outro(id), None),
        FaceSob::DoObjeto(ac) => match alvo_de(ac.alvo) {
            Some(a) => {
                let alvo = ctx.alvos.grupo_de_cima(a).map_or(a, AlvoRef::Grupo);
                (
                    Escolha::Alvo(alvo),
                    Some(captura_de_face(
                        ctx,
                        ac.ponto,
                        AlvoDaCaptura::DoObjeto(alvo),
                    )),
                )
            }
            None => (Escolha::Nada, None),
        },
    }
}

/// `Aberto(P)`: só o que é de P se escolhe; o resto que o cursor toca vira `Fora`.
fn escolher_aberto(
    ctx: &Contexto,
    regra: RegraDeGrupo,
    cands: &[Candidato],
    visivel: &dyn Fn(&Candidato) -> bool,
    raio: &Raio,
) -> (Escolha, Option<Captura>) {
    // 1. O primeiro visível que é editável (de P).
    for c in cands {
        if let Some(a) = alvo_de(c.alvo)
            && regra.editavel(ctx.alvos, a)
            && visivel(c)
        {
            return (Escolha::Alvo(a), Some(captura_do_candidato(ctx, c, a)));
        }
    }
    // 2. A face: de P, é ela; de outro, `Fora`.
    let face = face_sob_com_regra(ctx, regra, raio);
    if let FaceSob::DoObjeto(ac) = face
        && let Some(a) = alvo_de(ac.alvo)
    {
        return if regra.editavel(ctx.alvos, a) {
            (
                Escolha::Alvo(a),
                Some(captura_de_face(ctx, ac.ponto, AlvoDaCaptura::DoObjeto(a))),
            )
        } else {
            (Escolha::Fora(a), None)
        };
    }
    // 3. Sem face de P: um candidato de fora visível é `Fora`; senão, o que a face disser.
    for c in cands {
        if let Some(a) = alvo_de(c.alvo)
            && !regra.editavel(ctx.alvos, a)
            && visivel(c)
        {
            return (Escolha::Fora(a), None);
        }
    }
    match face {
        FaceSob::Tampa => (Escolha::Tampa, None),
        FaceSob::Outro(id) => (Escolha::Outro(id), None),
        FaceSob::Nada | FaceSob::DoObjeto(_) => (Escolha::Nada, None),
    }
}

/// Entre os candidatos empatados com o vencedor (mesmo tipo e o mesmo ponto), escolhe um. Só vale a regra quando
/// há mais de um dono e algum é grupo do usuário: vence o empatado do mesmo dono da face; sem ele, o de menor id.
/// Fora disso, vale o vencedor.
fn escolher_entre_empatados(
    alvos: &AlvosLivres,
    cands: &[Candidato],
    visivel: &dyn Fn(&Candidato) -> bool,
    vencedor: Candidato,
    dono_face: Option<Option<u32>>,
) -> Candidato {
    let mut empatados: Vec<(Candidato, AlvoRef)> = Vec::new();
    for c in cands {
        if c.tipo != vencedor.tipo
            || distancia(c.ponto, vencedor.ponto) >= TOLERANCIA_DO_EMPATE_MM
            || !visivel(c)
        {
            continue;
        }
        if let Some(a) = alvo_de(c.alvo) {
            empatados.push((*c, a));
        }
    }
    let algum_do_usuario = empatados
        .iter()
        .any(|(_, a)| alvos.grupo_de_cima(*a).is_some());
    let donos: Vec<Option<u32>> = empatados.iter().map(|(_, a)| dono(alvos, *a)).collect();
    let mais_de_um_dono = donos.first().is_some_and(|p| donos.iter().any(|d| d != p));
    if !(algum_do_usuario && mais_de_um_dono) {
        return vencedor;
    }
    if let Some(df) = dono_face
        && let Some((c, _)) = empatados
            .iter()
            .filter(|(_, a)| dono(alvos, *a) == df)
            .min_by_key(|(_, a)| *a)
    {
        return *c;
    }
    empatados
        .iter()
        .min_by_key(|(_, a)| *a)
        .map_or(vencedor, |(c, _)| *c)
}

/// O dono de um alvo para o desempate: o grupo do usuário de cima, ou, se não há, o grupo da peça dele (`None`:
/// solto).
fn dono(alvos: &AlvosLivres, a: AlvoRef) -> Option<u32> {
    alvos.grupo_de_cima(a).or_else(|| match a {
        AlvoRef::Face(id) => alvos.face(id).and_then(|f| f.grupo),
        AlvoRef::Aresta(id) => alvos.aresta(id).and_then(|x| x.grupo),
        AlvoRef::Vertice(id) => alvos.vertice(id).and_then(|v| v.grupo),
        AlvoRef::Instancia(id) => alvos.instancia(id).and_then(|i| i.grupo),
        AlvoRef::Grupo(_) => None,
    })
}

fn alvo_de(a: AlvoDaCaptura) -> Option<AlvoRef> {
    match a {
        AlvoDaCaptura::DoObjeto(r) => Some(r),
        _ => None,
    }
}

/// A captura de um candidato, como a de sempre.
fn captura_do_candidato(ctx: &Contexto, c: &Candidato, a: AlvoRef) -> Captura {
    Captura {
        ponto: c.ponto,
        ponto_objeto: c
            .exato
            .unwrap_or_else(|| ponto_objeto_de_mundo(&ctx.transformacao, c.ponto)),
        tipo: c.tipo,
        alvo: AlvoDaCaptura::DoObjeto(a),
        distancia_px: c.px,
        projetada: false,
    }
}

/// A captura de uma face: o ponto, sem distância em pixels.
fn captura_de_face(ctx: &Contexto, ponto: V3, alvo: AlvoDaCaptura) -> Captura {
    Captura {
        ponto,
        ponto_objeto: ponto_objeto_de_mundo(&ctx.transformacao, ponto),
        tipo: TipoCaptura::Face,
        alvo,
        distancia_px: 0.0,
        projetada: false,
    }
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

/// O que a borracha pega sob o cursor, com a regra de grupo (G5b).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArestaSob {
    /// Nenhuma aresta do objeto em edição ali, ou a primeira aresta visível é de outro objeto.
    Nada,
    /// A primeira aresta visível do objeto que a regra deixa mexer.
    Aresta(AlvoRef),
    /// Há arestas visíveis do objeto, mas nenhuma que a regra deixa mexer.
    Recusada,
}

/// A aresta do objeto em edição sob o cursor para a borracha (B5), com a regra de grupo (G5b): só arestas, sem as
/// escondidas e sem as `soft` (`candidatos` já não as dá). A ponta não atrapalha: a primeira aresta visível da ordem
/// vale, mesmo com uma ponta mais perto. Se essa primeira não é do objeto, `Nada`; senão, vale a primeira do objeto
/// que a regra deixa mexer. Se nenhuma deixa, `Recusada`.
pub fn aresta_sob_a_borracha(ctx: &Contexto, regra: RegraDeGrupo, cursor: (f64, f64)) -> ArestaSob {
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
        // Um laço só, na ordem. A primeira aresta visível decide: se não é do objeto, `Nada`; se é editável, vale na
        // hora. A oclusão só se testa até achar a primeira visível, e depois só para as editáveis.
        let mut recusada = false;
        for c in cands.iter().filter(|c| c.tipo == TipoCaptura::Aresta) {
            let aresta = match c.alvo {
                AlvoDaCaptura::DoObjeto(a @ AlvoRef::Aresta(_)) => Some(a),
                _ => None,
            };
            if recusada && !aresta.is_some_and(|a| regra.editavel(ctx.alvos, a)) {
                continue;
            }
            if c.verificar && escondido_no_modo(ctx, snap, c.ponto) {
                continue;
            }
            // `candidatos` só traz arestas do objeto em edição: este ramo é proteção, não caso comum.
            let Some(a) = aresta else {
                return ArestaSob::Nada;
            };
            if regra.editavel(ctx.alvos, a) {
                return ArestaSob::Aresta(a);
            }
            recusada = true;
        }
        if recusada {
            ArestaSob::Recusada
        } else {
            ArestaSob::Nada
        }
    })
    .unwrap_or(ArestaSob::Nada)
}

/// A aresta do objeto em edição sob o cursor, sem regra de grupo (B5). `None` se não há aresta ali.
pub fn aresta_sob_o_cursor(ctx: &Contexto, cursor: (f64, f64)) -> Option<AlvoRef> {
    match aresta_sob_a_borracha(ctx, RegraDeGrupo::Desligada, cursor) {
        ArestaSob::Aresta(a) => Some(a),
        ArestaSob::Nada | ArestaSob::Recusada => None,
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
