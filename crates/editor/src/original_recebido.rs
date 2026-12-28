//! O arquivo que a pessoa trouxe, depois de lido: a impressão digital (nome, tamanho e SHA-256)
//! e como relê-lo.
//!
//! Um arquivo importado do disco não fica na memória até a confirmação: lê-se uma cópia só para
//! o modelo, e os bytes saem quando o modelo foi lido. Quando uma decisão precisa do arquivo de
//! novo (trocar a unidade, aplicar a escala do B06), ele é relido do disco, e só vale se for o
//! mesmo arquivo (mesmo tamanho e mesmo SHA-256).

use std::collections::BTreeMap;
use std::io::{ErrorKind, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use importador::ErroImportacao;

use crate::recurso_arquivo::hash_sha256;
use crate::sessao::ErroImportar;

/// Quantos bytes do começo do arquivo são lidos para descobrir o formato (o limite depende dele).
const TAMANHO_DO_COMECO: u64 = 4096;

/// Mensagem de quando o arquivo muda entre a leitura e a releitura (cresce ou encolhe).
const MENSAGEM_MUDOU_NA_LEITURA: &str = "o arquivo mudou durante a leitura";

/// Mensagem para o que existe mas não é um arquivo comum (pasta, pipe, dispositivo...). É a mesma
/// de `importador`, que não a expõe.
const MENSAGEM_NAO_E_ARQUIVO_COMUM: &str =
    "o caminho não é um arquivo comum (é uma pasta, um pipe ou outro tipo especial)";

/// De onde se relê o arquivo principal que a pessoa trouxe.
#[derive(Clone, Debug)]
pub(crate) enum FonteDoOriginal {
    /// Os bytes continuam na memória (importação de memória, objeto do acervo).
    Memoria(Arc<[u8]>),
    /// Só o caminho: os bytes são relidos do disco quando preciso.
    Disco(PathBuf),
}

/// O arquivo que a pessoa trouxe, depois de lido: nome, tamanho, impressão digital e como relê-lo.
#[derive(Clone, Debug)]
pub(crate) struct OriginalRecebido {
    /// Nome do arquivo, sem pasta (`casa.obj`).
    pub nome_arquivo: String,
    /// Tamanho do arquivo principal, em bytes.
    pub tamanho: u64,
    /// SHA-256 do arquivo principal, em hexadecimal minúsculo.
    pub sha256: String,
    pub fonte: FonteDoOriginal,
    /// Os arquivos externos que o importador leu (`.bin`, `.mtl`), por nome, compartilhados.
    pub externos: Arc<BTreeMap<String, Vec<u8>>>,
}

impl OriginalRecebido {
    /// Os bytes do arquivo principal. Da memória, é a mesma cópia (`Arc::clone`). Do disco, relê o
    /// arquivo e confere tamanho e SHA-256: se ele sumiu ou não abre, dá
    /// [`ErroImportar::OriginalNaoAchado`]; se mudou, [`ErroImportar::OriginalMudou`]. Em erro,
    /// nada em quem chama mudou.
    pub fn reler(&self) -> Result<Arc<[u8]>, ErroImportar> {
        match &self.fonte {
            FonteDoOriginal::Memoria(bytes) => Ok(Arc::clone(bytes)),
            FonteDoOriginal::Disco(caminho) => {
                let bytes =
                    ler_com_tamanho(caminho, self.tamanho).map_err(|falha| match falha {
                        Falha::Mudou => ErroImportar::OriginalMudou {
                            nome: self.nome_arquivo.clone(),
                        },
                        Falha::Outra(_) => ErroImportar::OriginalNaoAchado {
                            nome: self.nome_arquivo.clone(),
                        },
                    })?;
                if hash_sha256(&bytes) != self.sha256 {
                    return Err(ErroImportar::OriginalMudou {
                        nome: self.nome_arquivo.clone(),
                    });
                }
                Ok(bytes)
            }
        }
    }
}

/// Por que uma leitura do disco falhou. Quem decide (a releitura) olha o tipo, não o texto.
#[derive(Debug)]
enum Falha {
    /// O arquivo mudou: outro tamanho, ou cresceu ou encolheu enquanto era lido.
    Mudou,
    /// Outra falha: sumiu, não abre, não é arquivo comum, passa do limite, erro de E/S.
    Outra(ErroImportacao),
}

impl Falha {
    /// O erro de importação de quem só lê o arquivo: o que mudou vira `Es` com
    /// [`MENSAGEM_MUDOU_NA_LEITURA`].
    fn em_importacao(self) -> ErroImportacao {
        match self {
            Falha::Mudou => ErroImportacao::Es(MENSAGEM_MUDOU_NA_LEITURA.to_owned()),
            Falha::Outra(erro) => erro,
        }
    }
}

/// Limite em bytes do arquivo, pela extensão e pelo começo dele, e se ele é `.skp`: o `.skp` tem
/// o limite do `leitor_skp`; os outros, o do `importador` (1 GiB).
pub(crate) fn limite_do_formato(extensao: Option<&str>, comeco: &[u8]) -> (u64, bool) {
    #[cfg(feature = "skp")]
    {
        use importador::Formato;
        if Formato::detectar(extensao, comeco) == Some(Formato::Skp) {
            return (
                leitor_skp::limite_do_arquivo(comeco, &leitor_skp::Opcoes::default()),
                true,
            );
        }
    }
    let _ = (extensao, comeco);
    (
        importador::Opcoes::default().limites.tamanho_max_bytes as u64,
        false,
    )
}

/// Lê o arquivo inteiro do `caminho` para um `Arc<[u8]>` só. Recusa pasta e o que não é arquivo
/// comum antes de abrir, recusa o que passa do limite do formato antes de reservar memória, e
/// confere, depois da leitura, que o arquivo não cresceu nem encolheu.
pub(crate) fn ler_do_disco(caminho: &Path) -> Result<Arc<[u8]>, ErroImportacao> {
    ler_do_disco_com_falha(caminho).map_err(Falha::em_importacao)
}

fn ler_do_disco_com_falha(caminho: &Path) -> Result<Arc<[u8]>, Falha> {
    let (mut arquivo, tamanho) = abrir(caminho)?;
    let mut comeco = Vec::new();
    arquivo
        .by_ref()
        .take(TAMANHO_DO_COMECO)
        .read_to_end(&mut comeco)
        .map_err(erro_es)?;
    let extensao = caminho.extension().and_then(|e| e.to_str());
    let (maximo, e_skp) = limite_do_formato(extensao, &comeco);
    if tamanho > maximo {
        return Err(Falha::Outra(erro_grande_demais(tamanho, maximo, e_skp)));
    }
    arquivo.seek(SeekFrom::Start(0)).map_err(erro_es)?;
    ler_inteiro(arquivo, tamanho, maximo)
}

/// O erro do arquivo grande demais: o `.skp` tem a frase do `leitor_skp` (tamanho e limite em MB);
/// os outros formatos, [`ErroImportacao::ArquivoGrandeDemais`].
fn erro_grande_demais(tamanho: u64, maximo: u64, e_skp: bool) -> ErroImportacao {
    #[cfg(feature = "skp")]
    if e_skp {
        return ErroImportacao::LeitorSkp(
            leitor_skp::Erro::ArquivoGrande {
                tamanho,
                limite: maximo,
            }
            .to_string(),
        );
    }
    let _ = e_skp;
    ErroImportacao::ArquivoGrandeDemais { tamanho, maximo }
}

/// Relê o arquivo que tinha `tamanho` bytes. Se o tamanho do disco é outro, o arquivo mudou.
fn ler_com_tamanho(caminho: &Path, tamanho: u64) -> Result<Arc<[u8]>, Falha> {
    let (arquivo, atual) = abrir(caminho)?;
    if atual != tamanho {
        return Err(Falha::Mudou);
    }
    ler_inteiro(arquivo, tamanho, tamanho)
}

/// Abre o arquivo comum e devolve o arquivo com o tamanho dos metadados. Confere o tipo antes e
/// depois de abrir: abrir um FIFO trava até aparecer um escritor.
fn abrir(caminho: &Path) -> Result<(std::fs::File, u64), Falha> {
    let nao_comum = || Falha::Outra(ErroImportacao::Es(MENSAGEM_NAO_E_ARQUIVO_COMUM.to_owned()));
    if !std::fs::metadata(caminho).map_err(erro_es)?.is_file() {
        return Err(nao_comum());
    }
    let arquivo = std::fs::File::open(caminho).map_err(erro_es)?;
    let metadados = arquivo.metadata().map_err(erro_es)?;
    if !metadados.is_file() {
        return Err(nao_comum());
    }
    Ok((arquivo, metadados.len()))
}

/// Lê `tamanho` bytes para um `Arc<[u8]>` só. Recusa, antes de reservar memória, o que passa de
/// `maximo`. Depois da leitura, um byte a mais quer dizer que o arquivo cresceu; falta de byte,
/// que encolheu: nos dois casos, [`Falha::Mudou`].
fn ler_inteiro(mut arquivo: std::fs::File, tamanho: u64, maximo: u64) -> Result<Arc<[u8]>, Falha> {
    let grande_demais = || Falha::Outra(ErroImportacao::ArquivoGrandeDemais { tamanho, maximo });
    if tamanho > maximo {
        return Err(grande_demais());
    }
    let n = usize::try_from(tamanho).map_err(|_| grande_demais())?;
    let mut bytes: Arc<[u8]> = std::iter::repeat_n(0u8, n).collect();
    let Some(dados) = Arc::get_mut(&mut bytes) else {
        return Err(Falha::Outra(ErroImportacao::Es(
            "erro do sistema ao ler o arquivo".to_owned(),
        )));
    };
    if let Err(erro) = arquivo.read_exact(dados) {
        return Err(if erro.kind() == ErrorKind::UnexpectedEof {
            Falha::Mudou
        } else {
            erro_es(erro)
        });
    }
    let mut sobra = [0u8; 1];
    let quantos_sobraram = loop {
        match arquivo.read(&mut sobra) {
            Ok(quantos) => break quantos,
            Err(erro) if erro.kind() == ErrorKind::Interrupted => continue,
            Err(erro) => return Err(erro_es(erro)),
        }
    };
    if quantos_sobraram > 0 {
        return Err(Falha::Mudou);
    }
    Ok(bytes)
}

/// A mensagem em português de um erro de E/S, por tipo (o texto do sistema nunca é mostrado).
fn mensagem_es(erro: &std::io::Error) -> &'static str {
    match erro.kind() {
        ErrorKind::NotFound => "o arquivo não foi encontrado",
        ErrorKind::PermissionDenied => "sem permissão para ler o arquivo",
        ErrorKind::InvalidFilename => "o nome do arquivo é inválido",
        ErrorKind::TimedOut | ErrorKind::Interrupted => "a leitura do arquivo foi interrompida",
        _ => "erro do sistema ao ler o arquivo",
    }
}

fn erro_es(erro: std::io::Error) -> Falha {
    Falha::Outra(ErroImportacao::Es(mensagem_es(&erro).to_owned()))
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Pasta temporária própria do teste, apagada ao sair.
    struct Pasta(PathBuf);

    impl Pasta {
        fn nova(nome: &str) -> Self {
            let caminho = std::env::temp_dir()
                .join(format!("axiordos-original-{}-{nome}", std::process::id()));
            let _ = std::fs::remove_dir_all(&caminho);
            std::fs::create_dir_all(&caminho).expect("pasta temporária");
            Pasta(caminho)
        }
    }

    impl Drop for Pasta {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn ler_do_disco_devolve_os_mesmos_bytes() {
        let pasta = Pasta::nova("mesmos-bytes");
        for tamanho in [0usize, 1, 4096, 4097, 100_000] {
            let esperado: Vec<u8> = (0..tamanho).map(|i| (i % 251) as u8).collect();
            let caminho = pasta.0.join(format!("modelo-{tamanho}.obj"));
            std::fs::write(&caminho, &esperado).expect("escrever o arquivo");
            let lido = ler_do_disco(&caminho).expect("ler do disco");
            assert_eq!(&lido[..], &esperado[..], "tamanho {tamanho} bytes");
        }
    }

    #[test]
    fn arquivo_maior_que_o_limite_e_recusado_antes_de_ler() {
        const UM_GIB: u64 = 1 << 30;
        let pasta = Pasta::nova("grande-demais");
        assert_eq!(
            limite_do_formato(Some("obj"), b"v 0 0 0\n"),
            (UM_GIB, false)
        );

        let obj = pasta.0.join("grande.obj");
        let arquivo = std::fs::File::create(&obj).expect("criar o arquivo");
        arquivo.set_len(UM_GIB + 1).expect("tamanho esparso");
        drop(arquivo);
        match ler_do_disco(&obj) {
            Err(ErroImportacao::ArquivoGrandeDemais { tamanho, maximo }) => {
                assert_eq!((tamanho, maximo), (UM_GIB + 1, UM_GIB));
            }
            outro => panic!("esperava ArquivoGrandeDemais, veio {outro:?}"),
        }

        #[cfg(feature = "skp")]
        {
            let limite_skp = leitor_skp::Opcoes::default().tamanho_maximo_arquivo;
            assert_eq!(limite_do_formato(Some("skp"), &[]), (limite_skp, true));
            let skp = pasta.0.join("grande.skp");
            let arquivo = std::fs::File::create(&skp).expect("criar o arquivo");
            arquivo.set_len(limite_skp + 1).expect("tamanho esparso");
            drop(arquivo);
            let esperado = leitor_skp::Erro::ArquivoGrande {
                tamanho: limite_skp + 1,
                limite: limite_skp,
            }
            .to_string();
            match ler_do_disco(&skp) {
                Err(ErroImportacao::LeitorSkp(mensagem)) => {
                    assert_eq!(mensagem, esperado);
                    assert!(mensagem.contains("500,0 MB"), "mensagem: {mensagem}");
                }
                outro => panic!("esperava LeitorSkp no .skp, veio {outro:?}"),
            }
        }
    }

    #[cfg(feature = "skp")]
    #[test]
    fn classico_grande_demais_e_recusado_com_o_limite_de_256_mb() {
        // Clássico (até 2020) de 256 MB + 1: o limite é o do clássico, não o de 500 MB do formato novo.
        let pasta = Pasta::nova("classico-grande-demais");
        let skp = pasta.0.join("classico.skp");
        let mut cabecalho = vec![0xff, 0xfe, 0xff, 0x0e, 0xff, 0xfe, 0xff, 0x08];
        cabecalho.extend("{20.0.0}".encode_utf16().flat_map(u16::to_le_bytes));
        cabecalho.extend_from_slice(&[0, 0]);
        std::fs::write(&skp, &cabecalho).expect("criar o arquivo");
        let limite: u64 = 256 * 1024 * 1024;
        let arquivo = std::fs::OpenOptions::new()
            .write(true)
            .open(&skp)
            .expect("abrir o arquivo");
        arquivo.set_len(limite + 1).expect("tamanho esparso");
        drop(arquivo);
        let esperado = leitor_skp::Erro::ArquivoGrande {
            tamanho: limite + 1,
            limite,
        }
        .to_string();
        match ler_do_disco(&skp) {
            Err(ErroImportacao::LeitorSkp(mensagem)) => {
                assert_eq!(mensagem, esperado);
                assert!(mensagem.contains("256,0 MB"), "mensagem: {mensagem}");
            }
            outro => panic!("esperava LeitorSkp no clássico, veio {outro:?}"),
        }
    }

    #[test]
    fn pasta_e_caminho_inexistente_dao_erro_de_es_em_portugues() {
        let pasta = Pasta::nova("nao-e-arquivo");
        let caminho_da_pasta = pasta.0.join("pasta.obj");
        std::fs::create_dir(&caminho_da_pasta).expect("criar a pasta");
        match ler_do_disco(&caminho_da_pasta) {
            Err(ErroImportacao::Es(mensagem)) => assert_eq!(mensagem, MENSAGEM_NAO_E_ARQUIVO_COMUM),
            outro => panic!("esperava Es para a pasta, veio {outro:?}"),
        }
        let inexistente = pasta.0.join("nao-existe.obj");
        match ler_do_disco(&inexistente) {
            Err(ErroImportacao::Es(mensagem)) => {
                assert_eq!(mensagem, "o arquivo não foi encontrado")
            }
            outro => panic!("esperava Es para o caminho inexistente, veio {outro:?}"),
        }
    }

    #[test]
    fn mensagem_de_es_por_tipo_em_portugues() {
        use std::io::Error;
        assert_eq!(
            mensagem_es(&Error::from(ErrorKind::InvalidFilename)),
            "o nome do arquivo é inválido"
        );
        assert_eq!(
            mensagem_es(&Error::from(ErrorKind::TimedOut)),
            "a leitura do arquivo foi interrompida"
        );
        assert_eq!(
            mensagem_es(&Error::from(ErrorKind::Interrupted)),
            "a leitura do arquivo foi interrompida"
        );
    }
}
