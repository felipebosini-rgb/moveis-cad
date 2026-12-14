//! Conferência das cotas lineares e alinhadas do desenho contra a geometria reconhecida
//! (regra COT-01).
//!
//! Cada cota acha os itens reconhecidos cujos extremos ou faces ficam a até 5 mm dos seus
//! pontos de definição (13 e 14). Três estados: bateu (a medida do modelo, tomada na direção
//! da cota, bate com o valor que a cota mostra), divergiu (as paredes achadas viram `Duvida`
//! com o motivo `CotaDoDwgDiferente`) e sem item (nada perto: não é comparada).

use modelo::PontoPlanta;

use crate::preparo::{DesenhoPreparado, extrair_numero_cota};
use crate::tipos::{Aviso, Certeza, CodigoAviso, CodigoDeMotivo, ParedeProposta, ResumoDeCotas};

const TOL_COTA_MM: f64 = 5.0;

/// Resultado da conferência de cotas (COT-01).
pub struct ResultadoCotas {
    pub resumo: ResumoDeCotas,
    pub avisos: Vec<Aviso>,
}

/// Executa COT-01 sobre as cotas lineares/alinhadas extraídas do desenho. As paredes que uma
/// cota divergente acha ficam como `Duvida`, com o motivo `CotaDoDwgDiferente`.
pub fn conferir_cotas(
    desenho: &DesenhoPreparado,
    paredes: &mut [ParedeProposta],
) -> ResultadoCotas {
    let mut resumo = ResumoDeCotas::default();
    let mut avisos = Vec::new();

    for cota in &desenho.cotas {
        let (dx, dy) = (
            cota.ponto14.x - cota.ponto13.x,
            cota.ponto14.y - cota.ponto13.y,
        );
        if dx.hypot(dy) < 10.0 {
            continue;
        }
        resumo.conferidas += 1;

        // Medida tomada na direção da cota (não na reta entre as pontas).
        let rad = cota.rotacao_graus.to_radians();
        let (ux, uy) = (rad.cos(), rad.sin());
        let medida_dir = (dx * ux + dy * uy).abs();

        // 1. Texto sobrescrito que não bate com a própria geometria da cota: o desenho está fora
        // de escala ali. Não entra na comparação com o modelo.
        let texto = cota.texto_sobrescrito.trim();
        let valor_escrito = if !texto.is_empty() && !texto.contains("<>") {
            extrair_numero_cota(texto)
                .map(|num| converter_cota_para_mm(num, medida_dir, desenho.unidade_usada))
        } else {
            None
        };
        if let Some(v) = valor_escrito
            && (v - medida_dir).abs() > TOL_COTA_MM
        {
            resumo.texto_falso += 1;
            continue;
        }

        // 2. Paredes com um extremo (eixo ou face) a até 5 mm de cada ponta da cota.
        let casadas: Vec<(usize, f64)> = paredes
            .iter()
            .enumerate()
            .filter_map(|(k, p)| {
                medida_no_modelo(p, cota.ponto13, cota.ponto14, ux, uy).map(|m| (k, m))
            })
            .collect();
        if casadas.is_empty() {
            resumo.sem_item += 1;
            continue;
        }

        // 3. O valor que a cota mostra: o texto escrito, senão a medida da cota, senão a geometria.
        let mostrado = valor_escrito.unwrap_or(if cota.medida_mm > 1.0 {
            cota.medida_mm
        } else {
            medida_dir
        });

        let divergentes: Vec<usize> = casadas
            .iter()
            .filter(|(_, m)| (m - mostrado).abs() > TOL_COTA_MM)
            .map(|(k, _)| *k)
            .collect();
        if divergentes.is_empty() {
            resumo.bateram += 1;
        } else {
            resumo.divergentes += 1;
            for k in divergentes {
                let p = &mut paredes[k];
                p.certeza = Certeza::Duvida;
                if !p.motivos.contains(&CodigoDeMotivo::CotaDoDwgDiferente) {
                    p.motivos.push(CodigoDeMotivo::CotaDoDwgDiferente);
                }
            }
        }
    }

    if resumo.texto_falso > 0 {
        avisos.push(Aviso {
            codigo: CodigoAviso::CotaComTextoFalso,
            mensagem: format!(
                "{} cotas do desenho têm texto sobrescrito diferente da medida geométrica",
                resumo.texto_falso
            ),
            contagem: Some(resumo.texto_falso),
            comprimento_total_mm: None,
        });
    }
    if resumo.divergentes > 0 {
        avisos.push(Aviso {
            codigo: CodigoAviso::CotaDoDwgDiferente,
            mensagem: format!(
                "{} cotas do desenho divergem dos itens reconhecidos em mais de 5 mm",
                resumo.divergentes
            ),
            contagem: Some(resumo.divergentes),
            comprimento_total_mm: None,
        });
    }

    ResultadoCotas { resumo, avisos }
}

/// Se a parede tem um extremo (eixo ou face) a até 5 mm de uma ponta da cota e outro a até 5 mm
/// da outra, devolve a distância entre os dois, medida na direção da cota.
fn medida_no_modelo(
    p: &ParedeProposta,
    ponto13: PontoPlanta,
    ponto14: PontoPlanta,
    ux: f64,
    uy: f64,
) -> Option<f64> {
    let (wx, wy) = (p.fim.x - p.inicio.x, p.fim.y - p.inicio.y);
    let comprimento = wx.hypot(wy);
    if comprimento < 1e-9 {
        return None;
    }
    let (nx, ny) = (-wy / comprimento, wx / comprimento);
    let h = 0.5 * p.espessura;
    let extremos = [
        p.inicio,
        p.fim,
        PontoPlanta::novo(p.inicio.x + nx * h, p.inicio.y + ny * h),
        PontoPlanta::novo(p.inicio.x - nx * h, p.inicio.y - ny * h),
        PontoPlanta::novo(p.fim.x + nx * h, p.fim.y + ny * h),
        PontoPlanta::novo(p.fim.x - nx * h, p.fim.y - ny * h),
    ];
    let perto =
        |alvo: PontoPlanta, q: &PontoPlanta| (alvo.x - q.x).hypot(alvo.y - q.y) <= TOL_COTA_MM;
    let do_ponto = |alvo: PontoPlanta| extremos.iter().find(|q| perto(alvo, q)).copied();
    let (q13, q14) = match (do_ponto(ponto13), do_ponto(ponto14)) {
        (Some(a), Some(b)) => (a, b),
        _ => return None,
    };
    Some(((q14.x - q13.x) * ux + (q14.y - q13.y) * uy).abs())
}

fn converter_cota_para_mm(valor: f64, dist_geom_mm: f64, unidade_usada: f64) -> f64 {
    // Testa a unidade do desenho e, se o texto for claramente em metros (ex.: 4,00 para 4000 mm),
    // escolhe a interpretação mais próxima da escala real apenas quando coincide com m/cm/mm.
    let direto = valor * unidade_usada;
    if (direto - dist_geom_mm).abs() <= TOL_COTA_MM {
        return direto;
    }
    for fator in [1.0, 10.0, 1000.0] {
        let cand = valor * fator;
        if (cand - dist_geom_mm).abs() <= TOL_COTA_MM {
            return cand;
        }
    }
    // Se nenhum bateu, assume a unidade cujo fator deixa na mesma ordem de grandeza da geometria
    let mut melhor = direto;
    let mut melhor_raz = f64::INFINITY;
    for fator in [1.0, 10.0, 1000.0] {
        let cand = valor * fator;
        let raz = (cand / dist_geom_mm.max(1.0)).ln().abs();
        if raz < melhor_raz {
            melhor_raz = raz;
            melhor = cand;
        }
    }
    melhor
}
