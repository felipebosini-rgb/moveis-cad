//! As operações da planta sobre o **objeto do modelo** selecionado (a seleção da sessão, a mesma
//! da vista 3D): apagar. Cada uma é uma transação do projeto, ou seja, um passo de desfazer.
//!
//! A seleção do modelo vem do [`Mundo`] ([`Mundo::selecao_do_modelo`]). Só os tipos que a planta
//! desenha e edita entram aqui; chapa, decoração e luminária (objetos do 3D) ficam para a vista 3D.

use std::collections::{BTreeMap, BTreeSet};

use cad2d::comandos::{Comando, NomeDoComando};
use cad2d::vistas::Escopo;
use modelo::{
    Abertura, ApoioDoPonto, Eletroduto, Entidade2D, EstadoDoEletroduto, Id, LadoReferencia, Movel,
    Nivel, Parede, Ponto, Ponto2D, PontoPlanta, Projeto, Tx, ponto_no_poligono,
};

use super::maquina::limites;
use super::moveis_da_parede::{acompanhar_moveis, movels_do_pedido};
use super::mover_movel::{ComoVeioOPonto, MovelMovido, mover_movel};
use super::vista::{QueMostrar, item_do_modelo};
use super::{Mundo, Planta};
use crate::selecao::Item;

/// O quanto dois pontos podem estar longe (em mm) e ainda serem o mesmo ponto (a ponta de uma
/// parede e a de outra que encosta nela).
const TOL_MM: f64 = 1.0;

/// O que uma operação da planta muda no modelo: os cantos novos de cada parede e a posição nova de
/// cada abertura (na parede dela). Calculado antes, sem tocar no projeto; a recusa acontece aqui.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Plano {
    pub paredes: BTreeMap<Id<Parede>, (PontoPlanta, PontoPlanta)>,
    pub aberturas: BTreeMap<Id<Abertura>, f64>,
    /// A posição nova de cada ponto (na parede dele), como a das aberturas.
    pub pontos: BTreeMap<Id<Ponto>, f64>,
    /// A posição nova de cada ponto de piso ou de forro, em planta (mm).
    pub pontos_em_planta: BTreeMap<Id<Ponto>, PontoPlanta>,
    /// O móvel que anda, com a posição e o encosto novos (`mover_movel`).
    pub moveis: BTreeMap<Id<Movel>, MovelMovido>,
    /// O que a operação deixou de fazer (um objeto que a planta não move), para a linha de comando.
    pub avisos: Vec<String>,
}

fn igual(a: PontoPlanta, b: PontoPlanta) -> bool {
    (a.x - b.x).hypot(a.y - b.y) <= TOL_MM
}

fn deslocado(p: PontoPlanta, d: (f64, f64)) -> PontoPlanta {
    PontoPlanta {
        x: p.x + d.0,
        y: p.y + d.1,
    }
}

fn comprimento(a: PontoPlanta, b: PontoPlanta) -> f64 {
    (b.x - a.x).hypot(b.y - a.y)
}

/// As paredes do projeto que o `plano` altera, com os cantos já mudados.
fn cantos_depois(
    projeto: &Projeto,
    plano: &Plano,
    parede: Id<Parede>,
) -> Option<(PontoPlanta, PontoPlanta)> {
    if let Some(c) = plano.paredes.get(&parede) {
        return Some(*c);
    }
    projeto.paredes().obter(parede).map(|w| (w.inicio, w.fim))
}

/// Confere que as aberturas de cada parede alterada cabem nela (dentro de 0 e do comprimento, sem
/// se sobrepor). Uma que sairia da parede recusa a operação inteira, com a mensagem dizendo qual.
fn conferir_aberturas(projeto: &Projeto, plano: &Plano) -> Result<(), String> {
    let paredes: BTreeSet<Id<Parede>> = plano.paredes.keys().copied().collect();
    for (id_ab, ab) in projeto.aberturas().iter() {
        let parede = ab.parede;
        let (ini, fim) = match cantos_depois(projeto, plano, parede) {
            Some(c) => c,
            None => continue,
        };
        let pos = plano.aberturas.get(&id_ab).copied().unwrap_or(ab.posicao);
        let comp = comprimento(ini, fim);
        let mudou = paredes.contains(&parede) || plano.aberturas.contains_key(&id_ab);
        if mudou && !(pos >= -TOL_MM && pos + ab.largura <= comp + TOL_MM) {
            return Err(format!(
                "A abertura sairia da parede (ela ficaria de {:.0} a {:.0} mm, a parede tem {:.0} mm). Mova a abertura antes ou escolha outro ponto.",
                pos,
                pos + ab.largura,
                comp
            ));
        }
    }
    // Aberturas movidas ao longo da parede não podem se sobrepor a outra da mesma parede.
    for (id_ab, pos) in &plano.aberturas {
        let Some(ab) = projeto.aberturas().obter(*id_ab) else {
            continue;
        };
        for (outra_id, outra) in projeto.aberturas().iter() {
            if outra_id == *id_ab || outra.parede != ab.parede {
                continue;
            }
            let pos_outra = plano
                .aberturas
                .get(&outra_id)
                .copied()
                .unwrap_or(outra.posicao);
            let sobrepoe =
                *pos < pos_outra + outra.largura - TOL_MM && pos_outra < pos + ab.largura - TOL_MM;
            if sobrepoe {
                return Err("A abertura sobreporia outra da mesma parede.".to_owned());
            }
        }
    }
    Ok(())
}

/// As faces do corpo de uma parede, em mm a partir do eixo, no sentido da normal `n`, pelo lado de
/// referência: Esquerdo [-e, 0], Centro [-e/2, e/2], Direito [0, e] (a mesma conta de `cad2d`).
fn faces_do_corpo(lado: LadoReferencia, espessura: f64) -> [f64; 2] {
    match lado {
        LadoReferencia::Esquerdo => [-espessura, 0.0],
        LadoReferencia::Centro => [-espessura / 2.0, espessura / 2.0],
        LadoReferencia::Direito => [0.0, espessura],
    }
}

/// Uma parede movida, antes do movimento: o eixo (início, unidade e comprimento) e as faces do corpo.
struct EixoMovido {
    a: PontoPlanta,
    u: (f64, f64),
    comprimento: f64,
    faces: [f64; 2],
}

/// Abaixo deste seno (entre a parede em T e a parede movida) a reta da divisória não cruza a reta nova
/// da face: a ponta não tem onde acompanhar o movimento.
const SENO_MINIMO_DA_PONTA_EM_T: f64 = 1e-3;

/// Para onde vai a ponta `p` de uma parede que não se move, quando ela encosta no meio de uma parede
/// movida (um T): ela anda ao longo da própria direção (de `p` para `outro`, a outra ponta dela) até a
/// reta nova do eixo ou da face da parede movida, e continua na mesma distância dele. A divisória não
/// gira: o ângulo dela é o mesmo. `Ok(None)` se `p` não está num eixo ou numa face (com `TOL_MM`).
/// Recusa se a divisória corre (quase) paralela à parede movida e ela anda: não há onde a reta nova
/// cruzar a divisória.
fn ponta_do_t(
    p: PontoPlanta,
    outro: PontoPlanta,
    d: (f64, f64),
    eixos: &[EixoMovido],
) -> Result<Option<PontoPlanta>, String> {
    for e in eixos {
        let (dx, dy) = (p.x - e.a.x, p.y - e.a.y);
        let t = dx * e.u.0 + dy * e.u.1;
        let n = (-e.u.1, e.u.0);
        let distancia = dx * n.0 + dy * n.1;
        let no_eixo_ou_na_face =
            distancia.abs() <= TOL_MM || e.faces.iter().any(|f| (distancia - f).abs() <= TOL_MM);
        if t >= -TOL_MM && t <= e.comprimento + TOL_MM && no_eixo_ou_na_face {
            let andou = n.0 * d.0 + n.1 * d.1;
            let (vx, vy) = (outro.x - p.x, outro.y - p.y);
            let c = vx.hypot(vy);
            // Sem direção (a divisória não tem comprimento), ou sem movimento na normal: fica.
            if c <= TOL_MM || andou.abs() <= 1e-9 {
                return Ok(Some(p));
            }
            let (ux, uy) = (vx / c, vy / c);
            // Quanto a ponta avança ao longo da divisória para cruzar a reta nova: `andou / seno`.
            let seno = ux * n.0 + uy * n.1;
            if seno.abs() < SENO_MINIMO_DA_PONTA_EM_T {
                return Err(
                    "Uma parede encostada na parede movida corre paralela a ela: a ponta dela não pode acompanhar o movimento. Mova-a antes."
                        .to_owned(),
                );
            }
            let s = andou / seno;
            return Ok(Some(PontoPlanta {
                x: p.x + ux * s,
                y: p.y + uy * s,
            }));
        }
    }
    Ok(None)
}

/// Onde fica uma posição (medida a partir do início) quando a parede passa de `ini..fim` para
/// `ini2..fim2`: a mesma coordenada no mundo, projetada no eixo novo.
fn posicao_no_eixo_novo(
    pos: f64,
    ini: PontoPlanta,
    fim: PontoPlanta,
    ini2: PontoPlanta,
    fim2: PontoPlanta,
) -> f64 {
    let c = comprimento(ini, fim);
    let c2 = comprimento(ini2, fim2);
    if c <= TOL_MM || c2 <= TOL_MM {
        return pos;
    }
    let x = ini.x + pos * (fim.x - ini.x) / c;
    let y = ini.y + pos * (fim.y - ini.y) / c;
    ((x - ini2.x) * (fim2.x - ini2.x) + (y - ini2.y) * (fim2.y - ini2.y)) / c2
}

/// R4: quando o início de uma parede do plano anda e a parede não se move inteira (uma ligada, ou a
/// ponta inicial que o esticar leva), as posições das aberturas e dos pontos dela, medidas a partir
/// do início, são corrigidas para ficarem no mesmo lugar da obra. Se uma sair da parede, a conferência
/// recusa a operação depois. `inteiras` são as paredes que se movem inteiras (a posição delas não muda).
fn compensar_inicio(projeto: &Projeto, plano: &mut Plano, inteiras: &BTreeSet<Id<Parede>>) {
    let mut andaram = Vec::new();
    for (id, (ini2, fim2)) in &plano.paredes {
        if inteiras.contains(id) {
            continue;
        }
        let Some(w) = projeto.paredes().obter(*id) else {
            continue;
        };
        if *ini2 != w.inicio {
            andaram.push((*id, w.inicio, w.fim, *ini2, *fim2));
        }
    }
    for (parede, ini, fim, ini2, fim2) in andaram {
        for (id_ab, ab) in projeto.aberturas().iter() {
            if ab.parede == parede {
                let nova = posicao_no_eixo_novo(ab.posicao, ini, fim, ini2, fim2);
                plano.aberturas.insert(id_ab, nova);
            }
        }
        for (id_pt, pt) in projeto.pontos().iter() {
            if let ApoioDoPonto::Parede {
                parede: apoiado,
                posicao,
                ..
            } = pt.apoio
                && apoiado == parede
            {
                let nova = posicao_no_eixo_novo(posicao, ini, fim, ini2, fim2);
                plano.pontos.insert(id_pt, nova);
            }
        }
    }
}

/// Recusa se um ponto do plano sairia da parede dele (a posição fora de 0 e do comprimento).
fn conferir_pontos(projeto: &Projeto, plano: &Plano) -> Result<(), String> {
    for (id, pos) in &plano.pontos {
        let Some(pt) = projeto.pontos().obter(*id) else {
            continue;
        };
        let ApoioDoPonto::Parede { parede, .. } = pt.apoio else {
            continue;
        };
        let Some((ini, fim)) = cantos_depois(projeto, plano, parede) else {
            continue;
        };
        let comp = comprimento(ini, fim);
        if !(*pos >= -TOL_MM && *pos <= comp + TOL_MM) {
            return Err(format!(
                "O ponto sairia da parede (ele ficaria a {} mm do início, e a parede tem {} mm). Mova a parede ou o ponto antes.",
                cad2d::comandos::numero_em_texto(*pos),
                cad2d::comandos::numero_em_texto(comp)
            ));
        }
    }
    Ok(())
}

/// R10: mover ou esticar paredes não atualiza o contorno dos cômodos. Com algum cômodo no projeto
/// e parede no plano, a operação avisa (o móvel é outra conta: `moveis_da_parede.rs`).
fn avisar_comodos(projeto: &Projeto, plano: &mut Plano) {
    if !plano.paredes.is_empty() && !projeto.comodos().is_empty() {
        plano
            .avisos
            .push("cômodos não acompanham; confira.".to_owned());
    }
}

/// Diferença (mm) abaixo da qual uma posição de ponto não mudou (um arredondamento não conta).
const TOL_MM_DO_PONTO: f64 = 1e-6;

/// Prende cada posição de ponto de parede do plano em `0..=comprimento` da parede dele. A
/// conferência já aceitou o que está até 1 mm fora; aqui o valor que passou volta para a ponta.
fn prender_pontos(projeto: &Projeto, plano: &mut Plano) {
    let limites: Vec<(Id<Ponto>, f64)> = plano
        .pontos
        .keys()
        .filter_map(|id| {
            let pt = projeto.pontos().obter(*id)?;
            let ApoioDoPonto::Parede { parede, .. } = pt.apoio else {
                return None;
            };
            let (ini, fim) = cantos_depois(projeto, plano, parede)?;
            Some((*id, comprimento(ini, fim)))
        })
        .collect();
    for (id, comp) in limites {
        if let Some(pos) = plano.pontos.get_mut(&id) {
            *pos = pos.clamp(0.0, comp);
        }
    }
}

/// Quantos pontos do plano mudam de lugar (mais de `TOL_MM_DO_PONTO` do gravado).
fn pontos_que_mudam(projeto: &Projeto, plano: &Plano) -> usize {
    let mut n = 0;
    for (id, pos) in &plano.pontos {
        if let Some(ApoioDoPonto::Parede { posicao, .. }) =
            projeto.pontos().obter(*id).map(|p| &p.apoio)
            && (posicao - pos).abs() > TOL_MM_DO_PONTO
        {
            n += 1;
        }
    }
    for (id, q) in &plano.pontos_em_planta {
        if let Some(ApoioDoPonto::Piso { ponto, .. } | ApoioDoPonto::Forro { ponto, .. }) =
            projeto.pontos().obter(*id).map(|p| &p.apoio)
            && ((ponto.x - q.x).abs() > TOL_MM_DO_PONTO || (ponto.y - q.y).abs() > TOL_MM_DO_PONTO)
        {
            n += 1;
        }
    }
    n
}

/// Comprimento, em mm, até o qual uma parede conta como de comprimento zero (o do modelo, R2).
const COMPRIMENTO_ZERO_MM: f64 = 1e-6;

/// Recusa se uma parede do plano (a movida ou uma ligada) ficaria mais curta que o mínimo da parede
/// (o do PAR) e encurtou. Uma parede de comprimento zero não existe no modelo (R2): se o plano a leva
/// junto (um arquivo antigo, S8), recusa com a mensagem de apagá-la antes, sem o identificador.
fn conferir_comprimentos(projeto: &Projeto, plano: &Plano) -> Result<(), String> {
    let (minimo, _) = limites::COMPRIMENTO_DA_PAREDE;
    for (id, (ini, fim)) in &plano.paredes {
        let Some(antiga) = projeto.paredes().obter(*id) else {
            continue;
        };
        let nova = comprimento(*ini, *fim);
        if nova < minimo && nova < comprimento(antiga.inicio, antiga.fim) {
            return Err(format!(
                "A operação deixaria uma parede com {} mm: precisa ter pelo menos {} mm.",
                cad2d::comandos::numero_em_texto(nova),
                cad2d::comandos::numero_em_texto(minimo)
            ));
        }
        if nova <= COMPRIMENTO_ZERO_MM {
            return Err("há uma parede de comprimento zero ligada; apague-a primeiro".to_owned());
        }
    }
    Ok(())
}

/// Mover os objetos de `itens` por `d`. A parede vai inteira; as paredes que encostavam nas pontas
/// dela acompanham (esticam), para não abrir buraco no canto. Uma abertura da parede que não se
/// move projeta o deslocamento no eixo da parede e fica dentro dela.
pub(crate) fn planejar_mover(
    projeto: &Projeto,
    itens: &[Item],
    d: (f64, f64),
    como: ComoVeioOPonto,
) -> Result<Plano, String> {
    let mut plano = Plano::default();
    let movidas: BTreeSet<Id<Parede>> = itens
        .iter()
        .filter_map(|i| match i {
            Item::Parede(p) => Some(*p),
            _ => None,
        })
        .collect();
    let mut pontos_antigos: Vec<PontoPlanta> = Vec::new();
    let mut eixos: Vec<EixoMovido> = Vec::new();
    for id in &movidas {
        let Some(w) = projeto.paredes().obter(*id) else {
            continue;
        };
        pontos_antigos.push(w.inicio);
        pontos_antigos.push(w.fim);
        let c = comprimento(w.inicio, w.fim);
        if c > TOL_MM {
            eixos.push(EixoMovido {
                a: w.inicio,
                u: ((w.fim.x - w.inicio.x) / c, (w.fim.y - w.inicio.y) / c),
                comprimento: c,
                faces: faces_do_corpo(w.lado_referencia, w.espessura),
            });
        }
        plano
            .paredes
            .insert(*id, (deslocado(w.inicio, d), deslocado(w.fim, d)));
    }
    for (id, w) in projeto.paredes().iter() {
        if movidas.contains(&id) {
            continue;
        }
        // Uma ponta no canto da parede movida vai com ela; a que encosta no meio dela (um T) anda
        // na perpendicular (R3).
        let ponta = |p: PontoPlanta, outro: PontoPlanta| -> Result<PontoPlanta, String> {
            if pontos_antigos.iter().any(|o| igual(*o, p)) {
                Ok(deslocado(p, d))
            } else {
                Ok(ponta_do_t(p, outro, d, &eixos)?.unwrap_or(p))
            }
        };
        let ini = ponta(w.inicio, w.fim)?;
        let fim = ponta(w.fim, w.inicio)?;
        if ini != w.inicio || fim != w.fim {
            plano.paredes.insert(id, (ini, fim));
        }
    }
    compensar_inicio(projeto, &mut plano, &movidas);
    avisar_comodos(projeto, &mut plano);
    acompanhar_moveis(projeto, &mut plano, &movidas, d, &movels_do_pedido(itens));
    for item in itens {
        match item {
            Item::Parede(_) => {}
            Item::Abertura(a) => {
                let Some(ab) = projeto.aberturas().obter(*a) else {
                    continue;
                };
                if movidas.contains(&ab.parede) {
                    continue;
                }
                // Sobre a parede já ajustada (o início que anda); a posição parte do que a
                // compensação deu.
                let Some((ini, fim)) = cantos_depois(projeto, &plano, ab.parede) else {
                    continue;
                };
                let comp = comprimento(ini, fim);
                if comp <= TOL_MM {
                    continue;
                }
                let u = ((fim.x - ini.x) / comp, (fim.y - ini.y) / comp);
                let t = d.0 * u.0 + d.1 * u.1;
                let base = plano.aberturas.get(a).copied().unwrap_or(ab.posicao);
                // Sem corte: uma posição fora da parede é recusada por conferir_aberturas (R11).
                let nova = base + t;
                plano.aberturas.insert(*a, nova);
            }
            Item::Ponto(p) => {
                let Some(pt) = projeto.pontos().obter(*p) else {
                    continue;
                };
                match &pt.apoio {
                    // Na parede, o ponto vai com a parede se ela se move; senão anda no eixo dela.
                    // Sem prender: o que sair da parede é recusado por `conferir_pontos`.
                    ApoioDoPonto::Parede {
                        parede, posicao, ..
                    } => {
                        if movidas.contains(parede) {
                            continue;
                        }
                        let Some((ini, fim)) = cantos_depois(projeto, &plano, *parede) else {
                            continue;
                        };
                        let comp = comprimento(ini, fim);
                        if comp <= TOL_MM {
                            continue;
                        }
                        let u = ((fim.x - ini.x) / comp, (fim.y - ini.y) / comp);
                        let t = d.0 * u.0 + d.1 * u.1;
                        let base = plano.pontos.get(p).copied().unwrap_or(*posicao);
                        let nova = base + t;
                        // Um ponto que não muda não entra no plano (não conta, não é gravado).
                        // Se a parede dele está no plano (ela estica ou anda), o ponto entra sempre: a
                        // conferência recusa o que sairia da parede. Senão, só entra se mudou.
                        let parede_no_plano = plano.paredes.contains_key(parede);
                        if parede_no_plano || (nova - *posicao).abs() > TOL_MM_DO_PONTO {
                            plano.pontos.insert(*p, nova);
                        } else {
                            plano.pontos.remove(p);
                        }
                    }
                    // No piso e no forro, o ponto anda em X e Y e tem de ficar no mesmo cômodo.
                    ApoioDoPonto::Piso { comodo, ponto }
                    | ApoioDoPonto::Forro { comodo, ponto } => {
                        let Some(c) = projeto.comodos().obter(*comodo) else {
                            continue;
                        };
                        let base = plano.pontos_em_planta.get(p).copied().unwrap_or(*ponto);
                        let novo = PontoPlanta {
                            x: base.x + d.0,
                            y: base.y + d.1,
                        };
                        if !ponto_no_poligono(novo, &c.contorno) {
                            // Com parede na seleção, o ponto fica onde estava e o aviso diz qual.
                            if movidas.is_empty() {
                                return Err("O ponto sairia do cômodo.".to_owned());
                            }
                            plano.pontos_em_planta.remove(p);
                            plano.avisos.push(format!(
                                "O ponto ({}) ficou onde estava: ele sairia do cômodo.",
                                pt.tipo.sigla()
                            ));
                            continue;
                        }
                        if (novo.x - ponto.x).abs() > TOL_MM_DO_PONTO
                            || (novo.y - ponto.y).abs() > TOL_MM_DO_PONTO
                        {
                            plano.pontos_em_planta.insert(*p, novo);
                        } else {
                            plano.pontos_em_planta.remove(p);
                        }
                    }
                }
            }
            Item::Movel(_) => {}
            outro => plano.avisos.push(format!(
                "{} não se move pela planta: use o painel do objeto.",
                nome_do_tipo(*outro)
            )),
        }
    }
    // Os móveis vêm depois das paredes: o encosto é conferido na parede como ela fica no plano.
    if d != (0.0, 0.0) {
        let novos = {
            let cantos = |p: Id<Parede>| cantos_depois(projeto, &plano, p);
            let mut novos = Vec::new();
            for item in itens {
                let Item::Movel(m) = item else { continue };
                let Some(antes) = projeto.moveis().obter(*m) else {
                    continue;
                };
                let Some(depois) = mover_movel(projeto, *m, d, como, &movidas, &cantos) else {
                    continue;
                };
                let anda = (depois.posicao.translacao[0] - antes.posicao.translacao[0]).abs()
                    > TOL_MM_DO_PONTO
                    || (depois.posicao.translacao[1] - antes.posicao.translacao[1]).abs()
                        > TOL_MM_DO_PONTO;
                let vinculo_mudou = depois.encostado_em != antes.encostado_em;
                if !anda && !vinculo_mudou {
                    continue;
                }
                let aviso = vinculo_mudou.then(|| match depois.encostado_em {
                    Some(_) => format!("O móvel «{}» encostou na parede.", antes.nome),
                    None => format!(
                        "O móvel «{}» não está mais encostado: ele sai da elevação da parede.",
                        antes.nome
                    ),
                });
                novos.push((*m, depois, aviso));
            }
            novos
        };
        for (m, movido, aviso) in novos {
            plano.moveis.insert(m, movido);
            plano.avisos.extend(aviso);
        }
    }
    conferir_comprimentos(projeto, &plano)?;
    conferir_aberturas(projeto, &plano)?;
    conferir_pontos(projeto, &plano)?;
    prender_pontos(projeto, &mut plano);
    Ok(plano)
}

/// Esticar as paredes de `itens` pela ponta mais próxima de `base`, até ela ser levada por `d`
/// (`destino - base`). A parede ligada naquela ponta acompanha. Recusa se uma abertura sairia da
/// parede (com a mensagem) ou se a parede ficaria sem comprimento.
pub(crate) fn planejar_esticar(
    projeto: &Projeto,
    itens: &[Item],
    base: Ponto2D,
    destino: Ponto2D,
) -> Result<Plano, String> {
    let d = (destino.x - base.x, destino.y - base.y);
    let base_p = PontoPlanta {
        x: base.x,
        y: base.y,
    };
    let mut plano = Plano::default();
    let paredes_do_pedido: BTreeSet<Id<Parede>> = itens
        .iter()
        .filter_map(|i| match i {
            Item::Parede(p) => Some(*p),
            _ => None,
        })
        .collect();
    for id in &paredes_do_pedido {
        let Some(w) = projeto.paredes().obter(*id) else {
            continue;
        };
        let na_inicio = comprimento(base_p, w.inicio) <= comprimento(base_p, w.fim);
        let antigo = if na_inicio { w.inicio } else { w.fim };
        let novo = deslocado(antigo, d);
        let (ini, fim) = if na_inicio {
            (novo, w.fim)
        } else {
            (w.inicio, novo)
        };
        plano.paredes.insert(*id, (ini, fim));
        // As paredes ligadas nessa ponta acompanham.
        for (outra_id, outra) in projeto.paredes().iter() {
            if outra_id == *id || paredes_do_pedido.contains(&outra_id) {
                continue;
            }
            let mut ini_o = outra.inicio;
            let mut fim_o = outra.fim;
            let mut mudou = false;
            if igual(outra.inicio, antigo) {
                ini_o = novo;
                mudou = true;
            }
            if igual(outra.fim, antigo) {
                fim_o = novo;
                mudou = true;
            }
            if mudou {
                plano.paredes.insert(outra_id, (ini_o, fim_o));
            }
        }
    }
    for item in itens {
        if let Item::Abertura(_)
        | Item::Movel(_)
        | Item::Decoracao(_)
        | Item::Pilar(_)
        | Item::Viga(_)
        | Item::Laje(_)
        | Item::Escada(_)
        | Item::Ponto(_)
        | Item::Cobertura(_) = item
        {
            // O eletrodoméstico não tem Mover pela planta: o caminho dele é o 3D ou o painel.
            let caminho = if matches!(item, Item::Decoracao(_)) {
                "use o 3D ou o painel do objeto"
            } else {
                "use Mover ou o painel do objeto"
            };
            plano.avisos.push(format!(
                "{} não se estica pela planta: {caminho}.",
                nome_do_tipo(*item)
            ));
        }
    }
    if plano.paredes.is_empty() {
        return Err("Nenhuma parede selecionada para esticar.".to_owned());
    }
    compensar_inicio(projeto, &mut plano, &BTreeSet::new());
    avisar_comodos(projeto, &mut plano);
    acompanhar_moveis(
        projeto,
        &mut plano,
        &BTreeSet::new(),
        (0.0, 0.0),
        // O esticar não move móvel (D3c): nenhum móvel sai da conta do passo de paredes.
        &BTreeSet::new(),
    );
    conferir_comprimentos(projeto, &plano)?;
    conferir_aberturas(projeto, &plano)?;
    conferir_pontos(projeto, &plano)?;
    prender_pontos(projeto, &mut plano);
    Ok(plano)
}

/// Abaixo deste seno (entre a ligada e a parede trocada) a ligada é tratada como colinear: não muda.
/// O deslize da ponta é `deslocamento / seno`; com 0,25 (cerca de 15 graus) ele fica em no máximo
/// 4 vezes o deslocamento do eixo (meia espessura ou a espessura), em vez de metros numa ligada
/// quase paralela.
const SENO_MINIMO_DA_LIGADA_NA_TROCA: f64 = 0.25;

/// R7 (troca do lado de referência): o eixo de `parede` anda `andar` mm na normal, e o corpo dela fica
/// onde estava (o lado de referência muda, a face física não). Cada parede ligada por uma ponta à ponta
/// antiga dela (a até `TOL_MM`) e não colinear tem essa ponta deslizada ao longo da própria direção até
/// a reta nova do eixo (R1): a direção e o lado de referência dela não mudam, só o comprimento. As
/// colineares e as que encostam no meio do eixo (T) não mudam. As aberturas e os pontos da ligada
/// acompanham a ponta que anda (R4). Recusa se uma ligada ficaria abaixo do mínimo ou invertida.
pub(crate) fn planejar_troca_de_lado(
    projeto: &Projeto,
    parede: Id<Parede>,
    andar: f64,
) -> Result<Plano, String> {
    let w = projeto
        .paredes()
        .obter(parede)
        .ok_or_else(|| "A parede não existe mais.".to_owned())?;
    let c = comprimento(w.inicio, w.fim);
    if c <= TOL_MM {
        return Err(
            "A parede não tem comprimento: apague-a antes de trocar o lado de referência."
                .to_owned(),
        );
    }
    let u = ((w.fim.x - w.inicio.x) / c, (w.fim.y - w.inicio.y) / c);
    let n = (-u.1, u.0);
    let d = (andar * n.0, andar * n.1);
    let minimo = limites::COMPRIMENTO_DA_PAREDE.0;
    let mut plano = Plano::default();
    plano
        .paredes
        .insert(parede, (deslocado(w.inicio, d), deslocado(w.fim, d)));
    for (id, outra) in projeto.paredes().iter() {
        let c_outra = comprimento(outra.inicio, outra.fim);
        if id == parede || c_outra <= TOL_MM {
            continue;
        }
        let uo = (
            (outra.fim.x - outra.inicio.x) / c_outra,
            (outra.fim.y - outra.inicio.y) / c_outra,
        );
        if (u.0 * uo.1 - u.1 * uo.0).abs() < SENO_MINIMO_DA_LIGADA_NA_TROCA {
            continue;
        }
        let (mut ini, mut fim, mut mudou) = (outra.inicio, outra.fim, false);
        for no_inicio in [true, false] {
            // `p` é a ponta que encosta no eixo; `q` a outra; `dir` vai de `p` para `q`.
            let (p, q, dir) = if no_inicio {
                (outra.inicio, outra.fim, uo)
            } else {
                (outra.fim, outra.inicio, (-uo.0, -uo.1))
            };
            if !igual(p, w.inicio) && !igual(p, w.fim) {
                continue;
            }
            // Onde a reta da ligada (de `p`, na direção `dir`) cruza a reta nova do eixo. `dir · n` é o
            // seno (em módulo), que já passou do mínimo, então a divisão é segura.
            let distancia = (p.x - w.inicio.x - d.0) * n.0 + (p.y - w.inicio.y - d.1) * n.1;
            let t = -distancia / (dir.0 * n.0 + dir.1 * n.1);
            let x = PontoPlanta {
                x: p.x + dir.0 * t,
                y: p.y + dir.1 * t,
            };
            // O que sobra da ligada, de `x` até `q`, no sentido de `dir`: negativo se ela inverteria.
            let sobra = (q.x - x.x) * dir.0 + (q.y - x.y) * dir.1;
            if sobra < minimo && sobra < comprimento(p, q) {
                return Err(format!(
                    "A troca deixaria uma parede ligada com {} mm: precisa ter pelo menos {} mm.",
                    cad2d::comandos::numero_em_texto(sobra.max(0.0)),
                    cad2d::comandos::numero_em_texto(minimo)
                ));
            }
            if no_inicio {
                ini = x;
            } else {
                fim = x;
            }
            mudou = true;
        }
        if mudou {
            plano.paredes.insert(id, (ini, fim));
        }
    }
    compensar_inicio(projeto, &mut plano, &BTreeSet::from([parede]));
    conferir_aberturas(projeto, &plano)?;
    conferir_pontos(projeto, &plano)?;
    prender_pontos(projeto, &mut plano);
    Ok(plano)
}

/// Escreve um plano numa transação que já está aberta (o chamador decide o passo de desfazer).
pub(crate) fn escrever_plano(tx: &mut Tx<'_>, plano: &Plano) -> Result<(), modelo::Erro> {
    for (id, (ini, fim)) in &plano.paredes {
        tx.alterar(*id, |w: &mut Parede| {
            w.inicio = *ini;
            w.fim = *fim;
        })?;
    }
    for (id, pos) in &plano.aberturas {
        tx.alterar(*id, |a: &mut Abertura| a.posicao = *pos)?;
    }
    for (id, pos) in &plano.pontos {
        tx.alterar(*id, |p: &mut Ponto| {
            if let ApoioDoPonto::Parede { posicao, .. } = &mut p.apoio {
                *posicao = *pos;
            }
        })?;
    }
    for (id, movido) in &plano.moveis {
        tx.alterar(*id, |m: &mut Movel| {
            m.posicao = movido.posicao;
            m.encostado_em = movido.encostado_em;
        })?;
    }
    for (id, pos) in &plano.pontos_em_planta {
        tx.alterar(*id, |p: &mut Ponto| match &mut p.apoio {
            ApoioDoPonto::Piso { ponto, .. } | ApoioDoPonto::Forro { ponto, .. } => *ponto = *pos,
            ApoioDoPonto::Parede { .. } => {}
        })?;
    }
    Ok(())
}

/// Aplica um plano numa transação (um passo de desfazer). Devolve quantos objetos mudaram.
pub(crate) fn aplicar_plano(
    mundo: &mut Mundo<'_>,
    plano: &Plano,
    nome: &str,
) -> Result<usize, String> {
    let pontos = pontos_que_mudam(mundo.projeto, plano);
    mundo.transacao(nome, |tx| escrever_plano(tx, plano))?;
    Ok(plano.paredes.len() + plano.aberturas.len() + pontos + plano.moveis.len())
}

/// Os objetos do modelo que a planta apaga (os da seleção da sessão que ela desenha).
pub(super) fn itens_apagaveis(mundo: &Mundo<'_>) -> Vec<Item> {
    mundo
        .selecao_do_modelo
        .as_deref()
        .map(|s| {
            s.itens()
                .filter(|i| {
                    matches!(
                        i,
                        Item::Parede(_)
                            | Item::Abertura(_)
                            | Item::Movel(_)
                            | Item::Decoracao(_)
                            | Item::Pilar(_)
                            | Item::Viga(_)
                            | Item::Laje(_)
                            | Item::Escada(_)
                            | Item::Ponto(_)
                            | Item::Cobertura(_)
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Se a planta trata este item como objeto seu. A decoração só conta quando é eletrodoméstico gerado
/// (com receita, `parametrico`): um importado comum, mesmo em quarentena, tem contorno na planta mas
/// não é eletrodoméstico, e segue fora dos comandos como antes do PR 6 (N5).
fn e_objeto_da_planta(projeto: &Projeto, item: &Item) -> bool {
    match item {
        Item::Decoracao(malha) => projeto
            .malhas()
            .obter(*malha)
            .is_some_and(|objeto| objeto.parametrico.is_some()),
        _ => true,
    }
}

/// Tira da lista de apagar as aberturas e os pontos cuja parede também está nela. A parede leva os
/// dois na cascata do modelo; apagá-los de novo faria a transação inteira ser recusada (R1).
fn sem_os_que_a_parede_leva(projeto: &Projeto, itens: Vec<Item>) -> Vec<Item> {
    let paredes: BTreeSet<Id<Parede>> = itens
        .iter()
        .filter_map(|i| match i {
            Item::Parede(p) => Some(*p),
            _ => None,
        })
        .collect();
    itens
        .into_iter()
        .filter(|i| {
            let parede_do_item = match i {
                Item::Abertura(a) => projeto.aberturas().obter(*a).map(|ab| ab.parede),
                Item::Ponto(p) => projeto.pontos().obter(*p).and_then(|pt| match pt.apoio {
                    ApoioDoPonto::Parede { parede, .. } => Some(parede),
                    _ => None,
                }),
                _ => None,
            };
            !parede_do_item.is_some_and(|p| paredes.contains(&p))
        })
        .collect()
}

/// Frase da regra 4 (E6a): M, S, copiar e girar não mexem no eletroduto, que acompanha os pontos.
const MSG_ACOMPANHA_ELETRODUTO: &str =
    "O eletroduto acompanha os pontos. Para mudar a curva, arraste o meio dele.";

/// O eletroduto sai na cascata (E6a) se um dos dois pontos dele está em `itens`, ou a parede de um
/// deles. Ele não é marcado antes: o modelo o tira junto com o ponto.
fn eletroduto_sai_na_cascata(
    projeto: &Projeto,
    eletroduto: Id<Eletroduto>,
    itens: &[Item],
) -> bool {
    let Some(e) = projeto.eletrodutos().obter(eletroduto) else {
        return false;
    };
    [e.a, e.b].into_iter().any(|ponto| {
        let parede_do_ponto = projeto.pontos().obter(ponto).and_then(|pt| match pt.apoio {
            ApoioDoPonto::Parede { parede, .. } => Some(parede),
            _ => None,
        });
        itens.iter().any(|i| match i {
            Item::Ponto(p) => *p == ponto,
            Item::Parede(w) => parede_do_ponto == Some(*w),
            _ => false,
        })
    })
}

/// Apaga um objeto na transação. A parede leva as aberturas e os pontos apoiados nela (cascata do
/// modelo), e solta os móveis encostados.
fn apagar_no_tx(tx: &mut Tx<'_>, item: Item) -> Result<(), modelo::Erro> {
    match item {
        Item::Parede(p) => tx.remover_parede_em_cascata(p),
        Item::Movel(m) => tx.remover_movel_em_cascata(m),
        Item::Abertura(a) => tx.remover(a).map(|_| ()),
        Item::Pilar(p) => tx.remover(p).map(|_| ()),
        Item::Viga(v) => tx.remover(v).map(|_| ()),
        Item::Laje(l) => tx.remover(l).map(|_| ()),
        Item::Escada(e) => tx.remover(e).map(|_| ()),
        Item::Ponto(p) => tx.remover_ponto_em_cascata(p),
        Item::Eletroduto(e) => tx
            .alterar(e, |x| x.estado = EstadoDoEletroduto::Recusado)
            .map(|_| ()),
        Item::Cobertura(c) => tx.remover(c).map(|_| ()),
        Item::Decoracao(d) => crate::sessao::apagar_eletro_no_tx(tx, d),
        Item::ModeloLivre(m) => tx.remover(m).map(|_| ()),
        Item::Chapa(_) | Item::Luminaria(_) => Ok(()),
    }
}

/// O nome de uma decoração na mensagem: "louça ou metal" (a receita é de louça ou metal) ou
/// "eletrodoméstico". Assim a planta não chama a bacia de eletrodoméstico (M7).
fn nome_da_decoracao(projeto: &Projeto, id: Id<modelo::ObjetoMalha>) -> &'static str {
    let louca = projeto
        .malhas()
        .obter(id)
        .and_then(|m| m.parametrico)
        .is_some_and(|r| objetos::grupo(&r.tipo) == objetos::Grupo::Loucas);
    if louca {
        "louça ou metal"
    } else {
        "eletrodoméstico"
    }
}

/// O nome de um conjunto de decorações só: "louça ou metal" se são todas louças, "eletrodoméstico" se
/// são todos eletrodomésticos, "objeto" se misturados.
fn nome_das_decoracoes(projeto: &Projeto, itens: &[Item]) -> &'static str {
    let nomes: BTreeSet<&'static str> = itens
        .iter()
        .filter_map(|i| match i {
            Item::Decoracao(id) => Some(nome_da_decoracao(projeto, *id)),
            _ => None,
        })
        .collect();
    match nomes.len() {
        1 => nomes.into_iter().next().unwrap_or("objeto"),
        _ => "objeto",
    }
}

/// O nome de um item para a mensagem: a decoração pelo nome dela, o resto pelo tipo.
fn nome_do_item(projeto: &Projeto, item: Item) -> &'static str {
    match item {
        Item::Decoracao(id) => nome_da_decoracao(projeto, id),
        outro => nome_do_tipo(outro),
    }
}

/// Nome do tipo do objeto, para o passo de desfazer ("Apagar parede").
fn nome_do_tipo(item: Item) -> &'static str {
    match item {
        Item::Parede(_) => "parede",
        Item::Abertura(_) => "abertura",
        Item::Movel(_) => "móvel",
        Item::Pilar(_) => "pilar",
        Item::Viga(_) => "viga",
        Item::Laje(_) => "laje",
        Item::Escada(_) => "escada",
        Item::Ponto(_) => "ponto",
        Item::Eletroduto(_) => "eletroduto",
        Item::Cobertura(_) => "cobertura",
        Item::Decoracao(_) => "eletrodoméstico",
        Item::ModeloLivre(_) => "modelo livre",
        Item::Chapa(_) | Item::Luminaria(_) => "objeto",
    }
}

impl Planta {
    /// Os objetos do modelo selecionados que a planta gerada está mostrando agora (R9): um objeto
    /// escolhido no 3D, fora desta vista (outro nível, outro seletor), não se apaga daqui.
    fn itens_apagaveis_visiveis(&mut self, mundo: &Mundo<'_>) -> Vec<Item> {
        // Só o que a planta gerada mostra (R9). O modelo livre não está nela (`itens_apagaveis` não o traz), então
        // nem Delete nem COPIAR/GIRAR o alcançam: ele se apaga e se gira pela vista 3D.
        let itens = itens_apagaveis(mundo);
        if itens.is_empty() || !self.e_planta_gerada() {
            return Vec::new();
        }
        self.garantir_caches(mundo);
        let Some((_, v)) = self.cache_gerada.as_ref() else {
            return Vec::new();
        };
        itens
            .into_iter()
            .filter(|i| {
                e_objeto_da_planta(mundo.projeto, i)
                    && i.uuid_do_modelo()
                        .is_some_and(|u| v.objetos.entidades.contains_key(&u))
            })
            .collect()
    }

    /// R12 e o eletrodoméstico (I1). COPIAR e GIRAR ainda não existem para objetos do modelo, e o
    /// eletrodoméstico (gerado por código) não se move, nem se gira, nem se estica pela planta: o
    /// movimento é pelo 3D ou pelo painel do objeto. Com objeto do modelo visível e selecionado,
    /// devolve a recusa com a mensagem; `None` se o comando segue. Mover e esticar só recusam quando só
    /// há eletrodomésticos: com paredes na seleção seguem, e o aviso do plano diz o que ficou de fora.
    pub(super) fn recusa_de_edicao_do_modelo(
        &mut self,
        mundo: &Mundo<'_>,
        verbo: NomeDoComando,
    ) -> Option<String> {
        let itens = self.itens_apagaveis_visiveis(mundo);
        if itens.is_empty()
            && matches!(
                verbo,
                NomeDoComando::Copiar
                    | NomeDoComando::Girar
                    | NomeDoComando::Mover
                    | NomeDoComando::Esticar
            )
            && !self.eletrodutos_visiveis(mundo).is_empty()
        {
            return Some(MSG_ACOMPANHA_ELETRODUTO.to_owned());
        }
        let primeiro = *itens.first()?;
        let so_eletros = itens.iter().all(|i| matches!(i, Item::Decoracao(_)));
        let com_eletro = itens.iter().any(|i| matches!(i, Item::Decoracao(_)));
        let pelo_3d = "use o 3D ou o painel do objeto.";
        match verbo {
            NomeDoComando::Copiar | NomeDoComando::Girar => {
                let acao = if verbo == NomeDoComando::Copiar {
                    "Copiar"
                } else {
                    "Girar"
                };
                if so_eletros {
                    let nome = nome_das_decoracoes(mundo.projeto, &itens);
                    return Some(if verbo == NomeDoComando::Copiar {
                        format!("Copiar {nome} ainda não existe.")
                    } else {
                        format!("Girar {nome} não se faz pela planta: {pelo_3d}")
                    });
                }
                let tipo = if itens
                    .iter()
                    .all(|i| nome_do_tipo(*i) == nome_do_tipo(primeiro))
                {
                    nome_do_tipo(primeiro)
                } else {
                    "objetos"
                };
                let fim = if com_eletro {
                    "o eletrodoméstico ou a louça não se copia nem se gira pela planta."
                } else {
                    "use mover."
                };
                Some(format!("{acao} {tipo} ainda não existe; {fim}"))
            }
            NomeDoComando::Mover | NomeDoComando::Esticar if so_eletros => {
                let acao = if verbo == NomeDoComando::Mover {
                    "Mover"
                } else {
                    "Esticar"
                };
                let nome = nome_das_decoracoes(mundo.projeto, &itens);
                Some(format!("{acao} {nome} não se faz pela planta: {pelo_3d}"))
            }
            _ => None,
        }
    }

    /// Os eletrodutos da seleção que a planta está mostrando agora (E6a). Apagar um marca `Recusado`.
    pub(super) fn eletrodutos_visiveis(&mut self, mundo: &Mundo<'_>) -> Vec<Item> {
        let itens: Vec<Item> = mundo
            .selecao_do_modelo
            .as_deref()
            .map(|s| {
                s.itens()
                    .filter(|i| matches!(i, Item::Eletroduto(_)))
                    .collect()
            })
            .unwrap_or_default();
        if itens.is_empty() || !self.e_planta_gerada() {
            return Vec::new();
        }
        self.garantir_caches(mundo);
        let Some((_, v)) = self.cache_gerada.as_ref() else {
            return Vec::new();
        };
        itens
            .into_iter()
            .filter(|i| {
                i.uuid_do_modelo()
                    .is_some_and(|u| v.objetos.entidades.contains_key(&u))
            })
            .collect()
    }

    /// Apaga os objetos do modelo selecionados, num passo só de desfazer. Devolve `false` se não
    /// havia nenhum (aí quem chama segue com o desenho livre).
    pub(super) fn apagar_objetos_do_modelo(&mut self, mundo: &mut Mundo<'_>) -> bool {
        let visiveis = self.itens_apagaveis_visiveis(mundo);
        let eletros = self.eletrodutos_visiveis(mundo);
        // O eletroduto que sai na cascata do ponto (ou da parede dele) não é marcado antes (E6a).
        let fora_da_cascata: Vec<Item> = eletros
            .into_iter()
            .filter(|i| match i {
                Item::Eletroduto(e) => !eletroduto_sai_na_cascata(mundo.projeto, *e, &visiveis),
                _ => true,
            })
            .collect();
        let mut itens = sem_os_que_a_parede_leva(mundo.projeto, visiveis.clone());
        itens.extend(fora_da_cascata);
        if itens.is_empty() {
            return false;
        }
        let nome = match itens.as_slice() {
            [unico] => format!("Apagar {}", nome_do_item(mundo.projeto, *unico)),
            muitos => format!("Apagar {} objetos", muitos.len()),
        };
        let quantos = itens.len();
        match mundo.transacao(&nome, |tx| {
            for item in &itens {
                apagar_no_tx(tx, *item)?;
            }
            Ok(())
        }) {
            Ok(()) => {
                self.mudancas += 1;
                if let Some(s) = mundo.selecao_do_modelo.as_deref_mut() {
                    s.manter_so(|i| !itens.contains(&i));
                }
                self.linha.info(format!("{quantos} objeto(s) apagado(s)."));
            }
            Err(e) => self.linha.erro(e),
        }
        true
    }
}

impl Planta {
    /// Os itens do modelo que as entidades geradas (`ids`, da vista gerada da planta) são. `None`
    /// se alguma não é de um objeto do modelo (aí o comando é do desenho livre).
    fn itens_das_entidades(
        &mut self,
        mundo: &Mundo<'_>,
        ids: &[Id<Entidade2D>],
    ) -> Option<Vec<Item>> {
        self.garantir_caches(mundo);
        let (_, v) = self
            .cache_gerada
            .as_ref()
            .filter(|_| self.e_planta_gerada())?;
        let mut itens: Vec<Item> = Vec::new();
        for id in ids {
            let uuid = v.objetos.por_entidade.get(id)?;
            let item = item_do_modelo(mundo.projeto, *uuid)?;
            if !itens.contains(&item) {
                itens.push(item);
            }
        }
        (!itens.is_empty()).then_some(itens)
    }

    /// As entidades geradas (da vista da planta) dos objetos do modelo selecionados na sessão: é o
    /// que um comando (`M`, `S`) recebe como seleção quando não há desenho livre selecionado.
    pub(super) fn entidades_do_modelo_selecionado(
        &mut self,
        mundo: &Mundo<'_>,
    ) -> Vec<Id<Entidade2D>> {
        let Some(selecao) = mundo.selecao_do_modelo.as_deref() else {
            return Vec::new();
        };
        let uuids: Vec<modelo::Uuid> = selecao
            .itens()
            .filter(|i| e_objeto_da_planta(mundo.projeto, i))
            .filter_map(|i| i.uuid_do_modelo())
            .collect();
        if uuids.is_empty() {
            return Vec::new();
        }
        self.garantir_caches(mundo);
        let Some((_, v)) = self
            .cache_gerada
            .as_ref()
            .filter(|_| self.e_planta_gerada())
        else {
            return Vec::new();
        };
        uuids
            .iter()
            .filter_map(|u| v.objetos.entidades.get(u))
            .flat_map(|es| es.iter().copied())
            .collect()
    }

    /// Enquadra na planta os objetos do modelo selecionados que a vista gerada mostra (o painel
    /// A DEFINIR, PR 9b item 6). `false` se nenhum deles aparece na vista atual (outro nível ou
    /// outro seletor da planta), e nada muda.
    pub fn enquadrar_objetos_do_modelo(&mut self, mundo: &Mundo<'_>) -> bool {
        let ids = self.entidades_do_modelo_selecionado(mundo);
        if ids.is_empty() {
            return false;
        }
        let Some(caixa) = self.janela_do_modelo(mundo, &ids) else {
            return false;
        };
        self.visao_mut().enquadrar(caixa);
        true
    }

    /// Enquadra `contorno` (dois cantos, em mm) se a tela mostra a planta do `nivel` (a planta, a de forro ou a
    /// paginação de piso). `false` com outra vista ou outro nível, e nada muda. É para o que a planta não
    /// seleciona: o cômodo, o piso e o forro.
    pub fn enquadrar_no_nivel(
        &mut self,
        mundo: &Mundo<'_>,
        nivel: Id<Nivel>,
        contorno: [PontoPlanta; 2],
    ) -> bool {
        let escopo = match self.que_mostrar() {
            QueMostrar::Planta(escopo)
            | QueMostrar::PlantaDeForro(escopo)
            | QueMostrar::PaginacaoDePiso { escopo, .. } => escopo,
            _ => return false,
        };
        let vista = mundo.projeto.vista();
        let da_tela = match escopo {
            Escopo::Nivel(n) => n,
            Escopo::Ambiente(a) => mundo.projeto.ambientes().obter(a).and_then(|a| a.nivel),
            Escopo::Predio => return false,
        };
        if da_tela.or_else(|| vista.nivel_mais_baixo()) != Some(nivel) {
            return false;
        }
        let [a, b] = contorno.map(|p| Ponto2D::novo(p.x, p.y));
        self.visao_mut().enquadrar((a, b));
        true
    }

    /// A janela (em mm) que envolve as entidades geradas `ids`, em forma de cruzamento (de cima à
    /// direita para baixo à esquerda). O `S` pede uma janela; com um objeto do modelo, ela é a do
    /// objeto.
    pub(super) fn janela_do_modelo(
        &mut self,
        mundo: &Mundo<'_>,
        ids: &[Id<Entidade2D>],
    ) -> Option<(Ponto2D, Ponto2D)> {
        self.garantir_caches(mundo);
        let (_, v) = self
            .cache_gerada
            .as_ref()
            .filter(|_| self.e_planta_gerada())?;
        let mut caixa: Option<(Ponto2D, Ponto2D)> = None;
        for p in &v.exibicao.primitivas {
            if !p.origem.is_some_and(|o| ids.contains(&o)) {
                continue;
            }
            let Some((a, b)) = cad2d::selecao::caixa_da_primitiva(p) else {
                continue;
            };
            caixa = Some(match caixa {
                None => (a, b),
                Some((c, d)) => (
                    Ponto2D::novo(c.x.min(a.x).min(b.x), c.y.min(a.y).min(b.y)),
                    Ponto2D::novo(d.x.max(a.x).max(b.x), d.y.max(a.y).max(b.y)),
                ),
            });
        }
        caixa.map(|(c, d)| (d, c))
    }

    /// Um comando de edição (`M`, `S`) cuja seleção são objetos do modelo: aplica-o ao modelo, num
    /// passo só de desfazer, e não ao desenho livre. `false` se o comando não é desse caso.
    pub(super) fn executar_no_modelo(
        &mut self,
        mundo: &mut Mundo<'_>,
        comandos: &[Comando],
    ) -> bool {
        let [comando] = comandos else {
            return false;
        };
        let (ids, nome) = match comando {
            Comando::Mover { ids, .. } => (ids, "Mover"),
            Comando::Esticar { ids, .. } => (ids, "Esticar"),
            _ => return false,
        };
        let Some(todos) = self.itens_das_entidades(mundo, ids) else {
            return false;
        };
        // O eletroduto não entra no M/S (regra 4): se a seleção era só dele, a frase diz por que.
        let havia_eletroduto = todos.iter().any(|i| matches!(i, Item::Eletroduto(_)));
        let itens: Vec<Item> = todos
            .into_iter()
            .filter(|i| !matches!(i, Item::Eletroduto(_)))
            .collect();
        if itens.is_empty() && havia_eletroduto {
            self.linha.erro(MSG_ACOMPANHA_ELETRODUTO.to_owned());
            return true;
        }
        let so_movel = itens.iter().all(|i| matches!(i, Item::Movel(_)));
        let resultado = match comando {
            Comando::Mover { de, para, .. } => {
                let d = (para.x - de.x, para.y - de.y);
                let como = if self.ponto_digitado {
                    ComoVeioOPonto::Digitado
                } else {
                    ComoVeioOPonto::Mouse
                };
                planejar_mover(mundo.projeto, &itens, d, como).and_then(|plano| {
                    let n = aplicar_plano(mundo, &plano, &format!("{nome} objeto do modelo"))?;
                    // Só móvel, do mouse, nada gravado e o pedido andava: ele colou de volta na mesma parede.
                    let colou_de_volta =
                        n == 0 && so_movel && como == ComoVeioOPonto::Mouse && d != (0.0, 0.0);
                    Ok((n, plano.avisos, colou_de_volta))
                })
            }
            Comando::Esticar { base, destino, .. } => {
                planejar_esticar(mundo.projeto, &itens, *base, *destino).and_then(|plano| {
                    let n = aplicar_plano(mundo, &plano, &format!("{nome} parede"))?;
                    Ok((n, plano.avisos, false))
                })
            }
            _ => return false,
        };
        match resultado {
            Ok((n, avisos, colou_de_volta)) => {
                self.mudancas += 1;
                if colou_de_volta {
                    self.linha.info(
                        "O móvel já está encostado; para afastar menos de 20 mm, digite a distância."
                            .to_owned(),
                    );
                } else {
                    self.linha
                        .info(format!("{n} objeto(s) do modelo alterado(s)."));
                }
                for a in avisos {
                    self.linha.aviso(a);
                }
            }
            Err(e) => self.linha.erro(e),
        }
        true
    }
}
