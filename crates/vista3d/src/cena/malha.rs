//! A malha em coordenadas do mundo ([`MalhaMundo`]): o montador que solda os vértices, as caixas de chapa e
//! de parede, o eixo do veio e os UV.

use std::collections::{BTreeSet, HashMap};

use modelo::{Transformacao, Veio};

use crate::matematica::{Caixa3, V3, cruz, dot, normalizar, subtrair};

use super::contorno::{
    Casca, DISTANCIA_DE_TESTE_UM, LadoPoligonal, arestas_de, borda_do_trecho,
    com_vertices_das_outras, dentro_do_poligono, juntar_lados, lados_de_partes, mm_de_um,
    partes_em_um, quinas_do_contorno, sobre_plano, subtrair_intervalos, trechos_de_materia,
    um_de_mm, vertice, z_da_borda,
};
use super::tipos::IdAparencia;

/// Malha em coordenadas do mundo: vértices soldados, triângulos, cor por triângulo e arestas.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MalhaMundo {
    pub posicoes: Vec<V3>,
    pub triangulos: Vec<[u32; 3]>,
    /// Cor RGBA (sRGB) de cada triângulo.
    pub cores: Vec<[u8; 4]>,
    /// Aparência de cada triângulo ([`IdAparencia`]). Pode ficar **vazio** (ou mais curto que
    /// `triangulos`): triângulo sem entrada vale 0, "só a cor".
    pub aparencias: Vec<IdAparencia>,
    /// Coordenadas de textura de cada canto de cada triângulo (`[u, v]`, com `u` ao longo do veio),
    /// no sistema local da peça. Nas chapas são **em mm**. Nas decorações importadas com textura são
    /// **normalizadas** (1 = uma imagem), e a textura delas cobre 1 mm (`tamanho_mm` = `[1, 1]`), então
    /// o desenho divide pelo mesmo número nos dois casos (veja
    /// [`CenaVista::montar_com_imagens`](super::CenaVista::montar_com_imagens)).
    /// Pode ficar **vazio**: o Realista usa então a projeção por caixa ([`projecao_por_caixa`]).
    pub uvs: Vec<[[f32; 2]; 3]>,
    /// Arestas de contorno e de quina, por índice de vértice.
    pub arestas: Vec<[u32; 2]>,
}

/// Um triângulo da sopa de [`MalhaMundo::de_sopa_com_uvs`]: posições, cor, aparência e os UV de cada
/// canto (`None` = sem UV).
pub type TrianguloDeSopa = ([V3; 3], [u8; 4], IdAparencia, Option<[[f32; 2]; 3]>);

/// Monta uma [`MalhaMundo`] triângulo a triângulo, sem juntar a sopa numa lista antes, com a mesma
/// soldagem (tolerância de 1/1000 mm). Os descartes e a ordem dos triângulos estão em
/// [`empurrar`](Self::empurrar). A tabela `indice` só existe durante a montagem;
/// [`terminar`](Self::terminar) a solta antes do resto.
///
/// A lista de UV nasce no primeiro triângulo que tem UV, mesmo que ele seja descartado depois: os
/// triângulos aceitos antes dele levam zeros. Sem nenhum UV, a malha não tem `uvs`, e uma decoração
/// sem textura não paga nada por ela.
#[derive(Default)]
pub(super) struct MontadorDeMalha {
    pub(super) malha: MalhaMundo,
    pub(super) indice: HashMap<[i64; 3], u32>,
    pub(super) normais: Vec<V3>,
    pub(super) com_uvs: bool,
}

impl MontadorDeMalha {
    /// Aceita o triângulo, ou o descarta, na ordem em que ele chega.
    pub(super) fn empurrar(
        &mut self,
        tri: [V3; 3],
        cor: [u8; 4],
        aparencia: IdAparencia,
        uv: Option<[[f32; 2]; 3]>,
    ) {
        if uv.is_some() && !self.com_uvs {
            self.com_uvs = true;
            self.malha.uvs = vec![[[0.0; 2]; 3]; self.malha.triangulos.len()];
        }
        if tri.iter().any(|p| p.iter().any(|c| !c.is_finite())) {
            return;
        }
        let n = cruz(subtrair(tri[1], tri[0]), subtrair(tri[2], tri[0]));
        if dot(n, n) < 1e-12 {
            return;
        }
        let malha = &mut self.malha;
        let mut ids = [0u32; 3];
        for (k, p) in tri.iter().enumerate() {
            let chave = [
                (p[0] * 1000.0).round() as i64,
                (p[1] * 1000.0).round() as i64,
                (p[2] * 1000.0).round() as i64,
            ];
            ids[k] = *self.indice.entry(chave).or_insert_with(|| {
                malha.posicoes.push(*p);
                (malha.posicoes.len() - 1) as u32
            });
        }
        if ids[0] == ids[1] || ids[1] == ids[2] || ids[0] == ids[2] {
            return;
        }
        self.malha.triangulos.push(ids);
        self.malha.cores.push(cor);
        self.malha.aparencias.push(aparencia);
        if self.com_uvs {
            self.malha.uvs.push(uv.unwrap_or([[0.0; 2]; 3]));
        }
        self.normais.push(normalizar(n));
    }

    /// Quantos triângulos foram aceitos até agora (também os trechos de nó usam).
    pub(super) fn triangulos(&self) -> u32 {
        self.malha.triangulos.len() as u32
    }

    /// Fecha a malha: solta a tabela de soldagem e faz o fim de antes (aparências todas 0 viram
    /// lista vazia, depois as arestas e a folga de memória).
    pub(super) fn terminar(self) -> MalhaMundo {
        let MontadorDeMalha {
            mut malha,
            indice,
            normais,
            ..
        } = self;
        drop(indice);
        if malha.aparencias.iter().all(|a| *a == 0) {
            malha.aparencias.clear();
        }
        malha.arestas = arestas_de(&malha.triangulos, &normais);
        drop(normais);
        malha.enxugar();
        malha
    }
}

/// Um eixo do sistema local de uma peça.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EixoLocal {
    X,
    Y,
    Z,
}

impl EixoLocal {
    const fn indice(self) -> usize {
        match self {
            EixoLocal::X => 0,
            EixoLocal::Y => 1,
            EixoLocal::Z => 2,
        }
    }

    /// O eixo local ao longo do qual corre o veio de uma chapa: `Comprimento` = X, `Largura` = Y.
    /// **`Indiferente` vale X** (a convenção do `CH001`: o veio corre ao longo do comprimento).
    pub const fn do_veio(veio: Veio) -> Self {
        match veio {
            Veio::Largura => EixoLocal::Y,
            Veio::Comprimento | Veio::Indiferente => EixoLocal::X,
        }
    }
}

/// UV (mm) de um ponto local `p` de uma face de uma caixa `dims = [c, l, e]` cuja normal é o eixo
/// `normal`. Os dois eixos do plano da face dão `(u, v)`; o `u` é o do veio se ele estiver no plano
/// (o veio continua pelas bordas); se o veio é a normal (o topo do veio, a face de corte), vale o
/// eixo do plano de maior extensão.
pub(super) fn uv_da_face(p: V3, normal: usize, dims: [f64; 3], veio: EixoLocal) -> [f32; 2] {
    let (a, b) = match normal {
        0 => (1, 2),
        1 => (0, 2),
        _ => (0, 1),
    };
    let (u, v) = if veio.indice() == a {
        (a, b)
    } else if veio.indice() == b {
        (b, a)
    } else if dims[a] >= dims[b] {
        (a, b)
    } else {
        (b, a)
    };
    [p[u] as f32, p[v] as f32]
}

/// UV por projeção em caixa, para malhas sem UV: cada triângulo usa o plano do eixo dominante da
/// normal (`z` → `(x, y)`, `y` → `(x, z)`, `x` → `(y, z)`), com as posições relativas a `origem`
/// (o canto da caixa do objeto, para os números ficarem pequenos em `f32`).
pub fn projecao_por_caixa(tri: [V3; 3], normal: V3, origem: V3) -> [[f32; 2]; 3] {
    let (ax, ay, az) = (normal[0].abs(), normal[1].abs(), normal[2].abs());
    let eixos = if az >= ax && az >= ay {
        (0, 1)
    } else if ay >= ax {
        (0, 2)
    } else {
        (1, 2)
    };
    let uv = |p: V3| {
        [
            (p[eixos.0] - origem[eixos.0]) as f32,
            (p[eixos.1] - origem[eixos.1]) as f32,
        ]
    };
    [uv(tri[0]), uv(tri[1]), uv(tri[2])]
}

/// Ângulo acima do qual a aresta entre duas faces é desenhada.
pub const ANGULO_ARESTA_GRAUS: f64 = 30.0;

impl MalhaMundo {
    /// Caixa `[0, c] × [0, l] × [0, e]` num sistema local, levada ao mundo por `t`.
    pub fn caixa_orientada(t: &Transformacao, c: f64, l: f64, e: f64, cor: [u8; 4]) -> Self {
        let locais: [V3; 8] = [
            [0.0, 0.0, 0.0],
            [c, 0.0, 0.0],
            [c, l, 0.0],
            [0.0, l, 0.0],
            [0.0, 0.0, e],
            [c, 0.0, e],
            [c, l, e],
            [0.0, l, e],
        ];
        let posicoes: Vec<V3> = locais.iter().map(|p| t.aplicar(*p)).collect();
        let triangulos: Vec<[u32; 3]> = vec![
            [0, 2, 1],
            [0, 3, 2], // z = 0
            [4, 5, 6],
            [4, 6, 7], // z = e
            [0, 1, 5],
            [0, 5, 4], // y = 0
            [3, 7, 6],
            [3, 6, 2], // y = l
            [0, 4, 7],
            [0, 7, 3], // x = 0
            [1, 2, 6],
            [1, 6, 5], // x = c
        ];
        let arestas: Vec<[u32; 2]> = vec![
            [0, 1],
            [1, 2],
            [2, 3],
            [3, 0],
            [4, 5],
            [5, 6],
            [6, 7],
            [7, 4],
            [0, 4],
            [1, 5],
            [2, 6],
            [3, 7],
        ];
        MalhaMundo {
            cores: vec![cor; triangulos.len()],
            aparencias: Vec::new(),
            uvs: Vec::new(),
            posicoes,
            triangulos,
            arestas,
        }
    }

    /// Como [`caixa_orientada`](Self::caixa_orientada), com UV em mm no sistema **local** da caixa
    /// (como a chapa: `x` = comprimento, `y` = largura, `z` = espessura), com o veio ao longo de
    /// `veio`. As duas faces largas levam `(veio, outro eixo)`; as bordas, o veio contínuo da face
    /// vizinha; a face de corte do veio leva o eixo mais longo como `u`. Girar o `veio` gira o
    /// padrão (ver os testes).
    pub fn caixa_orientada_veio(
        t: &Transformacao,
        c: f64,
        l: f64,
        e: f64,
        cor: [u8; 4],
        veio: EixoLocal,
    ) -> Self {
        let mut m = Self::caixa_orientada(t, c, l, e, cor);
        let locais: [V3; 8] = [
            [0.0, 0.0, 0.0],
            [c, 0.0, 0.0],
            [c, l, 0.0],
            [0.0, l, 0.0],
            [0.0, 0.0, e],
            [c, 0.0, e],
            [c, l, e],
            [0.0, l, e],
        ];
        // Eixo da normal de cada par de triângulos da caixa: z, z, y, y, x, x.
        const NORMAL_DO_PAR: [usize; 6] = [2, 2, 1, 1, 0, 0];
        m.uvs = m
            .triangulos
            .iter()
            .enumerate()
            .map(|(i, tri)| {
                let n = NORMAL_DO_PAR[i / 2];
                let uv = |k: u32| uv_da_face(locais[k as usize], n, [c, l, e], veio);
                [uv(tri[0]), uv(tri[1]), uv(tri[2])]
            })
            .collect();
        m
    }

    /// Malha de uma chapa **com recortes**, por partes retangulares `partes` (`[x0, x1, y0, y1]` em
    /// mm, no sistema local da chapa, como [`modelo::Chapa::partes_retangulares`]).
    ///
    /// Cada parte dá só as faces de **cima** e de **baixo** (z = e e z = 0). As faces **laterais**
    /// são as do contorno do conjunto das partes ([`lados_de_partes`]): um quad por lado inteiro, de
    /// z = 0 a z = e, com a normal para fora da matéria. Assim a junção entre duas partes não tem
    /// face interna, e a face de um recorte fica só na beira dele.
    ///
    /// O UV sai no sistema **da chapa inteira** (`c × l × e`), não no da parte: o veio segue por
    /// todas as partes, como na chapa sem recorte. As arestas são o contorno: cada lado inteiro em
    /// cima e em baixo, e uma vertical em cada quina. A junção entre duas partes não é aresta. Com
    /// uma parte só, a malha é a de [`caixa_orientada_veio`](Self::caixa_orientada_veio).
    pub fn caixa_de_partes_veio(
        t: &Transformacao,
        c: f64,
        l: f64,
        e: f64,
        partes: &[[f64; 4]],
        cor: [u8; 4],
        veio: EixoLocal,
    ) -> Self {
        // Os quatro triângulos de cima e de baixo da caixa (`caixa_orientada`: pares z = 0 e z = e).
        const DE_CIMA_E_DE_BAIXO: [[usize; 3]; 4] = [[0, 2, 1], [0, 3, 2], [4, 5, 6], [4, 6, 7]];
        let partes_um = partes_em_um(partes);
        let lados = lados_de_partes(&partes_um, um_de_mm(c), um_de_mm(l));
        let mut posicoes: Vec<V3> = Vec::new();
        let mut indice: HashMap<[u64; 3], u32> = HashMap::new();
        // Faces a triangular: (três pontos locais, eixo da normal). Os oito cantos de cada parte
        // entram na ordem da caixa, para uma parte só sair igual a `caixa_orientada`.
        let mut faces: Vec<([V3; 3], usize)> = Vec::new();
        for [x0, x1, y0, y1] in partes_um.iter().map(|p| p.map(mm_de_um)) {
            let locais: [V3; 8] = [
                [x0, y0, 0.0],
                [x1, y0, 0.0],
                [x1, y1, 0.0],
                [x0, y1, 0.0],
                [x0, y0, e],
                [x1, y0, e],
                [x1, y1, e],
                [x0, y1, e],
            ];
            for p in locais {
                vertice(&mut indice, &mut posicoes, t, p);
            }
            for tri in DE_CIMA_E_DE_BAIXO {
                faces.push(([locais[tri[0]], locais[tri[1]], locais[tri[2]]], 2));
            }
        }
        // Cada lado do contorno: dois triângulos no quad de z = 0 a z = e, virados para fora (o par
        // sai invertido se o enrolamento natural aponta para dentro).
        for lado in &lados {
            let [a, b] = [lado.a, lado.b].map(|p| p.map(mm_de_um));
            let eixo = if lado.fora[0] != 0 { 0 } else { 1 };
            let (a0, b0) = ([a[0], a[1], 0.0], [b[0], b[1], 0.0]);
            let (a1, b1) = ([a[0], a[1], e], [b[0], b[1], e]);
            let fora = [lado.fora[0] as f64, lado.fora[1] as f64, 0.0];
            if dot(cruz(subtrair(b0, a0), subtrair(b1, a0)), fora) > 0.0 {
                faces.push(([a0, b0, b1], eixo));
                faces.push(([a0, b1, a1], eixo));
            } else {
                faces.push(([a0, a1, b1], eixo));
                faces.push(([a0, b1, b0], eixo));
            }
        }
        let mut triangulos: Vec<[u32; 3]> = Vec::with_capacity(faces.len());
        let mut uvs: Vec<[[f32; 2]; 3]> = Vec::with_capacity(faces.len());
        for (locais, eixo) in faces {
            triangulos.push(locais.map(|p| vertice(&mut indice, &mut posicoes, t, p)));
            uvs.push(locais.map(|p| uv_da_face(p, eixo, [c, l, e], veio)));
        }
        // Arestas: cada lado inteiro em cima e em baixo, e uma vertical em cada ponta de lado.
        let mut no = |p: [i64; 2], z: f64| {
            vertice(
                &mut indice,
                &mut posicoes,
                t,
                [mm_de_um(p[0]), mm_de_um(p[1]), z],
            )
        };
        let mut arestas: Vec<[u32; 2]> = Vec::new();
        let mut quinas: Vec<[i64; 2]> = Vec::new();
        for lado in &lados {
            arestas.push([no(lado.a, 0.0), no(lado.b, 0.0)]);
            arestas.push([no(lado.a, e), no(lado.b, e)]);
            quinas.extend([lado.a, lado.b]);
        }
        quinas.sort_unstable();
        quinas.dedup();
        for q in quinas {
            arestas.push([no(q, 0.0), no(q, e)]);
        }
        MalhaMundo {
            cores: vec![cor; triangulos.len()],
            aparencias: Vec::new(),
            uvs,
            posicoes,
            triangulos,
            arestas,
        }
    }

    /// Malha de uma parede com vãos: a caixa de [`caixa_orientada_veio`](Self::caixa_orientada_veio)
    /// (x = comprimento, y = espessura, z = altura) menos os retângulos `vaos` (`[x0, x1, z0, z1]` em
    /// mm, no plano da parede), que furam a espessura inteira. Sem vão, é a própria caixa.
    ///
    /// Com vãos, a malha é a **casca** da matéria (R1, R8). Cada faixa entre duas linhas de x dos vãos
    /// tem os trechos de matéria entre os vãos que a cobrem (`trechos_de_materia`). Cada trecho dá as
    /// duas faces largas (y = 0 e y = l), a de cima e a de baixo. Cada lado de trecho que encosta em
    /// vão ou no fim da parede dá a lateral (`subtrair_intervalos` nas linhas de x). Não há face entre
    /// dois trechos de matéria, e o número de triângulos cresce com o de vãos, não com o produto das
    /// linhas. O UV sai no sistema da parede **inteira** (como a caixa), então o veio segue pelos
    /// trechos. As arestas são a fronteira da casca: os lados de trecho (ver `juntar_lados`).
    /// Sem comprimento e espessura positivos (ou com NaN), a malha sai vazia, sem pânico.
    ///
    /// As faces largas de uma faixa são trianguladas em zigue-zague entre as suas duas linhas de x, com
    /// os z dessas linhas (as faixas vizinhas incluídas). Assim não há vértice T: a casca é malha
    /// fechada, cada aresta de triângulo é de exatamente dois (S1).
    pub fn caixa_com_vaos_veio(
        t: &Transformacao,
        c: f64,
        l: f64,
        e: f64,
        vaos: &[[f64; 4]],
        cor: [u8; 4],
        veio: EixoLocal,
    ) -> Self {
        if vaos.is_empty() {
            return Self::caixa_orientada_veio(t, c, l, e, cor, veio);
        }
        // Sem comprimento nem espessura positivos (ou NaN), não há parede: malha vazia. Sem esta guarda, o
        // `clamp` dos vãos entra em pânico quando o limite fica abaixo do mínimo (S7).
        if !(c > 0.0 && e > 0.0) {
            return Self::default();
        }
        // Em micrômetros inteiros, para que as linhas da grade batam exatamente com as bordas dos vãos.
        let (c_um, e_um) = (um_de_mm(c), um_de_mm(e));
        let vaos_um: Vec<[i64; 4]> = vaos
            .iter()
            .map(|v| {
                [
                    um_de_mm(v[0].clamp(0.0, c)),
                    um_de_mm(v[1].clamp(0.0, c)),
                    um_de_mm(v[2].clamp(0.0, e)),
                    um_de_mm(v[3].clamp(0.0, e)),
                ]
            })
            .collect();
        let mut xs = vec![0, c_um];
        for v in &vaos_um {
            xs.extend([v[0], v[1]]);
        }
        xs.sort_unstable();
        xs.dedup();
        let trechos: Vec<Vec<[i64; 2]>> = xs
            .windows(2)
            .map(|w| trechos_de_materia(&vaos_um, w[0], w[1], e_um))
            .collect();
        // Os z de cada linha de x (`xs[k]`): os trechos das duas faixas que ela separa. As faces largas de
        // uma faixa são trianguladas entre as duas linhas com esses z (S1): a aresta de uma faixa e a da
        // vizinha ficam com os mesmos vértices, e a casca fecha.
        let n = xs.len() - 1;
        let z_da_linha: Vec<Vec<i64>> = (0..=n)
            .map(|k| {
                let mut zs: Vec<i64> = [k.checked_sub(1), (k < n).then_some(k)]
                    .into_iter()
                    .flatten()
                    .flat_map(|j| trechos[j].iter().flat_map(|&[s0, s1]| [s0, s1]))
                    .collect();
                zs.sort_unstable();
                zs.dedup();
                zs
            })
            .collect();
        let mut casca = Casca::novo(t, [c, l, e], veio);
        let mut lados_z: Vec<(i64, i64, i64)> = Vec::new();
        let mut lados_x: Vec<(i64, i64, i64)> = Vec::new();
        for (i, faixa) in trechos.iter().enumerate() {
            let (a, b) = (mm_de_um(xs[i]), mm_de_um(xs[i + 1]));
            for &[s0, s1] in faixa {
                let (z0, z1) = (mm_de_um(s0), mm_de_um(s1));
                let coluna = |k: usize, y: f64| -> Vec<V3> {
                    z_da_borda(&z_da_linha[k], s0, s1)
                        .into_iter()
                        .map(|z| [mm_de_um(xs[k]), y, mm_de_um(z)])
                        .collect()
                };
                for (y, fora) in [(0.0, [0.0, -1.0, 0.0]), (l, [0.0, 1.0, 0.0])] {
                    casca.faixa_entre_colunas(&coluna(i, y), &coluna(i + 1, y), fora, 1);
                }
                casca.quad(
                    [[a, 0.0, z0], [b, 0.0, z0], [b, l, z0], [a, l, z0]],
                    [0.0, 0.0, -1.0],
                    2,
                );
                casca.quad(
                    [[a, 0.0, z1], [b, 0.0, z1], [b, l, z1], [a, l, z1]],
                    [0.0, 0.0, 1.0],
                    2,
                );
                lados_z.extend([(s0, xs[i], xs[i + 1]), (s1, xs[i], xs[i + 1])]);
            }
        }
        // Laterais: em cada linha de x, a matéria só de um lado (um trecho sem o do outro lado) dá a
        // face, virada para o lado sem matéria.
        for k in 0..=n {
            let esquerda: &[[i64; 2]] = if k > 0 { &trechos[k - 1] } else { &[] };
            let direita: &[[i64; 2]] = if k < n { &trechos[k] } else { &[] };
            let x = mm_de_um(xs[k]);
            for [s0, s1] in subtrair_intervalos(esquerda, direita) {
                let (z0, z1) = (mm_de_um(s0), mm_de_um(s1));
                casca.quad(
                    [[x, 0.0, z0], [x, l, z0], [x, l, z1], [x, 0.0, z1]],
                    [1.0, 0.0, 0.0],
                    0,
                );
                lados_x.push((xs[k], s0, s1));
            }
            for [s0, s1] in subtrair_intervalos(direita, esquerda) {
                let (z0, z1) = (mm_de_um(s0), mm_de_um(s1));
                casca.quad(
                    [[x, 0.0, z0], [x, 0.0, z1], [x, l, z1], [x, l, z0]],
                    [-1.0, 0.0, 0.0],
                    0,
                );
                lados_x.push((xs[k], s0, s1));
            }
        }
        // Arestas: a fronteira da casca, em y = 0 e y = l, e uma quina em cada ponta de lado. Os lados
        // seguidos na mesma linha viram um lado só.
        let mut arestas: Vec<[u32; 2]> = Vec::new();
        let mut quinas: BTreeSet<[i64; 2]> = BTreeSet::new();
        for (z, a, b) in juntar_lados(lados_z) {
            for y in [0.0, l] {
                let ia = casca.vertice([mm_de_um(a), y, mm_de_um(z)]);
                let ib = casca.vertice([mm_de_um(b), y, mm_de_um(z)]);
                arestas.push([ia, ib]);
            }
            quinas.extend([[a, z], [b, z]]);
        }
        for (x, a, b) in juntar_lados(lados_x) {
            for y in [0.0, l] {
                let ia = casca.vertice([mm_de_um(x), y, mm_de_um(a)]);
                let ib = casca.vertice([mm_de_um(x), y, mm_de_um(b)]);
                arestas.push([ia, ib]);
            }
            quinas.extend([[x, a], [x, b]]);
        }
        for [x, z] in quinas {
            let ia = casca.vertice([mm_de_um(x), 0.0, mm_de_um(z)]);
            let ib = casca.vertice([mm_de_um(x), l, mm_de_um(z)]);
            arestas.push([ia, ib]);
        }
        arestas.sort_unstable_by_key(|a| (a[0].min(a[1]), a[0].max(a[1])));
        arestas.dedup_by_key(|a| (a[0].min(a[1]), a[0].max(a[1])));
        let (posicoes, triangulos, uvs) = casca.em_partes();
        MalhaMundo {
            cores: vec![cor; triangulos.len()],
            aparencias: Vec::new(),
            uvs,
            posicoes,
            triangulos,
            arestas,
        }
    }

    /// Malha de uma chapa **com contorno qualquer** (canto diagonal, L, furo, disco), por partes
    /// poligonais `poligonos` (convexas e anti-horárias, em µm no sistema local da chapa, como
    /// [`modelo::Chapa::partes_poligonais`]). Cada parte dá a face de cima e a de baixo (leque sobre
    /// a parte, que é convexa). As faces laterais são os trechos do contorno do conjunto, com a
    /// normal para fora da matéria.
    ///
    /// A junção entre partes pode não coincidir (uma aresta de parte é maior que a da vizinha): por
    /// isso cada aresta é cortada nos vértices das outras partes que caem sobre ela
    /// ([`com_vertices_das_outras`]), e um trecho só é contorno se não tem outra parte do outro lado.
    /// Assim a junção não tem face interna. Devolve a malha e os lados do contorno, para a aparência
    /// das bordas e da fita. `contorno_livre` escolhe a regra das quinas (ver `quinas_do_contorno`).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn caixa_de_poligonos_veio(
        t: &Transformacao,
        c: f64,
        l: f64,
        e: f64,
        poligonos: &[Vec<[i64; 2]>],
        cor: [u8; 4],
        veio: EixoLocal,
        contorno_livre: bool,
    ) -> (Self, Vec<LadoPoligonal>) {
        let (c_um, l_um) = (um_de_mm(c), um_de_mm(l));
        let refinadas: Vec<Vec<[i64; 2]>> = (0..poligonos.len())
            .map(|i| com_vertices_das_outras(i, poligonos))
            .collect();
        // Cima (z = e, normal +z) e baixo (z = 0, normal −z): leque em cada parte refinada.
        let mut faces: Vec<([V3; 3], usize)> = Vec::new();
        for r in &refinadas {
            for k in 1..r.len() - 1 {
                faces.push((
                    [
                        sobre_plano(r[0], e),
                        sobre_plano(r[k], e),
                        sobre_plano(r[k + 1], e),
                    ],
                    2,
                ));
                faces.push((
                    [
                        sobre_plano(r[0], 0.0),
                        sobre_plano(r[k + 1], 0.0),
                        sobre_plano(r[k], 0.0),
                    ],
                    2,
                ));
            }
        }
        // Trechos do contorno: cada aresta de parte refinada que não tem outra parte do outro lado.
        // A normal "para fora" de uma parte anti-horária é a da direita de quem anda de a para b.
        let mut contorno: Vec<([i64; 2], [i64; 2], [f64; 2])> = Vec::new();
        for (i, r) in refinadas.iter().enumerate() {
            for k in 0..r.len() {
                let (a, b) = (r[k], r[(k + 1) % r.len()]);
                let (dx, dy) = ((b[0] - a[0]) as f64, (b[1] - a[1]) as f64);
                let tam = dx.hypot(dy);
                let fora = [dy / tam, -dx / tam];
                let meio = [(a[0] + b[0]) as f64 / 2.0, (a[1] + b[1]) as f64 / 2.0];
                let um_pouco_fora = [
                    meio[0] + fora[0] * DISTANCIA_DE_TESTE_UM,
                    meio[1] + fora[1] * DISTANCIA_DE_TESTE_UM,
                ];
                let coberto = poligonos
                    .iter()
                    .enumerate()
                    .any(|(j, q)| j != i && dentro_do_poligono(um_pouco_fora, q));
                if !coberto {
                    contorno.push((a, b, fora));
                }
            }
        }
        let base = faces.len();
        for (a, b, fora) in &contorno {
            let (a0, b0) = (sobre_plano(*a, 0.0), sobre_plano(*b, 0.0));
            let (a1, b1) = (sobre_plano(*a, e), sobre_plano(*b, e));
            let eixo = if fora[0].abs() >= fora[1].abs() { 0 } else { 1 };
            if dot(
                cruz(subtrair(b0, a0), subtrair(b1, a0)),
                [fora[0], fora[1], 0.0],
            ) > 0.0
            {
                faces.push(([a0, b0, b1], eixo));
                faces.push(([a0, b1, a1], eixo));
            } else {
                faces.push(([a0, a1, b1], eixo));
                faces.push(([a0, b1, b0], eixo));
            }
        }
        let mut posicoes: Vec<V3> = Vec::new();
        let mut indice: HashMap<[u64; 3], u32> = HashMap::new();
        let mut triangulos: Vec<[u32; 3]> = Vec::with_capacity(faces.len());
        let mut uvs: Vec<[[f32; 2]; 3]> = Vec::with_capacity(faces.len());
        for (locais, eixo) in &faces {
            triangulos.push(locais.map(|p| vertice(&mut indice, &mut posicoes, t, p)));
            uvs.push(locais.map(|p| uv_da_face(p, *eixo, [c, l, e], veio)));
        }
        // Arestas: cada trecho do contorno em cima e em baixo, e uma vertical em cada quina.
        let mut arestas: Vec<[u32; 2]> = Vec::new();
        for (a, b, _) in &contorno {
            let pontos = [
                vertice(&mut indice, &mut posicoes, t, sobre_plano(*a, 0.0)),
                vertice(&mut indice, &mut posicoes, t, sobre_plano(*b, 0.0)),
                vertice(&mut indice, &mut posicoes, t, sobre_plano(*a, e)),
                vertice(&mut indice, &mut posicoes, t, sobre_plano(*b, e)),
            ];
            arestas.push([pontos[0], pontos[1]]);
            arestas.push([pontos[2], pontos[3]]);
        }
        for q in quinas_do_contorno(&contorno, contorno_livre) {
            arestas.push([
                vertice(&mut indice, &mut posicoes, t, sobre_plano(q, 0.0)),
                vertice(&mut indice, &mut posicoes, t, sobre_plano(q, e)),
            ]);
        }
        let lados = contorno
            .iter()
            .enumerate()
            .map(|(j, (a, b, _))| LadoPoligonal {
                a: *a,
                b: *b,
                triangulos: [base + 2 * j, base + 2 * j + 1],
                borda: borda_do_trecho(*a, *b, c_um, l_um),
            })
            .collect();
        let malha = MalhaMundo {
            cores: vec![cor; triangulos.len()],
            aparencias: Vec::new(),
            uvs,
            posicoes,
            triangulos,
            arestas,
        };
        (malha, lados)
    }

    /// Os triângulos (índices em [`triangulos`](Self::triangulos)) das faces de uma malha de
    /// [`caixa_de_partes_veio`](Self::caixa_de_partes_veio) que ficam **sobre a borda** `borda` da
    /// chapa: os dois triângulos de cada lado do contorno que está sobre essa borda. As faces de
    /// recorte e as de cima e de baixo não entram.
    pub(super) fn triangulos_da_borda_nas_partes(
        partes: &[[f64; 4]],
        c: f64,
        l: f64,
        borda: modelo::usinagem::Borda,
    ) -> Vec<usize> {
        let lados = lados_de_partes(&partes_em_um(partes), um_de_mm(c), um_de_mm(l));
        // Os quatro triângulos de cada parte vêm antes; cada lado do contorno tem dois.
        let base = 4 * partes.len();
        lados
            .iter()
            .enumerate()
            .filter(|(_, lado)| lado.borda == Some(borda))
            .flat_map(|(k, _)| [base + 2 * k, base + 2 * k + 1])
            .collect()
    }

    /// Índice do par de triângulos de uma caixa de [`caixa_orientada`](Self::caixa_orientada)
    /// que forma a face da borda `borda` (`C1`: y = 0, `C2`: y = l, `L1`: x = 0, `L2`: x = c).
    pub const fn triangulos_da_borda(borda: modelo::usinagem::Borda) -> [usize; 2] {
        use modelo::usinagem::Borda;
        match borda {
            Borda::C1 => [4, 5],
            Borda::C2 => [6, 7],
            Borda::L1 => [8, 9],
            Borda::L2 => [10, 11],
        }
    }

    /// O UV de cada canto do triângulo `i`: o da malha ou, sem UV, a projeção por caixa com as
    /// posições relativas a `origem`.
    pub fn uv_do_triangulo(&self, i: usize, origem: V3) -> [[f32; 2]; 3] {
        match self.uvs.get(i) {
            Some(uv) => *uv,
            None => projecao_por_caixa(
                self.vertices_do_triangulo(i),
                self.normal_do_triangulo(i),
                origem,
            ),
        }
    }

    /// A mesma malha com `(du, dv)` mm somados ao UV de todos os triângulos que têm UV próprio:
    /// peças iguais (as portas de um armário) deixam de mostrar o mesmo trecho da textura.
    pub fn com_deslocamento_de_uv(mut self, du: f32, dv: f32) -> Self {
        for tri in &mut self.uvs {
            for uv in tri.iter_mut() {
                uv[0] += du;
                uv[1] += dv;
            }
        }
        self
    }

    /// A mesma malha com todos os triângulos na aparência `id`.
    pub fn com_aparencia(mut self, id: IdAparencia) -> Self {
        self.aparencias = vec![id; self.triangulos.len()];
        self
    }

    /// A aparência do triângulo `i` (0 se a malha não guarda aparências).
    pub fn aparencia_do_triangulo(&self, i: usize) -> IdAparencia {
        self.aparencias.get(i).copied().unwrap_or(0)
    }

    /// Solda os vértices de uma "sopa" de triângulos (tolerância de 1/1000 mm) e acha as
    /// arestas: as de contorno (uma só face), as de junção de três ou mais faces e as quinas
    /// com mais de [`ANGULO_ARESTA_GRAUS`]. Triângulos degenerados são ignorados.
    ///
    /// O sentido do enrolamento dos triângulos não importa para as arestas (a comparação usa
    /// o valor absoluto do cosseno); uma dobra de mais de 150° passa por "plana".
    pub fn de_sopa(sopa: impl IntoIterator<Item = ([V3; 3], [u8; 4])>) -> Self {
        Self::de_sopa_com_aparencia(sopa.into_iter().map(|(t, c)| (t, c, 0)))
    }

    /// Como [`de_sopa`](Self::de_sopa), com a aparência de cada triângulo. Se nenhum triângulo
    /// tem aparência (tudo 0), a malha não guarda a lista.
    pub fn de_sopa_com_aparencia(
        sopa: impl IntoIterator<Item = ([V3; 3], [u8; 4], IdAparencia)>,
    ) -> Self {
        Self::de_sopa_com_uvs(sopa.into_iter().map(|(t, c, a)| (t, c, a, None)))
    }

    /// Como [`de_sopa_com_aparencia`](Self::de_sopa_com_aparencia), com as coordenadas de textura de
    /// cada triângulo (`None` = sem UV). Se algum triângulo tem UV, a malha guarda [`uvs`](Self::uvs)
    /// para todos (os sem UV levam zeros: a aparência deles não é texturizada).
    pub fn de_sopa_com_uvs(sopa: impl IntoIterator<Item = TrianguloDeSopa>) -> Self {
        let mut montador = MontadorDeMalha::default();
        for (tri, cor, aparencia, uv) in sopa {
            montador.empurrar(tri, cor, aparencia, uv);
        }
        montador.terminar()
    }

    /// Tira a folga de memória das listas (a malha montada cresceu por `push`): a capacidade de cada
    /// vetor passa a ser o seu comprimento. O conteúdo não muda.
    pub(super) fn enxugar(&mut self) {
        let MalhaMundo {
            posicoes,
            triangulos,
            cores,
            aparencias,
            uvs,
            arestas,
        } = self;
        posicoes.shrink_to_fit();
        triangulos.shrink_to_fit();
        cores.shrink_to_fit();
        aparencias.shrink_to_fit();
        uvs.shrink_to_fit();
        arestas.shrink_to_fit();
    }

    pub fn caixa(&self) -> Caixa3 {
        Caixa3::de_pontos(self.posicoes.iter().copied())
    }

    /// Os três vértices de um triângulo.
    pub fn vertices_do_triangulo(&self, i: usize) -> [V3; 3] {
        let t = self.triangulos[i];
        [
            self.posicoes[t[0] as usize],
            self.posicoes[t[1] as usize],
            self.posicoes[t[2] as usize],
        ]
    }

    /// Normal unitária do triângulo (pelo enrolamento).
    pub fn normal_do_triangulo(&self, i: usize) -> V3 {
        let v = self.vertices_do_triangulo(i);
        normalizar(cruz(subtrair(v[1], v[0]), subtrair(v[2], v[0])))
    }
}
