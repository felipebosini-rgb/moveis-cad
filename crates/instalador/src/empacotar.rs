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
    ArquivoDoPacote, COMPONENTE_ACERVO, COMPONENTE_OBRIGATORIO, Componente, FORMATO, Manifesto,
    NOME_MANIFESTO, PRODUTO, Pacote, TAMANHO_BUFFER, resumo_para_hex, sha256_de_arquivo,
    validar_caminho_relativo, validar_manifesto,
};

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

/// Manifesto obrigatório dentro do componente `acervo`.
pub const NOME_MANIFESTO_ACERVO: &str = "acervo/acervo.json";

/// Textos de licença obrigatórios dentro do componente `acervo` (os mesmos exigidos por
/// `acervo::Acervo::abrir`).
pub const LICENCAS_ACERVO_OBRIGATORIAS: [&str; 2] = [
    "acervo/LICENCAS/CC0-1.0.txt",
    "acervo/LICENCAS/Apache-2.0.txt",
];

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
        let prefixar_acervo = origem.id == COMPONENTE_ACERVO
            && !encontrados.is_empty()
            && !encontrados.iter().all(|r| r.starts_with("acervo/"));

        let mut caminhos_no_pacote: Vec<(String, PathBuf)> = Vec::with_capacity(encontrados.len());
        for relativo in encontrados {
            let caminho_no_disco = origem.pasta.join(relativo_no_disco(&relativo));
            let caminho_no_pacote = if prefixar_acervo {
                let prefixado = format!("acervo/{relativo}");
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
            for (nome, motivo, como_obter) in LICENCAS_DO_PROGRAMA {
                if !caminhos_no_pacote.iter().any(|(r, _)| r == nome) {
                    return Err(Erro::new(
                        Codigo::PacoteInvalido,
                        format!("a pasta do programa precisa ter {nome} ({motivo}): {como_obter}"),
                    ));
                }
            }
        }

        if origem.id == COMPONENTE_ACERVO {
            conferir_estrutura_acervo(&caminhos_no_pacote)?;
        }

        for (caminho_no_pacote, caminho_no_disco) in caminhos_no_pacote {
            let (tamanho, sha256) = sha256_de_arquivo(&caminho_no_disco)?;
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
        let extra = TempDir::new().expect("pasta temporária");
        std::fs::write(extra.path().join("dados.bin"), b"x").unwrap();
        let mut componentes = origem(&dir);
        componentes.push(OrigemDeComponente {
            id: "cycles".to_string(),
            obrigatorio: false,
            pasta: extra.path().to_path_buf(),
        });
        assert!(empacotar("1.0.0", &componentes).is_ok());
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
}
