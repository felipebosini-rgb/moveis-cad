//! A geometria das paredes na planta do `cad2d`: os níveis, os limites da vista, os avisos e os
//! vãos (aberturas) com a divisão da parede em peças. A junção (faces, esquadria, encosto e nó)
//! está em `modelo::juncao`, que o 3D também usa; aqui ela é chamada e os avisos vão para a vista.

use std::collections::HashMap;

use modelo::{Abertura, Ambiente, Id, IdQualquer, Nivel, Parede, Projeto};

use super::geo::TOL;
use super::planta::nivel_de_planta_da_parede;
use super::{AvisoDaVista, CodigoDeAviso, LimitesDaVista};

pub use modelo::juncao::TOLERANCIA_DE_JUNCAO;
pub(crate) use modelo::juncao::{DefeitoDaParede, ParedeGeo, defeito_da_parede, pecas_da_parede};

/// A parede de comprimento zero (as pontas no mesmo ponto, com medidas finitas): sem corpo, mas a planta
/// marca a ponta dela para ela ser selecionada e apagada (S8 do PR 139).
pub(crate) fn e_de_comprimento_zero(p: &Parede) -> bool {
    defeito_da_parede(p) == Some(DefeitoDaParede::ComprimentoZero)
}

/// O nível de uma parede: o do ambiente dela (`None` = o nível implícito).
fn nivel_da_parede(projeto: &Projeto, p: &Parede) -> Option<Option<Id<Nivel>>> {
    if p.nivel.is_some() {
        Some(p.nivel)
    } else {
        projeto.obter(p.ambiente).map(|a| a.nivel)
    }
}

/// A parede entra na planta ou no corte do nível pedido (S3). Com nível, vale o nível de planta
/// (sem nível próprio nem de ambiente, o nível mais baixo). Sem nível pedido, só as paredes sem nível.
pub(crate) fn parede_do_nivel(projeto: &Projeto, p: &Parede, nivel: Option<Id<Nivel>>) -> bool {
    match nivel {
        Some(_) => nivel_de_planta_da_parede(projeto, p) == nivel,
        None => nivel_da_parede(projeto, p) == Some(None),
    }
}

/// As paredes de todos os níveis, para o corte do prédio (formato 22). Cada nível sai pelo seu
/// escopo de planta (uma parede de ambiente sem nível conta como do nível mais baixo, S3), e cada
/// parede leva a cota do piso do nível dela em `cota_base`. Sem níveis, as do nível implícito.
pub(crate) fn paredes_do_predio(
    projeto: &Projeto,
    limites: &LimitesDaVista,
    avisos: &mut Vec<AvisoDaVista>,
) -> Vec<ParedeGeo> {
    let niveis: Vec<Option<Id<Nivel>>> = if projeto.niveis().is_empty() {
        vec![None]
    } else {
        projeto.niveis().iter().map(|(id, _)| Some(id)).collect()
    };
    let mut v = Vec::new();
    for nivel in niveis {
        let cota = nivel
            .and_then(|id| projeto.obter(id))
            .map_or(0.0, |n| n.elevacao);
        for mut g in paredes_do_nivel(projeto, nivel, None, limites, avisos) {
            g.cota_base = cota;
            v.push(g);
        }
    }
    v
}

/// As paredes do nível com corpo, em ordem de `Id`, já com as junções. `desenhadas` diz de que
/// ambientes se desenha (as outras só entram para a junção); `None` = todas as do nível.
///
/// Parede sem corpo ou com número ruim sai com aviso (só se for desenhada). O teto de paredes
/// vale para o nível: passando dele, ficam as primeiras (em ordem de `Id`) e o aviso diz.
pub(crate) fn paredes_do_nivel(
    projeto: &Projeto,
    nivel: Option<Id<Nivel>>,
    desenhadas: Option<&[Id<Ambiente>]>,
    limites: &LimitesDaVista,
    avisos: &mut Vec<AvisoDaVista>,
) -> Vec<ParedeGeo> {
    let mut v = paredes_sem_juncao(projeto, nivel, desenhadas, limites, avisos);
    juntar(&mut v, avisos);
    v
}

/// As paredes do nível com o corpo inteiro, antes da junção (`paredes_do_nivel` a aplica).
pub(super) fn paredes_sem_juncao(
    projeto: &Projeto,
    nivel: Option<Id<Nivel>>,
    desenhadas: Option<&[Id<Ambiente>]>,
    limites: &LimitesDaVista,
    avisos: &mut Vec<AvisoDaVista>,
) -> Vec<ParedeGeo> {
    let mut v: Vec<ParedeGeo> = Vec::new();
    let mut cortadas = 0usize;
    for (id, p) in projeto.paredes().iter() {
        if !parede_do_nivel(projeto, p, nivel) {
            continue;
        }
        let desenhada = desenhadas.is_none_or(|d| d.contains(&p.ambiente));
        let g = match ParedeGeo::nova(id, p) {
            Ok(g) => g,
            Err(motivo) => {
                if desenhada {
                    avisos.push(AvisoDaVista {
                        codigo: match motivo {
                            DefeitoDaParede::NumeroNaoFinito | DefeitoDaParede::MedidaGrande => {
                                CodigoDeAviso::NumeroNaoFinito
                            }
                            DefeitoDaParede::ComprimentoZero | DefeitoDaParede::EspessuraZero => {
                                CodigoDeAviso::ParedeSemCorpo
                            }
                        },
                        objeto: Some(IdQualquer::de(id)),
                        mensagem: format!("Parede {}; ficou de fora da vista.", motivo.motivo()),
                    });
                }
                continue;
            }
        };
        if v.len() >= limites.max_paredes {
            cortadas += 1;
            continue;
        }
        v.push(g);
    }
    if cortadas > 0 {
        avisos.push(AvisoDaVista {
            codigo: CodigoDeAviso::LimiteDeObjetos,
            objeto: None,
            mensagem: format!(
                "O nível tem mais de {} paredes; {cortadas} ficaram de fora da vista.",
                limites.max_paredes
            ),
        });
    }
    v
}

/// Aplica a junção do `modelo` e leva os avisos dela à vista.
fn juntar(v: &mut [ParedeGeo], avisos: &mut Vec<AvisoDaVista>) {
    juntar_com(v, avisos, true);
}

/// A junção com ou sem a conta de nó (`usar_nos = false` é o código de antes, para os testes
/// compararem). Os avisos do `modelo` chegam à vista na mesma ordem e com o mesmo texto.
pub(crate) fn juntar_com(v: &mut [ParedeGeo], avisos: &mut Vec<AvisoDaVista>, usar_nos: bool) {
    let mut da_juncao = Vec::new();
    modelo::juncao::juntar_com(v, &mut da_juncao, usar_nos);
    avisos.extend(da_juncao.into_iter().map(|a| AvisoDaVista {
        codigo: CodigoDeAviso::JuncaoAguda,
        objeto: Some(IdQualquer::de(a.parede)),
        mensagem: a.mensagem,
    }));
}

/// Uma abertura com o trecho que ocupa no eixo da parede.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Vao<'a> {
    pub id: Id<Abertura>,
    pub abertura: &'a Abertura,
    /// `[s0, s1]` ao longo do eixo, já recortado ao comprimento da parede.
    pub s0: f64,
    pub s1: f64,
    /// Topo do vão (peitoril + altura, recortado à altura da parede) e a base.
    pub base: f64,
    pub topo: f64,
}

/// As aberturas de cada parede, em ordem de posição (e de `Id` no empate). Abertura com número
/// ruim ou sem trecho dentro da parede sai com aviso.
pub(crate) fn vaos_por_parede<'a>(
    projeto: &'a Projeto,
    paredes: &[&ParedeGeo],
    avisos: &mut Vec<AvisoDaVista>,
) -> HashMap<Id<Parede>, Vec<Vao<'a>>> {
    let indice: HashMap<Id<Parede>, usize> =
        paredes.iter().enumerate().map(|(i, g)| (g.id, i)).collect();
    let mut mapa: HashMap<Id<Parede>, Vec<Vao<'a>>> = HashMap::new();
    for (id, ab) in projeto.aberturas().iter() {
        let Some(&i) = indice.get(&ab.parede) else {
            continue; // parede fora da vista (outro nível ou sem corpo)
        };
        let g = &paredes[i];
        let numeros = [ab.posicao, ab.largura, ab.altura, ab.peitoril];
        if !numeros.iter().all(|v| v.is_finite()) {
            avisos.push(AvisoDaVista {
                codigo: CodigoDeAviso::NumeroNaoFinito,
                objeto: Some(IdQualquer::de(id)),
                mensagem: "Abertura com número que não é finito; ficou de fora da vista."
                    .to_owned(),
            });
            continue;
        }
        let s0 = ab.posicao.max(0.0);
        let s1 = (ab.posicao + ab.largura).min(g.comprimento);
        if s1 - s0 <= TOL {
            avisos.push(AvisoDaVista {
                codigo: CodigoDeAviso::AberturaSemTrecho,
                objeto: Some(IdQualquer::de(id)),
                mensagem: "Abertura sem trecho dentro da parede; ficou de fora da vista."
                    .to_owned(),
            });
            continue;
        }
        let base = ab.peitoril.max(0.0);
        let topo = (ab.peitoril + ab.altura).min(g.altura);
        mapa.entry(ab.parede).or_default().push(Vao {
            id,
            abertura: ab,
            s0,
            s1,
            base,
            topo,
        });
    }
    for lista in mapa.values_mut() {
        lista.sort_by(|a, b| a.s0.total_cmp(&b.s0).then(a.id.cmp(&b.id)));
    }
    mapa
}

/// Os intervalos do eixo ocupados por aberturas que furam a parede inteira (a vista em planta
/// corta a parede em qualquer altura): uniões de `[s0, s1]` ordenadas.
pub(crate) fn intervalos_dos_vaos(vaos: &[Vao<'_>]) -> Vec<(f64, f64)> {
    let mut v: Vec<(f64, f64)> = Vec::new();
    for vao in vaos {
        match v.last_mut() {
            Some(u) if vao.s0 <= u.1 + TOL => u.1 = u.1.max(vao.s1),
            _ => v.push((vao.s0, vao.s1)),
        }
    }
    v
}
