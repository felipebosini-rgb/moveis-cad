//! Ferragem de canto (carrossel, meia-lua e canto mágico): um cesto aramado simplificado no vão.
//!
//! O cesto é uma **coluna central** e **bandejas**, e tudo sai do **vão real** do trecho (a
//! caixa `caixa`, que o motor dá ao vão livre onde a ferragem está), nunca da caixa do móvel
//! inteiro:
//!
//! - **Coluna**: um cilindro de raio 12 mm. Com base e tampo (`BaseETampo`), fica no centro (X, Y)
//!   dos furos da base e do tampo, e vai do nível dos furos da base ao nível dos furos do tampo.
//!   Com a lateral da abertura, segue a linha dos furos da lateral, 12 mm para dentro do vão.
//! - **Carrossel e meia-lua**: um disco raso (raio 0,4 × a menor medida do vão, e no máximo a
//!   distância da coluna à borda do vão menos 5 mm; altura 40 mm; 16 lados no completo) a 1/3 e a
//!   2/3 da altura do vão, centrado na coluna. A meia-lua sai como disco inteiro: a metade voltada
//!   para a abertura pede o lado da abertura, que a regra não tem (desvio).
//! - **Canto mágico**: duas bandejas rasas de 400 × 450 × 60 mm (ou menores, para caber), a 1/3 e
//!   a 2/3 da altura do vão. Com base e tampo, centradas na coluna e presas ao vão. Com a lateral
//!   da abertura, encostadas na face furada, no sentido do vão, centradas no Y dos furos e presas
//!   ao vão.
//!
//! Uma medida que não cabe no vão (zero ou negativa) vira reserva com aviso, pelo `medida_util`.
//!
//! Desvio (lateral da abertura): o braço de cesto que sai para a frente de outra peça não é
//! conferido aqui; o desenho fica dentro do vão do trecho que recebe a ferragem.

use modelo::{FerragemAplicada, FixacaoDeCanto, Id, RegraFerragemDeCanto, TipoFerragemDeCanto};

use super::peca::Peca;
use super::primitivas::{
    Triangulo, Vetor, caixa_orientada, cilindro, cruz, escala, norma, produto, soma, subtrai,
    unitario,
};
use super::{Desenho, Detalhe, medida_util};

/// Raio da coluna central (mm).
const RAIO_DA_COLUNA_MM: f64 = 12.0;
/// Fração da menor medida do vão que vira o raio do disco.
const FRACAO_DO_DISCO: f64 = 0.4;
/// Altura do disco (mm).
const ALTURA_DO_DISCO_MM: f64 = 40.0;
/// Lados do disco no completo (no simplificado, o do detalhe).
const LADOS_DO_DISCO_COMPLETO: usize = 16;
/// Caixa do canto mágico: o máximo de 400 × 450 mm, de 60 mm de espessura.
const BANDEJA_MAGICA: (f64, f64, f64) = (400.0, 450.0, 60.0);
/// Folga, em cada lado, que o cesto deixa até a borda do vão (mm).
const FOLGA_DO_VAO_MM: f64 = 5.0;
/// Distância (mm) do ponto de referência do vão até a face furada, para dentro do vão.
const PASSO_PARA_DENTRO_MM: f64 = 1.0;

/// Desenha a ferragem de canto. `pecas` são as chapas dela (a base e o tampo, ou a lateral);
/// `caixa` é o vão real do trecho onde o cesto fica (ver o módulo `forma3d`).
pub(crate) fn desenhar(
    regra: &RegraFerragemDeCanto,
    pecas: &[Peca],
    caixa: Option<(Vetor, Vetor)>,
    id: Id<FerragemAplicada>,
    detalhe: Detalhe,
) -> Result<Desenho, String> {
    let Some((minimo, maximo)) = caixa else {
        return Err("a ferragem de canto não tem a caixa do vão".to_owned());
    };
    let segmentos = detalhe.segmentos();
    let lados_do_disco = match detalhe {
        Detalhe::Completo => LADOS_DO_DISCO_COMPLETO,
        Detalhe::Simplificado => segmentos,
    };
    let dx = maximo[0] - minimo[0];
    let dy = maximo[1] - minimo[1];
    let dz = maximo[2] - minimo[2];
    let alturas = [minimo[2] + dz / 3.0, minimo[2] + 2.0 * dz / 3.0];

    let (coluna, (cx, cy)) = coluna(regra, pecas, id, maximo[2], segmentos)?;
    let mut triangulos: Vec<Triangulo> = coluna;

    match regra.tipo {
        TipoFerragemDeCanto::Carrossel | TipoFerragemDeCanto::MeiaLua => {
            let menor = dx.min(dy).min(dz);
            let ate_a_borda = (cx - minimo[0])
                .min(maximo[0] - cx)
                .min(cy - minimo[1])
                .min(maximo[1] - cy);
            let raio = medida_util(
                "o raio do disco",
                (FRACAO_DO_DISCO * menor).min(ate_a_borda - FOLGA_DO_VAO_MM),
            )?;
            for z in alturas {
                triangulos.extend(cilindro(
                    [cx, cy, z - ALTURA_DO_DISCO_MM / 2.0],
                    [0.0, 0.0, 1.0],
                    raio,
                    ALTURA_DO_DISCO_MM,
                    lados_do_disco,
                ));
            }
        }
        TipoFerragemDeCanto::CantoMagico => {
            let (lar, prof, esp) = BANDEJA_MAGICA;
            match regra.fixacao {
                FixacaoDeCanto::BaseETampo => {
                    let du =
                        medida_util("a largura da bandeja", lar.min(dx - 2.0 * FOLGA_DO_VAO_MM))?;
                    let dv = medida_util(
                        "a profundidade da bandeja",
                        prof.min(dy - 2.0 * FOLGA_DO_VAO_MM),
                    )?;
                    let x0 = prender(cx, minimo[0], maximo[0], du);
                    let y0 = prender(cy, minimo[1], maximo[1], dv);
                    for z in alturas {
                        triangulos.extend(caixa_orientada(
                            [x0, y0, z - esp / 2.0],
                            [1.0, 0.0, 0.0],
                            [0.0, 1.0, 0.0],
                            [0.0, 0.0, 1.0],
                            [du, dv, esp],
                        ));
                    }
                }
                FixacaoDeCanto::LateralDaAbertura => {
                    triangulos.extend(bandejas_na_lateral(
                        pecas,
                        id,
                        (minimo, maximo),
                        alturas,
                        esp,
                    )?);
                }
            }
        }
    }
    Ok(Desenho::de(triangulos))
}

/// A coluna central do cesto, pelos furos da ferragem, e o centro dela no plano (X, Y), onde o
/// disco e as bandejas se centram.
fn coluna(
    regra: &RegraFerragemDeCanto,
    pecas: &[Peca],
    id: Id<FerragemAplicada>,
    topo_da_caixa: f64,
    segmentos: usize,
) -> Result<(Vec<Triangulo>, (f64, f64)), String> {
    let Some(primeira) = pecas.first() else {
        return Err("a ferragem de canto não tem chapa".to_owned());
    };
    match regra.fixacao {
        FixacaoDeCanto::BaseETampo => {
            let base = bocas_medias_z(primeira, id)
                .ok_or_else(|| "a base não tem os furos do canto".to_owned())?;
            let topo = match pecas.get(1) {
                Some(tampo) => bocas_medias_z(tampo, id)
                    .ok_or_else(|| "o tampo não tem os furos do canto".to_owned())?,
                None => topo_da_caixa,
            };
            if topo <= base {
                return Err("os furos da base e do tampo do canto não estão em ordem".to_owned());
            }
            // O centro da coluna é o centro (X, Y) dos furos das chapas, não o do vão.
            let bocas: Vec<Vetor> = pecas
                .iter()
                .flat_map(|p| p.furos(id).into_iter().map(|f| p.boca_movel(&f)))
                .collect();
            let n = bocas.len() as f64;
            let cx = bocas.iter().map(|b| b[0]).sum::<f64>() / n;
            let cy = bocas.iter().map(|b| b[1]).sum::<f64>() / n;
            Ok((
                cilindro(
                    [cx, cy, base],
                    [0.0, 0.0, 1.0],
                    RAIO_DA_COLUNA_MM,
                    topo - base,
                    segmentos,
                ),
                (cx, cy),
            ))
        }
        FixacaoDeCanto::LateralDaAbertura => {
            let furos = primeira.furos(id);
            let (Some(primeiro), Some(ultimo)) = (furos.first(), furos.last()) else {
                return Err("a lateral do canto não tem os furos".to_owned());
            };
            let inicio = primeira.boca_movel(primeiro);
            let fim = primeira.boca_movel(ultimo);
            let saida = primeira.saida_movel(primeiro.face);
            let base_da_coluna = soma(inicio, escala(saida, RAIO_DA_COLUNA_MM));
            let distancia = norma(subtrai(fim, inicio));
            let centro = (base_da_coluna[0], base_da_coluna[1]);
            if distancia <= 0.0 {
                return Ok((Vec::new(), centro));
            }
            let eixo = unitario(subtrai(fim, inicio))
                .ok_or_else(|| "os furos da lateral do canto estão no mesmo ponto".to_owned())?;
            Ok((
                cilindro(
                    base_da_coluna,
                    eixo,
                    RAIO_DA_COLUNA_MM,
                    distancia,
                    segmentos,
                ),
                centro,
            ))
        }
    }
}

/// As duas bandejas da lateral da abertura: encostadas na face furada, no sentido do vão, com
/// o centro no Y dos furos e presas ao vão. Uma por altura de `alturas`.
fn bandejas_na_lateral(
    pecas: &[Peca],
    id: Id<FerragemAplicada>,
    (minimo, maximo): (Vetor, Vetor),
    alturas: [f64; 2],
    espessura: f64,
) -> Result<Vec<Triangulo>, String> {
    let Some(lateral) = pecas.first() else {
        return Err("a ferragem de canto não tem a lateral".to_owned());
    };
    let furos = lateral.furos(id);
    let Some(primeiro) = furos.first() else {
        return Err("a lateral do canto não tem os furos".to_owned());
    };
    let saida = lateral.saida_movel(primeiro.face);
    let eixo_v = unitario(cruz([0.0, 0.0, 1.0], saida))
        .ok_or_else(|| "a lateral do canto não é vertical".to_owned())?;
    let eixo_w = [0.0, 0.0, 1.0];
    // Na face furada: a distância (no eixo do vão) e o centro no eixo lateral (os furos).
    let s0 = produto(lateral.boca_movel(primeiro), saida);
    let centro_v = furos
        .iter()
        .map(|f| produto(lateral.boca_movel(f), eixo_v))
        .sum::<f64>()
        / furos.len() as f64;
    // O vão, projetado nos eixos do cesto (as oito quinas, para o caso de o vão não estar
    // alinhado).
    let quinas: Vec<Vetor> = (0..8)
        .map(|i| {
            [
                if i & 1 == 1 { maximo[0] } else { minimo[0] },
                if i & 2 == 2 { maximo[1] } else { minimo[1] },
                if i & 4 == 4 { maximo[2] } else { minimo[2] },
            ]
        })
        .collect();
    let (_, s_max) = faixa(&quinas, saida);
    let (v_min, v_max) = faixa(&quinas, eixo_v);
    let (lar, prof, _) = BANDEJA_MAGICA;
    let du = medida_util(
        "a largura da bandeja",
        lar.min(s_max - s0 - FOLGA_DO_VAO_MM),
    )?;
    let dv = medida_util(
        "a profundidade da bandeja",
        prof.min(v_max - v_min - 2.0 * FOLGA_DO_VAO_MM),
    )?;
    let v0 = prender(centro_v, v_min, v_max, dv);
    let mut triangulos = Vec::new();
    for z in alturas {
        let w0 = z - espessura / 2.0;
        // O canto de origem no sistema (saída, eixo lateral, Z): s0, v0 e w0.
        let origem = soma(
            soma(escala(saida, s0), escala(eixo_v, v0)),
            escala(eixo_w, w0),
        );
        triangulos.extend(caixa_orientada(
            origem,
            saida,
            eixo_v,
            eixo_w,
            [du, dv, espessura],
        ));
    }
    Ok(triangulos)
}

/// A faixa (mínimo, máximo) de um conjunto de pontos projetada num eixo unitário.
fn faixa(pontos: &[Vetor], eixo: Vetor) -> (f64, f64) {
    pontos
        .iter()
        .map(|p| produto(*p, eixo))
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), s| {
            (a.min(s), b.max(s))
        })
}

/// Posição (mínimo) de um objeto de medida `d` centrado em `centro`, preso entre `lo` e `hi` com a
/// folga do vão em cada lado. Com `d` que cabe no vão, nunca sai dele.
fn prender(centro: f64, lo: f64, hi: f64, d: f64) -> f64 {
    (centro - d / 2.0)
        .max(lo + FOLGA_DO_VAO_MM)
        .min(hi - FOLGA_DO_VAO_MM - d)
}

/// A altura média das bocas dos furos de uma chapa, se ela tem algum.
fn bocas_medias_z(peca: &Peca, id: Id<FerragemAplicada>) -> Option<f64> {
    let furos = peca.furos(id);
    if furos.is_empty() {
        return None;
    }
    let soma_z: f64 = furos.iter().map(|f| peca.boca_movel(f)[2]).sum();
    Some(soma_z / furos.len() as f64)
}

/// O ponto de referência para achar o vão: um milímetro para dentro do vão, a partir do primeiro
/// furo da primeira chapa. Serve ao motor de vãos (`forma3d::mod`) para escolher o vão livre.
pub(crate) fn ponto_no_vao(peca: &Peca, id: Id<FerragemAplicada>) -> Option<Vetor> {
    let furo = peca.furos(id).into_iter().next()?;
    let saida = peca.saida_movel(furo.face);
    Some(soma(
        peca.boca_movel(&furo),
        escala(saida, PASSO_PARA_DENTRO_MM),
    ))
}

#[cfg(test)]
mod testes {
    use modelo::{
        Chapa, Face, FerragemAplicada, Fitas, FixacaoDeCanto, Id, Medida, Origem, OrigemUsinagem,
        Papel, RegraFerragemDeCanto, TipoFerragemDeCanto, Transformacao, Usinagem, Veio,
    };
    use uuid::Uuid;

    use super::desenhar;
    use crate::forma3d::Detalhe;
    use crate::forma3d::peca::Peca;

    fn mm(valor: f64) -> Medida {
        Medida::de_mm(valor).expect("medida")
    }

    fn furo(face: Face, x: f64, y: f64, ferragem: Id<FerragemAplicada>) -> Usinagem {
        Usinagem::Furo {
            face,
            x: mm(x),
            y: mm(y),
            diametro: mm(8.0),
            profundidade: mm(12.0),
            passante: false,
            escareado: false,
            origem: OrigemUsinagem::Ferragem(ferragem),
        }
    }

    /// Uma chapa de 500 × 300 × 18 mm, com a origem na altura `z` do móvel.
    fn chapa(papel: Papel, z: f64, usinagens: Vec<Usinagem>) -> Chapa {
        let mut posicao = Transformacao::identidade();
        posicao.translacao = [0.0, 0.0, z];
        Chapa {
            movel: Id::de_uuid(Uuid::nil()),
            nome: None,
            origem: Origem::Manual,
            papel,
            comprimento: mm(500.0),
            largura: mm(300.0),
            espessura: mm(18.0),
            material: Id::de_uuid(Uuid::nil()),
            veio: Veio::Indiferente,
            fitas: Fitas::default(),
            usinagens,
            posicao,
            etiquetas: Vec::new(),
            numero: 0,
        }
    }

    /// M3 da revisão: a bandeja do canto mágico que não cabe no vão (largura negativa) vira erro de
    /// medida, e a forma3d põe a reserva com aviso. Com vão largo, o mesmo canto sai desenhado.
    #[test]
    fn bandeja_que_nao_cabe_no_vao_da_erro_de_medida() {
        let ferragem: Id<FerragemAplicada> = Id::de_uuid(Uuid::nil());
        let base = chapa(
            Papel::Base,
            0.0,
            vec![furo(Face::Principal, 40.0, 40.0, ferragem)],
        );
        let tampo = chapa(
            Papel::Tampo,
            482.0,
            vec![furo(Face::Verso, 40.0, 40.0, ferragem)],
        );
        let pecas = [
            Peca::nova(Id::de_uuid(Uuid::from_u128(1)), &base),
            Peca::nova(Id::de_uuid(Uuid::from_u128(2)), &tampo),
        ];
        let mut regra = RegraFerragemDeCanto::do_tipo(TipoFerragemDeCanto::CantoMagico);
        regra.fixacao = FixacaoDeCanto::BaseETampo;

        // Vão de 8 mm de largura: a bandeja, com 5 mm de folga em cada lado, não tem como caber.
        let apertado = ([0.0, 0.0, 0.0], [8.0, 300.0, 500.0]);
        let erro = desenhar(&regra, &pecas, Some(apertado), ferragem, Detalhe::Completo);
        assert!(
            erro.as_ref()
                .is_err_and(|e| e.contains("a largura da bandeja")),
            "{:?}",
            erro.as_ref().err()
        );

        // Controle: com o vão largo, o mesmo canto sai com as duas bandejas.
        let amplo = ([0.0, 0.0, 0.0], [1000.0, 300.0, 500.0]);
        assert!(desenhar(&regra, &pecas, Some(amplo), ferragem, Detalhe::Completo).is_ok());
    }
}
