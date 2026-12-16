//! Contorno cortado: a interseção do plano de corte com os triângulos da cena (mm). É a linha que o corte
//! deixa no papel, em destaque. Feito aqui, nosso: o `hidden` do SketchCraft só desenha o que se vê.

use crate::plano::{Plano, V3};

/// Os segmentos em que o plano corta os triângulos (mm). Um triângulo que cruza o plano dá um segmento; os que
/// não cruzam não dão nada. Um vértice exatamente no plano conta como do lado que fica, e a aresta que o toca
/// gera o ponto no próprio vértice.
pub fn segmentos_do_corte(triangulos: &[[V3; 3]], plano: &Plano) -> Vec<(V3, V3)> {
    let mut saida = Vec::new();
    for tri in triangulos {
        let d = tri.map(|p| plano.distancia(p));
        let mut pontos: Vec<V3> = Vec::with_capacity(2);
        for k in 0..3 {
            let (a, b) = (k, (k + 1) % 3);
            // Dos dois lados (ou o vértice a no plano): há cruzamento. O denominador nunca é zero aqui.
            if (d[a] >= 0.0) != (d[b] >= 0.0) {
                let f = d[a] / (d[a] - d[b]);
                let (pa, pb) = (tri[a], tri[b]);
                pontos.push([
                    pa[0] + (pb[0] - pa[0]) * f,
                    pa[1] + (pb[1] - pa[1]) * f,
                    pa[2] + (pb[2] - pa[2]) * f,
                ]);
            }
        }
        // Um triângulo que cruza o plano tem exatamente dois cruzamentos (o número de trocas de lado é par).
        if let [p, q] = pontos[..] {
            saida.push((p, q));
        }
    }
    saida
}
