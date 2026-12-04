//! A cena como a vista 3D e o editor a enxergam: uma lista de objetos selecionáveis, cada um
//! com malha de triângulos e arestas **em coordenadas do mundo, em `f64`** (milímetros,
//! Z para cima).
//!
//! Monta a partir de um [`Projeto`]: cada chapa vira uma caixa (a posição do móvel composta
//! com a da chapa) e cada decoração importada ([`ObjetoMalha`]) vira uma malha. As cenas
//! importadas não ficam no projeto (o `modelo` só guarda o [`Recurso`]); quem chama passa as
//! cenas lidas por recurso.
//!
//! Cada objeto recebe um **id numérico** (`u32`, a partir de 1; 0 é "nada") que é a cor do
//! pixel na imagem de id. [`ReferenciaObjeto`] diz de que objeto do projeto ele veio.
//!
//! Limitação consciente: a cor é simples (cor do material ou cor base do material importado);
//! texturas não são aplicadas, e o sombreado é por face.

use std::collections::{BTreeMap, HashMap};

use importador::Cena as CenaImportada;
use modelo::{Chapa, Id, Movel, ObjetoMalha, Projeto, Recurso, Transformacao};

use crate::matematica::{Caixa3, Mat4, V3, cruz, dot, normalizar, subtrair, transformar_ponto};

/// Cenas importadas por recurso (o que o projeto não guarda).
pub type CenasImportadas = BTreeMap<Id<Recurso>, CenaImportada>;

/// De que objeto do projeto vem um objeto da cena.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ReferenciaObjeto {
    /// Uma chapa de um móvel.
    Chapa { chapa: Id<Chapa>, movel: Id<Movel> },
    /// Uma decoração importada (todos os nós da cena importada são um objeto só).
    Decoracao { malha: Id<ObjetoMalha> },
}

/// Malha em coordenadas do mundo: vértices soldados, triângulos, cor por triângulo e arestas.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MalhaMundo {
    pub posicoes: Vec<V3>,
    pub triangulos: Vec<[u32; 3]>,
    /// Cor RGBA (sRGB) de cada triângulo.
    pub cores: Vec<[u8; 4]>,
    /// Arestas de contorno e de quina, por índice de vértice.
    pub arestas: Vec<[u32; 2]>,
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
            posicoes,
            triangulos,
            arestas,
        }
    }

    /// Solda os vértices de uma "sopa" de triângulos (tolerância de 1/1000 mm) e acha as
    /// arestas: as de contorno (uma só face), as de junção de três ou mais faces e as quinas
    /// com mais de [`ANGULO_ARESTA_GRAUS`]. Triângulos degenerados são ignorados.
    ///
    /// O sentido do enrolamento dos triângulos não importa para as arestas (a comparação usa
    /// o valor absoluto do cosseno); uma dobra de mais de 150° passa por "plana".
    pub fn de_sopa(sopa: impl IntoIterator<Item = ([V3; 3], [u8; 4])>) -> Self {
        let mut m = MalhaMundo::default();
        let mut indice: HashMap<[i64; 3], u32> = HashMap::new();
        let mut normais: Vec<V3> = Vec::new();
        for (tri, cor) in sopa {
            if tri.iter().any(|p| p.iter().any(|c| !c.is_finite())) {
                continue;
            }
            let n = cruz(subtrair(tri[1], tri[0]), subtrair(tri[2], tri[0]));
            if dot(n, n) < 1e-12 {
                continue;
            }
            let mut ids = [0u32; 3];
            for (i, p) in tri.iter().enumerate() {
                let chave = [
                    (p[0] * 1000.0).round() as i64,
                    (p[1] * 1000.0).round() as i64,
                    (p[2] * 1000.0).round() as i64,
                ];
                ids[i] = *indice.entry(chave).or_insert_with(|| {
                    m.posicoes.push(*p);
                    (m.posicoes.len() - 1) as u32
                });
            }
            if ids[0] == ids[1] || ids[1] == ids[2] || ids[0] == ids[2] {
                continue;
            }
            m.triangulos.push(ids);
            m.cores.push(cor);
            normais.push(normalizar(n));
        }
        m.arestas = arestas_de(&m.triangulos, &normais);
        m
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

fn arestas_de(triangulos: &[[u32; 3]], normais: &[V3]) -> Vec<[u32; 2]> {
    let limite = ANGULO_ARESTA_GRAUS.to_radians().cos();
    // aresta -> (quantas faces, normal da primeira, é quina?)
    let mut mapa: HashMap<(u32, u32), (u32, V3, bool)> = HashMap::new();
    for (t, n) in triangulos.iter().zip(normais) {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            let chave = (a.min(b), a.max(b));
            let e = mapa.entry(chave).or_insert((0, *n, false));
            if e.0 > 0 && dot(e.1, *n).abs() < limite {
                e.2 = true;
            }
            e.0 += 1;
        }
    }
    let mut r: Vec<[u32; 2]> = mapa
        .into_iter()
        .filter(|(_, (n, _, quina))| *n != 2 || *quina)
        .map(|((a, b), _)| [a, b])
        .collect();
    r.sort_unstable();
    r
}

/// Um objeto selecionável da cena.
#[derive(Clone, Debug, PartialEq)]
pub struct ObjetoVista {
    /// Id numérico (a partir de 1) = cor na imagem de id.
    pub id: u32,
    pub referencia: ReferenciaObjeto,
    pub nome: String,
    pub malha: MalhaMundo,
    pub caixa: Caixa3,
}

/// Todos os objetos desenháveis. O id de cada um é a posição na lista mais 1.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CenaVista {
    pub objetos: Vec<ObjetoVista>,
}

impl CenaVista {
    /// Cena vazia.
    pub fn vazia() -> Self {
        Self::default()
    }

    /// Acrescenta um objeto e devolve o id dado a ele.
    pub fn adicionar(
        &mut self,
        referencia: ReferenciaObjeto,
        nome: String,
        malha: MalhaMundo,
    ) -> u32 {
        let id = self.objetos.len() as u32 + 1;
        let caixa = malha.caixa();
        self.objetos.push(ObjetoVista {
            id,
            referencia,
            nome,
            malha,
            caixa,
        });
        id
    }

    /// O objeto de um id (0 e ids inexistentes dão `None`).
    pub fn objeto(&self, id: u32) -> Option<&ObjetoVista> {
        id.checked_sub(1).and_then(|i| self.objetos.get(i as usize))
    }

    /// O id da cena de um objeto do projeto.
    pub fn id_de(&self, referencia: ReferenciaObjeto) -> Option<u32> {
        self.objetos
            .iter()
            .find(|o| o.referencia == referencia)
            .map(|o| o.id)
    }

    /// Caixa envolvente de tudo (vazia se não há objetos).
    pub fn caixa(&self) -> Caixa3 {
        self.objetos
            .iter()
            .fold(Caixa3::VAZIA, |c, o| c.uniao(o.caixa))
    }

    /// Monta a cena de um projeto: uma caixa por chapa e uma malha por decoração cuja cena
    /// importada esteja em `importadas`.
    pub fn montar(projeto: &Projeto, importadas: &CenasImportadas) -> Self {
        let mut cena = CenaVista::vazia();
        for (id_chapa, chapa) in projeto.chapas().iter() {
            let Some(movel) = projeto.obter(chapa.movel) else {
                continue;
            };
            let t = movel.posicao.compor(&chapa.posicao);
            let cor = cor_da_chapa(projeto, chapa);
            let malha = MalhaMundo::caixa_orientada(
                &t,
                chapa.comprimento.mm(),
                chapa.largura.mm(),
                chapa.espessura.mm(),
                cor,
            );
            cena.adicionar(
                ReferenciaObjeto::Chapa {
                    chapa: id_chapa,
                    movel: chapa.movel,
                },
                chapa.nome_exibido().to_string(),
                malha,
            );
        }
        for (id_malha, objeto) in projeto.malhas().iter() {
            let Some(importada) = importadas.get(&objeto.recurso) else {
                continue;
            };
            let malha = malha_da_decoracao(importada, &objeto.posicao);
            if malha.triangulos.is_empty() {
                continue;
            }
            cena.adicionar(
                ReferenciaObjeto::Decoracao { malha: id_malha },
                objeto.nome.clone(),
                malha,
            );
        }
        cena
    }
}

/// Cor de uma chapa: a do material, ou um tom de madeira tirado do nome do material.
fn cor_da_chapa(projeto: &Projeto, chapa: &Chapa) -> [u8; 4] {
    match projeto.obter(chapa.material) {
        Some(m) => match m.cor {
            Some([r, g, b]) => [r, g, b, 255],
            None => cor_de_nome(&m.nome),
        },
        None => COR_PADRAO_CHAPA,
    }
}

const COR_PADRAO_CHAPA: [u8; 4] = [214, 184, 140, 255];

/// Tom de madeira estável a partir de um nome (para materiais sem cor).
fn cor_de_nome(nome: &str) -> [u8; 4] {
    if nome.trim().is_empty() {
        return COR_PADRAO_CHAPA;
    }
    // FNV-1a de 32 bits: estável entre execuções e plataformas.
    let mut h: u32 = 0x811c_9dc5;
    for b in nome.bytes() {
        h ^= u32::from(b);
        h = h.wrapping_mul(0x0100_0193);
    }
    let variacao = (h % 61) as i32 - 30;
    let c = |base: i32| (base + variacao).clamp(0, 255) as u8;
    [c(206), c(176), c(132), 255]
}

/// Matriz que leva um ponto do espaço do arquivo importado (em unidades do arquivo, com o
/// eixo "para cima" do arquivo) para milímetros com Z para cima, **sem** a posição do objeto.
fn matriz_de_unidade_e_eixo(importada: &CenaImportada) -> Mat4 {
    let s = importada.mm_por_unidade;
    use importador::cena::Eixo;
    // Colunas: imagens de X, Y, Z do arquivo.
    let (ex, ey, ez): (V3, V3, V3) = match importada.eixo_para_cima {
        Eixo::Z => ([s, 0.0, 0.0], [0.0, s, 0.0], [0.0, 0.0, s]),
        // Y para cima (glTF): (x, y, z) -> (x, -z, y).
        Eixo::Y => ([s, 0.0, 0.0], [0.0, 0.0, s], [0.0, -s, 0.0]),
        // X para cima: (x, y, z) -> (y, z, x).
        Eixo::X => ([0.0, 0.0, s], [s, 0.0, 0.0], [0.0, s, 0.0]),
    };
    [
        ex[0], ex[1], ex[2], 0.0, ey[0], ey[1], ey[2], 0.0, ez[0], ez[1], ez[2], 0.0, 0.0, 0.0,
        0.0, 1.0,
    ]
}

/// Caixa do modelo importado, em mm com Z para cima, **sem** a posição do objeto (como ele
/// ficaria com a transformação identidade). Serve para assentar a decoração no piso e ao
/// lado da obra. Vazia se o modelo não tem triângulos.
pub fn caixa_da_decoracao(importada: &CenaImportada) -> Caixa3 {
    malha_da_decoracao(importada, &Transformacao::identidade()).caixa()
}

fn malha_da_decoracao(importada: &CenaImportada, posicao: &Transformacao) -> MalhaMundo {
    let eixo = matriz_de_unidade_e_eixo(importada);
    let mut sopa: Vec<([V3; 3], [u8; 4])> = Vec::new();
    for no in &importada.nos {
        let Some(i) = no.malha else { continue };
        let Some(malha) = importada.malhas.get(i) else {
            continue;
        };
        let m = crate::matematica::multiplicar(&eixo, &no.matriz_global);
        for tri in &malha.triangulos {
            let cor = tri
                .material
                .and_then(|i| importada.materiais.get(i))
                .map(|m| {
                    let c = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
                    [c(m.cor_base[0]), c(m.cor_base[1]), c(m.cor_base[2]), 255]
                })
                .unwrap_or(COR_PADRAO_MALHA);
            let mut v = [[0.0; 3]; 3];
            for (k, p) in tri.posicoes.iter().enumerate() {
                v[k] = posicao.aplicar(transformar_ponto(&m, *p));
            }
            sopa.push((v, cor));
        }
    }
    MalhaMundo::de_sopa(sopa)
}

const COR_PADRAO_MALHA: [u8; 4] = [190, 192, 200, 255];

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn caixa_tem_oito_vertices_doze_triangulos_doze_arestas() {
        let m = MalhaMundo::caixa_orientada(
            &Transformacao::identidade(),
            100.0,
            50.0,
            18.0,
            [1, 2, 3, 255],
        );
        assert_eq!(m.posicoes.len(), 8);
        assert_eq!(m.triangulos.len(), 12);
        assert_eq!(m.arestas.len(), 12);
        let c = m.caixa();
        assert_eq!(c.min, [0.0, 0.0, 0.0]);
        assert_eq!(c.max, [100.0, 50.0, 18.0]);
    }

    #[test]
    fn caixa_respeita_a_transformacao() {
        let t = Transformacao::rotacao_z(90.0).com_translacao(1000.0, 0.0, 0.0);
        let m = MalhaMundo::caixa_orientada(&t, 100.0, 50.0, 18.0, [0, 0, 0, 255]);
        let c = m.caixa();
        // Rotação de 90° em Z: x local vira y do mundo, y local vira -x.
        assert!((c.min[0] - 950.0).abs() < 1e-9 && (c.max[0] - 1000.0).abs() < 1e-9);
        assert!((c.max[1] - 100.0).abs() < 1e-9);
    }

    #[test]
    fn normais_da_caixa_apontam_para_fora_ou_dentro_de_forma_consistente() {
        let m = MalhaMundo::caixa_orientada(&Transformacao::identidade(), 10.0, 10.0, 10.0, [0; 4]);
        let centro = [5.0, 5.0, 5.0];
        let sinais: Vec<bool> = (0..12)
            .map(|i| {
                let v = m.vertices_do_triangulo(i);
                dot(m.normal_do_triangulo(i), subtrair(v[0], centro)) > 0.0
            })
            .collect();
        assert!(sinais.iter().all(|s| *s), "todas para fora: {sinais:?}");
    }

    #[test]
    fn sopa_de_um_cubo_acha_so_as_doze_arestas() {
        let c = MalhaMundo::caixa_orientada(&Transformacao::identidade(), 10.0, 10.0, 10.0, [9; 4]);
        let sopa: Vec<_> = (0..12)
            .map(|i| (c.vertices_do_triangulo(i), [9; 4]))
            .collect();
        let m = MalhaMundo::de_sopa(sopa);
        assert_eq!(m.posicoes.len(), 8);
        assert_eq!(m.triangulos.len(), 12);
        // As diagonais das faces são planas (não aparecem); sobram as 12 arestas do cubo.
        assert_eq!(m.arestas.len(), 12);
    }

    #[test]
    fn sopa_ignora_triangulo_degenerado() {
        let m = MalhaMundo::de_sopa([
            ([[0.0; 3], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]], [0; 4]),
            ([[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]], [0; 4]),
        ]);
        assert_eq!(m.triangulos.len(), 1);
        // Triângulo solto: as três arestas são de contorno.
        assert_eq!(m.arestas.len(), 3);
    }

    #[test]
    fn ids_comecam_em_um_e_zero_e_nada() {
        let mut cena = CenaVista::vazia();
        let r = ReferenciaObjeto::Decoracao { malha: Id::novo() };
        let id = cena.adicionar(r, "a".into(), MalhaMundo::default());
        assert_eq!(id, 1);
        assert!(cena.objeto(0).is_none());
        assert!(cena.objeto(1).is_some());
        assert!(cena.objeto(2).is_none());
        assert_eq!(cena.id_de(r), Some(1));
    }

    #[test]
    fn cor_de_nome_e_estavel() {
        assert_eq!(cor_de_nome("MDF Branco"), cor_de_nome("MDF Branco"));
        assert_eq!(cor_de_nome(""), COR_PADRAO_CHAPA);
    }
}
