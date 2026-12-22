//! Construtor de malhas: peças nomeadas, cada uma com um material, feitas de sólidos convexos
//! (caixas, troncos de pirâmide, cilindros de polígono). Tudo em mm, Z para cima.

pub(crate) type P3 = [f64; 3];

/// Material de uma peça. O acabamento (inox, branco ou preto) é o da receita; os outros são fixos.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mat {
    /// A cor do corpo, conforme o acabamento da receita.
    Acabamento,
    /// Metal de puxadores, bocas e grelhas de aço.
    Inox,
    /// Vidro escuro de portas, mesas e zonas.
    Vidro,
    /// Vidro claro do box de banho (PR 7): deixa ver o que há atrás. O escuro não serve para ele.
    VidroClaro,
    /// Ferro das grelhas e dos queimadores.
    Ferro,
    /// Borracha dos pés.
    Borracha,
    /// Painel de comando e partes escuras.
    Painel,
}

/// Uma peça da malha: nome (vai para o nó e a malha do GLB), material e triângulos.
pub(crate) struct Peca {
    pub nome: &'static str,
    pub mat: Mat,
    pub tris: Vec<[P3; 3]>,
}

/// O desenho inteiro de um objeto: as peças na ordem em que foram criadas (a ordem define o GLB).
#[derive(Default)]
pub(crate) struct Desenho {
    pub pecas: Vec<Peca>,
}

/// Intervalo `[min, max]` de um eixo.
pub(crate) type Faixa = (f64, f64);

impl Desenho {
    /// Cria uma peça nova e devolve o índice dela.
    pub fn peca(&mut self, nome: &'static str, mat: Mat) -> usize {
        self.pecas.push(Peca {
            nome,
            mat,
            tris: Vec::new(),
        });
        self.pecas.len() - 1
    }

    /// Caixa alinhada aos eixos, com as seis faces para fora.
    pub fn caixa(&mut self, peca: usize, x: Faixa, y: Faixa, z: Faixa) {
        let (x0, x1) = x;
        let (y0, y1) = y;
        let (z0, z1) = z;
        let c = [(x0 + x1) / 2.0, (y0 + y1) / 2.0, (z0 + z1) / 2.0];
        let p = |i: usize| -> P3 {
            [
                if i & 1 == 0 { x0 } else { x1 },
                if i & 2 == 0 { y0 } else { y1 },
                if i & 4 == 0 { z0 } else { z1 },
            ]
        };
        // Faces do cubo de vértices 0..8 (bit 0: x, bit 1: y, bit 2: z).
        let faces: [[usize; 4]; 6] = [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ];
        for f in faces {
            let pts = [p(f[0]), p(f[1]), p(f[2]), p(f[3])];
            self.poligono(peca, &pts, c);
        }
    }

    /// Tronco de pirâmide de base retangular: `base` e `topo` são as faixas de X e Y no fundo e no
    /// topo, e `z` a altura (fundo e topo). Faces planas, para fora.
    pub fn tronco(&mut self, peca: usize, base: (Faixa, Faixa), topo: (Faixa, Faixa), z: Faixa) {
        let ((bx0, bx1), (by0, by1)) = base;
        let ((tx0, tx1), (ty0, ty1)) = topo;
        let (z0, z1) = z;
        let fundo = [
            [bx0, by0, z0],
            [bx1, by0, z0],
            [bx1, by1, z0],
            [bx0, by1, z0],
        ];
        let topo_pts = [
            [tx0, ty0, z1],
            [tx1, ty0, z1],
            [tx1, ty1, z1],
            [tx0, ty1, z1],
        ];
        let mut todos: Vec<P3> = Vec::with_capacity(8);
        todos.extend(fundo);
        todos.extend(topo_pts);
        let c = media(&todos);
        let faces: [[P3; 4]; 6] = [
            fundo,
            topo_pts,
            [fundo[0], fundo[1], topo_pts[1], topo_pts[0]],
            [fundo[1], fundo[2], topo_pts[2], topo_pts[1]],
            [fundo[2], fundo[3], topo_pts[3], topo_pts[2]],
            [fundo[3], fundo[0], topo_pts[0], topo_pts[3]],
        ];
        for f in faces {
            self.poligono(peca, &f, c);
        }
    }

    /// Cilindro de polígono regular de `lados` lados. O eixo é `eixo` (0 = X, 1 = Y, 2 = Z); `centro`
    /// é o centro da base; o cilindro vai de `centro[eixo]` até `centro[eixo] + comprimento`.
    pub fn cilindro(
        &mut self,
        peca: usize,
        eixo: usize,
        centro: P3,
        raio: f64,
        comprimento: f64,
        lados: usize,
    ) {
        let (u, v) = match eixo {
            0 => (1, 2),
            1 => (0, 2),
            _ => (0, 1),
        };
        let ponto = |t: f64, k: usize| -> P3 {
            let ang = std::f64::consts::TAU * (k as f64) / (lados as f64);
            let mut p = centro;
            p[eixo] += t;
            p[u] += raio * ang.cos();
            p[v] += raio * ang.sin();
            p
        };
        let mut c = centro;
        c[eixo] += comprimento / 2.0;
        let fundo: Vec<P3> = (0..lados).map(|k| ponto(0.0, k)).collect();
        let topo: Vec<P3> = (0..lados).map(|k| ponto(comprimento, k)).collect();
        self.poligono(peca, &fundo, c);
        self.poligono(peca, &topo, c);
        for k in 0..lados {
            let k2 = (k + 1) % lados;
            let quad = [fundo[k], fundo[k2], topo[k2], topo[k]];
            self.poligono(peca, &quad, c);
        }
    }

    /// Prisma reto: o perfil convexo `perfil` (pares (y, z), em mm, no plano YZ) extrudado de `x.0`
    /// a `x.1`. Serve de cunha (perfil triangular) e de frente curva (perfil de muitos pontos).
    pub fn prisma_x(&mut self, peca: usize, x: Faixa, perfil: &[(f64, f64)]) {
        let (x0, x1) = x;
        let n = perfil.len();
        let fundo: Vec<P3> = perfil.iter().map(|&(y, z)| [x0, y, z]).collect();
        let topo: Vec<P3> = perfil.iter().map(|&(y, z)| [x1, y, z]).collect();
        let mut todos: Vec<P3> = Vec::with_capacity(2 * n);
        todos.extend(fundo.iter().copied());
        todos.extend(topo.iter().copied());
        let c = media(&todos);
        self.poligono(peca, &fundo, c);
        self.poligono(peca, &topo, c);
        for i in 0..n {
            let j = (i + 1) % n;
            let lado = [fundo[i], fundo[j], topo[j], topo[i]];
            self.poligono(peca, &lado, c);
        }
    }

    /// Prisma reto de um polígono convexo (no plano XY, de `z.0` a `z.1`): fundo, tampa e uma face
    /// por lado. É um sólido fechado; por isso discos e fundos redondos são prismas, não cunhas (cunhas
    /// com o mesmo eixo central teriam a aresta do eixo compartilhada por todas).
    pub fn prisma(&mut self, peca: usize, perfil: &[[f64; 2]], z: Faixa) {
        let (z0, z1) = z;
        let base: Vec<P3> = perfil.iter().map(|p| [p[0], p[1], z0]).collect();
        let topo: Vec<P3> = perfil.iter().map(|p| [p[0], p[1], z1]).collect();
        let mut todos = base.clone();
        todos.extend(topo.iter().copied());
        let c = media(&todos);
        self.poligono(peca, &base, c);
        self.poligono(peca, &topo, c);
        let n = perfil.len();
        for k in 0..n {
            let k1 = (k + 1) % n;
            self.poligono(peca, &[base[k], base[k1], topo[k1], topo[k]], c);
        }
    }

    /// Parede em anel entre dois polígonos convexos de mesmo número de vértices, no plano XY, de `z.0`
    /// a `z.1`: a face de fora, a de dentro, o fundo e a tampa. As faces radiais entre vértices
    /// vizinhos não entram (são internas ao anel e cada uma sairia duas vezes, com sentidos opostos).
    /// Cada faixa do anel é um sólido convexo; juntas, fecham a superfície.
    pub fn anel(&mut self, peca: usize, externo: &[[f64; 2]], interno: &[[f64; 2]], z: Faixa) {
        let n = externo.len();
        debug_assert_eq!(interno.len(), n);
        let (z0, z1) = z;
        let p = |xy: [f64; 2], h: f64| -> P3 { [xy[0], xy[1], h] };
        for k in 0..n {
            let k1 = (k + 1) % n;
            let e0 = p(externo[k], z0);
            let e1 = p(externo[k1], z0);
            let e2 = p(externo[k1], z1);
            let e3 = p(externo[k], z1);
            let i0 = p(interno[k], z0);
            let i1 = p(interno[k1], z0);
            let i2 = p(interno[k1], z1);
            let i3 = p(interno[k], z1);
            let c = media(&[e0, e1, e2, e3, i0, i1, i2, i3]);
            let faces = [
                [e0, e1, i1, i0],
                [e3, e2, i2, i3],
                [e0, e1, e2, e3],
                [i0, i1, i2, i3],
            ];
            for f in faces {
                self.poligono(peca, &f, c);
            }
        }
    }

    /// Um polígono convexo e plano (fan a partir do primeiro vértice), com a orientação que faz a
    /// normal apontar para fora do sólido de centro `centro`.
    pub(crate) fn poligono(&mut self, peca: usize, pts: &[P3], centro: P3) {
        for i in 1..pts.len().saturating_sub(1) {
            let mut tri = [pts[0], pts[i], pts[i + 1]];
            let n = normal(&tri);
            if n == [0.0; 3] {
                continue; // triângulo degenerado: não entra na malha
            }
            let meio = media(&tri);
            let para_fora = dot(n, sub(meio, centro));
            if para_fora < 0.0 {
                tri.swap(1, 2);
            }
            self.pecas[peca].tris.push(tri);
        }
    }
}

/// Média de pontos.
pub(crate) fn media(pts: &[P3]) -> P3 {
    let n = pts.len() as f64;
    let mut s = [0.0; 3];
    for p in pts {
        for k in 0..3 {
            s[k] += p[k];
        }
    }
    [s[0] / n, s[1] / n, s[2] / n]
}

fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cruz(a: P3, b: P3) -> P3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// Normal do triângulo (não normalizada); zero se ele é degenerado.
fn normal(t: &[P3; 3]) -> P3 {
    cruz(sub(t[1], t[0]), sub(t[2], t[0]))
}
