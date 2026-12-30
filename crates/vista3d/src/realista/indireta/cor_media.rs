//! A **cor média** (linear) das texturas, para o material do rebatimento (B3b).
//!
//! O ponto visível usa o albedo com textura do G-buffer da fase A, mas os pontos **seguintes** do
//! caminho (a luz que bate numa parede de madeira e volta) não têm uv nem textura na BVH: valem a
//! cor média da textura, que é a que a luz de baixa frequência enxerga. Antes valia a `cor_base`
//! (a cor de reserva), que nada garante ser a média.
//!
//! # O que se calcula
//!
//! A fase A, com textura, usa **só** a cor da textura (sem multiplicar pela `cor_base`: ela é a cor de
//! reserva de quando a textura não pode ser lida) e a rugosidade do material vezes o fator guardado
//! no alfa dela (`carrega_material` do `shader.wgsl`). Então a cor média é a média **em luz linear**
//! dos texels da textura (a média em sRGB escurece: um xadrez preto e branco dá 0,5 linear, não os
//! 0,21 de um sRGB de 128) e o fator de rugosidade médio é a média do alfa (128 = 1).
//!
//! - **Gerada por código**: o gerador de referência em Rust ([`gerar`]) numa grade de
//!   [`LADO_DA_GRADE`] × [`LADO_DA_GRADE`] (a mesma fórmula que o gerador WGSL desenha, conferida em
//!   `texturas_gpu`; a média dos mips da GPU é a média desses texels em luz linear).
//! - **Foto do catálogo**: a média de todos os pixels decodificados (a foto já vem reduzida a no
//!   máximo 2048 de lado, em média de área em luz linear, e a fase A a estica para um quadrado do
//!   mesmo jeito: a média não muda). O alfa da foto é 128 na fase A (rugosidade neutra).
//!
//! # Cache
//!
//! Por **fonte** (a chave de conteúdo/parâmetros da textura, a mesma do cache da GPU), no processo
//! inteiro: a BVH é refeita a cada mudança da cena e a média de uma textura não muda. Uma textura
//! que não pode ser lida (foto ruim) também fica guardada (`None`) e a aparência cai na `cor_base`,
//! como a fase A.
//!
//! # Outros usos
//!
//! A mesma média dá a cor de um material sem cor cadastrada na Maquete e no painel do Pintar
//! (`cor_na_cena`, em `cena/materiais.rs`): a média da foto, em luz linear, volta para sRGB ao guardar
//! ([`cor_srgb`]). O preparo (`preparar_cores_das_fotos`, em `cena/materiais.rs`) enche este cache ao abrir o projeto, para
//! a primeira montagem não ler as fotos uma a uma.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use crate::realista::texturas::mips::{linear_para_srgb8, srgb8_para_linear};
use crate::realista::texturas::{FonteTextura, TexturaCena, gerar, imagem};

/// O lado da grade em que as texturas geradas são avaliadas. 512 dá um texel de ~2 mm nas peças de
/// 1,2 m (o rejunte de 2 a 3 mm do azulejo ainda entra na média) e custa dezenas de milissegundos,
/// uma vez por textura por processo.
pub const LADO_DA_GRADE: u32 = 512;

/// A cor média e o fator médio de rugosidade de uma textura.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CorMedia {
    /// Cor média, **linear**.
    pub base: [f32; 3],
    /// Média do fator de rugosidade (o alfa da textura: 128 = 1).
    pub fator_de_rugosidade: f32,
}

/// A média, em luz linear, de uma imagem RGBA8 (sRGB, com o fator de rugosidade no alfa).
pub fn media_de_rgba8(dados: &[u8]) -> CorMedia {
    let n = (dados.len() / 4).max(1) as f64;
    let mut soma = [0.0f64; 3];
    let mut alfa = 0.0f64;
    for p in dados.as_chunks::<4>().0 {
        for c in 0..3 {
            soma[c] += f64::from(srgb8_para_linear(p[c]));
        }
        alfa += f64::from(p[3]);
    }
    CorMedia {
        base: [
            (soma[0] / n) as f32,
            (soma[1] / n) as f32,
            (soma[2] / n) as f32,
        ],
        fator_de_rugosidade: (alfa / n / 128.0) as f32,
    }
}

/// Calcula (sem cache) a cor média de uma fonte, ou `None` se não pôde ser lida.
pub fn calcular(fonte: &FonteTextura) -> Option<CorMedia> {
    match fonte {
        FonteTextura::Gerada(padrao) => Some(media_de_rgba8(&gerar(padrao, LADO_DA_GRADE).cor)),
        FonteTextura::Imagem(i) => {
            let img = imagem::decodificar(&i.bytes).ok()?;
            let mut m = media_de_rgba8(&img.dados);
            // A fase A grava 128 no alfa de toda foto (a rugosidade do material).
            m.fator_de_rugosidade = 1.0;
            Some(m)
        }
    }
}

/// O cache: a chave da fonte da textura → a média (ou `None`, se não pôde ser lida).
pub type CacheDeCores = Mutex<HashMap<u64, Option<CorMedia>>>;

static CACHE: OnceLock<CacheDeCores> = OnceLock::new();

/// A cor média da textura, do cache do processo (calculada na primeira vez).
pub fn cor_media(textura: &TexturaCena) -> Option<CorMedia> {
    cor_media_em(CACHE.get_or_init(Default::default), textura, &calcular)
}

/// A cor média da textura em sRGB de 8 bits por canal, para a cor de uma aparência (a média é em luz
/// linear; só volta para sRGB ao guardar). `None` se a textura não pôde ser lida.
pub fn cor_srgb(textura: &TexturaCena) -> Option<[u8; 3]> {
    cor_media(textura).map(|m| m.base.map(linear_para_srgb8))
}

/// [`cor_media`] com o cache e a conta dados (os testes passam um cache local e uma conta que
/// conta as chamadas).
pub fn cor_media_em(
    cache: &CacheDeCores,
    textura: &TexturaCena,
    conta: &dyn Fn(&FonteTextura) -> Option<CorMedia>,
) -> Option<CorMedia> {
    let chave = textura.fonte.chave();
    if let Some(m) = cache.lock().unwrap_or_else(|e| e.into_inner()).get(&chave) {
        return *m;
    }
    // Sem segurar o travão durante a conta (uma foto grande leva dezenas de ms): na pior das
    // hipóteses duas threads calculam o mesmo valor e a segunda sobrescreve com o mesmo número.
    let m = conta(&textura.fonte);
    cache
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(chave, m);
    m
}
