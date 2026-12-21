//! Furos da face principal: a broca desce em passadas, ou a fresa desce em passadas (furo do
//! diâmetro dela) ou faz uma hélice (furo maior que ela).
//!
//! Escolha da ferramenta, nesta ordem: a primeira broca do cadastro com o diâmetro exato e
//! comprimento útil para a profundidade; senão a primeira fresa com uso `Furo`, diâmetro menor ou
//! igual ao do furo e comprimento para a profundidade. Sem nenhuma, `FB018`.

use super::{Ctx, ErroTrajetoria, Movimento, Operacao, P, TipoDeOperacao};
use crate::maquina::{Ferramenta, TipoFerramenta, UsoDaFresa};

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
    let movimentos = if ferramenta.tipo == TipoFerramenta::Broca
        || i64::from(ferramenta.diametro.um()) == diametro
    {
        mergulho(ctx, centro, profundidade, ferramenta)
    } else {
        helice(ctx, centro, diametro, profundidade, ferramenta)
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
/// centro, com passo de `passo_lateral` % do diâmetro dela. Em cada passada (profundidade total
/// dividida em partes iguais), o círculo externo desce em hélice uma volta e depois dá uma volta
/// plana no fundo da passada; os demais círculos, do externo para o interno, são voltas planas no
/// fundo. Assim todo ponto do furo chega à profundidade final, e nada sai do diâmetro pedido.
fn helice(
    ctx: &Ctx,
    (cx, cy): P,
    diametro: i64,
    profundidade: i64,
    f: &Ferramenta,
) -> Vec<Movimento> {
    let d = i64::from(f.diametro.um());
    let raio_maximo = (diametro - d) / 2;
    let passo = (d * i64::from(ctx.corte.passo_lateral) / 100).max(1);
    let mut raios = Vec::new();
    let mut r = raio_maximo;
    while r > 0 {
        raios.push(r);
        r -= passo;
    }
    let n = passadas(profundidade, i64::from(f.profundidade_por_passada.um()));
    let topo = ctx.altura_segura;
    let ponto = |r: i64| (cx + r, cy);
    let (x0, y0) = ponto(raios[0]);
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
            avanco: f.avanco_de_entrada,
        },
    ];
    let mut atual = (x0, y0);
    for k in 0..n {
        let z_topo = -(profundidade * k / n);
        let z_fundo = -(profundidade * (k + 1) / n);
        for (i, &r) in raios.iter().enumerate() {
            let inicio = ponto(r);
            if atual != inicio {
                // Entre círculos o movimento é radial, no nível em que a fresa já está.
                let z = if i == 0 { z_topo } else { z_fundo };
                movimentos.push(Movimento::Corte {
                    x: inicio.0,
                    y: inicio.1,
                    z,
                    avanco: f.avanco_de_entrada,
                });
            }
            // O círculo externo desce a passada em hélice (o z sai de `z_topo`, de onde a fresa
            // veio). A hélice só chega ao fundo num ponto do círculo: a volta plana a seguir
            // fecha o fundo em todo o círculo. Os demais círculos já estão no fundo.
            let arco = Movimento::Arco {
                x: inicio.0,
                y: inicio.1,
                z: z_fundo,
                cx,
                cy,
                horario: true,
                avanco: f.avanco_de_corte,
            };
            movimentos.push(arco);
            if i == 0 {
                movimentos.push(arco);
            }
            atual = inicio;
        }
    }
    movimentos.push(Movimento::Rapido {
        x: atual.0,
        y: atual.1,
        z: topo,
    });
    movimentos
}
