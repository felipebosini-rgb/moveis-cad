//! Texturas do modo Realista: **geradas por código** ([`geradas`]) ou **fotos do catálogo**
//! ([`imagem`]), com cor, mapa de normais e rugosidade, mipmaps feitos na CPU ([`mips`]) e um
//! cache por (fonte, resolução) para gerar cada uma uma vez só.
//!
//! # Formato
//!
//! Cada textura é **quadrada** (`lado` × `lado`, potência de dois) e cobre `tamanho_mm` no mundo
//! (a vista calcula os UV em mm; ver [`crate::cena::MalhaMundo::uvs`]). Na GPU as texturas formam
//! dois arrays (D2Array, todas do mesmo lado, até 256 camadas no WebGL2):
//!
//! - **cor + rugosidade**: `Rgba8UnormSrgb`; o alfa (linear) é o fator de rugosidade (128 = a do
//!   material);
//! - **normal**: `Rgba8Unorm`, só para as texturas que têm relevo (as fotos não têm).
//!
//! # Orçamento
//!
//! A memória é `(camadas de cor + camadas de normal) × 4/3 × lado² × 4` bytes. O `lado` pedido
//! pela qualidade cai sozinho (2048 → 1024 → 512 …) até caber no teto configurável
//! ([`escolher_lado`]).

pub mod geradas;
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
/// longo do veio).
#[derive(Clone, Debug, PartialEq)]
pub struct TexturaCena {
    pub fonte: FonteTextura,
    pub tamanho_mm: [f32; 2],
}

impl TexturaCena {
    /// Textura gerada com o tamanho físico padrão do padrão.
    pub fn gerada(padrao: PadraoMaterial) -> Self {
        let tamanho_mm = tamanho_padrao_mm(&padrao);
        TexturaCena {
            fonte: FonteTextura::Gerada(padrao),
            tamanho_mm,
        }
    }

    /// Foto do catálogo cobrindo `tamanho_mm`.
    pub fn foto(bytes: impl Into<Arc<[u8]>>, tamanho_mm: [f32; 2]) -> Self {
        TexturaCena {
            fonte: FonteTextura::Imagem(ImagemDoCatalogo::nova(bytes)),
            tamanho_mm,
        }
    }
}

/// Uma textura pronta na CPU: a cadeia completa de mipmaps (níveis concatenados, do maior ao
/// menor), cor com rugosidade no alfa e, se há relevo, o normal.
#[derive(Clone, Debug, PartialEq)]
pub struct TexturaCpu {
    pub lado: u32,
    pub cor: Vec<u8>,
    pub normal: Option<Vec<u8>>,
}

impl TexturaCpu {
    /// Bytes de CPU (e de GPU: são os mesmos).
    pub fn bytes(&self) -> u64 {
        (self.cor.len() + self.normal.as_ref().map_or(0, Vec::len)) as u64
    }

    /// O nível `n` de uma cadeia concatenada: `(lado do nível, fatia de bytes)`.
    pub fn nivel_de(cadeia: &[u8], lado: u32, n: u32) -> (u32, &[u8]) {
        let mut inicio = 0usize;
        for k in 0..n {
            let l = (lado >> k).max(1) as usize;
            inicio += l * l * 4;
        }
        let l = (lado >> n).max(1);
        let tam = (l * l * 4) as usize;
        (l, &cadeia[inicio..inicio + tam])
    }
}

fn cadeia(base: Vec<u8>, lado: u32, normal: bool) -> Vec<u8> {
    let niveis = mips::niveis_da_cadeia(lado);
    let mut tudo = Vec::with_capacity(mips::bytes_da_cadeia(lado) as usize);
    let mut atual = base;
    let mut l = lado;
    tudo.extend_from_slice(&atual);
    for _ in 1..niveis {
        atual = if normal {
            mips::reduzir_normal(&atual, l)
        } else {
            mips::reduzir_cor(&atual, l)
        };
        l = (l / 2).max(1);
        tudo.extend_from_slice(&atual);
    }
    tudo
}

/// Monta a textura de `lado` × `lado` (potência de dois) com mipmaps. Uma foto é reduzida (ou
/// ampliada) para o quadrado, com o alfa em 128 (a rugosidade do material) e sem normal.
pub fn construir(
    fonte: &FonteTextura,
    lado: u32,
    imagens: &mut CacheImagens,
) -> Result<TexturaCpu, ErroImagem> {
    let lado = lado
        .clamp(LADO_MINIMO, LADO_MAXIMO)
        .next_power_of_two()
        .min(LADO_MAXIMO);
    match fonte {
        FonteTextura::Gerada(p) => {
            let m = gerar(p, lado);
            Ok(TexturaCpu {
                lado,
                cor: cadeia(m.cor, lado, false),
                normal: Some(cadeia(m.normal, lado, true)),
            })
        }
        FonteTextura::Imagem(i) => {
            let decodificada = imagens.obter(i)?;
            let mut q = imagem::reamostrar(&decodificada, lado, lado);
            for p in q.dados.chunks_mut(4) {
                p[3] = 128;
            }
            Ok(TexturaCpu {
                lado,
                cor: cadeia(q.dados, lado, false),
                normal: None,
            })
        }
    }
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

/// Chave de uma textura pronta no cache.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ChaveTextura {
    pub fonte: u64,
    pub lado: u32,
}

/// Cache das texturas prontas (CPU): gera cada (padrão + parâmetros + resolução) uma vez só.
#[derive(Default)]
pub struct CacheTexturas {
    mapa: HashMap<ChaveTextura, (u64, Arc<Result<TexturaCpu, ErroImagem>>)>,
    imagens: CacheImagens,
    contador: u64,
    /// Quantas texturas foram de fato **geradas** (não vieram do cache): para os testes.
    pub geracoes: u64,
}

impl CacheTexturas {
    /// A textura da fonte com `lado`, do cache ou gerada agora.
    pub fn obter(
        &mut self,
        fonte: &FonteTextura,
        lado: u32,
    ) -> Arc<Result<TexturaCpu, ErroImagem>> {
        let chave = ChaveTextura {
            fonte: fonte.chave(),
            lado,
        };
        self.contador += 1;
        let uso = self.contador;
        if let Some((u, t)) = self.mapa.get_mut(&chave) {
            *u = uso;
            return Arc::clone(t);
        }
        self.geracoes += 1;
        let t = Arc::new(construir(fonte, lado, &mut self.imagens));
        self.mapa.insert(chave, (uso, Arc::clone(&t)));
        t
    }

    /// Bytes que o cache segura (texturas e imagens decodificadas).
    pub fn bytes(&self) -> u64 {
        self.mapa
            .values()
            .filter_map(|(_, t)| t.as_ref().as_ref().ok())
            .map(TexturaCpu::bytes)
            .sum::<u64>()
            + self.imagens.bytes()
    }

    /// Solta as entradas **fora de `em_uso`**, das menos usadas às mais usadas recentemente, até
    /// o cache caber em `limite` bytes. O que está em uso nunca sai.
    pub fn podar(&mut self, em_uso: &[ChaveTextura], limite: u64) {
        while self.bytes() > limite {
            let candidata = self
                .mapa
                .iter()
                .filter(|(k, _)| !em_uso.contains(k))
                .min_by_key(|(_, (u, _))| *u)
                .map(|(k, _)| *k);
            match candidata {
                Some(k) => {
                    self.mapa.remove(&k);
                }
                None => break,
            }
        }
    }

    /// Solta as imagens decodificadas que nenhuma fonte de `em_uso` usa.
    pub fn podar_imagens(&mut self, em_uso: &[u64]) {
        self.imagens.podar(em_uso);
    }
}

/// Quantas camadas os arrays de uma cena pedem: `(cor, normal)`, contando cada fonte uma vez (as
/// repetidas dividem a camada) e só as geradas têm normal. Acima de `maximo` camadas de cor o
/// resto fica sem textura.
pub fn camadas_necessarias(texturas: &[TexturaCena], maximo: usize) -> (u32, u32) {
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
/// tem no mínimo 2 camadas, ver `memoria::CAMADAS_MINIMAS_DE_SOMBRA` para o motivo).
pub fn bytes_dos_arrays(lado: u32, camadas_cor: u32, camadas_normal: u32) -> u64 {
    u64::from(camadas_cor.max(2) + camadas_normal.max(2)) * mips::bytes_da_cadeia(lado)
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
    fn a_cadeia_de_mips_tem_todos_os_niveis_e_o_ultimo_e_um_texel() {
        let mut imagens = CacheImagens::default();
        let t = construir(&FonteTextura::Gerada(madeira()), 64, &mut imagens).unwrap();
        assert_eq!(t.cor.len() as u64, mips::bytes_da_cadeia(64));
        assert_eq!(
            t.normal.as_ref().unwrap().len() as u64,
            mips::bytes_da_cadeia(64)
        );
        let (l, ultimo) = TexturaCpu::nivel_de(&t.cor, 64, 6);
        assert_eq!((l, ultimo.len()), (1, 4));
        // O texel do último nível é a média da textura inteira: entre as duas cores do padrão.
        assert!(ultimo[0] > 138 && ultimo[0] < 218, "{ultimo:?}");
        // O nível 1 tem 32 x 32 e é a média em luz do nível 0: confere um texel à mão.
        let (l1, n1) = TexturaCpu::nivel_de(&t.cor, 64, 1);
        assert_eq!(l1, 32);
        let mut esperado = [0.0f32; 3];
        for (dx, dy) in [(0usize, 0usize), (1, 0), (0, 1), (1, 1)] {
            let i = (dy * 64 + dx) * 4;
            for (k, e) in esperado.iter_mut().enumerate() {
                *e += mips::srgb8_para_linear(t.cor[i + k]) / 4.0;
            }
        }
        for (k, e) in esperado.iter().enumerate() {
            assert_eq!(n1[k], mips::linear_para_srgb8(*e));
        }
    }

    #[test]
    fn o_cache_gera_cada_padrao_uma_vez_e_distingue_parametros_e_resolucao() {
        let mut c = CacheTexturas::default();
        let f = FonteTextura::Gerada(madeira());
        let a = c.obter(&f, 64);
        let b = c.obter(&f, 64);
        assert!(Arc::ptr_eq(&a, &b));
        assert_eq!(c.geracoes, 1);
        // Outra resolução e outra semente são entradas diferentes.
        c.obter(&f, 128);
        let mut outra = madeira();
        if let PadraoMaterial::Madeira { semente, .. } = &mut outra {
            *semente = 2;
        }
        c.obter(&FonteTextura::Gerada(outra), 64);
        assert_eq!(c.geracoes, 3);
    }

    #[test]
    fn podar_solta_o_menos_usado_fora_de_uso_e_nunca_o_que_esta_em_uso() {
        let mut c = CacheTexturas::default();
        let f1 = FonteTextura::Gerada(madeira());
        let f2 = FonteTextura::Gerada(PadraoMaterial::Concreto {
            cor: [100; 3],
            semente: 0,
        });
        c.obter(&f1, 64);
        c.obter(&f2, 64);
        let k1 = ChaveTextura {
            fonte: f1.chave(),
            lado: 64,
        };
        // Limite zero: sai o que não está em uso, fica a textura em uso.
        c.podar(&[k1], 0);
        assert_eq!(c.mapa.len(), 1);
        assert!(c.mapa.contains_key(&k1));
        let g = c.geracoes;
        c.obter(&f1, 64);
        assert_eq!(c.geracoes, g, "a textura em uso continuou no cache");
    }

    #[test]
    fn foto_do_catalogo_vira_textura_sem_normal_e_com_rugosidade_neutra() {
        let mut png = std::io::Cursor::new(Vec::new());
        let mut img = image::RgbaImage::new(8, 4);
        for p in img.pixels_mut() {
            *p = image::Rgba([200, 100, 50, 255]);
        }
        img.write_to(&mut png, image::ImageFormat::Png).unwrap();
        let f = FonteTextura::Imagem(ImagemDoCatalogo::nova(png.into_inner()));
        let t = construir(&f, 32, &mut CacheImagens::default()).unwrap();
        assert!(t.normal.is_none());
        assert_eq!(&t.cor[..4], &[200, 100, 50, 128]);
        // Foto ruim: erro, sem pânico.
        let ruim = FonteTextura::Imagem(ImagemDoCatalogo::nova(b"lixo".to_vec()));
        assert!(construir(&ruim, 32, &mut CacheImagens::default()).is_err());
    }

    #[test]
    fn o_lado_cai_ate_caber_no_teto() {
        // 2 cores + 2 normais a 2048: 4 x 22,4 MiB = ~89,5 MiB.
        let b = bytes_dos_arrays(2048, 2, 2);
        assert_eq!(b, 4 * mips::bytes_da_cadeia(2048));
        assert_eq!(escolher_lado(2048, 2, 2, b), 2048);
        assert_eq!(escolher_lado(2048, 2, 2, b - 1), 1024);
        assert_eq!(escolher_lado(2048, 5, 5, 100 * 1024 * 1024), 1024);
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
