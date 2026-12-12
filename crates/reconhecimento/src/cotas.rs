//! Conferência das cotas lineares e alinhadas do desenho contra a geometria reconhecida
//! (regra COT-01).

use crate::preparo::{DesenhoPreparado, extrair_numero_cota};
use crate::tipos::{Aviso, CodigoAviso, ParedeProposta, ResumoDeCotas};

const TOL_COTA_MM: f64 = 5.0;

/// Resultado da conferência de cotas (COT-01).
pub struct ResultadoCotas {
    pub resumo: ResumoDeCotas,
    pub avisos: Vec<Aviso>,
}

/// Executa COT-01 sobre as cotas lineares/alinhadas extraídas do desenho.
pub fn conferir_cotas(desenho: &DesenhoPreparado, paredes: &[ParedeProposta]) -> ResultadoCotas {
    let mut resumo = ResumoDeCotas::default();
    let mut avisos = Vec::new();

    for cota in &desenho.cotas {
        let dist_geom = (cota.ponto14.x - cota.ponto13.x).hypot(cota.ponto14.y - cota.ponto13.y);
        if dist_geom < 10.0 {
            continue;
        }
        resumo.conferidas += 1;

        // 1. Verifica se o texto da cota foi sobrescrito manualmente com número diferente da geometria
        let texto = cota.texto_sobrescrito.trim();
        let tem_sobrescrita = !texto.is_empty() && !texto.contains("<>");
        if tem_sobrescrita && let Some(num_bruto) = extrair_numero_cota(texto) {
            let valor_mm = converter_cota_para_mm(num_bruto, dist_geom, desenho.unidade_usada);
            if (valor_mm - dist_geom).abs() > TOL_COTA_MM {
                resumo.texto_falso += 1;
                continue;
            }
        }

        // 2. Se a medida armazenada no DXF/DWG difere da distância geométrica > 5 mm
        if cota.medida_mm > 1.0 && (cota.medida_mm - dist_geom).abs() > TOL_COTA_MM {
            resumo.divergentes += 1;
            continue;
        }

        // 3. Confere com paredes paralelas próximas cujas pontas casem com ponto13/ponto14
        let mut divergiu_parede = false;
        for p in paredes {
            let len_p = (p.fim.x - p.inicio.x).hypot(p.fim.y - p.inicio.y);
            let d1 = (cota.ponto13.x - p.inicio.x).hypot(cota.ponto13.y - p.inicio.y);
            let d2 = (cota.ponto14.x - p.fim.x).hypot(cota.ponto14.y - p.fim.y);
            let d1_inv = (cota.ponto13.x - p.fim.x).hypot(cota.ponto13.y - p.fim.y);
            let d2_inv = (cota.ponto14.x - p.inicio.x).hypot(cota.ponto14.y - p.inicio.y);
            let casa_pontas = (d1 <= 25.0 && d2 <= 25.0) || (d1_inv <= 25.0 && d2_inv <= 25.0);
            if casa_pontas && (len_p - dist_geom).abs() > TOL_COTA_MM {
                divergiu_parede = true;
                break;
            }
        }

        if divergiu_parede {
            resumo.divergentes += 1;
        } else {
            resumo.bateram += 1;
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
                "{} cotas do desenho divergem da geometria reconhecida em mais de 5 mm",
                resumo.divergentes
            ),
            contagem: Some(resumo.divergentes),
            comprimento_total_mm: None,
        });
    }

    ResultadoCotas { resumo, avisos }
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
