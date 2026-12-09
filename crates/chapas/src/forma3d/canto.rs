//! Ferragem de canto (carrossel, meia-lua e canto mágico): um cesto aramado simplificado no vão.
//!
//! O cesto é uma **coluna central** e **bandejas**:
//!
//! - **Coluna**: um cilindro de raio 12 mm. Com base e tampo (`BaseETampo`), vai do nível dos
//!   furos da base ao nível dos furos do tampo, no centro da caixa de tolerância. Com a lateral da
//!   abertura, segue a linha dos furos da lateral, 12 mm para dentro do vão.
//! - **Carrossel e meia-lua**: um disco raso (raio 0,4 × a menor medida livre do vão, altura 40
//!   mm, 16 lados no completo) a 1/3 e a 2/3 da altura. A meia-lua sai como disco inteiro: a
//!   metade voltada para a abertura pede o lado da abertura, que a regra não tem (desvio).
//! - **Canto mágico**: duas caixas rasas de 400 × 450 × 60 mm (ou menores, para caber), a 1/3 e
//!   a 2/3 da altura.
//!
//! Tudo fica dentro da caixa de tolerância, que é a união das chapas da ferragem quando há duas
//! (base e tampo). Com uma chapa só (a lateral da abertura), a caixa é a do móvel: o vão inteiro
//! não está na ferragem.

use modelo::{FerragemAplicada, FixacaoDeCanto, Id, RegraFerragemDeCanto, TipoFerragemDeCanto};

use super::peca::Peca;
use super::primitivas::{
    SEGMENTOS, Triangulo, Vetor, caixa_orientada, cilindro, escala, norma, soma, subtrai, unitario,
};
use super::{Desenho, Detalhe, medida_util};

/// Raio da coluna central (mm).
const RAIO_DA_COLUNA_MM: f64 = 12.0;
/// Fração da menor medida livre que vira o raio do disco.
const FRACAO_DO_DISCO: f64 = 0.4;
/// Altura do disco (mm).
const ALTURA_DO_DISCO_MM: f64 = 40.0;
/// Lados do disco no completo (no simplificado, o do detalhe).
const LADOS_DO_DISCO_COMPLETO: usize = 16;
/// Caixa do canto mágico: o máximo de 400 × 450 mm, de 60 mm de espessura.
const BANDEJA_MAGICA: (f64, f64, f64) = (400.0, 450.0, 60.0);
/// Folga, em cada lado, que a bandeja do canto mágico deixa na caixa de tolerância (mm).
const FOLGA_DA_BANDEJA_MM: f64 = 5.0;

/// Desenha a ferragem de canto. `pecas` são as chapas dela (a base e o tampo, ou a lateral);
/// `caixa` é a caixa de tolerância (o vão, ou a caixa do móvel).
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
        Detalhe::Simplificado => SEGMENTOS,
    };
    let dx = maximo[0] - minimo[0];
    let dy = maximo[1] - minimo[1];
    let dz = maximo[2] - minimo[2];
    let cx = (minimo[0] + maximo[0]) / 2.0;
    let cy = (minimo[1] + maximo[1]) / 2.0;
    let alturas = [minimo[2] + dz / 3.0, minimo[2] + 2.0 * dz / 3.0];

    let mut triangulos: Vec<Triangulo> = Vec::new();
    triangulos.extend(coluna(regra, pecas, id, (cx, cy), maximo[2], segmentos)?);

    match regra.tipo {
        TipoFerragemDeCanto::Carrossel | TipoFerragemDeCanto::MeiaLua => {
            let menor = dx.min(dy).min(dz);
            let raio = medida_util("o raio do disco", FRACAO_DO_DISCO * menor)?;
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
            let du = lar.min(dx - 2.0 * FOLGA_DA_BANDEJA_MM);
            let dv = prof.min(dy - 2.0 * FOLGA_DA_BANDEJA_MM);
            for z in alturas {
                let origem = [cx - du / 2.0, cy - dv / 2.0, z - esp / 2.0];
                triangulos.extend(caixa_orientada(
                    origem,
                    [1.0, 0.0, 0.0],
                    [0.0, 1.0, 0.0],
                    [0.0, 0.0, 1.0],
                    [du, dv, esp],
                ));
            }
        }
    }
    Ok(Desenho::de(triangulos))
}

/// A coluna central do cesto, pelos furos da ferragem.
fn coluna(
    regra: &RegraFerragemDeCanto,
    pecas: &[Peca],
    id: Id<FerragemAplicada>,
    (cx, cy): (f64, f64),
    topo_da_caixa: f64,
    segmentos: usize,
) -> Result<Vec<Triangulo>, String> {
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
            Ok(cilindro(
                [cx, cy, base],
                [0.0, 0.0, 1.0],
                RAIO_DA_COLUNA_MM,
                topo - base,
                segmentos,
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
            let distancia = norma(subtrai(fim, inicio));
            if distancia <= 0.0 {
                return Ok(Vec::new());
            }
            let eixo = unitario(subtrai(fim, inicio))
                .ok_or_else(|| "os furos da lateral do canto estão no mesmo ponto".to_owned())?;
            Ok(cilindro(
                soma(inicio, escala(saida, RAIO_DA_COLUNA_MM)),
                eixo,
                RAIO_DA_COLUNA_MM,
                distancia,
                segmentos,
            ))
        }
    }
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
