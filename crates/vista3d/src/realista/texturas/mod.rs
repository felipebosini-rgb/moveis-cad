//! Texturas do modo Realista: **geradas por código** (na GPU, [`gpu`]; o gerador em Rust
//! [`geradas`] é a referência dos testes) ou **fotos do catálogo** ([`imagem`]), com cor, mapa de
//! normais e rugosidade. Os mipmaps também saem de passes na GPU; as tabelas de [`mips`] (CPU) são
//! a referência dos testes. Os conjuntos prontos ficam guardados na GPU (ver `render.rs`).
//!
//! # Formato
//!
//! Cada textura é **quadrada** (`lado` × `lado`, potência de dois) e cobre `tamanho_mm` no mundo
//! (a vista calcula os UV em mm; ver [`crate::cena::MalhaMundo::uvs`]). Na GPU as texturas formam
//! dois arrays (D2Array, todas do mesmo lado, até 256 camadas no WebGL2):
//!
//! - **cor + rugosidade**: `Rgba8UnormSrgb`; o alfa (linear) é o fator de rugosidade (128 = a do
//!   material);
//! - **normal**: `Rgba8Unorm`, só para as texturas que têm relevo (as geradas e as fotos com mapa
//!   de relevo, com a opção `relevo_das_fotos` ligada); sem nenhuma textura com relevo o array é
//!   de 1 x 1.
//!
//! # Orçamento
//!
//! A memória é `(camadas de cor + camadas de normal) × 4/3 × lado² × 4` bytes. O `lado` pedido
//! pela qualidade cai sozinho (2048 → 1024 → 512 …) até caber no teto configurável
//! ([`escolher_lado`]).

pub mod geradas;
pub mod gpu;
pub mod imagem;
pub mod mips;
pub mod ruido;

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::Arc;

use modelo::PadraoMaterial;

pub use geradas::{LADO_MAXIMO, LADO_MINIMO, MapasBase, gerar, tamanho_padrao_mm};
pub use imagem::{Codificacao, ErroImagem, ImagemRgba8};

/// Os bytes de uma imagem do catálogo (PNG ou JPEG) com uma chave de conteúdo (FNV-1a de 64 bits,
/// calculada uma vez) para o cache.
#[derive(Clone, Debug)]
pub struct ImagemDoCatalogo {
    pub bytes: Arc<[u8]>,
    pub chave: u64,
}

impl ImagemDoCatalogo {
    pub fn nova(bytes: impl Into<Arc<[u8]>>) -> Self {
        let bytes: Arc<[u8]> = bytes.into();
        let chave = fnv1a64(&bytes);
        ImagemDoCatalogo { bytes, chave }
    }

    /// Com a chave já calculada (por quem guarda a imagem entre montagens: ver `ChavesDasTexturas`
    /// em `cena`). A chave tem de ser a de `bytes` (`fnv1a64`).
    pub fn com_chave(bytes: Arc<[u8]>, chave: u64) -> Self {
        ImagemDoCatalogo { bytes, chave }
    }
}

impl PartialEq for ImagemDoCatalogo {
    fn eq(&self, o: &Self) -> bool {
        // A chave resolve quase sempre; o conteúdo confirma (os `Arc` iguais saem na hora).
        self.chave == o.chave && (Arc::ptr_eq(&self.bytes, &o.bytes) || self.bytes == o.bytes)
    }
}

/// FNV-1a de 64 bits.
pub fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// De onde vem uma textura.
#[derive(Clone, Debug, PartialEq)]
pub enum FonteTextura {
    /// Gerada por código.
    Gerada(PadraoMaterial),
    /// Foto do catálogo.
    Imagem(ImagemDoCatalogo),
}

impl FonteTextura {
    /// Chave estável da fonte (parâmetros incluídos).
    pub fn chave(&self) -> u64 {
        match self {
            // Os `Debug` de f32 e inteiros são determinísticos; a semente e os parâmetros entram.
            FonteTextura::Gerada(p) => fnv1a64(format!("{p:?}").as_bytes()),
            FonteTextura::Imagem(i) => i.chave ^ 0x1234_5678_9abc_def0,
        }
    }
}

/// Uma textura da cena: a fonte e o tamanho físico, em mm, que ela cobre (`[U, V]`, com U ao
/// longo do veio). `da_decoracao` diz se é de uma decoração importada (a imagem cobre 1 mm, e o
/// lado dos arrays dela não é o das chapas: ver `garantir_texturas` em `render`).
#[derive(Clone, Debug, PartialEq)]
pub struct TexturaCena {
    pub fonte: FonteTextura,
    pub tamanho_mm: [f32; 2],
    pub da_decoracao: bool,
    /// Relevo e rugosidade da foto (vazio nas geradas e nas fotos sem mapas). Sem a opção
    /// `relevo_das_fotos`, a textura vai para a GPU sem eles ([`texturas_efetivas`]).
    pub mapas: MapasFoto,
}

/// Os mapas de uma foto do catálogo (ver [`TexturaCena::mapas`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MapasFoto {
    /// Relevo: normal map em convenção OpenGL (ver [`foto_para_gpu`]).
    pub relevo: Option<ImagemDoCatalogo>,
    /// Rugosidade em tons de cinza (o valor é a rugosidade da superfície, ver [`foto_para_gpu`]).
    pub rugosidade: Option<MapaDeRugosidade>,
}

impl MapasFoto {
    /// Sem nenhum mapa (a foto é só a cor).
    pub fn e_vazio(&self) -> bool {
        self.relevo.is_none() && self.rugosidade.is_none()
    }
}

/// O mapa de rugosidade de uma foto. O valor de cada pixel (tons de cinza, canal R) **é** a
/// rugosidade da superfície, em [0, 1]: com mapa, a rugosidade do material não se aplica à foto.
#[derive(Clone, Debug, PartialEq)]
pub struct MapaDeRugosidade {
    pub imagem: ImagemDoCatalogo,
}

impl TexturaCena {
    /// Textura gerada com o tamanho físico padrão do padrão.
    pub fn gerada(padrao: PadraoMaterial) -> Self {
        let tamanho_mm = tamanho_padrao_mm(&padrao);
        TexturaCena {
            fonte: FonteTextura::Gerada(padrao),
            tamanho_mm,
            da_decoracao: false,
            mapas: MapasFoto::default(),
        }
    }

    /// Foto do catálogo cobrindo `tamanho_mm`, sem mapas.
    pub fn foto(bytes: impl Into<Arc<[u8]>>, tamanho_mm: [f32; 2]) -> Self {
        Self::de_imagem(ImagemDoCatalogo::nova(bytes), tamanho_mm)
    }

    /// Uma imagem já pronta (com a chave), cobrindo `tamanho_mm`.
    pub fn de_imagem(imagem: ImagemDoCatalogo, tamanho_mm: [f32; 2]) -> Self {
        TexturaCena {
            fonte: FonteTextura::Imagem(imagem),
            tamanho_mm,
            da_decoracao: false,
            mapas: MapasFoto::default(),
        }
    }

    /// A imagem de um modelo importado: cobre 1 mm (os UV normalizados da malha valem como estão).
    pub fn de_decoracao(imagem: ImagemDoCatalogo) -> Self {
        TexturaCena {
            da_decoracao: true,
            ..Self::de_imagem(imagem, [1.0, 1.0])
        }
    }

    /// Chave de conteúdo da textura para a GPU: a da fonte, e também a dos mapas quando há
    /// algum. A rugosidade do material não entra: com mapa de rugosidade ela não se aplica, então
    /// a mesma foto com o mesmo mapa é a mesma camada, em qualquer material.
    pub fn chave(&self) -> u64 {
        let base = self.fonte.chave();
        if self.mapas.e_vazio() {
            return base;
        }
        let mut bytes = Vec::with_capacity(32);
        bytes.extend_from_slice(&base.to_le_bytes());
        match &self.mapas.relevo {
            Some(r) => {
                bytes.push(1);
                bytes.extend_from_slice(&r.chave.to_le_bytes());
            }
            None => bytes.push(0),
        }
        match &self.mapas.rugosidade {
            Some(m) => {
                bytes.push(1);
                bytes.extend_from_slice(&m.imagem.chave.to_le_bytes());
            }
            None => bytes.push(0),
        }
        fnv1a64(&bytes)
    }

    /// A mesma textura sem os mapas (a foto volta a ser só a cor).
    pub fn sem_mapas(&self) -> Self {
        TexturaCena {
            mapas: MapasFoto::default(),
            ..self.clone()
        }
    }
}

/// As texturas como a GPU as usa. Com `com_mapas` (a opção `relevo_das_fotos`) são as da cena;
/// sem, saem sem os mapas: cada foto é só a cor, com a rugosidade neutra de antes. Sem nenhum
/// mapa na cena, não copia nada.
pub fn texturas_efetivas(texturas: &[TexturaCena], com_mapas: bool) -> Cow<'_, [TexturaCena]> {
    if com_mapas || texturas.iter().all(|t| t.mapas.e_vazio()) {
        Cow::Borrowed(texturas)
    } else {
        Cow::Owned(texturas.iter().map(TexturaCena::sem_mapas).collect())
    }
}

/// A foto de `fonte` reamostrada para `lado` × `lado` (RGBA8 sRGB) com a rugosidade neutra no alfa
/// (128 = a do material). O nível 0 da foto vai direto para a GPU, que faz os mipmaps.
pub fn foto_quadrada(
    imagem: &ImagemDoCatalogo,
    lado: u32,
    imagens: &mut CacheImagens,
) -> Result<ImagemRgba8, ErroImagem> {
    let decodificada = imagens.obter(imagem)?;
    Ok(foto_quadrada_de(&decodificada, lado))
}

/// Como [`foto_quadrada`], a partir da imagem já decodificada (quem gera as texturas decodifica uma
/// foto de cada vez e a solta logo depois).
pub fn foto_quadrada_de(decodificada: &ImagemRgba8, lado: u32) -> ImagemRgba8 {
    let lado = lado_da_foto(lado);
    let mut q = self::imagem::reamostrar(decodificada, lado, lado);
    for p in q.dados.chunks_mut(4) {
        p[3] = 128;
    }
    q
}

/// A camada de um conjunto anterior (`chaves_origem`, `camadas_origem` na mesma ordem) que tem a
/// foto de chave `chave`: ela pode ser copiada na GPU, sem decodificar a imagem de novo.
pub fn camada_da_origem<T: Copy>(
    chave: u64,
    chaves_origem: &[u64],
    camadas_origem: &[Option<T>],
) -> Option<T> {
    let j = chaves_origem.iter().position(|c| *c == chave)?;
    *camadas_origem.get(j)?
}

fn lado_da_foto(lado: u32) -> u32 {
    lado.clamp(LADO_MINIMO, LADO_MAXIMO)
        .next_power_of_two()
        .min(LADO_MAXIMO)
}

/// Uma foto do catálogo pronta para a GPU: a cor (sRGB, com a rugosidade no alfa) e, se o relevo
/// lê, o relevo reamostrado (RGBA8, os bytes da imagem como estão: é a normal codificada).
#[derive(Clone, Debug, PartialEq)]
pub struct FotoNaGpu {
    pub cor: ImagemRgba8,
    pub relevo: Option<ImagemRgba8>,
    /// O mapa de rugosidade decodificou: o alfa da cor é a rugosidade absoluta (ver
    /// [`foto_para_gpu`]).
    pub rugosidade_absoluta: bool,
}

/// A foto com os mapas dela, para `lado` × `lado`.
///
/// **Rugosidade**: com um mapa que decodifica, o alfa da cor é a **própria rugosidade** do mapa
/// (`alfa = R` do mapa, lido pela média de dados). O shader usa esse alfa direto, sem multiplicar
/// pela rugosidade do material: a tabela de materiais marca a camada com o sinal de `t3.x`
/// (`texels_da_tabela`). Sem mapa, o alfa é o neutro de antes (128), que o shader multiplica pela
/// rugosidade do material (`rugosidade = base × alfa / 128`, ver `carrega_material`). Um mapa que
/// não decodifica fica de fora sem aviso (a foto segue com o neutro).
///
/// **Relevo**: a imagem reamostrada entra na camada de normais em convenção OpenGL, com
/// RGB = `n` vezes 0,5, mais 0,5. Verde alto quer dizer normal para o **topo do arquivo** (a linha
/// 0); vermelho alto, para a **direita** da imagem. Só que `perturba_normal` (shader) tira o
/// referencial tangente com T = −∇u e B = −∇v, então a camada guarda o vermelho **invertido**
/// (`255 − R`): a convenção interna é x para −u e y para −v. O verde já sai certo assim; sem a
/// inversão, o relevo sai espelhado em x. Corrigir o shader em vez disso é a raiz, e muda os
/// procedurais: fica para outra decisão. Verificado pelos testes de rampa (verde e vermelho) de
/// `tests/relevo_fotos_gpu.rs`. O shader normaliza e, no mipmap, o passe `fs_mip_normal`
/// renormaliza. Um relevo que não decodifica não tem camada de normais.
pub fn foto_para_gpu(
    imagem: &ImagemDoCatalogo,
    mapas: &MapasFoto,
    lado: u32,
) -> Result<FotoNaGpu, ErroImagem> {
    let lado = lado_da_foto(lado);
    // Uma imagem decodificada de cada vez (cor, depois rugosidade, depois relevo): cada uma é
    // reduzida e solta antes da próxima, então o pico é uma decodificada mais as saídas.
    let mut cor = foto_quadrada_de(&self::imagem::decodificar(&imagem.bytes)?, lado);
    let rugosidade = mapas.rugosidade.as_ref().and_then(|m| {
        self::imagem::decodificar_com(&m.imagem.bytes, self::imagem::Codificacao::Dados).ok()
    });
    let rugosidade_absoluta = rugosidade.is_some();
    if let Some(mapa) = rugosidade {
        let r = self::imagem::reamostrar_com(&mapa, lado, lado, self::imagem::Codificacao::Dados);
        for (p, m) in cor
            .dados
            .chunks_mut(4)
            .zip(r.dados.as_chunks::<4>().0.iter())
        {
            // Tons de cinza: o canal vermelho é a rugosidade, sem conversão.
            p[3] = m[0];
        }
    }
    let relevo = mapas
        .relevo
        .as_ref()
        .and_then(|r| {
            self::imagem::decodificar_com(&r.bytes, self::imagem::Codificacao::Normal).ok()
        })
        .map(|i| {
            let mut n =
                self::imagem::reamostrar_com(&i, lado, lado, self::imagem::Codificacao::Normal);
            for p in n.dados.chunks_mut(4) {
                // Vermelho invertido: ver a doc de `foto_para_gpu`.
                p[0] = 255 - p[0];
            }
            n
        });
    Ok(FotoNaGpu {
        cor,
        relevo,
        rugosidade_absoluta,
    })
}

/// Imagens do catálogo já decodificadas (≤ 2048 de lado), por chave **e codificação**: a mesma
/// foto pode ser cor e, em outro uso, mapa, e a redução de cada uma é outra (ver [`Codificacao`]).
#[derive(Default)]
pub struct CacheImagens {
    mapa: HashMap<(u64, Codificacao), Result<Arc<ImagemRgba8>, ErroImagem>>,
}

impl CacheImagens {
    /// A imagem como cor (sRGB).
    pub fn obter(&mut self, i: &ImagemDoCatalogo) -> Result<Arc<ImagemRgba8>, ErroImagem> {
        self.obter_com(i, Codificacao::Cor)
    }

    /// A imagem decodificada e reduzida com a média de `cod`.
    pub fn obter_com(
        &mut self,
        i: &ImagemDoCatalogo,
        cod: Codificacao,
    ) -> Result<Arc<ImagemRgba8>, ErroImagem> {
        self.mapa
            .entry((i.chave, cod))
            .or_insert_with(|| imagem::decodificar_com(&i.bytes, cod).map(Arc::new))
            .clone()
    }

    /// Deixa só as imagens de `em_uso` (chaves de conteúdo, em qualquer codificação).
    pub fn podar(&mut self, em_uso: &[u64]) {
        self.mapa.retain(|(k, _), _| em_uso.contains(k));
    }

    pub fn bytes(&self) -> u64 {
        self.mapa
            .values()
            .filter_map(|r| r.as_ref().ok())
            .map(|i| i.dados.len() as u64)
            .sum()
    }
}

/// Quantas camadas os arrays de uma cena pedem: `(cor, normal)`, contando cada textura uma vez (as
/// repetidas dividem a camada). Têm normal as geradas e as fotos com relevo (ver
/// [`texturas_efetivas`]: sem os mapas, a foto não tem). Acima de `maximo` camadas de cor o resto
/// fica sem textura.
pub fn camadas_necessarias(texturas: &[TexturaCena], maximo: usize) -> (u32, u32) {
    camadas_necessarias_de(texturas, maximo)
}

/// Como [`camadas_necessarias`], para uma sequência qualquer de texturas (por exemplo, só as
/// chapas, sem as decorações).
pub fn camadas_necessarias_de<'a>(
    texturas: impl IntoIterator<Item = &'a TexturaCena>,
    maximo: usize,
) -> (u32, u32) {
    let mut vistas: Vec<u64> = Vec::new();
    let mut normais = 0u32;
    for t in texturas {
        let k = t.chave();
        if vistas.contains(&k) || vistas.len() >= maximo {
            continue;
        }
        vistas.push(k);
        if matches!(t.fonte, FonteTextura::Gerada(_)) || t.mapas.relevo.is_some() {
            normais += 1;
        }
    }
    (vistas.len() as u32, normais)
}

/// Bytes de GPU de um conjunto de texturas de `lado`: `camadas_cor` + `camadas_normal` (cada array
/// tem no mínimo 2 camadas, ver `memoria::CAMADAS_MINIMAS_DE_SOMBRA` para o motivo). Sem nenhuma
/// textura com relevo (`camadas_normal == 0`, só fotos) o array de normais é de 1 x 1.
pub fn bytes_dos_arrays(lado: u32, camadas_cor: u32, camadas_normal: u32) -> u64 {
    let lado_normal = if camadas_normal == 0 { 1 } else { lado };
    u64::from(camadas_cor.max(2)) * mips::bytes_da_cadeia(lado)
        + u64::from(camadas_normal.max(2)) * mips::bytes_da_cadeia(lado_normal)
}

/// O maior lado (potência de dois, de 64 a `lado_pedido`) cujos arrays cabem em `limite_bytes`.
/// Com 64 sempre se devolve 64, mesmo que passe do teto (não há o que reduzir).
pub fn escolher_lado(
    lado_pedido: u32,
    camadas_cor: u32,
    camadas_normal: u32,
    limite_bytes: u64,
) -> u32 {
    let mut lado = lado_pedido
        .clamp(64, LADO_MAXIMO)
        .next_power_of_two()
        .min(LADO_MAXIMO);
    while lado > 64 && bytes_dos_arrays(lado, camadas_cor, camadas_normal) > limite_bytes {
        lado /= 2;
    }
    lado
}

#[cfg(test)]
mod testes {
    use super::*;

    fn madeira() -> PadraoMaterial {
        PadraoMaterial::Madeira {
            cor_clara: [218, 185, 143],
            cor_escura: [138, 98, 56],
            espacamento_mm: 6.0,
            semente: 1,
        }
    }

    #[test]
    fn foto_do_catalogo_vira_textura_quadrada_com_rugosidade_neutra() {
        let mut png = std::io::Cursor::new(Vec::new());
        let mut img = image::RgbaImage::new(8, 4);
        for p in img.pixels_mut() {
            *p = image::Rgba([200, 100, 50, 255]);
        }
        img.write_to(&mut png, image::ImageFormat::Png).unwrap();
        let f = ImagemDoCatalogo::nova(png.into_inner());
        let t = foto_quadrada(&f, 32, &mut CacheImagens::default()).unwrap();
        assert_eq!((t.largura, t.altura), (32, 32));
        assert_eq!(&t.dados[..4], &[200, 100, 50, 128]);
        // Foto ruim: erro, sem pânico.
        let ruim = ImagemDoCatalogo::nova(b"lixo".to_vec());
        assert!(foto_quadrada(&ruim, 32, &mut CacheImagens::default()).is_err());
    }

    #[test]
    fn a_camada_da_origem_so_vale_para_a_mesma_chave_e_com_camada() {
        // Fontes 7, 9 e 11; a 9 não tinha camada (foto ruim) no conjunto anterior.
        let chaves = [7u64, 9, 11];
        let camadas = [Some(0u32), None, Some(2)];
        assert_eq!(camada_da_origem(11, &chaves, &camadas), Some(2));
        assert_eq!(camada_da_origem(9, &chaves, &camadas), None);
        assert_eq!(camada_da_origem(8, &chaves, &camadas), None);
        assert_eq!(camada_da_origem::<u32>(7, &[], &[]), None);
    }

    #[test]
    fn o_lado_cai_ate_caber_no_teto() {
        // 2 cores + 2 normais a 2048: 4 x 22,4 MiB = ~89,5 MiB.
        let b = bytes_dos_arrays(2048, 2, 2);
        assert_eq!(b, 4 * mips::bytes_da_cadeia(2048));
        assert_eq!(escolher_lado(2048, 2, 2, b), 2048);
        assert_eq!(escolher_lado(2048, 2, 2, b - 1), 1024);
        assert_eq!(escolher_lado(2048, 5, 5, 100 * 1024 * 1024), 1024);
        // Só fotos: o array de normais é de 1 x 1 e não pesa.
        assert_eq!(
            bytes_dos_arrays(2048, 2, 0),
            2 * mips::bytes_da_cadeia(2048) + 2 * 4
        );
        // Teto minúsculo: não passa de 64.
        assert_eq!(escolher_lado(2048, 5, 5, 1), 64);
        // Pedido fora da faixa.
        assert_eq!(escolher_lado(100_000, 1, 1, u64::MAX), 2048);
        assert_eq!(escolher_lado(0, 1, 1, u64::MAX), 64);
    }

    #[test]
    fn fontes_diferentes_tem_chaves_diferentes() {
        let a = FonteTextura::Gerada(madeira());
        let b = FonteTextura::Imagem(ImagemDoCatalogo::nova(vec![1, 2, 3]));
        let c = FonteTextura::Imagem(ImagemDoCatalogo::nova(vec![1, 2, 4]));
        assert_ne!(a.chave(), b.chave());
        assert_ne!(b.chave(), c.chave());
        assert_eq!(
            b.chave(),
            FonteTextura::Imagem(ImagemDoCatalogo::nova(vec![1, 2, 3])).chave()
        );
    }

    /// PNG de `w × h` com um valor de cinza só.
    fn png_cinza(w: u32, h: u32, v: u8) -> Vec<u8> {
        let mut img = image::RgbaImage::new(w, h);
        for p in img.pixels_mut() {
            *p = image::Rgba([v, v, v, 255]);
        }
        let mut s = std::io::Cursor::new(Vec::new());
        img.write_to(&mut s, image::ImageFormat::Png).unwrap();
        s.into_inner()
    }

    #[test]
    fn a_rugosidade_do_mapa_vai_inteira_para_o_alfa() {
        // Com mapa, o alfa é a própria rugosidade (sem a base do material): cada tom de cinza cai
        // no alfa com a precisão de 1/255 e nenhum valor satura (antes, com base 0,4, o mapa
        // acima de 0,8 saturava).
        for v in [0u8, 1, 40, 127, 128, 200, 254, 255] {
            let mapas = MapasFoto {
                relevo: None,
                rugosidade: Some(MapaDeRugosidade {
                    imagem: ImagemDoCatalogo::nova(png_cinza(8, 8, v)),
                }),
            };
            let f =
                foto_para_gpu(&ImagemDoCatalogo::nova(png_cinza(8, 8, 200)), &mapas, 64).unwrap();
            assert!(f.rugosidade_absoluta);
            assert!(
                f.cor
                    .dados
                    .chunks(4)
                    .all(|p| (i32::from(p[3]) - i32::from(v)).abs() <= 1),
                "mapa {v} -> alfa {:?}",
                &f.cor.dados[..4]
            );
            // A cor não muda com o mapa (a reamostragem de uma imagem lisa pode arredondar 1).
            assert!(
                f.cor
                    .dados
                    .chunks(4)
                    .all(|p| (i32::from(p[0]) - 200).abs() <= 1)
            );
        }
        // Sem mapa, a rugosidade é a neutra de sempre (alfa 128) e a foto não tem relevo.
        let f = foto_para_gpu(
            &ImagemDoCatalogo::nova(png_cinza(8, 8, 200)),
            &MapasFoto::default(),
            64,
        )
        .unwrap();
        assert!(f.cor.dados.chunks(4).all(|p| p[3] == 128));
        assert!(f.relevo.is_none());
        assert!(!f.rugosidade_absoluta);
    }

    #[test]
    fn a_chave_com_mapa_de_rugosidade_depende_do_mapa_so() {
        // Sem a base na chave, a mesma foto com o mesmo mapa é uma camada só; outro mapa, outra
        // camada; e com mapa é outra camada que a foto sem mapa.
        let foto = png_cinza(8, 8, 200);
        let com = |v: u8| {
            let mut t = TexturaCena::foto(foto.clone(), [600.0, 600.0]);
            t.mapas = MapasFoto {
                relevo: None,
                rugosidade: Some(MapaDeRugosidade {
                    imagem: ImagemDoCatalogo::nova(png_cinza(8, 8, v)),
                }),
            };
            t
        };
        assert_eq!(com(10).chave(), com(10).chave());
        assert_ne!(com(10).chave(), com(200).chave());
        assert_ne!(
            com(10).chave(),
            TexturaCena::foto(foto.clone(), [600.0, 600.0]).chave()
        );
    }

    #[test]
    fn o_relevo_e_o_mapa_que_nao_decodifica_ficam_de_fora_sem_panico() {
        let ruim = ImagemDoCatalogo::nova(b"lixo".to_vec());
        let mapas = MapasFoto {
            relevo: Some(ruim.clone()),
            rugosidade: Some(MapaDeRugosidade { imagem: ruim }),
        };
        let f = foto_para_gpu(&ImagemDoCatalogo::nova(png_cinza(8, 8, 200)), &mapas, 64).unwrap();
        assert!(f.relevo.is_none());
        assert!(!f.rugosidade_absoluta);
        assert!(f.cor.dados.chunks(4).all(|p| p[3] == 128));
        // A própria foto ruim continua sendo erro (a textura cai na cor do material).
        let foto_ruim = ImagemDoCatalogo::nova(b"lixo".to_vec());
        assert!(foto_para_gpu(&foto_ruim, &mapas, 64).is_err());
    }

    #[test]
    fn o_relevo_da_foto_ganha_camada_de_normal_e_so_com_a_opcao_ligada() {
        let relevo = ImagemDoCatalogo::nova(png_cinza(8, 8, 128));
        let mut com = TexturaCena::foto(png_cinza(8, 8, 200), [600.0, 600.0]);
        com.mapas.relevo = Some(relevo);
        let sem = TexturaCena::foto(png_cinza(8, 8, 200), [600.0, 600.0]);
        let cena = vec![com.clone(), sem.clone()];
        // Com o relevo: duas cores (a foto com relevo e a sem) e uma normal.
        assert_eq!(camadas_necessarias(&cena, 256), (2, 1));
        // Desligada: a foto volta a ser só a cor, e as duas são a mesma textura.
        let desligada = texturas_efetivas(&cena, false);
        assert_eq!(camadas_necessarias(&desligada, 256), (1, 0));
        assert!(matches!(desligada, Cow::Owned(_)));
        assert_eq!(desligada[0].chave(), sem.chave());
        // Sem nenhum mapa na cena, não copia nada.
        let chave_sem = sem.chave();
        let so_cor = [sem];
        assert!(matches!(
            texturas_efetivas(&so_cor, false),
            Cow::Borrowed(_)
        ));
        // A chave com o relevo é outra; a de uma foto sem mapa é a de antes.
        assert_ne!(com.chave(), chave_sem);
        assert_eq!(chave_sem, so_cor[0].fonte.chave());
    }

    /// PNG de `w × h` com uma cor só (RGBA).
    fn png_de_cor(w: u32, h: u32, c: [u8; 4]) -> Vec<u8> {
        let mut img = image::RgbaImage::new(w, h);
        for p in img.pixels_mut() {
            *p = image::Rgba(c);
        }
        let mut s = std::io::Cursor::new(Vec::new());
        img.write_to(&mut s, image::ImageFormat::Png).unwrap();
        s.into_inner()
    }

    #[test]
    fn o_vermelho_do_relevo_entra_invertido_e_o_verde_nao() {
        // Sem a inversão o vermelho 40 chegaria como 40; com ela, 255 − 40 = 215. O verde (200) e
        // o azul (185) não mudam. A cor (40, 200, 185) é um vetor unitário (a redução renormaliza a
        // média, então um vetor fora do módulo 1 não sai igual). A foto é só a cor.
        let mapas = MapasFoto {
            relevo: Some(ImagemDoCatalogo::nova(png_de_cor(
                8,
                8,
                [40, 200, 185, 255],
            ))),
            rugosidade: None,
        };
        let f = foto_para_gpu(&ImagemDoCatalogo::nova(png_cinza(8, 8, 200)), &mapas, 64).unwrap();
        let relevo = f.relevo.expect("o relevo lê");
        for p in relevo.dados.chunks(4) {
            assert!((i32::from(p[0]) - 215).abs() <= 1, "R {}", p[0]);
            assert!((i32::from(p[1]) - 200).abs() <= 1, "G {}", p[1]);
            assert!((i32::from(p[2]) - 185).abs() <= 1, "B {}", p[2]);
        }
    }

    #[test]
    fn normais_opostas_reduzidas_no_relevo_da_foto_viram_a_normal_plana() {
        // Xadrez de normais opostas (±0,6 em x, −x em y, z = 0,8) de 128 para 64 (2×). A média dos
        // vetores é (0, 0, 0,8), renormalizada (0, 0, 1): bytes (128, 128, 255). Com o vermelho
        // invertido na camada, o R sai 127.
        let s = 0.6_f32;
        let z = (1.0 - s * s).sqrt();
        let cod = |c: f32| ((c * 0.5 + 0.5) * 255.0).round() as u8;
        let mut img = image::RgbaImage::new(128, 128);
        for (x, y, p) in img.enumerate_pixels_mut() {
            let sx = if (x + y) % 2 == 0 { s } else { -s };
            *p = image::Rgba([cod(sx), cod(-sx), cod(z), 255]);
        }
        let mut bytes = std::io::Cursor::new(Vec::new());
        img.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
        let mapas = MapasFoto {
            relevo: Some(ImagemDoCatalogo::nova(bytes.into_inner())),
            rugosidade: None,
        };
        let f = foto_para_gpu(&ImagemDoCatalogo::nova(png_cinza(8, 8, 200)), &mapas, 64).unwrap();
        let relevo = f.relevo.expect("o relevo lê");
        assert!(
            relevo.dados.chunks(4).all(|p| {
                (i32::from(p[0]) - 127).abs() <= 1
                    && (i32::from(p[1]) - 128).abs() <= 1
                    && p[2] >= 254
            }),
            "{:?}",
            &relevo.dados[..4]
        );
    }

    #[test]
    fn o_limite_de_memoria_reduz_o_lado_quando_o_relevo_pesa() {
        // 30 materiais com cor e relevo (no lado 1K, a qualidade da vista) cabem ao lado 1K num
        // orçamento de 30 + 30 camadas; com um teto um pouco menor, o lado cai para 512.
        let (cor, normal) = (30u32, 30u32);
        let b = bytes_dos_arrays(1024, cor, normal);
        assert_eq!(escolher_lado(1024, cor, normal, b), 1024);
        assert_eq!(escolher_lado(1024, cor, normal, b - 1), 512);
        // E o mesmo conjunto sem relevo: as cores e um array de normais de 1 x 1.
        assert_eq!(
            bytes_dos_arrays(1024, cor, 0),
            u64::from(cor) * mips::bytes_da_cadeia(1024) + 2 * mips::bytes_da_cadeia(1)
        );
    }
}
