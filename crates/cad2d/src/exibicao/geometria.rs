//! Geometria pequena da exibição: matriz afim 2D, ângulos, polígonos e o passo dos arcos.

use modelo::{Ponto2D, Vetor3D};

/// Transformação afim 2D: `X' = A X + B Y + E` e `Y' = C X + D Y + F`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Matriz2D {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub e: f64,
    pub f: f64,
}

impl Matriz2D {
    pub const IDENTIDADE: Matriz2D = Matriz2D {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        e: 0.0,
        f: 0.0,
    };

    /// O ponto transformado.
    pub fn aplicar(&self, p: Ponto2D) -> Ponto2D {
        Ponto2D::novo(
            self.a * p.x + self.b * p.y + self.e,
            self.c * p.x + self.d * p.y + self.f,
        )
    }

    /// Só a parte linear (para vetores).
    pub fn vetor(&self, x: f64, y: f64) -> Ponto2D {
        Ponto2D::novo(self.a * x + self.b * y, self.c * x + self.d * y)
    }

    pub fn determinante(&self) -> f64 {
        self.a * self.d - self.b * self.c
    }

    /// Primeiro `filho`, depois `self` (o pai): `P -> pai(filho(P))`.
    pub fn compor(&self, filho: &Matriz2D) -> Matriz2D {
        Matriz2D {
            a: self.a * filho.a + self.b * filho.c,
            b: self.a * filho.b + self.b * filho.d,
            c: self.c * filho.a + self.d * filho.c,
            d: self.c * filho.b + self.d * filho.d,
            e: self.a * filho.e + self.b * filho.f + self.e,
            f: self.c * filho.e + self.d * filho.f + self.f,
        }
    }

    /// Matriz da inserção de bloco: `P' = posição + giro(rotação) . escala . (P - base)`.
    pub fn da_insercao(base: Vetor3D, posicao: Vetor3D, escala: Vetor3D, rotacao: f64) -> Matriz2D {
        let (si, co) = rotacao.to_radians().sin_cos();
        let a = co * escala.x;
        let b = -si * escala.y;
        let c = si * escala.x;
        let d = co * escala.y;
        Matriz2D {
            a,
            b,
            c,
            d,
            e: posicao.x - (a * base.x + b * base.y),
            f: posicao.y - (c * base.x + d * base.y),
        }
    }

    /// Escala (comprimento da imagem do eixo X) e se a matriz é uma semelhança (mesma escala nos
    /// dois eixos e eixos perpendiculares, com ou sem espelho): só nesse caso um arco continua
    /// sendo um arco.
    pub fn escala_e_semelhanca(&self) -> (f64, bool) {
        let escala = self.a.hypot(self.c);
        let semelhante = (self.b.hypot(self.d) - escala).abs() <= 1e-9 * escala.max(1.0)
            && (self.a * self.b + self.c * self.d).abs() <= 1e-9 * (escala * escala).max(1.0);
        (escala, semelhante)
    }

    /// Todos os seis números são finitos?
    pub fn finita(&self) -> bool {
        [self.a, self.b, self.c, self.d, self.e, self.f]
            .iter()
            .all(|v| v.is_finite())
    }
}

/// O ângulo em graus levado para `[0, 360)`.
pub fn normalizar(graus: f64) -> f64 {
    let r = graus - 360.0 * (graus / 360.0).floor();
    if r >= 360.0 - 1e-12 { 0.0 } else { r }
}

/// O ponto está dentro do polígono (regra par-ímpar)?
pub fn ponto_no_poligono(q: Ponto2D, pol: &[Ponto2D]) -> bool {
    let mut dentro = false;
    let Some(mut j) = pol.len().checked_sub(1) else {
        return false;
    };
    for i in 0..pol.len() {
        let (pi, pj) = (pol[i], pol[j]);
        if (pi.y > q.y) != (pj.y > q.y) && q.x < pj.x + (pi.x - pj.x) * (q.y - pj.y) / (pi.y - pj.y)
        {
            dentro = !dentro;
        }
        j = i;
    }
    dentro
}

/// Menor passo angular (radianos) e maior que o arco aceita: de 0,1 grau a 45 graus.
const PASSO_MINIMO: f64 = 0.1 * std::f64::consts::PI / 180.0;
const PASSO_MAXIMO: f64 = std::f64::consts::FRAC_PI_4;
/// Número máximo de lados de um arco ou círculo (guarda contra tolerância minúscula).
pub const MAXIMO_DE_LADOS: usize = 4096;

/// Número de lados de um arco de raio `raio` e varredura `varre` (radianos) para que a corda
/// não se afaste do arco mais que `tolerancia` (a flecha): o ângulo de cada lado é
/// `2 acos(1 - tol / r)`, entre 0,1 e 45 graus. Pelo menos 1, no máximo [`MAXIMO_DE_LADOS`].
pub fn lados_do_arco(raio: f64, varre: f64, tolerancia: f64) -> usize {
    let varre = varre.abs();
    if !(varre > 0.0) || !varre.is_finite() {
        return 1;
    }
    let passo = if raio > 0.0 && raio.is_finite() && tolerancia > 0.0 && tolerancia.is_finite() {
        (2.0 * (1.0 - (tolerancia / raio).min(1.0)).acos()).clamp(PASSO_MINIMO, PASSO_MAXIMO)
    } else {
        PASSO_MAXIMO
    };
    ((varre / passo).ceil() as usize).clamp(1, MAXIMO_DE_LADOS)
}

/// Lados por volta que um arco nunca perde ao ser simplificado por falta de orçamento de pontos
/// (22,5 graus por lado): abaixo disso o arco deixa de parecer arco.
pub const LADOS_MINIMOS_POR_VOLTA: usize = 16;

/// Menor número de lados de um arco de varredura `varre` (radianos) na simplificação por
/// orçamento: [`LADOS_MINIMOS_POR_VOLTA`] por volta, pelo menos 2.
pub fn lados_minimos(varre: f64) -> usize {
    let varre = varre.abs();
    if !varre.is_finite() {
        return 2;
    }
    let por_lado = std::f64::consts::TAU / LADOS_MINIMOS_POR_VOLTA as f64;
    (((varre / por_lado).ceil()) as usize).clamp(2, LADOS_MINIMOS_POR_VOLTA)
}

/// Orçamento de pontos de uma entidade (um contorno de hachura, uma polilinha larga, o contorno
/// de uma janela): reparte o que resta igualmente entre os arcos que faltam, de modo que o arco
/// só perde lados quando o total não cabe. Nunca baixa de `minimo` lados por arco; se nem o mínimo
/// cabe, devolve `None` e o resto da entidade é descartado (a quem chama cabe avisar).
#[derive(Clone, Debug)]
pub(crate) struct OrcamentoDeLados {
    restante: usize,
    arcos: usize,
    /// Algum arco ficou com menos lados que o ideal.
    pub reduzido: bool,
    /// Faltou orçamento até para o mínimo: o resto da entidade foi descartado.
    pub esgotado: bool,
}

impl OrcamentoDeLados {
    /// `pontos`: o orçamento; `arcos`: quantos arcos ainda vão pedir lados.
    pub fn novo(pontos: usize, arcos: usize) -> Self {
        OrcamentoDeLados {
            restante: pontos,
            arcos,
            reduzido: false,
            esgotado: false,
        }
    }

    /// Pede os lados de um arco que idealmente teria `ideal`, cada lado custando `custo` pontos.
    pub fn pedir(&mut self, ideal: usize, minimo: usize, custo: usize) -> Option<usize> {
        let custo = custo.max(1);
        let parte = self.restante / self.arcos.max(1) / custo;
        let n = ideal.min(parte.max(minimo)).max(1);
        self.arcos = self.arcos.saturating_sub(1);
        if n.saturating_mul(custo) > self.restante {
            self.esgotado = true;
            return None;
        }
        if n < ideal {
            self.reduzido = true;
        }
        self.restante -= n * custo;
        Some(n)
    }
}

/// Fator que leva a unidade do desenho (`$INSUNITS`) para mm. Sem unidade (0) vale mm.
pub fn mm_por_unidade(unidade: i32) -> f64 {
    match unidade {
        1 => 25.4,
        2 => 304.8,
        3 => 1_609_344.0,
        5 => 10.0,
        6 => 1000.0,
        7 => 1_000_000.0,
        _ => 1.0,
    }
}

/// Caixa de uma lista de pontos: `(min, max)`; `None` se vazia.
pub fn caixa_dos_pontos(pontos: &[Ponto2D]) -> Option<(Ponto2D, Ponto2D)> {
    let primeiro = *pontos.first()?;
    let (mut min, mut max) = (primeiro, primeiro);
    for p in &pontos[1..] {
        min.x = min.x.min(p.x);
        min.y = min.y.min(p.y);
        max.x = max.x.max(p.x);
        max.y = max.y.max(p.y);
    }
    Some((min, max))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn composicao_aplica_o_filho_primeiro() {
        let pai = Matriz2D::da_insercao(
            Vetor3D::default(),
            Vetor3D::novo(10.0, 0.0, 0.0),
            Vetor3D::novo(1.0, 1.0, 1.0),
            90.0,
        );
        let filho = Matriz2D::da_insercao(
            Vetor3D::default(),
            Vetor3D::novo(1.0, 0.0, 0.0),
            Vetor3D::novo(2.0, 2.0, 2.0),
            0.0,
        );
        // (1, 0) -> filho: (1 + 2, 0) = (3, 0) -> pai: gira 90 graus e soma 10: (10, 3).
        let p = pai.compor(&filho).aplicar(Ponto2D::novo(1.0, 0.0));
        assert!(
            (p.x - 10.0).abs() < 1e-12 && (p.y - 3.0).abs() < 1e-12,
            "{p:?}"
        );
    }

    #[test]
    fn lados_pela_tolerancia() {
        // Raio 65 mm, flecha 0,01 mm: lados de 2 graus, 180 no círculo.
        let n = lados_do_arco(65.0, std::f64::consts::TAU, 0.01);
        assert!((170..=190).contains(&n), "{n}");
        // A corda não se afasta mais que a tolerância.
        let passo = std::f64::consts::TAU / n as f64;
        assert!(65.0 * (1.0 - (passo / 2.0).cos()) <= 0.01 + 1e-12);
        // Raio menor que a tolerância: o mínimo é 8 lados por volta.
        assert_eq!(lados_do_arco(0.001, std::f64::consts::TAU, 0.01), 8);
        // Tolerância absurda para em 0,1 grau por lado (3600 por volta); entrada ruim não dá zero.
        assert_eq!(lados_do_arco(1e9, std::f64::consts::TAU, 1e-30), 3600);
        assert_eq!(lados_do_arco(f64::NAN, 1.0, f64::NAN), 2);
        assert_eq!(lados_do_arco(1.0, f64::NAN, 0.01), 1);
    }

    #[test]
    fn orcamento_reparte_e_respeita_o_minimo() {
        // Cabe: cada arco fica com o ideal.
        let mut o = OrcamentoDeLados::novo(20_000, 3);
        assert_eq!(o.pedir(3600, 16, 1), Some(3600));
        assert!(!o.reduzido);
        // Não cabe: o arco perde lados, nunca abaixo do mínimo, e o total não passa do orçamento.
        let mut o = OrcamentoDeLados::novo(1_000, 10);
        let mut total = 0;
        for _ in 0..10 {
            let n = o.pedir(3600, 16, 1).unwrap_or(0);
            assert!((16..=100).contains(&n), "{n}");
            total += n;
        }
        assert!(total <= 1_000 && o.reduzido && !o.esgotado, "{total}");
        // Nem o mínimo cabe: devolve None e marca.
        let mut o = OrcamentoDeLados::novo(20, 5);
        assert_eq!(o.pedir(3600, 16, 1), Some(16));
        assert_eq!(o.pedir(3600, 16, 1), None);
        assert!(o.esgotado);
        // Custo por lado (anel de polilinha larga: 2 pontos por lado).
        let mut o = OrcamentoDeLados::novo(100, 1);
        assert_eq!(o.pedir(3600, 16, 2), Some(50));
        assert_eq!(
            lados_minimos(std::f64::consts::TAU),
            LADOS_MINIMOS_POR_VOLTA
        );
        assert_eq!(lados_minimos(f64::NAN), 2);
        assert_eq!(lados_minimos(0.0), 2);
    }

    #[test]
    fn ponto_dentro_do_quadrado() {
        let q = [
            Ponto2D::novo(0.0, 0.0),
            Ponto2D::novo(10.0, 0.0),
            Ponto2D::novo(10.0, 10.0),
            Ponto2D::novo(0.0, 10.0),
        ];
        assert!(ponto_no_poligono(Ponto2D::novo(5.0, 5.0), &q));
        assert!(!ponto_no_poligono(Ponto2D::novo(15.0, 5.0), &q));
        assert!(!ponto_no_poligono(Ponto2D::novo(1.0, 1.0), &[]));
    }
}
