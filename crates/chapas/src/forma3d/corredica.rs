//! Desenho da corrediça telescópica: dois perfis encaixados, um na gaveta e um na caixa.
//!
//! Trabalha no sistema local da **lateral da gaveta** (a segunda chapa da ferragem), onde estão
//! os furos numa linha de `y` constante, na face principal ou no verso. A frente da gaveta é a
//! ponta do eixo X em que o primeiro furo fica a `posicao` da ferragem: a regra mede a partir da
//! frente. Se as duas pontas batem (o comprimento da lateral dá a mesma distância nas duas), vale a
//! ponta mais perto da frente do trecho ([`desempatar`]); se nenhuma bate, usa-se a mais perto do
//! furo e registra-se um aviso.
//!
//! O perfil começa na frente e corre para dentro da gaveta por `comprimento` (o comprimento
//! nominal, ou o comprimento da lateral menos 10 mm). A altura (padrão 45) é centrada na linha
//! dos furos. A espessura total (padrão: a folga lateral da regra) sai da face furada em direção
//! à lateral da caixa: metade para o perfil da gaveta e metade para o da caixa, que é 4 mm mais
//! baixo e 4 mm mais alto (desenho simples de U, sem abas).

use modelo::{Face, FerragemAplicada, FormaFerragem, Id, RegraCorredicaTelescopica};

use super::peca::Peca;
use super::primitivas::{Triangulo, Vetor, caixa_entre, produto};
use super::{Desenho, medida_util, ou_padrao};

/// Altura do perfil quando a forma não diz (mm).
const ALTURA_PADRAO_MM: f64 = 45.0;
/// Quanto o perfil da caixa passa do perfil da gaveta, para baixo e para cima (mm).
const FOLGA_DO_PERFIL_DA_CAIXA_MM: f64 = 4.0;
/// Comprimento do perfil sem comprimento nominal: o da lateral menos isto (mm).
const RECUO_DO_PERFIL_MM: f64 = 10.0;
/// Tolerância para dizer que o primeiro furo está a `posicao` da ponta (mm).
const TOLERANCIA_DA_FRENTE_MM: f64 = 0.01;

/// Desenha a corrediça. `frente_do_trecho` é a direção "para fora" da frente da gaveta no sistema
/// do móvel (`None` se o móvel é livre, sem receita): só serve para desempatar as pontas.
pub(crate) fn desenhar(
    regra: &RegraCorredicaTelescopica,
    forma: &FormaFerragem,
    ferragem: &FerragemAplicada,
    pecas: &[Peca],
    frente_do_trecho: Option<Vetor>,
    id: Id<FerragemAplicada>,
) -> Result<Desenho, String> {
    let Some(gaveta) = pecas.get(1) else {
        return Err("a corrediça precisa da lateral da gaveta (a segunda chapa)".to_owned());
    };
    // Bocas dos furos da gaveta no local da chapa, do primeiro (menor X) para o último.
    let mut bocas: Vec<(Vetor, Face)> = gaveta
        .furos(id)
        .iter()
        .map(|f| (gaveta.ponto_local(f.face, f.x, f.y, 0.0), f.face))
        .collect();
    if bocas.is_empty() {
        return Err("a lateral da gaveta não tem os furos da corrediça".to_owned());
    }
    bocas.sort_by(|a, b| a.0[0].total_cmp(&b.0[0]));
    let (primeira, face) = bocas[0];
    let linha_y = primeira[1];
    if bocas
        .iter()
        .any(|(b, f)| *f != face || (b[1] - linha_y).abs() > TOLERANCIA_DA_FRENTE_MM)
    {
        return Err("os furos da gaveta não estão numa linha só, na mesma face".to_owned());
    }

    let [comprimento_gaveta, _, _] = gaveta.dims;
    let posicao = ferragem.posicao.mm();
    let mut avisos = Vec::new();
    // A regra conta os furos a partir da frente. O primeiro furo é o mais perto da frente: a
    // frente é a ponta cujo furo mais perto está a `posicao`.
    let furo_mais_perto = |ponta: f64| {
        bocas
            .iter()
            .map(|(b, _)| b[0])
            .min_by(|a, b| (a - ponta).abs().total_cmp(&(b - ponta).abs()))
            .unwrap_or(ponta)
    };
    let pontas = [0.0, comprimento_gaveta];
    let que_batem: Vec<f64> = pontas
        .into_iter()
        .filter(|ponta| {
            ((furo_mais_perto(*ponta) - ponta).abs() - posicao).abs() <= TOLERANCIA_DA_FRENTE_MM
        })
        .collect();
    let frente_x = match que_batem.as_slice() {
        [] => {
            avisos.push(format!(
                "a frente da gaveta não bate com a posição da ferragem ({posicao} mm do primeiro \
                 furo); o perfil foi desenhado a partir da ponta mais perto do furo"
            ));
            pontas
                .into_iter()
                .min_by(|a, b| {
                    (furo_mais_perto(*a) - a)
                        .abs()
                        .total_cmp(&(furo_mais_perto(*b) - b).abs())
                })
                .unwrap_or(0.0)
        }
        [unica] => *unica,
        // As duas pontas batem: a lateral tem duas, então sobra o empate.
        _ => desempatar(
            comprimento_gaveta,
            gaveta.vetor_movel([1.0, 0.0, 0.0]),
            frente_do_trecho,
        ),
    };
    // Sentido da frente para dentro da gaveta: a frente em X = 0 leva para +X.
    let para_dentro = if frente_x <= 0.0 { 1.0 } else { -1.0 };

    let comprimento = medida_util(
        "o comprimento da corrediça",
        ferragem
            .comprimento_nominal
            .map(|m| m.mm())
            .unwrap_or(comprimento_gaveta - RECUO_DO_PERFIL_MM),
    )?;
    let altura = medida_util(
        "a altura da corrediça",
        ou_padrao(forma.altura, ALTURA_PADRAO_MM),
    )?;
    let espessura = medida_util(
        "a espessura da corrediça",
        ou_padrao(forma.espessura, regra.folga_lateral.mm()),
    )?;

    // Para fora da face furada: a direção em que o perfil sai da lateral da gaveta.
    let d = face.direcao_para_dentro();
    let para_fora = -f64::from(d[2]);
    let z0 = primeira[2];
    let meia_espessura = espessura / 2.0;
    let x_min = frente_x.min(frente_x + para_dentro * comprimento);
    let x_max = frente_x.max(frente_x + para_dentro * comprimento);
    let meia_altura = altura / 2.0;
    let (y_min, y_max) = (linha_y - meia_altura, linha_y + meia_altura);
    let faixa = |a: f64, b: f64| (a.min(b), a.max(b));
    let (z_g_min, z_g_max) = faixa(z0, z0 + para_fora * meia_espessura);
    let (z_c_min, z_c_max) = faixa(z0 + para_fora * meia_espessura, z0 + para_fora * espessura);

    let mut triangulos: Vec<Triangulo> = Vec::with_capacity(24);
    // Perfil da gaveta.
    triangulos.extend(caixa_entre(
        [x_min, y_min, z_g_min],
        [x_max, y_max, z_g_max],
    ));
    // Perfil da caixa: 4 mm mais baixo e 4 mm mais alto que o da gaveta.
    triangulos.extend(caixa_entre(
        [x_min, y_min - FOLGA_DO_PERFIL_DA_CAIXA_MM, z_c_min],
        [x_max, y_max + FOLGA_DO_PERFIL_DA_CAIXA_MM, z_c_max],
    ));

    let triangulos = triangulos
        .into_iter()
        .map(|t| t.map(|p| gaveta.para_movel(p)))
        .collect();
    Ok(Desenho {
        triangulos,
        folga_para_fora: None,
        avisos,
    })
}

/// Desempate das pontas quando as duas batem com a posição (o caso de L = 74 + 128·k, com a
/// distância da linha de furos e a posição iguais). Vale a ponta mais perto da frente do trecho.
///
/// `vx` é a direção do eixo X da lateral no móvel, e `para_fora` a direção para fora da frente.
/// Andando de X = 0 até X = `comprimento`, a posição anda `comprimento · vx`: a frente é a ponta
/// que fica mais na direção `para_fora`. Sem a frente do trecho (móvel livre), vale X = 0.
pub(crate) fn desempatar(comprimento: f64, vx: Vetor, para_fora: Option<Vetor>) -> f64 {
    match para_fora {
        Some(fora) if produto(vx, fora) > 0.0 => comprimento,
        _ => 0.0,
    }
}

#[cfg(test)]
mod testes {
    use super::desempatar;

    /// Frente do móvel reto: a de menor Y, e para fora dela é -Y.
    const PARA_FORA_RETO: Option<[f64; 3]> = Some([0.0, -1.0, 0.0]);

    #[test]
    fn empate_com_a_frente_em_x_zero_vai_para_x_zero() {
        // A lateral cresce de X = 0 para o fundo (+Y): a frente é X = 0.
        assert_eq!(desempatar(330.0, [0.0, 1.0, 0.0], PARA_FORA_RETO), 0.0);
    }

    #[test]
    fn empate_com_a_frente_no_fim_vai_para_o_comprimento() {
        // Antes da correção, X = 0 era sempre escolhido, e o perfil saía do fundo da caixa. Com a
        // lateral crescendo para a frente (-Y), a frente é X = comprimento.
        assert_eq!(desempatar(330.0, [0.0, -1.0, 0.0], PARA_FORA_RETO), 330.0);
    }

    #[test]
    fn sem_a_frente_do_trecho_vale_x_zero() {
        assert_eq!(desempatar(330.0, [0.0, -1.0, 0.0], None), 0.0);
    }

    #[test]
    fn frente_de_canto_a_45_graus() {
        let s = std::f64::consts::FRAC_1_SQRT_2;
        let para_fora = Some([-s, -s, 0.0]);
        assert_eq!(desempatar(330.0, [-s, -s, 0.0], para_fora), 330.0);
        assert_eq!(desempatar(330.0, [s, s, 0.0], para_fora), 0.0);
    }
}
