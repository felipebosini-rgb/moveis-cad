//! Exportar o PDF e imprimir pelo PDF, no disco e no sistema (etapa 6C).
//!
//! O pacote `editor` entrega **bytes e avisos** (`Sessao::prancha_com` → `exportar`/`imprimir`) e o
//! comando que abre o leitor ([`editor::prancha::saida::comando_de_abrir`], testável, sem
//! executar). Aqui moram as duas coisas que dependem do sistema:
//!
//! - **Gravar os PDFs** ([`gravar_pdf`], [`gravar_pdfs_na_pasta`]): de forma atômica, e na pasta
//!   sem sobrescrever (o nome ganha ` (2)`, ` (3)`...). O diálogo `rfd` que escolhe o destino é da
//!   tela (parte 2), e a tela mostra os avisos da exportação **antes** de gravar.
//! - **Imprimir** ([`imprimir`]): grava o PDF numa pasta temporária (`axiordos-impressao-<pid>-
//!   <sequência>-<nome>.pdf`, único por impressão, criado só se ainda não existe), apaga os
//!   temporários **antigos** do programa (só os de nome do programa e mais velhos que
//!   [`IDADE_MAXIMA_DO_TEMPORARIO`]; o recém-impresso fica aberto no leitor) e abre o arquivo no
//!   leitor de PDF padrão com `std::process::Command`, sem passar por interpretador de linha de
//!   comando. A tela mostra o aviso "Imprima em tamanho real (100%), sem ajustar à página".

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime};

use editor::prancha::saida::{
    ArquivoGerado, ComandoDeAbrir, Impressao, SistemaDeAbrir, comando_de_abrir,
    e_temporario_do_programa,
};

use crate::tabelas_disco::gravar_atomico;

/// Os temporários de impressão mais velhos que isto são apagados na impressão seguinte.
pub const IDADE_MAXIMA_DO_TEMPORARIO: Duration = Duration::from_secs(24 * 60 * 60);

/// Grava um PDF num caminho que a pessoa escolheu (o diálogo já confirmou o "substituir").
pub fn gravar_pdf(caminho: &Path, bytes: &[u8]) -> Result<(), String> {
    gravar_atomico(caminho, bytes)
        .map_err(|e| format!("Não deu para gravar «{}»: {e}.", caminho.display()))
}

/// O primeiro nome livre na pasta: `nome`, depois `nome (2).pdf`, `nome (3).pdf`...
fn nome_livre(pasta: &Path, nome: &str) -> PathBuf {
    let direto = pasta.join(nome);
    if !direto.exists() {
        return direto;
    }
    let base = nome.strip_suffix(".pdf").unwrap_or(nome);
    (2u32..)
        .map(|k| pasta.join(format!("{base} ({k}).pdf")))
        .find(|c| !c.exists())
        .unwrap_or(direto)
}

/// Grava os PDFs gerados numa pasta (cria se faltar), sem sobrescrever nada. Devolve os caminhos
/// gravados, na ordem. Para no primeiro erro (os já gravados ficam).
pub fn gravar_pdfs_na_pasta(
    pasta: &Path,
    arquivos: &[ArquivoGerado],
) -> Result<Vec<PathBuf>, String> {
    std::fs::create_dir_all(pasta)
        .map_err(|e| format!("Não deu para criar a pasta «{}»: {e}.", pasta.display()))?;
    let mut gravados = Vec::new();
    for a in arquivos {
        let caminho = nome_livre(pasta, &a.nome_sugerido);
        gravar_pdf(&caminho, &a.bytes)?;
        gravados.push(caminho);
    }
    Ok(gravados)
}

/// Apaga na `pasta` os temporários de impressão do programa mais velhos que `idade_maxima`
/// (contados de `agora`). Não segue ligações simbólicas, não toca em pasta nem em arquivo de outro
/// nome. Devolve quantos apagou; o que não conseguir apagar fica (outra tentativa na próxima).
pub fn limpar_temporarios_antigos(
    pasta: &Path,
    agora: SystemTime,
    idade_maxima: Duration,
) -> usize {
    let Ok(entradas) = std::fs::read_dir(pasta) else {
        return 0;
    };
    let mut apagados = 0;
    for entrada in entradas.flatten() {
        let nome = entrada.file_name();
        let Some(nome) = nome.to_str() else { continue };
        if !e_temporario_do_programa(nome) {
            continue;
        }
        let Ok(meta) = std::fs::symlink_metadata(entrada.path()) else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let velho = meta
            .modified()
            .ok()
            .and_then(|m| agora.duration_since(m).ok())
            .is_some_and(|idade| idade >= idade_maxima);
        if velho && std::fs::remove_file(entrada.path()).is_ok() {
            apagados += 1;
        }
    }
    apagados
}

/// Grava o PDF da impressão na `pasta` com o nome do temporário. Falha se o arquivo já existe (o
/// nome é único por impressão: se existe, é de outro programa).
pub fn gravar_temporario(pasta: &Path, impressao: &Impressao) -> Result<PathBuf, String> {
    std::fs::create_dir_all(pasta).map_err(|e| {
        format!(
            "Não deu para usar a pasta temporária «{}»: {e}.",
            pasta.display()
        )
    })?;
    let caminho = pasta.join(&impressao.nome_do_temporario);
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&caminho)
        .map_err(|e| {
            format!(
                "Não deu para criar o PDF temporário «{}»: {e}.",
                caminho.display()
            )
        })?;
    f.write_all(&impressao.bytes)
        .and_then(|()| f.sync_all())
        .map_err(|e| {
            let _ = std::fs::remove_file(&caminho);
            format!("Não deu para gravar o PDF temporário: {e}.")
        })?;
    Ok(caminho)
}

/// Executa o comando que abre o PDF **sem esperar** o leitor fechar e sem herdar a entrada e as
/// saídas do programa.
pub fn executar(comando: &ComandoDeAbrir) -> Result<(), String> {
    Command::new(&comando.programa)
        .args(&comando.argumentos)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| {
            format!(
                "Não deu para abrir o leitor de PDF ({}): {e}. O PDF foi gerado: abra-o à mão.",
                comando.programa
            )
        })
}

/// Imprime pelo PDF: limpa os temporários antigos, grava o PDF na pasta temporária, abre no leitor
/// padrão. Devolve o caminho do PDF aberto.
pub fn imprimir(
    impressao: &Impressao,
    pasta_temporaria: &Path,
    sistema: SistemaDeAbrir,
) -> Result<PathBuf, String> {
    limpar_temporarios_antigos(
        pasta_temporaria,
        SystemTime::now(),
        IDADE_MAXIMA_DO_TEMPORARIO,
    );
    let caminho = gravar_temporario(pasta_temporaria, impressao)?;
    let absoluto = std::path::absolute(&caminho).unwrap_or_else(|_| caminho.clone());
    let comando = comando_de_abrir(sistema, &absoluto)?;
    executar(&comando)?;
    Ok(absoluto)
}

/// A pasta temporária do sistema.
pub fn pasta_temporaria() -> PathBuf {
    std::env::temp_dir()
}

#[cfg(test)]
mod testes {
    use super::*;
    use editor::prancha::saida::nome_do_temporario;

    fn pasta(nome: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("axiordos-saida-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    fn impressao(nome: &str) -> Impressao {
        Impressao {
            bytes: b"%PDF-1.7 teste".to_vec(),
            nome_do_temporario: nome.to_owned(),
            aviso: String::new(),
            avisos: Vec::new(),
        }
    }

    fn arquivo(nome: &str, bytes: &[u8]) -> ArquivoGerado {
        ArquivoGerado {
            nome_sugerido: nome.to_owned(),
            bytes: bytes.to_vec(),
            pranchas: Vec::new(),
        }
    }

    #[test]
    fn pdfs_na_pasta_nao_sobrescrevem_e_ganham_numero() {
        let p = pasta("pasta");
        let a = gravar_pdfs_na_pasta(
            &p,
            &[
                arquivo("01 - Planta.pdf", b"um"),
                arquivo("01 - Planta.pdf", b"dois"),
            ],
        )
        .unwrap();
        assert_eq!(a[0].file_name().unwrap(), "01 - Planta.pdf");
        assert_eq!(a[1].file_name().unwrap(), "01 - Planta (2).pdf");
        let b = gravar_pdfs_na_pasta(&p, &[arquivo("01 - Planta.pdf", b"tres")]).unwrap();
        assert_eq!(b[0].file_name().unwrap(), "01 - Planta (3).pdf");
        assert_eq!(std::fs::read(&a[0]).unwrap(), b"um");
        // Pasta que ainda não existe é criada.
        let nova = p.join("a").join("b");
        assert_eq!(
            gravar_pdfs_na_pasta(&nova, &[arquivo("x.pdf", b"x")])
                .unwrap()
                .len(),
            1
        );
        let _ = std::fs::remove_dir_all(&p);
    }

    #[test]
    fn limpeza_so_apaga_temporario_do_programa_e_antigo() {
        let p = pasta("limpeza");
        let velho = p.join(nome_do_temporario("A", 1, 1));
        let novo = p.join(nome_do_temporario("B", 1, 2));
        let alheio = p.join("relatorio.pdf");
        let alheio_com_prefixo_sem_pdf = p.join("axiordos-impressao-x.txt");
        for f in [&velho, &novo, &alheio, &alheio_com_prefixo_sem_pdf] {
            std::fs::write(f, b"x").unwrap();
        }
        let pasta_do_mesmo_nome = p.join(nome_do_temporario("C", 1, 3));
        std::fs::create_dir(&pasta_do_mesmo_nome).unwrap();
        // "Agora" daqui a 2 dias: tudo é antigo, mas só os arquivos do programa saem.
        let daqui_a_2_dias = SystemTime::now() + Duration::from_secs(2 * 24 * 3600);
        let n = limpar_temporarios_antigos(&p, daqui_a_2_dias, IDADE_MAXIMA_DO_TEMPORARIO);
        assert_eq!(n, 2, "os dois PDFs do programa");
        assert!(!velho.exists() && !novo.exists());
        assert!(alheio.exists() && alheio_com_prefixo_sem_pdf.exists());
        assert!(pasta_do_mesmo_nome.is_dir());
        // Agora de verdade: nada recente é apagado.
        let recente = p.join(nome_do_temporario("D", 1, 4));
        std::fs::write(&recente, b"x").unwrap();
        assert_eq!(
            limpar_temporarios_antigos(&p, SystemTime::now(), IDADE_MAXIMA_DO_TEMPORARIO),
            0
        );
        assert!(recente.exists());
        // Pasta inexistente: zero, sem pânico.
        assert_eq!(
            limpar_temporarios_antigos(&p.join("nao"), SystemTime::now(), Duration::ZERO),
            0
        );
        let _ = std::fs::remove_dir_all(&p);
    }

    #[cfg(unix)]
    #[test]
    fn link_simbolico_com_nome_do_programa_nao_e_seguido_nem_apagado_como_arquivo() {
        let p = pasta("link");
        let alvo = p.join("importante.txt");
        std::fs::write(&alvo, b"nao apague").unwrap();
        let link = p.join(nome_do_temporario("L", 9, 9));
        std::os::unix::fs::symlink(&alvo, &link).unwrap();
        let daqui_a_2_dias = SystemTime::now() + Duration::from_secs(2 * 24 * 3600);
        assert_eq!(
            limpar_temporarios_antigos(&p, daqui_a_2_dias, IDADE_MAXIMA_DO_TEMPORARIO),
            0
        );
        assert!(alvo.exists() && link.symlink_metadata().is_ok());
        let _ = std::fs::remove_dir_all(&p);
    }

    #[test]
    fn temporario_nao_sobrescreve_o_que_ja_existe() {
        let p = pasta("temporario");
        let i = impressao(&nome_do_temporario("Planta", 5, 1));
        let c = gravar_temporario(&p, &i).unwrap();
        assert_eq!(std::fs::read(&c).unwrap(), i.bytes);
        assert!(
            gravar_temporario(&p, &i).is_err(),
            "o nome é único por impressão"
        );
        let _ = std::fs::remove_dir_all(&p);
    }

    #[test]
    fn comando_que_nao_existe_vira_erro_em_portugues() {
        let r = executar(&ComandoDeAbrir {
            programa: "axiordos-programa-que-nao-existe".to_owned(),
            argumentos: vec![],
        });
        let erro = r.expect_err("não existe");
        assert!(erro.contains("abra-o à mão"), "{erro}");
    }

    #[cfg(unix)]
    #[test]
    fn executar_roda_o_programa_com_o_argumento_sem_esperar() {
        let p = pasta("exec");
        let marca = p.join("marca.txt");
        let r = executar(&ComandoDeAbrir {
            programa: "touch".to_owned(),
            argumentos: vec![marca.clone().into_os_string()],
        });
        assert!(r.is_ok());
        for _ in 0..100 {
            if marca.exists() {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(marca.exists());
        let _ = std::fs::remove_dir_all(&p);
    }

    #[test]
    fn imprimir_grava_o_temporario_e_chama_o_leitor_do_sistema() {
        let p = pasta("imprimir");
        // Um temporário velho de outra impressão (data antiga) é limpo; o novo fica.
        let i = impressao(&nome_do_temporario("Planta", std::process::id(), 1));
        let r = imprimir(&i, &p, SistemaDeAbrir::atual());
        // No ambiente de teste pode não haver leitor (xdg-open): o PDF precisa existir de qualquer
        // forma, e o erro, se houver, manda abrir à mão.
        assert!(p.join(&i.nome_do_temporario).exists());
        match r {
            Ok(c) => assert!(c.is_absolute()),
            Err(e) => assert!(e.contains("abra-o à mão"), "{e}"),
        }
        let _ = std::fs::remove_dir_all(&p);
    }
}
