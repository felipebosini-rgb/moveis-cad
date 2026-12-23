//! Peças comuns aos testes com arquivos estragados (`estragados`, `reais_estragados`) e aos testes
//! com projetos reais (`reais`): as mutações de bytes com semente fixa (cada caso é uma troca,
//! um corte, uma inserção ou campos de 32 bits absurdos), a categoria de cada erro no resumo e o
//! pico de memória do processo. Em `filhos`, a leitura de cada projeto real num processo filho.
//!
//! Cada binário de teste declara `mod comum;` e usa só parte disto: por isso o aviso de função não
//! usada fica desligado aqui.

#![allow(dead_code)]

pub mod filhos;

use leitor_rvt::Erro;
use proptest::prelude::*;

/// Pico de memória residente do processo (`VmHWM`), em bytes. `None` fora do Linux.
#[cfg(target_os = "linux")]
pub fn pico_de_memoria() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let linha = status.lines().find(|l| l.starts_with("VmHWM:"))?;
    let kb: u64 = linha.split_whitespace().nth(1)?.parse().ok()?;
    Some(kb * 1024)
}

#[cfg(not(target_os = "linux"))]
pub fn pico_de_memoria() -> Option<u64> {
    None
}

/// Zera o pico de memória do processo, para medir só a próxima leitura. Devolve `false` se não foi
/// possível (fora do Linux, ou sem permissão).
#[cfg(target_os = "linux")]
pub fn zerar_pico() -> bool {
    std::fs::write("/proc/self/clear_refs", "5").is_ok()
}

#[cfg(not(target_os = "linux"))]
pub fn zerar_pico() -> bool {
    false
}

/// Categoria do erro para o resumo. Sem texto de mensagem: só o nome da variante.
pub fn categoria(erro: &Erro) -> &'static str {
    match erro {
        Erro::NaoAbriu { .. } => "NaoAbriu",
        Erro::NaoEArquivo => "NaoEArquivo",
        Erro::ArquivoMudou => "ArquivoMudou",
        Erro::Ocupado => "Ocupado",
        Erro::NaoERevit => "NaoERevit",
        Erro::VersaoDesconhecida => "VersaoDesconhecida",
        Erro::VersaoNaoLida { .. } => "VersaoNaoLida",
        Erro::ArquivoGrande { .. } => "ArquivoGrande",
        Erro::ConteudoGrande { .. } => "ConteudoGrande",
        Erro::Danificado { detalhe } if detalhe.starts_with("panic na leitura") => {
            "Danificado (panic pego)"
        }
        Erro::Danificado { .. } => "Danificado",
        Erro::TempoEsgotado { .. } => "TempoEsgotado",
    }
}

/// Lê um campo de 32 bits little-endian, se ele cabe no arquivo.
pub fn le_u32(base: &[u8], pos: usize) -> Option<u32> {
    base.get(pos..pos + 4)
        .and_then(|b| <[u8; 4]>::try_from(b).ok())
        .map(u32::from_le_bytes)
}

/// Posições dos metadados do contêiner OLE (FAT e cadeia do diretório), lidas do próprio cabeçalho
/// do arquivo base. Vazio se o cabeçalho não for legível.
pub fn posicoes_de_metadados(base: &[u8]) -> Vec<usize> {
    let shift = base
        .get(0x1E..0x20)
        .and_then(|b| <[u8; 2]>::try_from(b).ok())
        .map(u16::from_le_bytes);
    let (Some(shift), Some(n_fat), Some(primeiro_dir)) =
        (shift, le_u32(base, 0x2C), le_u32(base, 0x30))
    else {
        return Vec::new();
    };
    if shift != 9 && shift != 12 {
        return Vec::new();
    }
    let tamanho_setor = 1usize << shift;
    // Setores da FAT: os primeiros 109 valores do DIFAT, no cabeçalho.
    let setores_fat: Vec<u32> = (0..(n_fat as usize).min(109))
        .filter_map(|k| le_u32(base, 0x4C + 4 * k))
        .collect();
    // Entradas da FAT: a cadeia de setores de cada um dos seus setores.
    let mut fat: Vec<u32> = Vec::new();
    for &setor in &setores_fat {
        let inicio = (setor as usize + 1) * tamanho_setor;
        for k in 0..tamanho_setor / 4 {
            fat.push(le_u32(base, inicio + 4 * k).unwrap_or(u32::MAX));
        }
    }
    // Cadeia do diretório, seguindo a FAT até o fim (`ENDOFCHAIN` ou valor fora da FAT).
    let mut setores_diretorio = Vec::new();
    let mut atual = primeiro_dir;
    while (atual as usize) < fat.len() && setores_diretorio.len() < 4096 {
        setores_diretorio.push(atual);
        atual = fat[atual as usize];
    }
    setores_fat
        .iter()
        .chain(setores_diretorio.iter())
        .flat_map(|&setor| {
            let inicio = (setor as usize + 1) * tamanho_setor;
            inicio..inicio + tamanho_setor
        })
        .filter(|&pos| pos < base.len())
        .collect()
}

#[derive(Debug, Clone)]
pub enum Mutacao {
    Trocar(Vec<(usize, u8)>),
    Cortar(usize),
    Inserir(Vec<(usize, Vec<u8>)>),
    CamposU32(Vec<(usize, u32)>),
}

pub fn aplicar(base: &[u8], mutacao: &Mutacao) -> Vec<u8> {
    let mut b = base.to_vec();
    match mutacao {
        Mutacao::Trocar(trocas) => {
            for &(pos, valor) in trocas {
                if let Some(x) = b.get_mut(pos) {
                    *x = valor;
                }
            }
        }
        Mutacao::Cortar(tam) => b.truncate(*tam),
        Mutacao::Inserir(insercoes) => {
            for (pos, bytes) in insercoes {
                let pos = (*pos).min(b.len());
                b.splice(pos..pos, bytes.iter().copied());
            }
        }
        Mutacao::CamposU32(campos) => {
            for &(pos, valor) in campos {
                if pos + 4 <= b.len() {
                    b[pos..pos + 4].copy_from_slice(&valor.to_le_bytes());
                }
            }
        }
    }
    b
}

/// Uma posição: um quarto no cabeçalho OLE, um quarto nos metadados (FAT e diretório) e a metade em
/// qualquer lugar. Sem metadados legíveis, o quarto dos metadados cai no cabeçalho.
pub fn posicao(tam: usize, metadados: &[usize]) -> BoxedStrategy<usize> {
    let cabecalho = (0..tam.min(512)).boxed();
    let nos_metadados = if metadados.is_empty() {
        (0..tam.min(512)).boxed()
    } else {
        prop::sample::select(metadados.to_vec()).boxed()
    };
    let qualquer = (0..tam).boxed();
    prop_oneof![1 => cabecalho, 1 => nos_metadados, 2 => qualquer].boxed()
}

pub fn mutacao(tam: usize, metadados: &[usize]) -> impl Strategy<Value = Mutacao> {
    let pos = posicao(tam, metadados);
    // Campo de 32 bits alinhado a 4: a posição desce para o múltiplo de 4 de baixo.
    let alinhada = pos.clone().prop_map(|p| p & !3usize);
    prop_oneof![
        prop::collection::vec((pos.clone(), any::<u8>()), 1..=24).prop_map(Mutacao::Trocar),
        pos.clone().prop_map(Mutacao::Cortar),
        prop::collection::vec(
            (pos.clone(), prop::collection::vec(any::<u8>(), 1..=64)),
            1..=4
        )
        .prop_map(Mutacao::Inserir),
        prop::collection::vec(
            (
                alinhada,
                prop_oneof![Just(0u32), Just(0x7FFF_FFFFu32), Just(0xFFFF_FFFFu32)]
            ),
            1..=6
        )
        .prop_map(Mutacao::CamposU32),
    ]
}
