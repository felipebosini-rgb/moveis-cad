//! O que o DXF faz com cada usinagem da peça: **uma função só**, `planejar`.
//!
//! O escritor ([`crate::dxf`]) desenha o que `planejar` manda desenhar, e as verificações
//! `FB005`, `FB006`, `FB013` e `FB014` ([`crate::verificacao`]) leem a mesma decisão. Assim a
//! trava nunca diverge do arquivo: se uma usinagem não vai ao DXF, o aviso que pede ciência
//! sai pela mesma regra que a omitiu, antes de exportar.
//!
//! Cada usinagem vira uma destas coisas:
//!
//! - [`Destino::Desenha`]: vai ao DXF, em coordenadas do quadro da peça (antes do espelho do
//!   verso e da origem do perfil), com as variáveis do nome da camada. Se a geometria sai do
//!   contorno de corte ([`Desenhada::fora_do_contorno`]) o escritor **não a desenha** e
//!   `FB014` (erro, bloqueia a usinagem) a recusa: no nesting ela furaria a peça vizinha;
//! - [`Destino::Omite`]: fica de fora, com o [`Motivo`]. Os motivos de bancada
//!   ([`Motivo::e_de_bancada`]) são do `FB006`; os demais, do `FB013`.

use modelo::{Face, Medida, Ponto2, Usinagem};

use crate::peca::PecaFabricacao;
use crate::perfil::{
    Camadas, ConfigUsinagem, FerramentaRasgo, MomentoDaUsinagem, Perfil, SobraSaiEm, Variaveis,
};
use crate::plano_corte::PecaPosicionada;
use crate::verificacao::nome_face;

pub(crate) type P = (i64, i64);

pub(crate) fn um(m: Medida) -> i64 {
    i64::from(m.um())
}

fn mm_txt(um: i64) -> String {
    let m = Medida::de_um(i32::try_from(um).unwrap_or(i32::MAX));
    format!("{} mm", m.mm())
}

/// Medidas e deslocamentos do quadro em que a peça é desenhada (ver [`crate::dxf`]).
pub(crate) struct Quadro {
    /// Tamanho do retângulo do DXF, em micrômetros.
    pub comp: i64,
    pub larg: i64,
    /// Soma às coordenadas de corte para chegar ao quadro (`depois_da_fita`).
    pub soma: P,
    /// Soma às coordenadas finais (com fita) para chegar ao quadro (`antes_da_fita`).
    pub desl: P,
    pub final_: P,
    /// Espessura da peça: é a profundidade do contorno e do recorte (cortam passante).
    pub espessura: i64,
}

/// Quanto da sobra de uma dimensão fica na borda de origem (L1 ou C1), conforme
/// `medidas.sobra_sai_em`. `sobra` é a da dimensão; `fita_origem` e `fita_oposta` dizem se as
/// bordas de origem e oposta têm fita. O resto da sobra fica na borda oposta (L2 ou C2).
pub(crate) fn sobra_na_origem(
    modo: SobraSaiEm,
    sobra: i64,
    fita_origem: bool,
    fita_oposta: bool,
) -> i64 {
    match modo {
        SobraSaiEm::BordasL2C2 => 0,
        SobraSaiEm::Dividida => sobra / 2,
        SobraSaiEm::BordasComFita => match (fita_origem, fita_oposta) {
            (true, true) => sobra / 2,
            (true, false) => sobra,
            _ => 0,
        },
    }
}

pub(crate) fn quadro(perfil: &Perfil, peca: &PecaFabricacao) -> Quadro {
    use modelo::Borda::{C1, C2, L1, L2};
    let f = &peca.fitas;
    let (dl1, dc1) = (um(f.descontada(L1)), um(f.descontada(C1)));
    let final_ = (um(peca.comprimento_final), um(peca.largura_final));
    let espessura = um(peca.espessura);
    match perfil.usinagem.momento {
        MomentoDaUsinagem::AntesDaFita => {
            let (comp, larg) = (um(peca.comprimento_corte), um(peca.largura_corte));
            // Sobra de cada dimensão = corte - (final - fita descontada nas duas bordas).
            let sobra_c = comp - final_.0 + dl1 + um(f.descontada(L2));
            let sobra_l = larg - final_.1 + dc1 + um(f.descontada(C2));
            let modo = perfil.medidas.sobra_sai_em;
            let s0 = (
                sobra_na_origem(modo, sobra_c, f.obter(L1).is_some(), f.obter(L2).is_some()),
                sobra_na_origem(modo, sobra_l, f.obter(C1).is_some(), f.obter(C2).is_some()),
            );
            Quadro {
                comp,
                larg,
                soma: s0,
                desl: (s0.0 - dl1, s0.1 - dc1),
                final_,
                espessura,
            }
        }
        MomentoDaUsinagem::DepoisDaFita => Quadro {
            comp: final_.0,
            larg: final_.1,
            soma: (dl1, dc1),
            desl: (0, 0),
            final_,
            espessura,
        },
    }
}

/// Leva um ponto do quadro da peça (medidas de corte, ver [`quadro`]) para a chapa inteira, a
/// **única** conta de posição na chapa (o DXF da chapa e os próximos PRs usam esta). A origem é o
/// canto inferior esquerdo da chapa inteira (soma o refilo), e X corre ao longo do comprimento
/// dela. Peça não girada: o ponto só anda com a posição dela. Peça girada: gira 90 graus no sentido
/// anti-horário, `(largura - y, x)`. Nunca a transposição `(y, x)`: ela espelha a peça, e os furos
/// sairiam do lado errado.
pub(crate) fn ponto_na_chapa(q: &Quadro, peca: &PecaPosicionada, refilo: Medida, (px, py): P) -> P {
    let (cx, cy) = if peca.girada {
        (q.larg - py, px)
    } else {
        (px, py)
    };
    let r = um(refilo);
    (cx + um(peca.x) + r, cy + um(peca.y) + r)
}

/// Furo de borda (furo horizontal, na face da borda da peça): o DXF da peça o leva no arquivo
/// principal, mas na chapa a peça está cercada de material e o furo se faz depois do corte.
pub(crate) fn furo_de_borda(u: &Usinagem) -> bool {
    matches!(u, Usinagem::Furo { face, .. } if face.borda().is_some())
}

/// Por que uma usinagem não vai ao DXF.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Motivo {
    /// A máquina do perfil não usina essa face: operação de bancada.
    FaceNaoUsinada(Face),
    /// A máquina do perfil não faz furo de borda: furo de bancada.
    FuroDeBordaRecusado(Face),
    /// Rasgo ou rebaixo numa borda: o DXF só leva os das faces principal e verso.
    BordaSemRepresentacao(&'static str, Face),
    /// Recorte, mas a face principal (onde ele sai) não é usinada pela máquina.
    RecorteSemFacePrincipal,
    /// Furo de borda que não alcança a peça cortada (a fita descontada come a profundidade).
    NaoAlcanca(Face),
    /// Geometria que não forma uma usinagem (rasgo sem comprimento, polígono de menos de 3 pontos).
    SemGeometria(&'static str),
    /// Rasgo, rebaixo ou recorte que fica inteiro fora do contorno de corte: nada sobra do
    /// recorte pelo contorno.
    InteiroForaDoContorno(&'static str),
}

impl Motivo {
    /// Operação de bancada (face ou furo de borda que a máquina não faz): é o `FB006`.
    pub(crate) fn e_de_bancada(self) -> bool {
        matches!(
            self,
            Motivo::FaceNaoUsinada(_) | Motivo::FuroDeBordaRecusado(_)
        )
    }

    pub(crate) fn texto(self) -> String {
        match self {
            Motivo::FaceNaoUsinada(f) => {
                format!("face {} que a máquina do perfil não usina", nome_face(f))
            }
            Motivo::FuroDeBordaRecusado(f) => format!(
                "furo na {} e a máquina do perfil não faz furo de borda",
                nome_face(f)
            ),
            Motivo::BordaSemRepresentacao(tipo, f) => format!(
                "{tipo} na {}: o DXF só leva rasgo e rebaixo das faces principal e verso",
                nome_face(f)
            ),
            Motivo::RecorteSemFacePrincipal => {
                "recorte, que sai no arquivo da face principal, e a máquina do perfil não usina essa face"
                    .to_owned()
            }
            Motivo::NaoAlcanca(f) => format!(
                "furo na {} que não alcança a peça cortada (a fita descontada é maior que a profundidade)",
                nome_face(f)
            ),
            Motivo::SemGeometria(texto) => texto.to_owned(),
            Motivo::InteiroForaDoContorno(tipo) => {
                format!("{tipo} que fica inteiro fora do contorno de corte")
            }
        }
    }
}

/// Qual modelo de camada do perfil nomeia a entidade e a cor dela.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TipoDeCamada {
    FuroFace,
    FuroEscareado,
    FuroBorda,
    Rasgo,
    Rebaixo,
    Recorte,
}

impl TipoDeCamada {
    pub(crate) fn modelo(self, c: &Camadas) -> &str {
        match self {
            TipoDeCamada::FuroFace => &c.furo_face,
            TipoDeCamada::FuroEscareado => &c.furo_escareado,
            TipoDeCamada::FuroBorda => &c.furo_borda,
            TipoDeCamada::Rasgo => &c.rasgo,
            TipoDeCamada::Rebaixo => &c.rebaixo,
            TipoDeCamada::Recorte => &c.recorte,
        }
    }

    pub(crate) fn cor(self) -> u32 {
        match self {
            TipoDeCamada::FuroFace | TipoDeCamada::FuroEscareado => 1,
            TipoDeCamada::FuroBorda => 5,
            TipoDeCamada::Rasgo => 3,
            TipoDeCamada::Rebaixo => 4,
            TipoDeCamada::Recorte => 6,
        }
    }
}

/// Geometria em coordenadas do quadro da peça (antes do espelho do verso e da origem do perfil).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Forma {
    Circulo {
        centro: P,
        diametro: i64,
    },
    /// `a` e `b` com o Z (furo de borda: altura do eixo; rasgo de serra: 0).
    Linha {
        a: P,
        b: P,
        z: i64,
    },
    /// Polígono fechado.
    Poligono(Vec<P>),
}

/// Uma usinagem que vai ao DXF.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Desenhada {
    /// Vai no arquivo do verso (senão, no principal).
    pub verso: bool,
    pub forma: Forma,
    pub camada: TipoDeCamada,
    /// Variáveis do nome da camada; `profundidade` é a que vai ao DXF (já com o desconto da
    /// fita nas bordas, ver [`crate::dxf`]).
    pub variaveis: Variaveis,
    /// Furo cujo círculo (ou eixo, no furo de borda) sai do contorno de corte: é o `FB014`.
    /// Rasgo, rebaixo e recorte não entram aqui: o plano os recorta pelo contorno.
    pub fora_do_contorno: Option<String>,
    /// Rasgo, rebaixo ou recorte que passava do contorno de corte (a fita ainda não está
    /// colada) e foi recortado por ele; só uma observação, não pede ciência.
    pub recortada: Option<String>,
    /// Recorte com fita na borda inclinada que o DXF antes da fita não pôde descontar (o
    /// deslocamento daria um contorno cruzado ou sem área): o contorno sai como hoje, e o valor é
    /// o que a fita deveria tirar da medida (`FB017`).
    pub fita_sem_desconto: Option<Medida>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Destino {
    Desenha(Desenhada),
    Omite(Motivo),
}

pub(crate) struct Item<'a> {
    pub usinagem: &'a Usinagem,
    pub destino: Destino,
}

/// Retângulo do rasgo de fresa: largura `largura` centrada no eixo `de`..`ate`, pontas retas.
pub(crate) fn retangulo_do_rasgo(de: P, ate: P, largura: i64) -> Vec<P> {
    let (dx, dy) = ((ate.0 - de.0) as f64, (ate.1 - de.1) as f64);
    // Raiz da soma de quadrados exata (i128): `sqrt` é arredondada corretamente (IEEE 754),
    // então o resultado é o mesmo em qualquer máquina, ao contrário de `hypot` da libm.
    let (ix, iy) = (i128::from(ate.0 - de.0), i128::from(ate.1 - de.1));
    let comprimento = ((ix * ix + iy * iy) as f64).sqrt();
    let metade = largura as f64 / 2.0;
    let (nx, ny) = (-dy / comprimento * metade, dx / comprimento * metade);
    let (nx, ny) = (nx.round() as i64, ny.round() as i64);
    vec![
        (de.0 + nx, de.1 + ny),
        (ate.0 + nx, ate.1 + ny),
        (ate.0 - nx, ate.1 - ny),
        (de.0 - nx, de.1 - ny),
    ]
}

/// Variáveis do contorno e do recorte: cortam a espessura inteira (profundidade = espessura,
/// passante), com fresa.
pub(crate) fn variaveis_de_corte(q: &Quadro, face: Face) -> Variaveis {
    Variaveis {
        profundidade: Some(Medida::de_um(
            i32::try_from(q.espessura).unwrap_or(i32::MAX),
        )),
        face: Some(face),
        passante: Some(true),
        ferramenta: Some("FRESA".to_owned()),
        ..Variaveis::default()
    }
}

/// A decisão do DXF para cada usinagem da peça, na ordem em que estão na peça.
pub(crate) fn planejar<'a>(perfil: &Perfil, peca: &'a PecaFabricacao) -> Vec<Item<'a>> {
    let cfg = &perfil.usinagem;
    let q = quadro(perfil, peca);
    peca.usinagens
        .iter()
        .map(|u| Item {
            usinagem: u,
            destino: decidir(cfg, &q, u, peca),
        })
        .collect()
}

/// Divisão inteira arredondada para o mais próximo (`den > 0`), determinística.
fn div_arred(num: i128, den: i128) -> i128 {
    let d = den.abs();
    let n = if den < 0 { -num } else { num };
    (2 * n + d).div_euclid(2 * d)
}

/// Recorta o segmento `a`..`b` pelo retângulo `[0, comp] x [0, larg]` (Liang-Barsky, em
/// inteiros). `None` se nada do segmento fica dentro (ou se só um ponto encosta).
pub(crate) fn recortar_segmento(q: &Quadro, a: P, b: P) -> Option<(P, P)> {
    let (dx, dy) = (i128::from(b.0 - a.0), i128::from(b.1 - a.1));
    // t em [t0, t1] = [n0/d0, n1/d1], frações com denominador positivo.
    let (mut t0, mut t1) = ((0_i128, 1_i128), (1_i128, 1_i128));
    let menor = |x: (i128, i128), y: (i128, i128)| x.0 * y.1 < y.0 * x.1;
    // (p, r): a restrição é p*t <= r.
    let restricoes = [
        (-dx, i128::from(a.0)),
        (dx, i128::from(q.comp - a.0)),
        (-dy, i128::from(a.1)),
        (dy, i128::from(q.larg - a.1)),
    ];
    for (p, r) in restricoes {
        if p == 0 {
            if r < 0 {
                return None;
            }
            continue;
        }
        let t = if p < 0 { (-r, -p) } else { (r, p) };
        if p < 0 {
            if menor(t0, t) {
                t0 = t;
            }
        } else if menor(t, t1) {
            t1 = t;
        }
    }
    if !menor(t0, t1) {
        return None;
    }
    let ponto = |t: (i128, i128)| -> P {
        (
            a.0 + div_arred(dx * t.0, t.1) as i64,
            a.1 + div_arred(dy * t.0, t.1) as i64,
        )
    };
    let (p0, p1) = (ponto(t0), ponto(t1));
    (p0 != p1).then_some((p0, p1))
}

/// Recorta o polígono pelo retângulo `[0, comp] x [0, larg]` (Sutherland-Hodgman, em
/// inteiros). `None` se não sobra área.
pub(crate) fn recortar_poligono(q: &Quadro, pontos: &[P]) -> Option<Vec<P>> {
    // Cada lado: (eixo, valor, mantém o lado de menor valor?).
    let lados = [
        (0, 0, false),
        (0, q.comp, true),
        (1, 0, false),
        (1, q.larg, true),
    ];
    let mut atual: Vec<P> = pontos.to_vec();
    for (eixo, c, menor) in lados {
        let coord = |p: P| if eixo == 0 { p.0 } else { p.1 };
        let dentro = |p: P| if menor { coord(p) <= c } else { coord(p) >= c };
        let mut saida: Vec<P> = Vec::new();
        for i in 0..atual.len() {
            let (p, r) = (atual[i], atual[(i + 1) % atual.len()]);
            let cruza = dentro(p) != dentro(r);
            if dentro(p) {
                saida.push(p);
            }
            if cruza {
                // Interseção com a reta `coord = c`; a outra coordenada é interpolada.
                let (cp, cr) = (i128::from(coord(p)), i128::from(coord(r)));
                let (op, or) = if eixo == 0 { (p.1, r.1) } else { (p.0, r.0) };
                let outra =
                    i128::from(op) + div_arred(i128::from(or - op) * (i128::from(c) - cp), cr - cp);
                let outra = outra as i64;
                saida.push(if eixo == 0 { (c, outra) } else { (outra, c) });
            }
        }
        saida.dedup();
        if saida.len() > 1 && saida.first() == saida.last() {
            saida.pop();
        }
        atual = saida;
        if atual.is_empty() {
            return None;
        }
    }
    // Área nula (só encosta no contorno): nada a usinar.
    let dobro_da_area: i128 = (0..atual.len())
        .map(|i| {
            let (p, r) = (atual[i], atual[(i + 1) % atual.len()]);
            i128::from(p.0) * i128::from(r.1) - i128::from(r.0) * i128::from(p.1)
        })
        .sum();
    (atual.len() >= 3 && dobro_da_area != 0).then_some(atual)
}

/// O círculo inteiro (centro mais ou menos o raio) tem de caber no contorno de corte; senão,
/// no nesting a parede do furo atinge a peça vizinha.
fn circulo_fora(q: &Quadro, o_que: &str, centro: P, diametro: i64) -> Option<String> {
    let raio = (diametro + 1) / 2;
    let cabe = centro.0 - raio >= 0
        && centro.0 + raio <= q.comp
        && centro.1 - raio >= 0
        && centro.1 + raio <= q.larg;
    (!cabe).then(|| {
        format!(
            "{o_que} sai do contorno de corte ({} x {}): centro em x {}, y {}",
            mm_txt(q.comp),
            mm_txt(q.larg),
            mm_txt(centro.0),
            mm_txt(centro.1)
        )
    })
}

fn texto_recortado(o_que: &str, q: &Quadro) -> String {
    format!(
        "{o_que} recortado no contorno de corte ({} x {}): passa pela fita",
        mm_txt(q.comp),
        mm_txt(q.larg)
    )
}

fn decidir(cfg: &ConfigUsinagem, q: &Quadro, u: &Usinagem, peca: &PecaFabricacao) -> Destino {
    let usina = |f: Face| cfg.faces_usinadas.contains(&f);
    match u {
        Usinagem::Furo {
            face,
            x,
            y,
            diametro,
            profundidade,
            passante,
            escareado,
            ..
        } if face.borda().is_none() => {
            if !usina(*face) {
                return Destino::Omite(Motivo::FaceNaoUsinada(*face));
            }
            let centro = (um(*x) + q.soma.0, um(*y) + q.soma.1);
            let fora = circulo_fora(
                q,
                &format!(
                    "furo de {} na face {}",
                    mm_txt(um(*diametro)),
                    nome_face(*face)
                ),
                centro,
                um(*diametro),
            );
            Destino::Desenha(Desenhada {
                verso: *face == Face::Verso,
                forma: Forma::Circulo {
                    centro,
                    diametro: um(*diametro),
                },
                camada: if *escareado {
                    TipoDeCamada::FuroEscareado
                } else {
                    TipoDeCamada::FuroFace
                },
                variaveis: Variaveis {
                    diametro: Some(*diametro),
                    profundidade: Some(*profundidade),
                    face: Some(*face),
                    passante: Some(*passante),
                    ferramenta: Some("BROCA".to_owned()),
                    ..Variaveis::default()
                },
                fora_do_contorno: fora,
                recortada: None,
                fita_sem_desconto: None,
            })
        }
        Usinagem::Furo {
            face,
            x,
            y,
            diametro,
            profundidade,
            passante,
            escareado,
            ..
        } => {
            if !usina(*face) {
                return Destino::Omite(Motivo::FaceNaoUsinada(*face));
            }
            if !cfg.aceita_furo_de_borda {
                return Destino::Omite(Motivo::FuroDeBordaRecusado(*face));
            }
            let (comp, larg) = (q.comp, q.larg);
            let prof = um(*profundidade);
            let ao_longo = um(*x);
            // Linha da borda do contorno até o fundo do furo, no quadro da peça; o fundo fica
            // onde a peça pronta o põe (`final - p`, ou `p` em L1 e C1), então a profundidade
            // no DXF é a distância da borda do DXF até ele.
            let (inicio, fim, extensao, ao_longo_p, prof_dxf) = match face {
                Face::C1 | Face::C2 => {
                    let xp = ao_longo + q.soma.0;
                    let (y0, yf) = if *face == Face::C1 {
                        (0, prof + q.desl.1)
                    } else {
                        (larg, q.final_.1 - prof + q.desl.1)
                    };
                    ((xp, y0), (xp, yf), comp, xp, (yf - y0).abs())
                }
                _ => {
                    let yp = ao_longo + q.soma.1;
                    let (x0, xf) = if *face == Face::L1 {
                        (0, prof + q.desl.0)
                    } else {
                        (comp, q.final_.0 - prof + q.desl.0)
                    };
                    ((x0, yp), (xf, yp), larg, yp, (xf - x0).abs())
                }
            };
            // Fundo além da borda do DXF (para fora da peça) = não alcança a peça.
            let alcanca = match face {
                Face::C1 => fim.1 > 0,
                Face::C2 => fim.1 < larg,
                Face::L1 => fim.0 > 0,
                _ => fim.0 < comp,
            };
            if !alcanca {
                return Destino::Omite(Motivo::NaoAlcanca(*face));
            }
            let fora = (ao_longo_p < 0 || ao_longo_p > extensao).then(|| {
                format!(
                    "furo de {} na {} sai do contorno de corte: fica a {} ao longo da borda, que mede {}",
                    mm_txt(um(*diametro)),
                    nome_face(*face),
                    mm_txt(ao_longo_p),
                    mm_txt(extensao)
                )
            });
            Destino::Desenha(Desenhada {
                verso: false,
                forma: Forma::Linha {
                    a: inicio,
                    b: fim,
                    z: um(*y),
                },
                camada: if *escareado {
                    TipoDeCamada::FuroEscareado
                } else {
                    TipoDeCamada::FuroBorda
                },
                variaveis: Variaveis {
                    diametro: Some(*diametro),
                    profundidade: Some(Medida::de_um(i32::try_from(prof_dxf).unwrap_or(i32::MAX))),
                    face: Some(*face),
                    passante: Some(*passante),
                    ferramenta: Some("BROCA".to_owned()),
                    altura: Some(*y),
                    ..Variaveis::default()
                },
                fora_do_contorno: fora,
                recortada: None,
                fita_sem_desconto: None,
            })
        }
        Usinagem::Rasgo {
            face,
            de,
            ate,
            largura,
            profundidade,
            ..
        } => {
            if !usina(*face) {
                return Destino::Omite(Motivo::FaceNaoUsinada(*face));
            }
            if face.borda().is_some() {
                return Destino::Omite(Motivo::BordaSemRepresentacao("rasgo", *face));
            }
            let pt = |p: &Ponto2| (um(p.x) + q.soma.0, um(p.y) + q.soma.1);
            let (de, ate) = (pt(de), pt(ate));
            if de == ate {
                return Destino::Omite(Motivo::SemGeometria("rasgo sem comprimento"));
            }
            // Prende o eixo ao contorno de corte: o rasgo do motor corre de ponta a ponta em
            // medida final, e antes da fita as pontas caem na fita (fora do contorno).
            let Some((rde, rate)) = recortar_segmento(q, de, ate) else {
                return Destino::Omite(Motivo::InteiroForaDoContorno("rasgo"));
            };
            let mut lateral_cortada = false;
            let (forma, ferramenta) = match cfg.rasgo {
                FerramentaRasgo::Serra => (
                    Forma::Linha {
                        a: rde,
                        b: rate,
                        z: 0,
                    },
                    "SERRA",
                ),
                FerramentaRasgo::Fresa => {
                    // Retângulo montado no eixo recortado; se a lateral ainda passa do
                    // contorno (eixo rente à borda), recorta o retângulo também.
                    let ret = retangulo_do_rasgo(rde, rate, um(*largura));
                    match recortar_poligono(q, &ret) {
                        Some(p) => {
                            lateral_cortada =
                                p.len() != ret.len() || p.iter().any(|x| !ret.contains(x));
                            (Forma::Poligono(p), "FRESA")
                        }
                        None => return Destino::Omite(Motivo::InteiroForaDoContorno("rasgo")),
                    }
                }
            };
            let recortada = (rde != de || rate != ate || lateral_cortada)
                .then(|| texto_recortado(&format!("rasgo de {}", mm_txt(um(*largura))), q));
            Destino::Desenha(Desenhada {
                verso: *face == Face::Verso,
                forma,
                camada: TipoDeCamada::Rasgo,
                variaveis: Variaveis {
                    profundidade: Some(*profundidade),
                    face: Some(*face),
                    largura: Some(*largura),
                    ferramenta: Some(ferramenta.to_owned()),
                    ..Variaveis::default()
                },
                fora_do_contorno: None,
                recortada,
                fita_sem_desconto: None,
            })
        }
        Usinagem::Rebaixo {
            face,
            contorno,
            profundidade,
            ..
        } => {
            if !usina(*face) {
                return Destino::Omite(Motivo::FaceNaoUsinada(*face));
            }
            if face.borda().is_some() {
                return Destino::Omite(Motivo::BordaSemRepresentacao("rebaixo", *face));
            }
            if contorno.len() < 3 {
                return Destino::Omite(Motivo::SemGeometria("rebaixo com menos de 3 pontos"));
            }
            let pontos: Vec<P> = contorno
                .iter()
                .map(|p| (um(p.x) + q.soma.0, um(p.y) + q.soma.1))
                .collect();
            let Some(recortado) = recortar_poligono(q, &pontos) else {
                return Destino::Omite(Motivo::InteiroForaDoContorno("rebaixo"));
            };
            let recortada = (recortado != pontos).then(|| texto_recortado("rebaixo", q));
            Destino::Desenha(Desenhada {
                verso: *face == Face::Verso,
                forma: Forma::Poligono(recortado),
                camada: TipoDeCamada::Rebaixo,
                variaveis: Variaveis {
                    profundidade: Some(*profundidade),
                    face: Some(*face),
                    ferramenta: Some("FRESA".to_owned()),
                    ..Variaveis::default()
                },
                fora_do_contorno: None,
                recortada,
                fita_sem_desconto: None,
            })
        }
        Usinagem::Recorte { contorno, fita, .. } => {
            if !usina(Face::Principal) {
                return Destino::Omite(Motivo::RecorteSemFacePrincipal);
            }
            if contorno.len() < 3 {
                return Destino::Omite(Motivo::SemGeometria("recorte com menos de 3 pontos"));
            }
            let mut pontos: Vec<P> = contorno
                .iter()
                .map(|p| (um(p.x) + q.soma.0, um(p.y) + q.soma.1))
                .collect();
            let antes_do_desconto = sem_vertices_repetidos(&pontos);
            // Antes da fita, a aresta inclinada com fita desconta a fita (como a reta): ela anda para
            // dentro da peça. Depois da fita, o contorno já é o final.
            let mut fita_sem_desconto = None;
            if cfg.momento == MomentoDaUsinagem::AntesDaFita
                && let Some(material) = fita
                && let Some(desconto) = peca
                    .bordas_inclinadas
                    .iter()
                    .find(|b| b.material == *material)
                    .map(|b| b.descontada)
                    .filter(|d| *d > Medida::ZERO)
            {
                match desconta_aresta_inclinada(q, &pontos, um(desconto)) {
                    Ok(Some(novos)) => pontos = novos,
                    Ok(None) => {}
                    Err(()) => fita_sem_desconto = Some(desconto),
                }
            }
            let Some(recortado) = recortar_poligono(q, &pontos) else {
                return Destino::Omite(Motivo::InteiroForaDoContorno("recorte"));
            };
            // A observação é do que já passava do contorno de corte antes do desconto da borda
            // inclinada: o corte que só o desconto causa (a aresta anda para dentro da peça) não é
            // "passa pela fita".
            let passava_antes =
                recortar_poligono(q, &antes_do_desconto).is_some_and(|r| r != antes_do_desconto);
            let recortada =
                (recortado != pontos && passava_antes).then(|| texto_recortado("recorte", q));
            Destino::Desenha(Desenhada {
                verso: false,
                forma: Forma::Poligono(recortado),
                camada: TipoDeCamada::Recorte,
                variaveis: variaveis_de_corte(q, Face::Principal),
                fora_do_contorno: None,
                recortada,
                fita_sem_desconto,
            })
        }
    }
}

/// Produto vetorial de `b - a` por `c - a` (o sinal diz de que lado de `a`-`b` está `c`).
fn orientacao(a: P, b: P, c: P) -> i128 {
    let (ux, uy) = (i128::from(b.0 - a.0), i128::from(b.1 - a.1));
    let (vx, vy) = (i128::from(c.0 - a.0), i128::from(c.1 - a.1));
    ux * vy - uy * vx
}

/// `c` (já alinhado com `a`-`b`) cai dentro da caixa de `a`-`b`.
fn na_caixa(a: P, b: P, c: P) -> bool {
    c.0 >= a.0.min(b.0) && c.0 <= a.0.max(b.0) && c.1 >= a.1.min(b.1) && c.1 <= a.1.max(b.1)
}

/// Os segmentos `a`-`b` e `c`-`d` se cruzam ou se tocam.
fn segmentos_se_tocam(a: P, b: P, c: P, d: P) -> bool {
    let (o1, o2) = (orientacao(a, b, c).signum(), orientacao(a, b, d).signum());
    let (o3, o4) = (orientacao(c, d, a).signum(), orientacao(c, d, b).signum());
    if o1 * o2 < 0 && o3 * o4 < 0 {
        return true;
    }
    (o1 == 0 && na_caixa(a, b, c))
        || (o2 == 0 && na_caixa(a, b, d))
        || (o3 == 0 && na_caixa(c, d, a))
        || (o4 == 0 && na_caixa(c, d, b))
}

/// Área com sinal do polígono (o dobro), em i128: positiva se anti-horário.
fn area_dobrada(pontos: &[P]) -> i128 {
    let n = pontos.len();
    (0..n)
        .map(|i| {
            let (p, r) = (pontos[i], pontos[(i + 1) % n]);
            i128::from(p.0) * i128::from(r.1) - i128::from(r.0) * i128::from(p.1)
        })
        .sum()
}

/// Desloca as arestas do recorte com desconto para dentro da peça (para fora do recorte),
/// `desconto[i]` na aresta `i` (de `pontos[i]` a `pontos[i + 1]`; zero = não se desloca). Cada
/// vértice novo é o cruzamento das duas arestas vizinhas, deslocadas, em ponto flutuante e
/// arredondado ao micrômetro só no fim. `Err` se o resultado não é um polígono simples com as
/// mesmas arestas no mesmo sentido: aresta que some ou inverte, arestas que se cruzam, área que
/// muda de sinal, ou uma aresta deslocada que ficou paralela à vizinha em sentido contrário.
fn deslocar_arestas(pontos: &[P], desconto: &[i64]) -> Result<Vec<P>, ()> {
    let n = pontos.len();
    let area = area_dobrada(pontos);
    if n < 3 || area == 0 {
        return Err(());
    }
    // Anti-horário: o lado de fora do recorte é o da direita de cada aresta. Horário: o da esquerda.
    let sentido = if area > 0 { 1.0 } else { -1.0 };
    // Cada aresta como (ponto de partida deslocado, direção).
    let mut retas: Vec<((f64, f64), (f64, f64))> = Vec::with_capacity(n);
    for i in 0..n {
        let (a, b) = (pontos[i], pontos[(i + 1) % n]);
        let (dx, dy) = ((b.0 - a.0) as f64, (b.1 - a.1) as f64);
        let comprimento = (dx * dx + dy * dy).sqrt();
        if comprimento == 0.0 {
            return Err(());
        }
        let d = desconto[i] as f64;
        let (nx, ny) = (sentido * dy / comprimento, -sentido * dx / comprimento);
        retas.push(((a.0 as f64 + nx * d, a.1 as f64 + ny * d), (dx, dy)));
    }
    let mut novos: Vec<P> = Vec::with_capacity(n);
    for i in 0..n {
        let anterior = (i + n - 1) % n;
        let ((px, py), (dx1, dy1)) = retas[anterior];
        let ((qx, qy), (dx2, dy2)) = retas[i];
        let cruz = dx1 * dy2 - dy1 * dx2;
        let ponto = if cruz.abs() < 1e-9 {
            // Arestas paralelas: só se encontram se forem a mesma reta (mesmo desconto, mesmo sentido).
            if dx1 * dx2 + dy1 * dy2 <= 0.0 || desconto[anterior] != desconto[i] {
                return Err(());
            }
            (qx, qy)
        } else {
            let t = ((qx - px) * dy2 - (qy - py) * dx2) / cruz;
            (px + t * dx1, py + t * dy1)
        };
        novos.push((ponto.0.round() as i64, ponto.1.round() as i64));
    }
    // Cada aresta nova tem de manter o sentido e ter comprimento.
    for i in 0..n {
        let (a, b) = (pontos[i], pontos[(i + 1) % n]);
        let (c, d) = (novos[i], novos[(i + 1) % n]);
        let (ox, oy) = (i128::from(b.0 - a.0), i128::from(b.1 - a.1));
        let (nx, ny) = (i128::from(d.0 - c.0), i128::from(d.1 - c.1));
        if nx == 0 && ny == 0 || ox * nx + oy * ny <= 0 {
            return Err(());
        }
    }
    // Nenhum par de arestas que não são vizinhas pode se cruzar.
    for i in 0..n {
        for j in i + 1..n {
            if j == i + 1 || (i == 0 && j == n - 1) {
                continue;
            }
            if segmentos_se_tocam(novos[i], novos[(i + 1) % n], novos[j], novos[(j + 1) % n]) {
                return Err(());
            }
        }
    }
    if area_dobrada(&novos).signum() != area.signum() {
        return Err(());
    }
    Ok(novos)
}

/// Aresta interna do recorte (a que não fica sobre uma borda da chapa, com a mesma tolerância de
/// 1 µm de `Chapa::arestas_de_recorte`). `pontos` estão no quadro: a chapa final ocupa
/// `[desl, desl + final]`.
fn aresta_interna(q: &Quadro, a: P, b: P) -> bool {
    const TOLERANCIA: i64 = 1;
    let (x0, y0) = (q.desl.0, q.desl.1);
    let (x1, y1) = (q.desl.0 + q.final_.0, q.desl.1 + q.final_.1);
    let perto = |v1: i64, v2: i64, alvo: i64| {
        (v1 - alvo).abs() <= TOLERANCIA && (v2 - alvo).abs() <= TOLERANCIA
    };
    let sobre =
        perto(a.0, b.0, x0) || perto(a.0, b.0, x1) || perto(a.1, b.1, y0) || perto(a.1, b.1, y1);
    !sobre && a != b
}

/// Os vértices do contorno sem repetição seguida: um ponto igual ao anterior sai, e o último igual
/// ao primeiro (contorno fechado de novo no ponto de partida) também. Uma aresta de comprimento
/// zero não tem reta, e o deslocamento não se faz com ela.
fn sem_vertices_repetidos(pontos: &[P]) -> Vec<P> {
    let mut limpos: Vec<P> = Vec::with_capacity(pontos.len());
    for &p in pontos {
        if limpos.last() != Some(&p) {
            limpos.push(p);
        }
    }
    while limpos.len() > 1 && limpos.first() == limpos.last() {
        limpos.pop();
    }
    limpos
}

/// Os vértices do recorte (no quadro) com as arestas internas deslocadas `desconto` para dentro
/// da peça. Só antes da fita. `Ok(None)` se nenhuma aresta interna se desloca; `Err` se o
/// deslocamento não dá um polígono simples (o contorno fica como está, ver `Desenhada`). Os
/// vértices repetidos saem antes da conta (ver [`sem_vertices_repetidos`]).
fn desconta_aresta_inclinada(
    q: &Quadro,
    contorno: &[P],
    desconto: i64,
) -> Result<Option<Vec<P>>, ()> {
    let limpos = sem_vertices_repetidos(contorno);
    let pontos = limpos.as_slice();
    let n = pontos.len();
    let descontos: Vec<i64> = (0..n)
        .map(|i| {
            let (a, b) = (pontos[i], pontos[(i + 1) % n]);
            if aresta_interna(q, a, b) { desconto } else { 0 }
        })
        .collect();
    if descontos.iter().all(|d| *d == 0) {
        return Ok(None);
    }
    // Os cálculos são com as coordenadas da peça final (o quadro menos `desl`); o deslocamento
    // é uma translação inteira, então o resultado é o mesmo no quadro.
    let finais: Vec<P> = pontos
        .iter()
        .map(|p| (p.0 - q.desl.0, p.1 - q.desl.1))
        .collect();
    let novos = deslocar_arestas(&finais, &descontos)?;
    Ok(Some(
        novos
            .into_iter()
            .map(|p| (p.0 + q.desl.0, p.1 + q.desl.1))
            .collect(),
    ))
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Quadro de uma peça de corte de 1000 x 500, com origem no canto da peça.
    fn quadro_de_1000_por_500() -> Quadro {
        quadro(1_000, 500)
    }

    /// Peça posicionada em (x, y) na área útil, sem girar ou girada (só o que o teste lê).
    fn posicionada(x: i64, y: i64, girada: bool) -> crate::plano_corte::PecaPosicionada {
        crate::plano_corte::PecaPosicionada {
            indice: 0,
            numero: "A-01-01".to_owned(),
            x: Medida::de_um(x as i32),
            y: Medida::de_um(y as i32),
            comprimento: Medida::de_um(if girada { 500 } else { 1_000 }),
            largura: Medida::de_um(if girada { 1_000 } else { 500 }),
            girada,
        }
    }

    #[test]
    fn ponto_sem_giro_soma_a_posicao_e_o_refilo() {
        let q = quadro_de_1000_por_500();
        let p = posicionada(100, 200, false);
        assert_eq!(
            ponto_na_chapa(&q, &p, Medida::de_um(10), (30, 40)),
            (140, 250)
        );
    }

    #[test]
    fn ponto_girado_gira_90_graus_anti_horario() {
        let q = quadro_de_1000_por_500();
        // (x, y) do quadro vai a (largura - y, x): o canto (0, 0) da peça vai ao canto inferior
        // direito da peça girada, e (comprimento, 0) vai ao canto superior direito.
        let p = posicionada(100, 200, true);
        assert_eq!(
            ponto_na_chapa(&q, &p, Medida::de_um(10), (0, 0)),
            (100 + 500 + 10, 200 + 10)
        );
        assert_eq!(
            ponto_na_chapa(&q, &p, Medida::de_um(10), (1_000, 0)),
            (100 + 500 + 10, 200 + 1_000 + 10)
        );
    }

    #[test]
    fn giro_nao_espelha_a_peca_assimetrica() {
        // Furo perto de um só canto (100, 80) numa peça de 1000 x 500. Três pontos não
        // coincidentes: o sentido (sinal da área orientada) se conserva no giro, e a
        // transposição (y, x), que espelha, o inverte. Sem o giro, a mesma conta não bate.
        let q = quadro_de_1000_por_500();
        let pontos = [(100, 80), (0, 0), (1_000, 500)];
        let sinal = |a: P, b: P, c: P| {
            let cruz = i128::from(b.0 - a.0) * i128::from(c.1 - a.1)
                - i128::from(b.1 - a.1) * i128::from(c.0 - a.0);
            cruz.signum()
        };
        let original = sinal(pontos[0], pontos[1], pontos[2]);
        assert_ne!(original, 0);
        let refilo = Medida::de_um(0);
        let girada = posicionada(0, 0, true);
        let girados: Vec<P> = pontos
            .iter()
            .map(|&pt| ponto_na_chapa(&q, &girada, refilo, pt))
            .collect();
        assert_eq!(sinal(girados[0], girados[1], girados[2]), original);
        // A transposição espelharia: sinal trocado.
        let transpostos: Vec<P> = pontos.iter().map(|&(x, y)| (y, x)).collect();
        assert_eq!(
            sinal(transpostos[0], transpostos[1], transpostos[2]),
            -original
        );
        // O furo da peça girada cai dentro da pegada dela: 500 de largura (x) e 1000 de altura (y).
        let furo = ponto_na_chapa(&q, &girada, refilo, (100, 80));
        assert!(
            (0..=500).contains(&furo.0) && (0..=1_000).contains(&furo.1),
            "{furo:?}"
        );
        assert_eq!(furo, (500 - 80, 100));
    }

    #[test]
    fn retangulo_de_rasgo_horizontal() {
        let r = retangulo_do_rasgo((0, 10_000), (50_000, 10_000), 6_000);
        assert_eq!(
            r,
            vec![(0, 13_000), (50_000, 13_000), (50_000, 7_000), (0, 7_000)]
        );
    }

    fn quadro(comp: i64, larg: i64) -> Quadro {
        Quadro {
            comp,
            larg,
            soma: (0, 0),
            desl: (0, 0),
            final_: (comp, larg),
            espessura: 18_000,
        }
    }

    #[test]
    fn segmento_e_preso_ao_contorno() {
        let q = quadro(100_000, 50_000);
        // Dentro: igual.
        assert_eq!(
            recortar_segmento(&q, (1_000, 10_000), (90_000, 10_000)),
            Some(((1_000, 10_000), (90_000, 10_000)))
        );
        // Pontas fora nos dois lados.
        assert_eq!(
            recortar_segmento(&q, (-1_000, 10_000), (101_000, 10_000)),
            Some(((0, 10_000), (100_000, 10_000)))
        );
        // Diagonal: sai pelo canto (0,0) e por x = 100.
        assert_eq!(
            recortar_segmento(&q, (-10_000, -10_000), (110_000, 110_000)),
            Some(((0, 0), (50_000, 50_000)))
        );
        // Inteiro fora, paralelo fora, só encosta.
        assert_eq!(
            recortar_segmento(&q, (-5_000, 10_000), (-1_000, 10_000)),
            None
        );
        assert_eq!(recortar_segmento(&q, (0, -500), (100_000, -500)), None);
        assert_eq!(recortar_segmento(&q, (-5_000, 10_000), (0, 10_000)), None);
    }

    #[test]
    fn poligono_e_recortado_pelo_contorno() {
        let q = quadro(100_000, 50_000);
        let dentro = vec![(1_000, 1_000), (5_000, 1_000), (5_000, 5_000)];
        assert_eq!(recortar_poligono(&q, &dentro), Some(dentro));
        // Quadrado que passa do canto superior direito: sobra o canto.
        let canto = vec![
            (90_000, 40_000),
            (110_000, 40_000),
            (110_000, 60_000),
            (90_000, 60_000),
        ];
        assert_eq!(
            recortar_poligono(&q, &canto),
            Some(vec![
                (90_000, 40_000),
                (100_000, 40_000),
                (100_000, 50_000),
                (90_000, 50_000)
            ])
        );
        // Inteiro fora e só encostando na borda: nada.
        let fora = vec![(101_000, 1_000), (105_000, 1_000), (105_000, 5_000)];
        assert_eq!(recortar_poligono(&q, &fora), None);
        let encosta = vec![(100_000, 1_000), (105_000, 1_000), (105_000, 5_000)];
        assert_eq!(recortar_poligono(&q, &encosta), None);
    }
}
