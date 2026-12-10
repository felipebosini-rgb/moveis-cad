//! Primitivas do desenho 3D das ferragens: cilindro, caixa e barra, em triângulos de `f64` (mm).
//!
//! Funções puras, sem dependência nova: vetores são `[f64; 3]` e triângulos são
//! `[[f64; 3]; 3]`. Os triângulos saem com a face para **fora** do sólido (o enrolamento é
//! corrigido pelo centro do sólido), para a iluminação da vista ficar certa.

/// Vetor ou ponto em mm.
pub type Vetor = [f64; 3];

/// Triângulo em mm.
pub type Triangulo = [Vetor; 3];

/// Segmentos padrão do cilindro das ferragens (um polígono de 12 lados já parece redondo na
/// tela e custa pouco em triângulos).
pub const SEGMENTOS: usize = 12;

/// Segmentos do cilindro no detalhe simplificado (a maquete): metade dos completos.
pub const SEGMENTOS_SIMPLIFICADOS: usize = 6;

/// Abaixo disto um vetor é tratado como nulo (sem direção).
const NULO: f64 = 1e-9;

pub fn soma(a: Vetor, b: Vetor) -> Vetor {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub fn subtrai(a: Vetor, b: Vetor) -> Vetor {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub fn escala(a: Vetor, k: f64) -> Vetor {
    [a[0] * k, a[1] * k, a[2] * k]
}

pub fn produto(a: Vetor, b: Vetor) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn cruz(a: Vetor, b: Vetor) -> Vetor {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

pub fn norma(a: Vetor) -> f64 {
    produto(a, a).sqrt()
}

/// O vetor de comprimento 1 na mesma direção, ou `None` se o vetor é nulo ou não finito.
pub fn unitario(a: Vetor) -> Option<Vetor> {
    let n = norma(a);
    (n.is_finite() && n > NULO).then(|| escala(a, 1.0 / n))
}

/// Dois vetores unitários perpendiculares entre si e a `eixo` (que deve ser unitário).
pub fn perpendiculares(eixo: Vetor) -> (Vetor, Vetor) {
    // O eixo do mundo menos alinhado com `eixo` serve de ajuda: nunca é paralelo a ele.
    let ajuda = if eixo[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let a = unitario(subtrai(ajuda, escala(eixo, produto(ajuda, eixo)))).unwrap_or([0.0, 0.0, 1.0]);
    (a, cruz(eixo, a))
}

/// Vira os triângulos que apontam para dentro do sólido (cujo centro é `centro`). Vale para
/// sólidos convexos, que são os únicos que este módulo desenha.
fn orientar_para_fora(tris: Vec<Triangulo>, centro: Vetor) -> Vec<Triangulo> {
    tris.into_iter()
        .map(|[a, b, c]| {
            let normal = cruz(subtrai(b, a), subtrai(c, a));
            let meio = escala(soma(soma(a, b), c), 1.0 / 3.0);
            if produto(normal, subtrai(meio, centro)) < 0.0 {
                [a, c, b]
            } else {
                [a, b, c]
            }
        })
        .collect()
}

/// Cilindro com a base (centro) em `centro_base`, saindo na direção de `eixo` por
/// `comprimento`, com tampas. Com `segmentos` lados (mínimo 3) são `4 × segmentos` triângulos: dois na lateral e um em cada tampa.
/// Raio, comprimento ou eixo inválidos dão lista vazia (quem chama decide o aviso).
pub fn cilindro(
    centro_base: Vetor,
    eixo: Vetor,
    raio: f64,
    comprimento: f64,
    segmentos: usize,
) -> Vec<Triangulo> {
    let valido = raio.is_finite() && raio > 0.0 && comprimento.is_finite() && comprimento > 0.0;
    if !valido || segmentos < 3 {
        return Vec::new();
    }
    let Some(e) = unitario(eixo) else {
        return Vec::new();
    };
    let (a, b) = perpendiculares(e);
    let topo = soma(centro_base, escala(e, comprimento));
    let anel = |centro: Vetor, i: usize| {
        let angulo = std::f64::consts::TAU * i as f64 / segmentos as f64;
        let radial = soma(escala(a, angulo.cos()), escala(b, angulo.sin()));
        soma(centro, escala(radial, raio))
    };
    let mut tris = Vec::with_capacity(4 * segmentos);
    for i in 0..segmentos {
        let j = (i + 1) % segmentos;
        let (b0, b1) = (anel(centro_base, i), anel(centro_base, j));
        let (t0, t1) = (anel(topo, i), anel(topo, j));
        tris.push([b0, b1, t1]);
        tris.push([b0, t1, t0]);
        tris.push([centro_base, b1, b0]);
        tris.push([topo, t0, t1]);
    }
    orientar_para_fora(tris, soma(centro_base, escala(e, comprimento / 2.0)))
}

/// Caixa com o canto `origem` e as arestas `dims = [du, dv, dw]` nas direções de `eixo_u`,
/// `eixo_v` e `eixo_w` (unitários e perpendiculares entre si). 12 triângulos; dimensão zero ou
/// negativa dá lista vazia.
pub fn caixa_orientada(
    origem: Vetor,
    eixo_u: Vetor,
    eixo_v: Vetor,
    eixo_w: Vetor,
    dims: [f64; 3],
) -> Vec<Triangulo> {
    if !dims.iter().all(|d| d.is_finite() && *d > 0.0) {
        return Vec::new();
    }
    let [du, dv, dw] = dims;
    // Canto `idx = i + 2j + 4k`: `i`, `j`, `k` são 0 ou 1 nos eixos u, v e w.
    let canto = |idx: usize| {
        let (i, j, k) = (
            (idx & 1) as f64,
            ((idx >> 1) & 1) as f64,
            ((idx >> 2) & 1) as f64,
        );
        soma(
            origem,
            soma(
                escala(eixo_u, du * i),
                soma(escala(eixo_v, dv * j), escala(eixo_w, dw * k)),
            ),
        )
    };
    let c: [Vetor; 8] = std::array::from_fn(canto);
    // Os quatro cantos de cada face, em ciclo.
    const FACES: [[usize; 4]; 6] = [
        [0, 2, 6, 4],
        [1, 3, 7, 5],
        [0, 1, 5, 4],
        [2, 3, 7, 6],
        [0, 1, 3, 2],
        [4, 5, 7, 6],
    ];
    let mut tris = Vec::with_capacity(12);
    for q in FACES {
        tris.push([c[q[0]], c[q[1]], c[q[2]]]);
        tris.push([c[q[0]], c[q[2]], c[q[3]]]);
    }
    let centro = soma(
        origem,
        soma(
            escala(eixo_u, du / 2.0),
            soma(escala(eixo_v, dv / 2.0), escala(eixo_w, dw / 2.0)),
        ),
    );
    orientar_para_fora(tris, centro)
}

/// Caixa alinhada aos eixos do sistema em que estão os pontos, de `min` a `max`.
pub fn caixa_entre(min: Vetor, max: Vetor) -> Vec<Triangulo> {
    caixa_orientada(
        min,
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
        subtrai(max, min),
    )
}

/// Barra retangular entre os pontos `p0` e `p1`: começa em `p0` e termina em `p1`, com
/// `largura` no lado e `altura` para cima. "Para cima" é a direção de `referencia_up`
/// projetada no plano perpendicular à barra; se a barra for paralela a ela, usa-se outra
/// perpendicular. Pontos iguais (barra sem comprimento) dão lista vazia.
pub fn barra(
    p0: Vetor,
    p1: Vetor,
    largura: f64,
    altura: f64,
    referencia_up: Vetor,
) -> Vec<Triangulo> {
    let vetor = subtrai(p1, p0);
    let comprimento = norma(vetor);
    let Some(eixo) = unitario(vetor) else {
        return Vec::new();
    };
    let up = unitario(subtrai(
        referencia_up,
        escala(eixo, produto(referencia_up, eixo)),
    ))
    .unwrap_or_else(|| perpendiculares(eixo).0);
    let lado = cruz(eixo, up);
    let origem = subtrai(
        subtrai(p0, escala(lado, largura / 2.0)),
        escala(up, altura / 2.0),
    );
    caixa_orientada(origem, eixo, lado, up, [comprimento, largura, altura])
}

#[cfg(test)]
mod testes {
    use super::*;

    fn caixa_envolvente(tris: &[Triangulo]) -> (Vetor, Vetor) {
        let mut min = [f64::INFINITY; 3];
        let mut max = [f64::NEG_INFINITY; 3];
        for p in tris.iter().flatten() {
            for k in 0..3 {
                min[k] = min[k].min(p[k]);
                max[k] = max[k].max(p[k]);
            }
        }
        (min, max)
    }

    fn perto(a: Vetor, b: Vetor) -> bool {
        (0..3).all(|k| (a[k] - b[k]).abs() < 1e-9)
    }

    #[test]
    fn cilindro_tem_quatro_triangulos_por_segmento_e_caixa_certa() {
        let tris = cilindro([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 5.0, 10.0, SEGMENTOS);
        assert_eq!(tris.len(), 4 * SEGMENTOS);
        assert!(tris.iter().flatten().flatten().all(|v| v.is_finite()));
        let (min, max) = caixa_envolvente(&tris);
        assert!((min[0] + 5.0).abs() < 1e-9 && (max[0] - 5.0).abs() < 1e-9);
        assert!((min[1] + 5.0).abs() < 1e-9 && (max[1] - 5.0).abs() < 1e-9);
        assert!(min[2].abs() < 1e-9 && (max[2] - 10.0).abs() < 1e-9);
    }

    #[test]
    fn cilindro_na_direcao_qualquer_e_invalido_vazio() {
        let tris = cilindro([10.0, 0.0, 0.0], [1.0, 0.0, 0.0], 2.0, 4.0, 12);
        let (min, max) = caixa_envolvente(&tris);
        assert!((min[0] - 10.0).abs() < 1e-9 && (max[0] - 14.0).abs() < 1e-9);
        assert!(cilindro([0.0; 3], [0.0, 0.0, 1.0], 0.0, 4.0, 12).is_empty());
        assert!(cilindro([0.0; 3], [0.0, 0.0, 1.0], 2.0, -4.0, 12).is_empty());
        assert!(cilindro([0.0; 3], [0.0, 0.0, 0.0], 2.0, 4.0, 12).is_empty());
        assert!(cilindro([0.0; 3], [0.0, 0.0, 1.0], f64::NAN, 4.0, 12).is_empty());
        assert!(cilindro([0.0; 3], [0.0, 0.0, 1.0], 2.0, 4.0, 2).is_empty());
    }

    #[test]
    fn caixa_tem_doze_triangulos_e_envolve_as_dimensoes() {
        let tris = caixa_orientada(
            [1.0, 2.0, 3.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [4.0, 5.0, 6.0],
        );
        assert_eq!(tris.len(), 12);
        let (min, max) = caixa_envolvente(&tris);
        assert!(perto(min, [1.0, 2.0, 3.0]));
        assert!(perto(max, [5.0, 7.0, 9.0]));
        assert!(
            caixa_orientada(
                [0.0; 3],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [0.0, 0.0, 1.0],
                [1.0, 0.0, 0.0]
            )
            .is_empty()
        );
    }

    #[test]
    fn caixa_tem_faces_para_fora() {
        let tris = caixa_entre([0.0; 3], [2.0, 4.0, 6.0]);
        let centro = [1.0, 2.0, 3.0];
        for [a, b, c] in &tris {
            let normal = cruz(subtrai(*b, *a), subtrai(*c, *a));
            let meio = escala(soma(soma(*a, *b), *c), 1.0 / 3.0);
            assert!(produto(normal, subtrai(meio, centro)) > 0.0);
        }
    }

    #[test]
    fn barra_vai_de_um_ponto_ao_outro_com_a_secao_pedida() {
        let tris = barra(
            [0.0, 0.0, 0.0],
            [100.0, 0.0, 0.0],
            15.0,
            10.0,
            [0.0, 0.0, 1.0],
        );
        assert_eq!(tris.len(), 12);
        let (min, max) = caixa_envolvente(&tris);
        assert!(perto(min, [0.0, -7.5, -5.0]), "{min:?}");
        assert!(perto(max, [100.0, 7.5, 5.0]), "{max:?}");
    }

    #[test]
    fn barra_com_referencia_paralela_e_sem_comprimento() {
        // A referência para cima é a própria barra: o desenho ainda sai, com outra perpendicular.
        let tris = barra([0.0; 3], [0.0, 0.0, 50.0], 4.0, 4.0, [0.0, 0.0, 1.0]);
        assert_eq!(tris.len(), 12);
        assert!(tris.iter().flatten().flatten().all(|v| v.is_finite()));
        assert!(barra([1.0; 3], [1.0; 3], 4.0, 4.0, [0.0, 0.0, 1.0]).is_empty());
    }

    #[test]
    fn vetores_basicos() {
        assert!(unitario([0.0; 3]).is_none());
        assert!(unitario([f64::NAN, 0.0, 0.0]).is_none());
        let (a, b) = perpendiculares([0.0, 1.0, 0.0]);
        assert!(produto(a, [0.0, 1.0, 0.0]).abs() < 1e-12);
        assert!(produto(a, b).abs() < 1e-12);
        assert!((norma(a) - 1.0).abs() < 1e-12 && (norma(b) - 1.0).abs() < 1e-12);
    }
}
