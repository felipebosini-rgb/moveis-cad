//! As transformações de semelhança (mover, girar, escalar, espelhar) aplicadas às entidades.
//!
//! Uma [`Similaridade`] é: espelhar no eixo X (se `reflete`), multiplicar por `escala` (> 0), girar
//! por `angulo` e somar `(tx, ty)`, nesta ordem. Mover, girar, escalar e espelhar (por uma reta)
//! cabem nela; escala diferente em X e Y **não** (viraria elipse).
//!
//! # Regras por entidade
//!
//! - **Linha, círculo, arco, ponto, sólido**: os pontos se transformam; o Z não muda.
//! - **Arco** espelhado: os ângulos se refletem e início e fim trocam (o arco continua
//!   anti-horário).
//! - **Polilinha**: os vértices; o bojo troca de sinal ao espelhar; as larguras multiplicam pela
//!   escala.
//! - **Texto** (E14): a posição (e o ponto de alinhamento) se transforma; a altura multiplica pela
//!   escala; a rotação soma o ângulo. **Espelhar com `texto_legivel`** (o padrão, MIRRTEXT 0) deixa
//!   o texto como era (rotação e bandeiras iguais) e só leva o ponto de inserção; com
//!   `texto_legivel == false` (MIRRTEXT 1) o texto é refletido de verdade (a rotação se reflete e o
//!   bit 2 do grupo 71, "de trás para frente", troca).
//! - **MTEXT**: como o texto (sempre legível; não há MTEXT espelhado). A largura da caixa e a
//!   altura multiplicam pela escala.
//! - **Inserção**: posição, rotação, escala (o espelho vira escala Y negativa) e os atributos.
//! - **Hachura**: contornos, padrão (ângulo, escala, linhas do padrão e sementes).
//! - **Chamada**: vértices e vetores.
//! - **Cota**: os pontos 10, 11 e 13 a 16, a rotação e a medida; o desenho (bloco `*D`) é refeito
//!   depois pelos ganchos.
//! - Não se transformam: janela da folha, definição de atributo e entidade guardada (outra forma
//!   que o programa não interpreta); o comando avisa quantas ficaram.

use std::f64::consts::TAU;

use modelo::{BordaHachura, Cota, Entidade2D, Forma2D, Ponto2D, Texto, VerticePoli, Vetor3D};

use super::geo::{norm_2pi, p};

/// Mover, girar, escalar ou espelhar (ver o módulo).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Similaridade {
    pub reflete: bool,
    pub escala: f64,
    /// Radianos.
    pub angulo: f64,
    pub tx: f64,
    pub ty: f64,
    /// Espelhar: o texto continua legível (MIRRTEXT 0). Só vale com `reflete`.
    pub texto_legivel: bool,
}

impl Similaridade {
    pub const IDENTIDADE: Similaridade = Similaridade {
        reflete: false,
        escala: 1.0,
        angulo: 0.0,
        tx: 0.0,
        ty: 0.0,
        texto_legivel: true,
    };

    pub fn translacao(dx: f64, dy: f64) -> Self {
        Similaridade {
            tx: dx,
            ty: dy,
            ..Self::IDENTIDADE
        }
    }

    /// Gira `graus` em torno de `centro` (anti-horário).
    pub fn rotacao(centro: Ponto2D, graus: f64) -> Self {
        Self::em_torno(centro, graus.to_radians(), 1.0, false)
    }

    /// Escala `fator` a partir de `centro`.
    pub fn escalar(centro: Ponto2D, fator: f64) -> Self {
        Self::em_torno(centro, 0.0, fator, false)
    }

    /// Espelha pela reta que passa por `a` e `b`.
    pub fn espelho(a: Ponto2D, b: Ponto2D, texto_legivel: bool) -> Self {
        let theta = (b.y - a.y).atan2(b.x - a.x);
        let mut s = Self::em_torno(a, 2.0 * theta, 1.0, true);
        s.texto_legivel = texto_legivel;
        s
    }

    /// `p' = a + R(ang) · esc · F? · (p - a)`.
    fn em_torno(a: Ponto2D, ang: f64, esc: f64, reflete: bool) -> Self {
        let mut s = Similaridade {
            reflete,
            escala: esc,
            angulo: ang,
            tx: 0.0,
            ty: 0.0,
            texto_legivel: true,
        };
        let q = s.sem_translacao(a);
        s.tx = a.x - q.x;
        s.ty = a.y - q.y;
        s
    }

    fn sem_translacao(&self, q: Ponto2D) -> Ponto2D {
        let y = if self.reflete { -q.y } else { q.y };
        let (x, y) = (q.x * self.escala, y * self.escala);
        let (s, c) = self.angulo.sin_cos();
        p(x * c - y * s, x * s + y * c)
    }

    /// O ponto transformado.
    pub fn ponto(&self, q: Ponto2D) -> Ponto2D {
        let r = self.sem_translacao(q);
        p(r.x + self.tx, r.y + self.ty)
    }

    /// O vetor (sem a translação).
    pub fn vetor(&self, x: f64, y: f64) -> (f64, f64) {
        let r = self.sem_translacao(p(x, y));
        (r.x, r.y)
    }

    fn v3(&self, v: Vetor3D) -> Vetor3D {
        let r = self.ponto(p(v.x, v.y));
        Vetor3D::novo(r.x, r.y, v.z)
    }

    /// O ângulo de uma direção (rad) depois da transformação.
    pub fn direcao(&self, a: f64) -> f64 {
        let a = if self.reflete { -a } else { a };
        a + self.angulo
    }

    /// Os mesmos parâmetros são finitos e a escala é positiva?
    pub fn valida(&self) -> bool {
        self.escala.is_finite()
            && self.escala > 0.0
            && self.angulo.is_finite()
            && self.tx.is_finite()
            && self.ty.is_finite()
    }

    /// É a identidade (nada muda)?
    pub fn e_identidade(&self) -> bool {
        !self.reflete
            && self.escala == 1.0
            && norm_2pi(self.angulo) == 0.0
            && self.tx == 0.0
            && self.ty == 0.0
    }

    fn graus(&self, g: f64) -> f64 {
        self.direcao(g.to_radians()).to_degrees()
    }
}

fn texto(t: &mut Texto, s: &Similaridade) {
    let (antes_a, antes_b) = (t.posicao, t.ponto_alinhamento);
    t.posicao = s.v3(t.posicao);
    if t.usa_ponto_alinhamento() {
        t.ponto_alinhamento = s.v3(t.ponto_alinhamento);
    }
    t.altura *= s.escala;
    if s.reflete && s.texto_legivel {
        // Fica como era: só a posição foi para o outro lado.
        if matches!(t.alinhamento_h, 3 | 5) {
            // Texto alinhado ou ajustado: a exibição tira a rotação dos dois pontos. Espelhados,
            // eles dariam a rotação refletida (de cabeça para baixo). Os dois pontos ficam
            // centrados onde o espelho os levou, mas com o vetor de antes (só a escala muda),
            // então a direção de leitura continua a de antes (revisão do PR 38, I8).
            let meio_x = (t.posicao.x + t.ponto_alinhamento.x) / 2.0;
            let meio_y = (t.posicao.y + t.ponto_alinhamento.y) / 2.0;
            let (vx, vy) = (
                (antes_b.x - antes_a.x) * s.escala / 2.0,
                (antes_b.y - antes_a.y) * s.escala / 2.0,
            );
            t.posicao.x = meio_x - vx;
            t.posicao.y = meio_y - vy;
            t.ponto_alinhamento.x = meio_x + vx;
            t.ponto_alinhamento.y = meio_y + vy;
        }
        return;
    }
    if s.reflete {
        // Reflexão de verdade: a rotação se reflete (com o giro de 180 graus que a bandeira "de
        // trás para frente" pede) e o bit 2 do grupo 71 troca.
        t.rotacao = (s.graus(t.rotacao) - 180.0).rem_euclid(360.0);
        t.espelho ^= 2;
    } else {
        t.rotacao = (t.rotacao + s.angulo.to_degrees()).rem_euclid(360.0);
    }
}

fn borda(b: &mut BordaHachura, s: &Similaridade) {
    let pt = |q: Ponto2D| s.ponto(q);
    match b {
        BordaHachura::Linha { inicio, fim } => {
            *inicio = pt(*inicio);
            *fim = pt(*fim);
        }
        BordaHachura::Arco {
            centro,
            raio,
            angulo_inicio,
            angulo_fim,
            anti_horario,
        } => {
            *centro = pt(*centro);
            *raio *= s.escala;
            *angulo_inicio = s.graus(*angulo_inicio);
            *angulo_fim = s.graus(*angulo_fim);
            if s.reflete {
                *anti_horario = !*anti_horario;
            }
        }
        BordaHachura::Elipse {
            centro,
            eixo_maior,
            angulo_inicio,
            angulo_fim,
            anti_horario,
            ..
        } => {
            *centro = pt(*centro);
            let (x, y) = s.vetor(eixo_maior.x, eixo_maior.y);
            *eixo_maior = p(x, y);
            if s.reflete {
                // O parâmetro anda ao contrário em relação ao novo eixo maior.
                *angulo_inicio = -*angulo_inicio;
                *angulo_fim = -*angulo_fim;
                *anti_horario = !*anti_horario;
            }
        }
        BordaHachura::Spline { controle, .. } => {
            for c in controle {
                *c = pt(*c);
            }
        }
    }
}

fn vertices(v: &mut [VerticePoli], s: &Similaridade) {
    for q in v {
        let r = s.ponto(p(q.x, q.y));
        q.x = r.x;
        q.y = r.y;
        q.largura_inicio *= s.escala;
        q.largura_fim *= s.escala;
        if s.reflete {
            q.bojo = -q.bojo;
        }
    }
}

/// Os pontos da cota depois de transformada. Só a linear e a alinhada têm desenho refeito; o
/// chamador decide o que fazer com as outras.
pub fn cota(c: &mut Cota, s: &Similaridade) {
    c.ponto_definicao = s.v3(c.ponto_definicao);
    c.ponto_texto = s.v3(c.ponto_texto);
    c.ponto13 = s.v3(c.ponto13);
    c.ponto14 = s.v3(c.ponto14);
    c.ponto15 = s.v3(c.ponto15);
    c.ponto16 = s.v3(c.ponto16);
    c.medida *= s.escala;
    c.comprimento_guia *= s.escala;
    c.rotacao = (s.graus(c.rotacao)).rem_euclid(360.0);
    c.rotacao_texto = (c.rotacao_texto + s.angulo.to_degrees()).rem_euclid(360.0);
    c.desatualizada = true;
}

/// A forma transformada. `None` se a forma não se transforma (janela, definição de atributo,
/// entidade guardada) ou a inserção tem escala desigual em X e Y (explodir não resolve: viraria
/// elipse; mover, girar, escalar e espelhar a inserção, porém, só mexem na matriz dela e servem).
pub fn transformar_forma(f: &Forma2D, s: &Similaridade) -> Option<Forma2D> {
    let mut nova = f.clone();
    match &mut nova {
        Forma2D::Linha(l) => {
            l.inicio = s.v3(l.inicio);
            l.fim = s.v3(l.fim);
        }
        Forma2D::Polilinha(pl) => {
            vertices(&mut pl.vertices, s);
            pl.largura_constante *= s.escala;
        }
        Forma2D::Circulo(c) => {
            c.centro = s.v3(c.centro);
            c.raio *= s.escala;
        }
        Forma2D::Arco(a) => {
            a.centro = s.v3(a.centro);
            a.raio *= s.escala;
            if s.reflete || s.angulo != 0.0 {
                // Os ângulos voltam a `[0, 360)` (como o DXF os guarda).
                let (i, e) = (
                    s.graus(a.angulo_inicio).rem_euclid(360.0),
                    s.graus(a.angulo_fim).rem_euclid(360.0),
                );
                if s.reflete {
                    a.angulo_inicio = e;
                    a.angulo_fim = i;
                } else {
                    a.angulo_inicio = i;
                    a.angulo_fim = e;
                }
            }
        }
        Forma2D::Texto(t) => texto(t, s),
        Forma2D::TextoMultilinha(t) => {
            t.posicao = s.v3(t.posicao);
            t.altura *= s.escala;
            t.largura_caixa *= s.escala;
            if !s.reflete {
                t.rotacao = (t.rotacao + s.angulo.to_degrees()).rem_euclid(360.0);
            }
        }
        Forma2D::Ponto(q) => q.posicao = s.v3(q.posicao),
        Forma2D::Solido(q) => {
            for c in &mut q.cantos {
                *c = s.v3(*c);
            }
        }
        Forma2D::Insercao(i) => {
            i.posicao = s.v3(i.posicao);
            i.escala = Vetor3D::novo(
                i.escala.x * s.escala,
                i.escala.y * s.escala * if s.reflete { -1.0 } else { 1.0 },
                i.escala.z * s.escala,
            );
            i.rotacao = if s.reflete {
                (s.angulo.to_degrees() - i.rotacao).rem_euclid(360.0)
            } else {
                (i.rotacao + s.angulo.to_degrees()).rem_euclid(360.0)
            };
            for a in &mut i.atributos {
                texto(&mut a.texto, s);
            }
        }
        Forma2D::Hachura(h) => {
            for c in &mut h.contornos {
                vertices(&mut c.vertices, s);
                for b in &mut c.bordas {
                    borda(b, s);
                }
            }
            h.angulo = s.graus(h.angulo).rem_euclid(360.0);
            h.escala *= s.escala;
            for l in &mut h.linhas {
                l.angulo = s.graus(l.angulo).rem_euclid(360.0);
                l.base = s.ponto(l.base);
                let (x, y) = s.vetor(l.deslocamento.x, l.deslocamento.y);
                l.deslocamento = p(x, y);
                for t in &mut l.tracos {
                    *t *= s.escala;
                }
            }
            for q in &mut h.sementes {
                *q = s.ponto(*q);
            }
        }
        Forma2D::Chamada(c) => {
            for v in &mut c.vertices {
                *v = s.v3(*v);
            }
            let (x, y) = s.vetor(c.direcao_horizontal.x, c.direcao_horizontal.y);
            c.direcao_horizontal = Vetor3D::novo(x, y, c.direcao_horizontal.z);
            for d in [
                &mut c.deslocamento_do_bloco,
                &mut c.deslocamento_da_anotacao,
            ] {
                let (x, y) = s.vetor(d.x, d.y);
                *d = Vetor3D::novo(x, y, d.z);
            }
            c.altura_anotacao *= s.escala;
            c.largura_anotacao *= s.escala;
        }
        Forma2D::Cota(c) => cota(c, s),
        Forma2D::Janela(_) | Forma2D::DefinicaoAtributo(_) | Forma2D::Guardada { .. } => {
            return None;
        }
    }
    Some(nova)
}

/// A entidade (mesmo `Id`) transformada, ou `None`.
pub fn transformar_entidade(e: &Entidade2D, s: &Similaridade) -> Option<Entidade2D> {
    let forma = transformar_forma(&e.forma, s)?;
    Some(Entidade2D {
        id: e.id,
        comuns: e.comuns.clone(),
        forma,
    })
}

/// 2π, para quem precisa.
pub const VOLTA: f64 = TAU;
