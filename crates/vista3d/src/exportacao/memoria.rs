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
//! **Imagem de um bloco só, com passes**: os alvos de tela (HDR, acúmulo, profundidade e GTAO do
//! Realista, mais cor, id e profundidade do `Renderizador`) são soltos depois de a cor ser lida e
//! antes de os passes serem desenhados (os passes não os usam), e os alvos dos passes saem no fim.
//! O pico da GPU é então o **maior das duas fases** (cor; passes), não a soma. Em blocos os alvos
//! de tela são reaproveitados no bloco seguinte e a soma continua valendo.
//!
//! CPU, por pixel da imagem inteira:
//! - a cor: 3 B/px;
//! - os passes: albedo 3 + profundidade 2 + normais 3 + ids 4 + materiais 2 + máscara 1 + grupos 2
//!   (`Vec<u16>`) + contornos 1 = 18 B/px;
//! - a leitura de um bloco: a cor em RGBA (4 B/px do conteúdo do maior bloco) e, nos passes, uma
//!   faixa de 256 linhas de 4 alvos RGBA (16 B/px da faixa), uma coisa de cada vez;
//! - os PNG já codificados: no pior caso (incompressível) o tamanho cru de cada arquivo, ou seja
//!   3 + 2 + 3 + 3 + 1 + 2 + 1 = 15 B/px com passes (os grupos em PNG de 16 bits, o pior caso) e
//!   3 sem (na prática é uma fração disso).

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
pub const BYTES_POR_PIXEL_DOS_PASSES_NA_CPU: u64 = 3 + 2 + 3 + 4 + 2 + 1 + 2 + 1;
/// Bytes por pixel dos PNG no pior caso, com e sem os passes.
pub const BYTES_POR_PIXEL_DOS_PNG_COM_PASSES: u64 = 3 + 2 + 3 + 3 + 1 + 2 + 1;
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
    /// O pico da GPU: o maior entre a fase da cor e a dos passes (imagem de um bloco só, com
    /// passes, que solta os alvos de tela entre as duas) ou a soma de tudo (os demais casos).
    pub gpu_pico: u64,
    /// A imagem final no processo.
    pub cpu_cor: u64,
    /// Os passes no processo (zero sem passes).
    pub cpu_passes: u64,
    /// Os PNG codificados, no pior caso.
    pub cpu_png: u64,
    /// O que a leitura de um bloco guarda por um instante (cor RGBA do bloco ou faixa dos passes).
    pub cpu_leitura: u64,
}

impl MemoriaDaExportacao {
    /// O pico da memória de GPU da exportação (ver [`gpu_pico`](Self::gpu_pico)).
    pub fn gpu_total(&self) -> u64 {
        self.gpu_pico
    }

    pub fn cpu_total(&self) -> u64 {
        self.cpu_cor + self.cpu_passes + self.cpu_png + self.cpu_leitura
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
///
/// `opcoes` deve ser as **efetivas** (`Renderizador::opcoes_efetivas`): com o modo de
/// compatibilidade ligado a margem é menor e o número de blocos também. A estimativa não desconta
/// os alvos de 8 bits (placa sem float renderizável): erra para mais.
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
    let maior_largura_do_conteudo = blocos
        .iter()
        .map(|b| u64::from(b.conteudo.largura))
        .max()
        .unwrap_or(0);
    let px_alvo = u64::from(maior_alvo.0) * u64::from(maior_alvo.1);
    let px = u64::from(largura) * u64::from(altura);
    let gpu_realista = memoria_estimada_completa(maior_alvo.0, maior_alvo.1, opcoes, cena);
    let gpu_renderizador = px_alvo * BYTES_POR_PIXEL_DO_RENDERIZADOR;
    let gpu_passes = if passes {
        px_alvo * BYTES_POR_PIXEL_DOS_PASSES
    } else {
        0
    };
    let gpu_leitura = maior_conteudo * BYTES_POR_PIXEL_DA_LEITURA;
    let gpu_pico = if passes && blocos.len() == 1 {
        let fase_da_cor = gpu_realista.total() + gpu_renderizador + gpu_leitura;
        let fase_dos_passes = gpu_realista.total() - gpu_realista.alvos + gpu_passes + gpu_leitura;
        fase_da_cor.max(fase_dos_passes)
    } else {
        gpu_realista.total() + gpu_renderizador + gpu_passes + gpu_leitura
    };
    Ok(MemoriaDaExportacao {
        blocos: blocos.len(),
        maior_alvo,
        gpu_realista,
        gpu_renderizador,
        gpu_passes,
        gpu_leitura,
        gpu_pico,
        cpu_cor: px * BYTES_POR_PIXEL_DA_COR,
        cpu_passes: if passes {
            px * BYTES_POR_PIXEL_DOS_PASSES_NA_CPU
        } else {
            0
        },
        cpu_leitura: (maior_conteudo * BYTES_POR_PIXEL_DA_LEITURA).max(if passes {
            maior_largura_do_conteudo
                * u64::from(crate::realista::render::LINHAS_POR_FAIXA)
                * 4
                * BYTES_POR_PIXEL_DA_LEITURA
        } else {
            0
        }),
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
            indireta_da_vista: 0,
        }
    }

    #[test]
    fn quatro_k_cabe_em_um_gigabyte_na_gpu_e_no_processo() {
        let o = OpcoesRealista::default();
        for limite in [2048, 8192, 16384] {
            for passes in [false, true] {
                let m = memoria_da_exportacao(3840, 2160, limite, &o, passes, &cena()).unwrap();
                assert!(
                    m.gpu_total() < 1024 * MIB,
                    "GPU, limite {limite} passes {passes}: {:.0} MiB",
                    m.gpu_total() as f64 / MIB as f64
                );
                assert!(m.cpu_total() < 1024 * MIB);
                // Somando as duas (a GPU integrada divide a RAM com o processo) também cabe: com
                // passes numa imagem só, os alvos de tela saem antes dos passes.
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
        assert_eq!(com.cpu_passes, 1920 * 1080 * 18);
        assert_eq!(sem.cpu_cor, 1920 * 1080 * 3);
        // Um bloco só com passes: o pico da GPU é o da fase da cor ou o da fase dos passes.
        let fase_da_cor = com.gpu_realista.total() + com.gpu_renderizador + com.gpu_leitura;
        let fase_dos_passes =
            com.gpu_realista.total() - com.gpu_realista.alvos + com.gpu_passes + com.gpu_leitura;
        assert_eq!(com.gpu_total(), fase_da_cor.max(fase_dos_passes));
        assert!(com.gpu_total() < fase_da_cor + com.gpu_passes);
        assert_eq!(
            com.total(),
            com.gpu_total() + com.cpu_cor + com.cpu_passes + com.cpu_png + com.cpu_leitura
        );
        assert!(com.total() > sem.total());
    }

    /// O pico de GPU de 4K com passes numa imagem só é o da fase da cor (o dos passes é menor), e
    /// em blocos os alvos de tela ficam e a soma vale.
    #[test]
    fn os_passes_de_uma_imagem_so_nao_somam_aos_alvos_de_tela() {
        let o = OpcoesRealista::default();
        let sem = memoria_da_exportacao(3840, 2160, 8192, &o, false, &cena()).unwrap();
        let com = memoria_da_exportacao(3840, 2160, 8192, &o, true, &cena()).unwrap();
        assert_eq!(com.blocos, 1);
        assert_eq!(
            com.gpu_total(),
            sem.gpu_total(),
            "o pico é o da fase da cor"
        );
        assert!(
            com.gpu_total() < 700 * MIB,
            "{:.0}",
            com.gpu_total() as f64 / MIB as f64
        );
        // Em blocos: a soma de tudo.
        let blocos = memoria_da_exportacao(3840, 2160, 2048, &o, true, &cena()).unwrap();
        assert!(blocos.blocos > 1);
        assert_eq!(
            blocos.gpu_total(),
            blocos.gpu_realista.total()
                + blocos.gpu_renderizador
                + blocos.gpu_passes
                + blocos.gpu_leitura
        );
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
        assert_eq!(
            blocos.cpu_cor + blocos.cpu_passes + blocos.cpu_png,
            inteira.cpu_cor + inteira.cpu_passes + inteira.cpu_png
        );
        assert!(blocos.cpu_leitura < inteira.cpu_leitura);
    }

    #[test]
    fn a_exportacao_desconta_a_memoria_que_a_indireta_da_vista_segura() {
        // M5: a exportação é outro `Renderizador` na mesma placa; a BVH, o acumulador, os caches e
        // o G-buffer da vista continuam alocados e contam no pico (nas duas fases, com passes).
        let o = OpcoesRealista::default();
        let da_vista = 300 * MIB;
        let com_vista = ConteudoDaCena {
            indireta_da_vista: da_vista,
            ..cena()
        };
        for (passes, limite) in [(false, 8192), (true, 8192), (true, 2048), (false, 2048)] {
            let sem = memoria_da_exportacao(3840, 2160, limite, &o, passes, &cena()).unwrap();
            let com = memoria_da_exportacao(3840, 2160, limite, &o, passes, &com_vista).unwrap();
            assert_eq!(sem.gpu_realista.indireta, 0);
            assert_eq!(com.gpu_realista.indireta, da_vista);
            assert_eq!(
                com.gpu_total(),
                sem.gpu_total() + da_vista,
                "passes {passes}, limite {limite}"
            );
            // A CPU não muda.
            assert_eq!(com.cpu_total(), sem.cpu_total());
        }
    }

    #[test]
    fn tamanho_invalido_da_o_erro_dos_blocos() {
        let o = OpcoesRealista::default();
        assert!(memoria_da_exportacao(5000, 100, 2048, &o, false, &cena()).is_err());
    }
}
