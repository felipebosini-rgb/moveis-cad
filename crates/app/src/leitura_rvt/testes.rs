//! O pai contra filhos bons e defeituosos. O filho é o próprio binário de teste, chamado de novo só com o
//! teste [`papel_do_filho`] e o papel numa variável de ambiente: nada disso existe no programa entregue. O
//! programa de verdade, com o desvio no `main`, é testado em `tests/leitura_rvt.rs`.

use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio, exit};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::sleep;
use std::time::{Duration, Instant};

use leitor_rvt::{Leitura, Opcoes, Relatorio};

use super::filho::{
    self, NAO_PREPAROU, PASSOU_DO_PRAZO, PEDIDO_INVALIDO, PROGRAMA_SUMIU, RELATORIO_GRANDE,
    RESPONDEU,
};
use super::fundo::{ESPERA_AO_FECHAR, EmCurso, Evento};
use super::mensagem::{self, Pedido};
use super::pai::{Ajustes, Detalhe, Falha, TETO_DE_MEMORIA, ler_com, ler_resposta};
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
/// Quanto vive um filho que ninguém encerra. Menos que [`NO_MAXIMO`]: se uma proteção quebrar, o teste falha
/// com mensagem em vez de travar.
const VIDA_DO_FILHO: Duration = Duration::from_secs(30);
/// A saída do filho que ninguém encerrou.
const NINGUEM_ENCERROU: i32 = 99;
/// A saída do filho que encheu a memória e não disse nada.
const ENCHEU_CALADO: i32 = 77;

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

/// Um teste com a base das leituras, o arquivo de vida do filho e o canal de cancelar. A tela também a usa.
pub struct Cena {
    pub base: PastaDeTeste,
    vivo: PastaDeTeste,
    seguir: Option<Sender<()>>,
    cancelar: Receiver<()>,
}

impl Cena {
    pub fn nova() -> Self {
        let (seguir, cancelar) = mpsc::channel();
        Self {
            base: PastaDeTeste::nova(),
            vivo: PastaDeTeste::nova(),
            seguir: Some(seguir),
            cancelar,
        }
    }

    pub fn vivo(&self) -> PathBuf {
        self.vivo.0.join("vivo")
    }

    pub fn ajustes(&self, papel: &'static str) -> Ajustes {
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

    pub fn conferir_que_nada_sobrou(&self) {
        assert!(
            !saiu_sozinho(&self.vivo()).exists(),
            "o filho viveu até o fim: ninguém o encerrou"
        );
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
pub fn esta_vivo(vivo: &Path) -> bool {
    File::open(vivo).is_ok_and(|arquivo| arquivo.try_lock().is_err())
}

pub fn esperar_ate(o_que: &str, pronto: impl Fn() -> bool) {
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

/// Um código de erro do sistema como outro qualquer, para ver se ele chega ao pai.
const ERRO_INVENTADO: i32 = 1234;

/// Uma leitura cujo relatório não cabe na resposta.
fn relatorio_grande_demais() -> Leitura {
    Leitura {
        ifc: Vec::new(),
        relatorio: Relatorio {
            avisos: vec!["x".repeat(mensagem::RELATORIO_MAXIMO as usize)],
            ..Relatorio::default()
        },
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
    viver_demais()
}

/// Fica até ser morto. Se ninguém matar, deixa a marca de [`saiu_sozinho`] e sai com um código que nenhum teste aceita.
fn viver_demais() -> ! {
    sleep(VIDA_DO_FILHO);
    if let Some(vivo) = std::env::var_os(VAR_VIVO) {
        File::create(saiu_sozinho(Path::new(&vivo))).unwrap();
    }
    eprintln!("ninguém encerrou este processo em {VIDA_DO_FILHO:?}");
    exit(NINGUEM_ENCERROU);
}

/// O arquivo que o filho cria quando ninguém o encerrou: prova, sem cronômetro, que o cancelamento não o matou.
fn saiu_sozinho(vivo: &Path) -> PathBuf {
    vivo.with_extension("sozinho")
}

/// O arquivo que o papel `surdo` cria ao receber o sinal de começar.
fn comecou(vivo: &Path) -> PathBuf {
    vivo.with_extension("comecou")
}

/// O código de saída, com limite de tempo.
fn codigo_de_saida(processo: &mut Processo) -> Option<i32> {
    let inicio = Instant::now();
    loop {
        if let Some(saida) = processo.0.try_wait().unwrap() {
            return saida.code();
        }
        assert!(inicio.elapsed() < NO_MAXIMO, "o processo não saiu");
        sleep(Duration::from_millis(5));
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

    if let Some(papel_do_filho) = match papel.as_str() {
        "programa" => Some("lento"),
        "programa_de_filho_surdo" => Some("surdo"),
        _ => None,
    } {
        // O programa inteiro, para o teste que o derruba no meio de uma leitura.
        let (_seguir, cancelar) = mpsc::channel();
        let ajustes = Ajustes {
            base: Some(pasta),
            comando: Box::new(move |pasta| Ok(chamar_papel(papel_do_filho, pasta, &vivo))),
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
    // O número só é conferido no Linux. No Windows o bloqueio é obrigatório: gravar falharia se o teste
    // estivesse, naquele instante, segurando o arquivo para ver se o filho vive.
    if cfg!(target_os = "linux") {
        write!(marca, "{}", std::process::id()).unwrap();
    }
    marca.lock().expect("segurar o arquivo de vida");

    let gravar = |bytes: &[u8]| {
        filho::criar_resposta(&pasta)
            .and_then(|mut arquivo| arquivo.write_all(bytes))
            .expect("gravar a resposta");
    };
    match papel.as_str() {
        "certo" => exit(filho::atender(&pasta)),
        // Entrega o arquivo do pedido como se fosse o IFC que a leitura escreveu, com o ano que está no nome.
        "entrega_o_arquivo" => {
            assert!(filho::esperar_o_comeco());
            let pedido = Pedido::de_bytes(&fs::read(pasta.join(PEDIDO)).unwrap()).unwrap();
            let ano = pedido.caminho.file_stem().unwrap().to_str().unwrap();
            let leitura = Leitura {
                ifc: fs::read(&pedido.caminho).unwrap(),
                relatorio: Relatorio {
                    ano: ano.parse().unwrap(),
                    ..Relatorio::default()
                },
            };
            exit(filho::responder(&pasta, &Ok(leitura)));
        }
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
        // Chega ao teto sem que a biblioteca padrão derrube o processo com o texto dela.
        "enche_calado" => {
            assert!(filho::esperar_o_comeco());
            const PEDACO: usize = 1024 * 1024;
            let mut tudo: Vec<Vec<u8>> = Vec::with_capacity(1024);
            // Sem o teto, para em 1 GB reservado e nunca usado.
            while tudo.len() < 1024 {
                let mut pedaco = Vec::new();
                if pedaco.try_reserve_exact(PEDACO).is_err() {
                    break;
                }
                tudo.push(std::hint::black_box(pedaco));
            }
            exit(ENCHEU_CALADO);
        }
        "sai_calado" => {
            assert!(filho::esperar_o_comeco());
            exit(ENCHEU_CALADO);
        }
        "nao_grava" => {
            // Já existe uma resposta, e o filho nunca escreve por cima.
            gravar(b"outra");
            exit(filho::atender(&pasta));
        }
        "sem_vigias" => exit(filho::atender_com(&pasta, |_| {
            Err(io::Error::from_raw_os_error(ERRO_INVENTADO))
        })),
        "relatorio_grande" => {
            assert!(filho::esperar_o_comeco());
            exit(filho::responder(&pasta, &Ok(relatorio_grande_demais())));
        }
        "mudo" => viver_demais(),
        // Não olha a entrada: só o sistema, pelo grupo do Windows, o encerra junto com o programa.
        "surdo" => {
            assert!(filho::esperar_o_comeco());
            File::create(comecou(&vivo)).unwrap();
            viver_demais();
        }
        "lento" => {
            assert!(filho::esperar_o_comeco());
            filho::vigiar(NO_MAXIMO).unwrap();
            viver_demais();
        }
        "prazo_curto" => {
            assert!(filho::esperar_o_comeco());
            filho::vigiar(Duration::from_millis(100)).unwrap();
            viver_demais();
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

/// A versão que o programa não aceita sai com o ano e o caminho pelo IFC, sem a leitura completa: a amostra com o
/// ano trocado se leria até o fim.
#[test]
fn a_versao_nao_aceita_e_recusada_com_o_ano() {
    let cena = Cena::nova();
    let fora = PastaDeTeste::nova();
    let caminho = fora.0.join("antigo.rvt");
    for (ano, aceito) in [(2014, false), (2015, true), (2027, true), (2028, false)] {
        fs::write(&caminho, amostra_do_ano(ano)).unwrap();
        let resultado = cena.ler_com(&caminho, &cena.ajustes("certo"));
        if aceito {
            assert_eq!(resultado.unwrap().relatorio.ano, ano);
        } else {
            let erro = leitor_rvt::Erro::VersaoNaoLida { ano }.to_string();
            assert!(erro.contains(&ano.to_string()) && erro.contains("IFC"));
            assert_eq!(resultado.unwrap_err(), Falha::Recusada(erro));
        }
    }
}

/// A amostra de 2024 com outro ano no cabeçalho.
fn amostra_do_ano(ano: u32) -> Vec<u8> {
    let utf16 = |t: &str| -> Vec<u8> { t.encode_utf16().flat_map(u16::to_le_bytes).collect() };
    let mut bytes = fs::read(amostra()).unwrap();
    let achado = utf16("2024 ");
    let onde = bytes
        .windows(achado.len())
        .position(|j| j == achado)
        .expect("o ano no cabeçalho");
    let novo = utf16(&ano.to_string());
    bytes[onde..onde + novo.len()].copy_from_slice(&novo);
    bytes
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
    let falha = Cena::nova().ler("cai").unwrap_err();
    assert!(matches!(falha, Falha::Parou(_)), "{falha:?}");
    // O que derrubou o filho fica guardado: no Unix, o sinal de `abort`.
    let detalhe = falha.detalhe_tecnico().unwrap();
    assert!(detalhe.codigo.is_some(), "{detalhe}");
    #[cfg(unix)]
    assert_eq!(detalhe.to_string(), "sinal que derrubou o processo: 6");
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

/// O filho chega ao teto e sai sem dizer nada: quem descobre a falta de memória é a medida do grupo.
#[cfg(windows)]
#[test]
fn quem_encosta_no_teto_e_sai_calado_ficou_sem_memoria() {
    for (papel, faltou) in [("enche_calado", true), ("sai_calado", false)] {
        let cena = Cena::nova();
        let ajustes = Ajustes {
            teto: 256 * 1024 * 1024,
            ..cena.ajustes(papel)
        };
        let falha = cena.ler_com(&amostra(), &ajustes).unwrap_err();
        assert_eq!(falha == Falha::FaltouMemoria, faltou, "{papel}: {falha:?}");
    }
}

/// O filho não olha a entrada padrão, então só o `KILL_ON_JOB_CLOSE` o encerra quando o programa some.
#[cfg(windows)]
#[test]
fn o_windows_encerra_o_filho_junto_com_o_programa() {
    let cena = Cena::nova();
    let programa = Processo(
        chamar_papel("programa_de_filho_surdo", &cena.base.0, &cena.vivo())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .spawn()
            .unwrap(),
    );
    // O sinal de começar só vem com o filho já no grupo.
    esperar_ate("o filho começou", || comecou(&cena.vivo()).exists());
    assert!(esta_vivo(&cena.vivo()));
    drop(programa);
    let inicio = Instant::now();
    while esta_vivo(&cena.vivo()) {
        assert!(
            inicio.elapsed() < LOGO,
            "o filho continuou vivo sem o programa"
        );
        sleep(Duration::from_millis(5));
    }
}

/// Sem o teto a leitura não começa: ao falhar em criar, o filho nem é chamado; ao falhar em aplicar, ele é morto
/// sem ter recebido o sinal. O papel `surdo` avisa se o recebeu.
#[test]
fn sem_o_teto_a_leitura_nao_comeca() {
    let erro = || io::Error::from_raw_os_error(ERRO_INVENTADO);

    let cena = Cena::nova();
    let ajustes = Ajustes {
        criar_teto: Box::new(move |_| Err(erro())),
        ..cena.ajustes("surdo")
    };
    assert_eq!(
        cena.ler_com(&amostra(), &ajustes).unwrap_err(),
        Falha::SemProtecao(Detalhe::novo(
            "criar o teto de memória",
            Some(ERRO_INVENTADO)
        ))
    );
    assert!(!cena.vivo().exists(), "o filho foi chamado sem o teto");

    let cena = Cena::nova();
    let vivo = cena.vivo();
    let ajustes = Ajustes {
        aplicar_teto: Box::new(move |_, _| {
            esperar_ate("o filho nasceu", || esta_vivo(&vivo));
            // Tempo de sobra para ele reagir a um sinal mandado cedo demais.
            sleep(Duration::from_millis(500));
            Err(erro())
        }),
        ..cena.ajustes("surdo")
    };
    assert_eq!(
        cena.ler_com(&amostra(), &ajustes).unwrap_err(),
        Falha::SemProtecao(Detalhe::novo(
            "aplicar o teto de memória",
            Some(ERRO_INVENTADO)
        ))
    );
    assert!(cena.vivo().exists());
    assert!(
        !comecou(&cena.vivo()).exists(),
        "o filho recebeu o sinal sem o teto"
    );
}

/// Cada saída do filho tem a sua falha, com o código do sistema que ele relatou.
#[test]
fn o_pai_distingue_por_que_o_filho_saiu() {
    let ja_existe = {
        let pasta = PastaDeTeste::nova();
        let arquivo = pasta.0.join("a");
        File::create_new(&arquivo).unwrap();
        File::create_new(&arquivo).unwrap_err().raw_os_error()
    };
    assert!(ja_existe.is_some());
    let prazo_do_filho = Duration::from_secs(45);
    for (papel, esperada) in [
        (
            "nao_grava",
            Falha::NaoGravou(Detalhe::novo("gravar a resposta", ja_existe)),
        ),
        (
            "sem_vigias",
            Falha::NaoComecou(Detalhe::novo(
                "ligar as vigias do processo",
                Some(ERRO_INVENTADO),
            )),
        ),
        ("relatorio_grande", Falha::RelatorioGrande),
        ("prazo_curto", Falha::TempoEsgotado(prazo_do_filho)),
    ] {
        let cena = Cena::nova();
        let ajustes = Ajustes {
            prazo_do_filho,
            ..cena.ajustes(papel)
        };
        assert_eq!(
            cena.ler_com(&amostra(), &ajustes).unwrap_err(),
            esperada,
            "{papel}"
        );
    }
}

#[test]
fn relatorio_grande_demais_nao_deixa_resposta() {
    let base = PastaDeTeste::nova();
    let pasta = PastaDaLeitura::criar(&base.0).unwrap();
    let codigo = filho::responder(pasta.caminho(), &Ok(relatorio_grande_demais()));
    assert_eq!(codigo, RELATORIO_GRANDE);
    assert_eq!(fs::metadata(pasta.arquivo(RESPOSTA)).unwrap().len(), 0);
    let codigos = [
        RESPONDEU,
        PEDIDO_INVALIDO,
        filho::NAO_GRAVOU,
        PASSOU_DO_PRAZO,
        PROGRAMA_SUMIU,
        NAO_PREPAROU,
        RELATORIO_GRANDE,
    ];
    for (i, codigo) in codigos.iter().enumerate() {
        assert!(!codigos[..i].contains(codigo), "código {codigo} repetido");
    }
}

#[test]
fn o_codigo_relatado_e_o_ultimo_que_se_le() {
    for (erros, codigo) in [
        ("", None),
        ("thread 'main' panicked", None),
        ("axiordos-erro-do-sistema=28\n", Some(28)),
        (
            "aviso\r\naxiordos-erro-do-sistema=1\r\naxiordos-erro-do-sistema=112\r\n",
            Some(112),
        ),
        ("axiordos-erro-do-sistema=muito\n", None),
    ] {
        assert_eq!(filho::codigo_relatado(erros), codigo, "{erros:?}");
    }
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
        let falha = Cena::nova().ler(papel).unwrap_err();
        assert!(
            matches!(falha, Falha::RespostaIlegivel(_)),
            "{papel}: {falha:?}"
        );
        // Só a que nem existe tem erro do sistema.
        assert_eq!(
            falha.detalhe_tecnico().unwrap().codigo.is_some(),
            papel == "vazio",
            "{papel}: {falha:?}"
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
            Falha::RespostaIlegivel(Detalhe::novo("o processo escreveu demais", None)),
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
    leitura.cancelar();
    // A tela já tem o fim, tenha o filho morrido ou não.
    assert!(matches!(
        leitura.passo(),
        Evento::Fim(Err(Falha::Cancelada))
    ));
    esperar_ate("a pasta sumiu", || cena.base.vazia());
    // E ele morreu pelo cancelamento, e não sozinho.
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

/// Uma thread presa numa chamada do sistema: aqui, antes de chamar o filho, até o canal ser solto.
fn ajustes_que_prendem(cena: &Cena, prazo: Duration) -> (Ajustes, Sender<()>) {
    let (soltar, preso) = mpsc::channel::<()>();
    let ajustes = Ajustes {
        prazo,
        folga_da_tela: Duration::from_millis(300),
        comando: Box::new(move |_| {
            let _ = preso.recv_timeout(NO_MAXIMO);
            Err(io::Error::other("solta"))
        }),
        ..cena.ajustes("mudo")
    };
    (ajustes, soltar)
}

#[test]
fn passado_o_prazo_a_tela_segue_mesmo_com_a_thread_presa() {
    let cena = Cena::nova();
    let prazo = Duration::from_millis(500);
    let (ajustes, soltar) = ajustes_que_prendem(&cena, prazo);
    let no_minimo = prazo + ajustes.folga_da_tela;
    let inicio = Instant::now();
    let leitura = EmCurso::iniciar_com(amostra(), ajustes).unwrap();
    let falha = loop {
        match leitura.passo() {
            Evento::Fim(resultado) => break resultado.unwrap_err(),
            Evento::Progresso(_) => sleep(Duration::from_millis(5)),
        }
        assert!(
            inicio.elapsed() < no_minimo + LOGO,
            "a tela ficou presa com a thread"
        );
    };
    assert_eq!(falha, Falha::TempoEsgotado(prazo));
    // A folga deixa a thread que não está presa acabar por si.
    assert!(inicio.elapsed() >= no_minimo);
    drop(leitura);
    drop(soltar);
    esperar_ate("a pasta sumiu", || cena.base.vazia());
}

/// O prazo também vale depois de o filho acabar, enquanto o programa lê a resposta.
#[test]
fn o_prazo_cobre_a_leitura_da_resposta() {
    let cena = Cena::nova();
    let pasta = PastaDaLeitura::criar(&cena.base.0).unwrap();
    fs::write(pasta.arquivo(RESPOSTA), resposta_certa()).unwrap();
    let prazo = Duration::from_millis(50);
    let ajustes = Ajustes {
        prazo,
        ..cena.ajustes("certo")
    };
    let inicio = Instant::now();
    sleep(prazo);
    assert_eq!(
        ler_resposta(&pasta, &cena.cancelar, &ajustes, inicio).unwrap_err(),
        Falha::TempoEsgotado(prazo)
    );
    let ajustes = cena.ajustes("certo");
    assert!(ler_resposta(&pasta, &cena.cancelar, &ajustes, inicio).is_ok());
}

/// Ao fechar o programa no meio de uma leitura: nada sobra, e a saída não espera por uma thread presa.
#[test]
fn encerrar_limpa_tudo_e_tem_limite() {
    let cena = Cena::nova();
    let leitura = EmCurso::iniciar_com(amostra(), cena.ajustes("mudo")).unwrap();
    esperar_ate("o filho começou", || esta_vivo(&cena.vivo()));
    assert!(leitura.encerrar_em(LOGO), "não encerrou a tempo");
    // Sem esperar mais nada: quando `encerrar_em` volta, já está limpo.
    cena.conferir_que_nada_sobrou();

    let cena = Cena::nova();
    let (ajustes, soltar) = ajustes_que_prendem(&cena, NO_MAXIMO);
    let leitura = EmCurso::iniciar_com(amostra(), ajustes).unwrap();
    esperar_ate("a leitura começou", || !cena.base.vazia());
    let inicio = Instant::now();
    assert!(!leitura.encerrar_em(ESPERA_AO_FECHAR));
    let tempo = inicio.elapsed();
    assert!(
        tempo >= ESPERA_AO_FECHAR && tempo < ESPERA_AO_FECHAR + LOGO,
        "{tempo:?}"
    );
    assert_eq!(ESPERA_AO_FECHAR, Duration::from_secs(1));
    drop(soltar);
    esperar_ate("a pasta sumiu", || cena.base.vazia());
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
            assert_eq!(codigo_de_saida(&mut processo), Some(codigo));
        } else {
            assert_eq!(codigo_de_saida(&mut processo), Some(codigo));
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
    assert_eq!(codigo_de_saida(&mut processo), Some(PEDIDO_INVALIDO));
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
    for (ajustes, etapa, tem_codigo) in [
        (sem_base, "sem pasta do usuário", false),
        (sem_programa, "abrir o processo", true),
    ] {
        let falha = cena.ler_com(&amostra(), &ajustes).unwrap_err();
        let Falha::NaoComecou(detalhe) = falha else {
            panic!("{falha:?}");
        };
        assert_eq!(detalhe.etapa, etapa);
        assert_eq!(detalhe.codigo.is_some(), tem_codigo, "{detalhe}");
    }
}

#[test]
fn as_mensagens_nao_tem_termo_interno_nem_caminho() {
    assert_eq!(TETO_DE_MEMORIA, 4 << 30);
    let detalhe = Detalhe::novo("a etapa", Some(ERRO_INVENTADO));
    assert_eq!(detalhe.to_string(), "a etapa: 1234");
    for falha in [
        Falha::Cancelada,
        Falha::TempoEsgotado(Duration::from_secs(180)),
        Falha::FaltouMemoria,
        Falha::Parou(detalhe),
        Falha::RespostaIlegivel(detalhe),
        Falha::RelatorioGrande,
        Falha::NaoGravou(detalhe),
        Falha::SemProtecao(detalhe),
        Falha::NaoComecou(detalhe),
    ] {
        let texto = falha.to_string();
        assert!(texto.ends_with('.'), "{texto}");
        // O detalhe técnico não aparece para a pessoa.
        for proibido in ["etapa", "1234", "filho", "rvt", "Job", "panic", "/", "\\"] {
            assert!(!texto.contains(proibido), "{texto}");
        }
    }
}
