//! A vista da parede de frente (P2a-1): as contas, sem tela. A `Face` do `croqui` vira as cotas, os
//! pontos, o desenho, o título e a miniatura. Tudo em mm ou em pixels, sem `web_sys`: roda no
//! `cargo test -p web`. A tela (P2a-2) só desenha o que sai daqui.
//!
//! Convenções: em mm, `x` é a distância a partir do canto esquerdo da face e a altura é o `y` de
//! `PontoPlanta` (y para cima, 0 no piso). Em pixels, [`Ponto`] tem y para baixo.

use std::collections::BTreeMap;
use std::fmt::Write;

use cad2d::vistas::{Olhar, ParametrosVista, camadas, gerar_elevacao, para_svg};
use croqui::elevacao::{AberturaDaFace, AlvoDaFace, Face, ParedeDaFace};
use croqui::medidas::{Alvo, Situacao, cotas_com_situacao};
use croqui_movel::{self as cm, ContornoDeDentro, IdDaPeca, MovelDaFace, PecaDoMovel};
use modelo::{
    Abertura, Documento2D, ETIQUETA_A_DEFINIR_PE_DIREITO, Id, Movel, Nivel, PontoPlanta, Projeto,
    TipoAbertura,
};

use crate::croqui_tela::{self as ct, Camera, Tela};
use crate::gesto::Ponto;

/// Tolerância das contas, em mm: meio milímetro, como no `croqui`.
const TOLERANCIA: f64 = 0.5;
/// Quanto a abertura avança para dentro da cota de altura: 20% da largura, com teto de 200 mm.
const FRACAO_DO_RECUO: f64 = 0.2;
const RECUO_MAXIMO_MM: f64 = 200.0;
/// Distância, em px, entre as fileiras de cotas abaixo do piso.
pub const PASSO_DA_FAIXA_PX: f64 = 62.0;
/// Altura, em px abaixo da linha, dos dois níveis de texto de cota que não cabe na linha.
pub const NIVEIS_DO_TEXTO_PX: [f64; 2] = [22.0, 40.0];
/// Folga mínima, em px, entre o texto e o fim da linha para ele caber nela.
pub const FOLGA_DO_TEXTO_PX: f64 = 8.0;
/// Folga, em px, entre textos da mesma fileira e entre o texto e a linha quando ele fica de lado.
const FOLGA_ENTRE_TEXTOS_PX: f64 = 6.0;
/// Quanto a chamada sobe, em px, a partir do texto deslocado.
const ALCANCE_DA_CHAMADA_PX: f64 = 10.0;
/// Tamanho da miniatura da planta, em px (largura, altura).
pub const MINIATURA_PX: (f64, f64) = (176.0, 116.0);
/// Escala do desenho das paredes (1:50), a mesma da planta.
const ESCALA_DO_DESENHO: f64 = 50.0;
/// Folga do desenho em volta da face, em mm.
const MARGEM_DO_DESENHO_MM: f64 = 50.0;
/// Camadas do desenho dos móveis e das aberturas (cada grupo tem a sua opacidade). O texto fica de
/// fora: o rótulo do ponto do outro cômodo e o nome do móvel não aparecem na parede.
const CAMADAS_DOS_MOVEIS: [&str; 2] = [camadas::MOVEL, camadas::CHAPA];
const CAMADAS_DAS_ABERTURAS: [&str; 2] = [camadas::ABERTURA, camadas::GIRO];

/// Quais medidas da face são estimadas (cinza na tela).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Estimados {
    /// Largura: estimada se a aresta é um palpite do croqui, ou se nenhuma cota dela entrou.
    pub largura: bool,
    /// Pé-direito: estimado se o cômodo não tem medida ou se a marca "a definir" está nele.
    pub pe_direito: bool,
}

/// As marcas e as situações das cotas do `croqui` dizem o que é estimado na face.
pub fn estimados(projeto: &Projeto, nivel: Id<Nivel>, face: &Face) -> Estimados {
    Estimados {
        largura: largura_estimada(projeto, nivel, face),
        pe_direito: pe_direito_estimado(projeto, face),
    }
}

fn pe_direito_estimado(projeto: &Projeto, face: &Face) -> bool {
    match face.comodo.and_then(|id| projeto.comodos().obter(id)) {
        None => true,
        Some(comodo) => {
            comodo.pe_direito.is_none()
                || projeto.campo_a_definir(&comodo.etiquetas, ETIQUETA_A_DEFINIR_PE_DIREITO)
        }
    }
}

fn largura_estimada(projeto: &Projeto, nivel: Id<Nivel>, face: &Face) -> bool {
    let (esquerdo, direito) = match face.alvo {
        AlvoDaFace::Solta { .. } => return true,
        AlvoDaFace::Aresta { esquerdo, direito } => (esquerdo, direito),
    };
    let mut entrou = false;
    let mut estimada = false;
    for (cota, situacao) in cotas_com_situacao(projeto, nivel) {
        if !matches!(cota.alvo, Alvo::Aresta { .. }) || cota.comodo != face.comodo {
            continue;
        }
        if !(sobre_o_trecho(cota.de, esquerdo, direito)
            && sobre_o_trecho(cota.ate, esquerdo, direito))
        {
            continue;
        }
        entrou = true;
        estimada |= matches!(situacao, Situacao::Estimada | Situacao::Conferir);
    }
    estimada || !entrou
}

/// Se `p` está sobre o segmento de `esquerdo` a `direito`, a até [`TOLERANCIA`] da reta e das pontas.
fn sobre_o_trecho(p: PontoPlanta, esquerdo: PontoPlanta, direito: PontoPlanta) -> bool {
    let (ux, uy) = (direito.x - esquerdo.x, direito.y - esquerdo.y);
    let comprimento = ux.hypot(uy);
    if comprimento <= 0.0 {
        return false;
    }
    let (dx, dy) = (p.x - esquerdo.x, p.y - esquerdo.y);
    let projecao = (dx * ux + dy * uy) / comprimento;
    let distancia = (dx * uy - dy * ux).abs() / comprimento;
    distancia <= TOLERANCIA && projecao >= -TOLERANCIA && projecao <= comprimento + TOLERANCIA
}

/// O que uma cota mede na face.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum QualCota {
    Largura,
    PeDireito,
    /// Trecho entre duas aberturas (ou entre uma abertura e um canto). `None` é o canto da parede.
    Trecho {
        antes: Option<Id<Abertura>>,
        depois: Option<Id<Abertura>>,
    },
    LarguraDaAbertura(Id<Abertura>),
    AlturaDaAbertura(Id<Abertura>),
    Peitoril(Id<Abertura>),
}

/// Uma cota da face, em mm (`y` é a altura).
#[derive(Clone, Debug, PartialEq)]
pub struct CotaDaFace {
    pub qual: QualCota,
    pub de: PontoPlanta,
    pub ate: PontoPlanta,
    pub valor: f64,
    pub estimada: bool,
    /// Só vale nas horizontais: a fileira abaixo do piso (0 é a mais perto dele). Nas verticais, 0.
    pub faixa: usize,
    /// Medida até a ponta de uma parede solta, pelo eixo dela (não pela face). Sempre estimada.
    pub eixo: bool,
}

/// As cotas da face, na ordem da lista: as correntes (faixa 0, 1, ...), depois largura e pé-direito,
/// e por abertura a altura e o peitoril.
pub fn cotas_da_face(face: &Face, estimados: Estimados) -> Vec<CotaDaFace> {
    let validas: Vec<&AberturaDaFace> = face.aberturas.iter().filter(|a| valida(a)).collect();
    let faixas = faixas_da_corrente(&validas);
    // Parede solta: as pontas são do eixo, não da face.
    let solta = matches!(face.alvo, AlvoDaFace::Solta { .. });
    let mut cotas = Vec::new();
    for (indice, faixa) in faixas.iter().enumerate() {
        cotas.extend(cotas_da_faixa(face, estimados, faixa, indice, solta));
    }
    cotas.push(CotaDaFace {
        qual: QualCota::Largura,
        de: PontoPlanta::novo(0.0, 0.0),
        ate: PontoPlanta::novo(face.largura, 0.0),
        valor: face.largura,
        estimada: estimados.largura || solta,
        faixa: faixas.len(),
        eixo: solta,
    });
    cotas.push(CotaDaFace {
        qual: QualCota::PeDireito,
        de: PontoPlanta::novo(0.0, 0.0),
        ate: PontoPlanta::novo(0.0, face.pe_direito),
        valor: face.pe_direito,
        estimada: estimados.pe_direito,
        faixa: 0,
        eixo: false,
    });
    for &ab in &validas {
        let x = ab.distancia + (FRACAO_DO_RECUO * ab.largura).min(RECUO_MAXIMO_MM);
        cotas.push(CotaDaFace {
            qual: QualCota::AlturaDaAbertura(ab.id),
            de: PontoPlanta::novo(x, ab.peitoril),
            ate: PontoPlanta::novo(x, ab.peitoril + ab.altura),
            valor: ab.altura,
            estimada: abertura_estimada(ab),
            faixa: 0,
            eixo: false,
        });
        if ab.peitoril > TOLERANCIA && ab.tipo != TipoAbertura::Porta {
            cotas.push(CotaDaFace {
                qual: QualCota::Peitoril(ab.id),
                de: PontoPlanta::novo(x, 0.0),
                ate: PontoPlanta::novo(x, ab.peitoril),
                valor: ab.peitoril,
                estimada: abertura_estimada(ab),
                faixa: 0,
                eixo: false,
            });
        }
    }
    cotas
}

/// Quantas fileiras de cota horizontal a face precisa: a da largura mais uma.
pub fn quantas_faixas(cotas: &[CotaDaFace]) -> usize {
    cotas
        .iter()
        .find(|c| c.qual == QualCota::Largura)
        .map_or(0, |c| c.faixa + 1)
}

/// Abertura com medidas finitas e positivas. A que não é assim não gera cota nenhuma.
fn valida(ab: &AberturaDaFace) -> bool {
    [ab.distancia, ab.largura, ab.altura, ab.peitoril]
        .iter()
        .all(|v| v.is_finite())
        && ab.largura > 0.0
        && ab.altura > 0.0
}

fn abertura_estimada(ab: &AberturaDaFace) -> bool {
    ab.altura_a_definir || ab.peitoril_a_definir
}

/// As correntes: cada abertura entra na primeira faixa em que cabe depois da última dela.
fn faixas_da_corrente<'a>(aberturas: &[&'a AberturaDaFace]) -> Vec<Vec<&'a AberturaDaFace>> {
    let mut faixas: Vec<Vec<&'a AberturaDaFace>> = Vec::new();
    for &ab in aberturas {
        let cabe = faixas.iter().position(|faixa| {
            faixa.last().is_some_and(|ultima| {
                ab.distancia >= ultima.distancia + ultima.largura - TOLERANCIA
            })
        });
        match cabe {
            Some(i) => faixas[i].push(ab),
            None => faixas.push(vec![ab]),
        }
    }
    faixas
}

/// Uma corrente, de canto a canto: os trechos entre as aberturas e a largura de cada uma.
fn cotas_da_faixa(
    face: &Face,
    estimados: Estimados,
    faixa: &[&AberturaDaFace],
    indice: usize,
    solta: bool,
) -> Vec<CotaDaFace> {
    let mut cotas = Vec::new();
    let mut cursor = 0.0;
    let mut antes: Option<&AberturaDaFace> = None;
    for &ab in faixa {
        if ab.distancia - cursor > TOLERANCIA {
            cotas.push(trecho(
                estimados,
                antes,
                Some(ab),
                cursor,
                ab.distancia,
                indice,
                solta,
            ));
        }
        cotas.push(CotaDaFace {
            qual: QualCota::LarguraDaAbertura(ab.id),
            de: PontoPlanta::novo(ab.distancia, 0.0),
            ate: PontoPlanta::novo(ab.distancia + ab.largura, 0.0),
            valor: ab.largura,
            estimada: abertura_estimada(ab),
            faixa: indice,
            eixo: false,
        });
        cursor = ab.distancia + ab.largura;
        antes = Some(ab);
    }
    if face.largura - cursor > TOLERANCIA {
        cotas.push(trecho(
            estimados,
            antes,
            None,
            cursor,
            face.largura,
            indice,
            solta,
        ));
    }
    cotas
}

fn trecho(
    estimados: Estimados,
    antes: Option<&AberturaDaFace>,
    depois: Option<&AberturaDaFace>,
    de: f64,
    ate: f64,
    faixa: usize,
    solta: bool,
) -> CotaDaFace {
    // Na parede solta, o trecho que chega a uma ponta vai pelo eixo: estimado, com o sufixo.
    let eixo = solta && (antes.is_none() || depois.is_none());
    let estimada = eixo
        || antes.is_some_and(abertura_estimada)
        || depois.is_some_and(abertura_estimada)
        || (depois.is_none() && estimados.largura);
    CotaDaFace {
        qual: QualCota::Trecho {
            antes: antes.map(|a| a.id),
            depois: depois.map(|a| a.id),
        },
        de: PontoPlanta::novo(de, 0.0),
        ate: PontoPlanta::novo(ate, 0.0),
        valor: ate - de,
        estimada,
        faixa,
        eixo,
    }
}

/// Uma cota na vista, em pixels. `indice` é a posição dela em `cotas`. `chamada` liga o texto que
/// ficou fora da linha à linha.
#[derive(Clone, Debug, PartialEq)]
pub struct CotaNaVista {
    pub indice: usize,
    pub linha: (Ponto, Ponto),
    pub tracos: [(Ponto, Ponto); 2],
    pub texto: Ponto,
    pub angulo: f64,
    pub valor: String,
    pub chamada: Option<(Ponto, Ponto)>,
}

/// Uma horizontal cujo texto não coube na linha: vai para um dos níveis abaixo dela.
struct Pendente {
    indice: usize,
    faixa: usize,
    geometria: ct::GeometriaDaCota,
    valor: String,
    meia_largura: f64,
}

/// As cotas em pixels. Horizontal que não cabe sai para baixo; vertical que não cabe, deitada ao lado.
pub fn cotas_na_vista(cotas: &[CotaDaFace], camera: Camera, tela: Tela) -> Vec<CotaNaVista> {
    let mut saida: Vec<Option<CotaNaVista>> = vec![None; cotas.len()];
    let mut pendentes: Vec<Pendente> = Vec::new();
    for (i, cota) in cotas.iter().enumerate() {
        let valor = ct::texto_do_valor(cota.valor, cota.eixo);
        let largura_texto = ct::largura_do_texto_px(&valor, ct::ALTURA_DO_VALOR_PX);
        let cabe = |a: Ponto, b: Ponto| comprimento(a, b) >= largura_texto + FOLGA_DO_TEXTO_PX;
        if e_horizontal(&cota.qual) {
            let descer = |p: Ponto| Ponto {
                x: p.x,
                y: p.y + cota.faixa as f64 * PASSO_DA_FAIXA_PX,
            };
            let a = descer(camera.para_tela(cota.de, tela));
            let b = descer(camera.para_tela(cota.ate, tela));
            let geometria = ct::geometria_da_cota_na_parede(a, b, (0.0, 1.0));
            if cabe(a, b) {
                saida[i] = Some(CotaNaVista {
                    indice: i,
                    linha: geometria.linha,
                    tracos: geometria.tracos,
                    texto: geometria.texto,
                    angulo: geometria.angulo,
                    valor,
                    chamada: None,
                });
            } else {
                pendentes.push(Pendente {
                    indice: i,
                    faixa: cota.faixa,
                    geometria,
                    valor,
                    meia_largura: largura_texto / 2.0,
                });
            }
        } else {
            let a = camera.para_tela(cota.de, tela);
            let b = camera.para_tela(cota.ate, tela);
            let normal = if cota.qual == QualCota::PeDireito {
                (-1.0, 0.0)
            } else {
                (0.0, 0.0)
            };
            let geometria = ct::geometria_da_cota_na_parede(a, b, normal);
            if cabe(a, b) {
                saida[i] = Some(CotaNaVista {
                    indice: i,
                    linha: geometria.linha,
                    tracos: geometria.tracos,
                    texto: geometria.texto,
                    angulo: geometria.angulo,
                    valor,
                    chamada: None,
                });
            } else {
                // Deitado ao lado da linha: à esquerda no pé-direito, à direita nas demais.
                let lado = if cota.qual == QualCota::PeDireito {
                    -1.0
                } else {
                    1.0
                };
                let x = geometria.linha.0.x + lado * (largura_texto / 2.0 + FOLGA_ENTRE_TEXTOS_PX);
                saida[i] = Some(CotaNaVista {
                    indice: i,
                    linha: geometria.linha,
                    tracos: geometria.tracos,
                    texto: Ponto {
                        x,
                        y: geometria.texto.y,
                    },
                    angulo: 0.0,
                    valor,
                    chamada: None,
                });
            }
        }
    }
    // Da esquerda para a direita, guardando por faixa o fim do último texto de cada nível.
    pendentes.sort_by(|p, q| p.geometria.texto.x.total_cmp(&q.geometria.texto.x));
    let mut fins: BTreeMap<usize, [f64; 2]> = BTreeMap::new();
    for p in pendentes {
        let fim = fins.entry(p.faixa).or_insert([f64::NEG_INFINITY; 2]);
        let centro = p.geometria.texto.x;
        let esquerda = centro - p.meia_largura;
        let (nivel, x) = if esquerda >= fim[0] + FOLGA_ENTRE_TEXTOS_PX {
            (0, centro)
        } else if esquerda >= fim[1] + FOLGA_ENTRE_TEXTOS_PX {
            (1, centro)
        } else {
            (0, fim[0] + FOLGA_ENTRE_TEXTOS_PX + p.meia_largura)
        };
        fim[nivel] = x + p.meia_largura;
        let texto = Ponto {
            x,
            y: p.geometria.texto.y + NIVEIS_DO_TEXTO_PX[nivel],
        };
        saida[p.indice] = Some(CotaNaVista {
            indice: p.indice,
            linha: p.geometria.linha,
            tracos: p.geometria.tracos,
            texto,
            angulo: 0.0,
            valor: p.valor,
            chamada: Some((
                p.geometria.texto,
                Ponto {
                    x: texto.x,
                    y: texto.y - ALCANCE_DA_CHAMADA_PX,
                },
            )),
        });
    }
    saida.into_iter().flatten().collect()
}

fn e_horizontal(qual: &QualCota) -> bool {
    matches!(
        qual,
        QualCota::Largura | QualCota::Trecho { .. } | QualCota::LarguraDaAbertura(_)
    )
}

fn comprimento(a: Ponto, b: Ponto) -> f64 {
    (b.x - a.x).hypot(b.y - a.y)
}

/// Altura da vista: a maior entre o pé-direito e as alturas das paredes da face, em mm.
pub fn altura_da_vista(face: &Face) -> f64 {
    face.paredes
        .iter()
        .map(|p| p.altura)
        .fold(face.pe_direito, f64::max)
}

/// A câmera que mostra a parede com as cotas e deixa a miniatura fora dela. Duas disposições: a
/// miniatura à direita ou em cima. Fica a que deixa a parede maior (empate: a da direita).
pub fn enquadrar_face(face: &Face, faixas: usize, tela: Tela) -> Camera {
    let largura = face.largura.max(1.0);
    let altura = altura_da_vista(face).max(1.0);
    let base = 78.0 + 62.0 * faixas.saturating_sub(1) as f64;
    // (esquerda, direita, cima, baixo) em px.
    let disposicoes = [(64.0, 200.0, 28.0, base), (64.0, 32.0, 140.0, base)];
    let candidatos = disposicoes.map(|(esquerda, direita, cima, baixo)| {
        let w = (tela.largura - esquerda - direita).max(1.0);
        let h = (tela.altura - cima - baixo).max(1.0);
        let s = (w / largura).min(h / altura);
        (s, esquerda + w / 2.0, cima + h / 2.0)
    });
    let (s, cx, cy) = if candidatos[1].0 > candidatos[0].0 {
        candidatos[1]
    } else {
        candidatos[0]
    };
    let px_por_mm = ct::limitar_escala(s);
    Camera {
        centro: PontoPlanta::novo(
            largura / 2.0 - (cx - tela.largura / 2.0) / px_por_mm,
            altura / 2.0 + (cy - tela.altura / 2.0) / px_por_mm,
        ),
        px_por_mm,
    }
}

/// O contorno da parede, em (x, z) mm, fechado: sobe à altura de cada trecho e desce ao piso onde há
/// vão. Alturas a meio milímetro não ganham vértice na junta.
pub fn silhueta(face: &Face) -> Vec<(f64, f64)> {
    let mut pontos: Vec<(f64, f64)> = Vec::new();
    // (fim do trecho, altura) da parede anterior.
    let mut anterior: Option<(f64, f64)> = None;
    for parede in &face.paredes {
        // Parede que não passa do fim da anterior (uma por cima da outra) é pulada: o contorno não volta para
        // trás, e o fim guardado só cresce.
        if anterior.is_some_and(|(x1, _)| parede.x1 <= x1 + TOLERANCIA) {
            continue;
        }
        let (x0, altura) = match anterior {
            None => (parede.x0, parede.altura),
            Some((x1, altura_anterior)) => {
                let x0 = if parede.x0 - x1 > TOLERANCIA {
                    parede.x0.max(x1)
                } else {
                    x1
                };
                let altura = if (parede.altura - altura_anterior).abs() <= TOLERANCIA {
                    altura_anterior
                } else {
                    parede.altura
                };
                if x0 > x1 {
                    pontos.push((x1, 0.0));
                    pontos.push((x0, 0.0));
                }
                (x0, altura)
            }
        };
        if anterior.is_none() {
            pontos.push((x0, 0.0));
        }
        pontos.push((x0, altura));
        pontos.push((parede.x1, altura));
        anterior = Some((parede.x1, altura));
    }
    if let Some((x1, _)) = anterior {
        pontos.push((x1, 0.0));
    }
    let mut limpos: Vec<(f64, f64)> = Vec::new();
    for p in pontos {
        if limpos.last() != Some(&p) {
            limpos.push(p);
        }
    }
    let n = limpos.len();
    (0..n)
        .filter(|&i| {
            i == 0 || i + 1 == n || !na_mesma_reta(limpos[i - 1], limpos[i], limpos[i + 1])
        })
        .map(|i| limpos[i])
        .collect()
}

fn na_mesma_reta(a: (f64, f64), b: (f64, f64), c: (f64, f64)) -> bool {
    (a.0 == b.0 && b.0 == c.0) || (a.1 == b.1 && b.1 == c.1)
}

/// O desenho de uma face: as paredes de frente, com móveis e aberturas, em um SVG de mm (X para a
/// direita, Y para baixo). `url` é o `data:` do SVG, para um `<image>`.
#[derive(Clone, Debug, PartialEq)]
pub struct DesenhoDaFace {
    pub url: String,
    pub x: f64,
    pub y: f64,
    pub largura: f64,
    pub altura: f64,
    pub formas: usize,
}

/// O desenho da face. Móveis saem com opacidade 0,5; aberturas, com 1. Pontos, cotas e o resto ficam
/// de fora: quem os desenha é a tela.
pub fn desenho_da_face(projeto: &Projeto, face: &Face) -> DesenhoDaFace {
    let altura = altura_da_vista(face);
    let largura = face.largura;
    let m = MARGEM_DO_DESENHO_MM;
    let mut svg = String::new();
    let _ = writeln!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"{:.3} {:.3} {:.3} {:.3}\" width=\"{:.3}\" height=\"{:.3}\">",
        -m,
        -(altura + m),
        largura + 2.0 * m,
        altura + 2.0 * m,
        largura + 2.0 * m,
        altura + 2.0 * m
    );
    let contorno: Vec<String> = silhueta(face)
        .iter()
        .map(|&(x, z)| format!("{x:.3} {:.3}", -z))
        .collect();
    if !contorno.is_empty() {
        let _ = writeln!(
            svg,
            "<path d=\"M {} Z\" fill=\"#faf7f0\" stroke=\"#1d1d1b\" stroke-width=\"12\"/>",
            contorno.join(" L ")
        );
    }
    let _ = writeln!(
        svg,
        "<line x1=\"{:.3}\" y1=\"0\" x2=\"{:.3}\" y2=\"0\" stroke=\"#1d1d1b\" stroke-width=\"20\"/>",
        -m,
        largura + m
    );
    let mais_alta = face.paredes.iter().map(|p| p.altura).fold(0.0, f64::max);
    if face.pe_direito > mais_alta + TOLERANCIA {
        let _ = writeln!(
            svg,
            "<line x1=\"{:.3}\" y1=\"{:.3}\" x2=\"{:.3}\" y2=\"{:.3}\" stroke=\"#5a5a55\" stroke-width=\"8\" stroke-dasharray=\"60 40\"/>",
            -m,
            -face.pe_direito,
            largura + m,
            -face.pe_direito
        );
    }
    for parede in &face.paredes {
        let olhar = if parede.crescente {
            Olhar::ParaEsquerda
        } else {
            Olhar::ParaDireita
        };
        let parametros = ParametrosVista {
            cotas: false,
            titulo: false,
            ..ParametrosVista::default()
        };
        let vista = gerar_elevacao(projeto, parede.parede, olhar, &parametros);
        let dx = if parede.crescente {
            parede.origem
        } else {
            parede.origem - parede.comprimento
        };
        for (grupo, opacidade) in [
            (&CAMADAS_DOS_MOVEIS[..], "0.5"),
            (&CAMADAS_DAS_ABERTURAS[..], "1"),
        ] {
            if let Some(trecho) =
                grupo_da_parede(&vista.documento, grupo, opacidade, parede, dx, altura)
            {
                svg.push_str(&trecho);
            }
        }
    }
    svg.push_str("</svg>\n");
    let svg = svg
        .replace("#00ffff", "#10292e")
        .replace("#0000ff", "#10292e");
    DesenhoDaFace {
        url: crate::planta::url_do_svg(&svg),
        x: -m,
        y: -(altura + m),
        largura: largura + 2.0 * m,
        altura: altura + 2.0 * m,
        formas: crate::planta::contar_formas(&svg),
    }
}

/// Um grupo (móveis ou aberturas) de uma parede, dentro de um `<svg>` recortado no trecho dela.
/// `None` se o grupo não tem entidade.
fn grupo_da_parede(
    documento: &Documento2D,
    camadas_do_grupo: &[&str],
    opacidade: &str,
    parede: &ParedeDaFace,
    dx: f64,
    altura: f64,
) -> Option<String> {
    let mut copia = documento.clone();
    copia
        .modelo
        .retain(|e| camadas_do_grupo.contains(&e.comuns.camada.as_str()));
    if copia.modelo.is_empty() {
        return None;
    }
    let svg = para_svg(&mut copia, ESCALA_DO_DESENHO);
    let miolo: Vec<&str> = svg
        .lines()
        .filter(|l| {
            let t = l.trim_start();
            !(t.starts_with("<svg") || t.starts_with("</svg>") || t.starts_with("<rect"))
        })
        .collect();
    let largura = parede.x1 - parede.x0;
    Some(format!(
        "<svg x=\"{:.3}\" y=\"{:.3}\" width=\"{:.3}\" height=\"{altura:.3}\" viewBox=\"{:.3} {:.3} {largura:.3} {altura:.3}\" overflow=\"hidden\"><g opacity=\"{opacidade}\">\n{}\n</g></svg>\n",
        parede.x0,
        -altura,
        largura,
        parede.x0 - dx,
        -altura,
        miolo.join("\n")
    ))
}

/// Um ponto de instalação na vista, em pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct PontoNaVista {
    pub id: Id<modelo::Ponto>,
    pub texto: String,
    pub centro: Ponto,
    /// Sem altura: uma linha do piso ao teto, para mostrar onde ele fica.
    pub guia: Option<(Ponto, Ponto)>,
}

/// Os pontos da face. Com altura, no lugar dela; sem, no meio do pé-direito, com a guia.
pub fn pontos_na_vista(face: &Face, camera: Camera, tela: Tela) -> Vec<PontoNaVista> {
    face.pontos
        .iter()
        .map(|p| {
            let sigla = p.tipo.sigla();
            match p.altura.filter(|a| a.is_finite()) {
                Some(altura) => PontoNaVista {
                    id: p.id,
                    texto: format!("{sigla} h={}", ct::texto_do_valor(altura, false)),
                    centro: camera.para_tela(PontoPlanta::novo(p.distancia, altura), tela),
                    guia: None,
                },
                None => PontoNaVista {
                    id: p.id,
                    texto: format!("{sigla} altura?"),
                    centro: camera
                        .para_tela(PontoPlanta::novo(p.distancia, face.pe_direito / 2.0), tela),
                    guia: Some((
                        camera.para_tela(PontoPlanta::novo(p.distancia, 0.0), tela),
                        camera.para_tela(PontoPlanta::novo(p.distancia, face.pe_direito), tela),
                    )),
                },
            }
        })
        .collect()
}

/// Uma peça da parede que a tela pode tocar: só de móvel, só com chapa (`cabe`) e dentro do volume do
/// móvel. `zona` = `[x0, x1, z0, z1]` em mm da face: o lugar em que o toque é da peça, sem contar a tela.
#[derive(Clone, Debug, PartialEq)]
pub struct PecaNaParede {
    pub movel: Id<Movel>,
    pub peca: PecaDoMovel,
    pub zona: [f64; 4],
}

/// O que a vista da parede desenha de dentro dos móveis: as peças que cabem (`pecas`) e os contornos das
/// chapas que sobram (`outras`, de todos os móveis da face). `caixa` são as chapas da caixa de cada móvel
/// (lateral, base, tampo, travessa, rodapé), desenhadas por baixo das peças; não entram nas zonas de toque.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct DentroDosMoveis {
    pub pecas: Vec<PecaNaParede>,
    pub outras: Vec<ContornoDeDentro>,
    pub caixa: Vec<cm::ChapaDaCaixa>,
}

/// As peças (divisórias e prateleiras) de cada móvel encostado na face, na ordem de `moveis_da_face`. Erro na face
/// tira todas; um móvel com erro perde só as peças dele. A peça que sai do volume do móvel (x fora de `distancia` ou
/// de `distancia + largura`, ou z fora de `base` ou de `base + altura`, com 0,5 mm de tolerância) não é desenhada: a
/// vista não a mostra, mas `pecas_do_movel` a segue listando. Só entram as que cabem (`cabe`).
pub fn pecas_dos_moveis(projeto: &Projeto, face: &Face) -> DentroDosMoveis {
    match cm::pecas_da_face(projeto, face) {
        Ok(moveis) => dentro_dos_moveis(moveis),
        Err(_) => DentroDosMoveis::default(),
    }
}

/// As peças de `pecas_dos_moveis` a partir das peças da face já lidas (`croqui_movel::pecas_da_face`).
pub fn dentro_dos_moveis(moveis: Vec<cm::PecasNaFace>) -> DentroDosMoveis {
    // Tolerância (mm) em x e em z: a borda do móvel conta como dentro.
    const FOLGA_MM: f64 = 0.5;
    // Obstáculos da zona: as peças que cabem de todos os móveis (com a chave delas) e os contornos de dentro. Peça
    // que não cabe não é desenhada, então não estreita a zona de ninguém.
    let mut obstaculos: Vec<Obstaculo> = Vec::new();
    for m in &moveis {
        for p in m.pecas.iter().filter(|p| p.cabe) {
            obstaculos.push((retangulo_da_peca(p), Some((m.movel.movel, p.peca))));
        }
    }
    let outras: Vec<ContornoDeDentro> = moveis
        .iter()
        .flat_map(|m| m.outras.iter().copied())
        .collect();
    for k in &outras {
        obstaculos.push(([k.x0, k.x1, k.z0, k.z1], None));
    }
    let mut pecas = Vec::new();
    for m in &moveis {
        let esquerda = m.movel.distancia - FOLGA_MM;
        let direita = m.movel.distancia + m.movel.largura + FOLGA_MM;
        let embaixo = m.movel.base - FOLGA_MM;
        let em_cima = m.movel.base + m.movel.altura + FOLGA_MM;
        for p in m.pecas.iter().filter(|p| p.cabe) {
            let dentro = p.x0 >= esquerda && p.x1 <= direita && p.z0 >= embaixo && p.z1 <= em_cima;
            if !dentro {
                continue;
            }
            let zona = zona_da_peca(p, &m.movel, &obstaculos);
            pecas.push(PecaNaParede {
                movel: m.movel.movel,
                peca: p.clone(),
                zona,
            });
        }
    }
    let caixa: Vec<cm::ChapaDaCaixa> = moveis
        .iter()
        .flat_map(|m| m.caixa.iter().copied())
        .collect();
    DentroDosMoveis {
        pecas,
        outras,
        caixa,
    }
}

/// Um obstáculo da zona: o retângulo `[x0, x1, z0, z1]` e a chave da peça (`None` para um contorno de `outras`).
type Obstaculo = ([f64; 4], Option<(Id<Movel>, IdDaPeca)>);

/// `[x0, x1, z0, z1]` da peça.
fn retangulo_da_peca(p: &PecaDoMovel) -> [f64; 4] {
    [p.x0, p.x1, p.z0, p.z1]
}

/// Se o obstáculo é vizinho de divisória: divisória, ou contorno sem chave mais alto que largo. Prateleira não é.
fn vizinho_de_divisoria(r: &[f64; 4], chave: &Option<(Id<Movel>, IdDaPeca)>) -> bool {
    match chave {
        Some((_, IdDaPeca::Divisoria { .. })) => true,
        Some((_, IdDaPeca::Prateleira { .. })) => false,
        None => r[3] - r[2] > r[1] - r[0],
    }
}

/// Se o obstáculo é vizinho de prateleira: prateleira, ou contorno sem chave com x1 − x0 ≥ z1 − z0. Divisória não é.
fn vizinho_de_prateleira(r: &[f64; 4], chave: &Option<(Id<Movel>, IdDaPeca)>) -> bool {
    match chave {
        Some((_, IdDaPeca::Prateleira { .. })) => true,
        Some((_, IdDaPeca::Divisoria { .. })) => false,
        None => r[1] - r[0] >= r[3] - r[2],
    }
}

/// A zona do toque da peça (ver `PecaNaParede::zona`). Divisória: a espessura é em x; à esquerda o espaço é o
/// menor entre `livre` e a distância ao vizinho de divisória, à direita a distância ao vizinho; a zona é a chapa
/// mais 1/4 de cada espaço, e em z a própria peça. Vizinho de divisória: outra divisória, ou contorno de `outras`
/// mais alto que largo (a prateleira que encosta nela não conta: zeraria a folga); sem vizinho, vale a borda do móvel.
/// Prateleira: a espessura é em z, embaixo o espaço é o menor entre `livre` e a distância ao vizinho de prateleira,
/// em cima a distância. Vizinho de prateleira: outra prateleira, ou contorno de `outras` com x1 − x0 ≥ z1 − z0.
/// Só vizinho que cruza a peça mais de 0,5 mm conta, e a posição do vizinho usa a mesma tolerância `CRUZA_MM`
/// (0,5 mm) para encostar. Espaço negativo conta zero.
fn zona_da_peca(p: &PecaDoMovel, m: &MovelDaFace, obstaculos: &[Obstaculo]) -> [f64; 4] {
    const CRUZA_MM: f64 = 0.5;
    let eu = (m.movel, p.peca);
    let [x0, x1, z0, z1] = retangulo_da_peca(p);
    match p.peca {
        IdDaPeca::Divisoria { .. } => {
            let (ini, fim) = (m.distancia, m.distancia + m.largura);
            let mut antes = ini;
            let mut depois = fim;
            for (r, chave) in obstaculos {
                if chave.is_some_and(|c| c == eu) || !vizinho_de_divisoria(r, chave) {
                    continue;
                }
                if (r[3].min(z1) - r[2].max(z0)) <= CRUZA_MM {
                    continue;
                }
                if r[1] <= x0 + CRUZA_MM {
                    antes = antes.max(r[1]);
                }
                if r[0] >= x1 - CRUZA_MM {
                    depois = depois.min(r[0]);
                }
            }
            let esquerdo = (p.livre.min(x0 - antes)).max(0.0);
            let direito = (depois - x1).max(0.0);
            [x0 - esquerdo / 4.0, x1 + direito / 4.0, z0, z1]
        }
        IdDaPeca::Prateleira { .. } => {
            let (ini, fim) = (m.base, m.base + m.altura);
            let mut embaixo = ini;
            let mut em_cima = fim;
            for (r, chave) in obstaculos {
                if chave.is_some_and(|c| c == eu) || !vizinho_de_prateleira(r, chave) {
                    continue;
                }
                if (r[1].min(x1) - r[0].max(x0)) <= CRUZA_MM {
                    continue;
                }
                if r[3] <= z0 + CRUZA_MM {
                    embaixo = embaixo.max(r[3]);
                }
                if r[2] >= z1 - CRUZA_MM {
                    em_cima = em_cima.min(r[2]);
                }
            }
            let abaixo = (p.livre.min(z0 - embaixo)).max(0.0);
            let acima = (em_cima - z1).max(0.0);
            [x0, x1, z0 - abaixo / 4.0, z1 + acima / 4.0]
        }
    }
}

/// A peça da parede sob o toque, do móvel `movel`. A folga de cada lado (na espessura) é o menor entre a folga da
/// zona e (`LADO_DO_TOQUE_PX` − espessura em px, nunca negativo) / 2, em mm na escala. Entre as que têm o toque, a
/// de menor distância até a chapa; empate, a primeira da lista.
pub fn peca_sob_toque(
    pecas: &[PecaNaParede],
    movel: Id<Movel>,
    camera: Camera,
    tela: Tela,
    toque: Ponto,
) -> Option<IdDaPeca> {
    let p = camera.para_mundo(toque, tela);
    let escala = ct::limitar_escala(camera.px_por_mm);
    let mut melhor: Option<(f64, IdDaPeca)> = None;
    for n in pecas.iter().filter(|n| n.movel == movel) {
        let [x0, x1, z0, z1] = retangulo_da_peca(&n.peca);
        let divisoria = matches!(n.peca.peca, IdDaPeca::Divisoria { .. });
        let espessura = if divisoria { x1 - x0 } else { z1 - z0 };
        let lado_mm = ((ct::LADO_DO_TOQUE_PX - espessura * escala).max(0.0) / 2.0) / escala;
        let [zx0, zx1, zz0, zz1] = n.zona;
        let (esq, dir, lo, hi) = if divisoria {
            (x0 - zx0, zx1 - x1, x0, x1)
        } else {
            (z0 - zz0, zz1 - z1, z0, z1)
        };
        let (esq, dir) = (esq.min(lado_mm), dir.min(lado_mm));
        let dentro_do_outro_eixo = if divisoria {
            p.y >= z0 && p.y <= z1
        } else {
            p.x >= x0 && p.x <= x1
        };
        let eixo = if divisoria { p.x } else { p.y };
        if !dentro_do_outro_eixo || eixo < lo - esq || eixo > hi + dir {
            continue;
        }
        let dx = (x0 - p.x).max(0.0).max(p.x - x1);
        let dz = (z0 - p.y).max(0.0).max(p.y - z1);
        let distancia = dx.hypot(dz);
        if melhor.is_none_or(|(d, _)| distancia < d) {
            melhor = Some((distancia, n.peca.peca));
        }
    }
    melhor.map(|(_, id)| id)
}

/// O título da vista: de qual cômodo é a parede. A medida fica na faixa de cotas, não no título.
pub fn titulo_da_face(projeto: &Projeto, face: &Face) -> String {
    match face.alvo {
        AlvoDaFace::Solta { .. } => "Parede solta".to_owned(),
        AlvoDaFace::Aresta { .. } => {
            // Sem cômodo, vale o nome do ambiente da primeira parede da face.
            let nome = match face.comodo {
                Some(id) => projeto.comodos().obter(id).map(|c| c.nome.trim()),
                None => face
                    .paredes
                    .first()
                    .and_then(|p| projeto.paredes().obter(p.parede))
                    .and_then(|p| projeto.ambientes().obter(p.ambiente))
                    .map(|a| a.nome.trim()),
            };
            match nome.filter(|n| !n.is_empty()) {
                Some(nome) => format!("Vista de dentro: {nome}"),
                None => "Vista de dentro: cômodo sem nome".to_owned(),
            }
        }
    }
}

/// A miniatura: a planta do nível, a caixa dela, a parede e a seta que mostra para onde se olha.
/// Coordenadas do SVG da planta (mm, y = −y do mundo).
#[derive(Clone, Debug, PartialEq)]
pub struct Miniatura {
    pub planta: ct::PlantaDoCroqui,
    /// x, y, largura e altura da caixa da planta, com folga.
    pub caixa: (f64, f64, f64, f64),
    pub parede: (Ponto, Ponto),
    pub seta: (Ponto, Ponto),
}

/// A miniatura da parede. `None` sem planta no nível, ou se os cantos da parede coincidem.
pub fn miniatura(
    projeto: &Projeto,
    nivel: Option<Id<Nivel>>,
    alvo: &AlvoDaFace,
) -> Option<Miniatura> {
    let planta = ct::planta_do_nivel(projeto, nivel)?;
    let (minimo, maximo) = ct::caixa_do_nivel(projeto, nivel)?;
    let (largura, altura) = (maximo.x - minimo.x, maximo.y - minimo.y);
    let folga = 0.08 * largura.max(altura);
    let caixa = (
        minimo.x - folga,
        -maximo.y - folga,
        largura + 2.0 * folga,
        altura + 2.0 * folga,
    );
    let (esquerdo, direito) = match *alvo {
        AlvoDaFace::Aresta { esquerdo, direito }
        | AlvoDaFace::Solta {
            esquerdo, direito, ..
        } => (esquerdo, direito),
    };
    let (ux, uy) = (direito.x - esquerdo.x, direito.y - esquerdo.y);
    let comprimento = ux.hypot(uy);
    if comprimento < 1.0 {
        return None;
    }
    // Normal para dentro do cômodo: com r = (1, 0), N = (0, −1), a direita de quem anda do canto
    // esquerdo para o direito.
    let (rx, ry) = (ux / comprimento, uy / comprimento);
    let (nx, ny) = (ry, -rx);
    let meio = PontoPlanta::novo(
        (esquerdo.x + direito.x) / 2.0,
        (esquerdo.y + direito.y) / 2.0,
    );
    let t = 0.22 * caixa.2.max(caixa.3);
    // Com outra parede à frente, a seta começa a no máximo a 0,7 da profundidade até ela.
    let (longe, perto) = match profundidade_na_direcao(projeto, nivel, meio, (nx, ny)) {
        Some(d) => ((1.2 * t).min(0.7 * d), (0.2 * t).min(0.1 * d)),
        None => (1.2 * t, 0.2 * t),
    };
    let para_svg_planta = |x: f64, y: f64| Ponto { x, y: -y };
    let inicio = para_svg_planta(meio.x + nx * longe, meio.y + ny * longe);
    let fim = para_svg_planta(meio.x + nx * perto, meio.y + ny * perto);
    Some(Miniatura {
        planta,
        caixa,
        parede: (
            para_svg_planta(esquerdo.x, esquerdo.y),
            para_svg_planta(direito.x, direito.y),
        ),
        seta: (inicio, fim),
    })
}

/// A distância, em mm, de `meio` até a primeira parede do mesmo nível que a semirreta de direção `n`
/// encontra. `None` se nenhuma. Ignora as paralelas à semirreta e as que estão a até 1 mm (a própria).
fn profundidade_na_direcao(
    projeto: &Projeto,
    nivel: Option<Id<Nivel>>,
    meio: PontoPlanta,
    n: (f64, f64),
) -> Option<f64> {
    let cruzado = |a: (f64, f64), b: (f64, f64)| a.0 * b.1 - a.1 * b.0;
    let mut menor: Option<f64> = None;
    for (id, parede) in projeto.paredes().iter() {
        if ct::nivel_da_parede_na_folha(projeto, id) != nivel {
            continue;
        }
        let e = (
            parede.fim.x - parede.inicio.x,
            parede.fim.y - parede.inicio.y,
        );
        let denominador = cruzado(n, e);
        if denominador.abs() <= 1e-9 * e.0.hypot(e.1) {
            continue;
        }
        let w = (parede.inicio.x - meio.x, parede.inicio.y - meio.y);
        let s = cruzado(w, e) / denominador;
        let u = cruzado(w, n) / denominador;
        if s <= 1.0 || !(0.0..=1.0).contains(&u) {
            continue;
        }
        menor = Some(menor.map_or(s, |m| m.min(s)));
    }
    menor
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::collections::BTreeSet;

    use croqui::elevacao::{PontoDaFace, face, face_no_toque};
    use croqui::medidas::{Alvo as AlvoDaCota, definir};
    use modelo::{Ambiente, Comodo, Fase, LadoReferencia, Parede, TipoDePonto};

    /// Tolerância dos testes de número, em mm ou px.
    const TOL: f64 = 1e-6;

    fn perto(a: f64, b: f64, tol: f64, onde: &str) {
        assert!((a - b).abs() <= tol, "{onde}: {a} != {b}");
    }

    fn ab(
        distancia: f64,
        largura: f64,
        altura: f64,
        peitoril: f64,
        tipo: TipoAbertura,
    ) -> AberturaDaFace {
        AberturaDaFace {
            id: Id::novo(),
            parede: Id::novo(),
            tipo,
            fase: Fase::Existente,
            distancia,
            largura,
            altura,
            peitoril,
            altura_a_definir: false,
            peitoril_a_definir: false,
        }
    }

    /// Face montada à mão: uma parede de `largura` por `pe_direito`, sem cômodo (`Solta`).
    fn face_com(largura: f64, pe_direito: f64, aberturas: Vec<AberturaDaFace>) -> Face {
        let parede = Id::novo();
        Face {
            alvo: AlvoDaFace::Solta {
                parede,
                esquerdo: PontoPlanta::novo(0.0, 0.0),
                direito: PontoPlanta::novo(largura, 0.0),
            },
            nivel: Id::novo(),
            comodo: None,
            largura,
            pe_direito,
            paredes: vec![ParedeDaFace {
                parede,
                x0: 0.0,
                x1: largura,
                altura: pe_direito,
                comprimento: largura,
                origem: 0.0,
                crescente: true,
                referencia: true,
            }],
            aberturas,
            pontos: Vec::new(),
        }
    }

    /// Face de uma aresta (parede de cômodo), sem cômodo: as marcas do `Estimados` valem para ela.
    fn aresta_com(largura: f64, pe_direito: f64, aberturas: Vec<AberturaDaFace>) -> Face {
        Face {
            alvo: AlvoDaFace::Aresta {
                esquerdo: PontoPlanta::novo(0.0, 0.0),
                direito: PontoPlanta::novo(largura, 0.0),
            },
            ..face_com(largura, pe_direito, aberturas)
        }
    }

    const NENHUMA: Estimados = Estimados {
        largura: false,
        pe_direito: false,
    };

    fn trechos_horizontais(cotas: &[CotaDaFace], faixa: usize) -> Vec<f64> {
        cotas
            .iter()
            .filter(|c| c.faixa == faixa && matches!(c.qual, QualCota::Trecho { .. }))
            .map(|c| c.valor)
            .collect()
    }

    fn achar(cotas: &[CotaDaFace], qual: QualCota) -> &CotaDaFace {
        cotas
            .iter()
            .find(|c| c.qual == qual)
            .expect("cota procurada")
    }

    /// Projeto com um nível, um ambiente, as paredes dadas (espessura 150, lado Centro) e um cômodo
    /// por contorno detectado, com o nome e o pé-direito dados.
    struct Quadro {
        projeto: Projeto,
        nivel: Id<Nivel>,
        paredes: Vec<Id<Parede>>,
    }

    fn montar(
        trechos: &[(PontoPlanta, PontoPlanta)],
        nome: &str,
        pe_direito: Option<f64>,
    ) -> Quadro {
        montar_em(trechos, nome, pe_direito, true, true)
    }

    /// Como `montar`. `com_nivel`: o projeto tem o nível "Térreo". `ambiente_com_nivel`: o ambiente
    /// (e o cômodo) leva esse nível; senão, as paredes ficam com `nivel: None` e seguem o ambiente.
    /// Sem nível no projeto, `Quadro::nivel` é um `Id` que não existe nele.
    fn montar_em(
        trechos: &[(PontoPlanta, PontoPlanta)],
        nome: &str,
        pe_direito: Option<f64>,
        com_nivel: bool,
        ambiente_com_nivel: bool,
    ) -> Quadro {
        let mut projeto = Projeto::novo("teste");
        let nivel = Id::novo();
        let ambiente = Id::novo();
        let nivel_do_ambiente = ambiente_com_nivel.then_some(nivel);
        let mut paredes = Vec::new();
        projeto
            .transacao("montar", |tx| {
                if com_nivel {
                    tx.inserir_com_id(
                        nivel,
                        Nivel {
                            nome: "Térreo".into(),
                            elevacao: 0.0,
                            pe_direito: 2700.0,
                            ordem: 0,
                            etiquetas: vec![],
                        },
                    )?;
                }
                tx.inserir_com_id(
                    ambiente,
                    Ambiente {
                        nome: "Ambiente".into(),
                        pe_direito: 2700.0,
                        ordem: 0,
                        nivel: nivel_do_ambiente,
                        etiquetas: vec![],
                        codigo: 0,
                    },
                )?;
                for (inicio, fim) in trechos {
                    paredes.push(tx.inserir(Parede {
                        ambiente,
                        nivel: None,
                        inicio: *inicio,
                        fim: *fim,
                        espessura: 150.0,
                        altura: 2700.0,
                        lado_referencia: LadoReferencia::Centro,
                        fase: Fase::Existente,
                        etiquetas: vec![],
                        material_face_esquerda: None,
                        material_face_direita: None,
                    }));
                }
                Ok(())
            })
            .expect("paredes de teste");
        // Cômodo exige nível (`Comodo::nivel` é obrigatório): sem nível no projeto, não há cômodo.
        let contornos = if com_nivel {
            projeto.detectar_contornos_de_ambiente(ambiente)
        } else {
            Vec::new()
        };
        projeto
            .transacao("comodos", |tx| {
                for contorno in &contornos {
                    tx.inserir(Comodo {
                        nome: nome.to_owned(),
                        nivel,
                        ambiente: Some(ambiente),
                        contorno: contorno.clone(),
                        pe_direito,
                        etiquetas: vec![],
                        medidas_travadas: vec![],
                    });
                }
                Ok(())
            })
            .expect("cômodos de teste");
        Quadro {
            projeto,
            nivel,
            paredes,
        }
    }

    /// Sala de 4000 x 3000 (interior). Paredes: 0 embaixo, 1 à direita, 2 em cima, 3 à esquerda.
    fn sala(pe_direito: Option<f64>) -> Quadro {
        let p = PontoPlanta::novo;
        montar(
            &[
                (p(-75.0, -75.0), p(4075.0, -75.0)),
                (p(4075.0, -75.0), p(4075.0, 3075.0)),
                (p(4075.0, 3075.0), p(-75.0, 3075.0)),
                (p(-75.0, 3075.0), p(-75.0, -75.0)),
            ],
            "Sala",
            pe_direito,
        )
    }

    /// Cozinha (y de 0 a 3000) e corredor (y de −1350 a −150) separados pela parede comum (índice 4).
    fn cozinha_e_corredor() -> Quadro {
        montar(&trechos_cozinha_e_corredor(), "Cômodo", None)
    }

    /// As paredes de `cozinha_e_corredor`: a comum é a de índice 4 (y = −75).
    fn trechos_cozinha_e_corredor() -> Vec<(PontoPlanta, PontoPlanta)> {
        let p = PontoPlanta::novo;
        vec![
            (p(-75.0, -1425.0), p(-75.0, 3075.0)),
            (p(4075.0, -1425.0), p(4075.0, 3075.0)),
            (p(-75.0, 3075.0), p(4075.0, 3075.0)),
            (p(-75.0, -1425.0), p(4075.0, -1425.0)),
            (p(-75.0, -75.0), p(4075.0, -75.0)),
        ]
    }

    fn face_em(q: &Quadro, parede: Id<Parede>, toque: (f64, f64)) -> Face {
        let alvo = face_no_toque(
            &q.projeto,
            q.nivel,
            parede,
            PontoPlanta::novo(toque.0, toque.1),
        )
        .expect("alvo da face");
        face(&q.projeto, q.nivel, &alvo).expect("face")
    }

    #[test]
    fn corrente_do_exemplo() {
        let janela = ab(600.0, 1200.0, 1000.0, 1100.0, TipoAbertura::Janela);
        let porta = ab(2800.0, 800.0, 2100.0, 0.0, TipoAbertura::Porta);
        let (jid, pid) = (janela.id, porta.id);
        let face = face_com(4000.0, 2700.0, vec![janela.clone(), porta.clone()]);
        let cotas = cotas_da_face(&face, NENHUMA);
        let corrente: Vec<f64> = cotas
            .iter()
            .filter(|c| c.faixa == 0 && e_horizontal(&c.qual))
            .map(|c| c.valor)
            .collect();
        assert_eq!(corrente, vec![600.0, 1200.0, 1000.0, 800.0, 400.0]);
        let largura = achar(&cotas, QualCota::Largura);
        perto(largura.valor, 4000.0, TOL, "largura");
        assert_eq!(largura.faixa, 1);
        assert_eq!(quantas_faixas(&cotas), 2);
        let pe = achar(&cotas, QualCota::PeDireito);
        perto(pe.valor, 2700.0, TOL, "pé-direito");
        perto(pe.ate.y, 2700.0, TOL, "pé-direito até");
        let altura_j = achar(&cotas, QualCota::AlturaDaAbertura(jid));
        perto(altura_j.de.x, 800.0, TOL, "janela x");
        perto(altura_j.de.y, 1100.0, TOL, "janela de");
        perto(altura_j.ate.y, 2100.0, TOL, "janela até");
        perto(altura_j.valor, 1000.0, TOL, "janela altura");
        let peitoril_j = achar(&cotas, QualCota::Peitoril(jid));
        perto(peitoril_j.de.x, 800.0, TOL, "peitoril x");
        perto(peitoril_j.ate.y, 1100.0, TOL, "peitoril até");
        let altura_p = achar(&cotas, QualCota::AlturaDaAbertura(pid));
        perto(altura_p.de.x, 2960.0, TOL, "porta x");
        perto(altura_p.ate.y, 2100.0, TOL, "porta até");

        // Janela alta em 2900 (largura 600): não cabe na corrente de 0 e abre a faixa 1.
        let alta = ab(2900.0, 600.0, 2000.0, 0.0, TipoAbertura::Janela);
        let face = face_com(4000.0, 2700.0, vec![janela, porta, alta]);
        let cotas = cotas_da_face(&face, NENHUMA);
        assert_eq!(trechos_horizontais(&cotas, 0), vec![600.0, 1000.0, 400.0]);
        assert_eq!(trechos_horizontais(&cotas, 1), vec![2900.0, 500.0]);
        let larguras_f1: Vec<f64> = cotas
            .iter()
            .filter(|c| c.faixa == 1 && matches!(c.qual, QualCota::LarguraDaAbertura(_)))
            .map(|c| c.valor)
            .collect();
        assert_eq!(larguras_f1, vec![600.0]);
        assert_eq!(achar(&cotas, QualCota::Largura).faixa, 2);
        assert_eq!(quantas_faixas(&cotas), 3);
        // Sem abertura: só a largura (faixa 0, sem corrente) e o pé-direito.
        let vazia = cotas_da_face(&face_com(4000.0, 2700.0, vec![]), NENHUMA);
        assert_eq!(vazia.len(), 2);
        assert_eq!(achar(&vazia, QualCota::Largura).faixa, 0);
        assert_eq!(quantas_faixas(&vazia), 1);
    }

    #[test]
    fn porta_nao_tem_peitoril() {
        // Porta com peitoril 100 gravado não tem cota de peitoril; só a janela tem.
        let janela = ab(600.0, 1200.0, 1000.0, 900.0, TipoAbertura::Janela);
        let porta = ab(2800.0, 800.0, 2100.0, 100.0, TipoAbertura::Porta);
        let face = face_com(4000.0, 2700.0, vec![janela, porta]);
        let cotas = cotas_da_face(&face, NENHUMA);
        let peitoris = cotas
            .iter()
            .filter(|c| matches!(c.qual, QualCota::Peitoril(_)))
            .count();
        assert_eq!(peitoris, 1, "só a janela tem peitoril");
        assert_eq!(trechos_horizontais(&cotas, 0), vec![600.0, 1000.0, 400.0]);
    }

    #[test]
    fn abertura_encostada_no_canto_nao_gera_trecho_zero() {
        // Janela no canto esquerdo: a corrente começa com a abertura, sem trecho de zero.
        let janela = ab(0.0, 1200.0, 1000.0, 900.0, TipoAbertura::Janela);
        let cotas = cotas_da_face(&face_com(4000.0, 2700.0, vec![janela]), NENHUMA);
        assert_eq!(trechos_horizontais(&cotas, 0), vec![2800.0]);
        assert!(
            cotas
                .iter()
                .filter(|c| matches!(c.qual, QualCota::Trecho { .. }))
                .all(|c| c.valor > TOLERANCIA)
        );
    }

    #[test]
    fn cinza_segue_as_marcas() {
        for largura in [false, true] {
            for pe_direito in [false, true] {
                let est = Estimados {
                    largura,
                    pe_direito,
                };
                // Com a altura "a definir", as cotas da abertura e os trechos ao lado dela são cinza.
                let mut com_marca = ab(600.0, 1200.0, 1000.0, 1100.0, TipoAbertura::Janela);
                com_marca.altura_a_definir = true;
                let id = com_marca.id;
                let cotas = cotas_da_face(&aresta_com(4000.0, 2700.0, vec![com_marca]), est);
                assert_eq!(achar(&cotas, QualCota::Largura).estimada, largura);
                assert_eq!(achar(&cotas, QualCota::PeDireito).estimada, pe_direito);
                assert!(achar(&cotas, QualCota::LarguraDaAbertura(id)).estimada);
                assert!(achar(&cotas, QualCota::AlturaDaAbertura(id)).estimada);
                assert!(achar(&cotas, QualCota::Peitoril(id)).estimada);
                assert!(
                    cotas
                        .iter()
                        .filter(|c| matches!(c.qual, QualCota::Trecho { .. }))
                        .all(|c| c.estimada)
                );

                // Sem marca: o trecho do canto vale a largura; o do meio, não.
                let sem_marca = ab(600.0, 1200.0, 1000.0, 1100.0, TipoAbertura::Janela);
                let cotas = cotas_da_face(&aresta_com(4000.0, 2700.0, vec![sem_marca]), est);
                let trechos: Vec<&CotaDaFace> = cotas
                    .iter()
                    .filter(|c| matches!(c.qual, QualCota::Trecho { .. }))
                    .collect();
                assert!(!trechos[0].estimada, "trecho até a janela");
                assert_eq!(trechos[1].estimada, largura, "trecho até o canto");
            }
        }
    }

    #[test]
    fn estimados_da_sala() {
        let mut q = sala(None);
        let parede_de_baixo = q.paredes[0];
        let parede_de_cima = q.paredes[2];
        let face_de_baixo = face_em(&q, parede_de_baixo, (2000.0, 50.0));
        let est = estimados(&q.projeto, q.nivel, &face_de_baixo);
        assert_eq!(
            est,
            Estimados {
                largura: true,
                pe_direito: true
            }
        );
        // Trava a medida de baixo (4000) pela mesma função que a folha usa ao aplicar com trava.
        let alvo = cotas_com_situacao(&q.projeto, q.nivel)
            .into_iter()
            .map(|(c, _)| c)
            .find(|c| {
                matches!(c.alvo, AlvoDaCota::Aresta { .. })
                    && c.de.y.abs() < TOL
                    && c.ate.y.abs() < TOL
                    && (c.valor - 4000.0).abs() < TOL
            })
            .expect("aresta de baixo")
            .alvo;
        definir(
            &mut q.projeto,
            q.nivel,
            &alvo,
            4000.0,
            true,
            &BTreeSet::new(),
        )
        .expect("travar a medida");
        let face_de_baixo = face_em(&q, parede_de_baixo, (2000.0, 50.0));
        assert!(!estimados(&q.projeto, q.nivel, &face_de_baixo).largura);
        let face_de_cima = face_em(&q, parede_de_cima, (2000.0, 2950.0));
        assert!(
            !estimados(&q.projeto, q.nivel, &face_de_cima).largura,
            "a parede oposta também é calculada"
        );

        // Com o pé-direito medido no cômodo, ele sai de cinza.
        let com_pe = sala(Some(2700.0));
        let face = face_em(&com_pe, com_pe.paredes[0], (2000.0, 50.0));
        assert!(!estimados(&com_pe.projeto, com_pe.nivel, &face).pe_direito);
    }

    #[test]
    fn texto_que_nao_cabe_sai_com_chamada() {
        // Três trechos de 20 px: o texto "500" (38,4 px de largura) não cabe em nenhum.
        let trecho = |de: f64| CotaDaFace {
            qual: QualCota::Trecho {
                antes: None,
                depois: None,
            },
            de: PontoPlanta::novo(de, 0.0),
            ate: PontoPlanta::novo(de + 20.0, 0.0),
            valor: 500.0,
            estimada: false,
            faixa: 0,
            eixo: false,
        };
        let cotas = [trecho(0.0), trecho(20.0), trecho(40.0)];
        let camera = Camera {
            centro: PontoPlanta::novo(0.0, 0.0),
            px_por_mm: 1.0,
        };
        let tela = Tela {
            largura: 1000.0,
            altura: 1000.0,
        };
        let vista = cotas_na_vista(&cotas, camera, tela);
        assert_eq!(vista.len(), 3, "nenhuma cota some");
        let meia = ct::largura_do_texto_px("500", ct::ALTURA_DO_VALOR_PX) / 2.0;
        // Nível 1, nível 2, e o terceiro volta ao nível 1, empurrado para a direita.
        perto(vista[0].texto.y, vista[2].texto.y, TOL, "níveis 1 e 3");
        perto(vista[1].texto.y - vista[0].texto.y, 18.0, TOL, "nível 2");
        perto(vista[0].texto.x, 510.0, TOL, "primeiro no centro");
        perto(
            vista[2].texto.x,
            510.0 + 2.0 * meia + 6.0,
            TOL,
            "terceiro empurrado",
        );
        for v in &vista {
            let c = v.chamada.expect("chamada");
            perto(c.1.y, v.texto.y - 10.0, TOL, "chamada sobe 10 px");
        }
        // As caixas dos textos não se cruzam.
        let caixa = |v: &CotaNaVista| {
            (
                v.texto.x - meia,
                v.texto.y - 9.0,
                v.texto.x + meia,
                v.texto.y + 9.0,
            )
        };
        for (i, a) in vista.iter().enumerate() {
            for (j, b) in vista.iter().enumerate().skip(i + 1) {
                let (a, b) = (caixa(a), caixa(b));
                let cruza = a.0 < b.2 && b.0 < a.2 && a.1 < b.3 && b.1 < a.3;
                assert!(!cruza, "textos {i} e {j} se sobrepõem");
            }
        }
    }

    /// Exemplo da seção 2 do contrato: janela em 600 e porta em 2800 (a corrente da faixa 0).
    fn exemplo_de_aberturas() -> Vec<AberturaDaFace> {
        vec![
            ab(600.0, 1200.0, 1000.0, 1100.0, TipoAbertura::Janela),
            ab(2800.0, 800.0, 2100.0, 0.0, TipoAbertura::Porta),
        ]
    }

    #[test]
    fn enquadra_o_exemplo() {
        let face = face_com(4000.0, 2700.0, vec![]);
        let tela = Tela {
            largura: 1146.0,
            altura: 546.0,
        };
        let camera = enquadrar_face(&face, 1, tela);
        perto(camera.px_por_mm, 440.0 / 2700.0, 1e-9, "escala");
        let canto = camera.para_tela(PontoPlanta::novo(0.0, 0.0), tela);
        perto(canto.x, 179.07, 0.01, "canto x");
        perto(canto.y, 468.0, 0.01, "canto y");
        let topo = camera.para_tela(PontoPlanta::novo(0.0, 2700.0), tela);
        perto(topo.y, 28.0, 0.01, "topo y");

        // Em pé e com três fileiras (as do exemplo com a janela alta): a parede e as cotas inteiras na
        // tela, e a miniatura sem cruzar a parede. As fileiras vêm das cotas, não de um número escrito.
        let com_alta = || {
            let mut aberturas = exemplo_de_aberturas();
            aberturas.push(ab(2900.0, 600.0, 1000.0, 1100.0, TipoAbertura::Janela));
            aberturas
        };
        for (largura, altura, aberturas, faixas_esperadas) in [
            (788.0, 858.0, vec![], 1),
            (788.0, 858.0, com_alta(), 3),
            (1146.0, 546.0, com_alta(), 3),
        ] {
            let tela = Tela { largura, altura };
            let face = face_com(4000.0, 2700.0, aberturas);
            let cotas = cotas_da_face(&face, NENHUMA);
            let faixas = quantas_faixas(&cotas);
            assert_eq!(faixas, faixas_esperadas, "fileiras em {largura} x {altura}");
            let camera = enquadrar_face(&face, faixas, tela);
            let vista = cotas_na_vista(&cotas, camera, tela);
            let dentro =
                |p: Ponto| p.x >= 0.0 && p.x <= tela.largura && p.y >= 0.0 && p.y <= tela.altura;
            for v in &vista {
                assert!(
                    dentro(v.linha.0) && dentro(v.linha.1),
                    "linha de cota fora da tela"
                );
                assert!(dentro(v.texto), "texto de cota fora da tela");
            }
            let p0 = camera.para_tela(PontoPlanta::novo(0.0, 0.0), tela);
            let p1 = camera.para_tela(PontoPlanta::novo(4000.0, 2700.0), tela);
            let parede = (
                p0.x.min(p1.x),
                p0.y.min(p1.y),
                p0.x.max(p1.x),
                p0.y.max(p1.y),
            );
            assert!(
                parede.0 >= 0.0 && parede.2 <= largura && parede.1 >= 0.0 && parede.3 <= altura
            );
            let (mw, mh) = MINIATURA_PX;
            let mini = (largura - 12.0 - mw, 12.0, largura - 12.0, 12.0 + mh);
            let cruza =
                parede.0 < mini.2 && mini.0 < parede.2 && parede.1 < mini.3 && mini.1 < parede.3;
            assert!(
                !cruza,
                "miniatura cruza a parede em {largura} x {altura}, {faixas} faixas"
            );
        }
    }

    #[test]
    fn ponto_sem_altura_tem_guia() {
        let face = Face {
            pontos: vec![PontoDaFace {
                id: Id::novo(),
                parede: Id::novo(),
                tipo: TipoDePonto::TomadaBaixa,
                fase: Fase::Existente,
                distancia: 1000.0,
                altura: None,
                cano: Vec::new(),
            }],
            ..face_com(4000.0, 2700.0, vec![])
        };
        let camera = Camera {
            centro: PontoPlanta::novo(0.0, 0.0),
            px_por_mm: 1.0,
        };
        let tela = Tela {
            largura: 1000.0,
            altura: 1000.0,
        };
        let pontos = pontos_na_vista(&face, camera, tela);
        assert_eq!(pontos[0].texto, "TB altura?");
        let (piso, teto) = pontos[0].guia.expect("guia sem altura");
        perto(piso.x, pontos[0].centro.x, TOL, "guia no x do ponto");
        perto(
            piso.y,
            camera.para_tela(PontoPlanta::novo(0.0, 0.0), tela).y,
            TOL,
            "guia no piso",
        );
        perto(
            teto.y,
            camera.para_tela(PontoPlanta::novo(0.0, 2700.0), tela).y,
            TOL,
            "guia no teto",
        );
        perto(
            pontos[0].centro.y,
            camera.para_tela(PontoPlanta::novo(0.0, 1350.0), tela).y,
            TOL,
            "meio",
        );

        let ponto_com_altura = PontoDaFace {
            altura: Some(1100.0),
            ..face.pontos[0].clone()
        };
        let com_altura = Face {
            pontos: vec![ponto_com_altura],
            ..face
        };
        let p = &pontos_na_vista(&com_altura, camera, tela)[0];
        assert_eq!(p.texto, "TB h=1100");
        assert!(p.guia.is_none());
        perto(
            p.centro.y,
            camera.para_tela(PontoPlanta::novo(1000.0, 1100.0), tela).y,
            TOL,
            "altura",
        );
    }

    #[test]
    fn parede_solta_mede_pelo_eixo() {
        // Solta de 1500 com porta em 400, larg. 800: os trechos até as pontas e a largura vão pelo eixo.
        let porta = ab(400.0, 800.0, 2100.0, 0.0, TipoAbertura::Porta);
        let pid = porta.id;
        let solta = face_com(1500.0, 2700.0, vec![porta]);
        let cotas = cotas_da_face(&solta, NENHUMA);
        let tela = Tela {
            largura: 1146.0,
            altura: 546.0,
        };
        let camera = enquadrar_face(&solta, quantas_faixas(&cotas), tela);
        let vista = cotas_na_vista(&cotas, camera, tela);
        let texto_de = |qual: QualCota| -> String {
            let i = cotas
                .iter()
                .position(|c| c.qual == qual)
                .expect("cota procurada");
            vista[i].valor.clone()
        };
        let antes_do_porta = QualCota::Trecho {
            antes: None,
            depois: Some(pid),
        };
        let depois_do_porta = QualCota::Trecho {
            antes: Some(pid),
            depois: None,
        };
        assert_eq!(texto_de(antes_do_porta), "400 eixo");
        assert_eq!(texto_de(depois_do_porta), "300 eixo");
        assert_eq!(texto_de(QualCota::Largura), "1500 eixo");
        assert_eq!(texto_de(QualCota::LarguraDaAbertura(pid)), "800");
        for c in &cotas {
            // Largura, e trecho que chega a uma ponta (antes ou depois None), vão pelo eixo.
            let esperado = match c.qual {
                QualCota::Largura => true,
                QualCota::Trecho { antes, depois } => antes.is_none() || depois.is_none(),
                _ => false,
            };
            assert_eq!(c.eixo, esperado, "{:?}", c.qual);
            if c.eixo {
                assert!(c.estimada, "cota de eixo é sempre estimada: {:?}", c.qual);
            }
        }
        assert!(!achar(&cotas, QualCota::LarguraDaAbertura(pid)).eixo);
        // Solta: largura estimada mesmo sem marca nenhuma.
        assert!(achar(&cotas, QualCota::Largura).estimada);
        // Aresta (sala): nenhuma cota vai pelo eixo.
        let aresta = Face {
            alvo: AlvoDaFace::Aresta {
                esquerdo: PontoPlanta::novo(0.0, 0.0),
                direito: PontoPlanta::novo(1500.0, 0.0),
            },
            ..face_com(
                1500.0,
                2700.0,
                vec![ab(400.0, 800.0, 2100.0, 0.0, TipoAbertura::Porta)],
            )
        };
        assert!(cotas_da_face(&aresta, NENHUMA).iter().all(|c| !c.eixo));
    }

    #[test]
    fn titulos() {
        let parede_de = |q: &Quadro| q.paredes[0];
        // Cômodo com nome.
        let com_nome = sala(None);
        let com_nome_nome = {
            // `sala` põe o nome "Sala": o título sai com ele.
            titulo_da_face(
                &com_nome.projeto,
                &face_em(&com_nome, parede_de(&com_nome), (2000.0, 50.0)),
            )
        };
        assert_eq!(com_nome_nome, "Vista de dentro: Sala");

        // Cômodo com o nome vazio.
        let vazio = montar(
            &[
                (
                    PontoPlanta::novo(-75.0, -75.0),
                    PontoPlanta::novo(4075.0, -75.0),
                ),
                (
                    PontoPlanta::novo(4075.0, -75.0),
                    PontoPlanta::novo(4075.0, 3075.0),
                ),
                (
                    PontoPlanta::novo(4075.0, 3075.0),
                    PontoPlanta::novo(-75.0, 3075.0),
                ),
                (
                    PontoPlanta::novo(-75.0, 3075.0),
                    PontoPlanta::novo(-75.0, -75.0),
                ),
            ],
            "",
            None,
        );
        let face_v = face_em(&vazio, vazio.paredes[0], (2000.0, 50.0));
        assert_eq!(
            titulo_da_face(&vazio.projeto, &face_v),
            "Vista de dentro: cômodo sem nome"
        );

        // Espaço sem cômodo: o nome do ambiente da primeira parede da face (o de `montar` é "Ambiente").
        let mut sem_comodo = face_em(&vazio, vazio.paredes[0], (2000.0, 50.0));
        sem_comodo.comodo = None;
        assert_eq!(
            titulo_da_face(&vazio.projeto, &sem_comodo),
            "Vista de dentro: Ambiente"
        );

        // Espaço sem cômodo e ambiente sem nome.
        let ambiente = vazio
            .projeto
            .paredes()
            .obter(vazio.paredes[0])
            .expect("parede de teste")
            .ambiente;
        let mut projeto_sem_nome = vazio.projeto.clone();
        projeto_sem_nome
            .transacao("tirar o nome do ambiente", |tx| {
                tx.alterar(ambiente, |a| a.nome = String::new())?;
                Ok(())
            })
            .expect("ambiente sem nome");
        assert_eq!(
            titulo_da_face(&projeto_sem_nome, &sem_comodo),
            "Vista de dentro: cômodo sem nome"
        );

        // Parede solta.
        let solta = face_com(4000.0, 2700.0, vec![]);
        assert_eq!(titulo_da_face(&vazio.projeto, &solta), "Parede solta");
    }

    #[test]
    fn seta_aponta_para_a_parede() {
        let q = cozinha_e_corredor();
        let comum = q.paredes[4];
        let coz = face_em(&q, comum, (2000.0, 50.0));
        let corr = face_em(&q, comum, (2000.0, -100.0));
        let m_coz = miniatura(&q.projeto, Some(q.nivel), &coz.alvo).expect("miniatura da cozinha");
        let m_corr =
            miniatura(&q.projeto, Some(q.nivel), &corr.alvo).expect("miniatura do corredor");
        // Volta a seta do SVG para o mundo (y = −y do SVG).
        let no_mundo = |p: Ponto| (p.x, -p.y);
        let (ic, fc) = (no_mundo(m_coz.seta.0), no_mundo(m_coz.seta.1));
        let (ir, fr) = (no_mundo(m_corr.seta.0), no_mundo(m_corr.seta.1));
        // Cada início cai dentro do cômodo de que a seta sai (o corredor tem 1200 mm de vão).
        let contorno_de = |ponto: (f64, f64)| -> Vec<PontoPlanta> {
            q.projeto
                .comodos()
                .iter()
                .map(|(_, c)| c)
                .find(|c| {
                    modelo::ponto_no_poligono(PontoPlanta::novo(ponto.0, ponto.1), &c.contorno)
                })
                .expect("cômodo do ponto de teste")
                .contorno
                .clone()
        };
        let na_cozinha = contorno_de((2000.0, 1500.0));
        let no_corredor = contorno_de((2000.0, -800.0));
        let dentro = |ponto: (f64, f64), contorno: &[PontoPlanta]| {
            modelo::ponto_no_poligono(PontoPlanta::novo(ponto.0, ponto.1), contorno)
        };
        assert!(
            dentro(ic, &na_cozinha),
            "início da seta da cozinha dentro da cozinha"
        );
        assert!(
            dentro(ir, &no_corredor),
            "início da seta do corredor dentro do corredor"
        );
        assert!(
            !dentro(ic, &no_corredor),
            "a seta da cozinha não começa no corredor"
        );
        // Setas opostas.
        let (vc, vr) = ((fc.0 - ic.0, fc.1 - ic.1), (fr.0 - ir.0, fr.1 - ir.1));
        assert!(vc.0 * vr.0 + vc.1 * vr.1 < 0.0, "setas opostas");
        // Cantos iguais: sem miniatura.
        let degenerada = Face {
            alvo: AlvoDaFace::Aresta {
                esquerdo: PontoPlanta::novo(10.0, 10.0),
                direito: PontoPlanta::novo(10.0, 10.0),
            },
            ..face_com(0.0, 2700.0, vec![])
        };
        assert!(miniatura(&q.projeto, Some(q.nivel), &degenerada.alvo).is_none());
    }

    /// Parede sem nível segue o nível do ambiente, e este segue o mais baixo do projeto (ou não há
    /// nível). Com (a) projeto sem nível e (b) projeto com nível e ambiente `nivel: None`, a seta
    /// do corredor (x de 0 a 4000, y de −1350 a −150) começa dentro dele, como a folha mostra.
    #[test]
    fn seta_do_corredor_com_parede_sem_nivel() {
        for com_nivel in [false, true] {
            let q = montar_em(
                &trechos_cozinha_e_corredor(),
                "Cômodo",
                None,
                com_nivel,
                false,
            );
            let nivel_da_vista = com_nivel.then_some(q.nivel);
            let alvo = face_no_toque(
                &q.projeto,
                q.nivel,
                q.paredes[4],
                PontoPlanta::novo(2000.0, -100.0),
            )
            .expect("alvo do corredor");
            let m = miniatura(&q.projeto, nivel_da_vista, &alvo).expect("miniatura do corredor");
            // Volta a seta do SVG para o mundo (y = −y do SVG).
            let (x, y) = (m.seta.0.x, -m.seta.0.y);
            assert!(
                (0.0..=4000.0).contains(&x) && (-1350.0..=-150.0).contains(&y),
                "com_nivel = {com_nivel}: início da seta em ({x:.1}, {y:.1}) fora do corredor"
            );
        }
    }

    /// O `url` de um `desenho_da_face` decodificado para o SVG.
    fn svg_da_url(url: &str) -> String {
        let corpo = url
            .strip_prefix("data:image/svg+xml;charset=utf-8,")
            .expect("url de svg");
        let bytes = corpo.as_bytes();
        let mut saida = Vec::new();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'%' {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).expect("hex");
                saida.push(u8::from_str_radix(hex, 16).expect("byte"));
                i += 3;
            } else {
                saida.push(bytes[i]);
                i += 1;
            }
        }
        String::from_utf8(saida).expect("svg em utf-8")
    }

    /// Valores de `atributo="..."` dentro de `texto`.
    fn valores(texto: &str, atributo: &str) -> Vec<f64> {
        let marca = format!("{atributo}=\"");
        texto
            .split(marca.as_str())
            .skip(1)
            .filter_map(|r| r.split('"').next()?.parse::<f64>().ok())
            .collect()
    }

    /// Coordenadas X, em mm da face, das linhas dos grupos de abertura (opacidade 1).
    fn xs_das_aberturas(svg: &str) -> Vec<f64> {
        let mut xs = Vec::new();
        for pedaco in svg.split("<svg x=\"").skip(1) {
            // O trecho começa com o valor de `x`; o `viewBox` tem quatro números, e o primeiro é `x0 − dx`.
            let x_svg: f64 = pedaco
                .split('"')
                .next()
                .expect("x")
                .parse()
                .expect("x numérico");
            let caixa = pedaco
                .split("viewBox=\"")
                .nth(1)
                .and_then(|r| r.split('"').next())
                .expect("viewBox");
            let vx: f64 = caixa
                .split_whitespace()
                .next()
                .expect("vx")
                .parse()
                .expect("vx numérico");
            let deslocamento = x_svg - vx;
            let Some(inicio) = pedaco.find("<g opacity=\"1\">") else {
                continue;
            };
            let grupo = &pedaco[inicio..];
            let grupo = &grupo[..grupo.find("</g>").unwrap_or(grupo.len())];
            for x in valores(grupo, "x1").into_iter().chain(valores(grupo, "x2")) {
                xs.push(x + deslocamento);
            }
        }
        xs
    }

    #[test]
    fn espelho_do_desenho() {
        let q = cozinha_e_corredor();
        let comum = q.paredes[4];
        let mut com_porta = q.projeto;
        com_porta
            .transacao("porta", |tx| {
                Ok(tx.inserir(Abertura {
                    parede: comum,
                    tipo: TipoAbertura::Porta,
                    posicao: 475.0,
                    largura: 800.0,
                    altura: 2100.0,
                    peitoril: 0.0,
                    sentido: None,
                    detalhe: None,
                    fase: Fase::Existente,
                    etiquetas: vec![],
                }))
            })
            .expect("porta de teste");
        let q = Quadro {
            projeto: com_porta,
            ..q
        };
        let coz = face_em(&q, comum, (2000.0, 50.0));
        let corr = face_em(&q, comum, (2000.0, -100.0));
        let svg_coz = svg_da_url(&desenho_da_face(&q.projeto, &coz).url);
        let svg_corr = svg_da_url(&desenho_da_face(&q.projeto, &corr).url);
        let (xs_c, xs_r) = (xs_das_aberturas(&svg_coz), xs_das_aberturas(&svg_corr));
        assert!(
            !xs_c.is_empty() && !xs_r.is_empty(),
            "a porta aparece nos dois lados"
        );
        let ext = |xs: &[f64]| {
            (
                xs.iter().copied().fold(f64::INFINITY, f64::min),
                xs.iter().copied().fold(f64::NEG_INFINITY, f64::max),
            )
        };
        let (a, b) = ext(&xs_c);
        assert!(
            (a - 2800.0).abs() <= 0.5 && (b - 3600.0).abs() <= 0.5,
            "cozinha: {a} a {b}"
        );
        let (a, b) = ext(&xs_r);
        assert!(
            (a - 400.0).abs() <= 0.5 && (b - 1200.0).abs() <= 0.5,
            "corredor: {a} a {b}"
        );
    }

    #[test]
    fn desenho_so_da_face() {
        // Um ponto na cozinha e outro no corredor: a face de cada um traz o ponto, mas o desenho não.
        let mut q = cozinha_e_corredor();
        let comum = q.paredes[4];
        for lado_referencia in [true, false] {
            let ponto = modelo::Ponto {
                tipo: TipoDePonto::TomadaBaixa,
                apoio: modelo::ApoioDoPonto::Parede {
                    parede: comum,
                    posicao: 1500.0,
                    lado_referencia,
                },
                altura: Some(1100.0),
                cano: Vec::new(),
                potencia_w: None,
                comandos: Vec::new(),
                circuito: None,
                observacao: String::new(),
                fase: Fase::Existente,
                etiquetas: vec![],
            };
            q.projeto
                .transacao("ponto", |tx| Ok(tx.inserir(ponto)))
                .expect("ponto de teste");
        }
        // Dos dois lados da parede: nenhum texto no desenho (rótulo do ponto do outro cômodo, nome do móvel).
        for toque in [(2000.0, 50.0), (2000.0, -100.0)] {
            let face_do_lado = face_em(&q, comum, toque);
            assert!(!face_do_lado.pontos.is_empty(), "a face tem o ponto");
            let svg = svg_da_url(&desenho_da_face(&q.projeto, &face_do_lado).url);
            assert!(!svg.contains("<text"), "sem texto no desenho");
            assert!(!svg.contains("#1d1d1b\" stroke-width=\"8\""), "sem teto");
            assert!(svg.contains("<path d=\"M "), "contorno da parede");
            assert!(svg.contains("stroke-width=\"20\""), "piso");
        }

        // Móvel encostado: a obra de exemplo tem móveis, mas nenhum encostado em parede. Na memória do
        // teste, o primeiro é encostado a cada parede, e o lado dela tem o grupo de móveis (opacidade 0,5).
        let bytes = include_bytes!("../testes/dados/obra-com-moveis.axarq");
        let relogio = crate::relogio::RelogioFixo { ms: 1_000.0 };
        let mut aberto = crate::abrir::abrir_bytes(bytes, std::sync::Arc::new(relogio))
            .expect("a obra de exemplo abre");
        let movel = aberto
            .projeto
            .moveis()
            .iter()
            .map(|(id, _)| id)
            .next()
            .expect("a obra tem móvel");
        let paredes: Vec<Id<Parede>> = aberto.projeto.paredes().iter().map(|(id, _)| id).collect();
        let mut com_movel = false;
        for parede in paredes {
            aberto
                .projeto
                .transacao("encostar", |tx| {
                    tx.alterar(movel, |m| m.encostado_em = Some(parede))?;
                    Ok(())
                })
                .expect("encostar o móvel de teste");
            let projeto = &aberto.projeto;
            let nivel = ct::nivel_da_parede_na_folha(projeto, parede).unwrap_or_else(Id::novo);
            let Some(pa) = projeto.paredes().obter(parede) else {
                continue;
            };
            let (dx, dy) = (pa.fim.x - pa.inicio.x, pa.fim.y - pa.inicio.y);
            let comprimento = dx.hypot(dy);
            if comprimento <= 0.0 {
                continue;
            }
            let meio = PontoPlanta::novo(
                (pa.inicio.x + pa.fim.x) / 2.0,
                (pa.inicio.y + pa.fim.y) / 2.0,
            );
            // 100 mm para cada lado da parede, na normal.
            let normal = (-dy / comprimento * 100.0, dx / comprimento * 100.0);
            for sinal in [1.0, -1.0] {
                let toque = PontoPlanta::novo(meio.x + sinal * normal.0, meio.y + sinal * normal.1);
                let Some(alvo) = face_no_toque(projeto, nivel, parede, toque) else {
                    continue;
                };
                let Ok(f) = face(projeto, nivel, &alvo) else {
                    continue;
                };
                let svg = svg_da_url(&desenho_da_face(projeto, &f).url);
                com_movel |= svg.contains("<g opacity=\"0.5\">");
            }
        }
        assert!(
            com_movel,
            "um lado de parede da obra com móvel encostado tem o grupo de móveis"
        );
    }

    #[test]
    fn silhueta_da_parede() {
        let parede = |x0: f64, x1: f64, altura: f64| ParedeDaFace {
            parede: Id::novo(),
            x0,
            x1,
            altura,
            comprimento: x1 - x0,
            origem: x0,
            crescente: true,
            referencia: true,
        };
        let com = |paredes: Vec<ParedeDaFace>| Face {
            paredes,
            ..face_com(4000.0, 2700.0, vec![])
        };
        // Uma parede: quatro vértices.
        assert_eq!(
            silhueta(&com(vec![parede(0.0, 1000.0, 2700.0)])),
            vec![(0.0, 0.0), (0.0, 2700.0), (1000.0, 2700.0), (1000.0, 0.0)]
        );
        // Duas da mesma altura, juntas: a junta não ganha vértice.
        let mesmas = com(vec![
            parede(0.0, 1000.0, 2700.0),
            parede(1000.0, 2000.0, 2700.0),
        ]);
        assert_eq!(silhueta(&mesmas).len(), 4);
        // Alturas diferentes, juntas: a junta sobe ou desce em um vértice a mais.
        let degrau = com(vec![
            parede(0.0, 1000.0, 2700.0),
            parede(1000.0, 2000.0, 1100.0),
        ]);
        assert_eq!(silhueta(&degrau).len(), 6);
        // Com espaço de 500 entre as duas, desce ao piso e sobe de novo.
        let vao = com(vec![
            parede(0.0, 1000.0, 2700.0),
            parede(1500.0, 2500.0, 1100.0),
        ]);
        assert_eq!(
            silhueta(&vao),
            vec![
                (0.0, 0.0),
                (0.0, 2700.0),
                (1000.0, 2700.0),
                (1000.0, 0.0),
                (1500.0, 0.0),
                (1500.0, 1100.0),
                (2500.0, 1100.0),
                (2500.0, 0.0),
            ]
        );
        // Uma parede por cima da outra (x1 não passa do fim da anterior): ela é pulada, e o contorno não
        // volta para trás (adendo da P2a-1).
        let por_cima = com(vec![
            parede(0.0, 4000.0, 2700.0),
            parede(1000.0, 3000.0, 2700.0),
        ]);
        assert_eq!(
            silhueta(&por_cima),
            vec![(0.0, 0.0), (0.0, 2700.0), (4000.0, 2700.0), (4000.0, 0.0)]
        );
        // Depois da pulada, a parede seguinte que passa do fim guardado sobe a partir dele.
        let depois = com(vec![
            parede(0.0, 4000.0, 2700.0),
            parede(1000.0, 3000.0, 1100.0),
            parede(4000.0, 5000.0, 1100.0),
        ]);
        assert_eq!(
            silhueta(&depois),
            vec![
                (0.0, 0.0),
                (0.0, 2700.0),
                (4000.0, 2700.0),
                (4000.0, 1100.0),
                (5000.0, 1100.0),
                (5000.0, 0.0),
            ]
        );
    }
}

#[cfg(test)]
mod zona_do_toque {
    use super::*;
    use croqui_movel::{ContornoDeDentro, LevaJunto, PecasNaFace};

    fn movel(id: Id<Movel>, distancia: f64, largura: f64, base: f64, altura: f64) -> MovelDaFace {
        MovelDaFace {
            movel: id,
            nome: String::new(),
            distancia,
            largura,
            base,
            altura,
            profundidade: 560.0,
            afastamento: 0.0,
            no_piso: true,
            muda_de_lugar: true,
            muda_de_medida: true,
        }
    }

    fn peca(peca: IdDaPeca, x: (f64, f64), z: (f64, f64), livre: f64) -> PecaDoMovel {
        PecaDoMovel {
            peca,
            x0: x.0,
            x1: x.1,
            z0: z.0,
            z1: z.1,
            livre,
            leva: LevaJunto::default(),
            cabe: true,
        }
    }

    fn divisoria(x: (f64, f64), z: (f64, f64), livre: f64) -> PecaDoMovel {
        peca(IdDaPeca::Divisoria { vao: 1 }, x, z, livre)
    }

    fn prateleira(no: u32, z: (f64, f64)) -> PecaDoMovel {
        peca(IdDaPeca::Prateleira { no }, (0.0, 800.0), z, z.0)
    }

    fn cena(px_por_mm: f64) -> (Camera, Tela) {
        (
            Camera {
                centro: PontoPlanta::novo(400.0, 350.0),
                px_por_mm,
            },
            Tela {
                largura: 2000.0,
                altura: 1000.0,
            },
        )
    }

    fn toque_em(x: f64, z: f64, (camera, tela): (Camera, Tela)) -> Ponto {
        camera.para_tela(PontoPlanta::novo(x, z), tela)
    }

    fn sob(
        pecas: &[PecaNaParede],
        movel: Id<Movel>,
        x: f64,
        z: f64,
        camera_tela: (Camera, Tela),
    ) -> Option<IdDaPeca> {
        let (camera, tela) = camera_tela;
        peca_sob_toque(pecas, movel, camera, tela, toque_em(x, z, camera_tela))
    }

    /// A caixa do móvel não entra nas peças nem nas zonas de toque: com e sem ela, sai igual. A caixa é a
    /// inteira (laterais de 0 a 18 e de 782 a 800, base, tampo), com uma divisória e uma prateleira.
    #[test]
    fn caixa_nao_muda_as_pecas_nem_as_zonas() {
        let m = Id::<Movel>::novo();
        let sem = PecasNaFace {
            movel: movel(m, 0.0, 800.0, 0.0, 700.0),
            pecas: vec![
                divisoria((391.0, 409.0), (0.0, 700.0), 373.0),
                prateleira(7, (300.0, 318.0)),
            ],
            outras: vec![],
            caixa: Vec::new(),
        };
        let mut com = sem.clone();
        let chapa = |x0, x1, z0, z1, de_frente| cm::ChapaDaCaixa {
            contorno: ContornoDeDentro { x0, x1, z0, z1 },
            de_frente,
        };
        com.caixa = vec![
            chapa(0.0, 18.0, 0.0, 700.0, false),
            chapa(782.0, 800.0, 0.0, 700.0, false),
            chapa(18.0, 782.0, 0.0, 18.0, false),
            chapa(18.0, 782.0, 682.0, 700.0, false),
        ];
        let a = dentro_dos_moveis(vec![sem]);
        let b = dentro_dos_moveis(vec![com]);
        assert_eq!(a.pecas, b.pecas);
        assert!(a.caixa.is_empty());
        assert_eq!(b.caixa.len(), 4);
    }

    #[test]
    fn divisoria_sem_outra_peca_tem_a_zona_de_um_quarto_do_espaco() {
        let m = Id::<Movel>::novo();
        let p = dentro_dos_moveis(vec![PecasNaFace {
            movel: movel(m, 0.0, 800.0, 0.0, 700.0),
            pecas: vec![divisoria((391.0, 409.0), (0.0, 700.0), 373.0)],
            caixa: Vec::new(),
            outras: vec![],
        }]);
        assert_eq!(p.pecas.len(), 1);
        let z = p.pecas[0].zona;
        assert!((z[0] - 297.75).abs() < 1e-6, "x0 {}", z[0]);
        assert!((z[1] - 506.75).abs() < 1e-6, "x1 {}", z[1]);
        assert_eq!((z[2], z[3]), (0.0, 700.0));
    }

    #[test]
    fn divisoria_a_02_px_por_mm_limita_a_folga_pela_tela() {
        let m = Id::<Movel>::novo();
        let p = dentro_dos_moveis(vec![PecasNaFace {
            movel: movel(m, 0.0, 800.0, 0.0, 700.0),
            pecas: vec![divisoria((391.0, 409.0), (0.0, 700.0), 373.0)],
            caixa: Vec::new(),
            outras: vec![],
        }]);
        let c = cena(0.2);
        // (44 − 3,6) / 2 / 0,2 = 101 mm: vale a zona (93,25 à esquerda, 97,75 à direita).
        assert_eq!(sob(&p.pecas, m, 297.0, 350.0, c), None);
        assert!(sob(&p.pecas, m, 298.0, 350.0, c).is_some());
        assert!(sob(&p.pecas, m, 506.0, 350.0, c).is_some());
        assert_eq!(sob(&p.pecas, m, 507.0, 350.0, c), None);
    }

    #[test]
    fn divisoria_a_1_px_por_mm_tem_13_mm_de_cada_lado() {
        let m = Id::<Movel>::novo();
        let p = dentro_dos_moveis(vec![PecasNaFace {
            movel: movel(m, 0.0, 800.0, 0.0, 700.0),
            pecas: vec![divisoria((391.0, 409.0), (0.0, 700.0), 373.0)],
            caixa: Vec::new(),
            outras: vec![],
        }]);
        let c = cena(1.0);
        assert_eq!(sob(&p.pecas, m, 377.0, 350.0, c), None);
        assert!(sob(&p.pecas, m, 379.0, 350.0, c).is_some());
        assert!(sob(&p.pecas, m, 421.0, 350.0, c).is_some());
        assert_eq!(sob(&p.pecas, m, 423.0, 350.0, c), None);
    }

    #[test]
    fn com_prateleiras_a_cada_200_mm_o_meio_do_vao_nunca_e_de_peca() {
        let m = Id::<Movel>::novo();
        let p = dentro_dos_moveis(vec![PecasNaFace {
            movel: movel(m, 0.0, 800.0, 0.0, 800.0),
            pecas: vec![
                prateleira(1, (200.0, 218.0)),
                prateleira(2, (400.0, 418.0)),
                prateleira(3, (600.0, 618.0)),
            ],
            caixa: Vec::new(),
            outras: vec![],
        }]);
        for camera in [cena(0.05), cena(0.2), cena(1.0)] {
            for meio in [100.0, 309.0, 509.0, 709.0] {
                assert_eq!(sob(&p.pecas, m, 400.0, meio, camera), None, "meio {meio}");
            }
        }
    }

    #[test]
    fn toque_em_movel_vizinho_nao_pega_peca_do_outro() {
        let a = Id::<Movel>::novo();
        let b = Id::<Movel>::novo();
        let p = dentro_dos_moveis(vec![
            PecasNaFace {
                movel: movel(a, 0.0, 800.0, 0.0, 700.0),
                pecas: vec![divisoria((391.0, 409.0), (0.0, 700.0), 373.0)],
                caixa: Vec::new(),
                outras: vec![],
            },
            PecasNaFace {
                movel: movel(b, 800.0, 800.0, 0.0, 700.0),
                pecas: vec![divisoria((1191.0, 1209.0), (0.0, 700.0), 373.0)],
                caixa: Vec::new(),
                outras: vec![],
            },
        ]);
        let c = cena(1.0);
        assert!(sob(&p.pecas, a, 400.0, 350.0, c).is_some());
        assert_eq!(sob(&p.pecas, b, 400.0, 350.0, c), None);
    }

    /// A zona da peça `chave` da vista (ela tem que estar lá).
    fn zona_de(p: &DentroDosMoveis, chave: IdDaPeca) -> [f64; 4] {
        p.pecas
            .iter()
            .find(|n| n.peca.peca == chave)
            .expect("peça na vista")
            .zona
    }

    /// Móvel 0..800 × 0..700 com a divisória de vão 1 (x 391..409, livre 373) e uma prateleira fixa de nó 1 ao
    /// lado (x 409..782, z 300..318, livre 300). O regulável de `outras` (x 19..390, z 300..318) é prateleira
    /// pelo formato (mais largo que alto), mas não é vizinha da divisória.
    fn divisoria_e_prateleira_ao_lado() -> (Id<Movel>, DentroDosMoveis) {
        let m = Id::<Movel>::novo();
        let p = dentro_dos_moveis(vec![PecasNaFace {
            movel: movel(m, 0.0, 800.0, 0.0, 700.0),
            pecas: vec![
                divisoria((391.0, 409.0), (0.0, 700.0), 373.0),
                peca(
                    IdDaPeca::Prateleira { no: 1 },
                    (409.0, 782.0),
                    (300.0, 318.0),
                    300.0,
                ),
            ],
            caixa: Vec::new(),
            outras: vec![ContornoDeDentro {
                x0: 19.0,
                x1: 390.0,
                z0: 300.0,
                z1: 318.0,
            }],
        }]);
        (m, p)
    }

    #[test]
    fn divisoria_com_prateleira_ao_lado_segue_com_a_zona_do_vao() {
        // A prateleira encosta na divisória e não é vizinha dela: a zona segue 391 − 373/4 = 297,75 e
        // 409 + (800 − 409)/4 = 506,75.
        let (m, p) = divisoria_e_prateleira_ao_lado();
        let z = zona_de(&p, IdDaPeca::Divisoria { vao: 1 });
        assert!((z[0] - 297.75).abs() < 1e-6, "x0 {}", z[0]);
        assert!((z[1] - 506.75).abs() < 1e-6, "x1 {}", z[1]);
        let c = cena(0.2);
        assert_eq!(
            sob(&p.pecas, m, 350.0, 500.0, c),
            Some(IdDaPeca::Divisoria { vao: 1 })
        );
        assert_eq!(
            sob(&p.pecas, m, 600.0, 309.0, c),
            Some(IdDaPeca::Prateleira { no: 1 })
        );
        // A chapa mais perto ganha: (410, 309) está 1 mm fora da divisória e dentro da prateleira.
        assert_eq!(
            sob(&p.pecas, m, 410.0, 309.0, c),
            Some(IdDaPeca::Prateleira { no: 1 })
        );
        // Fora das duas zonas: a prateleira vai até z 413,5 e a divisória até x 506,75.
        assert_eq!(sob(&p.pecas, m, 600.0, 550.0, c), None);
    }

    #[test]
    fn prateleira_com_divisoria_ao_lado_tem_a_zona_do_vao_em_z() {
        // Embaixo: livre 300 → 300 − 300/4 = 225. Em cima: (700 − 318)/4 = 95,5 → 318 + 95,5 = 413,5.
        let (_, p) = divisoria_e_prateleira_ao_lado();
        let z = zona_de(&p, IdDaPeca::Prateleira { no: 1 });
        assert!((z[2] - 225.0).abs() < 1e-6, "z0 {}", z[2]);
        assert!((z[3] - 413.5).abs() < 1e-6, "z1 {}", z[3]);
    }

    #[test]
    fn contorno_em_pe_nao_e_vizinho_de_prateleira() {
        // Contorno em pé (x 391..409, z 0..300) encosta por baixo na prateleira, mas é mais alto que largo: não é
        // vizinho de prateleira. Embaixo o espaço vai até o piso: livre 300 → 300 − 300/4 = 225. Em cima:
        // (700 − 318)/4 = 95,5 → 318 + 95,5 = 413,5.
        let m = Id::<Movel>::novo();
        let p = dentro_dos_moveis(vec![PecasNaFace {
            movel: movel(m, 0.0, 800.0, 0.0, 700.0),
            pecas: vec![prateleira(1, (300.0, 318.0))],
            caixa: Vec::new(),
            outras: vec![ContornoDeDentro {
                x0: 391.0,
                x1: 409.0,
                z0: 0.0,
                z1: 300.0,
            }],
        }]);
        let z = zona_de(&p, IdDaPeca::Prateleira { no: 1 });
        assert!((z[2] - 225.0).abs() < 1e-6, "z0 {}", z[2]);
        assert!((z[3] - 413.5).abs() < 1e-6, "z1 {}", z[3]);
    }

    #[test]
    fn divisoria_com_divisoria_paralela_do_outro_lado_usa_um_quarto_do_vao() {
        // Vizinha em x 600..618: a zona direita vai até 409 + (600 − 409)/4 = 456,75.
        let m = Id::<Movel>::novo();
        let p = dentro_dos_moveis(vec![PecasNaFace {
            movel: movel(m, 0.0, 800.0, 0.0, 700.0),
            pecas: vec![
                divisoria((391.0, 409.0), (0.0, 700.0), 373.0),
                peca(
                    IdDaPeca::Divisoria { vao: 2 },
                    (600.0, 618.0),
                    (0.0, 700.0),
                    191.0,
                ),
            ],
            caixa: Vec::new(),
            outras: vec![],
        }]);
        let z = zona_de(&p, IdDaPeca::Divisoria { vao: 1 });
        assert!((z[1] - 456.75).abs() < 1e-6, "x1 {}", z[1]);
    }

    #[test]
    fn contorno_em_pe_de_outras_e_vizinho_de_divisoria() {
        // Contorno em pé (z 0..700, mais alto que largo) em x 600..618: a mesma conta de 456,75.
        let m = Id::<Movel>::novo();
        let p = dentro_dos_moveis(vec![PecasNaFace {
            movel: movel(m, 0.0, 800.0, 0.0, 700.0),
            pecas: vec![divisoria((391.0, 409.0), (0.0, 700.0), 373.0)],
            caixa: Vec::new(),
            outras: vec![ContornoDeDentro {
                x0: 600.0,
                x1: 618.0,
                z0: 0.0,
                z1: 700.0,
            }],
        }]);
        let z = zona_de(&p, IdDaPeca::Divisoria { vao: 1 });
        assert!((z[1] - 456.75).abs() < 1e-6, "x1 {}", z[1]);
    }

    #[test]
    fn divisoria_que_nao_cabe_nao_e_vizinha() {
        // Sem chapa (`cabe: false`) em x 409..427, ela não estreita a zona: segue 409 + 391/4 = 506,75.
        let m = Id::<Movel>::novo();
        // A chave é de outro vão (2): a helper `divisoria` põe vão 1, que é o da divisória testada.
        let mut sem_chapa = peca(
            IdDaPeca::Divisoria { vao: 2 },
            (409.0, 427.0),
            (0.0, 700.0),
            0.0,
        );
        sem_chapa.cabe = false;
        let p = dentro_dos_moveis(vec![PecasNaFace {
            movel: movel(m, 0.0, 800.0, 0.0, 700.0),
            pecas: vec![divisoria((391.0, 409.0), (0.0, 700.0), 373.0), sem_chapa],
            caixa: Vec::new(),
            outras: vec![],
        }]);
        let z = zona_de(&p, IdDaPeca::Divisoria { vao: 1 });
        assert!((z[1] - 506.75).abs() < 1e-6, "x1 {}", z[1]);
    }

    #[test]
    fn encosto_com_sobra_de_conta_nao_da_zona_negativa() {
        // Vizinha paralela que termina em x 391,0000001: o espaço esquerdo é zero, não negativo.
        let m = Id::<Movel>::novo();
        let p = dentro_dos_moveis(vec![PecasNaFace {
            movel: movel(m, 0.0, 800.0, 0.0, 700.0),
            pecas: vec![
                peca(
                    IdDaPeca::Divisoria { vao: 2 },
                    (373.0, 391.0000001),
                    (0.0, 700.0),
                    0.0,
                ),
                divisoria((391.0, 409.0), (0.0, 700.0), 373.0),
            ],
            caixa: Vec::new(),
            outras: vec![],
        }]);
        let z = zona_de(&p, IdDaPeca::Divisoria { vao: 1 });
        assert!((z[0] - 391.0).abs() < 1e-6, "x0 {}", z[0]);
        assert!((z[1] - 506.75).abs() < 1e-6, "x1 {}", z[1]);
    }
}
