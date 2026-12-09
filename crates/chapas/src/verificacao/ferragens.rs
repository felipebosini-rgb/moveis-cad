//! Ferragem sem as chapas que ela une, ou com regra que não serve à espessura (CH005).
//!
//! # Papéis das chapas
//!
//! Como diz `FerragemAplicada::chapas`, a **primeira** chapa é a que recebe o furo de face
//! (lateral) e a **segunda** a que chega a ela (base, tampo, prateleira, lateral de gaveta).
//! Na dobradiça o motor grava a lateral (calço) primeiro e a porta (caneco) depois, a mesma
//! ordem das regras de furação. Para não depender só da ordem (uma ferragem gravada à mão pode
//! vir ao contrário), a porta da dobradiça é a chapa de papel de frente (`Porta`,
//! `FrenteFixa`, `FrenteGaveta`); se nenhuma ou as duas forem de frente, vale a ordem do motor
//! (ver [`porta_e_lateral`]). Quantidade: puxador e item sem usinagem **1**; ferragem de canto
//! com fixação na lateral **1**; ferragem de canto com fixação na base e no tampo **1 ou 2** (sem
//! tampo inteiro sai só a base); todos os outros modelos **2**, duas chapas diferentes.
//!
//! # O que cada regra confere na espessura
//!
//! "Entra demais" é profundidade maior **ou igual** à espessura (o furo atravessaria a chapa);
//! "sem espaço" é a regra da sobra mínima de cada lado para furo de borda
//! (`limites.sobra_minima_furo_borda` do padrão construtivo).
//!
//! | Regra | Chapa 1 | Chapa 2 |
//! | --- | --- | --- |
//! | Minifix | pino entra demais | tambor sem profundidade para a espessura ou entra demais; haste sem espaço |
//! | Cavilha | furo de face entra demais | furo de borda sem espaço |
//! | Parafuso de montagem | — (passante) | guia de borda sem espaço |
//! | Dobradiça | furo do calço entra demais (na lateral) | caneco entra demais (na porta) |
//! | Corrediça | furo entra demais | furo entra demais |
//! | Suporte de prateleira | furo entra demais | — |
//! | Puxador | — | — |
//! | Trilho | furo ou canal entra demais | — |
//! | Sem usinagem (roldanas) | — | — |

use modelo::{Chapa, FerragemAplicada, Id, Medida, Papel, RefObjeto, RegraFuracao};

use super::achado::Codigo;
use super::saida::{Ocorrencias, Saida};
use super::texto::{mm, rotulo};
use super::vista::{Conferencia, Vista};

pub(super) fn conferir(conf: &Conferencia<'_>, vista: &Vista<'_>, saida: &mut Saida<'_>) {
    let mut ocorrencias = Ocorrencias::default();
    for &(id, ferragem) in &vista.ferragens {
        let Some(item) = conf.item(ferragem) else {
            continue;
        };
        let esperadas = chapas_esperadas(&item.regra);
        let mut objetos = vec![RefObjeto::Ferragem(id)];
        objetos.extend(ferragem.chapas.iter().map(|c| RefObjeto::Chapa(*c)));
        if let Some(texto) = quantidade_errada(&item.nome, esperadas, ferragem) {
            ocorrencias.adicionar(objetos, texto);
            continue;
        }
        let (primeira, segunda) = if matches!(item.regra, RegraFuracao::DobradicaCaneco(_)) {
            // A tabela abaixo lê a dobradiça como (porta, lateral).
            let (porta, lateral) = porta_e_lateral(conf, ferragem);
            (porta.map(|(_, c)| c), lateral.map(|(_, c)| c))
        } else {
            (
                ferragem
                    .chapas
                    .first()
                    .and_then(|c| conf.projeto.chapas().obter(*c)),
                ferragem
                    .chapas
                    .get(1)
                    .and_then(|c| conf.projeto.chapas().obter(*c)),
            )
        };
        for problema in problemas_de_espessura(
            &item.regra,
            primeira,
            segunda,
            vista.padrao.limites.sobra_minima_furo_borda,
        ) {
            ocorrencias.adicionar(objetos.clone(), format!("{}: {problema}", item.nome));
        }
    }
    ocorrencias.emitir(
        saida,
        Codigo::FerragemNaoServe,
        vista.id,
        "Reaplique a ferragem às chapas certas ou troque-a por um item cuja regra sirva à espessura.",
    );
}

/// Uma chapa do projeto com o identificador.
pub(super) type ChapaComId<'a> = (Id<Chapa>, &'a Chapa);

/// A porta e a lateral de uma dobradiça (ver o [módulo](self)).
pub(super) fn porta_e_lateral<'a>(
    conf: &Conferencia<'a>,
    f: &FerragemAplicada,
) -> (Option<ChapaComId<'a>>, Option<ChapaComId<'a>>) {
    let obter = |i: usize| {
        f.chapas
            .get(i)
            .and_then(|c| conf.projeto.chapas().obter(*c).map(|ch| (*c, ch)))
    };
    let (primeira, segunda) = (obter(0), obter(1));
    let e_frente = |c: &Option<ChapaComId<'_>>| {
        c.is_some_and(|(_, ch)| {
            matches!(
                ch.papel,
                Papel::Porta | Papel::FrenteFixa | Papel::FrenteGaveta
            )
        })
    };
    if e_frente(&primeira) && !e_frente(&segunda) {
        (primeira, segunda)
    } else {
        (segunda, primeira)
    }
}

/// Quantas chapas o modelo de regra une, como intervalo (mínimo, máximo).
///
/// A ferragem de canto com fixação na base e no tampo aceita 1 chapa: sem tampo inteiro sai
/// só a base (ver `motor::canto::ferragem_de_canto`).
const fn chapas_esperadas(regra: &RegraFuracao) -> (usize, usize) {
    match regra {
        RegraFuracao::Puxador(_)
        | RegraFuracao::SemUsinagem
        | RegraFuracao::SuporteCabideiro(_) => (1, 1),
        RegraFuracao::FerragemDeCanto(r) => match r.fixacao {
            modelo::FixacaoDeCanto::BaseETampo => (1, 2),
            modelo::FixacaoDeCanto::LateralDaAbertura => (1, 1),
        },
        _ => (2, 2),
    }
}

fn quantidade_errada(
    nome: &str,
    (minimo, maximo): (usize, usize),
    f: &FerragemAplicada,
) -> Option<String> {
    let tem = f.chapas.len();
    let esperadas = if minimo == maximo {
        minimo.to_string()
    } else {
        format!("{minimo} ou {maximo}")
    };
    if tem == 0 {
        return Some(format!(
            "{nome} não está ligada a nenhuma chapa e deveria unir {esperadas}"
        ));
    }
    if tem < minimo || tem > maximo {
        return Some(format!(
            "{nome} está ligada a {tem} chapa{} e deveria unir {esperadas}",
            if tem == 1 { "" } else { "s" }
        ));
    }
    if tem == 2 && f.chapas.first() == f.chapas.get(1) {
        return Some(format!("{nome} une a mesma chapa a ela mesma"));
    }
    None
}

fn profundidade_entra_demais(nome: &str, profundidade: Medida, chapa: &Chapa) -> Option<String> {
    (profundidade >= chapa.espessura).then(|| {
        format!(
            "{nome} de {} de profundidade atravessa «{}», de {} de espessura",
            mm(profundidade),
            rotulo(chapa),
            mm(chapa.espessura)
        )
    })
}

fn borda_sem_espaco(nome: &str, diametro: Medida, chapa: &Chapa, sobra: Medida) -> Option<String> {
    let necessario = i64::from(diametro.um()) + 2 * i64::from(sobra.um());
    (necessario > i64::from(chapa.espessura.um())).then(|| {
        format!(
            "{nome} de Ø{} pela borda não tem espaço em «{}», de {} de espessura (precisa de Ø mais {} de cada lado)",
            mm(diametro),
            rotulo(chapa),
            mm(chapa.espessura),
            mm(sobra)
        )
    })
}

fn problemas_de_espessura(
    regra: &RegraFuracao,
    primeira: Option<&Chapa>,
    segunda: Option<&Chapa>,
    sobra: Medida,
) -> Vec<String> {
    let mut p: Vec<String> = Vec::new();
    match regra {
        RegraFuracao::Minifix(r) => {
            if let Some(b) = segunda {
                match r.profundidade_tambor_para(b.espessura) {
                    None => p.push(format!(
                        "a regra do minifix não tem profundidade de tambor para «{}», de {} de espessura",
                        rotulo(b),
                        mm(b.espessura)
                    )),
                    Some(prof) => p.extend(profundidade_entra_demais("tambor", prof, b)),
                }
                p.extend(borda_sem_espaco("haste", r.diametro_haste, b, sobra));
            }
            if let Some(a) = primeira {
                p.extend(profundidade_entra_demais("pino", r.profundidade_pino, a));
            }
        }
        RegraFuracao::Cavilha(r) => {
            if let Some(a) = primeira {
                p.extend(profundidade_entra_demais(
                    "furo de face da cavilha",
                    r.profundidade_face,
                    a,
                ));
            }
            if let Some(b) = segunda {
                p.extend(borda_sem_espaco("furo da cavilha", r.diametro, b, sobra));
            }
        }
        RegraFuracao::ParafusoMontagem(r) => {
            if let Some(b) = segunda {
                p.extend(borda_sem_espaco(
                    "guia do parafuso",
                    r.diametro_guia,
                    b,
                    sobra,
                ));
            }
        }
        RegraFuracao::DobradicaCaneco(r) => {
            if let Some(porta) = primeira {
                p.extend(profundidade_entra_demais(
                    "caneco",
                    r.profundidade_caneco,
                    porta,
                ));
            }
            if let Some(lateral) = segunda {
                p.extend(profundidade_entra_demais(
                    "furo do calço",
                    r.profundidade_furo_calco,
                    lateral,
                ));
            }
        }
        RegraFuracao::CorredicaTelescopica(r) => {
            for c in [primeira, segunda].into_iter().flatten() {
                p.extend(profundidade_entra_demais(
                    "furo da corrediça",
                    r.profundidade_furo,
                    c,
                ));
            }
        }
        RegraFuracao::SuportePrateleira(r) => {
            if let Some(lateral) = primeira {
                p.extend(profundidade_entra_demais(
                    "furo do suporte",
                    r.profundidade,
                    lateral,
                ));
            }
        }
        RegraFuracao::Pistao(r) => {
            if let Some(lateral) = primeira {
                p.extend(profundidade_entra_demais(
                    "furo do pistão na lateral",
                    r.profundidade_furo_lateral,
                    lateral,
                ));
            }
            if let Some(frente) = segunda {
                p.extend(profundidade_entra_demais(
                    "furo do pistão na frente",
                    r.profundidade_furo_frente,
                    frente,
                ));
            }
        }
        RegraFuracao::Trilho(r) => {
            // O furo (ou o rasgo) é na peça que recebe o trilho, a primeira.
            if let Some(peca) = primeira {
                let (nome, prof) = match r.fixacao {
                    modelo::FixacaoTrilho::Parafusos { profundidade, .. } => {
                        ("furo de parafuso do trilho", profundidade)
                    }
                    modelo::FixacaoTrilho::Canal { profundidade, .. } => {
                        ("canal do trilho", profundidade)
                    }
                };
                p.extend(profundidade_entra_demais(nome, prof, peca));
            }
        }
        RegraFuracao::SuporteCabideiro(r) => {
            // Os furos são na lateral (ou divisória) que recebe o suporte, a primeira peça.
            if let Some(peca) = primeira {
                p.extend(profundidade_entra_demais(
                    "furo do suporte do cabideiro",
                    r.profundidade_furo,
                    peca,
                ));
            }
        }
        RegraFuracao::TuboCabideiro(_) | RegraFuracao::Puxador(_) | RegraFuracao::SemUsinagem => {}
        RegraFuracao::DobradicaDeLigacao(_) | RegraFuracao::FerragemDeCanto(_) => {}
    }
    p
}

#[cfg(test)]
mod testes {
    use super::*;

    /// A ferragem de canto com a fixação dada, com os valores da regra do carrossel.
    fn de_canto(fixacao: modelo::FixacaoDeCanto) -> RegraFuracao {
        RegraFuracao::FerragemDeCanto(modelo::RegraFerragemDeCanto {
            fixacao,
            ..modelo::RegraFerragemDeCanto::default()
        })
    }

    #[test]
    fn ferragem_de_canto_com_base_e_tampo_aceita_uma_ou_duas_chapas() {
        // Achado 1: sem tampo inteiro sai só a base (1 chapa); com tampo, 2. A lateral, 1.
        assert_eq!(
            chapas_esperadas(&de_canto(modelo::FixacaoDeCanto::BaseETampo)),
            (1, 2)
        );
        assert_eq!(
            chapas_esperadas(&de_canto(modelo::FixacaoDeCanto::LateralDaAbertura)),
            (1, 1)
        );
    }

    #[test]
    fn modelos_de_uma_chapa_e_de_duas_nao_mudam() {
        assert_eq!(
            chapas_esperadas(&RegraFuracao::Puxador(Default::default())),
            (1, 1)
        );
        assert_eq!(chapas_esperadas(&RegraFuracao::SemUsinagem), (1, 1));
        assert_eq!(
            chapas_esperadas(&RegraFuracao::DobradicaCaneco(Default::default())),
            (2, 2)
        );
        assert_eq!(
            chapas_esperadas(&RegraFuracao::DobradicaDeLigacao(Default::default())),
            (2, 2)
        );
    }
}
