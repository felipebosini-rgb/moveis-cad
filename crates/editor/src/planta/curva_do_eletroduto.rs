//! A conta da curva de um eletroduto na planta (E6a, regra 6): a flecha que a posição do cursor dá e o
//! meio do arco que essa flecha desenha. Funções puras, sem tela. A flecha é com sinal, positiva à
//! esquerda de quem vai de `a` para `b` (o mesmo sentido de `Eletroduto::flecha`).

use std::f64::consts::PI;

use cad2d::edicao::TipoAlca;
use cad2d::vistas::Escopo;
use modelo::{
    Eletroduto, EstadoDoEletroduto, Id, Ponto2D, PontoPlanta, Projeto, posicao_do_ponto_em_planta,
};

use super::maquina::Segmento;
use super::{AlcaVisivel, Mundo, Planta};
use crate::selecao::Item;
use crate::sessao::eletrodutos::gravar_flecha;

/// Distância mínima, em mm, entre os dois pontos para haver curva (como o desenho).
const DISTANCIA_MINIMA_MM: f64 = 1.0;

/// A distância de `a` a `b` e a normal `n = (-u.y, u.x)` de a para b (à esquerda de quem vai de a
/// para b). `None` se algo não é finito ou os pontos estão a menos de 1 mm.
fn eixo(a: PontoPlanta, b: PontoPlanta) -> Option<(f64, (f64, f64))> {
    if ![a.x, a.y, b.x, b.y].iter().all(|v| v.is_finite()) {
        return None;
    }
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let d = dx.hypot(dy);
    if !d.is_finite() || d < DISTANCIA_MINIMA_MM {
        return None;
    }
    Some((d, (-dy / d, dx / d)))
}

/// O meio de `a` e `b`, em mm.
fn meio(a: PontoPlanta, b: PontoPlanta) -> (f64, f64) {
    ((a.x + b.x) / 2.0, (a.y + b.y) / 2.0)
}

/// A flecha que o cursor dá entre `a` e `b`, em mm, com sinal: a projeção de (cursor - meio) na
/// normal, arredondada ao milímetro e presa entre menos e mais metade da distância (esta arredondada
/// para baixo ao milímetro). Nunca devolve -0.0. `None` se os pontos estão a menos de 1 mm ou algo não
/// é finito.
pub(crate) fn flecha_do_cursor(a: PontoPlanta, b: PontoPlanta, cursor: PontoPlanta) -> Option<f64> {
    if !cursor.x.is_finite() || !cursor.y.is_finite() {
        return None;
    }
    let (d, n) = eixo(a, b)?;
    let m = meio(a, b);
    let f = ((cursor.x - m.0) * n.0 + (cursor.y - m.1) * n.1).round();
    let limite = (d / 2.0).floor();
    let f = f.clamp(-limite, limite);
    Some(if f == 0.0 { 0.0 } else { f })
}

/// O meio do arco que a flecha `flecha`, em mm, desenha entre `a` e `b`: `m + f·n`, com `f` presa em
/// metade da distância, como o desenho faz, e `|f| < 0,5` tratada como reta (f = 0). `None` como em
/// [`flecha_do_cursor`], ou se a flecha não é finita.
pub(crate) fn meio_do_arco(a: PontoPlanta, b: PontoPlanta, flecha: f64) -> Option<PontoPlanta> {
    if !flecha.is_finite() {
        return None;
    }
    let (d, n) = eixo(a, b)?;
    let limite = d / 2.0;
    let f = flecha.clamp(-limite, limite);
    let f = if f.abs() < 0.5 { 0.0 } else { f };
    let m = meio(a, b);
    Some(PontoPlanta {
        x: m.0 + f * n.0,
        y: m.1 + f * n.1,
    })
}

/// Um eletroduto sozinho na seleção do modelo: id, valor, pontos em planta e a vista.
type Sozinho = (Id<Eletroduto>, Eletroduto, PontoPlanta, PontoPlanta, Escopo);

fn em_planta(p: Ponto2D) -> PontoPlanta {
    PontoPlanta { x: p.x, y: p.y }
}

fn ponto2d(p: PontoPlanta) -> Ponto2D {
    Ponto2D::novo(p.x, p.y)
}

/// Os pontos em planta de `a` e `b` do eletroduto. `None` se algum ponto sumiu.
fn extremos(projeto: &Projeto, e: &Eletroduto) -> Option<(PontoPlanta, PontoPlanta)> {
    let a = posicao_do_ponto_em_planta(projeto, projeto.pontos().obter(e.a)?)?;
    let b = posicao_do_ponto_em_planta(projeto, projeto.pontos().obter(e.b)?)?;
    Some((a, b))
}

/// Os pontos do arco de `a` a `b` com a flecha `flecha` (mm): 17 pontos (16 segmentos), o do meio
/// no ponto 8. Com `|flecha| < 0,5` são só `a` e `b`. `None` como em [`meio_do_arco`].
pub(crate) fn pontos_do_arco(
    a: PontoPlanta,
    b: PontoPlanta,
    flecha: f64,
) -> Option<Vec<PontoPlanta>> {
    if !flecha.is_finite() {
        return None;
    }
    let (d, n) = eixo(a, b)?;
    let f = flecha.clamp(-d / 2.0, d / 2.0);
    if f.abs() < 0.5 {
        return Some(vec![a, b]);
    }
    let r = d * d / (8.0 * f.abs()) + f.abs() / 2.0;
    let m = meio(a, b);
    let k = f.signum() * r;
    let c = (m.0 + (f - k) * n.0, m.1 + (f - k) * n.1);
    let meio_arco = (m.0 + f * n.0, m.1 + f * n.1);
    let ang_a = (a.y - c.1).atan2(a.x - c.0);
    let mut delta = (meio_arco.1 - c.1).atan2(meio_arco.0 - c.0) - ang_a;
    while delta > PI {
        delta -= 2.0 * PI;
    }
    while delta <= -PI {
        delta += 2.0 * PI;
    }
    let passo = 2.0 * delta / 16.0;
    let mut pontos: Vec<PontoPlanta> = (0..=16)
        .map(|i| {
            let t = ang_a + passo * f64::from(i);
            PontoPlanta {
                x: c.0 + r * t.cos(),
                y: c.1 + r * t.sin(),
            }
        })
        .collect();
    pontos[0] = a;
    pontos[16] = b;
    Some(pontos)
}

impl Planta {
    /// O único eletroduto da seleção do modelo, que a planta mostra e não está recusado. Sem comando,
    /// sem nada selecionado no desenho livre.
    fn eletroduto_sozinho(&mut self, mundo: &Mundo<'_>) -> Option<Sozinho> {
        if self.maquina.is_some() || !self.selecao.esta_vazia() {
            return None;
        }
        let id = match mundo.selecao_do_modelo.as_deref() {
            Some(s) if s.len() == 1 => match s.itens().next()? {
                Item::Eletroduto(id) => id,
                _ => return None,
            },
            _ => return None,
        };
        if !self
            .eletrodutos_visiveis(mundo)
            .contains(&Item::Eletroduto(id))
        {
            return None;
        }
        let escopo = self.escopo_da_tela()?;
        let e = mundo.projeto.eletrodutos().obter(id)?.clone();
        if e.estado == EstadoDoEletroduto::Recusado {
            return None;
        }
        let (a, b) = extremos(mundo.projeto, &e)?;
        Some((id, e, a, b, escopo))
    }

    /// O arrasto do meio começa com o cursor dentro da mira do meio do arco (sem SALTO nem ORTO).
    pub(super) fn meio_para_arrastar(
        &mut self,
        mundo: &mut Mundo<'_>,
        cur: Ponto2D,
    ) -> Option<Sozinho> {
        if mundo.somente_leitura {
            return None;
        }
        let (id, e, a, b, escopo) = self.eletroduto_sozinho(mundo)?;
        let m = meio_do_arco(a, b, e.flecha)?;
        let tol = self.tol_da_pegada();
        if (cur.x - m.x).abs() > tol || (cur.y - m.y).abs() > tol {
            return None;
        }
        Some((id, e, a, b, escopo))
    }

    /// Solta o arrasto do meio: grava a flecha do cursor num passo só, se ela mudou. Se o eletroduto,
    /// os pontos ou a vista mudaram no meio, não grava.
    pub(super) fn soltar_meio(
        &mut self,
        mundo: &mut Mundo<'_>,
        id: Id<Eletroduto>,
        valor: &Eletroduto,
        (a, b): (PontoPlanta, PontoPlanta),
        escopo: Escopo,
        cur: Ponto2D,
    ) {
        if mundo.somente_leitura {
            self.linha
                .erro("O projeto está aberto somente para leitura.");
            return;
        }
        if self.maquina.is_some() {
            return;
        }
        let agora = mundo
            .projeto
            .eletrodutos()
            .obter(id)
            .and_then(|e| extremos(mundo.projeto, e));
        let mesmo = agora == Some((a, b))
            && mundo.projeto.eletrodutos().obter(id).is_some_and(|e| {
                e.a == valor.a
                    && e.b == valor.b
                    && e.flecha == valor.flecha
                    && e.estado == valor.estado
            });
        if !mesmo || self.escopo_da_tela() != Some(escopo) {
            self.linha.erro("Esse eletroduto não existe mais.");
            return;
        }
        let Some(f) = flecha_do_cursor(a, b, em_planta(cur)) else {
            return;
        };
        if f == valor.flecha {
            return;
        }
        match mundo.transacao("Mudar flecha do eletroduto", |tx| gravar_flecha(tx, id, f)) {
            Ok(()) => {
                self.mudancas += 1;
                self.linha.info("Curva mudada.");
            }
            Err(e) => self.linha.erro(e),
        }
    }

    /// Os 16 segmentos do arco com a flecha do cursor, para a prévia enquanto o meio é arrastado.
    pub(super) fn previa_do_meio(
        &self,
        a: PontoPlanta,
        b: PontoPlanta,
        escopo: Escopo,
        cur: Ponto2D,
    ) -> Vec<Segmento> {
        if self.maquina.is_some() || self.escopo_da_tela() != Some(escopo) {
            return Vec::new();
        }
        let Some(f) = flecha_do_cursor(a, b, em_planta(cur)) else {
            return Vec::new();
        };
        let Some(pontos) = pontos_do_arco(a, b, f) else {
            return Vec::new();
        };
        pontos
            .windows(2)
            .map(|w| (ponto2d(w[0]), ponto2d(w[1])))
            .collect()
    }

    /// A pegada do meio: a mira mais 4 px, a mesma das alças do desenho livre (`alca_em`).
    fn tol_da_pegada(&self) -> f64 {
        self.visao.em_unidades(self.modos.mira_em_pixels() + 4.0)
    }

    /// O cursor sem o desvio da pegada: o arrasto mede a partir do ponto apertado, não do meio do arco.
    pub(super) fn cursor_do_meio(
        &self,
        a: PontoPlanta,
        b: PontoPlanta,
        flecha_antiga: f64,
        inicio: Ponto2D,
        cur: Ponto2D,
    ) -> Ponto2D {
        let Some(meio) = meio_do_arco(a, b, flecha_antiga) else {
            return cur;
        };
        Ponto2D::novo(cur.x - (inicio.x - meio.x), cur.y - (inicio.y - meio.y))
    }

    /// A alça (quadradinho) no meio do arco, com um eletroduto sozinho.
    pub(super) fn alca_do_meio(&mut self, mundo: &Mundo<'_>) -> Option<AlcaVisivel> {
        let (_, e, a, b, _) = self.eletroduto_sozinho(mundo)?;
        let m = meio_do_arco(a, b, e.flecha)?;
        let tol = self.tol_da_pegada();
        Some(AlcaVisivel {
            ponto: ponto2d(m),
            tipo: TipoAlca::MeioArco,
            quente: self
                .cursor
                .is_some_and(|c| (c.x - m.x).abs() <= tol && (c.y - m.y).abs() <= tol),
        })
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn p(x: f64, y: f64) -> PontoPlanta {
        PontoPlanta { x, y }
    }

    #[test]
    fn os_17_pontos_do_arco_estao_a_r_do_centro() {
        let (a, b) = (p(0.0, 0.0), p(2000.0, 0.0));
        let f = 450.0;
        let pontos = pontos_do_arco(a, b, f).unwrap();
        assert_eq!(pontos.len(), 17);
        let r = 2000.0_f64 * 2000.0 / (8.0 * f) + f / 2.0;
        let c = (1000.0, f - r);
        for q in &pontos {
            let dist = (q.x - c.0).hypot(q.y - c.1);
            assert!((dist - r).abs() < 1e-6, "dist {dist} raio {r}");
        }
        let meio = meio_do_arco(a, b, f).unwrap();
        assert!((pontos[8].x - meio.x).abs() < 1e-6);
        assert!((pontos[8].y - meio.y).abs() < 1e-6);
    }

    #[test]
    fn previa_do_arco_passa_pelo_meio_do_meio_arco() {
        let (a, b) = (p(0.0, 0.0), p(2000.0, 0.0));
        for cursor in [p(1200.0, 300.0), p(1000.0, -5000.0)] {
            let f = flecha_do_cursor(a, b, cursor).unwrap();
            let pontos = pontos_do_arco(a, b, f).unwrap();
            let meio = meio_do_arco(a, b, f).unwrap();
            assert!((pontos[8].x - meio.x).abs() < 1e-6, "flecha {f}");
            assert!((pontos[8].y - meio.y).abs() < 1e-6, "flecha {f}");
        }
    }

    #[test]
    fn cursor_acima_do_meio_da_flecha_300() {
        let f = flecha_do_cursor(p(0.0, 0.0), p(2000.0, 0.0), p(1200.0, 300.0));
        assert_eq!(f, Some(300.0));
    }

    #[test]
    fn cursor_longe_fica_preso_em_metade_da_distancia() {
        let f = flecha_do_cursor(p(0.0, 0.0), p(2000.0, 0.0), p(1000.0, -5000.0));
        assert_eq!(f, Some(-1000.0));
    }

    #[test]
    fn cursor_a_menos_de_meio_mm_da_reta_e_reta() {
        let f = flecha_do_cursor(p(0.0, 0.0), p(2000.0, 0.0), p(1000.0, 0.4));
        assert_eq!(f, Some(0.0));
        assert!(f.is_some_and(|v| v.is_sign_positive()), "nunca -0.0");
    }

    #[test]
    fn par_girado_90_graus_mede_o_mesmo_lado() {
        let f = flecha_do_cursor(p(0.0, 0.0), p(0.0, 2000.0), p(-300.0, 1200.0));
        assert_eq!(f, Some(300.0));
    }

    #[test]
    fn par_sobreposto_ou_quase_nao_tem_curva() {
        assert_eq!(
            flecha_do_cursor(p(5.0, 5.0), p(5.0, 5.0), p(0.0, 0.0)),
            None
        );
        assert_eq!(
            flecha_do_cursor(p(0.0, 0.0), p(0.5, 0.0), p(0.0, 1.0)),
            None
        );
        assert_eq!(meio_do_arco(p(5.0, 5.0), p(5.0, 5.0), 300.0), None);
    }

    #[test]
    fn meio_do_arco_de_300_e_de_5000_presa() {
        assert_eq!(
            meio_do_arco(p(0.0, 0.0), p(2000.0, 0.0), 300.0),
            Some(p(1000.0, 300.0))
        );
        assert_eq!(
            meio_do_arco(p(0.0, 0.0), p(2000.0, 0.0), 5000.0),
            Some(p(1000.0, 1000.0))
        );
    }

    #[test]
    fn meio_do_arco_com_flecha_menor_que_meio_mm_e_a_reta() {
        assert_eq!(
            meio_do_arco(p(0.0, 0.0), p(2000.0, 0.0), 0.4),
            Some(p(1000.0, 0.0))
        );
    }

    #[test]
    fn ida_e_volta_entre_flecha_e_meio_do_arco() {
        let (a, b) = (p(0.0, 0.0), p(2000.0, 0.0));
        for f in [300.0, -1000.0, 0.0] {
            let meio = meio_do_arco(a, b, f).unwrap();
            assert_eq!(flecha_do_cursor(a, b, meio), Some(f), "flecha {f}");
        }
    }
}
