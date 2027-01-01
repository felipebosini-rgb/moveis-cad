//! O vão no conjunto: a folga na largura (X) do item entre dois móveis.
//!
//! Corta a altura nas faces de cima e de baixo de todos os móveis e blocos do item. Uma fatia
//! conta se tem mais de `max(0,1 mm, tolerância)` de altura. Nela, junta os intervalos em X dos
//! móveis que se tocam; cada buraco entre dois grupos é candidato. Tira do buraco os trechos em que
//! os blocos também têm buraco entre eles (buraco de até 0,1 mm não conta). O maior trecho contínuo
//! que sobra, se passa da tolerância, é vão. Pontas não são vão. Vãos de fatias seguidas, com o
//! mesmo par de móveis e larguras que diferem até `RUIDO_UM`, viram um vão só (fica a maior): a
//! fatia que não conta não corta.
//!
//! Tudo em milímetros `f64`; a largura é arredondada ao micrômetro.

use modelo::{Id, Movel};

use crate::eixos::{Extensao, um};

/// Ruído de arquivo (0,1 mm, de f32): buraco entre blocos e fatia mais finos que isso não contam.
pub(crate) const RUIDO_UM: i64 = 100;

/// Um vão no conjunto.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Vao {
    /// Início do trecho livre em X (o da esquerda), em mm.
    pub(crate) inicio_x: f64,
    /// Altura de baixo do vão (Z), em mm.
    pub(crate) inicio_z: f64,
    /// Altura de cima do vão (Z), em mm.
    pub(crate) fim_z: f64,
    /// Largura do maior trecho contínuo, em micrômetros.
    pub(crate) largura_um: i64,
    /// Móvel à esquerda do buraco.
    pub(crate) esquerdo: Id<Movel>,
    /// Móvel à direita do buraco.
    pub(crate) direito: Id<Movel>,
}

/// Um grupo de intervalos de móveis que se tocam numa fatia.
struct Grupo {
    inicio: f64,
    fim: f64,
    /// Móvel que começa o grupo (o primeiro na ordem de início).
    id_inicio: Id<Movel>,
    /// Móvel que termina o grupo (maior fim; no empate, o primeiro na ordem).
    id_fim: Id<Movel>,
}

/// Junta os intervalos (ordenados por início) em grupos. Intervalos que se tocam (o início não
/// passa do fim, em micrômetros) viram um grupo.
fn agrupar(intervalos: &[(f64, f64, Id<Movel>)]) -> Vec<Grupo> {
    let mut grupos: Vec<Grupo> = Vec::new();
    for &(x0, x1, id) in intervalos {
        match grupos.last_mut() {
            Some(g) if um(x0 - g.fim) <= 0 => {
                if um(x1 - g.fim) > 0 {
                    g.fim = x1;
                    g.id_fim = id;
                }
            }
            _ => grupos.push(Grupo {
                inicio: x0,
                fim: x1,
                id_inicio: id,
                id_fim: id,
            }),
        }
    }
    grupos
}

/// Os buracos entre grupos de blocos. Buraco de até `RUIDO_UM` não conta: os blocos se dão por
/// contínuos ali. Fora da faixa dos blocos não há buraco: conta como ocupado.
fn lacunas_dos_blocos(mut intervalos: Vec<(f64, f64)>) -> Vec<(f64, f64)> {
    intervalos.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let mut saida = Vec::new();
    let mut fim: Option<f64> = None;
    for (x0, x1) in intervalos {
        match fim {
            Some(f) if um(x0 - f) > 0 => {
                if um(x0 - f) > RUIDO_UM {
                    saida.push((f, x0));
                }
                fim = Some(x1);
            }
            Some(f) => fim = Some(f.max(x1)),
            None => fim = Some(x1),
        }
    }
    saida
}

/// O maior trecho contínuo de `[a, b)` que não cai em buraco de bloco: (início, largura), em mm.
/// Largura zero se não sobra nada.
fn maior_trecho(a: f64, b: f64, lacunas: &[(f64, f64)]) -> (f64, f64) {
    let mut melhor = (a, 0.0);
    let mut inicio = a;
    for &(ga, gb) in lacunas {
        if gb <= a || ga >= b {
            continue;
        }
        let fim_do_trecho = ga.min(b);
        if fim_do_trecho > inicio {
            let largura = fim_do_trecho - inicio;
            if largura > melhor.1 {
                melhor = (inicio, largura);
            }
        }
        inicio = inicio.max(gb.min(b));
    }
    if b > inicio && b - inicio > melhor.1 {
        melhor = (inicio, b - inicio);
    }
    melhor
}

/// Os vãos do item: `moveis` são as extensões dos móveis (com o id), `blocos` as dos blocos.
/// Devolve os vãos com largura acima de `tolerancia_um`, da esquerda para a direita e de baixo
/// para cima.
pub(crate) fn vaos(
    moveis: &[(Id<Movel>, Extensao)],
    blocos: &[Extensao],
    tolerancia_um: i64,
) -> Vec<Vao> {
    let mut cortes: Vec<f64> = moveis
        .iter()
        .map(|(_, e)| e)
        .chain(blocos.iter())
        .flat_map(|e| [e[2].0, e[2].1])
        .collect();
    cortes.sort_by(f64::total_cmp);
    cortes.dedup();
    let minimo_da_fatia = RUIDO_UM.max(tolerancia_um);

    let mut vaos: Vec<Vao> = Vec::new();
    // Os vãos da última fatia que contou: só com eles uma fatia nova pode se juntar.
    let mut ultima_fatia: Vec<usize> = Vec::new();
    for par in cortes.windows(2) {
        let (z0, z1) = (par[0], par[1]);
        if um(z1 - z0) <= minimo_da_fatia {
            continue;
        }
        let mut desta_fatia: Vec<usize> = Vec::new();
        let mut ocupam: Vec<(f64, f64, Id<Movel>)> = moveis
            .iter()
            .filter(|(_, e)| e[2].0 <= z0 && e[2].1 >= z1)
            .map(|(id, e)| (e[0].0, e[0].1, *id))
            .collect();
        if ocupam.len() >= 2 {
            ocupam.sort_by_key(|(x0, x1, id)| (um(*x0), um(*x1), *id));
            let intervalos: Vec<(f64, f64)> = blocos
                .iter()
                .filter(|e| e[2].0 <= z0 && e[2].1 >= z1)
                .map(|e| (e[0].0, e[0].1))
                .collect();
            let lacunas = lacunas_dos_blocos(intervalos);
            for w in agrupar(&ocupam).windows(2) {
                let (inicio, largura) = maior_trecho(w[0].fim, w[1].inicio, &lacunas);
                let largura_um = um(largura);
                if largura_um <= tolerancia_um {
                    continue;
                }
                let novo = Vao {
                    inicio_x: inicio,
                    inicio_z: z0,
                    fim_z: z1,
                    largura_um,
                    esquerdo: w[0].id_fim,
                    direito: w[1].id_inicio,
                };
                match ultima_fatia
                    .iter()
                    .copied()
                    .find(|&i| mesmo_par(&vaos[i], &novo))
                {
                    Some(i) => {
                        vaos[i].fim_z = z1;
                        vaos[i].largura_um = vaos[i].largura_um.max(novo.largura_um);
                        desta_fatia.push(i);
                    }
                    None => {
                        vaos.push(novo);
                        desta_fatia.push(vaos.len() - 1);
                    }
                }
            }
        }
        ultima_fatia = desta_fatia;
    }
    vaos.sort_by_key(|v| (um(v.inicio_x), um(v.inicio_z)));
    vaos
}

/// Se dois vãos são o mesmo par de móveis, com larguras que diferem até `RUIDO_UM`.
fn mesmo_par(a: &Vao, b: &Vao) -> bool {
    a.esquerdo == b.esquerdo
        && a.direito == b.direito
        && (a.largura_um - b.largura_um).abs() <= RUIDO_UM
}
