//! Exportação: do projeto e do perfil para os arquivos de saída, e dos arquivos para a pasta.
//!
//! [`exportar`] valida o perfil (perfil inválido é [`ErroExportacao::PerfilInvalido`], nunca
//! saída parcial), calcula os quadros ([`calcular`]) e escreve, em memória, os arquivos que o
//! perfil liga em `saidas`. Avisos (`QT001`..`QT007`) nunca bloqueiam: vão no `resumo.txt`.
//!
//! # Arquivos
//!
//! Os caminhos são relativos e usam `/`; todos ficam na raiz da pasta: `areas.csv`,
//! `acabamentos.csv`, `resumo-acabamentos.csv`, `paredes.csv`, `esquadrias.csv` e
//! `reforma.csv` (cada um se o perfil liga), `quantitativos.xlsx` (planilha, ver
//! [`NOME_DO_XLSX`], com `saidas.xlsx`; uma aba por quadro ligado e "Avisos") e `resumo.txt`
//! (sempre).
//!
//! # Gravação
//!
//! [`gravar_pasta`] grava em `<obra>-quantitativos-<perfil>-<data>` (cada parte saneada por
//! [`sanear_nome`]), nunca sobrescreve (tenta `-2`, `-3`...) e remove a pasta nova se a
//! gravação falhar no meio. A data vem de quem chama; nada aqui lê o relógio.

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use modelo::Projeto;

use crate::calculo::{Quantitativos, calcular};
use crate::csv::escrever_csv;
use crate::perfil::{ErroPerfil, PerfilQuantitativos, Quadro};
use crate::resumo::escrever_resumo;
use crate::tabela::tabelas;
use crate::xlsx::{self, ErroXlsx};

/// Nome do arquivo de resumo.
pub const NOME_DO_RESUMO: &str = "resumo.txt";

/// Nome da planilha (ver [`crate::xlsx`]).
pub const NOME_DO_XLSX: &str = "quantitativos.xlsx";

/// Nome do arquivo CSV de cada quadro.
pub const fn nome_do_csv(quadro: Quadro) -> &'static str {
    match quadro {
        Quadro::Areas => "areas.csv",
        Quadro::Acabamentos => "acabamentos.csv",
        Quadro::ResumoAcabamentos => "resumo-acabamentos.csv",
        Quadro::Paredes => "paredes.csv",
        Quadro::Esquadrias => "esquadrias.csv",
        Quadro::Reforma => "reforma.csv",
    }
}

/// O que foi exportado.
#[derive(Clone, Debug, PartialEq)]
pub struct ExportacaoQuantitativos {
    /// Caminho relativo (com `/`) e conteúdo, em ordem de caminho.
    pub arquivos: BTreeMap<String, Vec<u8>>,
    /// Os quadros em `f64` e os avisos (a tela mostra os avisos sem reler o `resumo.txt`).
    pub quantitativos: Quantitativos,
}

/// Por que a exportação não saiu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ErroExportacao {
    /// O perfil não passa na validação.
    PerfilInvalido(Vec<ErroPerfil>),
    /// A planilha não pôde ser montada.
    Planilha(ErroXlsx),
}

impl fmt::Display for ErroExportacao {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroExportacao::PerfilInvalido(erros) => {
                write!(f, "perfil inválido ({} problema(s))", erros.len())?;
                for e in erros {
                    write!(f, "; {e}")?;
                }
                Ok(())
            }
            ErroExportacao::Planilha(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for ErroExportacao {}

/// Gera os arquivos de saída do perfil (ver o módulo). Mesmo projeto e mesmo perfil, mesmos
/// bytes. O perfil é validado antes de qualquer cálculo.
pub fn exportar(
    projeto: &Projeto,
    perfil: &PerfilQuantitativos,
) -> Result<ExportacaoQuantitativos, ErroExportacao> {
    let erros = perfil.validar();
    if !erros.is_empty() {
        return Err(ErroExportacao::PerfilInvalido(erros));
    }
    let quantitativos = calcular(projeto, perfil);
    let tabelas = tabelas(&quantitativos, perfil);

    let mut arquivos: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    for tabela in &tabelas {
        if perfil.saidas.quadro_ligado(tabela.quadro) {
            arquivos.insert(
                nome_do_csv(tabela.quadro).to_owned(),
                escrever_csv(tabela, &perfil.arquivo, perfil.numeros.separador_decimal),
            );
        }
    }
    if perfil.saidas.xlsx {
        let ligadas: Vec<_> = tabelas
            .iter()
            .filter(|t| perfil.saidas.quadro_ligado(t.quadro))
            .collect();
        let planilha = xlsx::escrever(&ligadas, &quantitativos.avisos, &perfil.planilha)
            .map_err(ErroExportacao::Planilha)?;
        arquivos.insert(NOME_DO_XLSX.to_owned(), planilha);
    }

    let resumo = escrever_resumo(projeto, perfil, &quantitativos.avisos, &arquivos);
    arquivos.insert(NOME_DO_RESUMO.to_owned(), resumo);
    Ok(ExportacaoQuantitativos {
        arquivos,
        quantitativos,
    })
}

/// Tamanho máximo do nome da pasta de exportação (`<obra>-quantitativos-<perfil>-<data>`), sem
/// o sufixo `-2`, `-3`... O Windows limita o caminho inteiro a 260 caracteres; este limite
/// deixa o resto para a pasta pai e para os arquivos.
pub const TAMANHO_MAXIMO_DA_PASTA: usize = 120;

/// Tamanho máximo de um nome saneado por [`sanear_nome`].
const TAMANHO_MAXIMO_DO_NOME: usize = 60;

/// Palavra fixa do nome da pasta.
const PALAVRA_DA_PASTA: &str = "quantitativos";

const RESERVADOS: [&str; 6] = ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"];

/// Nome reservado do Windows (qualquer extensão): `CON`, `PRN`, `AUX`, `NUL`, `COM0`..`COM9`,
/// `LPT0`..`LPT9` (também com `¹ ² ³` no lugar do dígito), sem diferenciar maiúsculas.
fn nome_reservado(base: &str) -> bool {
    if RESERVADOS.iter().any(|r| r.eq_ignore_ascii_case(base)) {
        return true;
    }
    let mut cs = base.chars();
    let (Some(a), Some(b), Some(c), Some(d), None) =
        (cs.next(), cs.next(), cs.next(), cs.next(), cs.next())
    else {
        return false;
    };
    let prefixo: String = [a, b, c].iter().collect();
    (prefixo.eq_ignore_ascii_case("COM") || prefixo.eq_ignore_ascii_case("LPT"))
        && (d.is_ascii_digit() || matches!(d, '¹' | '²' | '³'))
}

/// Nome seguro para arquivo e pasta no Windows (e nos demais sistemas): troca por `_`
/// `\ / : * ? " < >`, `|` e caracteres de controle; tira espaços e pontos das pontas (o
/// Windows não aceita nome terminado neles); prefixa `_` nos nomes reservados (`CON`, `NUL`,
/// `COM0`..`COM9`, `LPT0`..`LPT9`, com ou sem extensão); limita a 60 caracteres; nome vazio vira
/// `sem-nome`.
pub fn sanear_nome(nome: &str) -> String {
    sanear_nome_ate(nome, TAMANHO_MAXIMO_DO_NOME)
}

fn sanear_nome_ate(nome: &str, maximo: usize) -> String {
    let trocado: String = nome
        .chars()
        .map(|c| {
            if c.is_control() || "\\/:*?\"<>|".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let limitado: String = trocado.chars().take(maximo).collect();
    let mut nome = limitado.trim_matches([' ', '.']).to_owned();
    if nome.is_empty() {
        return "sem-nome".to_owned();
    }
    let base = nome.split('.').next().unwrap_or("").trim_end();
    if nome_reservado(base) {
        nome.insert(0, '_');
        // O prefixo conta no limite.
        if nome.chars().count() > maximo {
            nome = nome.chars().take(maximo).collect::<String>();
            nome = nome.trim_end_matches([' ', '.']).to_owned();
        }
    }
    nome
}

/// Nome da pasta de exportação: `<obra>-quantitativos-<perfil>-<data>`, cada parte saneada,
/// com no máximo [`TAMANHO_MAXIMO_DA_PASTA`] caracteres no total. Quando passa, a data fica
/// inteira (até 20 caracteres) e obra e perfil dividem o resto, a obra com a sobra do perfil
/// curto.
fn nome_da_pasta(obra: &str, perfil: &str, data: &str) -> String {
    let data = sanear_nome_ate(data, 20);
    // Três hífens separam as quatro partes.
    let resto = TAMANHO_MAXIMO_DA_PASTA
        .saturating_sub(data.chars().count() + PALAVRA_DA_PASTA.chars().count() + 3);
    let perfil_inteiro = sanear_nome(perfil);
    let obra_inteira = sanear_nome(obra);
    let limite_perfil = perfil_inteiro.chars().count().min(resto / 2);
    let limite_obra = obra_inteira
        .chars()
        .count()
        .min(resto.saturating_sub(limite_perfil));
    let limite_perfil = perfil_inteiro
        .chars()
        .count()
        .min(resto.saturating_sub(limite_obra));
    let obra = sanear_nome_ate(&obra_inteira, limite_obra.max(1));
    let perfil = sanear_nome_ate(&perfil_inteiro, limite_perfil.max(1));
    format!("{obra}-{PALAVRA_DA_PASTA}-{perfil}-{data}")
}

fn caminho_relativo_valido(relativo: &str) -> bool {
    !relativo.is_empty()
        && Path::new(relativo)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
        && !relativo.contains('\\')
}

/// Grava a exportação em `<destino_pai>/<obra>-quantitativos-<perfil>-<data>` (cada parte
/// passa por [`sanear_nome`] e o nome todo tem no máximo [`TAMANHO_MAXIMO_DA_PASTA`]
/// caracteres). Nunca sobrescreve: se a pasta existe, tenta `-2`, `-3`... A pasta nova é criada
/// de forma exclusiva; se a gravação falhar no meio, a pasta criada é removida. Devolve o
/// caminho da pasta.
pub fn gravar_pasta(
    destino_pai: &Path,
    nome_obra: &str,
    perfil: &PerfilQuantitativos,
    data: &str,
    exportacao: &ExportacaoQuantitativos,
) -> io::Result<PathBuf> {
    if let Some(ruim) = exportacao
        .arquivos
        .keys()
        .find(|c| !caminho_relativo_valido(c))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("caminho de arquivo inválido: {ruim}"),
        ));
    }
    fs::create_dir_all(destino_pai)?;
    let base = nome_da_pasta(nome_obra, &perfil.identificacao.nome, data);
    let mut tentativa = 1u32;
    let pasta = loop {
        let nome = if tentativa == 1 {
            base.clone()
        } else {
            format!("{base}-{tentativa}")
        };
        let candidata = destino_pai.join(nome);
        match fs::create_dir(&candidata) {
            Ok(()) => break candidata,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => tentativa += 1,
            Err(e) => return Err(e),
        }
    };
    let gravar = || -> io::Result<()> {
        for (relativo, bytes) in &exportacao.arquivos {
            let destino = pasta.join(relativo);
            if let Some(dir) = destino.parent() {
                fs::create_dir_all(dir)?;
            }
            fs::write(destino, bytes)?;
        }
        Ok(())
    };
    match gravar() {
        Ok(()) => Ok(pasta),
        Err(e) => {
            // A pasta é nossa: acabou de ser criada por esta chamada.
            let _ = fs::remove_dir_all(&pasta);
            Err(e)
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::testes_comuns::perfil_exato;

    fn pasta_de_teste(nome: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "axiordos-quantitativos-{}-{nome}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&p);
        p
    }

    fn exportacao_com(arquivos: BTreeMap<String, Vec<u8>>) -> ExportacaoQuantitativos {
        let q = calcular(&Projeto::novo("x"), &perfil_exato());
        ExportacaoQuantitativos {
            arquivos,
            quantitativos: q,
        }
    }

    #[test]
    fn sanear_nomes() {
        assert_eq!(sanear_nome("Casa: Silva/Lima?"), "Casa_ Silva_Lima_");
        assert_eq!(sanear_nome("a\\b*c\"d<e>f|g"), "a_b_c_d_e_f_g");
        assert_eq!(sanear_nome("  obra. "), "obra");
        assert_eq!(sanear_nome("..."), "sem-nome");
        assert_eq!(sanear_nome(""), "sem-nome");
        assert_eq!(sanear_nome("CON"), "_CON");
        assert_eq!(sanear_nome("nul"), "_nul");
        assert_eq!(sanear_nome("com1.txt"), "_com1.txt");
        assert_eq!(sanear_nome("Console"), "Console");
        assert_eq!(sanear_nome("Cozinha da Léa"), "Cozinha da Léa");
        assert_eq!(sanear_nome(&"x".repeat(100)).chars().count(), 60);
    }

    #[test]
    fn sanear_nomes_reservados_do_windows() {
        for reservado in [
            "COM0", "com0", "COM9", "LPT0", "lpt0", "LPT9", "COM1", "NUL", "PRN", "AUX", "CON",
            "COM¹", "LPT²", "COM³", "CONIN$", "CONOUT$",
        ] {
            assert_eq!(sanear_nome(reservado), format!("_{reservado}"));
            assert_eq!(
                sanear_nome(&format!("{reservado}.txt")),
                format!("_{reservado}.txt")
            );
        }
        for livre in ["COM10", "COM", "LPT", "COMA", "COM00", "Console", "LPT1a"] {
            assert_eq!(sanear_nome(livre), livre);
        }
    }

    #[test]
    fn nome_da_pasta_tem_a_forma_da_especificacao_e_limite() {
        assert_eq!(
            nome_da_pasta("Obra: X", "Medição exata", "2026-12-04"),
            "Obra_ X-quantitativos-Medição exata-2026-12-04"
        );
        let longo = "ç".repeat(200);
        let nome = nome_da_pasta(&longo, &longo, &longo);
        assert!(nome.chars().count() <= TAMANHO_MAXIMO_DA_PASTA, "{nome}");
        assert_eq!(nome.split('-').count(), 4);
        // Só obra longa (limitada a 60 por `sanear_nome`): o resto inteiro.
        let nome = nome_da_pasta(&longo, "Exato", "2026-12-04");
        assert!(nome.ends_with("-quantitativos-Exato-2026-12-04"), "{nome}");
        assert_eq!(
            nome.chars().count(),
            60 + "-quantitativos-Exato-2026-12-04".len()
        );
        // Nome reservado com perfil e data longos: o `_` do prefixo conta no limite.
        let x = "x".repeat(200);
        let nome = nome_da_pasta("CON", &x, &x);
        assert!(nome.chars().count() <= TAMANHO_MAXIMO_DA_PASTA, "{nome}");
        assert!(nome.starts_with("_CON-quantitativos-"), "{nome}");
    }

    #[test]
    fn grava_sem_sobrescrever() {
        let raiz = pasta_de_teste("grava");
        let mut arquivos = BTreeMap::new();
        arquivos.insert("areas.csv".to_owned(), b"a".to_vec());
        arquivos.insert("sub/outro.txt".to_owned(), b"b".to_vec());
        let e = exportacao_com(arquivos);
        let p = perfil_exato();
        let a = gravar_pasta(&raiz, "Obra: X", &p, "2026-12-04", &e).expect("1");
        let b = gravar_pasta(&raiz, "Obra: X", &p, "2026-12-04", &e).expect("2");
        let c = gravar_pasta(&raiz, "Obra: X", &p, "2026-12-04", &e).expect("3");
        let nome = |c: &Path| c.file_name().and_then(|n| n.to_str()).unwrap().to_owned();
        assert_eq!(nome(&a), "Obra_ X-quantitativos-Medição exata-2026-12-04");
        assert_eq!(nome(&b), "Obra_ X-quantitativos-Medição exata-2026-12-04-2");
        assert_eq!(nome(&c), "Obra_ X-quantitativos-Medição exata-2026-12-04-3");
        assert_eq!(fs::read(a.join("areas.csv")).expect("areas"), b"a");
        assert_eq!(
            fs::read(c.join("sub").join("outro.txt")).expect("outro"),
            b"b"
        );
        let _ = fs::remove_dir_all(&raiz);
    }

    #[test]
    fn recusa_caminho_fora_da_pasta() {
        let raiz = pasta_de_teste("fora");
        for ruim in ["../fuga.txt", "/abs.txt", "a\\b.txt", ""] {
            let mut arquivos = BTreeMap::new();
            arquivos.insert(ruim.to_owned(), vec![]);
            let r = gravar_pasta(&raiz, "o", &perfil_exato(), "d", &exportacao_com(arquivos));
            assert_eq!(r.expect_err(ruim).kind(), io::ErrorKind::InvalidInput);
        }
        let _ = fs::remove_dir_all(&raiz);
    }

    #[test]
    fn perfil_invalido_nao_exporta() {
        let mut p = perfil_exato();
        p.quadros.areas.colunas.clear();
        let r = exportar(&Projeto::novo("x"), &p);
        let Err(ErroExportacao::PerfilInvalido(erros)) = r else {
            panic!("devia recusar: {r:?}");
        };
        assert!(!erros.is_empty());
        assert!(
            ErroExportacao::PerfilInvalido(erros)
                .to_string()
                .starts_with("perfil inválido")
        );
    }

    #[test]
    fn saidas_desligadas_nao_geram_arquivo_e_resumo_sai_sempre() {
        let mut p = perfil_exato();
        p.saidas.areas = false;
        p.saidas.acabamentos = false;
        p.saidas.resumo_acabamentos = false;
        p.saidas.paredes = false;
        p.saidas.esquadrias = false;
        p.saidas.xlsx = false;
        let e = exportar(&Projeto::novo("x"), &p).expect("exporta");
        assert_eq!(
            e.arquivos.keys().map(String::as_str).collect::<Vec<_>>(),
            ["reforma.csv", "resumo.txt"]
        );
        p.saidas.reforma = false;
        let e = exportar(&Projeto::novo("x"), &p).expect("exporta");
        assert_eq!(
            e.arquivos.keys().map(String::as_str).collect::<Vec<_>>(),
            ["resumo.txt"]
        );
    }

    #[test]
    fn servico_renomeado_e_com_codigo_sai_no_csv_da_reforma() {
        use crate::perfil::{Campo, Coluna};
        let mut perfil = perfil_exato();
        perfil.servicos_reforma.demolicao_alvenaria.nome = "Demolição de parede".to_owned();
        perfil.servicos_reforma.demolicao_alvenaria.codigo = "97622".to_owned();
        perfil.quadros.reforma.colunas.push(Coluna {
            campo: Campo::CodigoServico,
            titulo: "CodigoServico".to_owned(),
        });
        let e = exportar(&Projeto::novo("x"), &perfil).unwrap();
        let csv = String::from_utf8(e.arquivos["reforma.csv"].clone()).unwrap();
        let linhas: Vec<&str> = csv.lines().collect();
        assert!(linhas[0].ends_with("CodigoServico"), "{}", linhas[0]);
        assert!(
            linhas
                .iter()
                .any(|l| l.starts_with("Demolição de parede;m²;") && l.ends_with(";97622")),
            "{csv}"
        );
        assert!(!csv.contains("Demolição de alvenaria"));
        // Serviço sem código sai com a coluna vazia.
        assert!(
            linhas
                .iter()
                .any(|l| l.starts_with("Piso novo;") && l.ends_with(';'))
        );
    }
}
