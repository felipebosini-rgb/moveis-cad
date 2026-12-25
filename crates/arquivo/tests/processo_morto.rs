//! Processo morto no meio de uma gravação: o arquivo tem de abrir inteiro (o antigo ou o novo),
//! nunca pela metade. O teste chama o próprio binário como processo filho, que grava sem parar
//! até ser morto de verdade (SIGKILL ou TerminateProcess).

mod comum;

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::time::Duration;

use arquivo::*;
use comum::*;

/// Variável que liga o modo filho: o caminho do `.axarq` que o filho grava.
const VARIAVEL_FILHO: &str = "AXIORDOS_FILHO_GRAVA";
const RODADAS: u64 = 25;

/// Um processo filho que grava sem parar. Mata e espera ao sair de escopo, mesmo se o teste
/// falhar no meio.
struct Filho {
    processo: Child,
    saida: BufReader<ChildStdout>,
}

impl Filho {
    fn iniciar(caminho: &Path) -> Self {
        let mut processo =
            Command::new(std::env::current_exe().expect("o próprio binário de teste"))
                .args(["--exact", "filho_que_grava_sem_parar", "--nocapture"])
                .env(VARIAVEL_FILHO, caminho)
                .stdout(Stdio::piped())
                .stderr(Stdio::inherit())
                .spawn()
                .expect("o filho inicia");
        let saida = BufReader::new(processo.stdout.take().expect("saída do filho"));
        Filho { processo, saida }
    }

    /// Lê a saída até uma linha que contenha `texto`; se o filho sair antes, falha.
    fn esperar_linha(&mut self, texto: &str) {
        loop {
            let mut linha = String::new();
            let lidos = self
                .saida
                .read_line(&mut linha)
                .expect("lê a saída do filho");
            assert!(lidos > 0, "o filho saiu sem dizer {texto}");
            if linha.contains(texto) {
                return;
            }
        }
    }

    /// Kill de verdade e espera pelo fim. Antes do kill, o filho ainda tem de estar vivo: se
    /// saiu sozinho, a gravação falhou e o teste não prova a morte no meio dela.
    fn matar(&mut self) {
        assert!(
            self.processo
                .try_wait()
                .expect("consulta o filho")
                .is_none(),
            "o filho saiu sozinho antes de ser morto: a gravação falhou"
        );
        self.processo.kill().expect("mata o filho");
        self.processo.wait().expect("espera o filho morrer");
    }
}

impl Drop for Filho {
    fn drop(&mut self) {
        let _ = self.processo.kill();
        let _ = self.processo.wait();
    }
}

/// Tempo máximo do filho. Se o pai sumir sem matá-lo, o filho para sozinho e não fica órfão.
const TEMPO_MAXIMO_FILHO: Duration = Duration::from_secs(60);

/// Só faz algo quando a variável `AXIORDOS_FILHO_GRAVA` está definida (o processo filho). Abre
/// o arquivo, diz `PRONTO` e grava renomeando sem parar, até ser morto. Depois da primeira
/// gravação concluída, diz `GRAVOU`.
#[test]
fn filho_que_grava_sem_parar() {
    let Some(caminho) = std::env::var_os(VARIAVEL_FILHO) else {
        return;
    };
    let caminho = PathBuf::from(caminho);
    let Aberto {
        mut documento,
        mut projeto,
        ..
    } = aberto(Documento::abrir(&caminho, Configuracao::padrao()).expect("o filho abre o arquivo"));
    println!("PRONTO");
    std::io::stdout().flush().expect("descarrega a saída");
    let inicio = std::time::Instant::now();
    let mut i: u64 = 1;
    let mut gravou_a_primeira = false;
    loop {
        assert!(
            inicio.elapsed() < TEMPO_MAXIMO_FILHO,
            "o filho passou de {TEMPO_MAXIMO_FILHO:?} sem ser morto: o pai sumiu?"
        );
        let registro = renomear(&mut projeto, &format!("Versão {i}"));
        documento.registrar(&registro).expect("o filho registra");
        documento.salvar(&projeto).expect("o filho grava");
        if !gravou_a_primeira {
            gravou_a_primeira = true;
            println!("GRAVOU");
            std::io::stdout().flush().expect("descarrega a saída");
        }
        i += 1;
    }
}

/// Quantas vezes, depois da morte, o pai tenta abrir de novo enquanto vier `Travado`: a trava
/// do processo morto pode ainda estar viva por um instante.
const TENTATIVAS_TRAVADO: u32 = 20;

#[test]
fn matar_o_processo_no_meio_da_gravacao_deixa_o_arquivo_inteiro() {
    let mut abertos = 0;
    let mut recuperados = 0;
    let mut travados = 0;
    let mut gravaram = 0;
    let mut deixaram_temporario = 0;
    for rodada in 0..RODADAS {
        let pasta = PastaTemp::nova(&format!("morto-{rodada}"));
        let caminho = pasta.caminho("obra.axarq");
        let mut original = projeto_completo();
        renomear(&mut original, "Versão 0");
        criar_arquivo(&caminho, &original, Configuracao::padrao());

        let mut filho = Filho::iniciar(&caminho);
        filho.esperar_linha("PRONTO");
        if rodada % 2 == 1 {
            // Rodada ímpar: a morte cai depois da primeira gravação concluída, no meio de uma
            // das seguintes.
            filho.esperar_linha("GRAVOU");
            std::thread::sleep(Duration::from_millis(3 + 7 * (rodada % 13)));
        } else {
            std::thread::sleep(Duration::from_millis(7 + 13 * rodada));
        }
        filho.matar();
        // Temporários do pacote: `.<arquivo>.<hex>.tmp` (gravação) e `<arquivo>.<rótulo>.<hex>.tmp`
        // (cópia de segurança, recuperação e trava), ver `gravar_definitivo` e `disco.rs`.
        if pasta.listar().iter().any(|nome| nome.ends_with(".tmp")) {
            deixaram_temporario += 1;
        }

        let lido = Documento::abrir_somente_leitura(&caminho, Configuracao::padrao())
            .expect("o arquivo abre só para leitura depois da morte");
        let nome = lido.projeto.meta().nome.clone();
        assert!(
            nome.starts_with("Versão "),
            "rodada {rodada}: nome estranho {nome:?}"
        );
        if rodada % 2 == 1 {
            assert!(
                nome != "Versão 0",
                "rodada {rodada}: o filho gravou antes da morte e o arquivo ficou na Versão 0"
            );
        }
        if nome != "Versão 0" {
            gravaram += 1;
        }
        let mut esperado = original.clone();
        renomear(&mut esperado, &nome);
        assert_eq!(
            lido.projeto, esperado,
            "rodada {rodada}: o resto do projeto mudou"
        );
        drop(lido);

        let mut tentativas = 0;
        let abertura = loop {
            let abertura = Documento::abrir(&caminho, Configuracao::padrao())
                .expect("o arquivo abre depois da morte");
            match abertura {
                Abertura::Travado(_) if tentativas < TENTATIVAS_TRAVADO => {
                    tentativas += 1;
                    std::thread::sleep(Duration::from_millis(100));
                }
                outro => break outro,
            }
        };
        match abertura {
            Abertura::Aberto(_) => abertos += 1,
            Abertura::Recuperacao(pendente) => {
                recuperados += 1;
                pendente
                    .aplicar()
                    .unwrap_or_else(|e| panic!("rodada {rodada}: a recuperação não aplicou: {e}"));
            }
            Abertura::Travado(_) => travados += 1,
        }
    }
    println!(
        "processo morto em {RODADAS} rodadas: {abertos} abertos, {recuperados} com recuperação, \
         {travados} travados; gravou pelo menos uma vez em {gravaram}; deixou temporário em \
         {deixaram_temporario}"
    );
    assert_eq!(
        travados, 0,
        "{travados} de {RODADAS} rodadas seguiram travadas depois da morte, mesmo com \
         {TENTATIVAS_TRAVADO} tentativas de 100 ms"
    );
}

#[test]
fn caminho_longo_e_com_acento_salva_e_abre() {
    let pasta = PastaTemp::nova("caminho-longo");
    let mut pastas = pasta.0.clone();
    while pastas.to_string_lossy().chars().count() <= 300 {
        pastas.push("Orçamentos da José");
        pastas.push("Móveis planejados ção");
    }
    std::fs::create_dir_all(&pastas).expect("cria o caminho longo");
    let caminho = pastas.join("obra.axarq");
    assert!(caminho.to_string_lossy().chars().count() > 300);

    criar_arquivo(&caminho, &projeto_completo(), Configuracao::padrao());
    let mut a =
        aberto(Documento::abrir(&caminho, Configuracao::padrao()).expect("abre o caminho longo"));
    for nome in ["Caminho longo 1", "Caminho longo 2"] {
        let registro = renomear(&mut a.projeto, nome);
        a.documento
            .registrar(&registro)
            .expect("registra no caminho longo");
        a.documento
            .salvar(&a.projeto)
            .expect("salva no caminho longo");
    }
    let Aberto {
        documento, projeto, ..
    } = a;
    documento.fechar().expect("fecha o caminho longo");

    let lido = aberto(Documento::abrir(&caminho, Configuracao::padrao()).expect("abre de novo"));
    assert_eq!(lido.projeto, projeto);
    assert_eq!(lido.projeto.meta().nome, "Caminho longo 2");
}
