//! Geometria do canto diagonal (onda 3, motor 11): o recorte de um retângulo pelo lado de fora
//! de uma reta (a frente a 45°, a diagonal D). Ver a seção 2.2 da especificação da onda 3 e
//! [`canto`](crate::motor::canto), que usa o recorte nas peças de S e na prateleira de canto.

use modelo::{Medida, Ponto2};

/// Qual semiplano de uma reta `a → b` fica com a peça: o da esquerda de quem anda de `a` para `b`
/// (produto vetorial positivo) ou o da direita.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Semiplano {
    Esquerdo,
    Direito,
}

/// Valor com sinal de `p` em relação à reta `a → b`: positivo à esquerda, negativo à direita.
pub(crate) fn valor_da_reta(a: Ponto2, b: Ponto2, p: (f64, f64)) -> f64 {
    let (ax, ay) = (a.x.mm(), a.y.mm());
    let (bx, by) = (b.x.mm(), b.y.mm());
    (bx - ax) * (p.1 - ay) - (by - ay) * (p.0 - ax)
}

/// Se o valor com sinal `v` (ver [`valor_da_reta`]) está do lado `lado`, sobre a reta contando.
pub(crate) fn no_lado(v: f64, lado: Semiplano) -> bool {
    match lado {
        Semiplano::Esquerdo => v >= 0.0,
        Semiplano::Direito => v <= 0.0,
    }
}

/// A parte do retângulo `[x0, x1] × [y0, y1]` que fica do lado `para_fora` da reta `a → b`, em
/// pontos anti-horários (Sutherland–Hodgman com um semiplano). `None` se essa parte é vazia ou tem
/// área menor que 1 mm² (a reta não corta nada, ou só encosta).
pub(crate) fn recorte_alem_da_linha(
    ret: [Medida; 4],
    a: Ponto2,
    b: Ponto2,
    para_fora: Semiplano,
) -> Option<Vec<Ponto2>> {
    let [x0, x1, y0, y1] = ret.map(Medida::mm);
    let reta = |p: (f64, f64)| valor_da_reta(a, b, p);
    let quadrado = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)];
    let mut saida: Vec<(f64, f64)> = Vec::new();
    for i in 0..quadrado.len() {
        let p = quadrado[i];
        let q = quadrado[(i + 1) % quadrado.len()];
        let (vp, vq) = (reta(p), reta(q));
        if no_lado(vp, para_fora) {
            saida.push(p);
        }
        if no_lado(vp, para_fora) != no_lado(vq, para_fora) {
            // O ponto em que a aresta p → q cruza a reta.
            let t = vp / (vp - vq);
            saida.push((p.0 + (q.0 - p.0) * t, p.1 + (q.1 - p.1) * t));
        }
    }
    // Sem vértices repetidos (a reta que passa por um canto do retângulo repete o ponto).
    let igual = |p: (f64, f64), q: (f64, f64)| (p.0 - q.0).abs() < 1e-9 && (p.1 - q.1).abs() < 1e-9;
    let mut limpa: Vec<(f64, f64)> = Vec::new();
    for p in saida {
        if limpa.last().is_none_or(|q| !igual(*q, p)) {
            limpa.push(p);
        }
    }
    while limpa.len() > 1 && igual(limpa[0], limpa[limpa.len() - 1]) {
        limpa.pop();
    }
    let saida = limpa;
    if saida.len() < 3 {
        return None;
    }
    let area = 0.5
        * (0..saida.len())
            .map(|i| {
                let p = saida[i];
                let q = saida[(i + 1) % saida.len()];
                p.0 * q.1 - q.0 * p.1
            })
            .sum::<f64>();
    if area < 1.0 {
        return None;
    }
    saida
        .into_iter()
        .map(|(x, y)| Some(Ponto2::novo(Medida::de_mm(x)?, Medida::de_mm(y)?)))
        .collect()
}

#[cfg(test)]
mod testes {
    use super::*;

    fn mm(v: f64) -> Medida {
        Medida::de_mm(v).unwrap()
    }

    fn p(x: f64, y: f64) -> Ponto2 {
        Ponto2::novo(mm(x), mm(y))
    }

    fn ret(x0: f64, x1: f64, y0: f64, y1: f64) -> [Medida; 4] {
        [mm(x0), mm(x1), mm(y0), mm(y1)]
    }

    fn area(pontos: &[Ponto2]) -> f64 {
        0.5 * (0..pontos.len())
            .map(|i| {
                let a = pontos[i];
                let b = pontos[(i + 1) % pontos.len()];
                a.x.mm() * b.y.mm() - b.x.mm() * a.y.mm()
            })
            .sum::<f64>()
    }

    #[test]
    fn triangulo_de_fora_da_diagonal_da_base_de_s() {
        // A base de S do exemplo (x 0..322, y −340..500) cortada pela diagonal de (0, −340) a
        // (340, 0), reta y = x − 340. Do lado de fora (y ≤ x − 340) sobra o triângulo
        // (0, −340), (322, −340), (322, −18), de área 322² / 2.
        let fora = recorte_alem_da_linha(
            ret(0.0, 322.0, -340.0, 500.0),
            p(0.0, -340.0),
            p(340.0, 0.0),
            Semiplano::Direito,
        )
        .expect("há triângulo de fora");
        assert!((area(&fora) - 322.0 * 322.0 / 2.0).abs() < 1.0, "{fora:?}");
        for q in &fora {
            assert!(
                q.y.mm() <= q.x.mm() - 340.0 + 1e-6,
                "{q:?} não está do lado de fora"
            );
        }
    }

    #[test]
    fn corta_um_canto_e_separa_triangulo_e_resto() {
        // Quadrado de 100 cortado pela reta de (100, 50) a (50, 100), reta x + y = 150. O canto
        // de cima à direita é o triângulo (100, 50), (100, 100), (50, 100), de área 1250; o resto
        // do quadrado tem 10000 − 1250 = 8750.
        let canto = recorte_alem_da_linha(
            ret(0.0, 100.0, 0.0, 100.0),
            p(100.0, 50.0),
            p(50.0, 100.0),
            Semiplano::Direito,
        )
        .expect("há o canto");
        assert!((area(&canto) - 1250.0).abs() < 1.0, "área {}", area(&canto));
        let resto = recorte_alem_da_linha(
            ret(0.0, 100.0, 0.0, 100.0),
            p(100.0, 50.0),
            p(50.0, 100.0),
            Semiplano::Esquerdo,
        )
        .expect("há o resto");
        assert!((area(&resto) - 8750.0).abs() < 1.0, "área {}", area(&resto));
    }

    #[test]
    fn corta_um_trapezio_de_um_retangulo() {
        // O quadrado 0..100 cortado pela reta de (0, 40) a (100, 70). Do lado de baixo da reta
        // (valor com sinal ≤ 0) sobra o trapézio (0, 0), (100, 0), (100, 70), (0, 40), de área
        // (40 + 70) / 2 · 100 = 5500. O de cima é o triângulo (0, 40), (100, 70), (0, 100) e o
        // resto: 10000 − 5500 = 4500.
        let baixo = recorte_alem_da_linha(
            ret(0.0, 100.0, 0.0, 100.0),
            p(0.0, 40.0),
            p(100.0, 70.0),
            Semiplano::Direito,
        )
        .expect("há o trapézio");
        assert_eq!(baixo.len(), 4, "{baixo:?}");
        assert!(
            (area(&baixo) - 5500.0).abs() < 1e-6,
            "área {}",
            area(&baixo)
        );
        for q in &baixo {
            assert!(
                valor_da_reta(p(0.0, 40.0), p(100.0, 70.0), (q.x.mm(), q.y.mm())) <= 1e-6,
                "{q:?}"
            );
        }
        let cima = recorte_alem_da_linha(
            ret(0.0, 100.0, 0.0, 100.0),
            p(0.0, 40.0),
            p(100.0, 70.0),
            Semiplano::Esquerdo,
        )
        .expect("há o resto");
        assert!((area(&cima) - 4500.0).abs() < 1e-6, "área {}", area(&cima));
    }

    #[test]
    fn vazio_quando_o_retangulo_esta_todo_do_outro_lado() {
        // A reta x = −10 com o retângulo à direita dela: do lado esquerdo não sobra nada.
        assert_eq!(
            recorte_alem_da_linha(
                ret(0.0, 100.0, 0.0, 100.0),
                p(-10.0, 0.0),
                p(-10.0, 100.0),
                Semiplano::Esquerdo,
            ),
            None
        );
    }

    #[test]
    fn reta_que_nao_corta_devolve_o_retangulo_inteiro_do_lado_certo() {
        // A mesma reta: do lado direito está o retângulo inteiro.
        let todo = recorte_alem_da_linha(
            ret(0.0, 100.0, 0.0, 100.0),
            p(-10.0, 0.0),
            p(-10.0, 100.0),
            Semiplano::Direito,
        )
        .expect("o retângulo inteiro está do lado de fora");
        assert_eq!(todo.len(), 4);
        assert!((area(&todo) - 10000.0).abs() < 1.0);
    }

    #[test]
    fn faixa_de_menos_de_um_mm_quadrado_e_none() {
        // A reta vai de (0; 0,1) a (10; 0) e o retângulo é 10 × 10: do lado de baixo sobra uma
        // faixa de área 0,5 mm², abaixo do mínimo.
        assert_eq!(
            recorte_alem_da_linha(
                ret(0.0, 10.0, 0.0, 10.0),
                p(0.0, 0.1),
                p(10.0, 0.0),
                Semiplano::Direito,
            ),
            None
        );
    }
}
