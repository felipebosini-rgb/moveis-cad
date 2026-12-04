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
    /// Descrição de onde a geometria sai do contorno de corte, se sai.
    pub fora_do_contorno: Option<String>,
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
            destino: decidir(cfg, &q, u),
        })
        .collect()
}

fn dentro(q: &Quadro, p: P) -> bool {
    p.0 >= 0 && p.0 <= q.comp && p.1 >= 0 && p.1 <= q.larg
}

fn fora_se_algum_ponto(q: &Quadro, o_que: &str, pontos: &[P]) -> Option<String> {
    let fora = pontos.iter().find(|p| !dentro(q, **p))?;
    Some(format!(
        "{o_que} sai do contorno de corte ({} x {}) no ponto x {}, y {}",
        mm_txt(q.comp),
        mm_txt(q.larg),
        mm_txt(fora.0),
        mm_txt(fora.1)
    ))
}

fn decidir(cfg: &ConfigUsinagem, q: &Quadro, u: &Usinagem) -> Destino {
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
            let fora = fora_se_algum_ponto(
                q,
                &format!(
                    "furo de {} na face {}",
                    mm_txt(um(*diametro)),
                    nome_face(*face)
                ),
                &[centro],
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
            let (forma, ferramenta) = match cfg.rasgo {
                FerramentaRasgo::Serra => (
                    Forma::Linha {
                        a: de,
                        b: ate,
                        z: 0,
                    },
                    "SERRA",
                ),
                FerramentaRasgo::Fresa => (
                    Forma::Poligono(retangulo_do_rasgo(de, ate, um(*largura))),
                    "FRESA",
                ),
            };
            let pontos = match &forma {
                Forma::Linha { a, b, .. } => vec![*a, *b],
                Forma::Poligono(p) => p.clone(),
                Forma::Circulo { centro, .. } => vec![*centro],
            };
            let fora = fora_se_algum_ponto(
                q,
                &format!(
                    "rasgo de {} na face {}",
                    mm_txt(um(*largura)),
                    nome_face(*face)
                ),
                &pontos,
            );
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
                fora_do_contorno: fora,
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
            let fora =
                fora_se_algum_ponto(q, &format!("rebaixo na face {}", nome_face(*face)), &pontos);
            Destino::Desenha(Desenhada {
                verso: *face == Face::Verso,
                forma: Forma::Poligono(pontos),
                camada: TipoDeCamada::Rebaixo,
                variaveis: Variaveis {
                    profundidade: Some(*profundidade),
                    face: Some(*face),
                    ferramenta: Some("FRESA".to_owned()),
                    ..Variaveis::default()
                },
                fora_do_contorno: fora,
            })
        }
        Usinagem::Recorte { contorno, .. } => {
            if !usina(Face::Principal) {
                return Destino::Omite(Motivo::RecorteSemFacePrincipal);
            }
            if contorno.len() < 3 {
                return Destino::Omite(Motivo::SemGeometria("recorte com menos de 3 pontos"));
            }
            let pontos: Vec<P> = contorno
                .iter()
                .map(|p| (um(p.x) + q.soma.0, um(p.y) + q.soma.1))
                .collect();
            let fora = fora_se_algum_ponto(q, "recorte", &pontos);
            Destino::Desenha(Desenhada {
                verso: false,
                forma: Forma::Poligono(pontos),
                camada: TipoDeCamada::Recorte,
                variaveis: variaveis_de_corte(q, Face::Principal),
                fora_do_contorno: fora,
            })
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn retangulo_de_rasgo_horizontal() {
        let r = retangulo_do_rasgo((0, 10_000), (50_000, 10_000), 6_000);
        assert_eq!(
            r,
            vec![(0, 13_000), (50_000, 13_000), (50_000, 7_000), (0, 7_000)]
        );
    }
}
