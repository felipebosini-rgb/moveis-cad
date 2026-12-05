//! A conta de memória de uma exportação, sem GPU (função pura, como `realista::memoria`).
//!
//! Serve para o programa avisar antes de alocar e para a bancada comparar com o medido. A
//! estimativa é do **maior bloco** (a GPU desenha um bloco por vez e reaproveita os alvos) mais o
//! que fica na memória do processo (a imagem inteira, os passes e os PNG).
//!
//! # O que conta
//!
//! GPU, por pixel do maior bloco:
//! - alvos do Realista: HDR, acúmulo, profundidade e GTAO ([`crate::realista::memoria`]);
//! - alvos do `Renderizador` (cor `Rgba8` + id `Rgba8` + profundidade 32 bits): 12 B/px;
//! - alvos dos passes (4 × `Rgba8` + profundidade 32 bits): 20 B/px, só com passes;
//! - leitura (buffer de cópia, uma região por vez): 4 B/px do conteúdo do bloco.
//!
//! CPU, por pixel da imagem inteira:
//! - a cor: 3 B/px;
//! - os passes: albedo 3 + profundidade 2 + normais 3 + ids 4 + materiais 2 + máscara 1 + grupos 1
//!   + contornos 1 = 17 B/px;
//! - os PNG já codificados: no pior caso (incompressível) o tamanho cru de cada arquivo, 3 + 2 + 3
//!   + 3 + 1 + 1 + 1 = 14 B/px com passes e 3 sem (na prática é uma fração disso).

use super::ErroExportacao;
use super::blocos::{margem_necessaria, planejar_blocos, validar_tamanho};
use crate::realista::OpcoesRealista;
use crate::realista::memoria::{ConteudoDaCena, MemoriaRealista, memoria_estimada_completa};
use crate::realista::render::BYTES_POR_PIXEL_DOS_PASSES;

/// Bytes por pixel dos alvos do `Renderizador` (cor, id e profundidade).
pub const BYTES_POR_PIXEL_DO_RENDERIZADOR: u64 = 4 + 4 + 4;
/// Bytes por pixel que a leitura da GPU guarda (RGBA de 8 bits do conteúdo do bloco).
pub const BYTES_POR_PIXEL_DA_LEITURA: u64 = 4;
/// Bytes por pixel da imagem final no processo (RGB de 8 bits).
pub const BYTES_POR_PIXEL_DA_COR: u64 = 3;
/// Bytes por pixel dos passes no processo (ver o cabeçalho).
pub const BYTES_POR_PIXEL_DOS_PASSES_NA_CPU: u64 = 3 + 2 + 3 + 4 + 2 + 1 + 1 + 1;
/// Bytes por pixel dos PNG no pior caso, com e sem os passes.
pub const BYTES_POR_PIXEL_DOS_PNG_COM_PASSES: u64 = 3 + 2 + 3 + 3 + 1 + 1 + 1;
pub const BYTES_POR_PIXEL_DOS_PNG_SO_COR: u64 = 3;

/// Memória de uma exportação, em bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MemoriaDaExportacao {
    /// Quantos blocos (1 = a imagem coube inteira).
    pub blocos: usize,
    /// O maior alvo desenhado `(largura, altura)`, margens incluídas.
    pub maior_alvo: (u32, u32),
    /// O Realista no maior alvo.
    pub gpu_realista: MemoriaRealista,
    /// Cor, id e profundidade do `Renderizador`.
    pub gpu_renderizador: u64,
    /// Alvos dos passes (zero sem passes).
    pub gpu_passes: u64,
    /// O buffer de leitura do maior conteúdo.
    pub gpu_leitura: u64,
    /// A imagem final no processo.
    pub cpu_cor: u64,
    /// Os passes no processo (zero sem passes).
    pub cpu_passes: u64,
    /// Os PNG codificados, no pior caso.
    pub cpu_png: u64,
}

impl MemoriaDaExportacao {
    pub fn gpu_total(&self) -> u64 {
        self.gpu_realista.total() + self.gpu_renderizador + self.gpu_passes + self.gpu_leitura
    }

    pub fn cpu_total(&self) -> u64 {
        self.cpu_cor + self.cpu_passes + self.cpu_png
    }

    pub fn total(&self) -> u64 {
        self.gpu_total() + self.cpu_total()
    }

    pub fn total_mib(&self) -> f64 {
        self.total() as f64 / (1024.0 * 1024.0)
    }
}

/// A memória de exportar `largura × altura` num dispositivo cujas texturas vão até
/// `limite_textura`, com as `opcoes`, para uma cena `cena`. `passes` diz se os passes para a IA vão
/// junto. Dá o mesmo erro que [`planejar_blocos`] para tamanhos inválidos.
pub fn memoria_da_exportacao(
    largura: u32,
    altura: u32,
    limite_textura: u32,
    opcoes: &OpcoesRealista,
    passes: bool,
    cena: &ConteudoDaCena,
) -> Result<MemoriaDaExportacao, ErroExportacao> {
    let (largura, altura) = validar_tamanho(largura, altura)?;
    let qualidade = opcoes.qualidade.validada(limite_textura);
    let margem = margem_necessaria(&qualidade, opcoes.oclusao_ambiente, altura);
    let blocos = planejar_blocos(largura, altura, limite_textura, margem)?;
    let maior_alvo = blocos.iter().fold((0, 0), |(l, a): (u32, u32), b| {
        (l.max(b.alvo.largura), a.max(b.alvo.altura))
    });
    let maior_conteudo = blocos.iter().fold(0u64, |m, b| {
        m.max(u64::from(b.conteudo.largura) * u64::from(b.conteudo.altura))
    });
    let px_alvo = u64::from(maior_alvo.0) * u64::from(maior_alvo.1);
    let px = u64::from(largura) * u64::from(altura);
    Ok(MemoriaDaExportacao {
        blocos: blocos.len(),
        maior_alvo,
        gpu_realista: memoria_estimada_completa(maior_alvo.0, maior_alvo.1, opcoes, cena),
        gpu_renderizador: px_alvo * BYTES_POR_PIXEL_DO_RENDERIZADOR,
        gpu_passes: if passes {
            px_alvo * BYTES_POR_PIXEL_DOS_PASSES
        } else {
            0
        },
        gpu_leitura: maior_conteudo * BYTES_POR_PIXEL_DA_LEITURA,
        cpu_cor: px * BYTES_POR_PIXEL_DA_COR,
        cpu_passes: if passes {
            px * BYTES_POR_PIXEL_DOS_PASSES_NA_CPU
        } else {
            0
        },
        cpu_png: px
            * if passes {
                BYTES_POR_PIXEL_DOS_PNG_COM_PASSES
            } else {
                BYTES_POR_PIXEL_DOS_PNG_SO_COR
            },
    })
}

#[cfg(test)]
mod testes {
    use super::*;

    const MIB: u64 = 1024 * 1024;

    fn cena() -> ConteudoDaCena {
        // A cozinha de teste: ~30 mil triângulos e algumas dezenas de aparências.
        ConteudoDaCena {
            triangulos: 40_000,
            aparencias: 60,
            texturas: (8, 4),
            com_espelho: false,
            triangulos_de_vidro: 0,
        }
    }

    #[test]
    fn quatro_k_cabe_em_um_gigabyte_com_e_sem_passes() {
        let o = OpcoesRealista::default();
        for limite in [2048, 8192, 16384] {
            for passes in [false, true] {
                let m = memoria_da_exportacao(3840, 2160, limite, &o, passes, &cena()).unwrap();
                assert!(
                    m.total() < 1024 * MIB,
                    "limite {limite} passes {passes}: {:.0} MiB",
                    m.total_mib()
                );
            }
        }
    }

    #[test]
    fn a_conta_soma_as_partes_e_os_passes_pesam() {
        let o = OpcoesRealista::default();
        let sem = memoria_da_exportacao(1920, 1080, 8192, &o, false, &cena()).unwrap();
        let com = memoria_da_exportacao(1920, 1080, 8192, &o, true, &cena()).unwrap();
        assert_eq!(sem.blocos, 1);
        assert_eq!(sem.maior_alvo, (1920, 1080));
        assert_eq!(sem.gpu_passes, 0);
        assert_eq!(sem.cpu_passes, 0);
        assert_eq!(com.gpu_passes, 1920 * 1080 * 20);
        assert_eq!(com.cpu_passes, 1920 * 1080 * 17);
        assert_eq!(sem.cpu_cor, 1920 * 1080 * 3);
        assert_eq!(
            com.total(),
            com.gpu_realista.total()
                + com.gpu_renderizador
                + com.gpu_passes
                + com.gpu_leitura
                + com.cpu_cor
                + com.cpu_passes
                + com.cpu_png
        );
        assert!(com.total() > sem.total());
    }

    #[test]
    fn em_blocos_a_gpu_pesa_menos_e_a_cpu_e_a_mesma() {
        let o = OpcoesRealista::default();
        let inteira = memoria_da_exportacao(3840, 2160, 8192, &o, true, &cena()).unwrap();
        let blocos = memoria_da_exportacao(3840, 2160, 2048, &o, true, &cena()).unwrap();
        assert_eq!(inteira.blocos, 1);
        assert!(blocos.blocos > 1);
        assert!(blocos.maior_alvo.0 <= 2048 && blocos.maior_alvo.1 <= 2048);
        assert!(blocos.gpu_total() < inteira.gpu_total());
        assert_eq!(blocos.cpu_total(), inteira.cpu_total());
    }

    #[test]
    fn tamanho_invalido_da_o_erro_dos_blocos() {
        let o = OpcoesRealista::default();
        assert!(memoria_da_exportacao(5000, 100, 2048, &o, false, &cena()).is_err());
    }
}
