//! Leitura e gravação de DXF em texto.
//!
//! - Lê DXF de R12 a 2018 (`AC1009` a `AC1032`) em texto; DXF binário é recusado.
//! - Grava sempre R2000 (`AC1015`) em ANSI_1252; caractere fora do 1252 vira `\U+XXXX`.
//! - Entidades lidas e gravadas: LINE, LWPOLYLINE (e a POLYLINE 2D antiga, com VERTEX e SEQEND,
//!   lida como polilinha leve), CIRCLE, ARC, TEXT, INSERT (com ATTRIB),
//!   ATTDEF, MTEXT, HATCH (gravada sem associação; dados de ajuste de spline descartados),
//!   DIMENSION, POINT, SOLID, VIEWPORT e LEADER (a chamada: estilo, bandeiras, vértices, direção e
//!   deslocamentos 211 a 213 e a ligação à anotação, 340), mais as **guardadas** (ELLIPSE, SPLINE, 3DFACE, RAY,
//!   XLINE e TRACE): o tipo e os grupos ficam como vieram, sem handles, dono, reatores e
//!   dicionários, e são gravados com handle e dono novos ([`Forma2D::Guardada`]).
//! - Não lidas, só contadas e avisadas (`Leitura::avisos`): as que não existem no R2000 ou que
//!   dependem de outros objetos (MLEADER, IMAGE, 3DSOLID e outros sólidos ACIS, REGION, BODY,
//!   MLINE, TOLERANCE, WIPEOUT, OLE2FRAME, SHAPE, MESH, LIGHT, TABLE, HELIX, camadas de
//!   fundo (UNDERLAY), entidades de PDF e de outras referências externas, proxies), a POLYLINE
//!   3D, a malha e a com vértices de ajuste de curva ou de spline, a VIEWPORT
//!   fora do espaço do papel e o espaço do papel dentro de bloco comum.
//! - Feito a partir da referência pública do formato DXF e de arquivos gravados pelo AutoCAD
//!   2020; nenhum código de terceiros.
//!
//! As funções trabalham com bytes: [`ler_dxf`] devolve o documento e os avisos;
//! [`gravar_dxf`] devolve os bytes e os avisos de ajustes (o documento dado não muda).
//! [`ler_dxf_de_arquivo`], [`gravar_dxf_em_arquivo`] e [`dxf_ida_e_volta`] são utilitários de
//! caminho. Os pontos de extensão das etapas seguintes (redesenho de cota, bloco de seta,
//! ligação por posição) são o trait [`Ganchos`](crate::documento::Ganchos).

mod conferencia;
mod gravacao;
mod grupos;
mod leitura;
pub mod texto;

use std::fmt;
use std::path::Path;

use modelo::Documento2D;

use crate::documento::{Ganchos, GanchosPadrao};

pub use gravacao::{gravar_dxf, gravar_dxf_com};
pub use leitura::{ler_dxf, ler_dxf_com};
pub use texto::{cp1252_para_utf8, decodificar_u, numero_dxf, utf8_para_dxf_ansi};

/// Tamanho máximo, em bytes, de um DXF que se abre por caminho: 500 MB, o mesmo limite do leitor
/// de DWG. Vale para [`ler_dxf_de_arquivo`] e [`ler_dxf_de_arquivo_com`]: o arquivo maior é
/// recusado antes de ir para a memória.
pub const TAMANHO_MAXIMO_DO_ARQUIVO: u64 = 500 * 1024 * 1024;

/// Opções da leitura de DXF. O padrão é o modo estrito.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OpcoesLeitura {
    /// Modo de recuperação: a entidade (ou registro de tabela, ou objeto) com valor numérico
    /// ilegível, ou com código de grupo inválido dentro dele, é pulada com um aviso que diz o
    /// tipo e a linha, e o resto do arquivo abre. Estrutura quebrada (arquivo binário ou
    /// vazio, par incompleto, seção sem nome, valor ilegível no cabeçalho) continua erro.
    /// `false` (padrão): qualquer valor ilegível é erro e nada é pulado.
    pub recuperar: bool,
}

/// O documento lido e os avisos da leitura (o que não foi lido, o que foi ajustado).
#[derive(Clone, Debug, PartialEq)]
pub struct Leitura {
    pub documento: Documento2D,
    pub avisos: Vec<String>,
}

/// Os bytes do DXF R2000 e os avisos da gravação (o que precisou ser ajustado).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gravacao {
    pub bytes: Vec<u8>,
    pub avisos: Vec<String>,
}

/// Por que um DXF não foi lido ou gravado. A mensagem (`Display`) é em português.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ErroDxf {
    /// O arquivo é um DXF binário.
    Binario,
    /// O arquivo não tem nenhuma linha.
    Vazio,
    /// O arquivo acaba no meio de um par (a última linha não tem valor).
    Incompleto { linha: usize },
    /// A linha do código de grupo não é um inteiro.
    CodigoInvalido { linha: usize, texto: String },
    /// Número decimal inválido no valor de um grupo.
    NumeroInvalido {
        linha: usize,
        texto: String,
        grupo: i32,
    },
    /// Inteiro inválido no valor de um grupo.
    InteiroInvalido {
        linha: usize,
        texto: String,
        grupo: i32,
    },
    /// `0 SECTION` sem o `2 <nome>` seguinte.
    SecaoSemNome { linha: usize },
    /// Borda de hachura de um tipo que o DXF não tem.
    BordaDeHachuraDesconhecida { linha: usize, tipo: i32 },
    /// Número `NaN` ou infinito no documento: não cabe no DXF.
    NumeroNaoFinito,
    /// O arquivo já existe e a gravação não foi autorizada a sobrescrever (`Sobrescrever::Nao`).
    ArquivoExiste { caminho: String },
    /// Erro ao ler ou gravar o arquivo (só nas funções de caminho).
    Arquivo { caminho: String, motivo: String },
    /// O arquivo é maior que o limite (`tamanho` e `limite` em bytes). Só nas funções de caminho:
    /// é recusado antes de ir para a memória.
    ArquivoGrande { tamanho: u64, limite: u64 },
}

impl fmt::Display for ErroDxf {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroDxf::Binario => {
                f.write_str("DXF binário não é lido; salve como DXF em texto (ASCII).")
            }
            ErroDxf::Vazio => f.write_str("Arquivo DXF vazio."),
            ErroDxf::Incompleto { linha } => {
                write!(f, "Arquivo DXF incompleto: a linha {linha} não tem valor.")
            }
            ErroDxf::CodigoInvalido { linha, texto } => {
                write!(
                    f,
                    "Linha {linha} do DXF: código de grupo inválido \"{texto}\"."
                )
            }
            ErroDxf::NumeroInvalido {
                linha,
                texto,
                grupo,
            } => write!(
                f,
                "Linha {linha} do DXF: número inválido \"{texto}\" no grupo {grupo}."
            ),
            ErroDxf::InteiroInvalido {
                linha,
                texto,
                grupo,
            } => write!(
                f,
                "Linha {linha} do DXF: inteiro inválido \"{texto}\" no grupo {grupo}."
            ),
            ErroDxf::SecaoSemNome { linha } => write!(f, "Linha {linha} do DXF: seção sem nome."),
            ErroDxf::BordaDeHachuraDesconhecida { linha, tipo } => write!(
                f,
                "Linha {linha} do DXF: borda de hachura de tipo {tipo} desconhecido."
            ),
            ErroDxf::NumeroNaoFinito => {
                f.write_str("Número inválido para gravar no DXF (NaN ou infinito).")
            }
            ErroDxf::ArquivoExiste { caminho } => {
                write!(f, "{caminho}: o arquivo já existe; não foi sobrescrito.")
            }
            ErroDxf::Arquivo { caminho, motivo } => write!(f, "{caminho}: {motivo}"),
            ErroDxf::ArquivoGrande { tamanho, limite } => {
                let texto_limite = formatar_tamanho(*limite);
                let texto_tamanho = formatar_tamanho(*tamanho);
                let tem = if texto_tamanho == texto_limite {
                    format!("mais de {texto_limite}")
                } else {
                    texto_tamanho
                };
                write!(
                    f,
                    "O arquivo é grande demais: tem {tem} e o limite é {texto_limite}."
                )
            }
        }
    }
}

impl std::error::Error for ErroDxf {}

fn erro_de_arquivo(caminho: &Path, e: &std::io::Error) -> ErroDxf {
    ErroDxf::Arquivo {
        caminho: caminho.display().to_string(),
        motivo: e.to_string(),
    }
}

/// Formata bytes como `123,4 MB` (base 1024, uma casa decimal, vírgula).
fn formatar_tamanho(bytes: u64) -> String {
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * MB;
    let valor = bytes as f64;
    let texto = if valor >= GB {
        format!("{:.1} GB", valor / GB)
    } else {
        format!("{:.1} MB", valor / MB)
    };
    texto.replace('.', ",")
}

/// Lê o arquivo inteiro. Confere o tamanho pelos metadados antes de reservar memória e lê no
/// máximo `limite + 1` bytes: arquivo maior que `limite` vira `ErroDxf::ArquivoGrande`.
fn ler_bytes_do_arquivo(caminho: &Path, limite: u64) -> Result<Vec<u8>, ErroDxf> {
    use std::io::Read;
    let metadados = std::fs::metadata(caminho).map_err(|e| erro_de_arquivo(caminho, &e))?;
    if !metadados.is_file() {
        return Err(ErroDxf::Arquivo {
            caminho: caminho.display().to_string(),
            motivo: "não é um arquivo".into(),
        });
    }
    let mut arquivo = std::fs::File::open(caminho).map_err(|e| erro_de_arquivo(caminho, &e))?;
    let tamanho = arquivo
        .metadata()
        .map_err(|e| erro_de_arquivo(caminho, &e))?
        .len();
    if tamanho > limite {
        return Err(ErroDxf::ArquivoGrande { tamanho, limite });
    }
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(usize::try_from(tamanho).unwrap_or(usize::MAX))
        .map_err(|_| ErroDxf::Arquivo {
            caminho: caminho.display().to_string(),
            motivo: "não há memória para abrir este arquivo".into(),
        })?;
    // `take(limite + 1)`: o que passar do limite é recusado mesmo que o arquivo tenha crescido.
    (&mut arquivo)
        .take(limite.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|e| erro_de_arquivo(caminho, &e))?;
    let lidos = bytes.len() as u64;
    if lidos > limite {
        return Err(ErroDxf::ArquivoGrande {
            tamanho: lidos,
            limite,
        });
    }
    Ok(bytes)
}

/// Lê um arquivo DXF em texto. Arquivo maior que [`TAMANHO_MAXIMO_DO_ARQUIVO`] é recusado
/// (`ErroDxf::ArquivoGrande`) antes de ir para a memória.
pub fn ler_dxf_de_arquivo(caminho: &Path) -> Result<Leitura, ErroDxf> {
    let bytes = ler_bytes_do_arquivo(caminho, TAMANHO_MAXIMO_DO_ARQUIVO)?;
    ler_dxf(&bytes)
}

/// Lê um arquivo DXF em texto com as opções dadas (ver [`OpcoesLeitura`]). Arquivo maior que
/// [`TAMANHO_MAXIMO_DO_ARQUIVO`] é recusado (`ErroDxf::ArquivoGrande`) antes de ir para a memória.
pub fn ler_dxf_de_arquivo_com(caminho: &Path, opcoes: &OpcoesLeitura) -> Result<Leitura, ErroDxf> {
    let bytes = ler_bytes_do_arquivo(caminho, TAMANHO_MAXIMO_DO_ARQUIVO)?;
    ler_dxf_com(&bytes, opcoes)
}

/// Se a gravação em arquivo pode trocar um arquivo que já existe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sobrescrever {
    /// Recusa (`ErroDxf::ArquivoExiste`) se o caminho já existe.
    Nao,
    /// Troca o arquivo que existe.
    Sim,
}

/// Grava o documento em DXF R2000 no caminho dado, **recusando um arquivo que já existe**
/// (`ErroDxf::ArquivoExiste`, sem tocar nele) a menos que `sobrescrever` seja
/// [`Sobrescrever::Sim`]. A gravação é atômica: escreve num temporário de nome único na mesma
/// pasta (`.<nome>.<processo>.<n>.gravando`, criado só se não existe, então nunca toma o lugar
/// de um arquivo do usuário nem colide com outra gravação), força o conteúdo para o disco
/// (`sync_all`) e só então coloca o arquivo no lugar; uma falha no meio deixa o arquivo que já
/// existia como estava. Com `Sobrescrever::Nao` a colocação é um `hard_link`, que falha se o
/// destino existe (sem a janela entre conferir e criar); em sistema de arquivos sem ligação
/// física a conferência volta a ser `exists` seguida de `rename`. Devolve os avisos da gravação.
///
/// O conceito de "arquivo aberto" (gravar por cima do arquivo que o editor tem aberto é o
/// "salvar" normal; por cima de outro é o "salvar como" que precisa de confirmação) é do
/// editor: ele passa `Sim` para o primeiro caso e `Nao`, ou `Sim` depois da confirmação do
/// usuário, para o segundo.
pub fn gravar_dxf_arquivo(
    documento: &Documento2D,
    caminho: &Path,
    sobrescrever: Sobrescrever,
) -> Result<Vec<String>, ErroDxf> {
    gravar_dxf_arquivo_com(documento, caminho, sobrescrever, &GanchosPadrao)
}

/// [`gravar_dxf_arquivo`] com os ganchos dados (ver [`Ganchos`]; os das cotas são
/// [`GanchosCotas`](crate::cotas::GanchosCotas)).
pub fn gravar_dxf_arquivo_com(
    documento: &Documento2D,
    caminho: &Path,
    sobrescrever: Sobrescrever,
    ganchos: &dyn Ganchos,
) -> Result<Vec<String>, ErroDxf> {
    if sobrescrever == Sobrescrever::Nao && caminho.exists() {
        return Err(ErroDxf::ArquivoExiste {
            caminho: caminho.display().to_string(),
        });
    }
    let gravacao = gravar_dxf_com(documento, ganchos)?;
    let (temporario, mut arquivo) =
        criar_temporario(caminho).map_err(|e| erro_de_arquivo(caminho, &e))?;
    let resultado = (|| {
        use std::io::Write;
        arquivo.write_all(&gravacao.bytes)?;
        arquivo.sync_all()?;
        drop(arquivo);
        match sobrescrever {
            Sobrescrever::Sim => std::fs::rename(&temporario, caminho),
            Sobrescrever::Nao => {
                colocar_sem_sobrescrever(&temporario, caminho, |t| std::fs::remove_file(t))
            }
        }
    })();
    match resultado {
        Ok(()) => {
            sincronizar_pasta(caminho);
            Ok(gravacao.avisos)
        }
        Err(e) => {
            let _ = std::fs::remove_file(&temporario);
            if e.kind() == std::io::ErrorKind::AlreadyExists && sobrescrever == Sobrescrever::Nao {
                return Err(ErroDxf::ArquivoExiste {
                    caminho: caminho.display().to_string(),
                });
            }
            Err(erro_de_arquivo(caminho, &e))
        }
    }
}

/// Põe o temporário no lugar do destino sem trocar um arquivo que já exista. Com a ligação
/// física feita o destino já existe com o conteúdo certo; tirar o temporário (`remover`) é
/// melhor esforço, e a falha é ignorada (no Windows, antivírus e indexador costumam segurar um
/// arquivo recém-escrito, e a remoção falha por violação de compartilhamento): devolver erro
/// aí diria "não gravou" sobre um arquivo gravado, e a nova tentativa receberia
/// `ArquivoExiste`.
fn colocar_sem_sobrescrever(
    temporario: &Path,
    caminho: &Path,
    remover: impl Fn(&Path) -> std::io::Result<()>,
) -> std::io::Result<()> {
    match std::fs::hard_link(temporario, caminho) {
        Ok(()) => {
            let _ = remover(temporario);
            Ok(())
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Err(e),
        // Sem ligação física neste sistema de arquivos: confere e troca.
        Err(_) if caminho.exists() => Err(std::io::ErrorKind::AlreadyExists.into()),
        Err(_) => std::fs::rename(temporario, caminho),
    }
}

/// Cria (só se não existe) um temporário de nome único na pasta do destino.
fn criar_temporario(caminho: &Path) -> std::io::Result<(std::path::PathBuf, std::fs::File)> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static CONTADOR: AtomicU64 = AtomicU64::new(0);
    let pasta = match caminho.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_owned(),
        _ => std::path::PathBuf::from("."),
    };
    let nome = caminho
        .file_name()
        .map_or_else(|| "desenho".into(), |n| n.to_string_lossy().into_owned());
    let mut ultimo = None;
    for _ in 0..100 {
        let n = CONTADOR.fetch_add(1, Ordering::Relaxed);
        let temporario = pasta.join(format!(".{nome}.{}.{n}.gravando", std::process::id()));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporario)
        {
            Ok(f) => return Ok((temporario, f)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => ultimo = Some(e),
            Err(e) => return Err(e),
        }
    }
    Err(ultimo.unwrap_or_else(|| std::io::ErrorKind::AlreadyExists.into()))
}

/// Melhor esforço: força a entrada da pasta para o disco (não existe em todo sistema).
fn sincronizar_pasta(caminho: &Path) {
    let pasta = match caminho.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    if let Ok(f) = std::fs::File::open(pasta) {
        let _ = f.sync_all();
    }
}

/// Grava o documento em DXF R2000 no caminho dado, trocando o arquivo se ele existe (o mesmo
/// que [`gravar_dxf_arquivo`] com [`Sobrescrever::Sim`]).
pub fn gravar_dxf_em_arquivo(
    documento: &Documento2D,
    caminho: &Path,
) -> Result<Vec<String>, ErroDxf> {
    gravar_dxf_arquivo(documento, caminho, Sobrescrever::Sim)
}

/// Lê `entrada` e grava `saida` em R2000. Os avisos (leitura e gravação) vão para
/// `<saida>.avisos.txt`, um por linha; se a leitura ou a gravação falha, o motivo vai para o
/// mesmo arquivo (`ERRO: ...`) e o resultado é o erro.
pub fn dxf_ida_e_volta(entrada: &Path, saida: &Path) -> Result<(), ErroDxf> {
    let mut avisos = Vec::new();
    let resultado = ler_dxf_de_arquivo(entrada).and_then(|leitura| {
        avisos.extend(leitura.avisos);
        let gravacao_avisos = gravar_dxf_em_arquivo(&leitura.documento, saida)?;
        avisos.extend(gravacao_avisos);
        Ok(())
    });
    if let Err(e) = &resultado {
        avisos.push(format!("ERRO: {e}"));
    }
    let mut destino = saida.as_os_str().to_owned();
    destino.push(".avisos.txt");
    let mut texto = avisos.join("\n");
    if !texto.is_empty() {
        texto.push('\n');
    }
    std::fs::write(std::path::PathBuf::from(destino), texto)
        .map_err(|e| erro_de_arquivo(saida, &e))?;
    resultado
}

/// Lista de avisos sem repetição, na ordem em que apareceram.
#[derive(Clone, Debug, Default)]
pub(crate) struct Avisos {
    lista: Vec<String>,
    vistos: std::collections::HashSet<String>,
}

impl Avisos {
    pub(crate) fn avisar(&mut self, texto: impl Into<String>) {
        let texto = texto.into();
        if self.vistos.insert(texto.clone()) {
            self.lista.push(texto);
        }
    }

    pub(crate) fn para_lista(self) -> Vec<String> {
        self.lista
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn pasta_temporaria(nome: &str) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("cad2d-mod-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    // Revisão do PR 18, M-N5: a remoção do temporário depois do `hard_link` é melhor esforço.
    #[test]
    fn falha_ao_remover_o_temporario_depois_da_ligacao_nao_e_erro() {
        let pasta = pasta_temporaria("m-n5");
        let temporario = pasta.join(".novo.dxf.gravando");
        let destino = pasta.join("novo.dxf");
        std::fs::write(&temporario, b"conteudo").unwrap();
        let r = colocar_sem_sobrescrever(&temporario, &destino, |_| {
            Err(std::io::Error::other("violação de compartilhamento"))
        });
        assert!(r.is_ok(), "{r:?}");
        assert_eq!(std::fs::read(&destino).unwrap(), b"conteudo");
        // Quem chama não apaga o destino, e uma nova gravação com `Nao` recusa como deve.
        let r = colocar_sem_sobrescrever(&temporario, &destino, |p| std::fs::remove_file(p));
        assert_eq!(r.unwrap_err().kind(), std::io::ErrorKind::AlreadyExists);
        let _ = std::fs::remove_dir_all(&pasta);
    }

    // Arquivo esparso de 8 TiB: não ocupa disco; se a leitura tentasse ir para a memória, falharia.
    #[cfg(target_os = "linux")]
    #[test]
    fn dxf_acima_do_limite_e_recusado_sem_ir_para_a_memoria() {
        let pasta = pasta_temporaria("limite-grande");
        let caminho = pasta.join("enorme.dxf");
        let arquivo = std::fs::File::create(&caminho).unwrap();
        arquivo.set_len(8 << 40).unwrap();
        drop(arquivo);
        let esperado = ErroDxf::ArquivoGrande {
            tamanho: 8 << 40,
            limite: TAMANHO_MAXIMO_DO_ARQUIVO,
        };
        let sem_opcoes = ler_dxf_de_arquivo(&caminho).unwrap_err();
        assert_eq!(sem_opcoes, esperado);
        let com_opcoes = ler_dxf_de_arquivo_com(&caminho, &OpcoesLeitura::default()).unwrap_err();
        assert_eq!(com_opcoes, esperado);
        let texto = sem_opcoes.to_string();
        assert!(texto.contains("grande demais"), "{texto}");
        assert!(texto.contains("500,0 MB"), "{texto}");
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn o_limite_do_dxf_e_exato() {
        let pasta = pasta_temporaria("limite-exato");
        let caminho = pasta.join("dez.dxf");
        std::fs::write(&caminho, b"0123456789").unwrap();
        assert_eq!(
            ler_bytes_do_arquivo(&caminho, 10).unwrap(),
            b"0123456789".to_vec()
        );
        assert_eq!(
            ler_bytes_do_arquivo(&caminho, 9).unwrap_err(),
            ErroDxf::ArquivoGrande {
                tamanho: 10,
                limite: 9
            }
        );
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn pasta_no_lugar_do_arquivo_e_caminho_inexistente_sao_erro_de_arquivo() {
        let pasta = pasta_temporaria("erro-de-arquivo");
        let inexistente = pasta.join("nao-existe.dxf");
        let erros = [
            ler_dxf_de_arquivo(&pasta).unwrap_err(),
            ler_dxf_de_arquivo_com(&pasta, &OpcoesLeitura::default()).unwrap_err(),
            ler_dxf_de_arquivo(&inexistente).unwrap_err(),
            ler_dxf_de_arquivo_com(&inexistente, &OpcoesLeitura::default()).unwrap_err(),
        ];
        for erro in erros {
            assert!(matches!(erro, ErroDxf::Arquivo { .. }), "{erro:?}");
        }
        let _ = std::fs::remove_dir_all(&pasta);
    }

    // O arquivo que cresce depois da conferência: `/proc/self/status` diz tamanho 0 nos metadados
    // e tem mais de 10 bytes. Só o `take` faz a leitura parar em 11 bytes.
    #[cfg(target_os = "linux")]
    #[test]
    fn arquivo_que_passa_do_limite_durante_a_leitura_e_recusado() {
        let erro = ler_bytes_do_arquivo(Path::new("/proc/self/status"), 10).unwrap_err();
        assert_eq!(
            erro,
            ErroDxf::ArquivoGrande {
                tamanho: 11,
                limite: 10
            }
        );
    }

    #[test]
    fn mensagem_de_arquivo_grande_com_um_byte_a_mais_diz_mais_de_o_limite() {
        let erro = ErroDxf::ArquivoGrande {
            tamanho: TAMANHO_MAXIMO_DO_ARQUIVO + 1,
            limite: TAMANHO_MAXIMO_DO_ARQUIVO,
        };
        assert_eq!(
            erro.to_string(),
            "O arquivo é grande demais: tem mais de 500,0 MB e o limite é 500,0 MB."
        );
    }

    #[test]
    fn colocar_sem_sobrescrever_tira_o_temporario_quando_pode() {
        let pasta = pasta_temporaria("m-n5b");
        let temporario = pasta.join(".a.dxf.gravando");
        let destino = pasta.join("a.dxf");
        std::fs::write(&temporario, b"x").unwrap();
        colocar_sem_sobrescrever(&temporario, &destino, |p| std::fs::remove_file(p)).unwrap();
        assert!(destino.exists() && !temporario.exists());
        let _ = std::fs::remove_dir_all(&pasta);
    }
}
