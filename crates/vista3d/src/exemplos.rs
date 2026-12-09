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
//!   painel colorido por cima da parede): o sol precisa entrar por ela. O vão não tem vidro (um
//!   vidro claro quase não mudaria o quadro e custaria um passe transparente a mais).
//! - As **texturas** são geradas por código (PR 2) a partir das de `cena.html`: carvalho com o veio
//!   na vertical nos aéreos e no painel, granito preto, azulejo de 214 x 108 mm com rejunte, piso de
//!   600 x 600 mm e inox escovado na geladeira, no forno e na cuba. Cada material mantém a **cor
//!   média medida** na imagem `cozinha-albedo.png` da referência como cor de reserva:
//!   carvalho (185, 145, 101), piso (206, 201, 191), granito (37, 38, 43) e azulejo (228, 230, 228).
//! - O **vidro do forno** é vidro de verdade (passe transparente) sobre um fundo preto; a
//!   vitrocerâmica do cooktop segue opaca, só brilhante.
//! - [`luzes_da_cozinha`]: uma **fita de LED** sob os armários aéreos e **2 spots** no teto, com
//!   posições **estimadas** (a referência não tem luz artificial): a fita de 800 lm/m a 3000 K corre
//!   de x = 980 a 3920 mm, a 20 mm da frente da caixa do armário (z = 330 mm no three.js),
//!   emitindo para baixo; os spots de 900 lm, 3000 K e 60° (a intensidade cai a 50 % nessa abertura)
//!   ficam no teto em x = 1700 e 3200 mm, a 650 mm da parede do fundo, apontados para baixo.
//! - A rugosidade e o metálico de cada material são **estimados** (a referência não os tem).
//! - Sem as linhas de aresta pretas do modo de referência (elas existem nos modos de modelagem).

mod apartamento;
mod cornell;
pub use apartamento::*;
pub use cornell::*;

use modelo::{Id, Transformacao};

use crate::camera::CameraVista;
use crate::cena::{
    Aparencia, CenaVista, EixoLocal, IdAparencia, MalhaMundo, PapelIa, ReferenciaObjeto, TipoIa,
};
use crate::matematica::{V3, cruz, normalizar, subtrair};
use crate::realista::sol::{Data, LocalEHora, OpcoesSol, OrigemDoSol};
use crate::realista::texturas::TexturaCena;
use crate::realista::{Luz, OpcoesRealista, QualidadeRealista};
use modelo::PadraoMaterial;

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

/// Os grupos da cozinha na ordem do protótipo (`GRUPOS` de `conferir.py`, sem o `vazio`), para o
/// `-grupos.png` coincidir com o `cozinha-ids.png` dele (cinza = posição + 1, vezes 20).
pub const GRUPOS_DO_PROTOTIPO: [&str; 12] = [
    "Parede",
    "Piso",
    "Azulejo",
    "Janela",
    "Geladeira",
    "Balcão",
    "Forno",
    "Bancada",
    "Cooktop",
    "Cuba",
    "Aéreos",
    "Painel",
];

/// Os grupos que são a envoltória do ambiente (tipo `Ambiente` nos passes da IA).
const GRUPOS_DO_AMBIENTE: [&str; 4] = ["Parede", "Piso", "Azulejo", "Janela"];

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
    vidro_forno: IdAparencia,
    interior_forno: IdAparencia,
}

impl Materiais {
    /// Os materiais que a marcenaria **fabrica** (a categoria `movel` do protótipo, na máscara):
    /// frente branca, caixa, rodapé, carvalho, granito e plástico preto dos puxadores. O resto
    /// (inox, vidro, vitrocerâmica, botão, paredes, piso...) é livre.
    fn fabricados(&self) -> [IdAparencia; 6] {
        [
            self.branco,
            self.caixa,
            self.rodape,
            self.carvalho,
            self.granito,
            self.preto,
        ]
    }
}

fn rgb_de_hex(h: u32) -> [u8; 3] {
    [(h >> 16) as u8, (h >> 8) as u8, h as u8]
}

struct Montador {
    cena: CenaVista,
    grupo: &'static str,
    m: Materiais,
    /// Eixo local das caixas ao longo do qual corre o veio da textura.
    veio: EixoLocal,
}

impl Montador {
    fn novo() -> Self {
        let mut cena = CenaVista::vazia();
        // As texturas (geradas por código, com a semente fixa: a mesma cena dá os mesmos bytes).
        let mut tex = |p: PadraoMaterial| Some(cena.adicionar_textura(TexturaCena::gerada(p)));
        let t_carvalho = tex(PadraoMaterial::Madeira {
            cor_clara: [218, 185, 143],
            cor_escura: [138, 98, 56],
            espacamento_mm: 14.0,
            semente: 7,
        });
        let t_granito = tex(PadraoMaterial::Pedra {
            cor_base: [38, 39, 43],
            cor_clara: [60, 62, 69],
            cor_escura: [21, 22, 26],
            grao_mm: 3.0,
            semente: 5,
        });
        let t_piso = tex(PadraoMaterial::Piso {
            cor: COR_MEDIA_PISO,
            cor_junta: [169, 163, 152],
            peca_mm: [596.0, 596.0],
            junta_mm: 4.0,
            semente: 11,
        });
        let t_azulejo = tex(PadraoMaterial::Azulejo {
            cor_peca: COR_MEDIA_AZULEJO,
            cor_rejunte: [185, 189, 187],
            peca_mm: [210.0, 104.0],
            rejunte_mm: 4.0,
            semente: 13,
        });
        let t_inox = tex(PadraoMaterial::MetalEscovado {
            cor: [185, 188, 192],
            semente: 17,
        });
        let mut a = |nome: &str, cor: [u8; 3], rugosidade: f32, metalico: f32, t: Option<u32>| {
            let mut ap = Aparencia::opaca(nome, cor, rugosidade, metalico);
            ap.textura_cor = t;
            cena.adicionar_aparencia(ap)
        };
        let m = Materiais {
            parede: a("Parede", rgb_de_hex(0xeeeae2), 0.90, 0.0, None),
            teto: a("Teto", rgb_de_hex(0xf6f4ef), 0.90, 0.0, None),
            piso: a("Piso (porcelanato)", COR_MEDIA_PISO, 0.45, 0.0, t_piso),
            azulejo: a("Azulejo", COR_MEDIA_AZULEJO, 0.25, 0.0, t_azulejo),
            branco: a("Frente branca", rgb_de_hex(0xf4f3ef), 0.45, 0.0, None),
            caixa: a("Caixa do móvel", rgb_de_hex(0xe9e7e1), 0.60, 0.0, None),
            rodape: a("Rodapé", rgb_de_hex(0x2b2b2d), 0.50, 0.0, None),
            carvalho: a("Carvalho", COR_MEDIA_CARVALHO, 0.55, 0.0, t_carvalho),
            granito: a("Granito preto", COR_MEDIA_GRANITO, 0.25, 0.0, t_granito),
            inox: a("Inox", rgb_de_hex(0xb9bcc0), 0.30, 1.0, t_inox),
            inox_escuro: a("Inox escuro", rgb_de_hex(0x8d9196), 0.40, 1.0, None),
            preto: a("Plástico preto", rgb_de_hex(0x1c1c1e), 0.40, 0.0, None),
            vidro_escuro: a("Vitrocerâmica", rgb_de_hex(0x101114), 0.08, 0.0, None),
            boca: a("Boca do cooktop", rgb_de_hex(0x3a3b40), 0.50, 0.0, None),
            botao: a("Botão", rgb_de_hex(0x1c1c1e), 0.40, 0.0, None),
            caixilho: a("Caixilho", rgb_de_hex(0xfafafa), 0.50, 0.0, None),
            vidro_forno: a("Vidro do forno", [150, 158, 165], 0.04, 0.0, None),
            interior_forno: a("Interior do forno", rgb_de_hex(0x0c0c0e), 0.60, 0.0, None),
        };
        // O vidro do forno é transparente: o interior preto aparece através dele.
        if let Some(v) = cena.aparencias.get_mut(m.vidro_forno as usize - 1) {
            v.transparencia = 0.85;
        }
        Montador {
            cena,
            grupo: "Parede",
            m,
            veio: EixoLocal::X,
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
        let malha = MalhaMundo::caixa_orientada_veio(
            &t,
            mx[0] - mn[0],
            mx[1] - mn[1],
            mx[2] - mn[2],
            self.cor_de(material),
            self.veio,
        )
        .com_aparencia(material);
        // Cada peça mostra um trecho diferente da textura (as portas não repetem o mesmo nó).
        let (du, dv) = deslocamento_de_textura(mn);
        self.adicionar(malha.com_deslocamento_de_uv(du, dv), material);
    }

    fn adicionar(&mut self, malha: MalhaMundo, material: IdAparencia) {
        let nome = format!("{} {}", self.grupo, self.cena.objetos.len() + 1);
        let id = self.cena.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            nome,
            malha,
        );
        // Papel nos passes da IA: o grupo, e o tipo pelo grupo (o ambiente) ou pelo material (o que
        // a marcenaria fabrica é chapa; o resto, eletrodoméstico, cuba, torneira..., é decoração).
        let tipo = if GRUPOS_DO_AMBIENTE.contains(&self.grupo) {
            TipoIa::Ambiente
        } else if self.m.fabricados().contains(&material) {
            TipoIa::Chapa
        } else {
            TipoIa::Decoracao
        };
        self.cena.definir_papel(
            id,
            PapelIa {
                grupo: self.grupo.to_string(),
                tipo,
            },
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
        self.adicionar(MalhaMundo::de_sopa_com_aparencia(sopa), material);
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
    c.veio = EixoLocal::Z; // inox escovado na vertical
    c.caixa(0.12, 0.87, 0.02, 1.92, 0.03, 0.72, inox);
    c.caixa(0.125, 0.865, 0.76, 1.915, 0.72, 0.74, inox); // porta de cima
    c.caixa(0.125, 0.865, 0.025, 0.745, 0.72, 0.74, inox); // porta de baixo
    c.caixa(0.80, 0.83, 1.00, 1.55, 0.74, 0.78, inox_esc); // puxador de cima
    c.caixa(0.80, 0.83, 0.30, 0.68, 0.74, 0.78, inox_esc); // puxador de baixo
    c.veio = EixoLocal::X;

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
                let (botao, interior, vidro_forno) =
                    (c.m.botao, c.m.interior_forno, c.m.vidro_forno);
                c.caixa(a, b, 0.24 + folga, alt - folga, zf, zt, inox);
                // Fundo preto do forno e, por cima, o vidro (transparente).
                c.caixa(a + 0.045, b - 0.045, 0.31, 0.70, zt, zt + 0.002, interior);
                c.caixa(
                    a + 0.045,
                    b - 0.045,
                    0.31,
                    0.70,
                    zt + 0.002,
                    zt + 0.006,
                    vidro_forno,
                );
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
    c.veio = EixoLocal::Z; // o veio do carvalho é vertical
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
    c.veio = EixoLocal::X;

    c.cena
}

/// As luzes artificiais da cozinha de teste: a fita de LED sob os armários aéreos e 2 spots no
/// teto (ver o [módulo](self); as posições são estimadas). A fita fica a 20 mm da frente dos
/// armários (que têm 350 mm de fundo, o que dá z = 330 mm no three.js) e a 5 mm do fundo do
/// armário (y = 1445 mm), de uma ponta à outra do módulo menos 30 mm de cada lado.
pub fn luzes_da_cozinha() -> Vec<Luz> {
    // three.js (x, y, z) m -> (x, 3400 - z, y) mm.
    let fita = Luz::fita(
        [980.0, PROFUNDIDADE_MM - 330.0, 1445.0],
        [3920.0, PROFUNDIDADE_MM - 330.0, 1445.0],
        [0.0, 0.0, -1.0],
        800.0,
        3000.0,
    );
    // Spots embutidos no teto, a 650 mm da parede do fundo (acima do tampo da bancada, que tem
    // ~600 mm de fundo), apontados para baixo. Abertura de 60° (a intensidade cai a 50 % nela) e
    // transição curta: ilumina o tampo e o azulejo sem lavar a cozinha toda.
    let spot = |x: f64| {
        let posicao = [x, PROFUNDIDADE_MM - 650.0, ALTURA_MM - 10.0];
        Luz::spot(posicao, [0.0, 0.0, -1.0], 60.0, 0.35, 900.0, 3000.0)
    };
    vec![fita, spot(1700.0), spot(3200.0)]
}

/// As opções da cozinha de **noite**: sem sol (21 h), o céu quase apagado e só as luzes da cozinha
/// ([`luzes_da_cozinha`]) acesas; a exposição é de EV 6,5.
pub fn opcoes_da_cozinha_noite(qualidade: QualidadeRealista) -> OpcoesRealista {
    let mut o = opcoes_da_cozinha(21.0, qualidade);
    o.intensidade_ceu = 0.02;
    o.exposicao_ev = 6.5;
    o.luzes = luzes_da_cozinha();
    o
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
        // Fixture da fase A: o padrão do app liga a luz indireta (M8); quem a testa liga aqui.
        luz_indireta: false,
        ..OpcoesRealista::default()
    }
}

// ---------------------------------------------------------------------------------------------
// A sala do espelho
// ---------------------------------------------------------------------------------------------

/// Deslocamento do UV (mm) que depende da posição da peça: determinístico e espalhado.
fn deslocamento_de_textura(p: V3) -> (f32, f32) {
    let h = |a: f64, b: f64, c: f64| {
        let v = (a * 12.9898 + b * 78.233 + c * 37.719).sin() * 43758.5453;
        (v - v.floor()) as f32
    };
    (
        h(p[0], p[1], p[2]) * 1800.0,
        h(p[2] + 1.0, p[0], p[1] + 3.0) * 1200.0,
    )
}

type CaixaDaSala = (String, V3, V3, IdAparencia, EixoLocal);

fn caixa(nome: &str, min: V3, max: V3, material: IdAparencia, veio: EixoLocal) -> CaixaDaSala {
    (nome.to_string(), min, max, material, veio)
}

/// Uma sala pequena (2,4 x 2,6 x 2,6 m) para ver o espelho: o espelho de 1,2 x 1,2 m fica na parede
/// do fundo (Y = 2600), sobre uma bancada de carvalho com tampo de granito; atrás de quem olha ficam
/// a parede da frente (Y = 0) com uma janela de vidro e uma porta azul, que só aparecem no reflexo.
/// A mesa de carvalho e o vaso vermelho são para o reflexo ter o que mostrar. Z para cima, mm.
pub fn sala_do_espelho() -> CenaVista {
    let mut cena = CenaVista::vazia();
    let mut tex = |p: PadraoMaterial| Some(cena.adicionar_textura(TexturaCena::gerada(p)));
    let t_carvalho = tex(PadraoMaterial::Madeira {
        cor_clara: [218, 185, 143],
        cor_escura: [138, 98, 56],
        espacamento_mm: 14.0,
        semente: 21,
    });
    let t_granito = tex(PadraoMaterial::Pedra {
        cor_base: [38, 39, 43],
        cor_clara: [60, 62, 69],
        cor_escura: [21, 22, 26],
        grao_mm: 3.0,
        semente: 5,
    });
    let t_piso = tex(PadraoMaterial::Piso {
        cor: [200, 196, 188],
        cor_junta: [150, 146, 138],
        peca_mm: [596.0, 596.0],
        junta_mm: 4.0,
        semente: 31,
    });
    let mut a = |nome: &str, cor: [u8; 3], rug: f32, t: Option<u32>| {
        let mut ap = Aparencia::opaca(nome, cor, rug, 0.0);
        ap.textura_cor = t;
        cena.adicionar_aparencia(ap)
    };
    let parede = a("Parede", [236, 232, 224], 0.9, None);
    let piso = a("Piso", [200, 196, 188], 0.45, t_piso);
    let carvalho = a("Carvalho", COR_MEDIA_CARVALHO, 0.55, t_carvalho);
    let granito = a("Granito", COR_MEDIA_GRANITO, 0.25, t_granito);
    let azul = a("Porta azul", [40, 80, 170], 0.6, None);
    let vermelho = a("Vaso vermelho", [200, 30, 30], 0.35, None);
    let branco = a("Louça", [245, 245, 242], 0.2, None);
    let vidro = a("Vidro da janela", [235, 242, 245], 0.03, None);
    let espelho = a("Espelho", [236, 238, 240], 0.02, None);
    cena.aparencias[vidro as usize - 1].transparencia = 0.92;
    cena.aparencias[espelho as usize - 1].reflexo = 1.0;
    // (nome, mínimo, máximo, material, eixo do veio); o espelho entra por último.
    let caixas = [
        caixa(
            "Piso",
            [0.0, 0.0, -50.0],
            [2400.0, 2600.0, 0.0],
            piso,
            EixoLocal::X,
        ),
        caixa(
            "Teto",
            [0.0, 0.0, 2600.0],
            [2400.0, 2600.0, 2650.0],
            parede,
            EixoLocal::X,
        ),
        caixa(
            "Parede do fundo",
            [0.0, 2600.0, 0.0],
            [2400.0, 2650.0, 2600.0],
            parede,
            EixoLocal::X,
        ),
        caixa(
            "Parede esquerda",
            [-50.0, 0.0, 0.0],
            [0.0, 2650.0, 2600.0],
            parede,
            EixoLocal::X,
        ),
        caixa(
            "Parede direita",
            [2400.0, 0.0, 0.0],
            [2450.0, 2650.0, 2600.0],
            parede,
            EixoLocal::X,
        ),
        // Parede da frente, com a janela (x de 1300 a 2100, z de 900 a 2100) e a porta (x de 300
        // a 1100).
        caixa(
            "Frente baixo",
            [1100.0, -50.0, 0.0],
            [2400.0, 0.0, 900.0],
            parede,
            EixoLocal::X,
        ),
        caixa(
            "Frente cima",
            [1100.0, -50.0, 2100.0],
            [2400.0, 0.0, 2600.0],
            parede,
            EixoLocal::X,
        ),
        caixa(
            "Frente meio",
            [1100.0, -50.0, 900.0],
            [1300.0, 0.0, 2100.0],
            parede,
            EixoLocal::X,
        ),
        caixa(
            "Frente direita",
            [2100.0, -50.0, 900.0],
            [2400.0, 0.0, 2100.0],
            parede,
            EixoLocal::X,
        ),
        caixa(
            "Frente esquerda",
            [0.0, -50.0, 0.0],
            [300.0, 0.0, 2600.0],
            parede,
            EixoLocal::X,
        ),
        caixa(
            "Frente da porta",
            [300.0, -50.0, 2100.0],
            [1100.0, 0.0, 2600.0],
            parede,
            EixoLocal::X,
        ),
        caixa(
            "Porta",
            [300.0, 0.0, 0.0],
            [1100.0, 40.0, 2100.0],
            azul,
            EixoLocal::Z,
        ),
        caixa(
            "Vidro da janela",
            [1300.0, -20.0, 900.0],
            [2100.0, -14.0, 2100.0],
            vidro,
            EixoLocal::X,
        ),
        // Bancada de carvalho, tampo de granito, louça e vaso.
        caixa(
            "Bancada",
            [400.0, 2100.0, 0.0],
            [2000.0, 2600.0, 850.0],
            carvalho,
            EixoLocal::Z,
        ),
        caixa(
            "Tampo",
            [380.0, 2080.0, 850.0],
            [2020.0, 2600.0, 890.0],
            granito,
            EixoLocal::X,
        ),
        caixa(
            "Cuba",
            [900.0, 2250.0, 890.0],
            [1500.0, 2500.0, 920.0],
            branco,
            EixoLocal::X,
        ),
        caixa(
            "Vaso",
            [1700.0, 2400.0, 890.0],
            [1790.0, 2490.0, 1090.0],
            vermelho,
            EixoLocal::X,
        ),
        // Mesinha de carvalho no meio da sala.
        caixa(
            "Mesinha",
            [1700.0, 1100.0, 0.0],
            [2100.0, 1500.0, 450.0],
            carvalho,
            EixoLocal::X,
        ),
        caixa(
            "Espelho",
            [600.0, 2594.0, 1000.0],
            [1800.0, 2600.0, 2200.0],
            espelho,
            EixoLocal::X,
        ),
    ];
    for (nome, min, max, material, veio) in caixas {
        let t = Transformacao::translacao(min[0], min[1], min[2]);
        let cor = [200, 200, 200, 255];
        let malha = MalhaMundo::caixa_orientada_veio(
            &t,
            max[0] - min[0],
            max[1] - min[1],
            max[2] - min[2],
            cor,
            veio,
        )
        .com_aparencia(material);
        let (du, dv) = deslocamento_de_textura(min);
        cena.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            nome,
            malha.com_deslocamento_de_uv(du, dv),
        );
    }
    cena
}

/// A câmera da sala do espelho: no meio da sala, olhando para o espelho.
pub fn camera_da_sala_do_espelho() -> CameraVista {
    CameraVista {
        olho: [1500.0, 350.0, 1500.0],
        alvo: [1200.0, 2600.0, 1250.0],
        cima: [0.0, 0.0, 1.0],
        projecao: crate::Projecao::Perspectiva {
            campo_de_visao: 60.0,
        },
        perto: 100.0,
        longe: 30_000.0,
    }
}

/// As opções da sala do espelho: o sol entra pela janela da frente (vem de sul-sudoeste, a 35°
/// de altura) e um spot no teto ilumina a bancada.
pub fn opcoes_da_sala_do_espelho(qualidade: QualidadeRealista) -> OpcoesRealista {
    OpcoesRealista {
        qualidade,
        sol: OpcoesSol {
            origem: OrigemDoSol::Manual {
                azimute_graus: 195.0,
                altura_graus: 35.0,
            },
            ..OpcoesSol::default()
        },
        intensidade_ceu: 0.35,
        exposicao_ev: 12.5,
        luzes: vec![Luz::spot(
            [1200.0, 2000.0, 2590.0],
            [0.0, 500.0, -1700.0],
            70.0,
            0.4,
            1200.0,
            3200.0,
        )],
        // Fixture da fase A: o padrão do app liga a luz indireta (M8); quem a testa liga aqui.
        luz_indireta: false,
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

    #[test]
    fn a_cozinha_tem_texturas_com_o_veio_vertical_nos_aereos_e_vidro_no_forno() {
        let c = cozinha_de_teste();
        // Carvalho, granito, piso, azulejo e inox escovado.
        assert_eq!(c.texturas.len(), 5);
        let com_textura = |nome: &str| {
            c.aparencias
                .iter()
                .find(|a| a.nome.starts_with(nome))
                .and_then(|a| a.textura_cor)
        };
        for nome in ["Carvalho", "Granito", "Piso", "Azulejo", "Inox"] {
            assert!(com_textura(nome).is_some(), "{nome} sem textura");
        }
        assert!(com_textura("Parede").is_none() && com_textura("Inox escuro").is_none());
        // A porta de um aéreo: o veio (U) corre ao longo de Z (vertical): dois cantos com o mesmo
        // z têm o mesmo `v`... e o `u` muda com z.
        let porta = c
            .objetos
            .iter()
            .find(|o| {
                o.nome.starts_with("Aéreos")
                    && o.malha.aparencias.first().copied()
                        == c.aparencias
                            .iter()
                            .position(|a| a.nome == "Carvalho")
                            .map(|i| i as u32 + 1)
            })
            .expect("porta de carvalho");
        // Na face larga da porta (a maior em z), o `u` do veio varia na mesma medida que o z: o
        // veio é vertical. Procura um triângulo que varia em z e confere.
        let mut conferidos = 0;
        for i in 0..porta.malha.triangulos.len() {
            let uv = porta.malha.uv_do_triangulo(i, porta.caixa.min);
            let ps = porta.malha.vertices_do_triangulo(i);
            let dz = (ps[1][2] - ps[0][2]).abs().max((ps[2][2] - ps[0][2]).abs());
            if dz > 100.0 {
                let du = (uv[1][0] - uv[0][0]).abs().max((uv[2][0] - uv[0][0]).abs());
                assert!(
                    (du - dz as f32).abs() < 1.0 || du > 0.5 * dz as f32,
                    "u {du} z {dz}"
                );
                conferidos += 1;
            }
        }
        assert!(conferidos >= 2, "nenhum triângulo da porta varia em z");
        // O vidro do forno é transparente e as portas não repetem o mesmo trecho da textura.
        let vidro = c
            .aparencias
            .iter()
            .find(|a| a.nome == "Vidro do forno")
            .unwrap();
        assert!(vidro.transparencia > 0.5);
        let n_vidro = crate::realista::materiais::triangulos_de_vidro(&c);
        assert_eq!(n_vidro, 12, "uma caixa de vidro no forno");
        let uvs: Vec<[[f32; 2]; 3]> = c
            .objetos
            .iter()
            .filter(|o| {
                o.nome.starts_with("Aéreos") && o.malha.aparencias[0] == porta.malha.aparencias[0]
            })
            .map(|o| o.malha.uv_do_triangulo(0, o.caixa.min))
            .collect();
        assert!(uvs.len() >= 6);
        assert!(
            uvs.windows(2).any(|w| w[0] != w[1]),
            "todas as portas com o mesmo UV"
        );
    }

    #[test]
    fn as_luzes_da_cozinha_ficam_dentro_do_ambiente_e_a_noite_so_tem_elas() {
        let luzes = luzes_da_cozinha();
        assert_eq!(luzes.len(), 3);
        for l in &luzes {
            assert!(l.e_valida());
            assert!(l.posicao[0] > 0.0 && l.posicao[0] < LARGURA_MM);
            assert!(l.posicao[1] > 0.0 && l.posicao[1] < PROFUNDIDADE_MM);
            assert!(l.posicao[2] > 1000.0 && l.posicao[2] < ALTURA_MM);
        }
        // A fita corre sob os aéreos (z = 1445 mm), de uma ponta à outra do módulo.
        let fita = &luzes[0];
        assert!((fita.comprimento_mm() - 2940.0).abs() < 1e-6);
        assert_eq!(fita.posicao[2], 1445.0);
        let noite = opcoes_da_cozinha_noite(QualidadeRealista::navegacao());
        assert!(!noite.sol.sol_visivel(), "21 h: sem sol");
        assert_eq!(noite.luzes.len(), 3);
        // O dia não tem luz artificial (os testes de antes seguem iguais).
        assert!(
            opcoes_da_cozinha(12.0, QualidadeRealista::navegacao())
                .luzes
                .is_empty()
        );
    }

    #[test]
    fn a_sala_do_espelho_tem_espelho_vidro_e_o_sol_entra_pela_janela() {
        let c = sala_do_espelho();
        let planos = crate::realista::espelhos::planos_da_cena(&c);
        // Só o espelho tem reflexo: o plano grande (1,2 x 1,2 m) existe.
        assert!(
            planos
                .iter()
                .any(|p| (p.area_mm2 - 1_440_000.0).abs() < 1.0),
            "{planos:?}"
        );
        let escolhidos =
            crate::realista::espelhos::escolher(&planos, &camera_da_sala_do_espelho(), 1);
        assert_eq!(escolhidos.len(), 1, "a câmera vê o espelho");
        assert_eq!(crate::realista::materiais::triangulos_de_vidro(&c), 12);
        // O sol vem do lado da janela (Y negativo) e de cima.
        let d = opcoes_da_sala_do_espelho(QualidadeRealista::navegacao())
            .sol
            .direcao_para_o_sol();
        assert!(d[1] < -0.5 && d[2] > 0.3, "{d:?}");
    }
}
