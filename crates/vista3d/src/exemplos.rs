//! Cenas de exemplo reutilizáveis: testes, bancada, capturas e o aplicativo.
//!
//! # A cozinha de teste
//!
//! [`cozinha_de_teste`] reproduz a cozinha de `cena.html` (o teste do render por IA, em three.js):
//! mesmas medidas, mesma câmera, mesmas cores. Lá o eixo para cima é o Y e a câmera olha para −Z;
//! aqui o eixo para cima é o Z, a câmera olha para +Y e a parede do fundo fica em Y = 3400.
//! Conversão: `(x, y, z)` do three.js vira `(x, 3400 − z, y)` em milímetros.
//!
//! O que é igual à referência: o ambiente de 4,2 × 3,4 × 2,7 m, a geladeira (com portas e
//! puxadores), o balcão de 6 módulos (gaveteiro de 3 gavetas, forno embutido), a bancada de granito
//! com cooktop e cuba, o painel, o azulejo, os armários aéreos de carvalho e as cores de cada
//! material. Cilindros (bocas do cooktop e torneira) têm 32 lados.
//!
//! O que é diferente, e por quê:
//!
//! - A **janela** da parede esquerda é uma abertura de verdade com caixilho (na referência era um
//!   painel colorido por cima da parede): o sol precisa entrar por ela. Sem vidro: o vidro, o
//!   espelho e a transparência são do PR 2.
//! - As **texturas** procedurais (veio, piso, granito, azulejo) ficam para o PR 2; por enquanto
//!   cada material tem a **cor média medida** na imagem `cozinha-albedo.png` da referência:
//!   carvalho (185, 145, 101), piso (206, 201, 191), granito (37, 38, 43) e azulejo (228, 230, 228).
//! - A rugosidade e o metálico de cada material são **estimados** (a referência não os tem).
//! - Sem as linhas de aresta pretas do modo de referência (elas existem nos modos de modelagem).

use modelo::{Id, Transformacao};

use crate::camera::CameraVista;
use crate::cena::{Aparencia, CenaVista, IdAparencia, MalhaMundo, ReferenciaObjeto};
use crate::matematica::{V3, cruz, normalizar, subtrair};
use crate::realista::sol::{Data, LocalEHora, OpcoesSol, OrigemDoSol};
use crate::realista::{OpcoesRealista, QualidadeRealista};

/// Profundidade do ambiente (eixo Y), em mm: a parede do fundo fica em Y = `PROFUNDIDADE_MM`.
pub const PROFUNDIDADE_MM: f64 = 3400.0;
/// Largura do ambiente (eixo X), em mm.
pub const LARGURA_MM: f64 = 4200.0;
/// Altura do pé-direito, em mm.
pub const ALTURA_MM: f64 = 2700.0;

/// Cores médias medidas na imagem `cozinha-albedo.png` da referência (sRGB).
pub const COR_MEDIA_CARVALHO: [u8; 3] = [185, 145, 101];
pub const COR_MEDIA_PISO: [u8; 3] = [206, 201, 191];
pub const COR_MEDIA_GRANITO: [u8; 3] = [37, 38, 43];
pub const COR_MEDIA_AZULEJO: [u8; 3] = [228, 230, 228];

/// Os materiais da cozinha, na ordem em que entram na tabela de aparências da cena.
struct Materiais {
    parede: IdAparencia,
    teto: IdAparencia,
    piso: IdAparencia,
    azulejo: IdAparencia,
    branco: IdAparencia,
    caixa: IdAparencia,
    rodape: IdAparencia,
    carvalho: IdAparencia,
    granito: IdAparencia,
    inox: IdAparencia,
    inox_escuro: IdAparencia,
    preto: IdAparencia,
    vidro_escuro: IdAparencia,
    boca: IdAparencia,
    botao: IdAparencia,
    caixilho: IdAparencia,
}

fn rgb_de_hex(h: u32) -> [u8; 3] {
    [(h >> 16) as u8, (h >> 8) as u8, h as u8]
}

struct Montador {
    cena: CenaVista,
    grupo: &'static str,
    m: Materiais,
}

impl Montador {
    fn novo() -> Self {
        let mut cena = CenaVista::vazia();
        let mut a = |nome: &str, cor: [u8; 3], rugosidade: f32, metalico: f32| {
            cena.adicionar_aparencia(Aparencia::opaca(nome, cor, rugosidade, metalico))
        };
        let m = Materiais {
            parede: a("Parede", rgb_de_hex(0xeeeae2), 0.90, 0.0),
            teto: a("Teto", rgb_de_hex(0xf6f4ef), 0.90, 0.0),
            piso: a("Piso (porcelanato)", COR_MEDIA_PISO, 0.45, 0.0),
            azulejo: a("Azulejo", COR_MEDIA_AZULEJO, 0.25, 0.0),
            branco: a("Frente branca", rgb_de_hex(0xf4f3ef), 0.45, 0.0),
            caixa: a("Caixa do móvel", rgb_de_hex(0xe9e7e1), 0.60, 0.0),
            rodape: a("Rodapé", rgb_de_hex(0x2b2b2d), 0.50, 0.0),
            carvalho: a("Carvalho", COR_MEDIA_CARVALHO, 0.55, 0.0),
            granito: a("Granito preto", COR_MEDIA_GRANITO, 0.25, 0.0),
            inox: a("Inox", rgb_de_hex(0xb9bcc0), 0.30, 1.0),
            inox_escuro: a("Inox escuro", rgb_de_hex(0x8d9196), 0.40, 1.0),
            preto: a("Plástico preto", rgb_de_hex(0x1c1c1e), 0.40, 0.0),
            vidro_escuro: a("Vitrocerâmica", rgb_de_hex(0x101114), 0.08, 0.0),
            boca: a("Boca do cooktop", rgb_de_hex(0x3a3b40), 0.50, 0.0),
            botao: a("Botão", rgb_de_hex(0x1c1c1e), 0.40, 0.0),
            caixilho: a("Caixilho", rgb_de_hex(0xfafafa), 0.50, 0.0),
        };
        Montador {
            cena,
            grupo: "Parede",
            m,
        }
    }

    fn cor_de(&self, id: IdAparencia) -> [u8; 4] {
        self.cena
            .aparencia(id)
            .map_or([200, 200, 200, 255], |a| a.cor_base)
    }

    /// Caixa em metros nas coordenadas do three.js (x, y para cima, z para a câmera), levada ao
    /// nosso sistema (mm, Z para cima, parede do fundo em Y = 3400).
    #[allow(clippy::too_many_arguments)]
    fn caixa(
        &mut self,
        x0: f64,
        x1: f64,
        y0: f64,
        y1: f64,
        z0: f64,
        z1: f64,
        material: IdAparencia,
    ) {
        let (mn, mx) = (
            [x0 * 1000.0, PROFUNDIDADE_MM - z1 * 1000.0, y0 * 1000.0],
            [x1 * 1000.0, PROFUNDIDADE_MM - z0 * 1000.0, y1 * 1000.0],
        );
        let t = Transformacao::translacao(mn[0], mn[1], mn[2]);
        let malha = MalhaMundo::caixa_orientada(
            &t,
            mx[0] - mn[0],
            mx[1] - mn[1],
            mx[2] - mn[2],
            self.cor_de(material),
        )
        .com_aparencia(material);
        self.adicionar(malha);
    }

    fn adicionar(&mut self, malha: MalhaMundo) {
        let nome = format!("{} {}", self.grupo, self.cena.objetos.len() + 1);
        self.cena.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            nome,
            malha,
        );
    }

    /// Cilindro entre dois pontos (metros, nas coordenadas do three.js), com tampas.
    fn cilindro(&mut self, a: V3, b: V3, raio: f64, material: IdAparencia) {
        let para_nosso = |p: V3| {
            [
                p[0] * 1000.0,
                PROFUNDIDADE_MM - p[2] * 1000.0,
                p[1] * 1000.0,
            ]
        };
        let (a, b) = (para_nosso(a), para_nosso(b));
        let eixo = normalizar(subtrair(b, a));
        let ajuda = if eixo[2].abs() < 0.9 {
            [0.0, 0.0, 1.0]
        } else {
            [1.0, 0.0, 0.0]
        };
        let u = normalizar(cruz(eixo, ajuda));
        let v = cruz(eixo, u);
        let r = raio * 1000.0;
        const LADOS: usize = 32;
        let anel = |c: V3, k: usize| {
            let ang = std::f64::consts::TAU * k as f64 / LADOS as f64;
            [
                c[0] + r * (ang.cos() * u[0] + ang.sin() * v[0]),
                c[1] + r * (ang.cos() * u[1] + ang.sin() * v[1]),
                c[2] + r * (ang.cos() * u[2] + ang.sin() * v[2]),
            ]
        };
        let cor = self.cor_de(material);
        let mut sopa: Vec<([V3; 3], [u8; 4], IdAparencia)> = Vec::new();
        for k in 0..LADOS {
            let (p0, p1) = (anel(a, k), anel(a, (k + 1) % LADOS));
            let (q0, q1) = (anel(b, k), anel(b, (k + 1) % LADOS));
            sopa.push(([p0, p1, q1], cor, material));
            sopa.push(([p0, q1, q0], cor, material));
            sopa.push(([a, p1, p0], cor, material));
            sopa.push(([b, q0, q1], cor, material));
        }
        self.adicionar(MalhaMundo::de_sopa_com_aparencia(sopa));
    }
}

/// A cozinha de teste (ver o [módulo](self)). Medidas em mm, Z para cima, o ambiente ocupa
/// `[0, 4200] × [0, 3400] × [0, 2700]` (mais as espessuras das paredes, fora dele).
pub fn cozinha_de_teste() -> CenaVista {
    let mut c = Montador::novo();
    let (l, p, h) = (
        LARGURA_MM / 1000.0,
        PROFUNDIDADE_MM / 1000.0,
        ALTURA_MM / 1000.0,
    );
    let m = |c: &Montador| (c.m.parede, c.m.teto, c.m.piso);
    let (parede, teto, piso) = m(&c);

    // ---------- ambiente ----------
    c.grupo = "Piso";
    c.caixa(0.0, l, -0.05, 0.0, 0.0, p, piso);
    c.grupo = "Parede";
    c.caixa(0.0, l, 0.0, h, -0.05, 0.0, parede); // fundo
    c.caixa(l, l + 0.05, 0.0, h, 0.0, p, parede); // direita
    c.caixa(0.0, l, h, h + 0.05, 0.0, p, teto);
    // Parede esquerda com a abertura da janela: y de 1,0 a 2,1 e z de 1,3 a 2,5.
    c.caixa(-0.05, 0.0, 0.0, 1.0, 0.0, p, parede);
    c.caixa(-0.05, 0.0, 2.1, h, 0.0, p, parede);
    c.caixa(-0.05, 0.0, 1.0, 2.1, 0.0, 1.3, parede);
    c.caixa(-0.05, 0.0, 1.0, 2.1, 2.5, p, parede);
    c.grupo = "Janela";
    let caixilho = c.m.caixilho;
    c.caixa(-0.01, 0.02, 1.0, 1.06, 1.3, 2.5, caixilho); // peitoril
    c.caixa(-0.01, 0.02, 2.04, 2.1, 1.3, 2.5, caixilho); // verga
    c.caixa(-0.01, 0.02, 1.06, 2.04, 1.3, 1.36, caixilho);
    c.caixa(-0.01, 0.02, 1.06, 2.04, 2.44, 2.5, caixilho);
    c.caixa(-0.01, 0.02, 1.06, 2.04, 1.88, 1.92, caixilho); // montante central
    c.grupo = "Azulejo";
    let azulejo = c.m.azulejo;
    c.caixa(0.95, 3.95, 0.91, 1.45, 0.0, 0.012, azulejo);

    // ---------- geladeira ----------
    c.grupo = "Geladeira";
    let (inox, inox_esc) = (c.m.inox, c.m.inox_escuro);
    c.caixa(0.12, 0.87, 0.02, 1.92, 0.03, 0.72, inox);
    c.caixa(0.125, 0.865, 0.76, 1.915, 0.72, 0.74, inox); // porta de cima
    c.caixa(0.125, 0.865, 0.025, 0.745, 0.72, 0.74, inox); // porta de baixo
    c.caixa(0.80, 0.83, 1.00, 1.55, 0.74, 0.78, inox_esc); // puxador de cima
    c.caixa(0.80, 0.83, 0.30, 0.68, 0.74, 0.78, inox_esc); // puxador de baixo

    // ---------- balcão ----------
    c.grupo = "Balcão";
    let (x0, x1, prof, alt, n) = (0.95, 3.95, 0.58, 0.87, 6usize);
    let modulo = (x1 - x0) / n as f64;
    let (rodape, caixa, branco, preto) = (c.m.rodape, c.m.caixa, c.m.branco, c.m.preto);
    c.caixa(x0 + 0.02, x1 - 0.02, 0.0, 0.10, 0.04, prof - 0.06, rodape);
    c.caixa(x0, x1, 0.10, alt, 0.02, prof, caixa);
    let folga = 0.004;
    for i in 0..n {
        let a = x0 + i as f64 * modulo + folga;
        let b = x0 + (i + 1) as f64 * modulo - folga;
        let (zf, zt) = (prof, prof + 0.018);
        match i {
            1 => {
                // Gaveteiro de 3 gavetas.
                for (y0, y1) in [(0.10, 0.40), (0.40, 0.64), (0.64, alt)] {
                    c.caixa(a, b, y0 + folga, y1 - folga, zf, zt, branco);
                    c.caixa(
                        a + 0.12,
                        b - 0.12,
                        y1 - 0.065,
                        y1 - 0.05,
                        zt,
                        zt + 0.028,
                        preto,
                    );
                }
            }
            3 => {
                // Forno embutido.
                c.caixa(a, b, 0.10 + folga, 0.24, zf, zt, branco);
                c.grupo = "Forno";
                let (vidro, botao) = (c.m.vidro_escuro, c.m.botao);
                c.caixa(a, b, 0.24 + folga, alt - folga, zf, zt, inox);
                c.caixa(a + 0.045, b - 0.045, 0.31, 0.70, zt, zt + 0.004, vidro);
                c.caixa(a + 0.05, b - 0.05, 0.745, 0.765, zt, zt + 0.035, inox_esc);
                for k in 0..3 {
                    let kx = a + 0.10 + k as f64 * 0.12;
                    c.caixa(kx, kx + 0.03, 0.80, 0.83, zt, zt + 0.015, botao);
                }
                c.grupo = "Balcão";
            }
            _ => {
                c.caixa(a, b, 0.10 + folga, alt - folga, zf, zt, branco);
                c.caixa(
                    a + 0.10,
                    b - 0.10,
                    alt - 0.075,
                    alt - 0.06,
                    zt,
                    zt + 0.028,
                    preto,
                );
            }
        }
    }

    // ---------- bancada, cooktop e cuba ----------
    c.grupo = "Bancada";
    let granito = c.m.granito;
    c.caixa(
        x0 - 0.01,
        x1 + 0.01,
        alt,
        alt + 0.04,
        0.0,
        prof + 0.04,
        granito,
    );
    let yb = alt + 0.04;
    c.grupo = "Cooktop";
    let (cx0, cx1) = (x0 + 3.0 * modulo - 0.06, x0 + 4.0 * modulo + 0.06);
    let (vidro, boca) = (c.m.vidro_escuro, c.m.boca);
    c.caixa(cx0, cx1, yb, yb + 0.006, 0.09, 0.50, vidro);
    for (px, pz, r) in [
        (0.30, 0.19, 0.075),
        (0.72, 0.19, 0.055),
        (0.30, 0.40, 0.055),
        (0.72, 0.40, 0.075),
    ] {
        let cx = cx0 + (cx1 - cx0) * px;
        let cz = 0.09 + 0.41 * ((pz - 0.19) / 0.21 * 0.5 + 0.25);
        c.cilindro([cx, yb + 0.006, cz], [cx, yb + 0.010, cz], r, boca);
    }
    c.grupo = "Cuba";
    let sx0 = x0 + 4.0 * modulo + 0.25;
    let sx1 = sx0 + 0.50;
    c.caixa(sx0, sx1, yb, yb + 0.004, 0.10, 0.48, inox);
    c.caixa(
        sx0 + 0.03,
        sx1 - 0.03,
        yb + 0.004,
        yb + 0.006,
        0.13,
        0.45,
        inox_esc,
    );
    let tx = (sx0 + sx1) / 2.0;
    c.cilindro([tx, yb, 0.06], [tx, yb + 0.30, 0.06], 0.018, inox);
    // Bico: horizontal, ao longo de z (de 0,06 a 0,26), na altura yb + 0,29.
    c.cilindro([tx, yb + 0.29, 0.06], [tx, yb + 0.29, 0.26], 0.013, inox);

    // ---------- armários aéreos e painel ----------
    c.grupo = "Aéreos";
    let (ay0, ay1, ap) = (1.45, 2.15, 0.35);
    let carvalho = c.m.carvalho;
    c.caixa(x0, x1, ay0, ay1, 0.0, ap, caixa);
    for i in 0..n {
        let a = x0 + i as f64 * modulo + folga;
        let b = x0 + (i + 1) as f64 * modulo - folga;
        c.caixa(a, b, ay0 + folga, ay1 - folga, ap, ap + 0.018, carvalho);
        let px = if i % 2 == 0 { b - 0.045 } else { a + 0.03 };
        c.caixa(
            px,
            px + 0.015,
            ay0 + 0.04,
            ay0 + 0.16,
            ap + 0.018,
            ap + 0.045,
            preto,
        );
    }
    c.grupo = "Painel";
    c.caixa(x1 + 0.012, x1 + 0.03, 0.0, ay1, 0.0, prof + 0.04, carvalho);

    c.cena
}

/// A câmera da referência: olho em (2,55; 1,50; 3,32) m e alvo em (2,15; 1,08; 0) m nas
/// coordenadas do three.js, campo de visão vertical de 52°, planos em 0,1 m e 50 m.
pub fn camera_da_cozinha() -> CameraVista {
    CameraVista {
        olho: [2550.0, PROFUNDIDADE_MM - 3320.0, 1500.0],
        alvo: [2150.0, PROFUNDIDADE_MM, 1080.0],
        cima: [0.0, 0.0, 1.0],
        projecao: crate::Projecao::Perspectiva {
            campo_de_visao: 52.0,
        },
        perto: 100.0,
        longe: 50_000.0,
    }
}

/// Opções do Realista para a cozinha de teste numa hora do dia (hora local decimal).
///
/// O lugar é São Paulo (−23,55°, −46,63°, UTC−3), no solstício de inverno (21 de junho, sol ao norte e
/// baixo). O **norte do projeto** é 90°: o norte aponta para −X, então a janela da parede
/// esquerda é voltada para o norte e o sol entra por ela (de manhã vindo do nordeste, à tarde do
/// noroeste). A luz de ambiente do céu vai a 35 % (é um interior fechado e o modelo não sabe
/// quanto céu cada ponto vê); a exposição é de EV 12,5.
pub fn opcoes_da_cozinha(hora_local: f64, qualidade: QualidadeRealista) -> OpcoesRealista {
    OpcoesRealista {
        qualidade,
        sol: OpcoesSol {
            origem: OrigemDoSol::Geografica(LocalEHora {
                data: Data {
                    ano: 2026,
                    mes: 6,
                    dia: 21,
                },
                hora_local,
                fuso_horas: -3.0,
                latitude_graus: -23.55,
                longitude_graus: -46.63,
            }),
            norte_graus: 90.0,
            ..OpcoesSol::default()
        },
        intensidade_ceu: 0.35,
        exposicao_ev: 12.5,
        ..OpcoesRealista::default()
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn a_cozinha_tem_as_medidas_da_referencia() {
        let c = cozinha_de_teste();
        let caixa = c.caixa();
        // Ambiente: de -50 mm (parede esquerda) a 4250 (direita) em X; piso a -50; teto a 2750.
        assert!(
            (caixa.min[0] + 50.0).abs() < 1e-6 && (caixa.max[0] - 4250.0).abs() < 1e-6,
            "{caixa:?}"
        );
        assert!((caixa.min[2] + 50.0).abs() < 1e-6 && (caixa.max[2] - 2750.0).abs() < 1e-6);
        // Parede do fundo em Y = 3400 (mais 50 de espessura); a frente do ambiente em Y = 0.
        assert!((caixa.max[1] - 3450.0).abs() < 1e-6 && caixa.min[1].abs() < 1e-6);
        // Muitos objetos, todos com aparência, e ids de 1 a n.
        assert!(c.objetos.len() > 60, "{}", c.objetos.len());
        assert!(c.objetos.iter().all(|o| !o.malha.aparencias.is_empty()));
        assert_eq!(c.objetos.last().map(|o| o.id), Some(c.objetos.len() as u32));
    }

    #[test]
    fn a_geladeira_o_balcao_e_a_bancada_tem_as_medidas_certas() {
        let c = cozinha_de_teste();
        let caixa_de = |prefixo: &str| {
            c.objetos
                .iter()
                .filter(|o| o.nome.starts_with(prefixo))
                .fold(crate::Caixa3::VAZIA, |a, o| a.uniao(o.caixa))
        };
        let g = caixa_de("Geladeira");
        // x de 120 a 870 mm; altura até 1920 mm; z (three) de 30 a 780 mm vira Y de 2620 a 3370.
        assert!((g.min[0] - 120.0).abs() < 1e-6 && (g.max[0] - 870.0).abs() < 1e-6);
        assert!((g.max[2] - 1920.0).abs() < 1e-6);
        assert!(
            (g.max[1] - 3370.0).abs() < 1e-6 && (g.min[1] - 2620.0).abs() < 1e-6,
            "{g:?}"
        );
        let b = caixa_de("Bancada");
        // Bancada: 3020 mm de comprimento, 40 mm de espessura, a 870 mm do chão.
        assert!((b.max[0] - b.min[0] - 3020.0).abs() < 1e-6);
        assert!((b.min[2] - 870.0).abs() < 1e-6 && (b.max[2] - 910.0).abs() < 1e-6);
        let a = caixa_de("Aéreos");
        assert!(
            (a.min[2] - 1450.0).abs() < 1e-6 && (a.max[2] - 2150.0).abs() < 1e-6,
            "{a:?}"
        );
    }

    #[test]
    fn as_cores_medias_dos_materiais_com_textura_sao_as_medidas_na_referencia() {
        let c = cozinha_de_teste();
        let cor = |nome: &str| {
            c.aparencias
                .iter()
                .find(|a| a.nome.starts_with(nome))
                .map(|a| a.cor_base)
        };
        assert_eq!(cor("Carvalho"), Some([185, 145, 101, 255]));
        assert_eq!(cor("Piso"), Some([206, 201, 191, 255]));
        assert_eq!(cor("Granito"), Some([37, 38, 43, 255]));
        assert_eq!(cor("Azulejo"), Some([228, 230, 228, 255]));
        assert_eq!(cor("Parede"), Some([0xee, 0xea, 0xe2, 255]));
        // O inox é metal; o resto é dielétrico.
        let inox = c.aparencias.iter().find(|a| a.nome == "Inox").unwrap();
        assert_eq!(inox.metalico, 1.0);
        assert_eq!(c.aparencias.iter().filter(|a| a.metalico > 0.5).count(), 2);
    }

    #[test]
    fn a_camera_e_a_da_referencia() {
        let cam = camera_da_cozinha();
        assert_eq!(cam.olho, [2550.0, 80.0, 1500.0]);
        assert_eq!(cam.alvo, [2150.0, 3400.0, 1080.0]);
        assert_eq!(
            cam.projecao,
            crate::Projecao::Perspectiva {
                campo_de_visao: 52.0
            }
        );
        // O alvo cai no meio da imagem.
        let (x, y, _) = cam.projetar(cam.alvo, 1280.0, 720.0).expect("projeta");
        assert!((x - 640.0).abs() < 1e-6 && (y - 360.0).abs() < 1e-6);
    }

    #[test]
    fn a_janela_e_uma_abertura_e_o_sol_de_inverno_entra_por_ela() {
        let c = cozinha_de_teste();
        // Nenhuma chapa da parede esquerda cobre a janela (y de 1000 a 2100 mm, z de 1300 a 2500 do
        // three.js = Y de 900 a 2100 aqui).
        let tapa = c
            .objetos
            .iter()
            .filter(|o| o.nome.starts_with("Parede"))
            .any(|o| {
                o.caixa.max[0] <= 1e-9
                    && o.caixa.min[0] < 0.0
                    && o.caixa.min[2] < 1050.0
                    && o.caixa.max[2] > 1050.0
                    && o.caixa.min[1] < 1500.0
                    && o.caixa.max[1] > 1500.0
            });
        assert!(!tapa, "há parede na janela");
        // Ao meio-dia de inverno o sol está ao norte (−X no projeto) e baixo: entra pela janela.
        let o = opcoes_da_cozinha(12.0, QualidadeRealista::navegacao());
        let d = o.sol.direcao_para_o_sol();
        assert!(d[0] < -0.5 && d[2] > 0.3 && d[2] < 0.9, "{d:?}");
        assert!(o.sol.sol_visivel());
    }
}
