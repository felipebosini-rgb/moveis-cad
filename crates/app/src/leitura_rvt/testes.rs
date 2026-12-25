//! O pai contra filhos bons e defeituosos. O filho é o próprio binário de teste, chamado de novo só com o
//! teste [`papel_do_filho`] e o papel numa variável de ambiente: nada disso existe no programa entregue. O
//! programa de verdade, com o desvio no `main`, é testado em `tests/leitura_rvt.rs`.

use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio, exit};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::sleep;
use std::time::{Duration, Instant};

use leitor_rvt::{Leitura, Opcoes, Relatorio};

use super::filho::{self, PASSOU_DO_PRAZO, PEDIDO_INVALIDO, PROGRAMA_SUMIU, RESPONDEU};
use super::fundo::{EmCurso, Evento};
use super::mensagem::{self, Pedido};
use super::pai::{Ajustes, Falha, TETO_DE_MEMORIA, ler_com};
use super::pasta::{self, PEDIDO, PastaDaLeitura, RESPOSTA};

/// O papel do processo chamado pelo teste.
const VAR_PAPEL: &str = "AXIORDOS_TESTE_PAPEL_RVT";
/// A pasta da leitura, para o filho; a base das leituras, para o papel de programa.
const VAR_PASTA: &str = "AXIORDOS_TESTE_PASTA_RVT";
/// O arquivo que o filho bloqueia enquanto vive.
const VAR_VIVO: &str = "AXIORDOS_TESTE_VIVO_RVT";

/// Folga para o que tem que ser imediato, numa máquina ocupada.
const LOGO: Duration = Duration::from_secs(2);
/// Quanto se espera por algo que tem que acontecer.
const NO_MAXIMO: Duration = Duration::from_secs(60);

/// Pasta temporária do teste, apagada no fim.
pub struct PastaDeTeste(pub PathBuf);

impl PastaDeTeste {
    pub fn nova() -> Self {
        static N: AtomicU32 = AtomicU32::new(0);
        let pasta = std::env::temp_dir().join(format!(
            "axiordos-rvt-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&pasta);
        fs::create_dir_all(&pasta).expect("criar a pasta do teste");
        Self(pasta)
    }

    pub fn vazia(&self) -> bool {
        fs::read_dir(&self.0).unwrap().next().is_none()
    }
}

impl Drop for PastaDeTeste {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn amostra() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../leitor_rvt/tests/dados")
        .join("architectural-2024.rvt")
}

/// O binário de teste no `papel` pedido.
fn chamar_papel(papel: &str, pasta: &Path, vivo: &Path) -> Command {
    let mut comando = Command::new(std::env::current_exe().expect("o binário de teste"));
    comando
        .args(["leitura_rvt::testes::papel_do_filho", "--exact"])
        .args(["--nocapture", "--test-threads=1"])
        .env(VAR_PAPEL, papel)
        .env(VAR_PASTA, pasta)
        .env(VAR_VIVO, vivo);
    comando
}

/// Um teste com a base das leituras, o arquivo de vida do filho e o canal de cancelar.
struct Cena {
    base: PastaDeTeste,
    vivo: PastaDeTeste,
    seguir: Option<Sender<()>>,
    cancelar: Receiver<()>,
}

impl Cena {
    fn nova() -> Self {
        let (seguir, cancelar) = mpsc::channel();
        Self {
            base: PastaDeTeste::nova(),
            vivo: PastaDeTeste::nova(),
            seguir: Some(seguir),
            cancelar,
        }
    }

    fn vivo(&self) -> PathBuf {
        self.vivo.0.join("vivo")
    }

    fn ajustes(&self, papel: &'static str) -> Ajustes {
        let vivo = self.vivo();
        Ajustes {
            base: Some(self.base.0.clone()),
            comando: Box::new(move |pasta| Ok(chamar_papel(papel, pasta, &vivo))),
            prazo: NO_MAXIMO,
            prazo_do_filho: NO_MAXIMO,
            ..Ajustes::default()
        }
    }

    fn ler(&self, papel: &'static str) -> Result<Box<Leitura>, Falha> {
        self.ler_com(&amostra(), &self.ajustes(papel))
    }

    /// Lê e confere o que vale em todo caminho: a pasta sumiu, e o filho também.
    fn ler_com(&self, caminho: &Path, ajustes: &Ajustes) -> Result<Box<Leitura>, Falha> {
        let resultado = ler_com(caminho, &self.cancelar, ajustes);
        self.conferir_que_nada_sobrou();
        resultado
    }

    fn conferir_que_nada_sobrou(&self) {
        assert!(self.base.vazia(), "sobrou pasta de leitura");
        assert!(!esta_vivo(&self.vivo()), "sobrou o filho");
        // No Linux, também não pode sobrar zumbi: o número dele some do sistema.
        #[cfg(target_os = "linux")]
        if let Ok(numero) = fs::read_to_string(self.vivo()) {
            assert!(!numero.is_empty());
            assert!(!Path::new("/proc").join(numero).exists(), "sobrou zumbi");
        }
    }
}

/// Se algum processo segura o arquivo de vida.
fn esta_vivo(vivo: &Path) -> bool {
    File::open(vivo).is_ok_and(|arquivo| arquivo.try_lock().is_err())
}

fn esperar_ate(o_que: &str, pronto: impl Fn() -> bool) {
    let inicio = Instant::now();
    while !pronto() {
        assert!(inicio.elapsed() < NO_MAXIMO, "não aconteceu: {o_que}");
        sleep(Duration::from_millis(5));
    }
}

/// Um processo chamado direto pelo teste. Morre no fim, também quando o teste falha no meio.
struct Processo(Child);

impl Drop for Processo {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Uma resposta bem formada.
fn resposta_certa() -> Vec<u8> {
    let mut bytes = Vec::new();
    let leitura = Leitura {
        ifc: vec![b'I'; 100_000],
        relatorio: Relatorio::default(),
    };
    mensagem::escrever(&mut bytes, &Ok(leitura)).unwrap();
    bytes
}

/// Escreve bem mais do que o pai aceita e fica. Não escreve para sempre: se o pai falhasse, encheria o disco.
fn desgovernado(destino: &mut impl Write) -> ! {
    for _ in 0..1024 {
        destino.write_all(&[b'x'; 64 * 1024]).unwrap();
    }
    loop {
        sleep(NO_MAXIMO);
    }
}

/// Não é um teste: é o corpo dos processos que os testes chamam. Sem a variável do papel, não faz nada.
#[test]
fn papel_do_filho() {
    let Some(papel) = std::env::var_os(VAR_PAPEL) else {
        return;
    };
    let papel = papel.to_str().expect("o papel é um texto").to_owned();
    let pasta = PathBuf::from(std::env::var_os(VAR_PASTA).expect("a pasta do filho"));
    let vivo = PathBuf::from(std::env::var_os(VAR_VIVO).expect("o arquivo de vida"));

    if papel == "programa" {
        // O programa inteiro, para o teste que o derruba no meio de uma leitura.
        let (_seguir, cancelar) = mpsc::channel();
        let ajustes = Ajustes {
            base: Some(pasta),
            comando: Box::new(move |pasta| Ok(chamar_papel("lento", pasta, &vivo))),
            ..Ajustes::default()
        };
        let _ = ler_com(&amostra(), &cancelar, &ajustes);
        exit(1);
    }

    let mut marca = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(&vivo)
        .expect("criar o arquivo de vida");
    write!(marca, "{}", std::process::id()).unwrap();
    marca.lock().expect("segurar o arquivo de vida");

    let gravar = |bytes: &[u8]| {
        filho::criar_resposta(&pasta)
            .and_then(|mut arquivo| arquivo.write_all(bytes))
            .expect("gravar a resposta");
    };
    match papel.as_str() {
        "certo" => exit(filho::atender(&pasta)),
        "cai" => {
            assert!(filho::esperar_o_comeco());
            gravar(&resposta_certa()[..1000]);
            std::process::abort();
        }
        "sem_memoria" => {
            assert!(filho::esperar_o_comeco());
            // O caminho verdadeiro de uma alocação que falha: nenhum computador tem 2^60 bytes.
            let mut bytes: Vec<u8> = Vec::with_capacity(1 << 60);
            bytes.push(1);
            exit(i32::from(std::hint::black_box(bytes)[0]));
        }
        "come_memoria" => {
            assert!(filho::esperar_o_comeco());
            let mut tudo = Vec::new();
            for _ in 0..64 {
                tudo.push(std::hint::black_box(vec![1u8; 32 * 1024 * 1024]));
            }
            exit(RESPONDEU);
        }
        "mudo" => sleep(Duration::from_secs(600)),
        "lento" => {
            assert!(filho::esperar_o_comeco());
            filho::vigiar(Duration::from_secs(600)).unwrap();
            sleep(Duration::from_secs(600));
        }
        "prazo_curto" => {
            assert!(filho::esperar_o_comeco());
            filho::vigiar(Duration::from_millis(100)).unwrap();
            sleep(Duration::from_secs(600));
        }
        "cortado" => {
            let certa = resposta_certa();
            gravar(&certa[..certa.len() - 1]);
        }
        "a_mais" => {
            let mut certa = resposta_certa();
            certa.push(0);
            gravar(&certa);
        }
        "trocado" => {
            let mut certa = resposta_certa();
            *certa.last_mut().unwrap() ^= 1;
            gravar(&certa);
        }
        "vazio" => {}
        "sem_fim" => desgovernado(&mut filho::criar_resposta(&pasta).unwrap()),
        "erros_sem_fim" => desgovernado(&mut std::io::stderr()),
        outro => panic!("papel desconhecido: {outro}"),
    }
    exit(RESPONDEU);
}

/// As linhas do IFC, sem as duas que levam a hora em que ele foi escrito.
fn sem_a_hora(ifc: &[u8]) -> Vec<&str> {
    let texto = std::str::from_utf8(ifc).expect("o IFC é texto");
    let linhas: Vec<&str> = texto
        .lines()
        .filter(|l| !l.starts_with("FILE_NAME(") && !l.contains("=IFCOWNERHISTORY("))
        .collect();
    assert_eq!(linhas.len() + 2, texto.lines().count());
    linhas
}

#[test]
fn a_leitura_em_outro_processo_e_igual_a_do_proprio() {
    let cena = Cena::nova();
    let leitura = cena.ler("certo").expect("a amostra se lê");
    let direta = leitor_rvt::ler_arquivo(amostra(), &Opcoes::default()).unwrap();
    assert_eq!(sem_a_hora(&leitura.ifc), sem_a_hora(&direta.ifc));
    assert_eq!(leitura.relatorio.ano, 2024);
    assert_eq!(leitura.relatorio.avisos, direta.relatorio.avisos);
    assert_eq!(leitura.relatorio.incompleto, direta.relatorio.incompleto);
}

#[test]
fn a_recusa_do_leitor_chega_com_a_mensagem_dele() {
    let cena = Cena::nova();
    let fora = PastaDeTeste::nova();
    let texto = fora.0.join("nota.rvt");
    fs::write(&texto, "não é do Revit").unwrap();
    let ajustes = cena.ajustes("certo");
    for (caminho, erro) in [
        (texto.as_path(), leitor_rvt::Erro::NaoERevit),
        (fora.0.as_path(), leitor_rvt::Erro::NaoEArquivo),
        (
            &fora.0.join("não existe.rvt"),
            leitor_rvt::Erro::NaoAbriu {
                tipo: std::io::ErrorKind::NotFound,
            },
        ),
    ] {
        assert_eq!(
            cena.ler_com(caminho, &ajustes).unwrap_err(),
            Falha::Recusada(erro.to_string())
        );
    }
}

/// Lê a amostra copiada com o nome dado e confere que o original não mudou.
fn ler_com_o_nome(nome: &std::ffi::OsStr, preparar: impl Fn(PathBuf) -> PathBuf) {
    let cena = Cena::nova();
    let cliente = PastaDeTeste::nova();
    let caminho = cliente.0.join(nome);
    fs::copy(amostra(), &caminho).expect("copiar a amostra");
    let antes = fs::metadata(&caminho).unwrap().modified().unwrap();
    let leitura = cena
        .ler_com(&preparar(caminho.clone()), &cena.ajustes("certo"))
        .expect("o caminho funciona");
    assert_eq!(leitura.relatorio.ano, 2024);
    assert_eq!(fs::metadata(&caminho).unwrap().modified().unwrap(), antes);
    assert_eq!(fs::read(&caminho).unwrap(), fs::read(amostra()).unwrap());
    assert_eq!(fs::read_dir(&cliente.0).unwrap().count(), 1);
}

#[test]
fn caminho_com_acento_e_espaco() {
    ler_com_o_nome("José & Cia - Ação à mão.rvt".as_ref(), |c| c);
}

/// O macOS não deixa criar o arquivo.
#[cfg(target_os = "linux")]
#[test]
fn caminho_que_nao_e_utf8() {
    use std::os::unix::ffi::OsStrExt;
    ler_com_o_nome(std::ffi::OsStr::from_bytes(b"obra \xff\xfe.rvt"), |c| c);
}

/// Unidade solta de par substituto, que não é Unicode válido, e o prefixo `\\?\` dos caminhos longos e de rede.
#[cfg(windows)]
#[test]
fn caminho_que_nao_e_unicode_e_caminho_estendido() {
    use std::os::windows::ffi::OsStringExt;
    let mut nome: Vec<u16> = "obra ".encode_utf16().collect();
    nome.push(0xD800);
    nome.extend(".rvt".encode_utf16());
    ler_com_o_nome(&OsString::from_wide(&nome), |c| c);
    ler_com_o_nome("obra.rvt".as_ref(), |c| fs::canonicalize(c).unwrap());
}

#[test]
fn filho_que_cai_no_meio() {
    assert_eq!(Cena::nova().ler("cai").unwrap_err(), Falha::Parou);
}

#[test]
fn filho_sem_memoria_tem_mensagem_propria() {
    let falha = Cena::nova().ler("sem_memoria").unwrap_err();
    assert_eq!(falha, Falha::FaltouMemoria);
    assert!(
        falha
            .to_string()
            .starts_with("Faltou memória para ler este projeto.")
    );
}

/// O teto de verdade, do Windows: o filho tenta 2 GB com o teto em 256 MB.
#[cfg(windows)]
#[test]
fn o_teto_do_windows_derruba_so_o_filho() {
    let cena = Cena::nova();
    let ajustes = Ajustes {
        teto: 256 * 1024 * 1024,
        ..cena.ajustes("come_memoria")
    };
    assert_eq!(
        cena.ler_com(&amostra(), &ajustes).unwrap_err(),
        Falha::FaltouMemoria
    );
}

#[test]
fn filho_que_nunca_responde_e_morto_no_prazo() {
    let cena = Cena::nova();
    let prazo = Duration::from_millis(1500);
    let ajustes = Ajustes {
        prazo,
        ..cena.ajustes("mudo")
    };
    let inicio = Instant::now();
    let falha = cena.ler_com(&amostra(), &ajustes).unwrap_err();
    let tempo = inicio.elapsed();
    assert_eq!(falha, Falha::TempoEsgotado(prazo));
    assert!(tempo >= prazo && tempo < prazo + LOGO, "{tempo:?}");
}

#[test]
fn resposta_defeituosa_nunca_vira_projeto() {
    for papel in ["cortado", "a_mais", "trocado", "vazio"] {
        assert_eq!(
            Cena::nova().ler(papel).unwrap_err(),
            Falha::RespostaIlegivel,
            "{papel}"
        );
    }
}

#[test]
fn filho_que_escreve_demais_e_morto_antes_do_prazo() {
    for papel in ["sem_fim", "erros_sem_fim"] {
        let cena = Cena::nova();
        let ajustes = Ajustes {
            resposta_maxima: 1024 * 1024,
            ..cena.ajustes(papel)
        };
        assert_eq!(
            cena.ler_com(&amostra(), &ajustes).unwrap_err(),
            Falha::RespostaIlegivel,
            "{papel}"
        );
    }
}

#[test]
fn cancelar_no_meio_mata_o_filho_na_hora() {
    // Pela mensagem e por soltar quem envia (a janela fechou a tela).
    for por_mensagem in [true, false] {
        let mut cena = Cena::nova();
        let seguir = cena.seguir.take().unwrap();
        let vivo = cena.vivo();
        let quem_cancela = std::thread::spawn(move || {
            esperar_ate("o filho começou", || esta_vivo(&vivo));
            if por_mensagem {
                seguir.send(()).unwrap();
            }
            drop(seguir);
            Instant::now()
        });
        assert_eq!(cena.ler("mudo").unwrap_err(), Falha::Cancelada);
        let tempo = quem_cancela.join().unwrap().elapsed();
        println!("cancelar levou {tempo:?}");
        assert!(tempo < LOGO, "{tempo:?}");
    }
}

#[test]
fn cancelada_antes_de_comecar_nem_chama_o_filho() {
    let mut cena = Cena::nova();
    cena.seguir = None;
    assert_eq!(cena.ler("certo").unwrap_err(), Falha::Cancelada);
    assert!(!cena.vivo().exists());
}

#[test]
fn em_segundo_plano_a_tela_nunca_espera() {
    let cena = Cena::nova();
    let mut leitura = EmCurso::iniciar_com(amostra(), cena.ajustes("mudo")).unwrap();
    assert_eq!(leitura.nome(), "architectural-2024.rvt");
    esperar_ate("o filho começou", || esta_vivo(&cena.vivo()));
    assert!(matches!(
        leitura.passo(),
        Evento::Progresso(texto) if texto.starts_with("Lendo architectural-2024.rvt… ")
    ));
    let inicio = Instant::now();
    leitura.cancelar();
    assert!(matches!(
        leitura.passo(),
        Evento::Fim(Err(Falha::Cancelada))
    ));
    // A tela segue sem esperar a morte do filho.
    assert!(inicio.elapsed() < Duration::from_millis(100));
    esperar_ate("a pasta sumiu", || cena.base.vazia());
    cena.conferir_que_nada_sobrou();
}

#[test]
fn em_segundo_plano_o_resultado_chega_e_soltar_cancela() {
    let cena = Cena::nova();
    let leitura = EmCurso::iniciar_com(amostra(), cena.ajustes("certo")).unwrap();
    let inicio = Instant::now();
    let resultado = loop {
        match leitura.passo() {
            Evento::Fim(resultado) => break resultado,
            Evento::Progresso(_) => sleep(Duration::from_millis(5)),
        }
        assert!(inicio.elapsed() < NO_MAXIMO);
    };
    assert_eq!(resultado.expect("a amostra se lê").relatorio.ano, 2024);
    cena.conferir_que_nada_sobrou();

    let cena = Cena::nova();
    let leitura = EmCurso::iniciar_com(amostra(), cena.ajustes("mudo")).unwrap();
    esperar_ate("o filho começou", || esta_vivo(&cena.vivo()));
    drop(leitura);
    esperar_ate("a pasta sumiu", || cena.base.vazia());
    cena.conferir_que_nada_sobrou();
}

/// O programa é derrubado no meio de uma leitura: o filho se encerra, a pasta dele era intocável enquanto ele
/// vivia, e a próxima abertura a limpa.
#[test]
fn programa_que_some_leva_o_filho_e_a_sobra_e_limpa_depois() {
    let cena = Cena::nova();
    let programa = Processo(
        chamar_papel("programa", &cena.base.0, &cena.vivo())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .spawn()
            .unwrap(),
    );
    esperar_ate("o filho começou", || esta_vivo(&cena.vivo()));
    assert_eq!(pasta::limpar_sobras_em(&cena.base.0), 0);
    assert!(!cena.base.vazia(), "a limpeza apagou uma pasta viva");

    drop(programa);
    let inicio = Instant::now();
    esperar_ate("o filho se encerrou", || !esta_vivo(&cena.vivo()));
    assert!(inicio.elapsed() < LOGO, "{:?}", inicio.elapsed());
    // Com nova tentativa: no Windows, os arquivos do filho morto levam um instante para se soltar.
    esperar_ate("a sobra foi limpa", || {
        pasta::limpar_sobras_em(&cena.base.0);
        cena.base.vazia()
    });
}

/// Chama o filho sem o pai (nem o grupo do Windows): só as vigias dele.
#[test]
fn o_filho_se_encerra_sozinho() {
    let cena = Cena::nova();
    for (papel, codigo) in [("lento", PROGRAMA_SUMIU), ("prazo_curto", PASSOU_DO_PRAZO)] {
        let mut processo = Processo(
            chamar_papel(papel, &cena.base.0, &cena.vivo())
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .spawn()
                .unwrap(),
        );
        let mut entrada = processo.0.stdin.take().unwrap();
        entrada.write_all(&[filho::COMECE]).unwrap();
        if codigo == PROGRAMA_SUMIU {
            drop(entrada);
            assert_eq!(processo.0.wait().unwrap().code(), Some(codigo));
        } else {
            assert_eq!(processo.0.wait().unwrap().code(), Some(codigo));
            drop(entrada);
        }
    }
}

#[test]
fn o_filho_nao_le_antes_do_sinal() {
    let cena = Cena::nova();
    let leitura = PastaDaLeitura::criar(&cena.base.0).unwrap();
    let pedido = Pedido {
        caminho: amostra(),
        prazo: NO_MAXIMO,
    };
    fs::write(leitura.arquivo(PEDIDO), pedido.em_bytes()).unwrap();
    let mut processo = Processo(
        chamar_papel("certo", leitura.caminho(), &cena.vivo())
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap(),
    );
    esperar_ate("o filho começou", || esta_vivo(&cena.vivo()));
    // A amostra se lê em milissegundos: sem a espera, a resposta já estaria aqui.
    sleep(Duration::from_millis(500));
    assert!(!leitura.arquivo(RESPOSTA).exists());
    drop(processo.0.stdin.take());
    assert_eq!(processo.0.wait().unwrap().code(), Some(PEDIDO_INVALIDO));
    assert!(!leitura.arquivo(RESPOSTA).exists());
}

#[test]
fn so_o_argumento_interno_desvia() {
    let desviar = |argumentos: &[&str]| filho::desviar(argumentos.iter().map(OsString::from));
    for normal in [
        &["programa"][..],
        &["programa", "obra.axarq"],
        &["programa", "obra.axarq", filho::ARGUMENTO],
        &["programa", "--axiordos-interno-ler-revit-2"],
        &[],
    ] {
        assert_eq!(desviar(normal), None, "{normal:?}");
    }
    // À mão, sem um pedido de verdade: sai com erro, sem ler nem gravar.
    let pasta = PastaDeTeste::nova();
    let texto = pasta.0.to_str().unwrap();
    for a_mao in [
        &["programa", filho::ARGUMENTO][..],
        &["programa", filho::ARGUMENTO, texto],
        &["programa", filho::ARGUMENTO, texto, "mais"],
        &["programa", filho::ARGUMENTO, "não existe"],
    ] {
        assert_eq!(desviar(a_mao), Some(PEDIDO_INVALIDO), "{a_mao:?}");
    }
    assert!(pasta.vazia());
}

#[test]
fn o_programa_chama_a_si_mesmo_so_com_a_pasta() {
    let pasta = Path::new("uma pasta");
    let comando = (Ajustes::default().comando)(pasta).unwrap();
    assert_eq!(
        Path::new(comando.get_program()),
        std::env::current_exe().unwrap()
    );
    let argumentos: Vec<_> = comando.get_args().collect();
    assert_eq!(argumentos, [filho::ARGUMENTO.as_ref(), pasta.as_os_str()]);
}

#[test]
fn sem_pasta_do_usuario_ou_sem_processo_a_leitura_nao_comeca() {
    let cena = Cena::nova();
    let sem_base = Ajustes {
        base: None,
        ..cena.ajustes("certo")
    };
    let sem_programa = Ajustes {
        comando: Box::new(|_| Ok(Command::new("/não/existe/axiordos"))),
        ..cena.ajustes("certo")
    };
    for ajustes in [sem_base, sem_programa] {
        assert_eq!(
            cena.ler_com(&amostra(), &ajustes).unwrap_err(),
            Falha::NaoComecou
        );
    }
}

#[test]
fn as_mensagens_nao_tem_termo_interno_nem_caminho() {
    assert_eq!(TETO_DE_MEMORIA, 4 << 30);
    for falha in [
        Falha::Cancelada,
        Falha::TempoEsgotado(Duration::from_secs(180)),
        Falha::FaltouMemoria,
        Falha::Parou,
        Falha::RespostaIlegivel,
        Falha::NaoGravou,
        Falha::SemProtecao,
        Falha::NaoComecou,
    ] {
        let texto = falha.to_string();
        assert!(texto.ends_with('.'), "{texto}");
        for proibido in ["filho", "rvt", "Job", "panic", "/", "\\"] {
            assert!(!texto.contains(proibido), "{texto}");
        }
    }
}
