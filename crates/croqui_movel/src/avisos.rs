//! Avisos do móvel na parede: o que ele atrapalha (canto, pé-direito, distância da parede, uma
//! abertura, um ponto de instalação, outro móvel). Só lê: aviso nunca muda nem recusa nada.
//! As frases saem em mm, com vírgula e no máximo 1 casa decimal.

use croqui::elevacao::{Canto, Face};
use modelo::{Abertura, Fase, Id, Movel, Ponto, Projeto, TipoAbertura, TipoDePonto};

use crate::na_face::{Visto, refazer, vistos};

/// Até 1 mm é encosto, não aviso.
const TOQUE: f64 = 1.0;
/// Folga para o ponto na borda exata do móvel: a conta em ponto flutuante (sala girada) dá
/// 1299,9999999999 para 1300, e isso não pode decidir se o ponto avisa.
const FOLGA: f64 = 1e-6;

/// Um aviso sobre um móvel da parede.
#[derive(Clone, Debug, PartialEq)]
pub enum AvisoDoMovel {
    PassaDoCanto {
        canto: Canto,
        quanto: f64,
    },
    PassaDoPeDireito {
        quanto: f64,
    },
    LongeDaParede {
        quanto: f64,
    },
    DentroDaParede {
        quanto: f64,
    },
    NaFrenteDaAbertura {
        abertura: Id<Abertura>,
        tipo: TipoAbertura,
    },
    CobrePonto {
        ponto: Id<Ponto>,
        tipo: TipoDePonto,
        altura_a_definir: bool,
    },
    NoLugarDeOutroMovel {
        movel: Id<Movel>,
        nome: String,
    },
}

impl AvisoDoMovel {
    /// A frase para a tela, em português.
    pub fn frase(&self) -> String {
        match self {
            AvisoDoMovel::PassaDoCanto { canto, quanto } => {
                let lado = match canto {
                    Canto::Esquerdo => "esquerdo",
                    Canto::Direito => "direito",
                };
                format!(
                    "O móvel passa {} mm do canto {lado} da parede.",
                    mm(*quanto)
                )
            }
            AvisoDoMovel::PassaDoPeDireito { quanto } => {
                format!("O móvel passa {} mm do pé-direito.", mm(*quanto))
            }
            AvisoDoMovel::LongeDaParede { quanto } => {
                format!("O móvel está a {} mm da parede.", mm(*quanto))
            }
            AvisoDoMovel::DentroDaParede { quanto } => {
                format!("O móvel está {} mm para dentro da parede.", mm(*quanto))
            }
            AvisoDoMovel::NaFrenteDaAbertura { tipo, .. } => match tipo {
                TipoAbertura::Porta => "O móvel fica na frente de uma porta.".into(),
                TipoAbertura::Janela => "O móvel fica na frente de uma janela.".into(),
                TipoAbertura::Vao => "O móvel fica na frente de um vão.".into(),
            },
            AvisoDoMovel::CobrePonto {
                tipo,
                altura_a_definir,
                ..
            } => {
                if *altura_a_definir {
                    format!(
                        "{} pode ficar atrás do móvel: altura a definir.",
                        tipo.nome()
                    )
                } else {
                    format!("{} fica atrás do móvel.", tipo.nome())
                }
            }
            AvisoDoMovel::NoLugarDeOutroMovel { nome, .. } => {
                format!("O móvel ocupa o mesmo lugar de \"{nome}\".")
            }
        }
    }
}

/// Os avisos do móvel `movel` na face, na ordem: canto esquerdo, canto direito, pé-direito,
/// distância da parede; depois, da esquerda para a direita, aberturas, pontos e outros móveis.
pub fn avisos(
    projeto: &Projeto,
    face: &Face,
    movel: Id<Movel>,
) -> Result<Vec<AvisoDoMovel>, String> {
    let face = refazer(projeto, face)?;
    let todos = vistos(projeto, &face)?;
    let eu = todos
        .iter()
        .find(|v| v.m.movel == movel)
        .ok_or_else(|| "Esse móvel não está nesta parede.".to_string())?;
    let m = &eu.m;
    let (x0, x1) = (m.distancia, m.distancia + m.largura);
    let (z0, z1) = (m.base, m.base + m.altura);

    let mut lista = Vec::new();
    if -x0 > TOQUE {
        lista.push(AvisoDoMovel::PassaDoCanto {
            canto: Canto::Esquerdo,
            quanto: -x0,
        });
    }
    if x1 - face.largura > TOQUE {
        lista.push(AvisoDoMovel::PassaDoCanto {
            canto: Canto::Direito,
            quanto: x1 - face.largura,
        });
    }
    // Pé-direito só com cômodo: sem cômodo, `face.pe_direito` é a altura da parede (a maior), não
    // a do teto, e não há teto para conferir.
    if face.comodo.is_some() && z1 - face.pe_direito > TOQUE {
        lista.push(AvisoDoMovel::PassaDoPeDireito {
            quanto: z1 - face.pe_direito,
        });
    }
    if m.afastamento > TOQUE {
        lista.push(AvisoDoMovel::LongeDaParede {
            quanto: m.afastamento,
        });
    }
    if -m.afastamento > TOQUE {
        lista.push(AvisoDoMovel::DentroDaParede {
            quanto: -m.afastamento,
        });
    }

    // Itens: (borda esquerda na face, grupo: 0 abertura, 1 ponto, 2 móvel, aviso). A ordem de
    // entrada já é a de desempate (aberturas e pontos vêm da face em ordem de distância e `Id`;
    // os móveis entram por `Id`), e a ordenação estável por borda e grupo a preserva.
    let mut itens: Vec<(f64, u8, AvisoDoMovel)> = Vec::new();
    for ab in face.aberturas.iter().filter(|a| a.fase != Fase::Demolir) {
        let sobrepoe_x = sobrepoe([ab.distancia, ab.distancia + ab.largura], [x0, x1]);
        let sobrepoe_z = sobrepoe([ab.peitoril, ab.peitoril + ab.altura], [z0, z1]);
        if sobrepoe_x && sobrepoe_z {
            itens.push((
                ab.distancia,
                0,
                AvisoDoMovel::NaFrenteDaAbertura {
                    abertura: ab.id,
                    tipo: ab.tipo,
                },
            ));
        }
    }
    for p in face.pontos.iter().filter(|p| p.fase != Fase::Demolir) {
        if p.distancia < x0 - FOLGA || p.distancia > x1 + FOLGA {
            continue;
        }
        let altura_a_definir = match p.altura {
            Some(h) if h < z0 - FOLGA || h > z1 + FOLGA => continue,
            Some(_) => false,
            None => true,
        };
        itens.push((
            p.distancia,
            1,
            AvisoDoMovel::CobrePonto {
                ponto: p.id,
                tipo: p.tipo,
                altura_a_definir,
            },
        ));
    }
    let mut outros: Vec<&Visto> = todos
        .iter()
        .filter(|v| v.m.movel != movel && invadem(eu, v))
        .collect();
    outros.sort_by_key(|v| v.m.movel);
    for v in outros {
        itens.push((
            v.m.distancia,
            2,
            AvisoDoMovel::NoLugarDeOutroMovel {
                movel: v.m.movel,
                nome: v.m.nome.clone(),
            },
        ));
    }
    itens.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    lista.extend(itens.into_iter().map(|(_, _, aviso)| aviso));
    Ok(lista)
}

/// Dois intervalos se sobrepõem mais de 1 mm.
fn sobrepoe(a: [f64; 2], b: [f64; 2]) -> bool {
    a[1].min(b[1]) - a[0].max(b[0]) > TOQUE
}

/// Algum volume de `a` invade algum de `b` mais de 1 mm nos três eixos (x, z e a distância).
fn invadem(a: &Visto, b: &Visto) -> bool {
    a.volumes.iter().any(|va| {
        b.volumes
            .iter()
            .any(|vb| sobrepoe(va.x, vb.x) && sobrepoe(va.z, vb.z) && sobrepoe(va.d, vb.d))
    })
}

/// Um número em mm: sem separador de milhar, vírgula decimal, no máximo 1 casa, sem ",0".
pub(crate) fn mm(v: f64) -> String {
    let decimos = (v * 10.0).round() as i64;
    let sinal = if decimos < 0 { "-" } else { "" };
    let a = decimos.abs();
    if a % 10 == 0 {
        format!("{sinal}{}", a / 10)
    } else {
        format!("{sinal}{},{}", a / 10, a % 10)
    }
}
