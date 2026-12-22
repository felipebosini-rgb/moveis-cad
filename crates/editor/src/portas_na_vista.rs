//! As **portas de correr na vista 3D** (parte 2 do PR E): abrir e fechar, e ocultar.
//!
//! É só um jeito de ver. Nada disto muda o projeto: não entra no desfazer, não vai para o
//! arquivo e não muda a fabricação, a lista de corte nem o orçamento. A cena da vista
//! ([`Sessao::cena`](crate::Sessao::cena)) é que sai diferente: as folhas somem (ocultar) ou
//! correm pelo vão (abrir).
//!
//! # Abrir
//!
//! As folhas de cada frente de correr do móvel (uma por nó e trecho) vão para o **lado direito**
//! do vão e empilham-se a partir dele: por plano, uma ao lado da outra; de planos diferentes, uma
//! sobre a outra (como na caixa). O lado esquerdo do vão fica livre para ver o interior.
//!
//! A posição aberta não confere o trilho: se o trilho não alcançar o lado (folhas demais para o
//! espaço), a vista mostra mesmo assim. É só para ver.
//!
//! # Ocultar
//!
//! As folhas de correr somem da cena da vista (o interior fica à mostra). Só a vista; a elevação
//! e a seleção do projeto seguem como estavam.

use std::collections::BTreeMap;

use modelo::{Id, Movel, Papel, Projeto};
use vista3d::{CenaVista, ObjetoVista, ReferenciaObjeto};

/// Uma folha de correr da cena da vista, lida no sistema do móvel (mm).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FolhaNaVista {
    /// O id da folha na cena (o que [`CenaVista::deslocar_objetos`] pede).
    pub id: u32,
    /// A frente a que ela pertence: o nó e o trecho.
    pub grupo: (u32, u8),
    /// Os extremos em X.
    pub min_x: f64,
    pub max_x: f64,
    /// O plano em que ela corre: o Y mínimo arredondado para o mm (folhas do mesmo plano têm a
    /// mesma chave).
    pub plano: i64,
}

/// O quanto cada folha anda em X (mm, no sistema do móvel) para a posição **aberta** (empilhada
/// à direita do vão): a lista de `(id, deslocamento)`. Folhas de frentes diferentes não se mexem
/// umas com as outras. Uma folha só não anda (já cobre o vão inteiro).
pub fn posicoes_abertas(folhas: &[FolhaNaVista]) -> Vec<(u32, f64)> {
    let mut frentes: BTreeMap<(u32, u8), Vec<FolhaNaVista>> = BTreeMap::new();
    for f in folhas {
        frentes.entry(f.grupo).or_default().push(*f);
    }
    let mut saida = Vec::with_capacity(folhas.len());
    for mut g in frentes.into_values() {
        // Da mais à direita para a mais à esquerda: cada uma encosta no que já foi empilhado.
        g.sort_by(|a, b| (b.min_x + b.max_x).total_cmp(&(a.min_x + a.max_x)));
        let borda_direita = g.iter().map(|f| f.max_x).fold(f64::NEG_INFINITY, f64::max);
        // Por plano, quanto já ocupou a partir da borda direita do vão.
        let mut ocupado: BTreeMap<i64, f64> = BTreeMap::new();
        for f in &g {
            let ocupa = ocupado.entry(f.plano).or_insert(0.0);
            saida.push((f.id, borda_direita - *ocupa - f.max_x));
            *ocupa += f.max_x - f.min_x;
        }
    }
    saida
}

/// O grupo (nó, trecho) da folha de correr que a referência aponta, se é uma folha deste móvel.
fn grupo_da_folha(
    projeto: &Projeto,
    movel: Id<Movel>,
    referencia: &ReferenciaObjeto,
) -> Option<(u32, u8)> {
    let ReferenciaObjeto::Chapa {
        chapa,
        movel: do_objeto,
    } = referencia
    else {
        return None;
    };
    if *do_objeto != movel {
        return None;
    }
    let chave = projeto.obter(*chapa)?.chave()?;
    (chave.papel == Papel::PortaCorrer).then_some((chave.no, chave.trecho))
}

/// O grupo de folha de um objeto da cena: a chapa de correr, ou o desenho de ferragem presa a uma
/// folha (o puxador da porta de correr, pela `portadora`). Outro objeto não tem grupo.
fn grupo_do_objeto(projeto: &Projeto, movel: Id<Movel>, objeto: &ObjetoVista) -> Option<(u32, u8)> {
    match (objeto.referencia, objeto.portadora) {
        (
            ReferenciaObjeto::FerragemDesenhada {
                movel: do_objeto, ..
            },
            Some(chapa),
        ) => grupo_da_folha(
            projeto,
            movel,
            &ReferenciaObjeto::Chapa {
                chapa,
                movel: do_objeto,
            },
        ),
        (ReferenciaObjeto::FerragemDesenhada { .. }, None) => None,
        _ => grupo_da_folha(projeto, movel, &objeto.referencia),
    }
}

/// Se o móvel tem alguma folha de correr (sem ela, abrir e ocultar não fazem nada).
pub fn tem_portas_de_correr(projeto: &Projeto, movel: Id<Movel>) -> bool {
    projeto
        .chapas_do_movel(movel)
        .any(|(_, c)| c.chave().is_some_and(|k| k.papel == Papel::PortaCorrer))
}

/// A cena da vista com as portas de correr do `movel` abertas e/ou ocultas. Sem nenhuma das duas,
/// devolve a cena como está.
pub fn aplicar(
    cena: CenaVista,
    projeto: &Projeto,
    movel: Id<Movel>,
    abertas: bool,
    ocultas: bool,
) -> CenaVista {
    if !(abertas || ocultas) {
        return cena;
    }
    let cena = if ocultas {
        cena.filtrada(|o| grupo_do_objeto(projeto, movel, o).is_none())
    } else {
        cena
    };
    if !abertas {
        return cena;
    }
    let Some(movel_do_projeto) = projeto.obter(movel) else {
        return cena;
    };
    // As folhas são lidas e andam no sistema do móvel (a frente em −Y, o X da largura). A cena é
    // da obra, então a volta é pela posição do móvel na obra (com a cota do ambiente).
    let posicao = projeto.posicao_do_movel_na_obra(movel_do_projeto);
    let mut no_movel = cena.transformada(&posicao.inversa());
    let folhas: Vec<FolhaNaVista> = no_movel
        .objetos
        .iter()
        .filter_map(|o| {
            let grupo = grupo_da_folha(projeto, movel, &o.referencia)?;
            Some(FolhaNaVista {
                id: o.id,
                grupo,
                min_x: o.caixa.min[0],
                max_x: o.caixa.max[0],
                // Planos distam pelo menos a espessura da folha (mm inteiros bastam).
                plano: o.caixa.min[1].round() as i64,
            })
        })
        .collect();
    // O desenho de uma ferragem presa à folha (o puxador) anda junto com ela; ele não entra na
    // lista de folhas, para não contar a mesma porta duas vezes.
    let mut deslocamentos: Vec<(u32, f64)> = Vec::new();
    for (id, dx) in posicoes_abertas(&folhas) {
        deslocamentos.push((id, dx));
        let chapa = no_movel
            .objetos
            .iter()
            .find(|o| o.id == id)
            .and_then(|o| match o.referencia {
                ReferenciaObjeto::Chapa { chapa, .. } => Some(chapa),
                _ => None,
            });
        if let Some(chapa) = chapa {
            deslocamentos.extend(
                no_movel
                    .objetos
                    .iter()
                    .filter(|o| {
                        matches!(o.referencia, ReferenciaObjeto::FerragemDesenhada { .. })
                            && o.portadora == Some(chapa)
                    })
                    .map(|o| (o.id, dx)),
            );
        }
    }
    for (id, dx) in deslocamentos {
        no_movel.deslocar_objetos(&[id], [dx, 0.0, 0.0]);
    }
    no_movel.transformada(&posicao)
}

#[cfg(test)]
mod testes {
    use super::*;

    fn folha(id: u32, grupo: (u32, u8), x0: f64, x1: f64, plano: i64) -> FolhaNaVista {
        FolhaNaVista {
            id,
            grupo,
            min_x: x0,
            max_x: x1,
            plano,
        }
    }

    fn dx_de(saida: &[(u32, f64)], id: u32) -> f64 {
        saida
            .iter()
            .find(|(i, _)| *i == id)
            .map(|(_, d)| *d)
            .expect("a folha tem deslocamento")
    }

    #[test]
    fn duas_folhas_de_planos_diferentes_empilham_na_direita() {
        // Vão de 0 a 1000; folhas de 600 nos planos 0 (trás) e 1 (frente), fechadas.
        let folhas = [
            folha(1, (2, 0), 0.0, 600.0, 0),
            folha(2, (2, 0), 400.0, 1000.0, 1),
        ];
        let saida = posicoes_abertas(&folhas);
        // As duas acabam encostadas na borda direita (1000): a de trás anda 400.
        assert_eq!(dx_de(&saida, 2), 0.0);
        assert_eq!(dx_de(&saida, 1), 400.0);
    }

    #[test]
    fn folhas_do_mesmo_plano_ficam_uma_ao_lado_da_outra() {
        // Vão de 0 a 1200; folhas de 400 nos planos 0, 0 e 1.
        let folhas = [
            folha(1, (2, 0), 0.0, 400.0, 0),
            folha(2, (2, 0), 400.0, 800.0, 0),
            folha(3, (2, 0), 800.0, 1200.0, 1),
        ];
        let saida = posicoes_abertas(&folhas);
        // 3 (plano 1) já está em 800..1200. 2 (plano 0) encosta em 1200: anda 400 para 800..1200.
        // 1 (plano 0) vem depois de 2: fica em 400..800 (anda 400).
        assert_eq!(dx_de(&saida, 3), 0.0);
        assert_eq!(dx_de(&saida, 2), 400.0);
        assert_eq!(dx_de(&saida, 1), 400.0);
    }

    #[test]
    fn frentes_diferentes_nao_se_mexem_umas_com_as_outras() {
        let folhas = [
            folha(1, (2, 0), 0.0, 600.0, 0),
            folha(2, (2, 0), 400.0, 1000.0, 1),
            folha(3, (5, 0), 2000.0, 2600.0, 0),
        ];
        let saida = posicoes_abertas(&folhas);
        assert_eq!(saida.len(), 3);
        // A frente 5 tem uma folha só: já cobre o vão dela, não anda.
        assert_eq!(dx_de(&saida, 3), 0.0);
    }

    #[test]
    fn sem_folhas_nao_ha_deslocamentos() {
        assert!(posicoes_abertas(&[]).is_empty());
    }
}
