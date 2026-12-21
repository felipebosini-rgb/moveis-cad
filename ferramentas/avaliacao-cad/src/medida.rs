//! Medição de chapa com a função do programa: os objetos viram uma `CenaBruta` do `importador`
//! (em mm, Z para cima), que é montada e medida por `importador::cena::montar`.

use crate::analise::Objeto;
use importador::candidatas::Triangulo;
use importador::cena::{CenaBruta, Eixo, Formato, Malha, NoBruto, Opcoes, montar};

/// Resultado da medição de um arquivo.
#[derive(Debug, Clone, Default)]
pub struct Medida {
    /// Caixa envolvente em mm: [min x, min y, min z, max x, max y, max z].
    pub caixa: Option<[f64; 6]>,
    /// Triângulos somados de todos os objetos convertidos.
    pub triangulos: usize,
    /// Candidatas a chapa: [comprimento, largura, espessura] em mm.
    pub chapas: Vec<[f64; 3]>,
    /// Erro da montagem do importador (limites, hierarquia), se houve.
    pub erro_montagem: Option<String>,
    /// Área da superfície triangulada, em mm².
    pub area_mm2: f64,
    /// Volume pelo teorema da divergência, em mm³ (em malha fechada e orientada, é o volume do
    /// sólido; em malha aberta, não vale).
    pub volume_mm3: f64,
}

const IDENTIDADE: [f64; 16] = [
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
];

pub fn medir(objetos: &[Objeto]) -> Medida {
    let mut medida = Medida::default();
    let mut minimo = [f64::INFINITY; 3];
    let mut maximo = [f64::NEG_INFINITY; 3];
    let mut nos = Vec::with_capacity(objetos.len());
    let mut malhas = Vec::with_capacity(objetos.len());
    for objeto in objetos {
        let mut triangulos = Vec::with_capacity(objeto.triangulos.len());
        for tri in &objeto.triangulos {
            for p in tri {
                for eixo in 0..3 {
                    minimo[eixo] = minimo[eixo].min(p[eixo]);
                    maximo[eixo] = maximo[eixo].max(p[eixo]);
                }
            }
            let (a, b, c) = (tri[0], tri[1], tri[2]);
            let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
            let cx = [
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ];
            medida.area_mm2 += 0.5 * (cx[0] * cx[0] + cx[1] * cx[1] + cx[2] * cx[2]).sqrt();
            medida.volume_mm3 += (a[0] * (b[1] * c[2] - b[2] * c[1])
                + a[1] * (b[2] * c[0] - b[0] * c[2])
                + a[2] * (b[0] * c[1] - b[1] * c[0]))
                / 6.0;
            triangulos.push(Triangulo {
                posicoes: *tri,
                uvs: None,
                uv_para_veio: true,
                material: None,
            });
        }
        medida.triangulos += triangulos.len();
        nos.push(NoBruto {
            nome: None,
            filhos: Vec::new(),
            matriz_local: IDENTIDADE,
            malha: Some(malhas.len()),
            extras: None,
        });
        malhas.push(Malha {
            nome: None,
            triangulos,
            extras: None,
        });
    }
    if medida.triangulos > 0 {
        medida.caixa = Some([
            minimo[0], minimo[1], minimo[2], maximo[0], maximo[1], maximo[2],
        ]);
    }
    medida.volume_mm3 = medida.volume_mm3.abs();
    let raizes = (0..nos.len()).collect();
    // O importador não lê 3DM nem STEP: `formato` só informa a montagem (não muda a medida).
    let bruta = CenaBruta {
        formato: Formato::Obj,
        nos,
        raizes,
        malhas,
        materiais: Vec::new(),
        texturas: Vec::new(),
        mm_por_unidade: 1.0,
        unidade_informada: true,
        eixo_para_cima: Eixo::Z,
        avisos: Vec::new(),
        ocorrencias: Vec::new(),
        gerador: None,
        extras: None,
    };
    match montar(bruta, &Opcoes::default()) {
        Ok(cena) => {
            for no in &cena.nos {
                if no.corpos.is_empty() {
                    if let Some(c) = &no.candidata {
                        medida
                            .chapas
                            .push([c.comprimento_mm, c.largura_mm, c.espessura_mm]);
                    }
                } else {
                    for corpo in &no.corpos {
                        if let Some(c) = &corpo.candidata {
                            medida
                                .chapas
                                .push([c.comprimento_mm, c.largura_mm, c.espessura_mm]);
                        }
                    }
                }
            }
        }
        Err(e) => medida.erro_montagem = Some(format!("{e}")),
    }
    medida
}
