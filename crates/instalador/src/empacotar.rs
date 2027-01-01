//! Monta o pacote do programa (o ZIP com `manifesto.json`) a partir das pastas do build.
//!
//! O mesmo `validar_manifesto` do leitor confere o resultado, então o empacotador nunca gera um
//! pacote que o instalador recusaria. Os arquivos do componente `programa` precisam incluir o
//! `axiordos-arq.exe` (confere o `validar_manifesto`) e as licenças de terceiros do programa:
//! `LICENSE-OpenSKP.txt`, `LICENSE-SketchCraft.txt` e `LICENCAS-DE-TERCEIROS.txt`, o aviso de todas
//! as bibliotecas (gerado por `scripts/licencas/gerar.py`). Confere só este empacotador: pacotes
//! antigos sem elas continuam sendo lidos pelo instalador. O componente
//! `acervo` leva a pasta montada pelo `baixar_pacote.py --zip` para dentro de `acervo/` no pacote
//! e exige `acervo.json` e os textos das licenças em `LICENCAS/`.
//!
//! A leitura dos arquivos de entrada e a gravação do ZIP acontecem em partes (streaming com buffer
//! fixo de [`TAMANHO_BUFFER`]), sem carregar o payload inteiro na memória.

use std::fs::File;
use std::io::{BufWriter, Cursor, Read, Seek, Write};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use zip::CompressionMethod;
use zip::write::SimpleFileOptions;

use crate::erro::{Codigo, Erro, Resultado};
use crate::pacote::{
    ArquivoDoPacote, COMPONENTE_ACERVO, COMPONENTE_CYCLES, COMPONENTE_EXTRA, COMPONENTE_OBJETOS,
    COMPONENTE_OBRIGATORIO, Componente, FORMATO, Manifesto, NOME_MANIFESTO, NOME_PROGRAMA, PRODUTO,
    Pacote, TAMANHO_BUFFER, resumo_para_hex, sha256_de_arquivo, validar_caminho_relativo,
    validar_manifesto,
};
use std::collections::{HashMap, HashSet};

/// O arquivo com a licença MIT da OpenSKP (leitura de .skp), que vai junto do programa: a MIT pede
/// o aviso de copyright e o texto nas cópias. A pasta do programa sem ele não vira pacote.
pub const NOME_LICENCA_OPENSKP: &str = "LICENSE-OpenSKP.txt";

/// O arquivo com a licença MIT do SketchCraft (a vista 2D do corte 3D, PR 2 das linhas ocultas), que também vai junto
/// do programa pelo mesmo motivo: a MIT pede o aviso de copyright e o texto nas cópias.
pub const NOME_LICENCA_SKETCHCRAFT: &str = "LICENSE-SketchCraft.txt";

/// O arquivo com os avisos de licença de todas as bibliotecas de terceiros que vão no programa (o
/// `scripts/licencas/gerar.py` gera; a tela Sobre e os créditos apontam para ele).
pub const NOME_AVISOS_DE_TERCEIROS: &str = "LICENCAS-DE-TERCEIROS.txt";

/// As licenças de terceiros que a pasta do programa precisa ter: o arquivo no pacote, o motivo (para a mensagem) e
/// a instrução de como colocá-lo na pasta.
pub const LICENCAS_DO_PROGRAMA: [(&str, &str, &str); 3] = [
    (
        NOME_LICENCA_OPENSKP,
        "a licença MIT da OpenSKP, leitura de .skp",
        "copie third_party\\openskp\\LICENSE com esse nome",
    ),
    (
        NOME_LICENCA_SKETCHCRAFT,
        "a licença MIT do SketchCraft, vista 2D do corte 3D",
        "copie third_party\\sketchcraft-core\\LICENSE com esse nome",
    ),
    (
        NOME_AVISOS_DE_TERCEIROS,
        "os avisos de licença das bibliotecas de terceiros do programa",
        "gere com python scripts\\licencas\\gerar.py --saida <pasta>\\LICENCAS-DE-TERCEIROS.txt",
    ),
];

/// O `NOTICE` da biblioteca rvt (leitura de .rvt), que a Apache-2.0 pede junto do programa que a leva. No pacote,
/// ele diz que o programa foi compilado com a chave `rvt`, e o instalador credita a rvt.
pub const NOME_AVISO_RVT: &str = "NOTICE-rvt.txt";

/// Como [`LICENCAS_DO_PROGRAMA`], só para o programa que leva o leitor de .rvt.
pub const LICENCAS_DO_LEITOR_DE_REVIT: [(&str, &str, &str); 2] = [
    (
        "LICENSE-rvt.txt",
        "a licença Apache-2.0 da rvt, leitura de .rvt",
        "copie crates\\leitor_rvt\\licencas\\LICENSE-rvt.txt",
    ),
    (
        NOME_AVISO_RVT,
        "o aviso da rvt, leitura de .rvt",
        "copie crates\\leitor_rvt\\licencas\\NOTICE-rvt.txt",
    ),
];

/// O texto que só o programa compilado com a chave `rvt` tem: o argumento com que ele chama a si mesmo para ler
/// o .rvt (`crates/app/src/leitura_rvt/filho.rs`).
const MARCA_DO_LEITOR_DE_REVIT: &[u8] = b"--axiordos-interno-ler-revit";

/// O que o nome do arquivo do instalador com o leitor de .rvt precisa ter, para não se confundir com o de venda.
pub const NOME_DO_INSTALADOR_DE_TESTE: &str = "teste-revit";

/// Manifesto obrigatório dentro do componente `acervo`.
pub const NOME_MANIFESTO_ACERVO: &str = "acervo/acervo.json";

/// Textos de licença obrigatórios dentro do componente `acervo` (os mesmos exigidos por
/// `acervo::Acervo::abrir`).
pub const LICENCAS_ACERVO_OBRIGATORIAS: [&str; 2] = [
    "acervo/LICENCAS/CC0-1.0.txt",
    "acervo/LICENCAS/Apache-2.0.txt",
];

/// Um pacote de biblioteca opcional (objetos 3D ou modelos extras): a pasta dentro do pacote do
/// programa e o que a pasta de origem precisa ter. Além disso, o `acervo.json` lista cada arquivo
/// (caminho, tamanho e sha256), e a pasta só vira pacote se bater com ele.
struct PacoteDeBiblioteca {
    /// Pasta dentro do pacote (e ao lado do programa, na instalação), como `acervo-objetos`.
    pasta: &'static str,
    /// Começo da versão do `acervo.json` deste pacote (`acervo-objetos-v1`); outra versão é de outro pacote.
    prefixo_versao: &'static str,
    /// Arquivos que a pasta de origem tem de ter (caminhos com `/`).
    obrigatorios: &'static [&'static str],
}

/// Pacote de objetos 3D: o manifesto, o `release.json`, o `LEIA-ME.md` e as duas licenças CC0/Apache.
const PACOTE_OBJETOS: PacoteDeBiblioteca = PacoteDeBiblioteca {
    pasta: "acervo-objetos",
    prefixo_versao: "acervo-objetos-",
    obrigatorios: &[
        "acervo.json",
        "release.json",
        "LEIA-ME.md",
        "LICENCAS/CC0-1.0.txt",
        "LICENCAS/Apache-2.0.txt",
    ],
};

/// Pacote de modelos extras: como o de objetos, mas com a licença CC BY 4.0 (crédito obrigatório).
const PACOTE_EXTRA: PacoteDeBiblioteca = PacoteDeBiblioteca {
    pasta: "acervo-extra",
    prefixo_versao: "acervo-extra-",
    obrigatorios: &[
        "acervo.json",
        "release.json",
        "LEIA-ME.md",
        "LICENCAS/CC-BY-4.0.txt",
    ],
};

/// Os arquivos soltos que o pacote de biblioteca aceita além dos listados no `acervo.json`.
const SOLTOS_DE_BIBLIOTECA: [&str; 3] = ["acervo.json", "release.json", "LEIA-ME.md"];

/// A pasta dentro do pacote de um componente que é uma pasta de biblioteca (ou `acervo`).
fn pasta_no_pacote(id: &str) -> Option<&'static str> {
    match id {
        COMPONENTE_ACERVO => Some("acervo"),
        COMPONENTE_CYCLES => Some("cycles"),
        COMPONENTE_OBJETOS => Some(PACOTE_OBJETOS.pasta),
        COMPONENTE_EXTRA => Some(PACOTE_EXTRA.pasta),
        _ => None,
    }
}

/// As regras do pacote de biblioteca do componente, se ele for um (objetos ou extra).
fn pacote_de_biblioteca(id: &str) -> Option<&'static PacoteDeBiblioteca> {
    match id {
        COMPONENTE_OBJETOS => Some(&PACOTE_OBJETOS),
        COMPONENTE_EXTRA => Some(&PACOTE_EXTRA),
        _ => None,
    }
}

/// Uma pasta de componente a empacotar.
#[derive(Clone, Debug)]
pub struct OrigemDeComponente {
    pub id: String,
    pub obrigatorio: bool,
    pub pasta: PathBuf,
}

/// Entrada planejada para gravação em streaming no ZIP.
struct EntradaParaGravar {
    caminho_no_pacote: String,
    caminho_no_disco: PathBuf,
    tamanho: u64,
    sha256: String,
}

/// O programa `executavel` foi compilado com a chave `rvt`? Procura [`MARCA_DO_LEITOR_DE_REVIT`] nos bytes, em
/// partes.
fn leva_o_leitor_de_revit(executavel: &Path) -> Resultado<bool> {
    let ao_ler = |e: std::io::Error| Erro::arquivo(executavel, &e);
    let mut arquivo = File::open(executavel).map_err(ao_ler)?;
    // O fim da parte anterior vem junto: a marca pode ficar entre duas partes.
    let sobra = MARCA_DO_LEITOR_DE_REVIT.len() - 1;
    let mut janela: Vec<u8> = Vec::with_capacity(TAMANHO_BUFFER + sobra);
    let mut parte = vec![0u8; TAMANHO_BUFFER];
    loop {
        let lidos = arquivo.read(&mut parte).map_err(ao_ler)?;
        if lidos == 0 {
            return Ok(false);
        }
        janela.extend_from_slice(&parte[..lidos]);
        if janela
            .windows(MARCA_DO_LEITOR_DE_REVIT.len())
            .any(|j| j == MARCA_DO_LEITOR_DE_REVIT)
        {
            return Ok(true);
        }
        janela.drain(..janela.len().saturating_sub(sobra));
    }
}

/// Confere que o instalador pedido é o que a pasta do programa dá. O de venda não leva o leitor de .rvt; o de teste
/// leva, e o nome da `saida` diz isso ([`NOME_DO_INSTALADOR_DE_TESTE`]).
pub fn conferir_o_tipo_de_instalador(
    pasta_do_programa: &Path,
    saida: &Path,
    de_teste: bool,
) -> Resultado<()> {
    let programa = pasta_do_programa.join(NOME_PROGRAMA);
    let com_leitor = leva_o_leitor_de_revit(&programa)?;
    let nome_de_teste = saida
        .file_name()
        .is_some_and(|n| n.to_string_lossy().contains(NOME_DO_INSTALADOR_DE_TESTE));
    let motivo = match (de_teste, com_leitor) {
        (false, true) => {
            "este programa foi compilado com o leitor de .rvt, que ainda não vai ao cliente: compile sem a chave rvt ou, para um instalador de teste, passe --instalador-de-teste revit".to_string()
        }
        (true, false) => {
            "o instalador de teste do Revit pede o programa compilado com a chave rvt (cargo build --release --locked -p app --features rvt)".to_string()
        }
        _ if de_teste != nome_de_teste => format!(
            "o nome do arquivo de saída tem {NOME_DO_INSTALADOR_DE_TESTE} no instalador de teste do Revit, e só nele"
        ),
        _ => return Ok(()),
    };
    Err(
        Erro::new(Codigo::Uso, motivo).em(if com_leitor == de_teste {
            saida
        } else {
            &programa
        }),
    )
}

/// Junta os componentes num pacote ZIP gravando diretamente em `saida` (em partes, sem manter o
/// payload inteiro na memória). Confere o resultado relendo o pacote do disco e devolve o tamanho
/// final do ZIP em bytes.
pub fn empacotar_em_arquivo(
    versao: &str,
    componentes: &[OrigemDeComponente],
    saida: &Path,
) -> Resultado<u64> {
    let arquivo = File::create(saida).map_err(|e| Erro::arquivo(saida, &e))?;
    let escritor = BufWriter::with_capacity(TAMANHO_BUFFER, arquivo);
    let resultado = empacotar_em_escritor(versao, componentes, escritor).and_then(|mut w| {
        w.flush().map_err(|e| Erro::arquivo(saida, &e))?;
        drop(w);
        // Confere o que foi gerado, com o mesmo leitor em partes do instalador.
        Pacote::abrir_arquivo(saida)?;
        let meta = std::fs::metadata(saida).map_err(|e| Erro::arquivo(saida, &e))?;
        Ok(meta.len())
    });
    if resultado.is_err() {
        let _ = std::fs::remove_file(saida);
    }
    resultado
}

/// Copia `executavel_base` e anexa `pacote_zip` ao final em streaming (buffer de
/// [`TAMANHO_BUFFER`] = 256 KiB), gravando um instalador único em `saida` sem passar por
/// `include_bytes!`. Confere o resultado abrindo `saida` com [`Pacote::abrir_arquivo`] e devolve o
/// tamanho final em bytes.
pub fn anexar_pacote_em_executavel(
    executavel_base: &Path,
    pacote_zip: &Path,
    saida: &Path,
) -> Resultado<u64> {
    if mesmo_arquivo(executavel_base, saida) || mesmo_arquivo(pacote_zip, saida) {
        return Err(Erro::new(
            Codigo::Uso,
            "o arquivo de saída precisa ser diferente do executável base e do pacote ZIP",
        )
        .em(saida));
    }
    let meta_base =
        std::fs::metadata(executavel_base).map_err(|e| Erro::arquivo(executavel_base, &e))?;
    if !meta_base.is_file() || meta_base.len() == 0 {
        return Err(Erro::new(
            Codigo::Arquivo,
            "o executável base precisa existir e não pode estar vazio",
        )
        .em(executavel_base));
    }
    // Valida o pacote ZIP antes de copiar.
    Pacote::abrir_arquivo(pacote_zip)?;

    let arquivo_saida = File::create(saida).map_err(|e| Erro::arquivo(saida, &e))?;
    let mut escritor = BufWriter::with_capacity(TAMANHO_BUFFER, arquivo_saida);
    let mut buffer = vec![0u8; TAMANHO_BUFFER];

    let resultado = (|| -> Resultado<u64> {
        let mut total = copiar_em_partes(executavel_base, saida, &mut escritor, &mut buffer)?;
        total = total.saturating_add(copiar_em_partes(
            pacote_zip,
            saida,
            &mut escritor,
            &mut buffer,
        )?);
        escritor.flush().map_err(|e| Erro::arquivo(saida, &e))?;
        let arquivo_final = escritor
            .into_inner()
            .map_err(|e| Erro::arquivo(saida, &e.into_error()))?;
        arquivo_final
            .sync_all()
            .map_err(|e| Erro::arquivo(saida, &e))?;
        drop(arquivo_final);
        let _ = std::fs::set_permissions(saida, meta_base.permissions());
        // Confere que o leitor ZIP do instalador abre o executável resultante pelo overlay.
        Pacote::abrir_arquivo(saida)?;
        Ok(total)
    })();

    if resultado.is_err() {
        let _ = std::fs::remove_file(saida);
    }
    resultado
}

fn mesmo_arquivo(a: &Path, b: &Path) -> bool {
    if a == b {
        return true;
    }
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(ca), Ok(cb)) => ca == cb,
        _ => false,
    }
}

fn copiar_em_partes(
    origem: &Path,
    caminho_destino: &Path,
    destino: &mut impl Write,
    buffer: &mut [u8],
) -> Resultado<u64> {
    let mut leitor = File::open(origem).map_err(|e| Erro::arquivo(origem, &e))?;
    let mut total = 0u64;
    loop {
        let lidos = leitor.read(buffer).map_err(|e| Erro::arquivo(origem, &e))?;
        if lidos == 0 {
            break;
        }
        destino
            .write_all(&buffer[..lidos])
            .map_err(|e| Erro::arquivo(caminho_destino, &e))?;
        total = total.saturating_add(lidos as u64);
    }
    Ok(total)
}

/// Junta os componentes num pacote ZIP e devolve os bytes em memória. Confere o resultado relendo
/// o pacote. Para pacotes grandes (como o acervo completo), use [`empacotar_em_arquivo`].
pub fn empacotar(versao: &str, componentes: &[OrigemDeComponente]) -> Resultado<Vec<u8>> {
    let cursor = empacotar_em_escritor(versao, componentes, Cursor::new(Vec::new()))?;
    let bytes = cursor.into_inner();
    Pacote::abrir(bytes.clone())?;
    Ok(bytes)
}

fn empacotar_em_escritor<W: Write + Seek>(
    versao: &str,
    componentes: &[OrigemDeComponente],
    escritor: W,
) -> Resultado<W> {
    let mut entradas: Vec<EntradaParaGravar> = Vec::new();
    let mut manifesto = Manifesto {
        formato: FORMATO,
        produto: PRODUTO.to_string(),
        versao: versao.to_string(),
        componentes: Vec::new(),
    };

    for origem in componentes {
        let mut arquivos = Vec::new();
        let mut encontrados = Vec::new();
        colher(&origem.pasta, &origem.pasta, &mut encontrados)?;
        encontrados.sort();

        // Para o componente `acervo`, a pasta passada costuma ser a própria `acervo/` montada
        // pelo `baixar_pacote.py --zip` (com `acervo.json` na raiz). Prefixamos com `acervo/`
        // para que o instalador extraia em `<pasta_instalacao>/acervo/` ao lado do executável,
        // sem duplicar caso a pasta já venha aninhada em `acervo/`.
        // O mesmo vale para os pacotes de biblioteca (`acervo-objetos/`, `acervo-extra/`).
        let pasta_do_componente = pasta_no_pacote(&origem.id);
        let prefixar_acervo = pasta_do_componente.is_some_and(|pasta| {
            !encontrados.is_empty()
                && !encontrados
                    .iter()
                    .all(|r| r.starts_with(&format!("{pasta}/")))
        });

        let mut caminhos_no_pacote: Vec<(String, PathBuf)> = Vec::with_capacity(encontrados.len());
        for relativo in encontrados {
            let caminho_no_disco = origem.pasta.join(relativo_no_disco(&relativo));
            let caminho_no_pacote = if prefixar_acervo {
                let prefixado = format!("{}/{relativo}", pasta_do_componente.unwrap_or_default());
                validar_caminho_relativo(&prefixado).map_err(|motivo| {
                    Erro::new(
                        Codigo::CaminhoNaoPermitido,
                        format!("arquivo que não pode ir ao pacote ({motivo})"),
                    )
                    .em(&caminho_no_disco)
                })?;
                prefixado
            } else {
                relativo
            };
            caminhos_no_pacote.push((caminho_no_pacote, caminho_no_disco));
        }

        if origem.id == COMPONENTE_OBRIGATORIO {
            let programa = caminhos_no_pacote.iter().find(|(r, _)| r == NOME_PROGRAMA);
            let com_leitor_de_revit = match programa {
                Some((_, no_disco)) => leva_o_leitor_de_revit(no_disco)?,
                None => false,
            };
            let do_revit: &[_] = if com_leitor_de_revit {
                &LICENCAS_DO_LEITOR_DE_REVIT
            } else {
                &[]
            };
            for (nome, motivo, como_obter) in LICENCAS_DO_PROGRAMA.iter().chain(do_revit) {
                if !caminhos_no_pacote.iter().any(|(r, _)| r == nome) {
                    return Err(Erro::new(
                        Codigo::PacoteInvalido,
                        format!("a pasta do programa precisa ter {nome} ({motivo}): {como_obter}"),
                    ));
                }
            }
            if !com_leitor_de_revit && caminhos_no_pacote.iter().any(|(r, _)| r == NOME_AVISO_RVT) {
                return Err(Erro::new(
                    Codigo::PacoteInvalido,
                    format!(
                        "a pasta do programa tem {NOME_AVISO_RVT}, mas o programa não leva a rvt: tire o arquivo"
                    ),
                ));
            }
        }

        if origem.id == COMPONENTE_ACERVO {
            conferir_estrutura_acervo(&caminhos_no_pacote)?;
        }
        if origem.id == COMPONENTE_CYCLES {
            conferir_estrutura_cycles(&caminhos_no_pacote, &origem.pasta)?;
        }

        let esperados = match pacote_de_biblioteca(&origem.id) {
            Some(regras) => Some(conferir_pacote_de_biblioteca(
                regras,
                &origem.pasta,
                &caminhos_no_pacote,
            )?),
            None => None,
        };
        // Pasta de biblioteca sem nenhum arquivo listado no manifesto: o componente fica fora do
        // pacote (a tela não oferece uma opção vazia).
        if esperados.as_ref().is_some_and(HashMap::is_empty) {
            continue;
        }

        for (caminho_no_pacote, caminho_no_disco) in caminhos_no_pacote {
            let (tamanho, sha256) = sha256_de_arquivo(&caminho_no_disco)?;
            if let Some(esperados) = &esperados {
                conferir_contra_manifesto(esperados, &caminho_no_pacote, tamanho, &sha256)?;
            }
            arquivos.push(ArquivoDoPacote {
                caminho: caminho_no_pacote.clone(),
                tamanho,
                sha256: sha256.clone(),
            });
            entradas.push(EntradaParaGravar {
                caminho_no_pacote,
                caminho_no_disco,
                tamanho,
                sha256,
            });
        }

        manifesto.componentes.push(Componente {
            id: origem.id.clone(),
            obrigatorio: origem.obrigatorio,
            arquivos,
        });
    }

    validar_manifesto(&manifesto)?;
    let manifesto_bytes = serde_json::to_vec_pretty(&manifesto)
        .map_err(|e| Erro::new(Codigo::Arquivo, format!("manifesto não serializa: {e}")))?;

    let opcoes_manifesto =
        SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut zip = zip::ZipWriter::new(escritor);
    escrever_bytes(&mut zip, NOME_MANIFESTO, &manifesto_bytes, opcoes_manifesto)?;

    let mut buffer = vec![0u8; TAMANHO_BUFFER];
    for entrada in &entradas {
        escrever_arquivo_em_partes(&mut zip, entrada, &mut buffer)?;
    }

    zip.finish().map_err(|e| {
        Erro::new(
            Codigo::Arquivo,
            format!("não consegui fechar o pacote: {e}"),
        )
    })
}

/// Os arquivos que o componente `cycles` (a foto final) precisa ter no pacote: o programa de render e
/// as DLLs do OpenImageDenoise, e o texto de licença que acompanha a foto final.
pub const ARQUIVOS_DO_CYCLES_OBRIGATORIOS: [&str; 5] = [
    "cycles/axiordos-render.exe",
    "cycles/licencas/LICENCAS-DA-FOTO-FINAL.txt",
    "cycles/OpenImageDenoise.dll",
    "cycles/OpenImageDenoise_core.dll",
    "cycles/OpenImageDenoise_device_cpu.dll",
];

/// Confere o componente `cycles`: cada arquivo de [`ARQUIVOS_DO_CYCLES_OBRIGATORIOS`] tem de estar no
/// pacote e não pode ter 0 byte. Falta ou arquivo vazio é `PacoteInvalido`, com o nome do arquivo.
fn conferir_estrutura_cycles(caminhos: &[(String, PathBuf)], pasta: &Path) -> Resultado<()> {
    for obrigatorio in ARQUIVOS_DO_CYCLES_OBRIGATORIOS {
        let Some((_, no_disco)) = caminhos.iter().find(|(r, _)| r == obrigatorio) else {
            return Err(Erro::new(
                Codigo::PacoteInvalido,
                format!("a pasta do motor da foto final precisa ter {obrigatorio}"),
            )
            .em(pasta));
        };
        let tamanho = std::fs::metadata(no_disco)
            .map_err(|e| Erro::arquivo(no_disco, &e))?
            .len();
        if tamanho == 0 {
            return Err(Erro::new(
                Codigo::PacoteInvalido,
                format!("{obrigatorio} está vazio; a pasta do motor da foto final tem de trazer o arquivo inteiro"),
            )
            .em(no_disco));
        }
    }
    Ok(())
}

fn conferir_estrutura_acervo(caminhos: &[(String, PathBuf)]) -> Resultado<()> {
    if !caminhos.iter().any(|(r, _)| r == NOME_MANIFESTO_ACERVO) {
        return Err(Erro::new(
            Codigo::PacoteInvalido,
            format!(
                "a pasta do acervo precisa ter {NOME_MANIFESTO_ACERVO} (monte a pasta com scripts/acervo/baixar_pacote.py --zip)"
            ),
        ));
    }
    for licenca in LICENCAS_ACERVO_OBRIGATORIAS {
        if !caminhos.iter().any(|(r, _)| r == licenca) {
            return Err(Erro::new(
                Codigo::PacoteInvalido,
                format!("a pasta do acervo precisa ter o texto de licença {licenca}"),
            ));
        }
    }
    Ok(())
}

/// Confere a pasta de um pacote de biblioteca (objetos ou extra) contra o `acervo.json` dela: os
/// arquivos obrigatórios existem; cada arquivo listado no manifesto existe na pasta (falta é erro);
/// e só entra no pacote o que o manifesto lista, mais os soltos permitidos e as licenças em
/// `LICENCAS/`. Devolve o que o manifesto espera de cada arquivo, pelo caminho no pacote, com
/// tamanho e sha256 (a conferência do hash é feita depois, ao ler cada arquivo).
fn conferir_pacote_de_biblioteca(
    regras: &PacoteDeBiblioteca,
    pasta: &Path,
    caminhos: &[(String, PathBuf)],
) -> Resultado<HashMap<String, (u64, String)>> {
    let prefixo = regras.pasta;
    let nomes: HashSet<&str> = caminhos.iter().map(|(r, _)| r.as_str()).collect();
    for obrigatorio in regras.obrigatorios {
        if !nomes.contains(format!("{prefixo}/{obrigatorio}").as_str()) {
            return Err(Erro::new(
                Codigo::PacoteInvalido,
                format!("a pasta de {prefixo} precisa ter {obrigatorio}"),
            )
            .em(pasta));
        }
    }

    let caminho_manifesto = pasta.join("acervo.json");
    let bytes =
        std::fs::read(&caminho_manifesto).map_err(|e| Erro::arquivo(&caminho_manifesto, &e))?;
    let manifesto: serde_json::Value = serde_json::from_slice(&bytes).map_err(|e| {
        Erro::new(
            Codigo::PacoteInvalido,
            format!("acervo.json de {prefixo} ilegível: {e}"),
        )
        .em(&caminho_manifesto)
    })?;
    let versao_do_manifesto = manifesto
        .get("versao")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default();
    if !versao_do_manifesto.starts_with(regras.prefixo_versao) {
        return Err(Erro::new(
            Codigo::PacoteInvalido,
            format!(
                "o acervo.json não é do pacote {prefixo}: a versão tem de começar com {}",
                regras.prefixo_versao
            ),
        )
        .em(&caminho_manifesto));
    }
    let itens = manifesto
        .get("itens")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| {
            Erro::new(
                Codigo::PacoteInvalido,
                format!("acervo.json de {prefixo} sem a lista de itens"),
            )
            .em(&caminho_manifesto)
        })?;

    let mut esperados: HashMap<String, (u64, String)> = HashMap::new();
    for item in itens {
        let arquivos = item
            .get("arquivos")
            .and_then(serde_json::Value::as_array)
            .into_iter()
            .flatten();
        for arquivo in arquivos {
            let (Some(caminho), Some(tamanho), Some(sha)) = (
                arquivo.get("caminho").and_then(serde_json::Value::as_str),
                arquivo.get("bytes").and_then(serde_json::Value::as_u64),
                arquivo.get("sha256").and_then(serde_json::Value::as_str),
            ) else {
                return Err(Erro::new(
                    Codigo::PacoteInvalido,
                    format!("acervo.json de {prefixo}: arquivo sem caminho, bytes ou sha256"),
                )
                .em(&caminho_manifesto));
            };
            let no_pacote = format!("{prefixo}/{caminho}");
            validar_caminho_relativo(&no_pacote).map_err(|motivo| {
                Erro::new(
                    Codigo::CaminhoNaoPermitido,
                    format!("caminho do acervo.json recusado ({motivo})"),
                )
                .em(&caminho_manifesto)
            })?;
            if esperados
                .insert(no_pacote.clone(), (tamanho, sha.to_string()))
                .is_some()
            {
                return Err(Erro::new(
                    Codigo::PacoteInvalido,
                    format!("caminho repetido no acervo.json: {no_pacote}"),
                )
                .em(&caminho_manifesto));
            }
        }
    }

    for listado in esperados.keys() {
        if !nomes.contains(listado.as_str()) {
            return Err(Erro::new(
                Codigo::PacoteInvalido,
                format!("falta {listado}: o acervo.json lista o arquivo e ele não está na pasta"),
            )
            .em(pasta));
        }
    }

    let soltos: HashSet<String> = SOLTOS_DE_BIBLIOTECA
        .iter()
        .map(|s| format!("{prefixo}/{s}"))
        .collect();
    let pasta_licencas = format!("{prefixo}/LICENCAS/");
    for nome in &nomes {
        let permitido = esperados.contains_key(*nome)
            || soltos.contains(*nome)
            || e_licenca_do_pacote(nome, &pasta_licencas);
        if !permitido {
            return Err(Erro::new(
                Codigo::PacoteInvalido,
                format!("{nome} não está no acervo.json: tire da pasta ou inclua no manifesto"),
            )
            .em(pasta));
        }
    }
    Ok(esperados)
}

/// Um texto de licença de pacote de biblioteca: um nível só dentro de `LICENCAS/` e `.txt`, a
/// mesma regra que o programa usa para ler as licenças da pasta.
fn e_licenca_do_pacote(nome: &str, pasta_licencas: &str) -> bool {
    nome.strip_prefix(pasta_licencas)
        .is_some_and(|resto| !resto.contains('/') && resto.ends_with(".txt"))
}

/// Confere um arquivo do pacote de biblioteca com o que o `acervo.json` diz dele. Arquivo fora do
/// manifesto (soltos e licenças) não tem o que conferir.
fn conferir_contra_manifesto(
    esperados: &HashMap<String, (u64, String)>,
    no_pacote: &str,
    tamanho: u64,
    sha256: &str,
) -> Resultado<()> {
    match esperados.get(no_pacote) {
        Some((bytes, sha)) if *bytes != tamanho || sha != sha256 => Err(Erro::new(
            Codigo::PacoteInvalido,
            format!("{no_pacote} não confere com o acervo.json (tamanho ou sha256)"),
        )),
        _ => Ok(()),
    }
}

/// Arquivos já comprimidos (JPEG, PNG, ZIP) vão como `Stored` para evitar gasto desnecessário de
/// CPU e tempo em centenas de megabytes de imagens do acervo; o restante usa `Deflated`.
fn opcoes_para_arquivo(caminho: &str) -> SimpleFileOptions {
    let minusculo = caminho.to_ascii_lowercase();
    let metodo = if minusculo.ends_with(".jpg")
        || minusculo.ends_with(".jpeg")
        || minusculo.ends_with(".png")
        || minusculo.ends_with(".zip")
    {
        CompressionMethod::Stored
    } else {
        CompressionMethod::Deflated
    };
    SimpleFileOptions::default().compression_method(metodo)
}

fn escrever_bytes<W: Write + Seek>(
    zip: &mut zip::ZipWriter<W>,
    nome: &str,
    bytes: &[u8],
    opcoes: SimpleFileOptions,
) -> Resultado<()> {
    zip.start_file(nome, opcoes).map_err(|e| {
        Erro::new(
            Codigo::Arquivo,
            format!("não consegui gravar {nome} no pacote: {e}"),
        )
    })?;
    zip.write_all(bytes).map_err(|e| {
        Erro::new(
            Codigo::Arquivo,
            format!("não consegui gravar {nome} no pacote: {e}"),
        )
    })
}

fn escrever_arquivo_em_partes<W: Write + Seek>(
    zip: &mut zip::ZipWriter<W>,
    entrada: &EntradaParaGravar,
    buffer: &mut [u8],
) -> Resultado<()> {
    let opcoes = opcoes_para_arquivo(&entrada.caminho_no_pacote);
    zip.start_file(&entrada.caminho_no_pacote, opcoes)
        .map_err(|e| {
            Erro::new(
                Codigo::Arquivo,
                format!(
                    "não consegui gravar {} no pacote: {e}",
                    entrada.caminho_no_pacote
                ),
            )
        })?;
    let mut origem = File::open(&entrada.caminho_no_disco)
        .map_err(|e| Erro::arquivo(&entrada.caminho_no_disco, &e))?;
    let mut hasher = Sha256::new();
    let mut total = 0u64;
    loop {
        let lidos = origem
            .read(buffer)
            .map_err(|e| Erro::arquivo(&entrada.caminho_no_disco, &e))?;
        if lidos == 0 {
            break;
        }
        hasher.update(&buffer[..lidos]);
        total = total.saturating_add(lidos as u64);
        zip.write_all(&buffer[..lidos]).map_err(|e| {
            Erro::new(
                Codigo::Arquivo,
                format!(
                    "não consegui gravar {} no pacote: {e}",
                    entrada.caminho_no_pacote
                ),
            )
        })?;
    }
    if total != entrada.tamanho || resumo_para_hex(&hasher.finalize()) != entrada.sha256 {
        return Err(Erro::new(
            Codigo::Arquivo,
            format!(
                "o arquivo {} mudou durante o empacotamento; tente novamente",
                entrada.caminho_no_pacote
            ),
        )
        .em(&entrada.caminho_no_disco));
    }
    Ok(())
}

fn relativo_no_disco(relativo: &str) -> PathBuf {
    relativo
        .split('/')
        .fold(PathBuf::new(), |acc, s| acc.join(s))
}

/// Lista os arquivos de uma pasta, recursivamente, com caminho relativo e `/`. Links simbólicos
/// ficam de fora.
fn colher(raiz: &Path, pasta: &Path, saida: &mut Vec<String>) -> Resultado<()> {
    let entradas = std::fs::read_dir(pasta).map_err(|e| Erro::arquivo(pasta, &e))?;
    for entrada in entradas {
        let entrada = entrada.map_err(|e| Erro::arquivo(pasta, &e))?;
        let caminho = entrada.path();
        let meta = std::fs::symlink_metadata(&caminho).map_err(|e| Erro::arquivo(&caminho, &e))?;
        if meta.is_dir() {
            colher(raiz, &caminho, saida)?;
        } else if meta.is_file() {
            let relativo = caminho
                .strip_prefix(raiz)
                .map_err(|_| {
                    Erro::new(Codigo::Arquivo, "caminho fora da pasta do componente").em(&caminho)
                })?
                .components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/");
            validar_caminho_relativo(&relativo).map_err(|motivo| {
                Erro::new(
                    Codigo::CaminhoNaoPermitido,
                    format!("arquivo que não pode ir ao pacote ({motivo})"),
                )
                .em(&caminho)
            })?;
            saida.push(relativo);
        }
    }
    Ok(())
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::erro::Codigo;
    use tempfile::TempDir;

    /// Uma pasta de programa com o `axiordos-arq.exe` e, se `com_licenca`, as licenças de terceiros dela.
    fn pasta_do_programa(com_licenca: bool) -> TempDir {
        let dir = pasta_do_programa_com_licencas(&[]);
        if com_licenca {
            for (nome, _, _) in LICENCAS_DO_PROGRAMA {
                std::fs::write(dir.path().join(nome), b"MIT").unwrap();
            }
        }
        dir
    }

    /// Uma pasta de programa com o `axiordos-arq.exe` e só as licenças dadas.
    fn pasta_do_programa_com_licencas(licencas: &[&str]) -> TempDir {
        let dir = TempDir::new().expect("pasta temporária");
        std::fs::write(dir.path().join("axiordos-arq.exe"), b"EXE").unwrap();
        for nome in licencas {
            std::fs::write(dir.path().join(nome), b"MIT").unwrap();
        }
        dir
    }

    /// Uma pasta de acervo mínima (como a montada pelo `baixar_pacote.py --zip`).
    fn pasta_do_acervo(com_licencas: bool) -> TempDir {
        let dir = TempDir::new().expect("pasta temporária");
        std::fs::write(dir.path().join("acervo.json"), b"{\"formato\":1}").unwrap();
        std::fs::create_dir_all(dir.path().join("materiais").join("carvalho")).unwrap();
        std::fs::write(
            dir.path()
                .join("materiais")
                .join("carvalho")
                .join("cor.jpg"),
            b"JPEG-SINTETICO",
        )
        .unwrap();
        if com_licencas {
            std::fs::create_dir_all(dir.path().join("LICENCAS")).unwrap();
            std::fs::write(dir.path().join("LICENCAS").join("CC0-1.0.txt"), b"CC0").unwrap();
            std::fs::write(
                dir.path().join("LICENCAS").join("Apache-2.0.txt"),
                b"Apache",
            )
            .unwrap();
        }
        dir
    }

    fn origem(dir: &TempDir) -> Vec<OrigemDeComponente> {
        vec![OrigemDeComponente {
            id: COMPONENTE_OBRIGATORIO.to_string(),
            obrigatorio: true,
            pasta: dir.path().to_path_buf(),
        }]
    }

    /// Um programa "compilado com a chave": a marca cai entre duas partes da leitura.
    fn com_o_leitor_de_revit(dir: &TempDir) {
        let mut bytes = vec![b'x'; TAMANHO_BUFFER - 5];
        bytes.extend_from_slice(MARCA_DO_LEITOR_DE_REVIT);
        bytes.extend_from_slice(b"fim");
        std::fs::write(dir.path().join(NOME_PROGRAMA), bytes).unwrap();
    }

    /// Se o argumento interno do programa mudar, o instalador de venda deixaria de reconhecer o de teste.
    #[test]
    fn a_marca_do_leitor_de_revit_e_o_argumento_do_programa() {
        let filho = include_str!("../../app/src/leitura_rvt/filho.rs");
        let marca = std::str::from_utf8(MARCA_DO_LEITOR_DE_REVIT).unwrap();
        assert!(filho.contains(&format!("pub const ARGUMENTO: &str = \"{marca}\";")));
    }

    #[test]
    fn o_instalador_de_teste_do_revit_nao_se_confunde_com_o_de_venda() {
        let venda = Path::new("axiordos-arq-instalador.exe");
        let teste = Path::new("axiordos-arq-instalador-teste-revit.exe");
        let dir = pasta_do_programa(true);
        let conferir = |saida, de_teste| {
            conferir_o_tipo_de_instalador(dir.path(), saida, de_teste).map_err(|e| e.mensagem)
        };
        assert_eq!(conferir(venda, false), Ok(()));
        assert!(
            conferir(teste, false)
                .unwrap_err()
                .contains("nome do arquivo")
        );
        assert!(
            conferir(teste, true)
                .unwrap_err()
                .contains("--features rvt")
        );
        com_o_leitor_de_revit(&dir);
        assert_eq!(conferir(teste, true), Ok(()));
        assert!(
            conferir(venda, true)
                .unwrap_err()
                .contains("nome do arquivo")
        );
        for saida in [venda, teste] {
            assert!(
                conferir(saida, false)
                    .unwrap_err()
                    .contains("ainda não vai ao cliente")
            );
        }
    }

    #[test]
    fn o_programa_com_o_leitor_de_revit_leva_a_licenca_e_o_aviso_da_rvt() {
        let dir = pasta_do_programa(true);
        std::fs::write(dir.path().join(NOME_AVISO_RVT), b"NOTICE").unwrap();
        let e = empacotar("1.0.0", &origem(&dir)).expect_err("aviso de biblioteca que não vai");
        assert!(e.mensagem.contains("tire o arquivo"), "{}", e.mensagem);

        com_o_leitor_de_revit(&dir);
        let e = empacotar("1.0.0", &origem(&dir)).expect_err("falta a licença");
        assert!(e.mensagem.contains("LICENSE-rvt.txt"), "{}", e.mensagem);
        std::fs::write(dir.path().join("LICENSE-rvt.txt"), b"Apache").unwrap();
        std::fs::remove_file(dir.path().join(NOME_AVISO_RVT)).unwrap();
        let e = empacotar("1.0.0", &origem(&dir)).expect_err("falta o aviso");
        assert!(e.mensagem.contains(NOME_AVISO_RVT), "{}", e.mensagem);
        std::fs::write(dir.path().join(NOME_AVISO_RVT), b"NOTICE").unwrap();
        empacotar("1.0.0", &origem(&dir)).expect("com os dois, vira pacote");
    }

    #[test]
    fn pasta_do_programa_sem_licenca_openskp_nao_vira_pacote() {
        let dir = pasta_do_programa(false);
        let e = empacotar("1.0.0", &origem(&dir)).expect_err("devia recusar a pasta");
        assert_eq!(e.codigo, Codigo::PacoteInvalido);
        assert!(e.mensagem.contains(NOME_LICENCA_OPENSKP), "{}", e.mensagem);
    }

    #[test]
    fn pasta_do_programa_sem_licenca_sketchcraft_nao_vira_pacote() {
        // Com a OpenSKP e sem a do SketchCraft, a recusa nomeia a do SketchCraft.
        let dir = pasta_do_programa_com_licencas(&[NOME_LICENCA_OPENSKP]);
        let e = empacotar("1.0.0", &origem(&dir)).expect_err("devia recusar a pasta");
        assert_eq!(e.codigo, Codigo::PacoteInvalido);
        assert!(
            e.mensagem.contains(NOME_LICENCA_SKETCHCRAFT),
            "{}",
            e.mensagem
        );
    }

    #[test]
    fn pasta_do_programa_sem_avisos_de_terceiros_nao_vira_pacote() {
        // Com as duas licenças MIT e sem o LICENCAS-DE-TERCEIROS.txt, a recusa nomeia o arquivo novo.
        let dir = pasta_do_programa_com_licencas(&[NOME_LICENCA_OPENSKP, NOME_LICENCA_SKETCHCRAFT]);
        let e = empacotar("1.0.0", &origem(&dir)).expect_err("devia recusar a pasta");
        assert_eq!(e.codigo, Codigo::PacoteInvalido);
        assert!(
            e.mensagem.contains(NOME_AVISOS_DE_TERCEIROS),
            "{}",
            e.mensagem
        );
        assert!(e.mensagem.contains("gerar.py"), "{}", e.mensagem);
    }

    #[test]
    fn pasta_do_programa_com_licencas_leva_os_arquivos_no_pacote() {
        let dir = pasta_do_programa(true);
        let bytes = empacotar("1.0.0", &origem(&dir)).expect("devia empacotar");
        let pacote = Pacote::abrir(bytes).expect("o pacote tem de abrir");
        let programa = pacote
            .manifesto
            .componentes
            .iter()
            .find(|c| c.id == COMPONENTE_OBRIGATORIO)
            .expect("componente programa");
        for (nome, _, _) in LICENCAS_DO_PROGRAMA {
            assert!(
                programa.arquivos.iter().any(|a| a.caminho == nome),
                "a licença {nome} tem de estar no componente programa"
            );
        }
    }

    #[test]
    fn componente_que_nao_e_o_programa_nao_precisa_da_licenca() {
        // Só o `programa` carrega a licença; um componente opcional sem ela empacota normal.
        let dir = pasta_do_programa(true);
        // Uma pasta de cycles válida (com os cinco arquivos): o teste prova só a regra da licença.
        let extra = pasta_do_cycles(None);
        let mut componentes = origem(&dir);
        componentes.push(OrigemDeComponente {
            id: "cycles".to_string(),
            obrigatorio: false,
            pasta: extra.path().to_path_buf(),
        });
        assert!(empacotar("1.0.0", &componentes).is_ok());
    }

    /// Uma pasta do motor da foto final com os arquivos obrigatórios (conteúdo inventado).
    fn pasta_do_cycles(sem: Option<&str>) -> TempDir {
        let dir = TempDir::new().expect("pasta temporária");
        for relativo in ARQUIVOS_DO_CYCLES_OBRIGATORIOS {
            if Some(relativo) == sem {
                continue;
            }
            let caminho = dir.path().join(relativo.trim_start_matches("cycles/"));
            std::fs::create_dir_all(caminho.parent().unwrap()).unwrap();
            std::fs::write(caminho, b"motor de teste").unwrap();
        }
        dir
    }

    fn origem_do_cycles(programa: &TempDir, pasta: &Path) -> Vec<OrigemDeComponente> {
        let mut componentes = origem(programa);
        componentes.push(OrigemDeComponente {
            id: COMPONENTE_CYCLES.to_string(),
            obrigatorio: false,
            pasta: pasta.to_path_buf(),
        });
        componentes
    }

    #[test]
    fn cycles_com_os_cinco_arquivos_vai_em_cycles_no_pacote() {
        let programa = pasta_do_programa(true);
        let cycles = pasta_do_cycles(None);
        let bytes = empacotar("1.0.0", &origem_do_cycles(&programa, cycles.path()))
            .expect("devia empacotar");
        let pacote = Pacote::abrir(bytes).expect("o pacote tem de abrir");
        let c = pacote
            .manifesto
            .componentes
            .iter()
            .find(|c| c.id == COMPONENTE_CYCLES)
            .expect("componente cycles");
        for relativo in ARQUIVOS_DO_CYCLES_OBRIGATORIOS {
            assert!(
                c.arquivos.iter().any(|a| a.caminho == relativo),
                "{relativo} tem de estar no componente cycles"
            );
        }
    }

    #[test]
    fn cycles_sem_um_dos_arquivos_recusa_dizendo_qual_falta() {
        for falta in ARQUIVOS_DO_CYCLES_OBRIGATORIOS {
            let programa = pasta_do_programa(true);
            let cycles = pasta_do_cycles(Some(falta));
            let e = empacotar("1.0.0", &origem_do_cycles(&programa, cycles.path()))
                .expect_err("sem um arquivo obrigatório, não empacota");
            assert_eq!(e.codigo, Codigo::PacoteInvalido);
            assert!(e.mensagem.contains(falta), "{}", e.mensagem);
        }
    }

    #[test]
    fn cycles_com_arquivo_vazio_e_recusado() {
        let programa = pasta_do_programa(true);
        let cycles = pasta_do_cycles(None);
        std::fs::write(cycles.path().join("OpenImageDenoise.dll"), b"").unwrap();
        let e = empacotar("1.0.0", &origem_do_cycles(&programa, cycles.path()))
            .expect_err("arquivo de 0 byte não empacota");
        assert_eq!(e.codigo, Codigo::PacoteInvalido);
        assert!(
            e.mensagem.contains("OpenImageDenoise.dll"),
            "{}",
            e.mensagem
        );
    }

    #[test]
    fn componente_acervo_prefixa_em_acervo_e_exige_licencas() {
        let prog = pasta_do_programa(true);
        let acervo_sem = pasta_do_acervo(false);
        let mut sem_lic = origem(&prog);
        sem_lic.push(OrigemDeComponente {
            id: COMPONENTE_ACERVO.to_string(),
            obrigatorio: false,
            pasta: acervo_sem.path().to_path_buf(),
        });
        let e = empacotar("1.0.0", &sem_lic).expect_err("devia exigir LICENCAS");
        assert_eq!(e.codigo, Codigo::PacoteInvalido);

        let acervo_ok = pasta_do_acervo(true);
        let mut com_lic = origem(&prog);
        com_lic.push(OrigemDeComponente {
            id: COMPONENTE_ACERVO.to_string(),
            obrigatorio: false,
            pasta: acervo_ok.path().to_path_buf(),
        });
        let saida_dir = TempDir::new().expect("pasta de saída");
        let zip_path = saida_dir.path().join("pacote.zip");
        let tamanho = empacotar_em_arquivo("1.0.0", &com_lic, &zip_path).expect("empacotar acervo");
        assert!(tamanho > 0);
        let mut pacote = Pacote::abrir_arquivo(&zip_path).expect("abrir pacote do disco");
        let comp = pacote
            .componentes()
            .iter()
            .find(|c| c.id == COMPONENTE_ACERVO)
            .expect("componente acervo");
        assert!(!comp.obrigatorio);
        assert!(
            comp.arquivos
                .iter()
                .any(|a| a.caminho == "acervo/acervo.json")
        );
        assert!(
            comp.arquivos
                .iter()
                .any(|a| a.caminho == "acervo/LICENCAS/CC0-1.0.txt")
        );
        assert!(
            comp.arquivos
                .iter()
                .any(|a| a.caminho == "acervo/materiais/carvalho/cor.jpg")
        );
        assert_eq!(
            pacote.ler("acervo/materiais/carvalho/cor.jpg").unwrap(),
            b"JPEG-SINTETICO"
        );
    }

    #[test]
    fn anexar_pacote_em_executavel_gera_overlay_zip_legivel() {
        let prog = pasta_do_programa(true);
        let acervo = pasta_do_acervo(true);
        let mut origens = origem(&prog);
        origens.push(OrigemDeComponente {
            id: COMPONENTE_ACERVO.to_string(),
            obrigatorio: false,
            pasta: acervo.path().to_path_buf(),
        });

        let tmp = TempDir::new().expect("pasta temporária");
        let zip_path = tmp.path().join("pacote.zip");
        let tam_zip = empacotar_em_arquivo("1.2.3", &origens, &zip_path).expect("empacotar");

        // Simula cabeçalho PE ("MZ...") + corpo de executável maior que 1 buffer (256 KiB).
        let mut exe_falso = vec![0u8; TAMANHO_BUFFER + 4096];
        exe_falso[0..4].copy_from_slice(b"MZ\x90\x00");
        for (i, b) in exe_falso[4..].iter_mut().enumerate() {
            *b = ((i.wrapping_mul(31).wrapping_add(7)) & 0xff) as u8;
        }
        let base_path = tmp.path().join("instalador-base.exe");
        std::fs::write(&base_path, &exe_falso).unwrap();

        let final_path = tmp.path().join("axiordos-arq-instalador.exe");
        let tam_final =
            anexar_pacote_em_executavel(&base_path, &zip_path, &final_path).expect("anexar");
        assert_eq!(tam_final, exe_falso.len() as u64 + tam_zip);

        // O prefixo executável permanece intacto no início do arquivo.
        let bytes_finais = std::fs::read(&final_path).unwrap();
        assert_eq!(&bytes_finais[..exe_falso.len()], exe_falso.as_slice());

        // Pacote::abrir_arquivo localiza o diretório central no fim e lê cada entrada íntegra.
        let mut pacote = Pacote::abrir_arquivo(&final_path).expect("abrir overlay ZIP");
        assert_eq!(pacote.manifesto.versao, "1.2.3");
        assert_eq!(pacote.ler("axiordos-arq.exe").unwrap(), b"EXE");
        assert_eq!(
            pacote.ler("acervo/materiais/carvalho/cor.jpg").unwrap(),
            b"JPEG-SINTETICO"
        );
    }

    /// Uma pasta de biblioteca (objetos ou extra) como a do `baixar_pacote.py`: o `acervo.json` lista
    /// `listados` (caminho, bytes e sha256 do conteúdo dado), e a pasta tem `release.json`, `LEIA-ME.md`,
    /// as licenças dadas e os `arquivos` (que podem não estar no manifesto).
    fn pasta_de_biblioteca(
        licencas: &[&str],
        listados: &[(&str, &[u8])],
        arquivos: &[(&str, &[u8])],
    ) -> TempDir {
        let dir = TempDir::new().expect("pasta temporária");
        let entradas: Vec<String> = listados
            .iter()
            .map(|(caminho, bytes)| {
                format!(
                    r#"{{"caminho":"{caminho}","bytes":{},"sha256":"{}"}}"#,
                    bytes.len(),
                    crate::pacote::sha256_hex(bytes)
                )
            })
            .collect();
        let manifesto = format!(
            r#"{{"formato":1,"versao":"acervo-objetos-teste","itens":[{{"id":"x","arquivos":[{}]}}]}}"#,
            entradas.join(",")
        );
        std::fs::write(dir.path().join("acervo.json"), manifesto).unwrap();
        std::fs::write(dir.path().join("release.json"), b"{}").unwrap();
        std::fs::write(dir.path().join("LEIA-ME.md"), b"Leia-me").unwrap();
        std::fs::create_dir_all(dir.path().join("LICENCAS")).unwrap();
        for nome in licencas {
            std::fs::write(dir.path().join("LICENCAS").join(nome), b"LIC").unwrap();
        }
        for (caminho, bytes) in listados.iter().chain(arquivos.iter()) {
            let destino = crate::pacote::caminho_no_disco(dir.path(), caminho);
            std::fs::create_dir_all(destino.parent().unwrap()).unwrap();
            std::fs::write(destino, bytes).unwrap();
        }
        dir
    }

    /// As origens de um programa (com as licenças) e de um componente de biblioteca. O `TempDir` do
    /// programa tem de ficar vivo com o chamador, senão a pasta some antes do empacotamento.
    fn origem_com_biblioteca(prog: &TempDir, id: &str, pasta: &Path) -> Vec<OrigemDeComponente> {
        let mut origens = origem(prog);
        origens.push(OrigemDeComponente {
            id: id.to_string(),
            obrigatorio: false,
            pasta: pasta.to_path_buf(),
        });
        origens
    }

    #[test]
    fn pasta_de_objetos_completa_empacota_com_prefixo_acervo_objetos() {
        let objetos = pasta_de_biblioteca(
            &["CC0-1.0.txt", "Apache-2.0.txt"],
            &[("objetos/cadeira.glb", b"GLB-CADEIRA")],
            &[],
        );
        let prog = pasta_do_programa(true);
        let origens = origem_com_biblioteca(&prog, COMPONENTE_OBJETOS, objetos.path());
        let bytes = empacotar("1.0.0", &origens).expect("devia empacotar");
        let pacote = Pacote::abrir(bytes).expect("o pacote tem de abrir");
        let comp = pacote
            .componentes()
            .iter()
            .find(|c| c.id == COMPONENTE_OBJETOS)
            .expect("componente acervo-objetos");
        assert!(!comp.obrigatorio);
        for caminho in [
            "acervo-objetos/acervo.json",
            "acervo-objetos/objetos/cadeira.glb",
            "acervo-objetos/LICENCAS/CC0-1.0.txt",
        ] {
            assert!(
                comp.arquivos.iter().any(|a| a.caminho == caminho),
                "falta {caminho} no componente"
            );
        }
    }

    #[test]
    fn objeto_listado_no_manifesto_sem_arquivo_na_pasta_e_erro() {
        let objetos = pasta_de_biblioteca(
            &["CC0-1.0.txt", "Apache-2.0.txt"],
            &[("objetos/falta.glb", b"GLB")],
            &[],
        );
        std::fs::remove_file(objetos.path().join("objetos").join("falta.glb")).unwrap();
        let prog = pasta_do_programa(true);
        let origens = origem_com_biblioteca(&prog, COMPONENTE_OBJETOS, objetos.path());
        let e = empacotar("1.0.0", &origens).expect_err("falta de arquivo listado é erro");
        assert_eq!(e.codigo, Codigo::PacoteInvalido);
        assert!(e.mensagem.contains("objetos/falta.glb"), "{}", e.mensagem);
    }

    #[test]
    fn objeto_com_hash_diferente_do_manifesto_e_erro() {
        let objetos = pasta_de_biblioteca(
            &["CC0-1.0.txt", "Apache-2.0.txt"],
            &[("objetos/cadeira.glb", b"GLB-CADEIRA")],
            &[],
        );
        std::fs::write(
            objetos.path().join("objetos").join("cadeira.glb"),
            b"GLB-OUTRO",
        )
        .unwrap();
        let prog = pasta_do_programa(true);
        let origens = origem_com_biblioteca(&prog, COMPONENTE_OBJETOS, objetos.path());
        let e = empacotar("1.0.0", &origens).expect_err("hash diferente é erro");
        assert_eq!(e.codigo, Codigo::PacoteInvalido);
        assert!(e.mensagem.contains("cadeira.glb"), "{}", e.mensagem);
        assert!(e.mensagem.contains("sha256"), "{}", e.mensagem);
    }

    #[test]
    fn arquivo_da_pasta_fora_do_acervo_json_e_erro() {
        let objetos = pasta_de_biblioteca(
            &["CC0-1.0.txt", "Apache-2.0.txt"],
            &[("objetos/cadeira.glb", b"GLB-CADEIRA")],
            &[("objetos/sobra.glb", b"SOBRA")],
        );
        let prog = pasta_do_programa(true);
        let origens = origem_com_biblioteca(&prog, COMPONENTE_OBJETOS, objetos.path());
        let e = empacotar("1.0.0", &origens).expect_err("arquivo solto é erro");
        assert_eq!(e.codigo, Codigo::PacoteInvalido);
        assert!(e.mensagem.contains("sobra.glb"), "{}", e.mensagem);
    }

    #[test]
    fn pasta_de_objetos_sem_itens_fica_fora_do_pacote() {
        // Sem item nenhum no manifesto, o componente não existe no pacote: a tela não oferece uma
        // opção de 0 modelos.
        let objetos = pasta_de_biblioteca(&["CC0-1.0.txt", "Apache-2.0.txt"], &[], &[]);
        let prog = pasta_do_programa(true);
        let origens = origem_com_biblioteca(&prog, COMPONENTE_OBJETOS, objetos.path());
        let bytes = empacotar("1.0.0", &origens).expect("sem itens, empacota sem o componente");
        let pacote = Pacote::abrir(bytes).expect("o pacote tem de abrir");
        assert!(
            pacote
                .componentes()
                .iter()
                .all(|c| c.id != COMPONENTE_OBJETOS),
            "a pasta sem itens não pode virar componente"
        );
    }

    #[test]
    fn licenca_fora_da_regra_do_programa_e_recusada() {
        // Em LICENCAS/ só entra texto .txt de um nível, como o programa lê.
        let objetos = pasta_de_biblioteca(
            &["CC0-1.0.txt", "Apache-2.0.txt", "Copia.exe"],
            &[("objetos/cadeira.glb", b"GLB-CADEIRA")],
            &[],
        );
        let prog = pasta_do_programa(true);
        let origens = origem_com_biblioteca(&prog, COMPONENTE_OBJETOS, objetos.path());
        let e = empacotar("1.0.0", &origens).expect_err("um .exe em LICENCAS/ é recusado");
        assert_eq!(e.codigo, Codigo::PacoteInvalido);
        assert!(e.mensagem.contains("Copia.exe"), "{}", e.mensagem);
    }

    #[test]
    fn manifesto_de_outro_pacote_na_pasta_de_objetos_e_recusado() {
        // A versão do acervo.json tem de começar com o prefixo do componente: um manifesto do extra
        // numa pasta de objetos é recusado.
        let objetos = pasta_de_biblioteca(
            &["CC0-1.0.txt", "Apache-2.0.txt"],
            &[("objetos/cadeira.glb", b"GLB-CADEIRA")],
            &[],
        );
        let caminho = objetos.path().join("acervo.json");
        let texto = std::fs::read_to_string(&caminho).unwrap();
        std::fs::write(
            &caminho,
            texto.replace("acervo-objetos-teste", "acervo-extra-v1"),
        )
        .unwrap();
        let prog = pasta_do_programa(true);
        let origens = origem_com_biblioteca(&prog, COMPONENTE_OBJETOS, objetos.path());
        let e = empacotar("1.0.0", &origens).expect_err("manifesto de outro pacote é recusado");
        assert_eq!(e.codigo, Codigo::PacoteInvalido);
        assert!(e.mensagem.contains("acervo-objetos-"), "{}", e.mensagem);
    }

    #[test]
    fn extra_sem_licenca_cc_by_nao_vira_pacote() {
        // O extra leva a CC BY 4.0: sem o texto dela, a pasta é recusada (o crédito depende dela).
        let extra = pasta_de_biblioteca(&["CC0-1.0.txt"], &[("objetos/a.glb", b"GLB")], &[]);
        let prog = pasta_do_programa(true);
        let origens = origem_com_biblioteca(&prog, COMPONENTE_EXTRA, extra.path());
        let e = empacotar("1.0.0", &origens).expect_err("sem CC-BY-4.0 não empacota");
        assert_eq!(e.codigo, Codigo::PacoteInvalido);
        assert!(e.mensagem.contains("CC-BY-4.0.txt"), "{}", e.mensagem);
    }

    #[test]
    fn extra_completo_empacota_com_prefixo_acervo_extra() {
        let extra = pasta_de_biblioteca(&["CC-BY-4.0.txt"], &[("objetos/a.glb", b"GLB-A")], &[]);
        let caminho = extra.path().join("acervo.json");
        let texto = std::fs::read_to_string(&caminho).unwrap();
        std::fs::write(
            &caminho,
            texto.replace("acervo-objetos-teste", "acervo-extra-v1"),
        )
        .unwrap();
        let prog = pasta_do_programa(true);
        let origens = origem_com_biblioteca(&prog, COMPONENTE_EXTRA, extra.path());
        let bytes = empacotar("1.0.0", &origens).expect("devia empacotar");
        let pacote = Pacote::abrir(bytes).expect("o pacote tem de abrir");
        let comp = pacote
            .componentes()
            .iter()
            .find(|c| c.id == COMPONENTE_EXTRA)
            .expect("componente acervo-extra");
        assert!(
            comp.arquivos
                .iter()
                .any(|a| a.caminho == "acervo-extra/LICENCAS/CC-BY-4.0.txt")
        );
        assert!(
            comp.arquivos
                .iter()
                .any(|a| a.caminho == "acervo-extra/objetos/a.glb")
        );
    }
}
