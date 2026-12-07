//! As alças (grips) das entidades selecionadas.
//!
//! # O que tem alça
//!
//! | Entidade | Alças, na ordem |
//! |---|---|
//! | Linha | ponta 0, meio (move a linha), ponta 1 |
//! | Polilinha | um vértice por alça |
//! | Círculo | centro (move), quatro quadrantes (mudam o raio) |
//! | Arco | centro (move), ponta 0, meio, ponta 1 |
//! | Texto, MTEXT, inserção, ponto | o ponto de inserção (move; o texto alinhado usa o ponto de alinhamento) |
//! | Cota linear e alinhada | origens 13 e 14, as duas pontas da linha de cota e o texto |
//!
//! Sem alça: hachura, sólido, janela da folha, chamada (LEADER), definição de atributo, as
//! entidades guardadas (spline, elipse, 3DFACE...) e as cotas de raio, diâmetro, angular e ordenada
//! (que se **selecionam** e mudam de texto, mas o programa não as redesenha: como no programa
//! original). Polilinha, círculo, arco, texto e inserção **fora do plano XY** (extrusão diferente
//! de (0, 0, 1)) também não têm alça: a conta delas seria no plano do objeto. A linha, o MTEXT e o
//! ponto têm sempre (as coordenadas deles no DXF são do desenho).
//!
//! Com mais de [`crate::selecao::LIMITE_ENTIDADES_COM_ALCAS`] entidades selecionadas não há alça nenhuma
//! (`GRIPOBJLIMIT` do AutoCAD).
//!
//! # [CONFERIR] o arco
//!
//! No arco, a alça da ponta e a do meio **refazem o arco por três pontos** (a ponta nova, o meio
//! antigo e a outra ponta; ou o meio novo e as duas pontas). O programa original marcou isso como
//! "[CONFERIR]": o AutoCAD faz outra conta na alça da ponta (mantém o centro e o raio e só gira a
//! ponta, ou usa o ponto onde se solta como direção). Nenhum arquivo de referência do AutoCAD
//! mede isso; fica como estava no original e documentado no rastreio.

use modelo::{Documento2D, Entidade2D, Forma2D, Id, Ponto2D, TipoCota};

use super::Recusa;
use super::cota::{direcao_da_cota, pes_da_cota};
use super::geometria::{distancia, meio_do_arco, no_plano, p2, ponto_do_arco, ponto_no_circulo};
use crate::indice::IndiceEntidades;
use crate::selecao::Selecao;

/// O que a alça faz. Cota: `Origem1` a `Texto`. Outras entidades: `Mover` (move a entidade
/// inteira), `Ponta` (`indice` 0 início, 1 fim: linha e arco), `Vertice` (`indice` do vértice da
/// polilinha), `Quadrante` (`indice` 0 a 3: o raio do círculo) e `MeioArco`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TipoAlca {
    /// Origem da linha de chamada 1 (ponto 13 da cota).
    Origem1,
    /// Origem da linha de chamada 2 (ponto 14 da cota).
    Origem2,
    /// Ponta 1 da linha de cota (o pé da origem 1 na linha de cota).
    LinhaCota1,
    /// Ponta 2 da linha de cota.
    LinhaCota2,
    /// O texto da cota (ponto 11).
    Texto,
    Mover,
    Ponta,
    Vertice,
    Quadrante,
    MeioArco,
}

/// Uma alça: o que ela faz, onde está (no desenho) e o índice (ponta, vértice ou quadrante).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Alca {
    pub tipo: TipoAlca,
    pub ponto: Ponto2D,
    pub indice: usize,
}

/// A alça de uma das entidades selecionadas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AlcaDeEntidade {
    pub entidade: Id<Entidade2D>,
    pub alca: Alca,
}

fn alca(tipo: TipoAlca, ponto: Ponto2D, indice: usize) -> Alca {
    Alca {
        tipo,
        ponto,
        indice,
    }
}

/// A cota é linear ou alinhada: as únicas que o programa redesenha (e que têm alças).
pub fn cota_com_alcas(tipo: TipoCota) -> bool {
    matches!(tipo, TipoCota::Linear | TipoCota::Alinhada)
}

/// O ponto de inserção (a alça de mover) do texto, MTEXT, inserção e ponto. O texto alinhado
/// usa o ponto de alinhamento. `None` nas outras formas.
pub(crate) fn ponto_de_insercao(forma: &Forma2D) -> Option<Ponto2D> {
    match forma {
        Forma2D::Texto(t) => Some(if t.usa_ponto_alinhamento() {
            p2(t.ponto_alinhamento)
        } else {
            p2(t.posicao)
        }),
        Forma2D::TextoMultilinha(t) => Some(p2(t.posicao)),
        Forma2D::Insercao(i) => Some(p2(i.posicao)),
        Forma2D::Ponto(p) => Some(p2(p.posicao)),
        _ => None,
    }
}

/// As alças da entidade (vazio se o tipo não tem, ou se ela está fora do plano XY).
pub fn alcas_da_entidade(e: &Entidade2D) -> Vec<Alca> {
    let mut v = Vec::new();
    match &e.forma {
        Forma2D::Linha(l) => {
            v.push(alca(TipoAlca::Ponta, p2(l.inicio), 0));
            v.push(alca(
                TipoAlca::Mover,
                Ponto2D::novo((l.inicio.x + l.fim.x) / 2.0, (l.inicio.y + l.fim.y) / 2.0),
                0,
            ));
            v.push(alca(TipoAlca::Ponta, p2(l.fim), 1));
        }
        Forma2D::Polilinha(p) if no_plano(e) => {
            for (k, vt) in p.vertices.iter().enumerate() {
                v.push(alca(TipoAlca::Vertice, Ponto2D::novo(vt.x, vt.y), k));
            }
        }
        Forma2D::Arco(a) if no_plano(e) => {
            v.push(alca(TipoAlca::Mover, p2(a.centro), 0));
            v.push(alca(TipoAlca::Ponta, ponto_do_arco(a, a.angulo_inicio), 0));
            v.push(alca(TipoAlca::MeioArco, meio_do_arco(a), 0));
            v.push(alca(TipoAlca::Ponta, ponto_do_arco(a, a.angulo_fim), 1));
        }
        Forma2D::Circulo(c) if no_plano(e) => {
            v.push(alca(TipoAlca::Mover, p2(c.centro), 0));
            for k in 0..4 {
                v.push(alca(
                    TipoAlca::Quadrante,
                    ponto_no_circulo(c.centro, c.raio, 90.0 * k as f64),
                    k,
                ));
            }
        }
        // O MTEXT e o ponto têm as coordenadas do desenho; o texto e a inserção, não: só no plano.
        Forma2D::TextoMultilinha(_) | Forma2D::Ponto(_) => {
            if let Some(p) = ponto_de_insercao(&e.forma) {
                v.push(alca(TipoAlca::Mover, p, 0));
            }
        }
        Forma2D::Texto(_) | Forma2D::Insercao(_) if no_plano(e) => {
            if let Some(p) = ponto_de_insercao(&e.forma) {
                v.push(alca(TipoAlca::Mover, p, 0));
            }
        }
        Forma2D::Cota(c) if cota_com_alcas(c.tipo) => {
            let (ux, uy) = direcao_da_cota(c.tipo, c.rotacao, c.ponto13, c.ponto14);
            let (f1, f2) = pes_da_cota(c.ponto13, c.ponto14, c.ponto_definicao, ux, uy);
            v.push(alca(TipoAlca::Origem1, p2(c.ponto13), 0));
            v.push(alca(TipoAlca::Origem2, p2(c.ponto14), 0));
            v.push(alca(TipoAlca::LinhaCota1, f1, 0));
            v.push(alca(TipoAlca::LinhaCota2, f2, 0));
            v.push(alca(TipoAlca::Texto, p2(c.ponto_texto), 0));
        }
        _ => {}
    }
    v
}

/// As alças de todas as selecionadas, na ordem da seleção. Vazio com mais de
/// [`crate::selecao::LIMITE_ENTIDADES_COM_ALCAS`] selecionadas. As entidades que não estão no modelo nem numa folha
/// (e as que não têm alça) não entram. Monta o índice do documento; quem já o tem usa
/// [`alcas_da_selecao_com_indice`].
pub fn alcas_da_selecao(documento: &Documento2D, selecao: &Selecao) -> Vec<AlcaDeEntidade> {
    if !selecao.cabem_alcas() {
        return Vec::new();
    }
    alcas_da_selecao_com_indice(documento, &IndiceEntidades::novo(documento), selecao)
}

/// Como [`alcas_da_selecao`], com o índice do documento (em dia).
pub fn alcas_da_selecao_com_indice(
    documento: &Documento2D,
    indice: &IndiceEntidades,
    selecao: &Selecao,
) -> Vec<AlcaDeEntidade> {
    if !selecao.cabem_alcas() {
        return Vec::new();
    }
    let mut saida = Vec::new();
    for &id in selecao.ids() {
        let Some(e) = entidade_editavel(documento, indice, id) else {
            continue;
        };
        saida.extend(
            alcas_da_entidade(e)
                .into_iter()
                .map(|alca| AlcaDeEntidade { entidade: id, alca }),
        );
    }
    saida
}

/// A entidade do modelo ou de uma folha (a que se seleciona e edita), pelo índice.
pub(crate) fn entidade_editavel<'a>(
    documento: &'a Documento2D,
    indice: &IndiceEntidades,
    id: Id<Entidade2D>,
) -> Option<&'a Entidade2D> {
    let p = indice.posicao(id)?;
    if matches!(p.lista, crate::indice::ListaRef::Bloco(_)) {
        return None;
    }
    indice.entidade(documento, id)
}

/// A recusa `CamadaTravada` se a camada da entidade está travada (a camada travada não se altera;
/// compara sem diferença de maiúsculas, como a seleção).
pub(crate) fn recusa_se_travada(documento: &Documento2D, e: &Entidade2D) -> Option<Recusa> {
    if crate::exibicao::contornos_de_janelas_travadas(documento).contains(&e.id) {
        return Some(Recusa::JanelaTravada);
    }
    let camada = e.comuns.camada.to_lowercase();
    documento
        .camadas
        .iter()
        .any(|c| c.travada && c.nome.to_lowercase() == camada)
        .then(|| Recusa::CamadaTravada {
            nome: e.comuns.camada.clone(),
        })
}

/// O índice (em `alcas`) da alça mais perto de `p`, a no máximo `tol` (unidades do desenho); em
/// empate fica a última. `None` se nenhuma, ou se `p` ou `tol` não são finitos.
pub fn achar_alca(alcas: &[AlcaDeEntidade], p: Ponto2D, tol: f64) -> Option<usize> {
    if !(p.x.is_finite() && p.y.is_finite() && tol.is_finite()) {
        return None;
    }
    let mut melhor = tol;
    let mut achada = None;
    for (k, a) in alcas.iter().enumerate() {
        let d = distancia(p, a.alca.ponto);
        if d <= melhor {
            melhor = d;
            achada = Some(k);
        }
    }
    achada
}
