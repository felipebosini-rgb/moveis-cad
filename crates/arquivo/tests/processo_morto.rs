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

    /// Lê a saída até a linha `PRONTO`; se o filho sair antes, falha.
    fn esperar_pronto(&mut self) {
        loop {
            let mut linha = String::new();
            let lidos = self
                .saida
                .read_line(&mut linha)
                .expect("lê a saída do filho");
            assert!(lidos > 0, "o filho saiu sem dizer PRONTO");
            if linha.contains("PRONTO") {
                return;
            }
        }
    }

    /// Kill de verdade e espera pelo fim.
    fn matar(&mut self) {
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

/// Só faz algo quando a variável `AXIORDOS_FILHO_GRAVA` está definida (o processo filho). Abre
/// o arquivo, diz `PRONTO` e grava renomeando sem parar, até ser morto.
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
    let mut i: u64 = 1;
    loop {
        let registro = renomear(&mut projeto, &format!("Versão {i}"));
        documento.registrar(&registro).expect("o filho registra");
        documento.salvar(&projeto).expect("o filho grava");
        i += 1;
    }
}

#[test]
fn matar_o_processo_no_meio_da_gravacao_deixa_o_arquivo_inteiro() {
    let mut abertos = 0;
    let mut recuperados = 0;
    let mut travados = 0;
    let mut gravaram = 0;
    for rodada in 0..RODADAS {
        let pasta = PastaTemp::nova(&format!("morto-{rodada}"));
        let caminho = pasta.caminho("obra.axarq");
        let mut original = projeto_completo();
        renomear(&mut original, "Versão 0");
        criar_arquivo(&caminho, &original, Configuracao::padrao());

        let mut filho = Filho::iniciar(&caminho);
        filho.esperar_pronto();
        std::thread::sleep(Duration::from_millis(7 + 13 * rodada));
        filho.matar();

        let lido = Documento::abrir_somente_leitura(&caminho, Configuracao::padrao())
            .expect("o arquivo abre só para leitura depois da morte");
        let nome = lido.projeto.meta().nome.clone();
        assert!(
            nome.starts_with("Versão "),
            "rodada {rodada}: nome estranho {nome:?}"
        );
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

        match Documento::abrir(&caminho, Configuracao::padrao())
            .expect("o arquivo abre depois da morte")
        {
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
         {travados} travados; gravou pelo menos uma vez em {gravaram}"
    );
    assert!(
        gravaram * 2 >= RODADAS,
        "o filho gravou em só {gravaram} de {RODADAS} rodadas: o teste não prova nada; aumente a espera"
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
