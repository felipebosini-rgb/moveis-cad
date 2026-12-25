//! Conteúdo de marcenaria: a externa do móvel (D8, M1b). Frontal, superior e lateral esquerda, no
//! 1º diedro como o detalhe: a forma real de cada chapa com as linhas que ficam visíveis (as que
//! as peças à frente tapam não saem), o contorno geral do móvel, a bancada, o título com o número
//! do móvel e as 5 cotas gerais, nos mesmos lugares do detalhe.

use std::collections::BTreeSet;

use modelo::{ConteudoDaMarcenaria, Id, IdQualquer, LigacaoObjeto, Movel, Projeto};

use super::super::avaliador::{Avaliador, Ponto3, ProjecaoDaVista, posicao_no_detalhe};
use super::super::construtor::{Construtor, camadas};
use super::super::cotagem::{RECUO, cotas_do_detalhe_com_projecao};
use super::super::geo::P;
use super::super::movel::caixa_do_movel;
use super::super::planta::vista_vazia;
use super::super::{CodigoDeAviso, Vista};
use super::baloes::{self, FOLGA_NA_EXTERNA, FOLGA_VISIVEL, Folgas, Visao};
use super::bancada::placas_da_bancada;
use super::cadeia::casas_da_cadeia;
use super::pecas::pecas_do_movel;
use super::projecao::{
    ORCAMENTO_DE_COMPARACOES, PlanoDeVista, Quadro, contorno_geral, linhas_visiveis,
};
use super::titulo_do_movel;

/// O desenho da externa: os três quadros, o título e as 5 cotas gerais.
pub(super) fn gerar(mut c: Construtor<'_>, projeto: &Projeto, movel: Id<Movel>) -> Vista {
    let Some(caixa) = caixa_do_movel(projeto, movel) else {
        c.aviso(
            CodigoDeAviso::MovelSemChapas,
            Some(IdQualquer::de(movel)),
            "Móvel sem chapas com corpo (ou com número que não é finito).",
        );
        return vista_vazia(c);
    };
    let escala = c.p.escala_valida();
    let folga = 12.0 * escala;
    let (w, d, h) = (
        caixa.max[0] - caixa.min[0],
        caixa.max[1] - caixa.min[1],
        caixa.max[2] - caixa.min[2],
    );
    let base = movel.uuid();
    let pecas = pecas_do_movel(projeto, movel, None);
    let placas = placas_da_bancada(projeto, movel);
    // O orçamento é da vista inteira: os três quadros gastam do mesmo.
    let mut trabalho = ORCAMENTO_DE_COMPARACOES;
    // Os quadros dos balões são só a moldura: a conta de cada peça nasce em `escrever`, peça a peça.
    let quadros_dos_baloes: Vec<Quadro> = if c.p.baloes {
        PlanoDeVista::TODOS
            .iter()
            .map(|&plano| Quadro {
                plano,
                caixa,
                folga,
            })
            .collect()
    } else {
        Vec::new()
    };
    let mut estourou = false;
    let mut sem_tapar: BTreeSet<usize> = BTreeSet::new();
    for plano in PlanoDeVista::TODOS {
        let q = Quadro {
            plano,
            caixa,
            folga,
        };
        let (contorno, completo) = contorno_geral(&pecas.pecas, &q, &mut trabalho);
        estourou |= !completo;
        for (k, (a, b)) in contorno.iter().enumerate() {
            let id = c.id(
                base,
                &format!("externa.contorno.{}", plano.nome()),
                k as u32,
            );
            c.linha(id, camadas::MOVEL, *a, *b);
        }
        let linhas = linhas_visiveis(&pecas.pecas, &q, &mut trabalho);
        estourou |= linhas.orcamento_estourado;
        sem_tapar.extend(linhas.sem_tapar);
        for (peca, segmentos) in pecas.pecas.iter().zip(&linhas.segmentos) {
            for (k, (a, b)) in segmentos.iter().enumerate() {
                let id = c.id(
                    peca.id.uuid(),
                    &format!("externa.{}", plano.nome()),
                    k as u32,
                );
                c.linha(id, camadas::CHAPA, *a, *b);
            }
        }
        for (k, placa) in placas.iter().enumerate() {
            let contorno = retangulo_da_placa(&q, placa.min, placa.max);
            let id = c.id(base, &format!("externa.bancada.{}", plano.nome()), k as u32);
            c.polilinha(id, camadas::CHAPA, &contorno, true);
        }
    }
    if !sem_tapar.is_empty() {
        c.aviso(
            CodigoDeAviso::LinhaNaoOcultada,
            Some(IdQualquer::de(movel)),
            format!(
                "{} peça(s) inclinada(s) ou com recorte especial não escondem o que está atrás: confira as linhas da vista externa.",
                sem_tapar.len()
            ),
        );
    }
    if estourou {
        c.aviso(
            CodigoDeAviso::LimiteDeTrabalho,
            Some(IdQualquer::de(movel)),
            "O desenho da vista externa passou do limite de cálculo: a partir daí as linhas saíram sem esconder o que está atrás.",
        );
    }
    // Títulos dos quadros, nos mesmos lugares do detalhe. O de cima sai abaixo da bancada: o
    // avanço dela (o quanto a placa passa da frente do móvel) entra na conta.
    let alt = 2.5 * escala;
    let avanco = placas
        .iter()
        .map(|placa| caixa.min[1] - placa.min[1])
        .fold(0.0_f64, f64::max);
    for (nome, x, y) in [
        ("FRONTAL", w / 2.0, -alt * 1.5),
        ("SUPERIOR", w / 2.0, -folga - d - avanco - alt * 1.5),
        ("LATERAL ESQ.", w + folga + d / 2.0, -alt * 1.5),
    ] {
        let id = c.id(base, &format!("titulo.{nome}"), 0);
        c.texto(id, (x, y), alt, nome, 0.0, (1, 0));
    }
    // Número e nome do móvel, centrados acima da cota de largura da frontal.
    let titulo = titulo_do_movel(projeto, movel);
    let id = c.id(base, "titulo.movel", 0);
    c.texto(
        id,
        (w / 2.0, h + RECUO * escala + 2.0 * alt),
        alt,
        &titulo,
        0.0,
        (1, 0),
    );
    let cotas = cotas_do_detalhe_com_projecao(
        &mut c,
        projeto,
        movel,
        &caixa,
        folga,
        ProjecaoDaVista::DetalheDeMarcenaria {
            movel,
            conteudo: ConteudoDaMarcenaria::Externa,
        },
        Some(casas_da_cadeia),
    );
    // Os balões saem depois das cotas e do título: o que eles evitam já está no desenho.
    let visoes: Vec<Visao> = quadros_dos_baloes
        .iter()
        .map(|q| Visao::Pecas {
            pecas: &pecas.pecas,
            q,
        })
        .collect();
    let folgas = Folgas {
        tapam: FOLGA_NA_EXTERNA,
        silhueta: FOLGA_VISIVEL,
    };
    let origens = baloes::escrever(&mut c, movel, "vista externa", folgas, &visoes);
    Vista {
        documento: c.doc,
        avisos: c.avisos,
        paredes: 0,
        aberturas: 0,
        moveis: 1,
        cotas,
        origens,
    }
}

/// Os quatro lados do retângulo que a caixa `min`-`max` forma no quadro (a caixa é alinhada aos
/// eixos, então a projeção dela é um retângulo).
fn retangulo_da_placa(q: &Quadro, min: [f64; 3], max: [f64; 3]) -> [P; 4] {
    let mut h = (f64::INFINITY, f64::NEG_INFINITY);
    let mut v = (f64::INFINITY, f64::NEG_INFINITY);
    for x in [min[0], max[0]] {
        for y in [min[1], max[1]] {
            for z in [min[2], max[2]] {
                if let Some((ph, pv)) = q.ponto([x, y, z]) {
                    h = (h.0.min(ph), h.1.max(ph));
                    v = (v.0.min(pv), v.1.max(pv));
                }
            }
        }
    }
    [(h.0, v.0), (h.1, v.0), (h.1, v.1), (h.0, v.1)]
}

/// A posição de uma ligação de cota neste quadro: a mesma conta do detalhe, pela vista da ligação
/// (0 frontal, 1 superior, 2 lateral). Vale para o móvel e para as chapas dele; a projeção da
/// marcenaria só chama esta função depois de confirmar isso.
pub(super) fn projetar(
    av: &mut Avaliador<'_>,
    movel: Id<Movel>,
    l: &LigacaoObjeto,
    p: &Ponto3,
) -> Option<P> {
    let caixa = av.caixa(movel)?;
    let folga = 12.0 * av.parametros.escala_valida();
    posicao_no_detalhe(&caixa, l.vista, folga, p.local)
}
