//! Exportar o PDF e imprimir pelo PDF, no disco e no sistema (etapa 6C).
//!
//! O pacote `editor` entrega **bytes e avisos** (`Sessao::prancha_com` → `exportar`/`imprimir`) e o
//! comando que abre o leitor ([`editor::prancha::saida::comando_de_abrir`], testável, sem
//! executar). Aqui moram as duas coisas que dependem do sistema:
//!
//! - **Gravar os PDFs** ([`gravar_pdf`], [`gravar_pdfs_na_pasta`]; servem também aos DXF, etapa 6D): de forma atômica, e na pasta
//!   sem sobrescrever (o nome ganha ` (2)`, ` (3)`...). O diálogo `rfd` que escolhe o destino é da
//!   tela (parte 2), e a tela mostra os avisos da exportação **antes** de gravar.
//! - **Imprimir** ([`imprimir`]): grava o PDF numa pasta temporária (`axiordos-impressao-<pid>-
//!   <sequência>-<nome>.pdf`; se o nome já existe, `-2`, `-3`...; nunca sobrescreve), apaga os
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

use crate::tabelas_disco::{criar_sem_sobrescrever, gravar_atomico};

/// Os temporários de impressão mais velhos que isto são apagados na impressão seguinte.
pub const IDADE_MAXIMA_DO_TEMPORARIO: Duration = Duration::from_secs(24 * 60 * 60);

/// Grava um PDF num caminho que a pessoa escolheu (o diálogo já confirmou o "substituir").
pub fn gravar_pdf(caminho: &Path, bytes: &[u8]) -> Result<(), String> {
    gravar_atomico(caminho, bytes)
        .map_err(|e| format!("Não deu para gravar «{}»: {e}.", caminho.display()))
}

/// O primeiro nome livre na pasta: `nome`, depois `nome (2).pdf`, `nome (3).pdf`... (a extensão é a
/// de `nome`: `.pdf` ou `.dxf`).
fn nome_livre(pasta: &Path, nome: &str) -> PathBuf {
    let direto = pasta.join(nome);
    if !direto.exists() {
        return direto;
    }
    let (base, extensao) = [".pdf", ".dxf"]
        .into_iter()
        .find_map(|e| {
            let n = nome.len().checked_sub(e.len())?;
            (nome.is_char_boundary(n) && nome[n..].eq_ignore_ascii_case(e))
                .then(|| (&nome[..n], &nome[n..]))
        })
        .unwrap_or((nome, ""));
    (2u32..)
        .map(|k| pasta.join(format!("{base} ({k}){extensao}")))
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

/// O caminho da tentativa `k` do temporário: o nome pedido na primeira e, nas seguintes, o número
/// antes do `.pdf` (`...-Planta-2.pdf`). Continua com o prefixo e o `.pdf` do programa, então a
/// limpeza dos antigos também apaga os que ganharam número.
fn caminho_da_tentativa(pasta: &Path, nome: &str, k: u32) -> PathBuf {
    if k <= 1 {
        return pasta.join(nome);
    }
    let base = nome.strip_suffix(".pdf").unwrap_or(nome);
    pasta.join(format!("{base}-{k}.pdf"))
}

/// Grava o PDF da impressão na `pasta` com o nome do temporário, **sem nunca sobrescrever** um
/// arquivo que já existe. O nome só é único dentro de uma sessão do programa: depois de abrir
/// outro projeto, ou de reiniciar o programa (no Windows o número do processo se reaproveita),
/// o mesmo nome pode estar na pasta, ainda aberto num leitor. Então tenta `-2`, `-3`... Devolve o
/// caminho que ficou.
pub fn gravar_temporario(pasta: &Path, impressao: &Impressao) -> Result<PathBuf, String> {
    std::fs::create_dir_all(pasta).map_err(|e| {
        format!(
            "Não deu para usar a pasta temporária «{}»: {e}.",
            pasta.display()
        )
    })?;
    let (mut f, caminho) =
        criar_sem_sobrescrever(|k| caminho_da_tentativa(pasta, &impressao.nome_do_temporario, k))
            .map_err(|e| {
            format!(
                "Não deu para criar o PDF temporário «{}»: {e}.",
                pasta.join(&impressao.nome_do_temporario).display()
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

/// Inicia o comando que abre o PDF **sem esperar** o leitor fechar e sem herdar a entrada e as
/// saídas do programa. Devolve o número do processo.
///
/// Uma thread pequena espera o processo terminar (`wait`) só para o sistema recolhê-lo: sem isso o
/// `xdg-open`/`open`, que termina logo, ficaria como processo zumbi até o programa fechar, um por
/// impressão.
pub fn iniciar(comando: &ComandoDeAbrir) -> Result<u32, String> {
    let mut filho = Command::new(&comando.programa)
        .args(&comando.argumentos)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| {
            format!(
                "Não deu para abrir o leitor de PDF ({}): {e}. O PDF foi gerado: abra-o à mão.",
                comando.programa
            )
        })?;
    let pid = filho.id();
    // Se a thread não nasce, o processo só espera o fim do programa para ser recolhido.
    let _ = std::thread::Builder::new()
        .name("recolhe-leitor-de-pdf".to_owned())
        .spawn(move || {
            let _ = filho.wait();
        });
    Ok(pid)
}

/// Executa o comando que abre o PDF (ver [`iniciar`]).
pub fn executar(comando: &ComandoDeAbrir) -> Result<(), String> {
    iniciar(comando).map(|_| ())
}

/// Imprime pelo PDF: limpa os temporários antigos, grava o PDF na pasta temporária, abre no leitor
/// padrão. Devolve o caminho do PDF aberto.
pub fn imprimir(
    impressao: &Impressao,
    pasta_temporaria: &Path,
    sistema: SistemaDeAbrir,
) -> Result<PathBuf, String> {
    imprimir_com(impressao, pasta_temporaria, sistema, &executar)
}

/// Como [`imprimir`], com quem **executa** o comando de abrir injetado: os testes passam um
/// executor falso que só guarda o comando, para a máquina de quem testa não abrir o leitor de PDF.
pub fn imprimir_com(
    impressao: &Impressao,
    pasta_temporaria: &Path,
    sistema: SistemaDeAbrir,
    executar: &dyn Fn(&ComandoDeAbrir) -> Result<(), String>,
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
    fn temporario_que_ja_existe_ganha_o_proximo_numero_e_nunca_e_sobrescrito() {
        let p = pasta("temporario");
        let i = impressao(&nome_do_temporario("Planta", 5, 1));
        let primeiro = gravar_temporario(&p, &i).unwrap();
        assert_eq!(std::fs::read(&primeiro).unwrap(), i.bytes);
        // A mesma impressão de novo (outro projeto, outro dia, o mesmo pid): outro arquivo.
        let mut outra = impressao(&nome_do_temporario("Planta", 5, 1));
        outra.bytes = b"%PDF-1.7 outro".to_vec();
        let segundo = gravar_temporario(&p, &outra).unwrap();
        let terceiro = gravar_temporario(&p, &outra).unwrap();
        assert_ne!(primeiro, segundo);
        assert_ne!(segundo, terceiro);
        assert!(
            segundo
                .file_name()
                .unwrap()
                .to_string_lossy()
                .ends_with("-Planta-2.pdf"),
            "{segundo:?}"
        );
        assert!(terceiro.to_string_lossy().ends_with("-Planta-3.pdf"));
        // O primeiro continua como era (pode estar aberto num leitor).
        assert_eq!(std::fs::read(&primeiro).unwrap(), i.bytes);
        assert_eq!(std::fs::read(&segundo).unwrap(), outra.bytes);
        // Os que ganharam número também são temporários do programa (a limpeza os apaga).
        assert!(e_temporario_do_programa(
            &segundo.file_name().unwrap().to_string_lossy()
        ));
        let _ = std::fs::remove_dir_all(&p);
    }

    #[cfg(unix)]
    #[test]
    fn temporario_nao_segue_ligacao_simbolica_posta_no_nome() {
        let p = pasta("temporario-link");
        let alheio = p.join("da-vitima.txt");
        std::fs::write(&alheio, b"nao mexa").unwrap();
        let i = impressao(&nome_do_temporario("Planta", 6, 1));
        std::os::unix::fs::symlink(&alheio, p.join(&i.nome_do_temporario)).unwrap();
        let c = gravar_temporario(&p, &i).unwrap();
        assert_eq!(std::fs::read(&alheio).unwrap(), b"nao mexa");
        assert_ne!(c, p.join(&i.nome_do_temporario));
        assert_eq!(std::fs::read(&c).unwrap(), i.bytes);
        let _ = std::fs::remove_dir_all(&p);
    }

    #[test]
    fn duas_sessoes_com_a_mesma_prancha_imprimem_as_duas_vezes() {
        // O que a revisão viu (S15): depois de abrir outro projeto a sequência volta a 1, o nome
        // do temporário se repete e a impressão falhava com "File exists".
        let p = pasta("duas-sessoes");
        let comandos = std::cell::RefCell::new(Vec::new());
        let falso = |c: &ComandoDeAbrir| {
            comandos.borrow_mut().push(c.clone());
            Ok(())
        };
        let nome = nome_do_temporario("Planta", std::process::id(), 1);
        let (a, b) = (impressao(&nome), impressao(&nome));
        let primeiro = imprimir_com(&a, &p, SistemaDeAbrir::Linux, &falso).unwrap();
        let segundo = imprimir_com(&b, &p, SistemaDeAbrir::Linux, &falso).unwrap();
        assert_ne!(primeiro, segundo);
        assert!(primeiro.exists() && segundo.exists());
        assert_eq!(comandos.borrow().len(), 2);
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
    fn imprimir_grava_o_temporario_e_manda_abrir_com_o_comando_certo_sem_abrir_nada() {
        // Executor falso: a máquina de quem roda `cargo test` não abre o leitor de PDF.
        let p = pasta("imprimir");
        let comandos = std::cell::RefCell::new(Vec::new());
        let falso = |c: &ComandoDeAbrir| {
            comandos.borrow_mut().push(c.clone());
            Ok(())
        };
        let i = impressao(&nome_do_temporario("Planta", std::process::id(), 1));
        let c = imprimir_com(&i, &p, SistemaDeAbrir::Linux, &falso).unwrap();
        assert!(c.is_absolute() && c.exists());
        assert_eq!(std::fs::read(&c).unwrap(), i.bytes);
        let comandos = comandos.borrow();
        assert_eq!(comandos.len(), 1);
        assert_eq!(comandos[0].programa, "xdg-open");
        assert_eq!(comandos[0].argumentos, vec![c.clone().into_os_string()]);
        // O executor que falha vira o erro da impressão, e o PDF fica para abrir à mão.
        let ruim = |_: &ComandoDeAbrir| Err("sem leitor: abra-o à mão".to_owned());
        let erro = imprimir_com(
            &impressao(&nome_do_temporario("Outra", 1, 1)),
            &p,
            SistemaDeAbrir::Linux,
            &ruim,
        )
        .unwrap_err();
        assert!(erro.contains("abra-o à mão"), "{erro}");
        let _ = std::fs::remove_dir_all(&p);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn o_processo_filho_e_recolhido_e_nao_vira_zumbi() {
        let pid = iniciar(&ComandoDeAbrir {
            programa: "true".to_owned(),
            argumentos: vec![],
        })
        .unwrap();
        // Zumbi: o /proc/<pid> existe com estado `Z` até alguém chamar `wait`. Recolhido: some.
        let estado = format!("/proc/{pid}/stat");
        let mut recolhido = false;
        for _ in 0..200 {
            if std::fs::metadata(&estado).is_err() {
                recolhido = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(recolhido, "o processo {pid} ficou como zumbi");
    }
}
