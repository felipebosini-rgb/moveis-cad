//! Os testes da foto final. O programa falso é o próprio binário de teste chamado de novo, com o papel numa
//! variável de ambiente (como em `leitura_rvt/testes.rs`). Os argumentos da foto chegam pela variável
//! `AXIORDOS_TESTE_ARGS_FOTO`, porque o harness do teste não aceita os argumentos do programa. O programa de
//! verdade roda só com `AXIORDOS_RENDER` definido; sem ele, o teste escreve NÃO RODOU.

use std::ffi::OsString;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, exit};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use vista3d::exportacao::png::{FormatoPng, codificar_png};

use super::pasta::{self, PastaDaFoto};
use super::processo::{
    Andamento, Falha, FotoPronta, PedidoDaFoto, comando_direto, entregar_a_foto, interpretar,
    ler_andamento, localizar, tamanho_do_png, threads_padrao, threads_para, tirar_foto,
    tirar_foto_com,
};

const VAR_PAPEL: &str = "AXIORDOS_TESTE_PAPEL_FOTO";
const VAR_ARGS: &str = "AXIORDOS_TESTE_ARGS_FOTO";
const VAR_TAMANHO: &str = "AXIORDOS_TESTE_TAMANHO_FOTO";
/// Quanto vive o programa falso que ignora a entrada. Se a proteção quebrar, o teste falha em vez de travar.
const VIDA_DO_FILHO: Duration = Duration::from_secs(30);
const NOME_DA_PASTA_COM_SOBRA: &str = "foto-0123456789abcdef0123456789abcdef";

/// Pasta temporária do teste, apagada no fim.
pub struct PastaDeTeste(pub PathBuf);

impl PastaDeTeste {
    pub fn nova() -> Self {
        static N: AtomicU32 = AtomicU32::new(0);
        let pasta = std::env::temp_dir().join(format!(
            "axiordos-foto-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&pasta);
        fs::create_dir_all(&pasta).expect("criar a pasta do teste");
        Self(pasta)
    }

    pub fn vazia(&self) -> bool {
        fs::read_dir(&self.0).map_or(true, |mut e| e.next().is_none())
    }
}

impl Drop for PastaDeTeste {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Um pedido com a cena de prova das texturas (640x360), o destino e o programa dados, e o tamanho da imagem.
pub(super) fn pedido(destino: PathBuf, programa: PathBuf) -> (PedidoDaFoto, (u32, u32)) {
    let (cena, opcoes) = render_cena::cena_de_texturas();
    let tamanho = (opcoes.saida.largura, opcoes.saida.altura);
    (
        PedidoDaFoto {
            cena,
            opcoes,
            destino,
            threads: 1,
            programa,
            pagina: None,
        },
        tamanho,
    )
}

/// O programa falso: o binário de teste, no papel `papel`, com os argumentos que a foto monta.
pub(super) fn falso(
    papel: &'static str,
    tamanho: (u32, u32),
) -> impl Fn(&Path, &[OsString]) -> Command {
    move |programa, argumentos| {
        let texto: Vec<&str> = argumentos
            .iter()
            .map(|a| a.to_str().expect("argumento em texto"))
            .collect();
        let mut comando = Command::new(programa);
        comando
            .args([
                "foto_final::testes::papel_do_filho",
                "--exact",
                "--nocapture",
                "--test-threads=1",
            ])
            .env(VAR_PAPEL, papel)
            .env(VAR_TAMANHO, format!("{}x{}", tamanho.0, tamanho.1))
            .env(VAR_ARGS, texto.join("\n"));
        comando
    }
}

/// Um montar que não pode ser chamado: se for, o teste reprova.
fn nao_chama(_: &Path, _: &[OsString]) -> Command {
    panic!("o programa não devia ser chamado")
}

/// Roda a foto com a pasta base dada e devolve o resultado e o andamento recebido, na ordem.
pub(super) fn rodar(
    base: &Path,
    pedido: PedidoDaFoto,
    montar: &dyn Fn(&Path, &[OsString]) -> Command,
) -> (Result<FotoPronta, Falha>, Vec<Andamento>) {
    let cancelar = AtomicBool::new(false);
    let mut recebidos = Vec::new();
    let mut avisar = |a: Andamento| recebidos.push(a);
    let resultado = tirar_foto_com(pedido, &mut avisar, &cancelar, Some(base), montar);
    (resultado, recebidos)
}

/// Roda a foto e pede o cancelamento `espera` depois. Devolve o resultado e o tempo entre o pedido de
/// cancelar e o retorno.
fn cancelar_depois(
    base: &Path,
    pedido: PedidoDaFoto,
    montar: &dyn Fn(&Path, &[OsString]) -> Command,
    espera: Duration,
) -> (Result<FotoPronta, Falha>, Duration) {
    let cancelar = AtomicBool::new(false);
    let (marcar, marcado) = mpsc::channel::<Instant>();
    let mut avisar = |_: Andamento| {};
    thread::scope(|escopo| {
        escopo.spawn(|| {
            thread::sleep(espera);
            cancelar.store(true, Ordering::SeqCst);
            let _ = marcar.send(Instant::now());
        });
        let resultado = tirar_foto_com(pedido, &mut avisar, &cancelar, Some(base), montar);
        let quando = marcado.recv().expect("o cancelamento foi marcado");
        (resultado, quando.elapsed())
    })
}

/// O que o programa falso faz, conforme o papel. Roda só dentro do processo filho.
#[test]
fn papel_do_filho() {
    let Some(papel) = std::env::var_os(VAR_PAPEL) else {
        return;
    };
    let papel = papel.to_string_lossy().into_owned();
    let texto = std::env::var(VAR_ARGS).expect("os argumentos do filho");
    let argumentos: Vec<&str> = texto.split('\n').collect();
    let saida = argumentos
        .iter()
        .position(|a| *a == "--saida")
        .and_then(|i| argumentos.get(i + 1))
        .map(PathBuf::from)
        .expect("o --saida");
    let (largura, altura) = tamanho_da_variavel();
    match papel.as_str() {
        "sucesso" => {
            imprimir_andamento();
            gravar_png(&saida, largura, altura);
        }
        "erro" => {
            eprintln!("erro: a cena nao abriu");
            exit(2);
        }
        "sem_imagem" => imprimir_andamento(),
        "imagem_errada" => gravar_png(&saida, largura + 1, altura),
        "le_stdin" => {
            let mut sobra = Vec::new();
            let _ = std::io::stdin().read_to_end(&mut sobra);
            exit(3);
        }
        "ignora_stdin" => thread::sleep(VIDA_DO_FILHO),
        "sai_com_3" => exit(3),
        outro => panic!("papel desconhecido: {outro}"),
    }
}

fn tamanho_da_variavel() -> (u32, u32) {
    let texto = std::env::var(VAR_TAMANHO).expect("o tamanho do filho");
    let (largura, altura) = texto.split_once('x').expect("largura x altura");
    (
        largura.parse().expect("largura"),
        altura.parse().expect("altura"),
    )
}

fn imprimir_andamento() {
    // O libtest escreve "test ... " sem quebra de linha antes de o teste começar: a primeira linha
    // do programa de verdade começa na sua própria linha.
    println!();
    for linha in [
        "andamento 0.000",
        "andamento 0.500",
        "andamento 1.000",
        "limpando",
    ] {
        println!("{linha}");
    }
}

fn gravar_png(caminho: &Path, largura: u32, altura: u32) {
    let dados = vec![0u8; (largura * altura * 3) as usize];
    let png =
        codificar_png(largura, altura, &dados, FormatoPng::Rgb8Srgb, &[]).expect("codificar o PNG");
    fs::write(caminho, png).expect("gravar a imagem");
}

#[test]
fn foto_sai_no_destino_com_o_andamento_na_ordem() {
    let base = PastaDeTeste::nova();
    let saidas = PastaDeTeste::nova();
    let destino = saidas.0.join("foto.png");
    let (p, tamanho) = pedido(destino.clone(), std::env::current_exe().unwrap());
    let montar = falso("sucesso", tamanho);
    let (resultado, recebidos) = rodar(&base.0, p, &montar);
    let pronta = resultado.expect("a foto deve sair");
    assert_eq!(pronta.caminho, destino);
    assert_eq!(tamanho_do_png(&fs::read(&destino).unwrap()), Some(tamanho));
    assert_eq!(
        recebidos,
        vec![
            Andamento::Preparando,
            Andamento::Renderizando(0.0),
            Andamento::Renderizando(0.5),
            Andamento::Renderizando(1.0),
            Andamento::Limpando,
            Andamento::Gravando,
        ]
    );
    assert!(base.vazia());
}

#[test]
fn codigo_de_erro_vira_parou_com_o_resumo_e_nao_grava() {
    let base = PastaDeTeste::nova();
    let saidas = PastaDeTeste::nova();
    let destino = saidas.0.join("foto.png");
    let (p, tamanho) = pedido(destino.clone(), std::env::current_exe().unwrap());
    let (resultado, _) = rodar(&base.0, p, &falso("erro", tamanho));
    match resultado {
        Err(Falha::Parou { codigo, resumo }) => {
            assert_eq!(codigo, Some(2));
            assert!(resumo.contains("nao abriu"), "{resumo}");
        }
        outro => panic!("{outro:?}"),
    }
    assert!(!destino.exists());
    assert!(base.vazia());
}

#[test]
fn codigo_3_sem_cancelar_vira_parou() {
    let base = PastaDeTeste::nova();
    let saidas = PastaDeTeste::nova();
    let destino = saidas.0.join("foto.png");
    let (p, tamanho) = pedido(destino.clone(), std::env::current_exe().unwrap());
    let (resultado, _) = rodar(&base.0, p, &falso("sai_com_3", tamanho));
    match resultado {
        Err(Falha::Parou { codigo, .. }) => assert_eq!(codigo, Some(3)),
        outro => panic!("{outro:?}"),
    }
    assert!(!destino.exists());
    assert!(base.vazia());
}

#[test]
fn sem_imagem_nao_mexe_no_destino_que_ja_existia() {
    let base = PastaDeTeste::nova();
    let saidas = PastaDeTeste::nova();
    let destino = saidas.0.join("foto.png");
    fs::write(&destino, b"antigo").unwrap();
    let (p, tamanho) = pedido(destino.clone(), std::env::current_exe().unwrap());
    let (resultado, _) = rodar(&base.0, p, &falso("sem_imagem", tamanho));
    assert!(matches!(resultado, Err(Falha::SemImagem)), "{resultado:?}");
    assert_eq!(fs::read(&destino).unwrap(), b"antigo");
    assert!(base.vazia());
}

#[test]
fn imagem_de_tamanho_errado_nao_grava_e_o_destino_fica_como_estava() {
    let base = PastaDeTeste::nova();
    let saidas = PastaDeTeste::nova();
    let destino = saidas.0.join("foto.png");
    fs::write(&destino, b"antigo").unwrap();
    let (p, tamanho) = pedido(destino.clone(), std::env::current_exe().unwrap());
    let (resultado, _) = rodar(&base.0, p, &falso("imagem_errada", tamanho));
    assert!(matches!(resultado, Err(Falha::SemImagem)), "{resultado:?}");
    assert_eq!(fs::read(&destino).unwrap(), b"antigo");
    assert!(base.vazia());
}

#[test]
fn cancelar_com_programa_que_ignora_o_stdin_responde_em_menos_de_dois_segundos() {
    let base = PastaDeTeste::nova();
    let saidas = PastaDeTeste::nova();
    let destino = saidas.0.join("foto.png");
    fs::write(&destino, b"antigo").unwrap();
    let (p, tamanho) = pedido(destino.clone(), std::env::current_exe().unwrap());
    let (resultado, tempo) = cancelar_depois(
        &base.0,
        p,
        &falso("ignora_stdin", tamanho),
        Duration::from_millis(300),
    );
    println!("cancelamento com programa que ignora o stdin: {tempo:?}");
    assert!(matches!(resultado, Err(Falha::Cancelada)), "{resultado:?}");
    assert!(tempo < Duration::from_secs(2), "respondeu em {tempo:?}");
    assert_eq!(fs::read(&destino).unwrap(), b"antigo");
    assert!(base.vazia());
}

#[test]
fn cancelar_com_programa_que_le_o_stdin_sai_logo() {
    let base = PastaDeTeste::nova();
    let saidas = PastaDeTeste::nova();
    let destino = saidas.0.join("foto.png");
    let (p, tamanho) = pedido(destino.clone(), std::env::current_exe().unwrap());
    let (resultado, tempo) = cancelar_depois(
        &base.0,
        p,
        &falso("le_stdin", tamanho),
        Duration::from_millis(300),
    );
    println!("cancelamento com programa que lê o stdin: {tempo:?}");
    assert!(matches!(resultado, Err(Falha::Cancelada)), "{resultado:?}");
    assert!(tempo < Duration::from_secs(2), "respondeu em {tempo:?}");
    assert!(!destino.exists());
    assert!(base.vazia());
}

#[test]
fn cancelar_antes_de_comecar_nao_cria_pasta_nem_destino() {
    let base = PastaDeTeste::nova();
    let saidas = PastaDeTeste::nova();
    let destino = saidas.0.join("foto.png");
    let (p, _) = pedido(destino.clone(), std::env::current_exe().unwrap());
    let cancelar = AtomicBool::new(true);
    let mut avisar = |_: Andamento| {};
    let resultado = tirar_foto_com(p, &mut avisar, &cancelar, Some(&base.0), &nao_chama);
    assert!(matches!(resultado, Err(Falha::Cancelada)), "{resultado:?}");
    assert!(!destino.exists());
    assert!(base.vazia());
}

#[test]
fn destino_em_pasta_que_nao_existe_falha_sem_chamar_o_programa() {
    let base = PastaDeTeste::nova();
    let saidas = PastaDeTeste::nova();
    let pasta_que_falta = saidas.0.join("nao-existe");
    let destino = pasta_que_falta.join("foto.png");
    let (p, _) = pedido(destino, std::env::current_exe().unwrap());
    let (resultado, _) = rodar(&base.0, p, &nao_chama);
    assert!(matches!(resultado, Err(Falha::Disco)), "{resultado:?}");
    assert!(!pasta_que_falta.exists());
    assert!(base.vazia());
}

#[test]
fn destino_que_e_pasta_falha_sem_chamar_o_programa() {
    let base = PastaDeTeste::nova();
    let saidas = PastaDeTeste::nova();
    let destino = saidas.0.join("uma-pasta.png");
    fs::create_dir(&destino).unwrap();
    let (p, _) = pedido(destino.clone(), std::env::current_exe().unwrap());
    let (resultado, _) = rodar(&base.0, p, &nao_chama);
    assert!(matches!(resultado, Err(Falha::Disco)), "{resultado:?}");
    assert!(destino.is_dir());
    assert!(base.vazia());
}

#[test]
fn destino_dentro_de_arquivo_falha_sem_chamar_o_programa() {
    let base = PastaDeTeste::nova();
    let saidas = PastaDeTeste::nova();
    let arquivo = saidas.0.join("nao-e-pasta");
    fs::write(&arquivo, b"x").unwrap();
    let destino = arquivo.join("foto.png");
    let (p, _) = pedido(destino.clone(), std::env::current_exe().unwrap());
    let (resultado, _) = rodar(&base.0, p, &nao_chama);
    assert!(matches!(resultado, Err(Falha::Disco)), "{resultado:?}");
    assert!(!destino.exists());
    assert!(base.vazia());
}

#[test]
fn renomeio_que_falha_no_fim_guarda_a_foto_pelos_bytes() {
    let pasta = PastaDeTeste::nova();
    let base = pasta.0.join("base");
    fs::create_dir(&base).unwrap();
    let saida = pasta.0.join("saida");
    fs::create_dir(&saida).unwrap();
    let destino = saida.join("foto.png");
    let guardadas = base.join("guardadas");
    let mut tentativas = 0;
    let avisos = vec!["Luz fora da cena.".to_owned()];
    let resultado = entregar_a_foto(
        b"foto inteira",
        &destino,
        &guardadas,
        avisos.clone(),
        |_, _| {
            tentativas += 1;
            Err(io::Error::other("renomeio recusado de propósito"))
        },
        (5, Duration::ZERO),
        "png",
    );
    let caminho = match resultado {
        Err(Falha::Guardada {
            caminho,
            avisos: levados,
        }) => {
            assert_eq!(levados, avisos);
            caminho
        }
        outro => panic!("{outro:?}"),
    };
    assert!(caminho.starts_with(&guardadas), "{}", caminho.display());
    assert_eq!(fs::read(&caminho).unwrap(), b"foto inteira");
    assert!(!destino.exists());
    assert!(!saida.join("foto.png.parcial").exists());
    assert_eq!(tentativas, 5);
}

#[test]
fn a_limpeza_nao_toca_nas_fotos_guardadas() {
    let base = PastaDeTeste::nova();
    let guardadas = base.0.join("guardadas");
    fs::create_dir(&guardadas).unwrap();
    fs::write(guardadas.join("foto-1700000000.png"), b"x").unwrap();
    assert_eq!(pasta::limpar_sobras_em(&base.0), 0);
    assert!(guardadas.join("foto-1700000000.png").exists());
}

#[test]
fn programa_que_nao_existe_da_sem_programa() {
    let base = PastaDeTeste::nova();
    let saidas = PastaDeTeste::nova();
    let destino = saidas.0.join("foto.png");
    let (p, _) = pedido(destino.clone(), saidas.0.join("nao-existe"));
    let (resultado, _) = rodar(&base.0, p, &comando_direto);
    assert!(
        matches!(resultado, Err(Falha::SemPrograma)),
        "{resultado:?}"
    );
    assert!(!destino.exists());
    assert!(base.vazia());
}

#[cfg(unix)]
#[test]
fn programa_sem_permissao_de_executar_nao_comeca() {
    use std::os::unix::fs::PermissionsExt;
    let base = PastaDeTeste::nova();
    let saidas = PastaDeTeste::nova();
    let programa = saidas.0.join("sem-permissao");
    fs::write(&programa, b"x").unwrap();
    fs::set_permissions(&programa, fs::Permissions::from_mode(0o644)).unwrap();
    let (p, _) = pedido(saidas.0.join("foto.png"), programa);
    let (resultado, _) = rodar(&base.0, p, &comando_direto);
    assert!(matches!(resultado, Err(Falha::NaoComecou)), "{resultado:?}");
    assert!(base.vazia());
}

/// Caminho com espaço e acento: a pasta da foto, o programa (uma ligação) e o destino.
#[cfg(unix)]
#[test]
fn caminho_com_espaco_e_acento_funciona() {
    let area = PastaDeTeste::nova();
    let base = area.0.join("pasta com espaço e ação");
    fs::create_dir(&base).unwrap();
    let programa = area.0.join("render ção");
    std::os::unix::fs::symlink(std::env::current_exe().unwrap(), &programa).unwrap();
    let destino = area.0.join("foto final ção.png");
    let (p, tamanho) = pedido(destino.clone(), programa);
    let (resultado, _) = rodar(&base, p, &falso("sucesso", tamanho));
    resultado.expect("a foto com caminho de espaço e acento");
    assert_eq!(tamanho_do_png(&fs::read(&destino).unwrap()), Some(tamanho));
    assert!(fs::read_dir(&base).unwrap().next().is_none());
}

/// Com o programa de verdade, quando `AXIORDOS_RENDER` aponta para ele. Sem isso, não roda.
#[test]
fn com_o_programa_de_verdade() {
    let Some(programa) = std::env::var_os("AXIORDOS_RENDER") else {
        println!(
            "NÃO RODOU: defina AXIORDOS_RENDER com o caminho do axiordos-render para a foto de verdade."
        );
        return;
    };
    let base = PastaDeTeste::nova();
    let saidas = PastaDeTeste::nova();
    let destino = saidas.0.join("foto.png");
    let (p, tamanho) = pedido(destino.clone(), PathBuf::from(programa));
    let (resultado, _) = rodar(&base.0, p, &comando_direto);
    resultado.expect("a foto de verdade");
    assert_eq!(tamanho_do_png(&fs::read(&destino).unwrap()), Some(tamanho));
    assert!(base.vazia());
}

#[test]
fn interpretar_aceita_so_o_formato_do_programa() {
    assert_eq!(
        interpretar(b"andamento 0.000\n"),
        Some(Andamento::Renderizando(0.0))
    );
    assert_eq!(
        interpretar(b"andamento 0.375\r\n"),
        Some(Andamento::Renderizando(0.375))
    );
    assert_eq!(
        interpretar(b"andamento 1.000\n"),
        Some(Andamento::Renderizando(1.0))
    );
    assert_eq!(interpretar(b"limpando\n"), Some(Andamento::Limpando));
    let invalidas: [&[u8]; 8] = [
        b"andamento 1.500\n",
        b"andamento 9.000\n",
        b"andamento -0.100\n",
        b"andamento nan\n",
        b"andamento 0.5\n",
        b"andamento 0.5000\n",
        b"outra coisa\n",
        b"\n",
    ];
    for linha in invalidas {
        assert_eq!(interpretar(linha), None, "{linha:?}");
    }
}

#[test]
fn linha_longa_nao_vira_andamento_e_nao_trava_a_leitura() {
    let mut texto = b"andamento 0.250\n".to_vec();
    texto.extend(vec![b'x'; 3 * 4096]);
    texto.extend_from_slice(b"\nandamento 1.000\nlimpando\n");
    let (enviar, receber) = mpsc::channel();
    ler_andamento(texto.as_slice(), enviar);
    let recebidos: Vec<Andamento> = receber.try_iter().collect();
    assert_eq!(
        recebidos,
        vec![
            Andamento::Renderizando(0.25),
            Andamento::Renderizando(1.0),
            Andamento::Limpando,
        ]
    );
}

#[test]
fn tamanho_do_png_le_o_cabecalho_e_recusa_o_que_nao_e_png() {
    let png = codificar_png(
        640,
        360,
        &vec![0u8; 640 * 360 * 3],
        FormatoPng::Rgb8Srgb,
        &[],
    )
    .expect("codificar");
    assert_eq!(tamanho_do_png(&png), Some((640, 360)));
    assert_eq!(tamanho_do_png(&png[..20]), None);
    let mut outro = png.clone();
    outro[12..16].copy_from_slice(b"IDAT");
    assert_eq!(tamanho_do_png(&outro), None);
    assert_eq!(
        tamanho_do_png(b"texto que nao e imagem, com tamanho de sobra"),
        None
    );
}

#[test]
fn threads_sao_os_nucleos_menos_um_e_nunca_zero() {
    assert_eq!(threads_para(0), 1);
    assert_eq!(threads_para(1), 1);
    assert_eq!(threads_para(2), 1);
    assert_eq!(threads_para(8), 7);
}

#[test]
fn a_pasta_da_foto_nasce_unica_e_some_no_fim() {
    let base = PastaDeTeste::nova();
    let a = PastaDaFoto::criar(&base.0).unwrap();
    let b = PastaDaFoto::criar(&base.0).unwrap();
    assert_ne!(a.caminho(), b.caminho());
    assert!(pasta::e_nome_de_foto(a.caminho().file_name().unwrap()));
    fs::write(a.arquivo("cena.json"), b"x").unwrap();
    drop(a);
    drop(b);
    assert!(base.vazia());
}

#[test]
fn a_limpeza_apaga_a_sobra_e_poupa_a_pasta_viva() {
    let base = PastaDeTeste::nova();
    let viva = PastaDaFoto::criar(&base.0).unwrap();
    fs::write(viva.arquivo("cena.json"), b"x").unwrap();
    let sobra = base.0.join(NOME_DA_PASTA_COM_SOBRA);
    fs::create_dir(&sobra).unwrap();
    fs::write(sobra.join("trava"), b"x").unwrap();
    fs::write(sobra.join("cena.json"), b"x").unwrap();
    let alheia = base.0.join("outra-coisa");
    fs::create_dir(&alheia).unwrap();
    assert_eq!(pasta::limpar_sobras_em(&base.0), 1);
    assert!(!sobra.exists());
    assert!(alheia.exists());
    assert!(viva.arquivo("cena.json").exists());
}

#[cfg(unix)]
#[test]
fn a_limpeza_nao_segue_ligacao_para_fora() {
    let base = PastaDeTeste::nova();
    let fora = PastaDeTeste::nova();
    fs::write(fora.0.join("importante"), b"x").unwrap();
    let sobra = base.0.join(NOME_DA_PASTA_COM_SOBRA);
    fs::create_dir(&sobra).unwrap();
    fs::write(sobra.join("trava"), b"x").unwrap();
    std::os::unix::fs::symlink(&fora.0, sobra.join("ligacao")).unwrap();
    assert_eq!(pasta::limpar_sobras_em(&base.0), 1);
    assert!(fora.0.join("importante").exists());
}

#[test]
fn a_base_das_fotos_e_a_pasta_de_cache_do_usuario() {
    assert_eq!(pasta::pasta_base_a_partir_do_ambiente(|_| None), None);
    assert_eq!(
        pasta::pasta_base_a_partir_do_ambiente(|_| Some("relativa".into())),
        None
    );
    let raiz = std::env::temp_dir();
    let base = pasta::pasta_base_a_partir_do_ambiente(|_| Some(raiz.clone().into())).unwrap();
    assert!(base.starts_with(&raiz) && base.ends_with("AxiordosArq/foto-final"));
}

/// A entrada pública: cancelada antes de começar, não cria nada e devolve Cancelada.
#[test]
fn tirar_foto_publica_cancelada_antes_de_comecar() {
    let saidas = PastaDeTeste::nova();
    let destino = saidas.0.join("foto.png");
    let (p, _) = pedido(destino.clone(), std::env::current_exe().unwrap());
    let cancelar = AtomicBool::new(true);
    let mut avisar = |_: Andamento| {};
    let resultado = tirar_foto(p, &mut avisar, &cancelar);
    assert!(matches!(resultado, Err(Falha::Cancelada)), "{resultado:?}");
    assert!(!destino.exists());
}

/// O programa instalado, se houver, é um arquivo; os núcleos dados são pelo menos um.
#[test]
fn localizar_e_os_nucleos_do_programa_sao_validos() {
    assert!(localizar().is_none_or(|caminho| caminho.is_file()));
    assert!(threads_padrao() >= 1);
}

/// O resumo do erro não mostra o caminho da pasta temporária.
#[test]
fn o_resumo_do_erro_nao_mostra_a_pasta_da_foto() {
    let pasta = "/cache/AxiordosArq/foto-final/foto-0123";
    let linha = format!("falha ao ler {pasta}/cena.json");
    assert_eq!(
        super::processo::tirar_pasta(&linha, pasta),
        "falha ao ler …/cena.json"
    );
    assert_eq!(super::processo::tirar_pasta("sem pasta", ""), "sem pasta");
}

/// Com o programa de verdade, cancelado no meio de uma foto que levaria muito mais tempo. Sem
/// `AXIORDOS_RENDER`, escreve NÃO RODOU.
#[test]
fn cancelar_no_meio_com_o_programa_de_verdade() {
    let Some(programa) = std::env::var_os("AXIORDOS_RENDER") else {
        println!(
            "NÃO RODOU: defina AXIORDOS_RENDER com o caminho do axiordos-render para o cancelamento de verdade."
        );
        return;
    };
    let base = PastaDeTeste::nova();
    let saidas = PastaDeTeste::nova();
    let destino = saidas.0.join("foto.png");
    fs::write(&destino, b"antigo").unwrap();
    let (mut p, _) = pedido(destino.clone(), PathBuf::from(programa));
    p.opcoes.saida.amostras = 8192;
    let (resultado, tempo) =
        cancelar_depois(&base.0, p, &comando_direto, Duration::from_millis(700));
    println!("cancelamento no meio, com o programa de verdade: {tempo:?}");
    assert!(matches!(resultado, Err(Falha::Cancelada)), "{resultado:?}");
    assert!(tempo < Duration::from_secs(2), "respondeu em {tempo:?}");
    assert_eq!(fs::read(&destino).unwrap(), b"antigo");
    assert!(base.vazia());
}

#[test]
fn a_foto_guardada_nao_sobrescreve_e_tenta_ate_o_cem() {
    use super::processo::nome_livre_da_guardada;
    let base = PastaDeTeste::nova();
    let segundos = 1_700_000_000;
    assert_eq!(
        nome_livre_da_guardada(&base.0, segundos, "png"),
        Some(base.0.join("foto-1700000000.png"))
    );
    fs::write(base.0.join("foto-1700000000.png"), b"x").unwrap();
    fs::write(base.0.join("foto-1700000000-2.png"), b"x").unwrap();
    assert_eq!(
        nome_livre_da_guardada(&base.0, segundos, "png"),
        Some(base.0.join("foto-1700000000-3.png"))
    );
    for n in 3..=100 {
        fs::write(base.0.join(format!("foto-1700000000-{n}.png")), b"x").unwrap();
    }
    assert_eq!(nome_livre_da_guardada(&base.0, segundos, "png"), None);
}

/// A largura e a altura de um JPEG, lidas do marcador SOF (o app não tem a crate `image`; a decodificação
/// completa é provada em `vista3d::exportacao::panorama`).
pub(super) fn tamanho_do_jpeg(jpeg: &[u8]) -> Option<(u32, u32)> {
    let mut pos = 2;
    while pos + 4 <= jpeg.len() {
        let marcador = jpeg[pos + 1];
        if matches!(marcador, 0xC0..=0xC2) {
            let medidas = jpeg.get(pos + 5..pos + 9)?;
            let altura = u16::from_be_bytes([medidas[0], medidas[1]]);
            let largura = u16::from_be_bytes([medidas[2], medidas[3]]);
            return Some((u32::from(largura), u32::from(altura)));
        }
        let tamanho = u16::from_be_bytes([jpeg[pos + 2], jpeg[pos + 3]]) as usize;
        pos += 2 + tamanho;
    }
    None
}

#[test]
fn foto_360_sai_em_jpg_com_a_marca_de_panorama() {
    let base = PastaDeTeste::nova();
    let saidas = PastaDeTeste::nova();
    let destino = saidas.0.join("foto.jpg");
    let (mut p, _) = pedido(destino.clone(), std::env::current_exe().unwrap());
    p.opcoes.saida.largura = 128;
    p.opcoes.saida.altura = 64;
    p.opcoes.panorama = true;
    let montar = falso("sucesso", (128, 64));
    let (resultado, _) = rodar(&base.0, p, &montar);
    resultado.expect("a foto 360° deve sair");
    let jpg = fs::read(&destino).unwrap();
    assert!(jpg.starts_with(&[0xFF, 0xD8]), "o destino é um JPEG");
    assert!(
        String::from_utf8_lossy(&jpg).contains("GPano:ProjectionType"),
        "a marca de foto 360° está no arquivo"
    );
    assert_eq!(tamanho_do_jpeg(&jpg), Some((128, 64)));
    assert!(base.vazia());
}

#[test]
fn sem_panorama_o_destino_e_o_png_do_programa_byte_a_byte() {
    let base = PastaDeTeste::nova();
    let saidas = PastaDeTeste::nova();
    let destino = saidas.0.join("foto.png");
    let (mut p, _) = pedido(destino.clone(), std::env::current_exe().unwrap());
    p.opcoes.saida.largura = 128;
    p.opcoes.saida.altura = 64;
    p.opcoes.panorama = false;
    let montar = falso("sucesso", (128, 64));
    let (resultado, _) = rodar(&base.0, p, &montar);
    resultado.expect("a foto deve sair");
    let esperado = codificar_png(128, 64, &vec![0u8; 128 * 64 * 3], FormatoPng::Rgb8Srgb, &[])
        .expect("codificar o PNG esperado");
    assert_eq!(fs::read(&destino).unwrap(), esperado);
}

#[test]
fn renomeio_que_falha_na_foto_360_guarda_como_jpg() {
    let pasta = PastaDeTeste::nova();
    let base = pasta.0.join("base");
    fs::create_dir(&base).unwrap();
    let saida = pasta.0.join("saida");
    fs::create_dir(&saida).unwrap();
    let destino = saida.join("foto.jpg");
    let guardadas = base.join("guardadas");
    let resultado = entregar_a_foto(
        b"jpeg inteiro",
        &destino,
        &guardadas,
        Vec::new(),
        |_, _| Err(io::Error::other("renomeio recusado de propósito")),
        (2, Duration::ZERO),
        "jpg",
    );
    let caminho = match resultado {
        Err(Falha::Guardada { caminho, .. }) => caminho,
        outro => panic!("{outro:?}"),
    };
    assert!(caminho.starts_with(&guardadas), "{}", caminho.display());
    assert_eq!(caminho.extension().and_then(|e| e.to_str()), Some("jpg"));
    assert!(
        caminho
            .file_name()
            .is_some_and(|nome| nome.to_string_lossy().starts_with("foto-"))
    );
    assert_eq!(fs::read(&caminho).unwrap(), b"jpeg inteiro");
}
