//! Esticar (`S`, `STRETCH`): move os pontos que a **janela de cruzamento** apanha e deixa os
//! outros onde estão; o objeto que fica **inteiro dentro** da janela só se move.
//!
//! # Regras por tipo
//!
//! - **Linha**: cada extremo dentro da janela anda; os dois dentro = a linha toda anda.
//! - **Polilinha**: os vértices dentro andam (os bojos ficam; os arcos se ajustam às novas
//!   pontas); todos dentro = a polilinha toda anda. Larguras dos vértices se preservam.
//! - **Círculo**: anda se o **centro** está dentro da janela (o raio não muda).
//! - **Arco**: só anda se os dois extremos e o centro estão dentro; o arco com um só extremo
//!   dentro **não é esticado** (aviso): o AutoCAD recalcula o centro, aqui não (decisão 10).
//! - **Texto, MTEXT, ponto e inserção**: andam se o ponto de inserção está dentro.
//! - **Cota**: não é esticada diretamente; a cota ligada acompanha as entidades que ela segue.
//! - Outras formas (hachura, janela, chamada, sólido...) não se esticam (aviso).
//! - Camada travada, desligada ou congelada: não se altera (avisos pelo mesmo caminho dos outros
//!   comandos). O comando é um passo de desfazer.
//!
//! O custo é `O(n)` no número de entidades selecionadas.

use modelo::{Documento2D, Entidade2D, Forma2D, Id, Ponto2D, Vetor3D};

use crate::edicao::geometria::no_plano;
use crate::edicao::{Recusa, ResultadoEdicao};
use crate::indice::IndiceEntidades;

use super::MotivoDeComando;
use super::base::{Contexto, Plano, Regras, efetivar, resolver_alvos};
use super::geo::{caixa_da_forma, finito, p, p2};
use super::transformacao::{Similaridade, transformar_entidade};

fn recusa(m: MotivoDeComando) -> ResultadoEdicao {
    ResultadoEdicao::recusado(Recusa::Comando(m))
}

struct Janela {
    min: Ponto2D,
    max: Ponto2D,
}

impl Janela {
    fn nova(a: Ponto2D, b: Ponto2D) -> Self {
        Janela {
            min: p(a.x.min(b.x), a.y.min(b.y)),
            max: p(a.x.max(b.x), a.y.max(b.y)),
        }
    }
    fn contem(&self, q: Ponto2D) -> bool {
        q.x >= self.min.x && q.x <= self.max.x && q.y >= self.min.y && q.y <= self.max.y
    }
}

/// O ponto `q` com o Z `z` (o esticar não mexe na elevação).
fn v3(q: Ponto2D, z: f64) -> Vetor3D {
    Vetor3D::novo(q.x, q.y, z)
}

/// Estica os `ids` que a `janela` (dois cantos) apanha, de `base` para `destino`.
pub fn esticar(
    documento: &mut Documento2D,
    ids: &[Id<Entidade2D>],
    janela: (Ponto2D, Ponto2D),
    base: Ponto2D,
    destino: Ponto2D,
    ctx: &Contexto<'_>,
) -> ResultadoEdicao {
    if !(finito(janela.0) && finito(janela.1) && finito(base) && finito(destino)) {
        return ResultadoEdicao::recusado(Recusa::NumeroNaoFinito);
    }
    let (dx, dy) = (destino.x - base.x, destino.y - base.y);
    if dx == 0.0 && dy == 0.0 {
        return ResultadoEdicao::recusado(Recusa::NadaMudou);
    }
    if ids.is_empty() {
        return ResultadoEdicao::recusado(Recusa::NadaSelecionado);
    }
    let w = Janela::nova(janela.0, janela.1);
    let indice = IndiceEntidades::novo(documento);
    let regras = Regras::novo(documento);
    let alvos = resolver_alvos(documento, &indice, &regras, ids, true);
    if alvos.esta_vazio() {
        return ResultadoEdicao::recusado(alvos.recusa());
    }
    let s = Similaridade::translacao(dx, dy);
    let mut plano = Plano::default();
    let mut fora_da_janela = 0usize;
    let mut nao_esticaveis: Vec<String> = Vec::new();
    let mut arcos_parciais = 0usize;
    for (id, _) in &alvos.ids {
        let Some(e) = indice.entidade(documento, *id) else {
            continue;
        };
        if !no_plano(e) {
            nao_esticaveis.push(format!("{} (fora do plano XY)", e.nome_dxf()));
            continue;
        }
        let mover_tudo = |e: &Entidade2D| transformar_entidade(e, &s);
        let novo: Option<Entidade2D> = match &e.forma {
            Forma2D::Linha(l) => {
                let (i, f) = (p2(l.inicio), p2(l.fim));
                match (w.contem(i), w.contem(f)) {
                    (true, true) => mover_tudo(e),
                    (false, false) => None,
                    (di, df) => {
                        let mut n = e.clone();
                        if let Forma2D::Linha(nl) = &mut n.forma {
                            if di {
                                nl.inicio = v3(p(i.x + dx, i.y + dy), nl.inicio.z);
                            }
                            if df {
                                nl.fim = v3(p(f.x + dx, f.y + dy), nl.fim.z);
                            }
                        }
                        Some(n)
                    }
                }
            }
            Forma2D::Polilinha(pl) => {
                let dentro: Vec<bool> = pl.vertices.iter().map(|v| w.contem(p(v.x, v.y))).collect();
                if dentro.iter().all(|x| *x) && !dentro.is_empty() {
                    mover_tudo(e)
                } else if dentro.iter().any(|x| *x) {
                    let mut n = e.clone();
                    if let Forma2D::Polilinha(np) = &mut n.forma {
                        for (v, d) in np.vertices.iter_mut().zip(&dentro) {
                            if *d {
                                v.x += dx;
                                v.y += dy;
                            }
                        }
                    }
                    Some(n)
                } else {
                    None
                }
            }
            Forma2D::Circulo(c) => w.contem(p2(c.centro)).then(|| mover_tudo(e)).flatten(),
            Forma2D::Arco(a) => {
                let c = p2(a.centro);
                let ini = a.angulo_inicio.to_radians();
                let fim = a.angulo_fim.to_radians();
                let (pi, pf) = (
                    p(c.x + a.raio * ini.cos(), c.y + a.raio * ini.sin()),
                    p(c.x + a.raio * fim.cos(), c.y + a.raio * fim.sin()),
                );
                match (w.contem(pi), w.contem(pf), w.contem(c)) {
                    (true, true, true) => mover_tudo(e),
                    (false, false, false) => None,
                    _ => {
                        arcos_parciais += 1;
                        None
                    }
                }
            }
            Forma2D::Texto(_)
            | Forma2D::TextoMultilinha(_)
            | Forma2D::Ponto(_)
            | Forma2D::Insercao(_) => match caixa_da_forma(&e.forma) {
                Some((a, _)) if w.contem(a) => mover_tudo(e),
                _ => None,
            },
            Forma2D::Cota(_) => None,
            _ => {
                nao_esticaveis.push(e.nome_dxf().to_owned());
                None
            }
        };
        match novo {
            Some(n) => plano.trocar(e, n),
            None => fora_da_janela += 1,
        }
    }
    drop(indice);
    if plano.vazio() {
        let mut r = recusa(MotivoDeComando::NadaTransformavel);
        if fora_da_janela > 0 {
            r.avisar("Nenhum objeto selecionado tem pontos dentro da janela de cruzamento.");
        }
        return r;
    }
    if arcos_parciais > 0 {
        plano.avisar(format!(
            "{arcos_parciais} arco(s) com só uma parte dentro da janela não foram esticados."
        ));
    }
    nao_esticaveis.sort();
    nao_esticaveis.dedup();
    if !nao_esticaveis.is_empty() {
        plano.avisar(format!("Não se esticam: {}.", nao_esticaveis.join(", ")));
    }
    let mut r = efetivar(documento, plano, ctx, true);
    if r.mudou {
        alvos.avisar(&mut r);
    }
    r
}
