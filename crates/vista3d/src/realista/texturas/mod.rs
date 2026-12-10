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
//! - **normal**: `Rgba8Unorm`, só para as texturas que têm relevo (as fotos não têm); sem nenhuma
//!   textura com relevo o array é de 1 x 1.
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

use std::collections::HashMap;
use std::sync::Arc;

use modelo::PadraoMaterial;

pub use geradas::{LADO_MAXIMO, LADO_MINIMO, MapasBase, gerar, tamanho_padrao_mm};
pub use imagem::{ErroImagem, ImagemRgba8};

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
}

impl TexturaCena {
    /// Textura gerada com o tamanho físico padrão do padrão.
    pub fn gerada(padrao: PadraoMaterial) -> Self {
        let tamanho_mm = tamanho_padrao_mm(&padrao);
        TexturaCena {
            fonte: FonteTextura::Gerada(padrao),
            tamanho_mm,
            da_decoracao: false,
        }
    }

    /// Foto do catálogo cobrindo `tamanho_mm`.
    pub fn foto(bytes: impl Into<Arc<[u8]>>, tamanho_mm: [f32; 2]) -> Self {
        Self::de_imagem(ImagemDoCatalogo::nova(bytes), tamanho_mm)
    }

    /// Uma imagem já pronta (com a chave), cobrindo `tamanho_mm`.
    pub fn de_imagem(imagem: ImagemDoCatalogo, tamanho_mm: [f32; 2]) -> Self {
        TexturaCena {
            fonte: FonteTextura::Imagem(imagem),
            tamanho_mm,
            da_decoracao: false,
        }
    }

    /// A imagem de um modelo importado: cobre 1 mm (os UV normalizados da malha valem como estão).
    pub fn de_decoracao(imagem: ImagemDoCatalogo) -> Self {
        TexturaCena {
            da_decoracao: true,
            ..Self::de_imagem(imagem, [1.0, 1.0])
        }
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
    let lado = lado
        .clamp(LADO_MINIMO, LADO_MAXIMO)
        .next_power_of_two()
        .min(LADO_MAXIMO);
    let mut q = self::imagem::reamostrar(decodificada, lado, lado);
    for p in q.dados.chunks_mut(4) {
        p[3] = 128;
    }
    q
}

/// A camada de um conjunto anterior (`chaves_origem`, `camadas_origem` na mesma ordem) que tem a
/// foto de chave `chave`: ela pode ser copiada na GPU, sem decodificar a imagem de novo.
pub fn camada_da_origem(
    chave: u64,
    chaves_origem: &[u64],
    camadas_origem: &[Option<u32>],
) -> Option<u32> {
    let j = chaves_origem.iter().position(|c| *c == chave)?;
    *camadas_origem.get(j)?
}

/// Imagens do catálogo já decodificadas (≤ 2048 de lado), por chave.
#[derive(Default)]
pub struct CacheImagens {
    mapa: HashMap<u64, Result<Arc<ImagemRgba8>, ErroImagem>>,
}

impl CacheImagens {
    pub fn obter(&mut self, i: &ImagemDoCatalogo) -> Result<Arc<ImagemRgba8>, ErroImagem> {
        self.mapa
            .entry(i.chave)
            .or_insert_with(|| imagem::decodificar(&i.bytes).map(Arc::new))
            .clone()
    }

    /// Deixa só as imagens de `em_uso`.
    pub fn podar(&mut self, em_uso: &[u64]) {
        self.mapa.retain(|k, _| em_uso.contains(k));
    }

    pub fn bytes(&self) -> u64 {
        self.mapa
            .values()
            .filter_map(|r| r.as_ref().ok())
            .map(|i| i.dados.len() as u64)
            .sum()
    }
}

/// Quantas camadas os arrays de uma cena pedem: `(cor, normal)`, contando cada fonte uma vez (as
/// repetidas dividem a camada) e só as geradas têm normal. Acima de `maximo` camadas de cor o
/// resto fica sem textura.
pub fn camadas_necessarias<'a>(
    texturas: impl IntoIterator<Item = &'a TexturaCena>,
    maximo: usize,
) -> (u32, u32) {
    let mut vistas: Vec<u64> = Vec::new();
    let mut normais = 0u32;
    for t in texturas {
        let k = t.fonte.chave();
        if vistas.contains(&k) || vistas.len() >= maximo {
            continue;
        }
        vistas.push(k);
        if matches!(t.fonte, FonteTextura::Gerada(_)) {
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
        assert_eq!(camada_da_origem(7, &[], &[]), None);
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
}
