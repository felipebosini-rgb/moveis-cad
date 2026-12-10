//! Monta o pacote do programa (o ZIP com `manifesto.json`) a partir das pastas do build.
//!
//! O mesmo `validar_manifesto` do leitor confere o resultado, então o empacotador nunca gera um
//! pacote que o instalador recusaria. Os arquivos do componente `programa` precisam incluir o
//! `axiordos-arq.exe` (confere o `validar_manifesto`) e o `LICENSE-OpenSKP.txt` (confere só este
//! empacotador: pacotes antigos sem ele continuam sendo lidos pelo instalador).

use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};

use zip::CompressionMethod;
use zip::write::SimpleFileOptions;

use crate::erro::{Codigo, Erro, Resultado};
use crate::pacote::{
    ArquivoDoPacote, COMPONENTE_OBRIGATORIO, Componente, FORMATO, Manifesto, NOME_MANIFESTO,
    PRODUTO, Pacote, sha256_hex, validar_caminho_relativo, validar_manifesto,
};

/// O arquivo com a licença MIT da OpenSKP (leitura de .skp), que vai junto do programa: a MIT pede
/// o aviso de copyright e o texto nas cópias. A pasta do programa sem ele não vira pacote.
pub const NOME_LICENCA_OPENSKP: &str = "LICENSE-OpenSKP.txt";

/// Uma pasta de componente a empacotar.
#[derive(Clone, Debug)]
pub struct OrigemDeComponente {
    pub id: String,
    pub obrigatorio: bool,
    pub pasta: PathBuf,
}

/// Junta os componentes num pacote ZIP e devolve os bytes. Confere o resultado relendo o pacote.
pub fn empacotar(versao: &str, componentes: &[OrigemDeComponente]) -> Resultado<Vec<u8>> {
    let mut conteudos: Vec<(String, Vec<u8>)> = Vec::new();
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
        if origem.id == COMPONENTE_OBRIGATORIO
            && !encontrados.iter().any(|r| r == NOME_LICENCA_OPENSKP)
        {
            return Err(Erro::new(
                Codigo::PacoteInvalido,
                format!(
                    "a pasta do programa precisa ter {NOME_LICENCA_OPENSKP} (a licença MIT da OpenSKP, \
                     leitura de .skp): copie third_party\\openskp\\LICENSE para ela com esse nome"
                ),
            ));
        }
        for relativo in encontrados {
            let caminho = origem.pasta.join(relativo_no_disco(&relativo));
            let bytes = std::fs::read(&caminho).map_err(|e| Erro::arquivo(&caminho, &e))?;
            let arquivo = ArquivoDoPacote {
                caminho: relativo.clone(),
                tamanho: bytes.len() as u64,
                sha256: sha256_hex(&bytes),
            };
            conteudos.push((relativo, bytes));
            arquivos.push(arquivo);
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

    let opcoes = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    escrever(&mut zip, NOME_MANIFESTO, &manifesto_bytes, opcoes)?;
    for (relativo, bytes) in &conteudos {
        escrever(&mut zip, relativo, bytes, opcoes)?;
    }
    let bytes = zip
        .finish()
        .map_err(|e| {
            Erro::new(
                Codigo::Arquivo,
                format!("não consegui fechar o pacote: {e}"),
            )
        })?
        .into_inner();
    // Confere o que foi gerado, com o mesmo leitor do instalador.
    Pacote::abrir(bytes.clone())?;
    Ok(bytes)
}

fn escrever(
    zip: &mut zip::ZipWriter<Cursor<Vec<u8>>>,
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

    /// Uma pasta de programa com o `axiordos-arq.exe` e, se `com_licenca`, o `LICENSE-OpenSKP.txt`.
    fn pasta_do_programa(com_licenca: bool) -> TempDir {
        let dir = TempDir::new().expect("pasta temporária");
        std::fs::write(dir.path().join("axiordos-arq.exe"), b"EXE").unwrap();
        if com_licenca {
            std::fs::write(dir.path().join(NOME_LICENCA_OPENSKP), b"MIT").unwrap();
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
    fn pasta_do_programa_com_licenca_openskp_leva_o_arquivo_no_pacote() {
        let dir = pasta_do_programa(true);
        let bytes = empacotar("1.0.0", &origem(&dir)).expect("devia empacotar");
        let pacote = Pacote::abrir(bytes).expect("o pacote tem de abrir");
        let programa = pacote
            .manifesto
            .componentes
            .iter()
            .find(|c| c.id == COMPONENTE_OBRIGATORIO)
            .expect("componente programa");
        assert!(
            programa
                .arquivos
                .iter()
                .any(|a| a.caminho == NOME_LICENCA_OPENSKP),
            "a licença tem de estar no componente programa"
        );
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
}
