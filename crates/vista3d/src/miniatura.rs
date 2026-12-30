//! Miniatura de um objeto importado: a vista 3D desenhada fora da tela, no modo Realista (com a textura
//! de cor), em três quartos de frente, com o objeto inteiro e 8% de margem em cada lado. O céu é o padrão do
//! Realista (a cor do objeto é a que o programa mostra); o fundo é a cor da paleta, posto pela máscara do
//! objeto. A imagem sai em [`LADO_DE_DESENHO_PX`] e é reduzida a [`LADO_MINIATURA_PX`] com média de área (sem
//! serrilhado nem pixel solto).
//! O enquadramento é pela projeção dos vértices (não pela caixa), então a peça ocupa o quadro de verdade.
//!
//! É o renderizador do próprio programa, sem janela. A curadoria de objetos (`preparar-objeto`) e, depois, o
//! app (PR 2b e PR 9) usam estas mesmas funções; nenhuma depende da curadoria. Depende da GPU: a imagem não
//! sai igual byte a byte em outra placa (o GLB sai; a miniatura, não).

use std::sync::Arc;

use importador::Cena as CenaImportada;
use modelo::Projecao;

use crate::camera::CameraVista;
use crate::cena::cena_vista_de_importada;
use crate::gpu::{ImagemCor, ModoVista, OpcoesDesenho, Renderizador};
use crate::maquete::FUNDO_MAQUETE;
use crate::matematica::{Caixa3, V3, cruz, dot, escalar, normalizar, somar};
use crate::realista::OpcoesRealista;

/// Lado da miniatura, em pixels (quadrada).
pub const LADO_MINIATURA_PX: u32 = 256;
/// Lado em que a miniatura é desenhada antes de reduzir (4x a final, com média de área).
pub const LADO_DE_DESENHO_PX: u32 = 1024;
/// Margem em cada lado, como fração do quadro: o objeto ocupa 84% do lado.
pub const MARGEM_MINIATURA: f64 = 0.08;

/// Por que a miniatura não saiu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErroMiniatura {
    /// O modelo não tem triângulo, então não há o que enquadrar.
    SemGeometria,
    /// O renderizador não devolveu a imagem (a GPU não respondeu ao desenho).
    SemImagem,
    /// A imagem não virou JPEG.
    Jpeg(String),
}

impl std::fmt::Display for ErroMiniatura {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SemGeometria => write!(f, "o modelo não tem triângulo para a miniatura"),
            Self::SemImagem => write!(f, "a GPU não devolveu a imagem da miniatura"),
            Self::Jpeg(motivo) => write!(f, "a miniatura não virou JPEG ({motivo})"),
        }
    }
}

impl std::error::Error for ErroMiniatura {}

/// Câmera de três quartos de frente (a mesma direção da isométrica do programa) que enquadra os `pontos`
/// com [`MARGEM_MINIATURA`] em cada lado. Enquadra pela projeção dos vértices, não pela caixa: a caixa
/// inflaria a peça (uma luminária ocupava 60% da altura, não 84%). Ortogonal, como a isométrica.
pub fn camera_de_tres_quartos(pontos: &[V3]) -> CameraVista {
    let caixa = Caixa3::de_pontos(pontos.iter().copied());
    let (az, el) = (45.0f64.to_radians(), (1.0f64 / 2.0f64.sqrt()).atan());
    let para_olho = [az.sin() * el.cos(), -az.cos() * el.cos(), el.sin()];
    let frente = escalar(para_olho, -1.0);
    let direita = [az.cos(), az.sin(), 0.0];
    let cima = normalizar(cruz(direita, frente));

    // Os vértices, projetados no plano da imagem.
    let (mut x0, mut x1, mut y0, mut y1) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
    for p in pontos {
        let (x, y) = (dot(*p, direita), dot(*p, cima));
        x0 = x0.min(x);
        x1 = x1.max(x);
        y0 = y0.min(y);
        y1 = y1.max(y);
    }
    // O centro da imagem é o meio da extensão projetada (o mesmo ajuste da isométrica).
    let c = caixa.centro();
    let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let centro = somar(
        c,
        somar(
            escalar(direita, cx - dot(c, direita)),
            escalar(cima, cy - dot(c, cima)),
        ),
    );
    let diagonal = caixa.diagonal().max(1.0);
    // Meia extensão do lado maior, esticada para que ela ocupe (1 - 2 margens) do quadro.
    let meia = ((x1 - x0) / 2.0).max((y1 - y0) / 2.0).max(1.0);
    let altura = 2.0 * meia / (1.0 - 2.0 * MARGEM_MINIATURA);
    let distancia = diagonal * 1.5 + 1000.0;
    CameraVista {
        olho: somar(centro, escalar(para_olho, distancia)),
        alvo: centro,
        cima,
        projecao: Projecao::Ortogonal { altura },
        perto: distancia - diagonal,
        longe: distancia + diagonal,
    }
}

/// Um desenhador de miniaturas que reaproveita o renderizador entre objetos. Criar um por objeto repete a
/// preparação (quase metade do tempo de cada miniatura); o desenho sai igual ao de um renderizador novo (ver
/// os testes de `tests/miniatura_gpu.rs`). Fica preso ao dispositivo com que foi criado.
pub struct DesenhadorDeMiniatura {
    renderizador: Renderizador,
}

impl DesenhadorDeMiniatura {
    /// Um desenhador sobre o dispositivo e a fila dados (o do adaptador de quem chama).
    pub fn novo(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        Self {
            renderizador: Renderizador::novo(device, queue),
        }
    }

    /// A miniatura de `importada`, como [`renderizar_miniatura`], com este renderizador.
    pub fn renderizar(&mut self, importada: &CenaImportada) -> Result<ImagemCor, ErroMiniatura> {
        let grande = desenhar_miniatura_com_realista_no(
            &mut self.renderizador,
            importada,
            LADO_DE_DESENHO_PX,
            &OpcoesRealista::default(),
        )?;
        Ok(reduzir_para_miniatura(&grande))
    }
}

/// Desenha a miniatura de `importada` (quadrada, [`LADO_MINIATURA_PX`] px) com o renderizador Realista e
/// devolve a imagem RGBA sRGB. Desenha em [`LADO_DE_DESENHO_PX`] e reduz com média de área. `device` e
/// `queue` são os do adaptador wgpu de quem chama.
pub fn renderizar_miniatura(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    importada: &CenaImportada,
) -> Result<ImagemCor, ErroMiniatura> {
    let grande = desenhar_miniatura_em(device, queue, importada, LADO_DE_DESENHO_PX)?;
    Ok(reduzir_para_miniatura(&grande))
}

/// Reduz a miniatura desenhada em [`LADO_DE_DESENHO_PX`] para [`LADO_MINIATURA_PX`], com média de área.
pub fn reduzir_para_miniatura(grande: &ImagemCor) -> ImagemCor {
    reduzir_por_media_de_area(grande, LADO_MINIATURA_PX)
}

/// A miniatura em `lado` px, sem reduzir (para conferir o desenho em tamanho grande). Mesmo enquadramento e
/// o céu padrão do Realista: a cor do objeto é a que o programa mostra. O fundo é a cor da paleta
/// ([`FUNDO_MAQUETE`]), composta pela máscara do objeto (ver [`compor_sobre_fundo`]).
pub fn desenhar_miniatura_em(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    importada: &CenaImportada,
    lado: u32,
) -> Result<ImagemCor, ErroMiniatura> {
    desenhar_miniatura_com_realista(device, queue, importada, lado, &OpcoesRealista::default())
}

/// Como [`desenhar_miniatura_em`], com as opções do Realista que o chamador escolher (o céu, sobretudo). O
/// fundo sai sempre na cor da paleta; o objeto, com a luz que o céu dado dá a ele.
pub fn desenhar_miniatura_com_realista(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    importada: &CenaImportada,
    lado: u32,
    ceu: &OpcoesRealista,
) -> Result<ImagemCor, ErroMiniatura> {
    let (cor, objeto) = desenhar_cru(device, queue, importada, lado, ceu)?;
    Ok(compor_sobre_fundo(&cor, &objeto, FUNDO_MAQUETE))
}

/// Como [`desenhar_miniatura_com_realista`], com um renderizador que já existe (reaproveitado entre objetos).
fn desenhar_miniatura_com_realista_no(
    renderizador: &mut Renderizador,
    importada: &CenaImportada,
    lado: u32,
    ceu: &OpcoesRealista,
) -> Result<ImagemCor, ErroMiniatura> {
    let (cor, objeto) = desenhar_cru_com(renderizador, importada, lado, ceu)?;
    Ok(compor_sobre_fundo(&cor, &objeto, FUNDO_MAQUETE))
}

/// O desenho cru do Realista, sem trocar o fundo: a cor de cada pixel (com o céu dado) e a máscara de quem é
/// objeto (`true`) ou não (`false`), pela imagem de id do próprio desenho. A máscara vem do passe de id, que
/// todo modo desenha; não depende da cor do céu.
pub fn desenhar_cru(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    importada: &CenaImportada,
    lado: u32,
    ceu: &OpcoesRealista,
) -> Result<(ImagemCor, Vec<bool>), ErroMiniatura> {
    let mut renderizador = Renderizador::novo(device, queue);
    desenhar_cru_com(&mut renderizador, importada, lado, ceu)
}

/// O desenho cru com um renderizador dado (ver [`desenhar_cru`]).
fn desenhar_cru_com(
    renderizador: &mut Renderizador,
    importada: &CenaImportada,
    lado: u32,
    ceu: &OpcoesRealista,
) -> Result<(ImagemCor, Vec<bool>), ErroMiniatura> {
    let cena = cena_vista_de_importada(importada);
    if cena.objetos.is_empty() {
        return Err(ErroMiniatura::SemGeometria);
    }
    // Os vértices de cada objeto (no mundo, em mm). Um objeto sem malha própria conta pelos cantos da caixa.
    let pontos: Vec<V3> = cena
        .objetos
        .iter()
        .flat_map(|o| {
            if o.malha.posicoes.is_empty() {
                caixa_em_cantos(o.caixa)
            } else {
                o.malha.posicoes.clone()
            }
        })
        .collect();
    if pontos.is_empty() {
        return Err(ErroMiniatura::SemGeometria);
    }
    let camera = camera_de_tres_quartos(&pontos);
    renderizador.definir_cena(Arc::new(cena), camera.alvo);
    let _ = renderizador.desenhar(
        &camera,
        &OpcoesDesenho {
            modo: ModoVista::Realista,
            selecionados: &[],
            anotacoes: &[],
            veu: None,
            destaques: &[],
            fundo: FUNDO_MAQUETE,
            realista: Some(ceu),
        },
        lado,
        lado,
    );
    let cor = renderizador
        .ler_imagem_cor()
        .ok_or(ErroMiniatura::SemImagem)?;
    let id = renderizador
        .ler_imagem_id()
        .ok_or(ErroMiniatura::SemImagem)?;
    if id.largura != cor.largura || id.altura != cor.altura {
        return Err(ErroMiniatura::SemImagem);
    }
    let objeto: Vec<bool> = id.dados.iter().map(|&i| i != 0).collect();
    conferir_mascara(&objeto)?;
    Ok((cor, objeto))
}

/// A máscara do objeto tem de ter pelo menos um pixel do objeto: sem nenhum, a leitura da GPU falhou (ela
/// devolve zeros), e o desenho não é uma miniatura.
pub fn conferir_mascara(objeto: &[bool]) -> Result<(), ErroMiniatura> {
    if objeto.iter().any(|&do_objeto| do_objeto) {
        Ok(())
    } else {
        Err(ErroMiniatura::SemImagem)
    }
}

/// Põe o fundo `fundo` (sRGB) nos pixels que não são do objeto, e mantém a cor do objeto nos outros. A
/// `objeto` tem um valor por pixel, na ordem da imagem (de cima para baixo); os alfas saem 255. A média de
/// área da redução é o que suaviza a borda entre o objeto e o fundo.
pub fn compor_sobre_fundo(cor: &ImagemCor, objeto: &[bool], fundo: [u8; 3]) -> ImagemCor {
    let mut dados = cor.dados.clone();
    for (pixel, &do_objeto) in dados.as_chunks_mut::<4>().0.iter_mut().zip(objeto) {
        if !do_objeto {
            pixel[0] = fundo[0];
            pixel[1] = fundo[1];
            pixel[2] = fundo[2];
        }
        pixel[3] = 255;
    }
    ImagemCor {
        largura: cor.largura,
        altura: cor.altura,
        dados,
    }
}

/// Os oito cantos de uma caixa.
fn caixa_em_cantos(caixa: Caixa3) -> Vec<V3> {
    let mut cantos = Vec::with_capacity(8);
    for x in [caixa.min[0], caixa.max[0]] {
        for y in [caixa.min[1], caixa.max[1]] {
            for z in [caixa.min[2], caixa.max[2]] {
                cantos.push([x, y, z]);
            }
        }
    }
    cantos
}

/// Reduz a imagem quadrada para `lado` px, cada pixel de saída é a média dos pixels da área que ele cobre (canal
/// a canal, arredondada). Pixel solto e serrilhado não sobram: é o que um filtro de ponto faria mal.
pub fn reduzir_por_media_de_area(imagem: &ImagemCor, lado: u32) -> ImagemCor {
    let (largura, altura) = (imagem.largura, imagem.altura);
    if lado == 0 || largura == 0 || altura == 0 {
        return ImagemCor {
            largura: lado,
            altura: lado,
            dados: vec![0; (lado as usize) * (lado as usize) * 4],
        };
    }
    let mut dados = Vec::with_capacity((lado as usize) * (lado as usize) * 4);
    for y in 0..lado {
        let y0 = faixa(y, lado, altura);
        let y1 = faixa(y + 1, lado, altura).max(y0 + 1);
        for x in 0..lado {
            let x0 = faixa(x, lado, largura);
            let x1 = faixa(x + 1, lado, largura).max(x0 + 1);
            let mut soma = [0u64; 4];
            let mut n = 0u64;
            for sy in y0..y1.min(altura) {
                for sx in x0..x1.min(largura) {
                    let i = ((sy * largura + sx) as usize) * 4;
                    for (acumulado, valor) in soma.iter_mut().zip(&imagem.dados[i..i + 4]) {
                        *acumulado += u64::from(*valor);
                    }
                    n += 1;
                }
            }
            for total in soma {
                let media = (total + n / 2).checked_div(n).unwrap_or(0);
                dados.push(media as u8);
            }
        }
    }
    ImagemCor {
        largura: lado,
        altura: lado,
        dados,
    }
}

/// Início, em pixels de origem, da faixa `i` ao dividir `total` em `partes`.
fn faixa(i: u32, partes: u32, total: u32) -> u32 {
    ((u64::from(i) * u64::from(total)) / u64::from(partes)) as u32
}

/// Codifica a imagem da miniatura em JPEG com a qualidade dada (1 a 100). Os canais de alfa saem: a miniatura
/// é opaca, sobre o fundo da paleta.
pub fn codificar_jpeg(imagem: &ImagemCor, qualidade: u8) -> Result<Vec<u8>, ErroMiniatura> {
    let rgb: Vec<u8> = imagem
        .dados
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| [p[0], p[1], p[2]])
        .collect();
    let mut saida = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut saida, qualidade)
        .encode(
            &rgb,
            imagem.largura,
            imagem.altura,
            image::ExtendedColorType::Rgb8,
        )
        .map_err(|erro| ErroMiniatura::Jpeg(erro.to_string()))?;
    Ok(saida)
}

#[cfg(test)]
mod testes {
    use super::*;

    fn caixa(min: [f64; 3], max: [f64; 3]) -> Caixa3 {
        Caixa3 { min, max }
    }

    #[test]
    fn a_caixa_inteira_cabe_com_a_margem_nos_dois_lados() {
        let c = caixa([-500.0, -300.0, 0.0], [500.0, 300.0, 900.0]);
        let camera = camera_de_tres_quartos(&caixa_em_cantos(c));
        let Projecao::Ortogonal { altura } = camera.projecao else {
            panic!("a miniatura é ortogonal");
        };
        // Quadro quadrado de lado `altura`: a margem deixa 84% dele para o objeto, em cada eixo da imagem.
        let az = 45.0f64.to_radians();
        let direita = [az.cos(), az.sin(), 0.0];
        let limite = altura / 2.0 * (1.0 - MARGEM_MINIATURA) + 1e-6;
        for x in [c.min[0], c.max[0]] {
            for y in [c.min[1], c.max[1]] {
                for z in [c.min[2], c.max[2]] {
                    let d = subtrair_centro([x, y, z], camera.alvo);
                    let na_horizontal = dot(d, direita).abs();
                    let na_vertical = dot(d, camera.cima).abs();
                    assert!(
                        na_horizontal <= limite && na_vertical <= limite,
                        "canto {:?} fora do quadro: {na_horizontal} / {na_vertical} > {limite}",
                        [x, y, z]
                    );
                }
            }
        }
    }

    #[test]
    fn o_alvo_e_o_centro_da_caixa_quando_ela_e_simetrica() {
        let c = caixa([-100.0, -100.0, 0.0], [100.0, 100.0, 200.0]);
        let camera = camera_de_tres_quartos(&caixa_em_cantos(c));
        assert!((camera.alvo[0]).abs() < 1e-6);
        assert!((camera.alvo[1]).abs() < 1e-6);
        assert!((camera.alvo[2] - 100.0).abs() < 1e-6);
    }

    #[test]
    fn jpeg_sai_com_o_tamanho_do_quadro_e_comeca_pela_assinatura() {
        let largura = 4;
        let altura = 4;
        let dados = vec![200u8; (largura * altura * 4) as usize];
        let imagem = ImagemCor {
            largura,
            altura,
            dados,
        };
        let jpeg = codificar_jpeg(&imagem, 85).expect("codifica");
        assert!(jpeg.starts_with(&[0xFF, 0xD8, 0xFF]), "assinatura JPEG");
        let lido = image::load_from_memory(&jpeg).expect("decodifica o JPEG");
        assert_eq!((lido.width(), lido.height()), (4, 4));
    }

    #[test]
    fn enquadra_pelos_vertices_e_nao_pela_caixa() {
        // Uma haste fina na diagonal de uma caixa grande: a caixa inflaria o quadro; os vértices não.
        let pontos = [[-500.0, -500.0, 0.0], [500.0, 500.0, 1000.0]];
        let por_vertices = camera_de_tres_quartos(&pontos);
        let por_caixa = camera_de_tres_quartos(&caixa_em_cantos(caixa(
            [-500.0, -500.0, 0.0],
            [500.0, 500.0, 1000.0],
        )));
        let (Projecao::Ortogonal { altura: a }, Projecao::Ortogonal { altura: b }) =
            (por_vertices.projecao, por_caixa.projecao)
        else {
            panic!("a miniatura é ortogonal");
        };
        assert!(
            a < b,
            "vértices {a} deveriam dar quadro menor que a caixa {b}"
        );
    }

    #[test]
    fn o_fundo_entra_so_fora_da_mascara_do_objeto() {
        // 2x2: o primeiro pixel é do objeto; os outros três são fundo e saem na cor pedida, com alfa cheio.
        let cor = ImagemCor {
            largura: 2,
            altura: 2,
            dados: vec![
                10, 20, 30, 0, //
                1, 2, 3, 0, //
                4, 5, 6, 0, //
                7, 8, 9, 0,
            ],
        };
        let composta = compor_sobre_fundo(&cor, &[true, false, false, false], [247, 242, 233]);
        assert_eq!(
            &composta.dados[0..4],
            &[10, 20, 30, 255],
            "objeto mantém a cor"
        );
        for pixel in composta.dados[4..].as_chunks::<4>().0.iter() {
            assert_eq!(pixel, &[247, 242, 233, 255], "fundo da paleta");
        }
    }

    #[test]
    fn a_reducao_da_miniatura_sai_no_lado_final() {
        // O caminho final: a imagem de desenho (1024) reduzida para a miniatura (256), com a média de área.
        let grande = ImagemCor {
            largura: LADO_DE_DESENHO_PX,
            altura: LADO_DE_DESENHO_PX,
            dados: vec![200; (LADO_DE_DESENHO_PX * LADO_DE_DESENHO_PX * 4) as usize],
        };
        let pequena = reduzir_para_miniatura(&grande);
        assert_eq!((pequena.largura, pequena.altura), (256, 256));
        assert!(
            pequena
                .dados
                .as_chunks::<4>()
                .0
                .iter()
                .all(|p| p == &[200; 4])
        );
    }

    #[test]
    fn reducao_faz_a_media_de_area_e_nao_deixa_pixel_solto() {
        // 4x4 com um pixel branco num canto: o de saída que o cobre é a média (255 / 4), não o branco inteiro.
        let mut dados = vec![0u8; 4 * 4 * 4];
        dados[0..4].copy_from_slice(&[255, 255, 255, 255]);
        let imagem = ImagemCor {
            largura: 4,
            altura: 4,
            dados,
        };
        let pequena = reduzir_por_media_de_area(&imagem, 2);
        assert_eq!((pequena.largura, pequena.altura), (2, 2));
        assert_eq!(pequena.dados[0], 64, "(255 + 2) / 4");
        assert_eq!(pequena.dados[4], 0);
    }

    #[test]
    fn reducao_por_metade_das_colunas_mantem_a_cor_de_cada_bloco() {
        let mut dados = Vec::new();
        for _y in 0..4u32 {
            for x in 0..4u32 {
                let v = if x < 2 { 10u8 } else { 200u8 };
                dados.extend_from_slice(&[v, v, v, 255]);
            }
        }
        let imagem = ImagemCor {
            largura: 4,
            altura: 4,
            dados,
        };
        let pequena = reduzir_por_media_de_area(&imagem, 2);
        assert_eq!(pequena.dados[0], 10);
        assert_eq!(pequena.dados[4], 200);
    }

    #[test]
    fn mascara_sem_nenhum_pixel_do_objeto_e_leitura_que_falhou() {
        // A leitura da imagem de id que falha vira zeros (ver `gpu.rs`): a máscara sai toda de fundo. Isso não
        // é uma miniatura; sem a conferência, o fundo inteiro iria para o cache do programa para sempre.
        assert_eq!(
            conferir_mascara(&[false, false, false]),
            Err(ErroMiniatura::SemImagem)
        );
        assert_eq!(conferir_mascara(&[false, true, false]), Ok(()));
    }

    fn subtrair_centro(p: V3, centro: V3) -> V3 {
        [p[0] - centro[0], p[1] - centro[1], p[2] - centro[2]]
    }
}
