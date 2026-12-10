//! Desenho da dobradiça de caneco: o caneco e o aro na porta, o calço na lateral e o braço que
//! liga os dois.
//!
//! Tudo sai dos furos que a ferragem já tem: o caneco é o furo da porta (diâmetro e
//! profundidade dele), o calço são os dois furos da lateral. A curva, a meia e a supercurva
//! saem da posição real desses furos (a porta sobreposta ou embutida), por isso não há campo
//! para o tipo de braço: o desenho só segue a furação.
//!
//! O braço tem duas barras de seção 15 × 10: a primeira vai do centro do caneco, 5 mm acima da
//! face da porta, até um ponto 5 mm acima da face da lateral, na altura do caneco e 8 mm para
//! dentro a partir da face interna da porta; a segunda corre pela lateral, para dentro da caixa,
//! até `forma.comprimento_braco` (padrão: a distância do calço à borda, mais 25) medidos a partir
//! da face interna da porta. "Para dentro" é o sentido normal da face furada da porta, que aponta
//! da porta para a peça oposta.

use modelo::{FerragemAplicada, FormaFerragem, Id, RegraDobradicaCaneco};

use super::peca::Peca;
use super::primitivas::{
    SEGMENTOS, Triangulo, Vetor, barra, caixa_orientada, cilindro, cruz, escala, produto, soma,
    subtrai, unitario,
};
use super::{Desenho, medida_util, ou_padrao};

/// Seção do braço (mm): a largura e a altura das duas barras.
const SECAO_DO_BRACO: (f64, f64) = (15.0, 10.0);
/// Quanto o aro do caneco sai da face da porta (mm).
const ARO_MM: f64 = 2.0;
/// Quanto a primeira barra do braço fica acima das faces (mm).
const ALTURA_DO_BRACO_MM: f64 = 5.0;
/// Distância da face interna da porta até o ponto em que o braço encontra a lateral (mm).
const RECUO_DO_BRACO_MM: f64 = 8.0;
/// Largura e espessura do calço (mm); o comprimento é a distância entre os furos mais 18.
const LARGURA_DO_CALCO_MM: f64 = 14.0;
const ESPESSURA_DO_CALCO_MM: f64 = 3.0;
const MARGEM_DO_CALCO_MM: f64 = 18.0;
/// Padrão do comprimento do braço, medido a partir do calço (mm).
const EXTRA_DO_BRACO_MM: f64 = 25.0;

/// Desenha a dobradiça. `pecas` = [lateral, porta], como as chapas da ferragem.
pub(crate) fn desenhar(
    regra: &RegraDobradicaCaneco,
    forma: &FormaFerragem,
    pecas: &[Peca],
    id: Id<FerragemAplicada>,
) -> Result<Desenho, String> {
    let (Some(lateral), Some(porta)) = (pecas.first(), pecas.get(1)) else {
        return Err("a dobradiça precisa da lateral e da porta".to_owned());
    };
    let furos_porta = porta.furos(id);
    let furos_lateral = lateral.furos(id);
    let caneco = furos_porta
        .first()
        .ok_or_else(|| "a porta não tem o furo do caneco".to_owned())?;
    let (calco_1, calco_2) = match furos_lateral.as_slice() {
        [a, b, ..] => (a, b),
        _ => return Err("a lateral não tem os dois furos do calço".to_owned()),
    };

    let diametro_caneco = medida_util("o diâmetro do caneco", caneco.diametro)?;
    let profundidade_caneco = medida_util("a profundidade do caneco", caneco.profundidade)?;

    // Caneco: a boca na face da porta, o aro de 2 mm para fora e o corpo para dentro.
    let boca_caneco = porta.boca_movel(caneco);
    // Sentido para fora da porta (para a caixa): é o que o braço e o aro seguem.
    let para_fora_porta = porta.saida_movel(caneco.face);
    let mut triangulos: Vec<Triangulo> = cilindro(
        soma(boca_caneco, escala(para_fora_porta, ARO_MM)),
        escala(para_fora_porta, -1.0),
        diametro_caneco / 2.0,
        profundidade_caneco + ARO_MM,
        SEGMENTOS,
    );

    // Calço: a caixa sobre a face da lateral, no meio dos dois furos.
    let boca_1 = lateral.boca_movel(calco_1);
    let boca_2 = lateral.boca_movel(calco_2);
    let distancia_furos = super::primitivas::norma(subtrai(boca_2, boca_1));
    let eixo_u = unitario(subtrai(boca_2, boca_1))
        .ok_or_else(|| "os dois furos do calço estão no mesmo ponto".to_owned())?;
    let comprimento_calco = medida_util(
        "o comprimento do calço",
        distancia_furos + MARGEM_DO_CALCO_MM,
    )?;
    let para_fora_lateral = lateral.saida_movel(calco_1.face);
    let eixo_v = unitario(cruz(para_fora_lateral, eixo_u))
        .ok_or_else(|| "a lateral não é perpendicular à linha dos furos".to_owned())?;
    let meio = escala(soma(boca_1, boca_2), 0.5);
    let origem = subtrai(
        subtrai(meio, escala(eixo_u, comprimento_calco / 2.0)),
        escala(eixo_v, LARGURA_DO_CALCO_MM / 2.0),
    );
    triangulos.extend(caixa_orientada(
        origem,
        eixo_u,
        eixo_v,
        para_fora_lateral,
        [
            comprimento_calco,
            LARGURA_DO_CALCO_MM,
            ESPESSURA_DO_CALCO_MM,
        ],
    ));

    // Braço: a primeira barra do caneco à lateral; a segunda pela lateral para dentro.
    let comprimento_braco = medida_util(
        "o comprimento do braço",
        ou_padrao(
            forma.comprimento_braco,
            regra.distancia_calco_borda.mm() + EXTRA_DO_BRACO_MM,
        ),
    )?;
    // Distância, medida a partir da face interna da porta, até um ponto da caixa.
    let a_partir_da_porta = |p: Vetor| produto(subtrai(p, boca_caneco), para_fora_porta);
    let ponto_no_braco = soma(
        soma(
            meio,
            escala(para_fora_porta, RECUO_DO_BRACO_MM - a_partir_da_porta(meio)),
        ),
        escala(para_fora_lateral, ALTURA_DO_BRACO_MM),
    );
    let saindo_do_caneco = soma(boca_caneco, escala(para_fora_porta, ALTURA_DO_BRACO_MM));
    let (largura_braco, altura_braco) = SECAO_DO_BRACO;
    triangulos.extend(barra(
        saindo_do_caneco,
        ponto_no_braco,
        largura_braco,
        altura_braco,
        eixo_u,
    ));
    let sobra = comprimento_braco - RECUO_DO_BRACO_MM;
    if sobra > 0.5 {
        let fim = soma(ponto_no_braco, escala(para_fora_porta, sobra));
        triangulos.extend(barra(
            ponto_no_braco,
            fim,
            largura_braco,
            altura_braco,
            eixo_u,
        ));
    }

    Ok(Desenho {
        triangulos,
        folga_para_fora: None,
        avisos: Vec::new(),
    })
}
