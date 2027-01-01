//! Os testes da página da foto 360° (`.html`): a gravação junto com o JPG, a recusa de um `.html` que não é
//! da foto, e os nomes. Usam os auxiliares de `testes.rs` (o programa falso e a pasta de teste).

use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use vista3d::exportacao::panorama_html::MARCA_DA_PAGINA;
use vista3d::exportacao::png::{FormatoPng, codificar_png};

use super::pagina::{
    Pagina, abrir_no_navegador, caminho_da_pagina, gravar_a_pagina, pagina_bloqueada,
};
use super::processo::Falha;
use super::testes::{PastaDeTeste, falso, pedido, rodar};
use editor::prancha::saida::{ComandoDeAbrir, SistemaDeAbrir};
use std::cell::{Cell, RefCell};

/// Um PNG de 64 × 32 (a proporção 2:1 do 360°), de um cinza só.
fn png_360() -> Vec<u8> {
    let dados = vec![128u8; 64 * 32 * 3];
    codificar_png(64, 32, &dados, FormatoPng::Rgb8Srgb, &[]).expect("codifica o PNG")
}

/// Um pedido de foto 360° de 128 × 64 com o destino dado e o título dado (`None` não grava página).
fn pedido_360(destino: PathBuf, pagina: Option<&str>) -> super::processo::PedidoDaFoto {
    let (mut p, _) = pedido(destino, std::env::current_exe().unwrap());
    p.opcoes.saida.largura = 128;
    p.opcoes.saida.altura = 64;
    p.opcoes.panorama = true;
    p.pagina = pagina.map(str::to_owned);
    p
}

#[test]
fn foto_360_com_titulo_sai_com_o_html_junto_com_a_marca_e_o_titulo_escapado() {
    let base = PastaDeTeste::nova();
    let saidas = PastaDeTeste::nova();
    let destino = saidas.0.join("casa.jpg");
    let p = pedido_360(destino.clone(), Some("Casa <b> & \"Ana\""));
    let montar = falso("sucesso", (128, 64));
    let (resultado, _) = rodar(&base.0, p, &montar);
    let foto = resultado.expect("a foto 360° deve sair");
    let html = saidas.0.join("casa.html");
    assert_eq!(foto.pagina, Pagina::Gravada(html.clone()));
    assert!(destino.is_file(), "o JPG saiu");
    let texto = fs::read_to_string(&html).expect("o HTML saiu");
    assert!(texto.contains(MARCA_DA_PAGINA), "o HTML tem a marca");
    assert!(
        texto.contains("<title>Casa &lt;b&gt; &amp; &quot;Ana&quot;</title>"),
        "o título sai escapado"
    );
    assert!(base.vazia());
}

#[test]
fn sem_titulo_a_foto_360_nao_grava_html() {
    let base = PastaDeTeste::nova();
    let saidas = PastaDeTeste::nova();
    let destino = saidas.0.join("casa.jpg");
    let p = pedido_360(destino.clone(), None);
    let montar = falso("sucesso", (128, 64));
    let (resultado, _) = rodar(&base.0, p, &montar);
    let foto = resultado.expect("a foto 360° deve sair");
    assert_eq!(foto.pagina, Pagina::Nenhuma);
    assert!(destino.is_file(), "o JPG saiu");
    assert!(
        !saidas.0.join("casa.html").exists(),
        "sem título, sem .html"
    );
}

#[test]
fn html_estranho_na_hora_de_gravar_da_falhou_e_o_jpg_sai_intacto() {
    let base = PastaDeTeste::nova();
    let saidas = PastaDeTeste::nova();
    let destino = saidas.0.join("casa.jpg");
    let html = saidas.0.join("casa.html");
    // Mais longo que a marca, para que a conferência dos 512 bytes tenha o que ler.
    let estranho = "meu arquivo, nao da foto; ".repeat(40);
    fs::write(&html, estranho.as_bytes()).unwrap();
    let p = pedido_360(destino.clone(), Some("Casa"));
    let montar = falso("sucesso", (128, 64));
    let (resultado, _) = rodar(&base.0, p, &montar);
    let foto = resultado.expect("a foto sai mesmo com a página recusada");
    assert_eq!(foto.pagina, Pagina::Falhou { antiga: false });
    assert!(destino.is_file(), "o JPG saiu");
    assert_eq!(fs::read(&html).unwrap(), estranho.as_bytes());
}

#[test]
fn renomeio_que_falha_so_no_html_da_falhou_sem_sobra_temporaria() {
    let saidas = PastaDeTeste::nova();
    let jpg = saidas.0.join("casa.jpg");
    fs::write(&jpg, b"jpg ja gravado").unwrap();
    let html = saidas.0.join("casa.html");
    let renomear = |de: &Path, para: &Path| {
        if para == html.as_path() {
            Err(io::Error::other("falha de teste"))
        } else {
            fs::rename(de, para)
        }
    };
    let pagina = gravar_a_pagina(&png_360(), "Casa", &jpg, renomear, (1, Duration::ZERO));
    assert_eq!(pagina, Pagina::Falhou { antiga: false });
    assert!(!html.exists(), "o HTML não saiu");
    assert_eq!(fs::read(&jpg).unwrap(), b"jpg ja gravado");
    let nomes: Vec<OsString> = fs::read_dir(&saidas.0)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(
        nomes,
        vec![OsString::from("casa.jpg")],
        "sobrou arquivo temporário"
    );
}

#[test]
fn a_tabela_de_pagina_bloqueada_cobre_as_seis_situacoes() {
    let pasta = PastaDeTeste::nova();
    let jpg = pasta.0.join("casa.jpg");
    let html = pasta.0.join("casa.html");
    let da_foto = format!("<!DOCTYPE html>{MARCA_DA_PAGINA}");
    // 1. O .html não existe: livre, com ou sem o .jpg.
    assert!(!pagina_bloqueada(&jpg));
    fs::write(&jpg, b"jpg").unwrap();
    assert!(!pagina_bloqueada(&jpg));
    // 2. O .html é da foto 360° e o .jpg também existe: livre (a pessoa confirmou trocar o par).
    fs::write(&html, da_foto.as_bytes()).unwrap();
    assert!(!pagina_bloqueada(&jpg));
    // 3. O .html é da foto 360°, sem o .jpg: bloqueada.
    fs::remove_file(&jpg).unwrap();
    assert!(pagina_bloqueada(&jpg));
    // 4. O .html não tem a marca: bloqueada, com ou sem o .jpg.
    fs::write(&html, "meu arquivo; ".repeat(60)).unwrap();
    assert!(pagina_bloqueada(&jpg));
    fs::write(&jpg, b"jpg").unwrap();
    assert!(pagina_bloqueada(&jpg));
    // 5. Uma pasta com o nome .html: bloqueada.
    fs::remove_file(&html).unwrap();
    fs::create_dir(&html).unwrap();
    assert!(pagina_bloqueada(&jpg));
    // 6. Um .html vazio (sem a marca): bloqueada.
    fs::remove_dir(&html).unwrap();
    fs::write(&html, b"").unwrap();
    assert!(pagina_bloqueada(&jpg));
}

#[test]
fn o_html_tem_o_nome_do_jpg_com_a_extensao_trocada() {
    assert_eq!(
        caminho_da_pagina(Path::new("casa.JPG")),
        PathBuf::from("casa.html")
    );
    assert_eq!(
        caminho_da_pagina(Path::new("Casa 2.5.jpg")),
        PathBuf::from("Casa 2.5.html")
    );
}

#[test]
fn guardada_nao_deixa_html() {
    let base = PastaDeTeste::nova();
    let saidas = PastaDeTeste::nova();
    let destino = saidas.0.join("casa.jpg");
    let p = pedido_360(destino.clone(), Some("Casa"));
    let no_lugar_do_jpg = destino.clone();
    let montar = move |programa: &Path, argumentos: &[OsString]| {
        // Depois de `testar_escrita`: o destino vira pasta, e a gravação do JPG falha.
        fs::create_dir(&no_lugar_do_jpg).expect("criar a pasta no lugar do JPG");
        falso("sucesso", (128, 64))(programa, argumentos)
    };
    let (resultado, _) = rodar(&base.0, p, &montar);
    assert!(
        matches!(resultado, Err(Falha::Guardada { .. })),
        "{resultado:?}"
    );
    assert!(
        !saidas.0.join("casa.html").exists(),
        "a guardada não deixa .html"
    );
}

#[test]
fn html_da_foto_anterior_continua_se_a_pagina_falha() {
    let saidas = PastaDeTeste::nova();
    let jpg = saidas.0.join("casa.jpg");
    fs::write(&jpg, b"jpg novo").unwrap();
    let html = saidas.0.join("casa.html");
    let antigo = format!("<!DOCTYPE html>{MARCA_DA_PAGINA}<p>foto anterior</p>");
    fs::write(&html, antigo.as_bytes()).unwrap();
    let renomear =
        |_: &Path, _: &Path| -> io::Result<()> { Err(io::Error::other("falha de teste")) };
    let pagina = gravar_a_pagina(&png_360(), "Casa", &jpg, renomear, (1, Duration::ZERO));
    assert_eq!(pagina, Pagina::Falhou { antiga: true });
    assert_eq!(fs::read(&html).unwrap(), antigo.as_bytes());
}

/// Um `.html` com o nome dado (com espaço e acento) na pasta, e o caminho absoluto dele.
fn html_com_nome(pasta: &Path, nome: &str) -> (PathBuf, PathBuf) {
    let html = pasta.join(nome);
    fs::write(&html, b"<!DOCTYPE html>").unwrap();
    let absoluto = std::path::absolute(&html).unwrap();
    (html, absoluto)
}

#[test]
fn abrir_no_navegador_leva_um_argumento_so_em_cada_sistema() {
    let pasta = PastaDeTeste::nova();
    let (html, absoluto) = html_com_nome(&pasta.0, "casa é ótima, 2.html");
    for (sistema, programa) in [
        (SistemaDeAbrir::Windows, "explorer.exe"),
        (SistemaDeAbrir::MacOs, "open"),
        (SistemaDeAbrir::Linux, "xdg-open"),
    ] {
        let comandos: RefCell<Vec<ComandoDeAbrir>> = RefCell::new(Vec::new());
        let executor = |c: &ComandoDeAbrir| -> Result<(), String> {
            comandos.borrow_mut().push(ComandoDeAbrir {
                programa: c.programa.clone(),
                argumentos: c.argumentos.clone(),
            });
            Ok(())
        };
        assert_eq!(abrir_no_navegador(&html, sistema, &executor), Ok(()));
        let comandos = comandos.borrow();
        assert_eq!(comandos.len(), 1);
        assert_eq!(comandos[0].programa, programa);
        assert_eq!(
            comandos[0].argumentos,
            vec![absoluto.clone().into_os_string()]
        );
    }
}

#[test]
fn caminho_relativo_vira_absoluto_antes_do_comando() {
    // `Cargo.toml` existe na pasta do pacote, de onde o teste roda: o caminho relativo é lido dela.
    let absoluto = std::path::absolute("Cargo.toml").unwrap();
    let comandos: RefCell<Vec<ComandoDeAbrir>> = RefCell::new(Vec::new());
    let executor = |c: &ComandoDeAbrir| -> Result<(), String> {
        comandos.borrow_mut().push(ComandoDeAbrir {
            programa: c.programa.clone(),
            argumentos: c.argumentos.clone(),
        });
        Ok(())
    };
    assert_eq!(
        abrir_no_navegador(Path::new("Cargo.toml"), SistemaDeAbrir::Linux, &executor),
        Ok(())
    );
    assert_eq!(
        comandos.borrow()[0].argumentos,
        vec![absoluto.into_os_string()]
    );
}

#[test]
fn executor_que_falha_vira_a_mensagem_do_navegador() {
    let pasta = PastaDeTeste::nova();
    let (html, absoluto) = html_com_nome(&pasta.0, "casa.html");
    let ruim = |_: &ComandoDeAbrir| -> Result<(), String> { Err("sem leitor".to_owned()) };
    let erro = abrir_no_navegador(&html, SistemaDeAbrir::Linux, &ruim).unwrap_err();
    assert_eq!(
        erro,
        format!(
            "Não foi possível abrir o navegador. Abra o arquivo {} pela pasta.",
            absoluto.display()
        )
    );
}

#[test]
fn arquivo_ausente_nao_chama_o_executor() {
    let pasta = PastaDeTeste::nova();
    let html = pasta.0.join("sumiu.html");
    let absoluto = std::path::absolute(&html).unwrap();
    let chamou = Cell::new(false);
    let executor = |_: &ComandoDeAbrir| -> Result<(), String> {
        chamou.set(true);
        Ok(())
    };
    let erro = abrir_no_navegador(&html, SistemaDeAbrir::Linux, &executor).unwrap_err();
    assert!(!chamou.get(), "o executor não devia ser chamado");
    assert_eq!(
        erro,
        format!("O arquivo {} não está mais na pasta.", absoluto.display())
    );
}
