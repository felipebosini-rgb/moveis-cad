//! A pasta do acervo instalada: abre o manifesto, confere os arquivos e lê um arquivo com conferência.
//!
//! O programa só lê a pasta; nunca escreve nela. Links simbólicos são recusados e nunca seguidos
//! (checados com `symlink_metadata`, em cada pedaço do caminho). A varredura de arquivos soltos tem
//! limite de entradas e de profundidade.

use std::collections::HashSet;
use std::fs::{self, File, Metadata};
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::erro::{ErroAcervo, Problema};
use crate::manifesto::{
    ARQUIVO_MAXIMO_BYTES, Item, MANIFESTO_MAXIMO_BYTES, Manifesto, Papel, TipoDePacote,
    hexadecimal, ler_manifesto, sha256_hex, textos_de_licenca_da_pasta,
};

/// Arquivos que podem estar na pasta sem constar do manifesto: o próprio `acervo.json`, os textos
/// de `LICENCAS/*.txt` e os documentos da pasta do repositório (`LEIA-ME.md`, `release.json`).
const SOLTOS_PERMITIDOS: [&str; 3] = ["acervo.json", "LEIA-ME.md", "release.json"];

/// Tamanho do bloco de leitura na conferência completa (sha256 em blocos, sem carregar o arquivo inteiro).
const TAMANHO_BLOCO: usize = 1024 * 1024;
/// Limite de entradas (arquivos e pastas) na varredura de arquivos soltos.
const ENTRADAS_MAXIMAS: usize = 10_000;
/// Limite de níveis de pasta na varredura de arquivos soltos.
const PROFUNDIDADE_MAXIMA: usize = 8;

/// Quanto a conferência da pasta olha: só o tamanho (rápida) ou também o sha256 (completa).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Conferencia {
    Tamanho,
    Completa,
}

/// Uma pasta do acervo com o manifesto já lido e validado. Os campos são privados: só [`Acervo::abrir`]
/// monta um `Acervo`, então quem tem um `Acervo` tem sempre um manifesto validado.
#[derive(Debug, Clone, PartialEq)]
pub struct Acervo {
    pasta: PathBuf,
    manifesto: Manifesto,
}

impl Acervo {
    /// Pasta do acervo (a que contém `acervo.json`).
    pub fn pasta(&self) -> &Path {
        &self.pasta
    }

    /// Manifesto validado desta pasta.
    pub fn manifesto(&self) -> &Manifesto {
        &self.manifesto
    }

    /// Qual pacote é esta pasta (principal ou de objetos), pela versão do manifesto.
    pub fn tipo(&self) -> TipoDePacote {
        self.manifesto.tipo()
    }

    /// Abre a pasta: lê `acervo.json` (com limite de tamanho), valida, e confere que os dois textos
    /// de licença e todo `aviso` citado existem.
    pub fn abrir(pasta: &Path) -> Result<Acervo, ErroAcervo> {
        let bytes = ler_limitado(&pasta.join("acervo.json"), MANIFESTO_MAXIMO_BYTES as u64)?;
        let manifesto = ler_manifesto(&bytes)?;

        for relativo in textos_de_licenca_da_pasta(manifesto.tipo()) {
            let presente =
                matches!(verificar_caminho(pasta, relativo), Ok(Some(meta)) if meta.is_file());
            if !presente {
                return Err(ErroAcervo::Pasta(format!(
                    "falta o texto da licença {relativo} (sem ele a pasta não é aberta)"
                )));
            }
        }
        for item in &manifesto.itens {
            let Some(aviso) = &item.aviso else { continue };
            let presente =
                matches!(verificar_caminho(pasta, aviso), Ok(Some(meta)) if meta.is_file());
            if !presente {
                return Err(ErroAcervo::Pasta(format!(
                    "item \"{}\": falta o aviso {aviso}",
                    item.id
                )));
            }
        }
        Ok(Acervo {
            pasta: pasta.to_path_buf(),
            manifesto,
        })
    }

    /// Confere a pasta contra o manifesto e devolve todos os problemas (vazio = tudo certo).
    pub fn conferir(&self, modo: Conferencia) -> Vec<Problema> {
        let mut problemas = Vec::new();
        for item in &self.manifesto.itens {
            for arquivo in &item.arquivos {
                self.conferir_arquivo(
                    &arquivo.caminho,
                    arquivo.bytes,
                    &arquivo.sha256,
                    modo,
                    &mut problemas,
                );
            }
        }
        self.procurar_soltos(&mut problemas);
        problemas
    }

    /// O item com este id, se existir.
    pub fn item(&self, id: &str) -> Option<&Item> {
        self.manifesto.itens.iter().find(|item| item.id == id)
    }

    /// Lê o primeiro arquivo do papel do item `id`. Lê no máximo `bytes`+1 (não confia no tamanho do disco),
    /// e só devolve os bytes se o tamanho e o sha256 baterem com o manifesto.
    pub fn ler_arquivo(&self, id: &str, papel: Papel) -> Result<Vec<u8>, ErroAcervo> {
        let item = self
            .item(id)
            .ok_or_else(|| ErroAcervo::Pasta(format!("não há item \"{id}\" no acervo")))?;
        let arquivo = item
            .arquivos
            .iter()
            .find(|a| a.papel == papel)
            .ok_or_else(|| {
                ErroAcervo::Pasta(format!(
                    "o item \"{}\" não tem arquivo do papel {}",
                    item.id,
                    papel.nome()
                ))
            })?;
        if arquivo.bytes == 0 || arquivo.bytes > ARQUIVO_MAXIMO_BYTES {
            return Err(ErroAcervo::Pasta(format!(
                "{}: tamanho {} fora do aceito (de 1 a {ARQUIVO_MAXIMO_BYTES} bytes)",
                arquivo.caminho, arquivo.bytes
            )));
        }
        // Entre a conferência do caminho e a abertura há uma janela: quem tem escrita na pasta pode trocar
        // o arquivo nesse intervalo. O sha256 confere o conteúdo que foi lido, então o arquivo trocado não passa.
        let meta = verificar_caminho(&self.pasta, &arquivo.caminho)
            .map_err(ErroAcervo::Pasta)?
            .ok_or_else(|| ErroAcervo::Pasta(format!("{}: arquivo faltando", arquivo.caminho)))?;
        if !meta.is_file() {
            return Err(ErroAcervo::Pasta(format!(
                "{}: não é arquivo comum",
                arquivo.caminho
            )));
        }
        let bytes = ler_limitado(
            &self.pasta.join(caminho_no_disco(&arquivo.caminho)),
            arquivo.bytes,
        )?;
        if bytes.len() as u64 != arquivo.bytes {
            return Err(ErroAcervo::Pasta(format!(
                "{}: tamanho diferente do manifesto",
                arquivo.caminho
            )));
        }
        if sha256_hex(&bytes) != arquivo.sha256 {
            return Err(ErroAcervo::Pasta(format!(
                "{}: hash diferente do manifesto (arquivo alterado)",
                arquivo.caminho
            )));
        }
        Ok(bytes)
    }

    fn conferir_arquivo(
        &self,
        caminho: &str,
        bytes_esperados: u64,
        sha_esperado: &str,
        modo: Conferencia,
        problemas: &mut Vec<Problema>,
    ) {
        let mut problema = |descricao: String| {
            problemas.push(Problema {
                caminho: caminho.to_string(),
                descricao,
            })
        };
        let meta = match verificar_caminho(&self.pasta, caminho) {
            Err(motivo) => return problema(motivo),
            Ok(None) => return problema("arquivo faltando".into()),
            Ok(Some(meta)) => meta,
        };
        if !meta.is_file() {
            return problema("não é arquivo comum".into());
        }
        if meta.len() != bytes_esperados {
            return problema(format!(
                "tamanho diferente: o manifesto diz {bytes_esperados} bytes e o disco tem {}",
                meta.len()
            ));
        }
        if modo == Conferencia::Completa {
            // O sha256 é calculado sobre os bytes que foram lidos, em blocos: o arquivo só passa se o conteúdo bater.
            match sha256_limitado(&self.pasta.join(caminho_no_disco(caminho)), bytes_esperados) {
                Err(erro) => problema(erro.to_string()),
                Ok(sha) if sha != sha_esperado => {
                    problema("hash diferente do manifesto (sha256)".into())
                }
                Ok(_) => {}
            }
        }
    }

    /// Procura arquivos que estão na pasta mas não constam do manifesto (e não são permitidos sem registro).
    fn procurar_soltos(&self, problemas: &mut Vec<Problema>) {
        let registrados: HashSet<String> = self
            .manifesto
            .itens
            .iter()
            .flat_map(|item| item.arquivos.iter())
            .map(|arquivo| arquivo.caminho.clone())
            .collect();
        let registrados_sem_caixa = registrados.iter().map(|c| c.to_ascii_lowercase()).collect();
        let mut varredura = Varredura {
            entradas: 0,
            registrados,
            registrados_sem_caixa,
            problemas,
        };
        varredura.pasta(&self.pasta, "", 0);
    }
}

/// Caminho padrão da pasta do pacote principal (`acervo/`). Ver [`procurar_pasta_do`].
pub fn procurar_pasta() -> Option<PathBuf> {
    procurar_pasta_do(TipoDePacote::Principal)
}

/// Caminho padrão da pasta de um pacote: `acervo/` ou `acervo-objetos/`, ao lado do executável ou, só em
/// build de depuração, também a pasta da raiz do repositório. Só conta se tiver `acervo.json`. Nunca entra
/// em pânico.
pub fn procurar_pasta_do(tipo: TipoDePacote) -> Option<PathBuf> {
    if let Some(candidata) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|pasta| pasta.join(tipo.nome_da_pasta())))
        && tem_manifesto(&candidata)
    {
        return Some(candidata);
    }
    #[cfg(debug_assertions)]
    {
        let candidata = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join(tipo.nome_da_pasta());
        if tem_manifesto(&candidata) {
            return Some(candidata);
        }
    }
    None
}

/// Se a pasta tem um `acervo.json` (arquivo comum, sem link). Sem ele a pasta é um pacote não instalado.
pub(crate) fn tem_manifesto(pasta: &Path) -> bool {
    fs::symlink_metadata(pasta.join("acervo.json")).is_ok_and(|meta| meta.is_file())
}

/// Varredura recursiva de arquivos soltos, com limites de entradas e de profundidade.
struct Varredura<'a> {
    entradas: usize,
    /// Caminhos registrados, exatos (como estão no manifesto).
    registrados: HashSet<String>,
    /// Os mesmos caminhos em minúsculas: só usados no Windows, onde a caixa não diferencia arquivos.
    registrados_sem_caixa: HashSet<String>,
    problemas: &'a mut Vec<Problema>,
}

impl Varredura<'_> {
    /// Confere uma pasta; devolve `false` quando um limite foi atingido e a varredura deve parar.
    fn pasta(&mut self, disco: &Path, relativa: &str, profundidade: usize) -> bool {
        let entradas = match fs::read_dir(disco) {
            Ok(entradas) => entradas,
            Err(erro) => {
                self.problemas.push(Problema {
                    caminho: relativa.to_string(),
                    descricao: format!("não foi possível listar a pasta: {erro}"),
                });
                return true;
            }
        };
        for entrada in entradas {
            self.entradas += 1;
            if self.entradas > ENTRADAS_MAXIMAS {
                self.problemas.push(Problema {
                    caminho: relativa.to_string(),
                    descricao: format!(
                        "varredura interrompida: mais de {ENTRADAS_MAXIMAS} entradas"
                    ),
                });
                return false;
            }
            let Ok(entrada) = entrada else { continue };
            let nome = entrada.file_name().to_string_lossy().into_owned();
            let caminho = if relativa.is_empty() {
                nome.clone()
            } else {
                format!("{relativa}/{nome}")
            };
            let Ok(meta) = fs::symlink_metadata(entrada.path()) else {
                continue;
            };
            if meta.file_type().is_symlink() {
                // Link que é arquivo do manifesto já foi apontado pela conferência do item.
                if !self.e_registrado(&caminho) {
                    self.problemas.push(Problema {
                        caminho,
                        descricao: "link simbólico (recusado, nunca seguido)".into(),
                    });
                }
            } else if meta.is_dir() {
                if profundidade + 1 > PROFUNDIDADE_MAXIMA {
                    self.problemas.push(Problema {
                        caminho,
                        descricao: format!(
                            "pastas aninhadas demais (mais de {PROFUNDIDADE_MAXIMA} níveis)"
                        ),
                    });
                    return false;
                }
                if !self.pasta(&entrada.path(), &caminho, profundidade + 1) {
                    return false;
                }
            } else if !self.e_registrado(&caminho) {
                // Registrado: a conferência do item já olhou tipo, tamanho e sha256.
                if !meta.is_file() {
                    // FIFO, socket ou dispositivo: não é arquivo comum, mesmo com nome permitido.
                    self.problemas.push(Problema {
                        caminho,
                        descricao: "não é arquivo comum (FIFO, socket ou dispositivo) e não consta do manifesto"
                            .into(),
                    });
                } else if !self.permitido_sem_registro(&caminho) {
                    self.problemas.push(Problema {
                        caminho,
                        descricao: "arquivo solto: não consta do manifesto".into(),
                    });
                }
            }
        }
        true
    }

    /// Caminho que consta do manifesto. No Linux a caixa conta (`COR.jpg` é outro arquivo de `cor.jpg`);
    /// no Windows e no macOS (NTFS e APFS por padrão não diferenciam caixa) o nome sem caixa é o mesmo
    /// arquivo, então vale a comparação sem caixa.
    fn e_registrado(&self, caminho: &str) -> bool {
        self.registrados.contains(caminho)
            || ((cfg!(windows) || cfg!(target_os = "macos"))
                && self
                    .registrados_sem_caixa
                    .contains(&caminho.to_ascii_lowercase()))
    }

    fn permitido_sem_registro(&self, caminho: &str) -> bool {
        if SOLTOS_PERMITIDOS.contains(&caminho) {
            return true;
        }
        caminho
            .strip_prefix("LICENCAS/")
            .is_some_and(|nome| !nome.contains('/') && nome.ends_with(".txt"))
    }
}

/// Anda pelo caminho relativo conferindo cada pedaço com `symlink_metadata`.
/// `Ok(None)`: algum pedaço não existe. `Err`: link simbólico, pedaço que não é pasta, ou caminho inválido.
/// `Ok(Some(meta))`: o metadado do último pedaço (que não é link).
fn verificar_caminho(pasta: &Path, relativo: &str) -> Result<Option<Metadata>, String> {
    let partes: Vec<&str> = relativo.split('/').collect();
    let mut atual = pasta.to_path_buf();
    for (indice, parte) in partes.iter().enumerate() {
        let segmento_valido = matches!(
            Path::new(parte).components().next(),
            Some(Component::Normal(_))
        ) && Path::new(parte).components().count() == 1;
        if !segmento_valido {
            return Err(format!("{relativo}: caminho inválido"));
        }
        atual.push(parte);
        let meta = match fs::symlink_metadata(&atual) {
            Err(erro) if erro.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(erro) => return Err(format!("{relativo}: não foi possível ler ({erro})")),
            Ok(meta) => meta,
        };
        if meta.file_type().is_symlink() {
            return Err(format!(
                "{relativo}: link simbólico (recusado, nunca seguido)"
            ));
        }
        let ultimo = indice + 1 == partes.len();
        if ultimo {
            return Ok(Some(meta));
        }
        if !meta.is_dir() {
            return Err(format!("{relativo}: um pedaço do caminho não é pasta"));
        }
    }
    Ok(None)
}

/// Lê um arquivo comum sem passar de `maximo` bytes (lê `maximo`+1 para saber se passou).
fn ler_limitado(caminho: &Path, maximo: u64) -> Result<Vec<u8>, ErroAcervo> {
    let arquivo = abrir_arquivo_comum(caminho)?;
    let mut bytes = Vec::new();
    arquivo
        .take(maximo.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|erro| ErroAcervo::io(caminho, erro))?;
    if bytes.len() as u64 > maximo {
        return Err(ErroAcervo::Pasta(format!(
            "{}: maior que o esperado ({maximo} bytes no máximo)",
            caminho.display()
        )));
    }
    Ok(bytes)
}

/// sha256 de um arquivo comum, lido em blocos de 1 MiB e sem passar de `maximo` bytes. Não carrega o
/// arquivo inteiro na memória, e a conta cobre exatamente o conteúdo lido.
fn sha256_limitado(caminho: &Path, maximo: u64) -> Result<String, ErroAcervo> {
    let arquivo = abrir_arquivo_comum(caminho)?;
    let mut leitor = arquivo.take(maximo.saturating_add(1));
    let mut digest = Sha256::new();
    let mut bloco = vec![0u8; TAMANHO_BLOCO];
    let mut total = 0u64;
    loop {
        let lidos = leitor
            .read(&mut bloco)
            .map_err(|erro| ErroAcervo::io(caminho, erro))?;
        if lidos == 0 {
            break;
        }
        total += lidos as u64;
        digest.update(&bloco[..lidos]);
    }
    if total > maximo {
        return Err(ErroAcervo::Pasta(format!(
            "{}: maior que o esperado ({maximo} bytes no máximo)",
            caminho.display()
        )));
    }
    Ok(hexadecimal(&digest.finalize()))
}

/// Abre um arquivo comum: recusa link simbólico e qualquer outro tipo (FIFO, dispositivo, pasta).
fn abrir_arquivo_comum(caminho: &Path) -> Result<File, ErroAcervo> {
    let meta = fs::symlink_metadata(caminho).map_err(|erro| ErroAcervo::io(caminho, erro))?;
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err(ErroAcervo::Pasta(format!(
            "{}: não é arquivo comum (link simbólico ou outro tipo)",
            caminho.display()
        )));
    }
    File::open(caminho).map_err(|erro| ErroAcervo::io(caminho, erro))
}

/// Caminho relativo com `/` convertido para o caminho do sistema.
pub(crate) fn caminho_no_disco(relativo: &str) -> PathBuf {
    relativo.split('/').collect()
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::manifesto::{ArquivoDoItem, Categoria, FORMATO, Item, Manifesto};

    /// Acervo de um só céu cujo manifesto diz `bytes` (só dentro do crate é possível montar isto).
    fn acervo_com_ceu(bytes: u64, pasta: &Path) -> Acervo {
        let item = Item {
            id: "polyhaven/quarry_01".into(),
            revisao: 1,
            nome: "Céu".into(),
            categoria: Categoria::Ceu,
            fonte: "Poly Haven".into(),
            url: "https://polyhaven.com/a/quarry_01".into(),
            autor: "Poly Haven".into(),
            licenca: "CC0-1.0".into(),
            titulo_original: None,
            aviso: None,
            aviso_do_licenciador: None,
            obtido_em: "2026-12-05".into(),
            arquivos: vec![ArquivoDoItem {
                caminho: "quarry.hdr".into(),
                papel: Papel::Ceu,
                sha256: "0".repeat(64),
                bytes,
            }],
            tamanho_mm: None,
            valores: None,
            alterado: "sem alteração".into(),
            subcategoria: None,
            medida_mm: None,
            apoio: None,
        };
        Acervo {
            pasta: pasta.to_path_buf(),
            manifesto: Manifesto {
                formato: FORMATO,
                versao: "acervo-v1".into(),
                itens: vec![item],
            },
        }
    }

    #[test]
    fn sha256_em_blocos_confere_arquivo_maior_que_um_bloco() {
        let raiz = tempfile::TempDir::new().expect("pasta temporária");
        let caminho = raiz.path().join("grande.bin");
        // 2,5 MiB: três blocos, o último incompleto.
        let conteudo: Vec<u8> = (0..(2 * TAMANHO_BLOCO + TAMANHO_BLOCO / 2))
            .map(|i| (i % 251) as u8)
            .collect();
        fs::write(&caminho, &conteudo).expect("grava");
        let esperado = sha256_hex(&conteudo);
        assert_eq!(
            sha256_limitado(&caminho, conteudo.len() as u64).expect("confere"),
            esperado
        );
        // Com um limite menor que o arquivo, recusa sem terminar a leitura.
        assert!(sha256_limitado(&caminho, TAMANHO_BLOCO as u64).is_err());
    }

    #[test]
    fn ler_arquivo_com_bytes_u64_max_e_recusado_sem_panico() {
        let raiz = tempfile::TempDir::new().expect("pasta temporária");
        fs::write(raiz.path().join("quarry.hdr"), b"#?RADIANCE\n").expect("grava");
        let acervo = acervo_com_ceu(u64::MAX, raiz.path());
        assert!(
            acervo
                .ler_arquivo("polyhaven/quarry_01", Papel::Ceu)
                .is_err()
        );
    }
}
