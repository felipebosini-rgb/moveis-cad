//! Suporte de prateleira: uma coluna de pinos na lateral, um por furo, e o calço em L que a
//! prateleira apoia.
//!
//! `pecas` = [lateral, prateleira]. Cada furo da lateral tem um pino: um cilindro do diâmetro do
//! furo, da profundidade do furo para dentro da lateral mais 6 mm para fora dela. O calço é uma
//! caixa de 10 × 8 × 2 mm sob a prateleira, saindo da face da lateral para dentro do vão, no
//! lugar da coluna. Os 6 mm do pino passam da face da lateral: a folga da caixa de tolerância
//! cresce deles, só para fora da lateral.

use modelo::{FerragemAplicada, Id, RegraSuportePrateleira};

use super::peca::Peca;
use super::primitivas::{Vetor, caixa_orientada, cilindro, cruz, unitario};
use super::{Desenho, Detalhe, medida_util};

/// Quanto o pino passa para fora da face da lateral (mm).
const SAIDA_DO_PINO_MM: f64 = 6.0;
/// Lados de cada pino (no completo).
const LADOS_DO_PINO: usize = 8;
/// Calço em L: 10 mm para dentro do vão, 8 mm ao longo da coluna, 2 mm de espessura.
const AVANCO_DO_CALCO_MM: f64 = 10.0;
const LARGURA_DO_CALCO_MM: f64 = 8.0;
const ESPESSURA_DO_CALCO_MM: f64 = 2.0;

/// Desenha o suporte de prateleira. `pecas` = [lateral, prateleira].
pub(crate) fn desenhar(
    _regra: &RegraSuportePrateleira,
    pecas: &[Peca],
    id: Id<FerragemAplicada>,
    detalhe: Detalhe,
) -> Result<Desenho, String> {
    let (Some(lateral), Some(prateleira)) = (pecas.first(), pecas.get(1)) else {
        return Err("o suporte precisa da lateral e da prateleira".to_owned());
    };
    let furos = lateral.furos(id);
    let Some(primeiro) = furos.first() else {
        return Err("a lateral não tem os furos do suporte".to_owned());
    };
    // Os pinos têm até 8 lados: um suporte tem até sete furos, e com 12 lados a ferragem passaria
    // do teto de 300 triângulos.
    let segmentos = detalhe.segmentos().min(LADOS_DO_PINO);
    let mut triangulos = Vec::new();
    for furo in &furos {
        let raio = medida_util("o diâmetro do pino", furo.diametro)? / 2.0;
        let profundidade = medida_util("a profundidade do pino", furo.profundidade)?;
        let saida = lateral.saida_movel(furo.face);
        triangulos.extend(cilindro(
            lateral.fundo_movel(furo),
            saida,
            raio,
            profundidade + SAIDA_DO_PINO_MM,
            segmentos,
        ));
    }

    // Calço: sob a face de baixo da prateleira (dois milímetros), na linha da coluna, saindo da
    // face da lateral para dentro do vão. `saida_movel` aponta para fora da lateral, isto é, para o
    // vão (a face furada olha para o vão): o calço vai nesse sentido, e não para dentro da madeira.
    let (minimo, _) = prateleira.caixa_movel();
    let para_o_vao = lateral.saida_movel(primeiro.face);
    let eixo_w = [0.0, 0.0, 1.0];
    let eixo_v = unitario(cruz(eixo_w, para_o_vao))
        .ok_or_else(|| "a lateral do suporte não é vertical".to_owned())?;
    let boca = lateral.boca_movel(primeiro);
    let origem: Vetor = [
        boca[0] - eixo_v[0] * LARGURA_DO_CALCO_MM / 2.0,
        boca[1] - eixo_v[1] * LARGURA_DO_CALCO_MM / 2.0,
        minimo[2] - ESPESSURA_DO_CALCO_MM,
    ];
    triangulos.extend(caixa_orientada(
        origem,
        para_o_vao,
        eixo_v,
        eixo_w,
        [
            AVANCO_DO_CALCO_MM,
            LARGURA_DO_CALCO_MM,
            ESPESSURA_DO_CALCO_MM,
        ],
    ));

    Ok(Desenho {
        triangulos,
        folga_para_fora: Some((lateral.saida_movel(primeiro.face), SAIDA_DO_PINO_MM)),
        avisos: Vec::new(),
    })
}
