//! Materiais do 3DS (`0xAFFF`): nome, cor difusa, transparência e mapa de textura.

use super::blocos::Bloco;
use super::erro::Erro3ds;

const NOME: u16 = 0xA000;
const DIFUSA: u16 = 0xA020;
const TRANSPARENCIA: u16 = 0xA050;
const MAPA_DE_TEXTURA: u16 = 0xA200;
const ARQUIVO_DA_TEXTURA: u16 = 0xA300;
const ESCALA_U: u16 = 0xA354;
const ESCALA_V: u16 = 0xA356;
const ROTACAO: u16 = 0xA35C;

const COR_F32: u16 = 0x0010;
const COR_U8: u16 = 0x0011;
const COR_U8_LINEAR: u16 = 0x0012;
const COR_F32_LINEAR: u16 = 0x0013;
const PERCENTUAL_I16: u16 = 0x0030;
const PERCENTUAL_F32: u16 = 0x0031;

/// Diferença máxima aceita entre escalas (ou ângulos) para valerem como iguais (ou nulos).
const EPSILON: f32 = 1e-4;

/// Um material como está no arquivo.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct MaterialLido {
    pub nome: Option<String>,
    /// Cor difusa (RGB, 0 a 1); branco se o arquivo não informa.
    pub cor: [f64; 3],
    /// Opacidade (1 − transparência), 0 a 1.
    pub alfa: f64,
    /// Arquivo da textura de cor.
    pub textura: Option<String>,
    /// Falso quando a textura tem escala diferente entre U e V, escala negativa (ou
    /// zero), ou rotação: a direção de U deixa de ser a do arquivo de imagem.
    pub u_confiavel: bool,
}

fn cor_de(bloco: &Bloco<'_>) -> Result<Option<[f64; 3]>, Erro3ds> {
    let mut l = bloco.leitor();
    let cor = match bloco.id {
        COR_F32 | COR_F32_LINEAR => [l.f32()?, l.f32()?, l.f32()?].map(f64::from),
        COR_U8 | COR_U8_LINEAR => [l.u8()?, l.u8()?, l.u8()?].map(|c| f64::from(c) / 255.0),
        _ => return Ok(None),
    };
    if cor.iter().all(|c| c.is_finite()) {
        Ok(Some(cor.map(|c| c.clamp(0.0, 1.0))))
    } else {
        Ok(None)
    }
}

fn percentual_de(bloco: &Bloco<'_>) -> Result<Option<f64>, Erro3ds> {
    let mut l = bloco.leitor();
    let valor = match bloco.id {
        PERCENTUAL_I16 => f64::from(l.i16()?),
        PERCENTUAL_F32 => f64::from(l.f32()?),
        _ => return Ok(None),
    };
    Ok(valor.is_finite().then_some(valor))
}

/// Lê um bloco `0xAFFF`.
pub(super) fn ler_material(bloco: &Bloco<'_>) -> Result<MaterialLido, Erro3ds> {
    let mut nome: Option<String> = None;
    let mut cor = [1.0; 3];
    let mut alfa = 1.0;
    let mut textura: Option<String> = None;
    let (mut escala_u, mut escala_v, mut rotacao) = (1.0f32, 1.0f32, 0.0f32);

    for filho in bloco.filhos() {
        let filho = filho?;
        match filho.id {
            NOME => nome = Some(filho.leitor().nome()?),
            DIFUSA => {
                // A primeira cor reconhecida vale.
                for sub in filho.filhos() {
                    if let Some(c) = cor_de(&sub?)? {
                        cor = c;
                        break;
                    }
                }
            }
            TRANSPARENCIA => {
                for sub in filho.filhos() {
                    if let Some(t) = percentual_de(&sub?)? {
                        alfa = (1.0 - t / 100.0).clamp(0.0, 1.0);
                        break;
                    }
                }
            }
            MAPA_DE_TEXTURA => {
                for sub in filho.filhos() {
                    let sub = sub?;
                    match sub.id {
                        ARQUIVO_DA_TEXTURA => {
                            let arquivo = sub.leitor().nome()?;
                            textura = (!arquivo.is_empty()).then_some(arquivo);
                        }
                        ESCALA_U => escala_u = sub.leitor().f32()?,
                        ESCALA_V => escala_v = sub.leitor().f32()?,
                        ROTACAO => rotacao = sub.leitor().f32()?,
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }

    Ok(MaterialLido {
        nome,
        cor,
        alfa,
        textura,
        u_confiavel: u_confiavel(escala_u, escala_v, rotacao),
    })
}

/// A direção de U só vale se a escala é igual e positiva nos dois eixos e não há rotação.
fn u_confiavel(escala_u: f32, escala_v: f32, rotacao: f32) -> bool {
    if !(escala_u.is_finite() && escala_v.is_finite() && rotacao.is_finite()) {
        return false;
    }
    if escala_u <= EPSILON || escala_v <= EPSILON {
        return false;
    }
    if (escala_u - escala_v).abs() > EPSILON * escala_u.max(escala_v) {
        return false;
    }
    let angulo = rotacao.rem_euclid(360.0);
    angulo <= EPSILON || angulo >= 360.0 - EPSILON
}
