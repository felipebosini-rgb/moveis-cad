//! A consulta: gera os candidatos de cada tipo ligado, dentro do raio, e escolhe um pela regra da
//! seção 6 (ver o módulo pai).

use std::f64::consts::FRAC_PI_2;

use modelo::{Entidade2D, Id, Ponto2D};

use super::geometria::{
    Caixa, Trecho, dist, finito, interseccoes, mais_proximo_no_segmento, meio,
    pes_da_perpendicular, pontos_de_tangencia, pt,
};
use super::pecas::{Forma, Peca};
use super::{
    ALCANCE_DE_PROLONGAMENTO_PX, Captura, Consulta, FonteDeCaptura, MAXIMO_DE_PECAS_NO_RAIO,
    MAXIMO_DE_PECAS_PROXIMAS, TOLERANCIA_DE_EMPATE_PX, TipoCaptura, consulta_valida, raio_valido,
};

/// Um candidato antes da escolha. As distâncias são em unidades do desenho.
#[derive(Clone, Copy, Debug)]
struct Candidato {
    tipo: TipoCaptura,
    ponto: Ponto2D,
    origem: Option<Id<Entidade2D>>,
    outra: Option<Id<Entidade2D>>,
    /// A distância usada na escolha.
    dist: f64,
    /// Desempate entre candidatos da mesma distância e do mesmo tipo (a distância do cursor ao
    /// ponto).
    ao_ponto: f64,
}

impl FonteDeCaptura {
    /// O ponto que o cursor captura, pela regra da seção 6; `None` se nada está no raio, se não
    /// há tipo ligado ou se o cursor e a escala não servem (NaN, infinito, escala não positiva).
    pub fn capturar(&self, consulta: &Consulta) -> Option<Captura> {
        let escala = consulta.escala;
        let candidatos = self.candidatos(consulta);
        escolher(candidatos, escala).map(|c| Captura {
            tipo: c.tipo,
            ponto: c.ponto,
            entidade: c.origem,
            outra_entidade: c.outra,
            distancia_px: c.dist / escala,
        })
    }

    /// Todos os candidatos dentro do raio, **antes** da escolha, do mais perto ao mais longe (para
    /// os testes e para quem quer mostrar mais de um marcador).
    pub fn candidatos_na_consulta(&self, consulta: &Consulta) -> Vec<Captura> {
        let escala = consulta.escala;
        let mut v = self.candidatos(consulta);
        v.sort_by(|a, b| a.dist.total_cmp(&b.dist));
        v.into_iter()
            .map(|c| Captura {
                tipo: c.tipo,
                ponto: c.ponto,
                entidade: c.origem,
                outra_entidade: c.outra,
                distancia_px: c.dist / escala,
            })
            .collect()
    }

    /// As peças a até `r` do ponto `c`, as `limite` mais perto: (distância, número da peça).
    fn perto(&self, c: Ponto2D, r: f64, limite: usize) -> Vec<(f64, usize)> {
        let mut v: Vec<(f64, usize)> = Vec::new();
        self.arvore.consultar(&Caixa::em_volta(c, r), |i| {
            let d = self.pecas[i as usize].forma.distancia(c);
            if d <= r {
                v.push((d, i as usize));
            }
        });
        if v.len() > limite {
            v.select_nth_unstable_by(limite, |a, b| a.0.total_cmp(&b.0));
            v.truncate(limite);
        }
        v
    }

    fn candidatos(&self, q: &Consulta) -> Vec<Candidato> {
        let mut saida = Vec::new();
        if !consulta_valida(q) || q.tipos.e_vazio() {
            return saida;
        }
        let c = q.cursor;
        let r = raio_valido(q.raio_px) * q.escala;
        let base = q.ponto_base.filter(|b| finito(*b));
        let t = q.tipos;
        let usa = |tipo: TipoCaptura| t.contem(tipo);

        // Peças no raio, sem limite: os pontos de cada uma. Só as `MAXIMO` mais perto contam nos
        // pares e no prolongamento.
        let no_raio = self.perto(c, r, MAXIMO_DE_PECAS_NO_RAIO);
        for &(d, i) in &no_raio {
            let p = &self.pecas[i];
            self.pontos_da_peca(p, d, c, r, q, base, &mut saida);
        }

        // Pares (interseção) e prolongamentos (extensão, paralelo, aparente) olham mais longe.
        let prolonga = usa(TipoCaptura::IntersecaoAparente)
            || usa(TipoCaptura::Extensao)
            || usa(TipoCaptura::Paralelo);
        let proximas = if prolonga {
            self.perto(
                c,
                (ALCANCE_DE_PROLONGAMENTO_PX * q.escala).max(r),
                MAXIMO_DE_PECAS_PROXIMAS,
            )
        } else if usa(TipoCaptura::Intersecao) {
            self.perto(c, r, MAXIMO_DE_PECAS_PROXIMAS)
        } else {
            Vec::new()
        };
        if usa(TipoCaptura::Intersecao) || usa(TipoCaptura::IntersecaoAparente) {
            self.pares(&proximas, c, r, t, &mut saida);
        }
        for &(d, i) in &proximas {
            let p = &self.pecas[i];
            if usa(TipoCaptura::Extensao) {
                extensao(p, d, c, r, &mut saida);
            }
            if usa(TipoCaptura::Paralelo)
                && let Some(b) = base
            {
                paralelo(p, c, r, b, &mut saida);
            }
        }

        // Grade.
        if usa(TipoCaptura::Grade)
            && let Some(g) = q.grade
            && g.passo.is_finite()
            && g.passo > 0.0
            && finito(g.origem)
        {
            let arredonda = |v: f64, o: f64| o + ((v - o) / g.passo).round() * g.passo;
            let ponto = pt(arredonda(c.x, g.origem.x), arredonda(c.y, g.origem.y));
            let d = dist(c, ponto);
            if finito(ponto) && d <= r {
                saida.push(Candidato {
                    tipo: TipoCaptura::Grade,
                    ponto,
                    origem: None,
                    outra: None,
                    dist: d,
                    ao_ponto: d,
                });
            }
        }
        saida
    }

    /// Os pontos de uma peça: ponta, meio, centro, nó, quadrante, inserção, perpendicular,
    /// tangente e mais próximo. `d` é a distância do cursor à peça.
    #[allow(clippy::too_many_arguments)]
    fn pontos_da_peca(
        &self,
        p: &Peca,
        d: f64,
        c: Ponto2D,
        r: f64,
        q: &Consulta,
        base: Option<Ponto2D>,
        saida: &mut Vec<Candidato>,
    ) {
        let t = q.tipos;
        // Candidato cujo ponto precisa estar no raio.
        let mut ponto = |tipo: TipoCaptura, ponto: Ponto2D| {
            if !t.contem(tipo) || !finito(ponto) {
                return;
            }
            let dd = dist(c, ponto);
            if dd <= r {
                saida.push(Candidato {
                    tipo,
                    ponto,
                    origem: Some(p.origem),
                    outra: None,
                    dist: dd,
                    ao_ponto: dd,
                });
            }
        };
        match p.forma {
            Forma::No(x) => ponto(TipoCaptura::No, x),
            Forma::Insercao(x) => ponto(TipoCaptura::Insercao, x),
            Forma::Vertice(x) => ponto(TipoCaptura::Ponta, x),
            Forma::Centro(x) => ponto(TipoCaptura::Centro, x),
            Forma::CentroGeometrico(x) => ponto(TipoCaptura::CentroGeometrico, x),
            Forma::Segmento { a, b, .. } => {
                ponto(TipoCaptura::Ponta, a);
                ponto(TipoCaptura::Ponta, b);
                ponto(TipoCaptura::Meio, meio(a, b));
            }
            Forma::Arco(g) => {
                if !g.e_circulo() {
                    ponto(TipoCaptura::Ponta, g.ponto_inicial());
                    ponto(TipoCaptura::Ponta, g.ponto_final());
                    ponto(TipoCaptura::Meio, g.ponto_do_meio());
                }
                for k in 0..4 {
                    let ang = FRAC_PI_2 * f64::from(k);
                    if g.contem_angulo(ang, 0.0) {
                        ponto(TipoCaptura::Quadrante, g.ponto_em(ang));
                    }
                }
            }
        }
        // Os que medem o cursor à curva, e não ao ponto.
        let trecho = match p.forma {
            Forma::Segmento { a, b, .. } => Some(Trecho::Segmento(a, b)),
            Forma::Arco(g) => Some(Trecho::Arco(g)),
            _ => None,
        };
        let Some(trecho) = trecho else { return };
        let mut pela_curva = |tipo: TipoCaptura, ponto: Ponto2D| {
            if finito(ponto) {
                saida.push(Candidato {
                    tipo,
                    ponto,
                    origem: Some(p.origem),
                    outra: None,
                    dist: d,
                    ao_ponto: dist(c, ponto),
                });
            }
        };
        if t.contem(TipoCaptura::MaisProximo) {
            let x = match p.forma {
                Forma::Segmento { a, b, .. } => mais_proximo_no_segmento(c, a, b),
                Forma::Arco(g) => g.mais_proximo(c),
                _ => c,
            };
            pela_curva(TipoCaptura::MaisProximo, x);
        }
        if let Some(b) = base {
            if t.contem(TipoCaptura::Perpendicular) {
                for x in pes_da_perpendicular(&trecho, b) {
                    pela_curva(TipoCaptura::Perpendicular, x);
                }
            }
            if t.contem(TipoCaptura::Tangente)
                && let Trecho::Arco(g) = trecho
            {
                for x in pontos_de_tangencia(&g, b) {
                    pela_curva(TipoCaptura::Tangente, x);
                }
            }
        }
    }

    /// Interseção e interseção aparente entre as peças próximas (segmentos e arcos).
    fn pares(
        &self,
        proximas: &[(f64, usize)],
        c: Ponto2D,
        r: f64,
        t: super::TiposLigados,
        saida: &mut Vec<Candidato>,
    ) {
        let trechos: Vec<(Trecho, &Peca)> = proximas
            .iter()
            .filter_map(|&(_, i)| {
                let p = &self.pecas[i];
                match p.forma {
                    Forma::Segmento { a, b, .. } => Some((Trecho::Segmento(a, b), p)),
                    Forma::Arco(g) => Some((Trecho::Arco(g), p)),
                    _ => None,
                }
            })
            .collect();
        for i in 0..trechos.len() {
            for j in i + 1..trechos.len() {
                let ((ta, pa), (tb, pb)) = (&trechos[i], &trechos[j]);
                for (x, real) in interseccoes(ta, tb) {
                    let dd = dist(c, x);
                    if dd > r {
                        continue;
                    }
                    // Duas peças da mesma entidade que só se tocam na ponta (os trechos de uma
                    // polilinha no vértice) não são interseção: é a ponta.
                    if pa.origem == pb.origem && toca_na_ponta(ta, x) && toca_na_ponta(tb, x) {
                        continue;
                    }
                    let cand = |tipo| Candidato {
                        tipo,
                        ponto: x,
                        origem: Some(pa.origem),
                        outra: (pb.origem != pa.origem).then_some(pb.origem),
                        dist: dd,
                        ao_ponto: dd,
                    };
                    if real && t.contem(TipoCaptura::Intersecao) {
                        saida.push(cand(TipoCaptura::Intersecao));
                    }
                    if t.contem(TipoCaptura::IntersecaoAparente) {
                        saida.push(cand(TipoCaptura::IntersecaoAparente));
                    }
                }
            }
        }
    }
}

/// O ponto é uma das pontas do trecho (com folga)?
fn toca_na_ponta(t: &Trecho, x: Ponto2D) -> bool {
    let (a, b) = match t {
        Trecho::Segmento(a, b) => (*a, *b),
        Trecho::Arco(g) => (g.ponto_inicial(), g.ponto_final()),
    };
    let folga = 1e-9 * (1.0 + dist(a, b));
    dist(x, a) <= folga || dist(x, b) <= folga
}

/// O prolongamento de uma ponta livre: o pé do cursor na semirreta que sai da ponta para fora.
fn extensao(p: &Peca, _d: f64, c: Ponto2D, r: f64, saida: &mut Vec<Candidato>) {
    let mut empurrar = |ponto: Ponto2D, perpendicular: f64| {
        if finito(ponto) && perpendicular <= r {
            saida.push(Candidato {
                tipo: TipoCaptura::Extensao,
                ponto,
                origem: Some(p.origem),
                outra: None,
                dist: perpendicular,
                ao_ponto: dist(c, ponto),
            });
        }
    };
    match p.forma {
        Forma::Segmento {
            a,
            b,
            livre_a,
            livre_b,
        } => {
            let comprimento = dist(a, b);
            if !(comprimento > 0.0) {
                return;
            }
            for (ponta, outra, livre) in [(a, b, livre_a), (b, a, livre_b)] {
                if !livre {
                    continue;
                }
                let (ux, uy) = (
                    (ponta.x - outra.x) / comprimento,
                    (ponta.y - outra.y) / comprimento,
                );
                let s = (c.x - ponta.x) * ux + (c.y - ponta.y) * uy;
                if s <= 0.0 {
                    continue;
                }
                let perp = ((c.x - ponta.x) * uy - (c.y - ponta.y) * ux).abs();
                empurrar(pt(ponta.x + ux * s, ponta.y + uy * s), perp);
            }
        }
        Forma::Arco(g) => {
            if g.e_circulo() || !(g.raio > 0.0) {
                return;
            }
            let d = dist(c, g.centro);
            if !(d > 0.0) {
                return;
            }
            let ang = (c.y - g.centro.y).atan2(c.x - g.centro.x);
            // O vazio do círculo (o que o arco não cobre) divide-se ao meio: a metade perto de
            // cada ponta livre é o prolongamento dela.
            let vazio = std::f64::consts::TAU - g.varre;
            let depois_do_fim = super::geometria::normalizar(ang - (g.inicio + g.varre));
            let antes_do_inicio = super::geometria::normalizar(g.inicio - ang);
            let perp = (d - g.raio).abs();
            if g.livre_fim && depois_do_fim > 0.0 && depois_do_fim <= vazio / 2.0 {
                empurrar(g.ponto_em(ang), perp);
            }
            if g.livre_inicio && antes_do_inicio > 0.0 && antes_do_inicio <= vazio / 2.0 {
                empurrar(g.ponto_em(ang), perp);
            }
        }
        _ => {}
    }
}

/// O ponto da paralela ao segmento pela base mais perto do cursor.
fn paralelo(p: &Peca, c: Ponto2D, r: f64, base: Ponto2D, saida: &mut Vec<Candidato>) {
    let Forma::Segmento { a, b, .. } = p.forma else {
        return;
    };
    let comprimento = dist(a, b);
    if !(comprimento > 0.0) {
        return;
    }
    let (ux, uy) = ((b.x - a.x) / comprimento, (b.y - a.y) / comprimento);
    let s = (c.x - base.x) * ux + (c.y - base.y) * uy;
    let perp = ((c.x - base.x) * uy - (c.y - base.y) * ux).abs();
    let ponto = pt(base.x + ux * s, base.y + uy * s);
    if finito(ponto) && perp <= r && dist(ponto, base) > 0.0 {
        saida.push(Candidato {
            tipo: TipoCaptura::Paralelo,
            ponto,
            origem: Some(p.origem),
            outra: None,
            dist: perp,
            ao_ponto: dist(c, ponto),
        });
    }
}

/// A regra de escolha da seção 6 (ver o módulo pai).
fn escolher(candidatos: Vec<Candidato>, escala: f64) -> Option<Candidato> {
    if candidatos.is_empty() {
        return None;
    }
    // 1. O grupo: os discretos, se houver algum; senão os contínuos.
    let (discretos, continuos): (Vec<Candidato>, Vec<Candidato>) =
        candidatos.into_iter().partition(|c| c.tipo.e_discreto());
    let grupo = if discretos.is_empty() {
        continuos
    } else {
        discretos
    };
    // 2. O mais perto.
    let menor = |a: &Candidato, b: &Candidato| {
        a.dist
            .total_cmp(&b.dist)
            .then(a.ao_ponto.total_cmp(&b.ao_ponto))
    };
    let melhor = grupo.iter().copied().min_by(menor)?;
    // 3. Os que estão "no mesmo lugar": o ponto capturado a menos de 2 pixels do ponto do melhor
    //    (revisão do PR 38, M13). Antes valia a diferença das distâncias ao cursor, e dois pontos
    //    em lugares diferentes, a distâncias parecidas do cursor, empatavam e a prioridade do
    //    tipo escolhia o mais longe. Os de pontos distintos não empatam: ganha o mais perto.
    let limite = TOLERANCIA_DE_EMPATE_PX * escala;
    let mut empate: Vec<Candidato> = grupo
        .into_iter()
        .filter(|c| dist(c.ponto, melhor.ponto) <= limite)
        .collect();
    // 4. O centro não esconde o quadrante da mesma entidade: dos dois, fica o mais perto.
    let mut fora = vec![false; empate.len()];
    for i in 0..empate.len() {
        for j in 0..empate.len() {
            let (a, b) = (&empate[i], &empate[j]);
            if a.tipo == TipoCaptura::Centro
                && b.tipo == TipoCaptura::Quadrante
                && a.origem == b.origem
            {
                if a.dist < b.dist {
                    fora[j] = true;
                } else {
                    fora[i] = true;
                }
            }
        }
    }
    let mut k = 0;
    empate.retain(|_| {
        k += 1;
        !fora[k - 1]
    });
    // A ordem clássica; dentro do mesmo tipo, o mais perto.
    empate.into_iter().min_by(|a, b| {
        a.tipo
            .ordem_classica()
            .cmp(&b.tipo.ordem_classica())
            .then_with(|| menor(a, b))
    })
}
