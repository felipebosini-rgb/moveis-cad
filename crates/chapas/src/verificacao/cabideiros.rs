//! Avisos do cabideiro no vão: vão largo demais para o tubo sem apoio (CH028), vão raso ou baixo
//! demais para o cabideiro (CH029) e cabideiro sem suporte (CH030).
//!
//! As medidas do vão são as do motor (a mesma geometria da elevação, ver
//! [`geometria_dos_vaos`](crate::motor::geometria_dos_vaos)): a largura é a do vão livre, entre
//! as peças de cada lado; a profundidade e a altura são as do vão, sem descontar o tubo. Os
//! limites são os da regra do tubo (proposta, a conferir com a ficha técnica do fabricante).

use modelo::{Conteudo, Id, Item, ItemFerragem, RegraFuracao, RegraTuboCabideiro, Vao};

use super::achado::Codigo;
use super::saida::{Ocorrencias, Saida};
use super::texto::mm;
use super::vista::{Conferencia, Vista};

/// Um cabideiro do móvel: o nó do vão e o que o item cita.
struct Cabideiro {
    no: u32,
    tubo: Id<ItemFerragem>,
    suporte: Option<Id<ItemFerragem>>,
}

pub(super) fn conferir(conf: &Conferencia<'_>, vista: &Vista<'_>, saida: &mut Saida<'_>) {
    let Some(receita) = vista.receita else {
        return;
    };
    let mut cabideiros = Vec::new();
    for trecho in &receita.trechos {
        recolher(&trecho.interior, &mut cabideiros);
    }
    if cabideiros.is_empty() {
        return;
    }
    // Sem geometria (receita que o motor não gera), o motor já relata; aqui não há o que medir.
    let Ok(vaos) = crate::motor::geometria_dos_vaos(receita, conf.projeto) else {
        return;
    };
    let mut sem_apoio = Ocorrencias::default();
    let mut sem_espaco = Ocorrencias::default();
    let mut sem_suporte = Ocorrencias::default();
    for c in cabideiros {
        let Some(regra) = regra_do_tubo(conf, c.tubo) else {
            // Tubo que não é de cabideiro: a verificação de ferragem acusa.
            continue;
        };
        if let Some(g) = vaos.iter().find(|g| g.no == c.no) {
            let largura = g.x.1 - g.x.0;
            if largura > regra.largura_maxima_sem_apoio {
                sem_apoio.adicionar(
                    Vec::new(),
                    format!(
                        "o tubo do cabideiro do vão {} tem {} de vão livre: pode flechar \
                         (o limite sem apoio é {})",
                        c.no,
                        mm(largura),
                        mm(regra.largura_maxima_sem_apoio)
                    ),
                );
            }
            let profundidade = g.y.1 - g.y.0;
            let altura = g.z.1 - g.z.0;
            if profundidade < regra.profundidade_minima {
                sem_espaco.adicionar(
                    Vec::new(),
                    format!(
                        "o cabideiro do vão {} tem {} de profundidade livre (o mínimo é {})",
                        c.no,
                        mm(profundidade),
                        mm(regra.profundidade_minima)
                    ),
                );
            }
            if altura < regra.altura_minima_livre {
                sem_espaco.adicionar(
                    Vec::new(),
                    format!(
                        "o cabideiro do vão {} tem {} de altura livre (a mínima é {})",
                        c.no,
                        mm(altura),
                        mm(regra.altura_minima_livre)
                    ),
                );
            }
        }
        if c.suporte.is_none() {
            sem_suporte.adicionar(
                Vec::new(),
                format!(
                    "o cabideiro do vão {} não tem suporte: o tubo não fica preso nas laterais",
                    c.no
                ),
            );
        }
    }
    sem_apoio.emitir(
        saida,
        Codigo::CabideiroSemApoio,
        vista.id,
        "Tire o cabideiro, divida o vão e ponha um em cada parte; ou aceite o aviso.",
    );
    sem_espaco.emitir(
        saida,
        Codigo::CabideiroSemEspaco,
        vista.id,
        "Aumente o vão ou tire o cabideiro; ou aceite o aviso.",
    );
    sem_suporte.emitir(
        saida,
        Codigo::CabideiroSemSuporte,
        vista.id,
        "Escolha o suporte do cabideiro no painel do vão.",
    );
}

/// A regra do tubo, se o item existe e é de tubo de cabideiro.
fn regra_do_tubo(conf: &Conferencia<'_>, tubo: Id<ItemFerragem>) -> Option<RegraTuboCabideiro> {
    match &conf.projeto.obter(tubo)?.regra {
        RegraFuracao::TuboCabideiro(r) => Some(*r),
        _ => None,
    }
}

/// Os cabideiros dos vãos livres da árvore (os itens do vão, na ordem da árvore).
fn recolher(v: &Vao, saida: &mut Vec<Cabideiro>) {
    match &v.conteudo {
        Conteudo::Livre(itens) => {
            for item in itens {
                if let Item::Cabideiro { tubo, suporte, .. } = item {
                    saida.push(Cabideiro {
                        no: v.no,
                        tubo: *tubo,
                        suporte: *suporte,
                    });
                }
            }
        }
        Conteudo::Dividido { partes, .. } => {
            for p in partes {
                recolher(&p.vao, saida);
            }
        }
    }
}
