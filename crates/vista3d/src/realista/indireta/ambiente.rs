//! As fontes de luz do caminho: sol, céu e luzes artificiais, tiradas das mesmas [`OpcoesRealista`]
//! da fase A e nas **mesmas unidades** (lux para o sol e as luzes, cd/m² para o céu; a exposição só
//! entra ao gravar a imagem).
//!
//! - **Sol**: a direção e a iluminância (por canal) que a fase A usa em `render.rs`
//!   (`OpcoesSol::direcao_para_o_sol`, `iluminancia_do_sol`, a `intensidade` das opções), com o
//!   disco de `COS_RAIO_DO_SOL`. Sem sol (abaixo do horizonte ou desligado), não há luz direta
//!   dele.
//! - **Céu**: uma tabela equirretangular de radiância ([`TabelaDoCeu`]), a mesma que a fase A
//!   assa para o fundo (`EQUIRRET_PROCEDURAL`, 512 x 256; céu procedural de Preetham ou HDR, com o
//!   giro e o corte de brilho do ambiente). A tabela existe para o B2: o WGSL a lê com
//!   `textureSampleLevel` bilinear, e a CPU a amostra com a mesma conta ([`TabelaDoCeu::amostrar`]).
//!   A tabela é a radiância **física** do céu: o caminho **não** aplica a `intensidade_ceu` das
//!   opções (ela compensa a falta de iluminação global na fase A; ver "O céu" em
//!   [`caminho`](super::caminho) e [`composicao`](super::composicao)).
//! - **Luzes**: a tabela de 4 vetores por luz que a fase A sobe para a GPU
//!   ([`LuzesPreparadas::texels`](crate::realista::luzes::LuzesPreparadas::texels)), com as posições
//!   relativas à origem da BVH. A CPU a decodifica como o WGSL (`luz_da_tabela`), então o B2 sobe
//!   os mesmos números.

use crate::matematica::V3;
use crate::realista::ceu::{self, Ceu, CeuPreetham, TURBIDEZ_PADRAO, uv_equirretangular};
use crate::realista::ibl::BRILHO_MAXIMO_AMBIENTE;
use crate::realista::luzes::{limiar_para_ev, preparar_com_limiar};
use crate::realista::memoria::EQUIRRET_PROCEDURAL;
use crate::realista::opcoes::OpcoesRealista;
use crate::realista::render::COS_RAIO_DO_SOL;
use crate::realista::sol::iluminancia_do_sol;

use super::vetor::{V, escalar};

/// Largura padrão da tabela do céu (a da equirretangular do céu procedural da fase A).
pub const LARGURA_DO_CEU: usize = EQUIRRET_PROCEDURAL.0 as usize;

/// O sol: direção **para** ele, iluminância (lux, plano perpendicular, por canal) e o cosseno do
/// raio angular do disco.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SolPlano {
    pub direcao: V,
    pub lux: V,
    pub cos_raio: f32,
}

/// Uma luz como a tabela da GPU a guarda (4 vetores; ver `LuzesPreparadas::texels`).
pub type LuzDaTabela = [[f32; 4]; 4];

/// Radiância do céu numa grade equirretangular (cd/m², RGB linear): `u` é o azimute (0,5 = +Y, no
/// sentido horário visto de cima), `v` a elevação (0 em cima).
#[derive(Clone, Debug, PartialEq)]
pub struct TabelaDoCeu {
    pub largura: usize,
    pub altura: usize,
    pub texels: Vec<V>,
}

impl TabelaDoCeu {
    /// Uma cor só em todas as direções (o "forno" dos testes).
    pub fn uniforme(radiancia: V) -> Self {
        TabelaDoCeu {
            largura: 2,
            altura: 2,
            texels: vec![radiancia; 4],
        }
    }

    /// Assa `radiancia(direção)` (a direção do mundo, unitária) numa grade `largura x altura`, no
    /// centro de cada texel, limitada a [`BRILHO_MAXIMO_AMBIENTE`] por canal (o sol vem das opções,
    /// não do HDR).
    pub fn assar(largura: usize, altura: usize, radiancia: &dyn Fn(V3) -> [f32; 3]) -> Self {
        let mut texels = Vec::with_capacity(largura * altura);
        for y in 0..altura {
            let el = (0.5 - (y as f64 + 0.5) / altura as f64) * std::f64::consts::PI;
            for x in 0..largura {
                let az = ((x as f64 + 0.5) / largura as f64 - 0.5) * std::f64::consts::TAU;
                let d = [az.sin() * el.cos(), az.cos() * el.cos(), el.sin()];
                let r = radiancia(d);
                texels.push([
                    r[0].clamp(0.0, BRILHO_MAXIMO_AMBIENTE),
                    r[1].clamp(0.0, BRILHO_MAXIMO_AMBIENTE),
                    r[2].clamp(0.0, BRILHO_MAXIMO_AMBIENTE),
                ]);
            }
        }
        TabelaDoCeu {
            largura,
            altura,
            texels,
        }
    }

    /// A radiância na direção unitária `d`: filtro bilinear, com a volta em `u` e a borda em `v`
    /// (o `sampler` de `ClampToEdge` com repetição em `u` que o WGSL usará).
    pub fn amostrar(&self, d: V) -> V {
        let (u, v) = uv_equirretangular([f64::from(d[0]), f64::from(d[1]), f64::from(d[2])], 0.0);
        let fx = u * self.largura as f32 - 0.5;
        let fy = (v * self.altura as f32 - 0.5).clamp(0.0, (self.altura - 1) as f32);
        let (x0, y0) = (fx.floor(), fy.floor());
        let (tx, ty) = (fx - x0, fy - y0);
        let l = self.largura as i64;
        let xa = (x0 as i64).rem_euclid(l) as usize;
        let xb = (x0 as i64 + 1).rem_euclid(l) as usize;
        let (ya, yb) = (y0 as usize, (y0 as usize + 1).min(self.altura - 1));
        let t = |x: usize, y: usize| self.texels[y * self.largura + x];
        let mut r = [0.0f32; 3];
        for (c, saida) in r.iter_mut().enumerate() {
            let a = t(xa, ya)[c] * (1.0 - tx) + t(xb, ya)[c] * tx;
            let b = t(xa, yb)[c] * (1.0 - tx) + t(xb, yb)[c] * tx;
            *saida = a * (1.0 - ty) + b * ty;
        }
        r
    }
}

/// Tudo o que ilumina a cena, pronto para o caminho de luz.
#[derive(Clone, Debug, PartialEq)]
pub struct FontesDeLuz {
    pub sol: Option<SolPlano>,
    pub ceu: TabelaDoCeu,
    /// `OpcoesRealista::intensidade_ceu`: a compensação da **fase A** (a luz de ambiente dela, sem
    /// oclusão e sem iluminação global). O caminho de luz **não a usa** (o céu traçado é físico);
    /// fica aqui para o B2 compor o ambiente da fase A (modo em movimento) com os mesmos números.
    pub intensidade_ceu: f32,
    pub luzes: Vec<LuzDaTabela>,
}

impl FontesDeLuz {
    /// Sem nenhuma luz (céu preto, sem sol): só a emissão dos materiais ilumina.
    pub fn apagada() -> Self {
        FontesDeLuz {
            sol: None,
            ceu: TabelaDoCeu::uniforme([0.0; 3]),
            intensidade_ceu: 1.0,
            luzes: Vec::new(),
        }
    }

    /// As fontes das opções do Realista. `origem` é a da BVH ([`BvhPlana::origem`](super::bvh::BvhPlana::origem)):
    /// as posições das luzes ficam relativas a ela. `largura_do_ceu` é a da tabela do céu (a fase
    /// A usa 512; a altura é metade).
    pub fn de_opcoes(opcoes: &OpcoesRealista, origem: V3, largura_do_ceu: usize) -> Self {
        let (_, altura_sol) = opcoes.sol.azimute_e_altura();
        let direcao_sol = opcoes.sol.direcao_para_o_sol();
        let turbidez = match opcoes.ceu {
            Ceu::Procedural { turbidez } => turbidez,
            _ => TURBIDEZ_PADRAO,
        };
        let lux_cru = iluminancia_do_sol(altura_sol, turbidez);
        let intensidade = opcoes.sol.intensidade.max(0.0);
        let sol = opcoes.sol.sol_visivel().then(|| SolPlano {
            direcao: [
                direcao_sol[0] as f32,
                direcao_sol[1] as f32,
                direcao_sol[2] as f32,
            ],
            lux: escalar(lux_cru, intensidade),
            cos_raio: COS_RAIO_DO_SOL,
        });

        let largura = largura_do_ceu.max(8);
        let altura = (largura / 2).max(4);
        let ceu = match &opcoes.ceu {
            Ceu::Procedural { turbidez } => {
                let preetham = CeuPreetham::novo(direcao_sol, *turbidez, lux_cru);
                TabelaDoCeu::assar(largura, altura, &|d| preetham.radiancia(d))
            }
            Ceu::HdrEmbutido | Ceu::Hdr(_) => {
                let imagem = match &opcoes.ceu {
                    Ceu::Hdr(h) => h.as_ref(),
                    _ => ceu::hdr_embutido(),
                };
                // Reduzida (por média de blocos) para a grade não cintilar com um detalhe claro.
                let reduzida = imagem.reduzida_para(largura);
                let rot = opcoes.rotacao_ceu_graus;
                TabelaDoCeu::assar(largura, altura, &|d| ceu::radiancia_hdr(&reduzida, d, rot))
            }
        };

        // As luzes, no mesmo critério de alcance da fase A (a exposição define o limiar).
        let preparadas = preparar_com_limiar(
            &opcoes.luzes,
            limiar_para_ev(f64::from(opcoes.exposicao_ev)),
        );
        let texels = preparadas.texels(origem, &[]);
        let luzes = (0..preparadas.luzes.len())
            .map(|k| {
                let t = &texels[k * 16..k * 16 + 16];
                [
                    [t[0], t[1], t[2], t[3]],
                    [t[4], t[5], t[6], t[7]],
                    [t[8], t[9], t[10], t[11]],
                    [t[12], t[13], t[14], t[15]],
                ]
            })
            .collect();
        FontesDeLuz {
            sol,
            ceu,
            intensidade_ceu: opcoes.intensidade_ceu.max(0.0),
            luzes,
        }
    }

    /// A radiância **física** do céu vista na direção `d` (sem a `intensidade_ceu`).
    #[inline]
    pub fn ceu_na_direcao(&self, d: V) -> V {
        self.ceu.amostrar(d)
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::realista::sol::{OpcoesSol, OrigemDoSol};

    #[test]
    fn a_tabela_uniforme_devolve_a_mesma_cor_em_toda_direcao() {
        let t = TabelaDoCeu::uniforme([1.0, 2.0, 3.0]);
        for d in [
            [0.0, 0.0, 1.0],
            [0.0, 1.0, 0.0],
            [-0.6, 0.0, -0.8],
            [1.0, 0.0, 0.0],
        ] {
            let r = t.amostrar(d);
            assert!(
                (r[0] - 1.0).abs() < 1e-6 && (r[1] - 2.0).abs() < 1e-6 && (r[2] - 3.0).abs() < 1e-6
            );
        }
    }

    #[test]
    fn o_ceu_assado_confere_com_a_funcao_nos_centros_dos_texels() {
        let mut o = OpcoesRealista::default();
        o.sol.origem = OrigemDoSol::Manual {
            azimute_graus: 120.0,
            altura_graus: 40.0,
        };
        let f = FontesDeLuz::de_opcoes(&o, [0.0; 3], 64);
        let preetham = CeuPreetham::novo(o.sol.direcao_para_o_sol(), TURBIDEZ_PADRAO, [0.0; 3]);
        // No centro de um texel a amostra bilinear é o próprio texel.
        let (x, y) = (20usize, 8usize);
        let (az, el) = (
            ((x as f64 + 0.5) / 64.0 - 0.5) * std::f64::consts::TAU,
            (0.5 - (y as f64 + 0.5) / 32.0) * std::f64::consts::PI,
        );
        let d = [az.sin() * el.cos(), az.cos() * el.cos(), el.sin()];
        let esperado = preetham.radiancia(d);
        let obtido = f.ceu.amostrar([d[0] as f32, d[1] as f32, d[2] as f32]);
        for c in 0..3 {
            assert!(
                (obtido[c] - esperado[c]).abs() <= 0.02 * esperado[c].max(1.0),
                "{obtido:?} {esperado:?}"
            );
        }
        assert!(f.sol.is_some());
    }

    #[test]
    fn sol_desligado_ou_abaixo_do_horizonte_nao_gera_luz_direta() {
        let mut o = OpcoesRealista {
            sol: OpcoesSol {
                ligado: false,
                ..OpcoesSol::default()
            },
            ..OpcoesRealista::default()
        };
        assert!(FontesDeLuz::de_opcoes(&o, [0.0; 3], 32).sol.is_none());
        o.sol = OpcoesSol {
            origem: OrigemDoSol::Manual {
                azimute_graus: 0.0,
                altura_graus: -10.0,
            },
            ..OpcoesSol::default()
        };
        assert!(FontesDeLuz::de_opcoes(&o, [0.0; 3], 32).sol.is_none());
    }

    #[test]
    fn as_luzes_vem_da_tabela_da_fase_a_com_a_posicao_relativa_a_origem() {
        use crate::realista::luzes::Luz;
        let o = OpcoesRealista {
            luzes: vec![Luz::pontual([1500.0, 2500.0, 2000.0], 800.0, 3000.0)],
            ..OpcoesRealista::default()
        };
        let f = FontesDeLuz::de_opcoes(&o, [1000.0, 2000.0, 1000.0], 32);
        assert_eq!(f.luzes.len(), 1);
        assert_eq!(f.luzes[0][0], [500.0, 500.0, 1000.0, 0.0]);
        assert!(f.luzes[0][1][0] > 0.0 && f.luzes[0][1][3] > 0.0);
    }
}
