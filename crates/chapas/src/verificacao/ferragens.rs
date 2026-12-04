//! Ferragem sem as chapas que ela une, ou com regra que não serve à espessura (CH005).
//!
//! # Papéis das chapas
//!
//! Como diz `FerragemAplicada::chapas`, a **primeira** chapa é a que recebe o furo de face
//! (lateral, porta) e a **segunda** a que chega a ela (base, tampo, prateleira, lateral de
//! gaveta). A dobradiça é a exceção natural: a primeira é a porta (caneco) e a segunda a
//! lateral (calço). Quantidade: puxador **1**, todos os outros modelos **2**, duas chapas
//! diferentes.
//!
//! # O que cada regra confere na espessura
//!
//! "Entra demais" é profundidade maior **ou igual** à espessura (o furo atravessaria a chapa);
//! "sem espaço" é a regra da sobra de [`SOBRA_MINIMA_DE_CADA_LADO`] para furo de borda.
//!
//! | Regra | Chapa 1 | Chapa 2 |
//! | --- | --- | --- |
//! | Minifix | pino entra demais | tambor sem profundidade para a espessura ou entra demais; haste sem espaço |
//! | Cavilha | furo de face entra demais | furo de borda sem espaço |
//! | Parafuso de montagem | — (passante) | guia de borda sem espaço |
//! | Dobradiça | caneco entra demais | furo do calço entra demais |
//! | Corrediça | furo entra demais | furo entra demais |
//! | Suporte de prateleira | furo entra demais | — |
//! | Puxador | — | — |

use modelo::{Chapa, FerragemAplicada, Medida, RefObjeto, RegraFuracao};

use super::achado::Codigo;
use super::furos::SOBRA_MINIMA_DE_CADA_LADO;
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
        let primeira = ferragem
            .chapas
            .first()
            .and_then(|c| conf.projeto.chapas().obter(*c));
        let segunda = ferragem
            .chapas
            .get(1)
            .and_then(|c| conf.projeto.chapas().obter(*c));
        for problema in problemas_de_espessura(&item.regra, primeira, segunda) {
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

/// Quantas chapas o modelo de regra une.
const fn chapas_esperadas(regra: &RegraFuracao) -> usize {
    match regra {
        RegraFuracao::Puxador(_) => 1,
        _ => 2,
    }
}

fn quantidade_errada(nome: &str, esperadas: usize, f: &FerragemAplicada) -> Option<String> {
    let tem = f.chapas.len();
    if tem == 0 {
        return Some(format!(
            "{nome} não está ligada a nenhuma chapa e deveria unir {esperadas}"
        ));
    }
    if tem != esperadas {
        return Some(format!(
            "{nome} está ligada a {tem} chapa{} e deveria unir {esperadas}",
            if tem == 1 { "" } else { "s" }
        ));
    }
    if esperadas == 2 && f.chapas.first() == f.chapas.get(1) {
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

fn borda_sem_espaco(nome: &str, diametro: Medida, chapa: &Chapa) -> Option<String> {
    let necessario = i64::from(diametro.um()) + 2 * i64::from(SOBRA_MINIMA_DE_CADA_LADO.um());
    (necessario > i64::from(chapa.espessura.um())).then(|| {
        format!(
            "{nome} de Ø{} pela borda não tem espaço em «{}», de {} de espessura (precisa de Ø mais {} de cada lado)",
            mm(diametro),
            rotulo(chapa),
            mm(chapa.espessura),
            mm(SOBRA_MINIMA_DE_CADA_LADO)
        )
    })
}

fn problemas_de_espessura(
    regra: &RegraFuracao,
    primeira: Option<&Chapa>,
    segunda: Option<&Chapa>,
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
                p.extend(borda_sem_espaco("haste", r.diametro_haste, b));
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
                p.extend(borda_sem_espaco("furo da cavilha", r.diametro, b));
            }
        }
        RegraFuracao::ParafusoMontagem(r) => {
            if let Some(b) = segunda {
                p.extend(borda_sem_espaco("guia do parafuso", r.diametro_guia, b));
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
        RegraFuracao::Puxador(_) => {}
    }
    p
}
