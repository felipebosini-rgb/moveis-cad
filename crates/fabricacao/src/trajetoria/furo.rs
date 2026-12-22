//! Furos da face principal: a broca desce em passadas, ou a fresa desce em passadas (furo do
//! diâmetro dela) ou faz uma hélice (furo maior que ela).
//!
//! Escolha da ferramenta, nesta ordem: a primeira broca do cadastro com o diâmetro exato e
//! comprimento útil para a profundidade; senão a primeira fresa com uso `Furo`, diâmetro menor ou
//! igual ao do furo e comprimento para a profundidade. Sem nenhuma, `FB020`.
//!
//! Furo até `FOLGA_DO_FURO_DE_FRESA_UM` maior que a fresa é feito como furo do diâmetro dela, em
//! mergulho, sem hélice. Ele sai até essa folga menor no diâmetro (fresa de 12 faz 12 para um furo
//! de 12,1). Decisão registrada na segunda revisão (R9).

use super::contorno;
use super::{Ctx, ErroTrajetoria, Movimento, Operacao, P, TipoDeOperacao};
use crate::maquina::{Ferramenta, SentidoDoCorte, TipoFerramenta, UsoDaFresa};

/// Folga (µm) até a qual um furo maior que a fresa é feito como furo do diâmetro dela, em mergulho:
/// 0,1 mm. O furo sai até essa folga menor no diâmetro. Acima dela, a fresa faz hélice.
const FOLGA_DO_FURO_DE_FRESA_UM: i64 = 100;

/// Operação de um furo de `diametro` e `profundidade` (micrômetros) no centro `centro` da chapa.
pub(crate) fn operacao(
    ctx: &Ctx,
    peca: &str,
    centro: P,
    diametro: i64,
    profundidade: i64,
) -> Result<Operacao, ErroTrajetoria> {
    let ferramenta = escolher(ctx, diametro, profundidade).ok_or_else(|| {
        ErroTrajetoria::SemFerramenta {
            peca: peca.to_owned(),
            operacao: format!("furo de {} mm", mm(diametro)),
            motivo: format!(
                "nenhuma broca nem fresa de furo do cadastro serve ao diâmetro {} mm com {} mm de profundidade",
                mm(diametro),
                mm(profundidade)
            ),
        }
    })?;
    let folga = diametro - i64::from(ferramenta.diametro.um());
    let movimentos =
        if ferramenta.tipo == TipoFerramenta::Broca || folga <= FOLGA_DO_FURO_DE_FRESA_UM {
            mergulho(ctx, centro, profundidade, ferramenta)
        } else {
            helice(ctx, centro, diametro, profundidade, ferramenta, peca)?
        };
    Ok(Operacao {
        tipo: TipoDeOperacao::Furo,
        ferramenta: ferramenta.posicao,
        peca: peca.to_owned(),
        movimentos,
    })
}

fn mm(um: i64) -> f64 {
    um as f64 / 1_000.0
}

/// A ferramenta do furo (ver o módulo).
fn escolher<'a>(ctx: &Ctx<'a>, diametro: i64, profundidade: i64) -> Option<&'a Ferramenta> {
    let serve = |f: &Ferramenta| i64::from(f.comprimento_util.um()) >= profundidade;
    ctx.maquina
        .ferramentas
        .iter()
        .find(|f| {
            f.tipo == TipoFerramenta::Broca && i64::from(f.diametro.um()) == diametro && serve(f)
        })
        .or_else(|| {
            ctx.maquina
                .fresas_para(UsoDaFresa::Furo)
                .find(|f| i64::from(f.diametro.um()) <= diametro && serve(f))
        })
}

/// Número de passadas: `ceil(profundidade / profundidade_por_passada)`, no mínimo uma.
pub(crate) fn passadas(profundidade: i64, por_passada: i64) -> i64 {
    ((profundidade + por_passada - 1) / por_passada).max(1)
}

/// Mergulho em passadas iguais, com a ferramenta subindo à altura segura a cada passada (quebra
/// de cavaco). A descida dentro do material é com o avanço de entrada.
fn mergulho(ctx: &Ctx, (x, y): P, profundidade: i64, f: &Ferramenta) -> Vec<Movimento> {
    let n = passadas(profundidade, i64::from(f.profundidade_por_passada.um()));
    let topo = ctx.altura_segura;
    let mut movimentos = vec![Movimento::Rapido { x, y, z: topo }];
    for k in 1..=n {
        movimentos.push(Movimento::Corte {
            x,
            y,
            z: -(profundidade * k / n),
            avanco: f.avanco_de_entrada,
        });
        movimentos.push(Movimento::Rapido { x, y, z: topo });
    }
    movimentos
}

/// Furo maior que a fresa: a fresa anda em círculos de raio decrescente, de `(D - d) / 2` até o
/// centro, com passo de `passo_lateral` % do diâmetro dela. O círculo externo desce em hélice: cada
/// passada desce pela rampa (`comprimento_da_rampa`, com mais de uma volta quando o círculo é
/// pequeno) e fecha a volta no fundo da passada. Os demais círculos são voltas planas no fundo.
/// A descida dentro do material é com o avanço de entrada; o resto, com o de corte (a mesma regra
/// do contorno). No fim, a rampa é refeita no fundo, para não sobrar cunha. O sentido é o do
/// cadastro: discordante gira no horário, concordante no anti-horário (furo é corte interno).
fn helice(
    ctx: &Ctx,
    (cx, cy): P,
    diametro: i64,
    profundidade: i64,
    f: &Ferramenta,
    peca: &str,
) -> Result<Vec<Movimento>, ErroTrajetoria> {
    let d = i64::from(f.diametro.um());
    let raio_maximo = (diametro - d) / 2;
    let passo = (d * i64::from(ctx.corte.passo_lateral) / 100).max(1);
    let mut raios = Vec::new();
    let mut r = raio_maximo;
    while r > 0 {
        raios.push(r);
        r -= passo;
    }
    let Some(&raio_externo) = raios.first() else {
        return Err(ErroTrajetoria::Geometria {
            peca: peca.to_owned(),
            motivo: format!(
                "o furo de {} mm é maior que a fresa de {} mm por menos de 2 µm: a fresa não faz esse furo",
                mm(diametro),
                mm(d)
            ),
        });
    };
    let n = passadas(profundidade, i64::from(f.profundidade_por_passada.um()));
    let topo = ctx.altura_segura;
    let horario = ctx.corte.sentido == SentidoDoCorte::Discordante;
    let (entrada, corte) = (f.avanco_de_entrada, f.avanco_de_corte);
    let rampa = contorno::mm(i64::from(ctx.corte.comprimento_da_rampa.um()));
    let externo = circulo(cx, cy, raio_externo, horario);
    let dist = contorno::distancia_da_volta(&externo, rampa);
    let (x0, y0) = (cx + raio_externo, cy);
    let mut movimentos = vec![
        Movimento::Rapido {
            x: x0,
            y: y0,
            z: topo,
        },
        Movimento::Corte {
            x: x0,
            y: y0,
            z: 0,
            avanco: entrada,
        },
    ];
    let mut atual = (x0, y0);
    for k in 0..n {
        let z_topo = -(profundidade * k / n);
        let z_fundo = -(profundidade * (k + 1) / n);
        if atual != (x0, y0) {
            // Da volta interna de volta ao início do círculo externo, na profundidade da passada.
            movimentos.push(Movimento::Corte {
                x: x0,
                y: y0,
                z: z_topo,
                avanco: corte,
            });
        }
        let (descida, fim) = contorno::percorrer(
            &externo,
            contorno::mm(z_topo),
            contorno::mm(z_fundo),
            rampa,
            dist,
            entrada,
            corte,
        );
        movimentos.extend(descida);
        atual = fim_em_inteiro(fim);
        for &r in raios.iter().skip(1) {
            movimentos.extend(volta_plana(cx, cy, r, z_fundo, horario, corte, atual));
            atual = (cx + r, cy);
        }
    }
    // A rampa de cada passada só chega ao fundo no fim dela: o trecho da rampa é refeito no fundo.
    let z_fundo = -profundidade;
    if atual != (x0, y0) {
        movimentos.push(Movimento::Corte {
            x: x0,
            y: y0,
            z: z_fundo,
            avanco: corte,
        });
    }
    let (fundo, fim) = contorno::percorrer(
        &externo,
        contorno::mm(z_fundo),
        contorno::mm(z_fundo),
        rampa,
        rampa,
        corte,
        corte,
    );
    movimentos.extend(fundo);
    let (x, y) = fim_em_inteiro(fim);
    movimentos.push(Movimento::Rapido { x, y, z: topo });
    Ok(movimentos)
}

/// Ponto de milímetros (do caminho) em micrômetros inteiros.
fn fim_em_inteiro(p: (f64, f64)) -> P {
    (contorno::um(p.0), contorno::um(p.1))
}

/// O círculo de centro `(cx, cy)` e raio `raio` (micrômetros) como caminho fechado de dois meios
/// arcos: a volta inteira nunca sai como um arco de fim igual ao início. Começa em `(cx + raio, cy)`.
fn circulo(cx: i64, cy: i64, raio: i64, horario: bool) -> contorno::Laco {
    let (centro, r) = ((contorno::mm(cx), contorno::mm(cy)), contorno::mm(raio));
    let meia = std::f64::consts::PI * r;
    let segundo = if horario {
        -std::f64::consts::PI
    } else {
        std::f64::consts::PI
    };
    contorno::Laco {
        trechos: vec![
            contorno::Trecho::Arco {
                centro,
                raio: r,
                horario,
                ang_a: 0.0,
                comprimento: meia,
            },
            contorno::Trecho::Arco {
                centro,
                raio: r,
                horario,
                ang_a: segundo,
                comprimento: meia,
            },
        ],
        perimetro: 2.0 * meia,
    }
}

/// Volta plana (no fundo, com o avanço de corte) num círculo de raio `raio` a partir de `atual`: vai
/// radialmente até o ponto `(cx + raio, cy)` e dá a volta em dois meios arcos.
fn volta_plana(
    cx: i64,
    cy: i64,
    raio: i64,
    z: i64,
    horario: bool,
    avanco: u32,
    atual: P,
) -> Vec<Movimento> {
    let mut movimentos = Vec::with_capacity(3);
    let inicio = (cx + raio, cy);
    if atual != inicio {
        movimentos.push(Movimento::Corte {
            x: inicio.0,
            y: inicio.1,
            z,
            avanco,
        });
    }
    for x in [cx - raio, cx + raio] {
        movimentos.push(Movimento::Arco {
            x,
            y: cy,
            z,
            cx,
            cy,
            horario,
            avanco,
        });
    }
    movimentos
}
