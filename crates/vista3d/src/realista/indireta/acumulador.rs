//! A acumulação **progressiva**: soma amostras por pixel a um [`Acumulador`] e permite continuar
//! de onde parou, em várias threads, com cancelamento.
//!
//! # O contrato
//!
//! - [`Acumulador`] guarda a **soma** (não a média) das amostras de cada pixel (cd/m², sem
//!   exposição) e a contagem [`amostras`](Acumulador::amostras), igual para todos os pixels.
//! - [`acumular`] soma até `n` amostras por pixel, **uma amostra de cada vez, em toda a imagem**
//!   (uma "passada"): cada passada é calculada num bloco à parte e só entra na soma se terminou
//!   inteira. Cancelar no meio de uma passada a descarta, e o acumulador continua consistente
//!   (todos os pixels com a mesma contagem). Devolve quantas passadas entraram.
//! - O índice da amostra que vai para o sorteio é `primeira_amostra + amostras`: continuar uma
//!   imagem dá **exatamente** o resultado de ter feito tudo de uma vez (cada pixel soma suas
//!   amostras sempre na mesma ordem).
//! - O resultado não depende do número de threads: o sorteio de um pixel só depende de
//!   `(pixel, amostra)` e cada pixel de cada passada é calculado por uma thread só.
//! - Duas imagens **independentes** (para medir o ruído pela diferença entre elas) usam
//!   [`Acumulador::a_partir_da_amostra`] com faixas de amostras diferentes.
//!
//! # Threads
//!
//! `std::thread::scope` com faixas de [`LINHAS_POR_FAIXA`] linhas tiradas de uma fila comum, sem
//! `rayon` (o projeto o evita de propósito; ver o `Cargo.toml` da raiz). `fios = 0` usa
//! `std::thread::available_parallelism`. A cancelamento é conferido a cada faixa (milissegundos).

use std::sync::Mutex;

use super::caminho::ContextoDoCaminho;
use super::vetor::{V, somar};
use crate::realista::tom::{agx, codificar_srgb, fator_de_exposicao};

/// Linhas por faixa de trabalho.
pub const LINHAS_POR_FAIXA: usize = 4;

/// A soma das amostras de cada pixel.
#[derive(Clone, Debug, PartialEq)]
pub struct Acumulador {
    largura: u32,
    altura: u32,
    primeira_amostra: u32,
    amostras: u32,
    indireta: Vec<V>,
    direta: Option<Vec<V>>,
}

impl Acumulador {
    /// Um acumulador vazio. `com_direta` guarda também a soma da luz direta da CPU (ver
    /// [`OpcoesCaminho::com_direta`](super::caminho::OpcoesCaminho::com_direta)).
    pub fn novo(largura: u32, altura: u32, com_direta: bool) -> Self {
        let n = largura.max(1) as usize * altura.max(1) as usize;
        Acumulador {
            largura: largura.max(1),
            altura: altura.max(1),
            primeira_amostra: 0,
            amostras: 0,
            indireta: vec![[0.0; 3]; n],
            direta: com_direta.then(|| vec![[0.0; 3]; n]),
        }
    }

    /// Os índices de amostra deste acumulador começam em `primeira` (para duas imagens
    /// independentes).
    pub fn a_partir_da_amostra(mut self, primeira: u32) -> Self {
        self.primeira_amostra = primeira;
        self
    }

    pub fn largura(&self) -> u32 {
        self.largura
    }

    pub fn altura(&self) -> u32 {
        self.altura
    }

    /// Amostras por pixel acumuladas.
    pub fn amostras(&self) -> u32 {
        self.amostras
    }

    /// O índice da primeira amostra (ver [`a_partir_da_amostra`](Self::a_partir_da_amostra)).
    pub fn primeira_amostra(&self) -> u32 {
        self.primeira_amostra
    }

    /// Esvazia (a câmera ou a cena mudou): zera as somas e a contagem.
    pub fn reiniciar(&mut self) {
        self.amostras = 0;
        self.indireta.fill([0.0; 3]);
        if let Some(d) = &mut self.direta {
            d.fill([0.0; 3]);
        }
    }

    /// A soma bruta de cada pixel (linha por linha).
    pub fn soma_indireta(&self) -> &[V] {
        &self.indireta
    }

    fn media(soma: &[V], amostras: u32) -> Vec<V> {
        let k = 1.0 / amostras.max(1) as f32;
        soma.iter()
            .map(|p| [p[0] * k, p[1] * k, p[2] * k])
            .collect()
    }

    /// A radiância indireta média de cada pixel (cd/m², sem exposição).
    pub fn imagem_indireta(&self) -> Vec<V> {
        Self::media(&self.indireta, self.amostras)
    }

    /// A luz direta média da CPU, se foi pedida.
    pub fn imagem_direta(&self) -> Option<Vec<V>> {
        self.direta.as_ref().map(|d| Self::media(d, self.amostras))
    }

    /// Direta + indireta (a imagem de inspeção da CPU), se a direta foi pedida.
    pub fn imagem_soma(&self) -> Option<Vec<V>> {
        let d = self.imagem_direta()?;
        Some(
            d.iter()
                .zip(self.imagem_indireta())
                .map(|(a, b)| somar(*a, b))
                .collect(),
        )
    }
}

/// Quantas threads usar quando `fios` é 0.
pub fn fios_automaticos() -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get())
}

/// Soma até `amostras` amostras por pixel a `acc`. Devolve quantas passadas entraram (menos que
/// `amostras` só se `parar` mandou parar). Ver o [módulo](self).
///
/// # Panics
///
/// Se o acumulador não tem o tamanho da imagem do contexto.
pub fn acumular(
    ctx: &ContextoDoCaminho<'_>,
    acc: &mut Acumulador,
    amostras: u32,
    fios: usize,
    parar: &(dyn Fn() -> bool + Sync),
) -> u32 {
    assert!(
        acc.largura == ctx.largura && acc.altura == ctx.altura,
        "o acumulador ({}x{}) não tem o tamanho da imagem do contexto ({}x{})",
        acc.largura,
        acc.altura,
        ctx.largura,
        ctx.altura
    );
    let com_direta = acc.direta.is_some();
    let fios = if fios == 0 { fios_automaticos() } else { fios };
    let mut passe_ind = vec![[0.0f32; 3]; acc.indireta.len()];
    let mut passe_dir = if com_direta {
        vec![[0.0f32; 3]; acc.indireta.len()]
    } else {
        Vec::new()
    };
    let mut feitas = 0;
    while feitas < amostras {
        if parar() {
            break;
        }
        let amostra = acc.primeira_amostra.wrapping_add(acc.amostras);
        let completa = passada(
            ctx,
            amostra,
            fios,
            parar,
            &mut passe_ind,
            if com_direta {
                Some(&mut passe_dir)
            } else {
                None
            },
        );
        if !completa {
            break;
        }
        for (a, p) in acc.indireta.iter_mut().zip(&passe_ind) {
            *a = somar(*a, *p);
        }
        if let Some(d) = &mut acc.direta {
            for (a, p) in d.iter_mut().zip(&passe_dir) {
                *a = somar(*a, *p);
            }
        }
        acc.amostras += 1;
        feitas += 1;
    }
    feitas
}

/// Uma passada: a amostra `amostra` de todos os pixels, em `saida_ind` (e `saida_dir`). `false` se
/// cancelada no meio (as saídas ficam pela metade e devem ser descartadas).
fn passada(
    ctx: &ContextoDoCaminho<'_>,
    amostra: u32,
    fios: usize,
    parar: &(dyn Fn() -> bool + Sync),
    saida_ind: &mut [V],
    saida_dir: Option<&mut Vec<V>>,
) -> bool {
    let largura = ctx.largura as usize;
    let faixa = largura * LINHAS_POR_FAIXA;
    // As faixas das duas saídas andam juntas (a mesma linha em cada uma).
    let faixas_ind = saida_ind.chunks_mut(faixa);
    let faixas_dir: Vec<Option<&mut [V]>> = match saida_dir {
        Some(d) => d.chunks_mut(faixa).map(Some).collect(),
        None => (0..faixas_ind.len()).map(|_| None).collect(),
    };
    let fila = Mutex::new(faixas_ind.zip(faixas_dir).enumerate());
    let cancelada = std::sync::atomic::AtomicBool::new(false);
    let fios = fios.clamp(1, 256);
    let trabalho = || {
        loop {
            if cancelada.load(std::sync::atomic::Ordering::Relaxed) {
                return;
            }
            if parar() {
                cancelada.store(true, std::sync::atomic::Ordering::Relaxed);
                return;
            }
            let Some((i, (ind, mut dir))) = fila.lock().unwrap_or_else(|e| e.into_inner()).next()
            else {
                return;
            };
            let y0 = i * LINHAS_POR_FAIXA;
            for (k, pixel) in ind.iter_mut().enumerate() {
                let (x, y) = ((k % largura) as u32, (y0 + k / largura) as u32);
                let a = ctx.amostra(x, y, amostra);
                *pixel = a.indireta;
                if let Some(d) = dir.as_deref_mut() {
                    d[k] = a.direta;
                }
            }
        }
    };
    if fios == 1 {
        trabalho();
    } else {
        std::thread::scope(|escopo| {
            for _ in 0..fios {
                escopo.spawn(trabalho);
            }
        });
    }
    !cancelada.load(std::sync::atomic::Ordering::Relaxed)
}

/// A imagem HDR (linear, cd/m²) em 8 bits sRGB com a exposição `ev` e a curva AgX da fase A
/// (`tom.rs`), três bytes por pixel (RGB).
pub fn imagem_para_rgb8(imagem: &[V], ev: f32) -> Vec<u8> {
    let fator = fator_de_exposicao(ev);
    let mut saida = Vec::with_capacity(imagem.len() * 3);
    for p in imagem {
        let c = agx([p[0] * fator, p[1] * fator, p[2] * fator]);
        for v in c {
            saida.push((codificar_srgb(v) * 255.0 + 0.5) as u8);
        }
    }
    saida
}

/// Grava a imagem HDR como PNG (ver [`imagem_para_rgb8`]).
pub fn gravar_png(
    caminho: &std::path::Path,
    largura: u32,
    altura: u32,
    imagem: &[V],
    ev: f32,
) -> Result<(), image::ImageError> {
    image::save_buffer(
        caminho,
        &imagem_para_rgb8(imagem, ev),
        largura,
        altura,
        image::ColorType::Rgb8,
    )
}
