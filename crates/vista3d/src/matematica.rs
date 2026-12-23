//! Vetores e matrizes à mão, em `f64`, sem dependência externa.
//!
//! Convenções: mundo em milímetros com Z para cima; matriz 4x4 em ordem **coluna-maior**
//! (`m[coluna * 4 + linha]`, a mesma do importador e do WGSL); ponto como coluna
//! (`p' = M · p`); espaço de recorte do wgpu (x e y em -1..1, profundidade em 0..1).

/// Vetor ou ponto 3D.
pub type V3 = [f64; 3];
/// Matriz 4x4 em ordem coluna-maior.
pub type Mat4 = [f64; 16];

pub const IDENTIDADE: Mat4 = [
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
];

pub fn somar(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub fn subtrair(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub fn escalar(a: V3, k: f64) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}

pub fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn cruz(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

pub fn comprimento(a: V3) -> f64 {
    dot(a, a).sqrt()
}

pub fn distancia(a: V3, b: V3) -> f64 {
    comprimento(subtrair(a, b))
}

/// Vetor de comprimento 1; o vetor nulo (ou não finito) volta como está.
pub fn normalizar(a: V3) -> V3 {
    let c = comprimento(a);
    if c > 0.0 && c.is_finite() {
        escalar(a, 1.0 / c)
    } else {
        a
    }
}

/// Interpolação linear entre dois pontos.
pub fn lerp(a: V3, b: V3, t: f64) -> V3 {
    somar(a, escalar(subtrair(b, a), t))
}

/// Produto `a · b` (aplica `b` primeiro).
pub fn multiplicar(a: &Mat4, b: &Mat4) -> Mat4 {
    let mut r = [0.0; 16];
    for col in 0..4 {
        for lin in 0..4 {
            let mut s = 0.0;
            for k in 0..4 {
                s += a[k * 4 + lin] * b[col * 4 + k];
            }
            r[col * 4 + lin] = s;
        }
    }
    r
}

/// Aplica a matriz a um ponto (w = 1), dividindo por w no final.
pub fn transformar_ponto(m: &Mat4, p: V3) -> V3 {
    let x = m[0] * p[0] + m[4] * p[1] + m[8] * p[2] + m[12];
    let y = m[1] * p[0] + m[5] * p[1] + m[9] * p[2] + m[13];
    let z = m[2] * p[0] + m[6] * p[1] + m[10] * p[2] + m[14];
    let w = m[3] * p[0] + m[7] * p[1] + m[11] * p[2] + m[15];
    if w != 1.0 && w != 0.0 {
        [x / w, y / w, z / w]
    } else {
        [x, y, z]
    }
}

/// Ponto no espaço de recorte (x, y, z, w), sem dividir por w.
pub fn recortar(m: &Mat4, p: V3) -> [f64; 4] {
    [
        m[0] * p[0] + m[4] * p[1] + m[8] * p[2] + m[12],
        m[1] * p[0] + m[5] * p[1] + m[9] * p[2] + m[13],
        m[2] * p[0] + m[6] * p[1] + m[10] * p[2] + m[14],
        m[3] * p[0] + m[7] * p[1] + m[11] * p[2] + m[15],
    ]
}

/// Aplica só a parte linear (direções).
pub fn transformar_vetor(m: &Mat4, v: V3) -> V3 {
    [
        m[0] * v[0] + m[4] * v[1] + m[8] * v[2],
        m[1] * v[0] + m[5] * v[1] + m[9] * v[2],
        m[2] * v[0] + m[6] * v[1] + m[10] * v[2],
    ]
}

/// Matriz de visão (mundo → câmera), mão direita: a câmera olha para o seu −Z.
pub fn olhar_para(olho: V3, alvo: V3, cima: V3) -> Mat4 {
    let f = normalizar(subtrair(alvo, olho));
    let mut s = cruz(f, cima);
    if comprimento(s) < 1e-12 {
        // `cima` paralelo à direção de visão: escolhe qualquer perpendicular.
        s = cruz(
            f,
            if f[2].abs() < 0.9 {
                [0.0, 0.0, 1.0]
            } else {
                [0.0, 1.0, 0.0]
            },
        );
    }
    let s = normalizar(s);
    let u = cruz(s, f);
    [
        s[0],
        u[0],
        -f[0],
        0.0,
        s[1],
        u[1],
        -f[1],
        0.0,
        s[2],
        u[2],
        -f[2],
        0.0,
        -dot(s, olho),
        -dot(u, olho),
        dot(f, olho),
        1.0,
    ]
}

/// Projeção em perspectiva (profundidade 0..1). `fov_y` em radianos.
pub fn perspectiva(fov_y: f64, aspecto: f64, perto: f64, longe: f64) -> Mat4 {
    let f = 1.0 / (fov_y / 2.0).tan();
    let mut m = [0.0; 16];
    m[0] = f / aspecto;
    m[5] = f;
    m[10] = longe / (perto - longe);
    m[11] = -1.0;
    m[14] = perto * longe / (perto - longe);
    m
}

/// Projeção paralela (profundidade 0..1). `altura` é a altura visível.
pub fn paralela(altura: f64, aspecto: f64, perto: f64, longe: f64) -> Mat4 {
    let meia_h = altura / 2.0;
    let meia_l = meia_h * aspecto;
    let mut m = [0.0; 16];
    m[0] = 1.0 / meia_l;
    m[5] = 1.0 / meia_h;
    m[10] = 1.0 / (perto - longe);
    m[14] = perto / (perto - longe);
    m[15] = 1.0;
    m
}

/// Inversa de uma matriz 4x4 geral; `None` se for singular.
pub fn inversa(m: &Mat4) -> Option<Mat4> {
    let a = m;
    let mut inv = [0.0; 16];
    inv[0] = a[5] * a[10] * a[15] - a[5] * a[11] * a[14] - a[9] * a[6] * a[15]
        + a[9] * a[7] * a[14]
        + a[13] * a[6] * a[11]
        - a[13] * a[7] * a[10];
    inv[4] = -a[4] * a[10] * a[15] + a[4] * a[11] * a[14] + a[8] * a[6] * a[15]
        - a[8] * a[7] * a[14]
        - a[12] * a[6] * a[11]
        + a[12] * a[7] * a[10];
    inv[8] = a[4] * a[9] * a[15] - a[4] * a[11] * a[13] - a[8] * a[5] * a[15]
        + a[8] * a[7] * a[13]
        + a[12] * a[5] * a[11]
        - a[12] * a[7] * a[9];
    inv[12] = -a[4] * a[9] * a[14] + a[4] * a[10] * a[13] + a[8] * a[5] * a[14]
        - a[8] * a[6] * a[13]
        - a[12] * a[5] * a[10]
        + a[12] * a[6] * a[9];
    inv[1] = -a[1] * a[10] * a[15] + a[1] * a[11] * a[14] + a[9] * a[2] * a[15]
        - a[9] * a[3] * a[14]
        - a[13] * a[2] * a[11]
        + a[13] * a[3] * a[10];
    inv[5] = a[0] * a[10] * a[15] - a[0] * a[11] * a[14] - a[8] * a[2] * a[15]
        + a[8] * a[3] * a[14]
        + a[12] * a[2] * a[11]
        - a[12] * a[3] * a[10];
    inv[9] = -a[0] * a[9] * a[15] + a[0] * a[11] * a[13] + a[8] * a[1] * a[15]
        - a[8] * a[3] * a[13]
        - a[12] * a[1] * a[11]
        + a[12] * a[3] * a[9];
    inv[13] = a[0] * a[9] * a[14] - a[0] * a[10] * a[13] - a[8] * a[1] * a[14]
        + a[8] * a[2] * a[13]
        + a[12] * a[1] * a[10]
        - a[12] * a[2] * a[9];
    inv[2] = a[1] * a[6] * a[15] - a[1] * a[7] * a[14] - a[5] * a[2] * a[15]
        + a[5] * a[3] * a[14]
        + a[13] * a[2] * a[7]
        - a[13] * a[3] * a[6];
    inv[6] = -a[0] * a[6] * a[15] + a[0] * a[7] * a[14] + a[4] * a[2] * a[15]
        - a[4] * a[3] * a[14]
        - a[12] * a[2] * a[7]
        + a[12] * a[3] * a[6];
    inv[10] = a[0] * a[5] * a[15] - a[0] * a[7] * a[13] - a[4] * a[1] * a[15]
        + a[4] * a[3] * a[13]
        + a[12] * a[1] * a[7]
        - a[12] * a[3] * a[5];
    inv[14] = -a[0] * a[5] * a[14] + a[0] * a[6] * a[13] + a[4] * a[1] * a[14]
        - a[4] * a[2] * a[13]
        - a[12] * a[1] * a[6]
        + a[12] * a[2] * a[5];
    inv[3] = -a[1] * a[6] * a[11] + a[1] * a[7] * a[10] + a[5] * a[2] * a[11]
        - a[5] * a[3] * a[10]
        - a[9] * a[2] * a[7]
        + a[9] * a[3] * a[6];
    inv[7] = a[0] * a[6] * a[11] - a[0] * a[7] * a[10] - a[4] * a[2] * a[11]
        + a[4] * a[3] * a[10]
        + a[8] * a[2] * a[7]
        - a[8] * a[3] * a[6];
    inv[11] = -a[0] * a[5] * a[11] + a[0] * a[7] * a[9] + a[4] * a[1] * a[11]
        - a[4] * a[3] * a[9]
        - a[8] * a[1] * a[7]
        + a[8] * a[3] * a[5];
    inv[15] = a[0] * a[5] * a[10] - a[0] * a[6] * a[9] - a[4] * a[1] * a[10]
        + a[4] * a[2] * a[9]
        + a[8] * a[1] * a[6]
        - a[8] * a[2] * a[5];
    let det = a[0] * inv[0] + a[1] * inv[4] + a[2] * inv[8] + a[3] * inv[12];
    if det == 0.0 || !det.is_finite() {
        return None;
    }
    for v in &mut inv {
        *v /= det;
    }
    Some(inv)
}

/// Converte para `f32` (para a GPU).
pub fn para_f32(m: &Mat4) -> [f32; 16] {
    let mut r = [0.0f32; 16];
    for (d, o) in r.iter_mut().zip(m) {
        *d = *o as f32;
    }
    r
}

/// Ponto `f64` do mundo → `f32` **relativo a uma origem** (a subtração é feita em `f64`,
/// antes de perder precisão). É assim que a cena vai para a GPU: com a origem perto da
/// câmera, o `f32` guarda só números pequenos e nada treme numa obra grande.
pub fn relativo_f32(p: V3, origem: V3) -> [f32; 3] {
    [
        (p[0] - origem[0]) as f32,
        (p[1] - origem[1]) as f32,
        (p[2] - origem[2]) as f32,
    ]
}

/// Caixa envolvente alinhada aos eixos, em `f64`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Caixa3 {
    pub min: V3,
    pub max: V3,
}

impl Caixa3 {
    /// Caixa que cabe nenhum ponto (união com qualquer ponto dá esse ponto).
    pub const VAZIA: Caixa3 = Caixa3 {
        min: [f64::INFINITY; 3],
        max: [f64::NEG_INFINITY; 3],
    };

    pub fn de_pontos(pontos: impl IntoIterator<Item = V3>) -> Caixa3 {
        let mut c = Caixa3::VAZIA;
        for p in pontos {
            c.incluir(p);
        }
        c
    }

    pub fn incluir(&mut self, p: V3) {
        for (i, c) in p.iter().enumerate() {
            self.min[i] = self.min[i].min(*c);
            self.max[i] = self.max[i].max(*c);
        }
    }

    /// A menor caixa que contém as duas. Caixa vazia não entra: a união com ela devolve a outra (incluir o canto
    /// infinito de uma caixa vazia estragaria a união).
    pub fn uniao(self, outra: Caixa3) -> Caixa3 {
        if outra.e_vazia() {
            return self;
        }
        let mut c = self;
        c.incluir(outra.min);
        c.incluir(outra.max);
        c
    }

    pub fn e_vazia(&self) -> bool {
        self.min[0] > self.max[0]
    }

    pub fn centro(&self) -> V3 {
        escalar(somar(self.min, self.max), 0.5)
    }

    /// Diagonal (comprimento do canto mínimo ao máximo).
    pub fn diagonal(&self) -> f64 {
        if self.e_vazia() {
            0.0
        } else {
            distancia(self.min, self.max)
        }
    }

    /// Os oito cantos.
    pub fn cantos(&self) -> [V3; 8] {
        let (a, b) = (self.min, self.max);
        [
            [a[0], a[1], a[2]],
            [b[0], a[1], a[2]],
            [b[0], b[1], a[2]],
            [a[0], b[1], a[2]],
            [a[0], a[1], b[2]],
            [b[0], a[1], b[2]],
            [b[0], b[1], b[2]],
            [a[0], b[1], b[2]],
        ]
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn perto(a: V3, b: V3) -> bool {
        distancia(a, b) < 1e-9
    }

    #[test]
    fn inversa_desfaz_a_matriz() {
        let m = multiplicar(
            &olhar_para([100.0, 200.0, 300.0], [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
            &IDENTIDADE,
        );
        let p = perspectiva(1.0, 1.5, 10.0, 10_000.0);
        let mp = multiplicar(&p, &m);
        let i = inversa(&mp).unwrap();
        let q = transformar_ponto(&i, transformar_ponto(&mp, [12.0, -7.0, 40.0]));
        assert!(perto(q, [12.0, -7.0, 40.0]));
    }

    #[test]
    fn matriz_singular_nao_tem_inversa() {
        assert!(inversa(&[0.0; 16]).is_none());
    }

    #[test]
    fn olhar_para_poe_o_alvo_na_frente() {
        let v = olhar_para([0.0, -1000.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        let p = transformar_ponto(&v, [0.0, 0.0, 0.0]);
        assert!(perto(p, [0.0, 0.0, -1000.0]));
        // Um ponto à direita do alvo (+X) fica à direita da câmera (+x).
        let d = transformar_ponto(&v, [50.0, 0.0, 0.0]);
        assert!(d[0] > 0.0);
        // Um ponto acima (+Z) fica acima na imagem.
        let c = transformar_ponto(&v, [0.0, 0.0, 50.0]);
        assert!(c[1] > 0.0);
    }

    #[test]
    fn perspectiva_mapeia_perto_e_longe_para_0_e_1() {
        let p = perspectiva(1.0, 1.0, 10.0, 1000.0);
        let a = transformar_ponto(&p, [0.0, 0.0, -10.0]);
        let b = transformar_ponto(&p, [0.0, 0.0, -1000.0]);
        assert!(a[2].abs() < 1e-9);
        assert!((b[2] - 1.0).abs() < 1e-9);
    }

    #[test]
    fn paralela_mapeia_perto_e_longe_para_0_e_1() {
        let p = paralela(2000.0, 2.0, 10.0, 1000.0);
        assert!(transformar_ponto(&p, [0.0, 0.0, -10.0])[2].abs() < 1e-9);
        assert!((transformar_ponto(&p, [0.0, 0.0, -1000.0])[2] - 1.0).abs() < 1e-9);
        let borda = transformar_ponto(&p, [2000.0, 1000.0, -500.0]);
        assert!((borda[0] - 1.0).abs() < 1e-9 && (borda[1] - 1.0).abs() < 1e-9);
    }

    #[test]
    fn vista_de_cima_nao_degenera() {
        let v = olhar_para([0.0, 0.0, 1000.0], [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        assert!(v.iter().all(|x| x.is_finite()));
    }

    #[test]
    fn conversao_relativa_preserva_precisao_longe_da_origem() {
        // 50 km da origem do mundo: em f32 absoluto o passo seria de ~4 mm.
        let longe = [50_000_000.0, -30_000_000.0, 1_000.0];
        let p = [longe[0] + 0.25, longe[1] - 0.5, longe[2] + 0.125];
        let direto = [p[0] as f32, p[1] as f32, p[2] as f32];
        let rel = relativo_f32(p, longe);
        assert_eq!(rel, [0.25, -0.5, 0.125]);
        // A conversão direta perde o quarto de milímetro.
        assert!((f64::from(direto[0]) - p[0]).abs() > 0.01);
    }

    #[test]
    fn caixa_uniao_e_cantos() {
        let a = Caixa3::de_pontos([[0.0, 0.0, 0.0], [1.0, 2.0, 3.0]]);
        let b = Caixa3::de_pontos([[-1.0, 5.0, 0.0]]);
        let u = a.uniao(b);
        assert_eq!(u.min, [-1.0, 0.0, 0.0]);
        assert_eq!(u.max, [1.0, 5.0, 3.0]);
        assert_eq!(u.cantos().len(), 8);
        assert!(Caixa3::VAZIA.e_vazia());
    }

    #[test]
    fn uniao_ignora_caixa_vazia() {
        // Sem a regra, a união com a caixa vazia levava o canto infinito para dentro e a caixa virava infinita.
        let a = Caixa3::de_pontos([[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]]);
        let u = a.uniao(Caixa3::VAZIA);
        assert_eq!(u.min, a.min);
        assert_eq!(u.max, a.max);
        let v = Caixa3::VAZIA.uniao(a);
        assert_eq!(v.min, a.min);
        assert_eq!(v.max, a.max);
        assert!(Caixa3::VAZIA.uniao(Caixa3::VAZIA).e_vazia());
        // Caixa de um ponto só (linha sem volume) conta.
        let p = Caixa3::de_pontos([[0.0, 0.0, 0.0]]);
        assert!(!Caixa3::VAZIA.uniao(p).e_vazia());
    }
}
