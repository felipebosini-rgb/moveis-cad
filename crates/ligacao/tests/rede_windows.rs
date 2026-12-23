//! Provas do envio pelo WinHTTP contra o servidor de mentira de `comum`. Só rodam no Windows
//! (no Linux o arquivo fica vazio). Nenhum teste aqui usa a internet.

#![cfg(windows)]

mod comum;

use std::io::{self, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use comum::{
    Digerido, Padrao, ServidorDeMentira, TAMANHO_DO_GRANDE, TAMANHO_DO_OK, corpo_do_ok,
    corpo_em_blocos, sha_do_leitor,
};
use ligacao::cofre_windows;
use ligacao::endereco::Servidor;
use ligacao::winhttp::{Cancelamento, Corpo, ErroDeRede, Metodo, Pedido, Prazos, enviar};

const MEGA: u64 = 1024 * 1024;

fn servidor_local(porta: u16) -> Servidor {
    Servidor::ler(&format!("127.0.0.1:{porta}")).expect("servidor local válido")
}

fn get<'a>(servidor: &'a Servidor, caminho: &'a str) -> Pedido<'a> {
    Pedido {
        metodo: Metodo::Get,
        servidor,
        caminho,
        cabecalhos: &[],
        corpo: None,
    }
}

/// Destino que falha na primeira escrita.
struct Falha;

impl Write for Falha {
    fn write(&mut self, _buf: &[u8]) -> io::Result<usize> {
        Err(io::Error::other("destino de teste recusou"))
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Leitor lento: uma leitura a cada 50 ms, no máximo 1 KB.
struct Lento {
    restante: u64,
}

impl io::Read for Lento {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        thread::sleep(Duration::from_millis(50));
        let n = (self.restante.min(buf.len() as u64).min(1024)) as usize;
        for b in &mut buf[..n] {
            *b = 0x55;
        }
        self.restante -= n as u64;
        Ok(n)
    }
}

/// Roda `pedido` numa thread, pede cancelamento após 300 ms e confere a pressa do retorno.
fn cancelado_rapido(porta: u16, caminho: &'static str) {
    let cancelamento = Cancelamento::default();
    let para_thread = cancelamento.clone();
    let handle = thread::spawn(move || {
        let srv = servidor_local(porta);
        let r = enviar(
            get(&srv, caminho),
            &mut io::sink(),
            1 << 40,
            &Prazos::default(),
            &para_thread,
        );
        (r, Instant::now())
    });
    thread::sleep(Duration::from_millis(300));
    let pedido_de_cancelar = Instant::now();
    cancelamento.cancelar();
    let (r, fim) = handle.join().expect("thread do envio");
    assert!(matches!(r, Err(ErroDeRede::Cancelado)), "{caminho}: {r:?}");
    assert!(
        fim.duration_since(pedido_de_cancelar) < Duration::from_secs(2),
        "{caminho}: cancelou devagar"
    );
}

#[test]
fn ok_traz_status_tamanho_e_conteudo() {
    let s = ServidorDeMentira::iniciar();
    let srv = servidor_local(s.porta());
    let mut destino = Vec::new();
    let r = enviar(
        get(&srv, "/ok"),
        &mut destino,
        MEGA,
        &Prazos::default(),
        &Cancelamento::default(),
    )
    .expect("envio");
    assert_eq!(r.status, 200);
    assert_eq!(r.tamanho_anunciado, Some(TAMANHO_DO_OK as u64));
    assert_eq!(r.recebidos, TAMANHO_DO_OK as u64);
    assert!(destino == corpo_do_ok(), "conteúdo diferente");
}

#[test]
fn redirecionamento_nao_e_seguido() {
    let s = ServidorDeMentira::iniciar();
    let srv = servidor_local(s.porta());
    let r = enviar(
        get(&srv, "/redireciona"),
        &mut io::sink(),
        MEGA,
        &Prazos::default(),
        &Cancelamento::default(),
    )
    .expect("envio");
    assert_eq!(r.status, 302);
    assert_eq!(s.pedidos_em_ok(), 0, "o redirecionamento foi seguido");
}

#[test]
fn post_de_50_mb_chega_com_o_mesmo_sha256() {
    const TAMANHO: u64 = 50 * MEGA;
    let s = ServidorDeMentira::iniciar();
    let srv = servidor_local(s.porta());
    let mut leitor = Padrao::novo(TAMANHO);
    let pedido = Pedido {
        metodo: Metodo::Post,
        servidor: &srv,
        caminho: "/recebe",
        cabecalhos: &[("Content-Type", "application/octet-stream")],
        corpo: Some(Corpo {
            tamanho: TAMANHO,
            leitor: &mut leitor,
        }),
    };
    let mut destino = Vec::new();
    let r = enviar(
        pedido,
        &mut destino,
        MEGA,
        &Prazos::default(),
        &Cancelamento::default(),
    )
    .expect("envio de 50 MB");
    assert_eq!(r.status, 200);
    let recebido = String::from_utf8(destino).expect("sha em texto");
    assert_eq!(recebido, sha_do_leitor(Padrao::novo(TAMANHO)));
}

#[test]
fn cancelar_pedido_lento_e_mudo_em_menos_de_2_s() {
    let s = ServidorDeMentira::iniciar();
    cancelado_rapido(s.porta(), "/lento");
    cancelado_rapido(s.porta(), "/mudo");
}

/// O defeito era intermitente (3 em 11 rodadas): repetir dez pedidos lentos ao mesmo tempo faz ele
/// aparecer se ainda existir.
#[test]
fn cancelar_resposta_lenta_dez_vezes_em_menos_de_2_s() {
    let s = ServidorDeMentira::iniciar();
    let porta = s.porta();
    let threads: Vec<_> = (0..10)
        .map(|_| thread::spawn(move || cancelado_rapido(porta, "/lento")))
        .collect();
    for handle in threads {
        handle.join().expect("cancelamento de resposta lenta");
    }
}

#[test]
fn cancelar_antes_de_comecar() {
    let s = ServidorDeMentira::iniciar();
    let srv = servidor_local(s.porta());
    let cancelamento = Cancelamento::default();
    cancelamento.cancelar();
    let r = enviar(
        get(&srv, "/ok"),
        &mut io::sink(),
        MEGA,
        &Prazos::default(),
        &cancelamento,
    );
    assert!(matches!(r, Err(ErroDeRede::Cancelado)), "{r:?}");
}

// Cobre o cancelamento **entre** escritas: o leitor lento entrega 1 KB a cada 50 ms, e o programa
// olha o cancelamento a cada volta. O caso com a escrita pendente, dentro do Windows, é o de
// `cancelar_com_escrita_pendente`.
#[test]
fn cancelar_no_meio_de_um_envio_lento() {
    const TAMANHO: u64 = 50 * MEGA;
    let s = ServidorDeMentira::iniciar();
    let porta = s.porta();
    let cancelamento = Cancelamento::default();
    let para_thread = cancelamento.clone();
    let handle = thread::spawn(move || {
        let srv = servidor_local(porta);
        let mut leitor = Lento { restante: TAMANHO };
        let pedido = Pedido {
            metodo: Metodo::Post,
            servidor: &srv,
            caminho: "/recebe",
            cabecalhos: &[],
            corpo: Some(Corpo {
                tamanho: TAMANHO,
                leitor: &mut leitor,
            }),
        };
        let r = enviar(
            pedido,
            &mut io::sink(),
            MEGA,
            &Prazos::default(),
            &para_thread,
        );
        (r, Instant::now())
    });
    thread::sleep(Duration::from_millis(300));
    let pedido_de_cancelar = Instant::now();
    cancelamento.cancelar();
    let (r, fim) = handle.join().expect("thread do envio");
    assert!(matches!(r, Err(ErroDeRede::Cancelado)), "{r:?}");
    assert!(fim.duration_since(pedido_de_cancelar) < Duration::from_secs(2));
}

/// Leitor que conta os bytes que o WinHTTP tirou dele. A conta fica num `Arc<AtomicU64>`, que a
/// thread do teste também lê enquanto o envio roda.
struct Contado {
    interno: Padrao,
    lidos: Arc<AtomicU64>,
}

impl io::Read for Contado {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.interno.read(buf)?;
        self.lidos.fetch_add(n as u64, Ordering::SeqCst);
        Ok(n)
    }
}

/// Pedido de `/nao-le` com corpo de 100 MB: o servidor lê só a cabeça, então a escrita fica pendente
/// dentro do Windows (a rede enche e nenhum aviso de escrita chega).
fn post_que_nao_e_lido<'a>(srv: &'a Servidor, leitor: &'a mut dyn Read) -> Pedido<'a> {
    Pedido {
        metodo: Metodo::Post,
        servidor: srv,
        caminho: "/nao-le",
        cabecalhos: &[],
        corpo: Some(Corpo {
            tamanho: 100 * MEGA,
            leitor,
        }),
    }
}

#[test]
fn cancelar_com_escrita_pendente() {
    let s = ServidorDeMentira::iniciar();
    let porta = s.porta();
    let lidos = Arc::new(AtomicU64::new(0));
    let para_thread_lidos = Arc::clone(&lidos);
    let cancelamento = Cancelamento::default();
    let para_thread = cancelamento.clone();
    let handle = thread::spawn(move || {
        let srv = servidor_local(porta);
        let mut leitor = Contado {
            interno: Padrao::novo(100 * MEGA),
            lidos: para_thread_lidos,
        };
        let r = enviar(
            post_que_nao_e_lido(&srv, &mut leitor),
            &mut io::sink(),
            MEGA,
            &Prazos::default(),
            &para_thread,
        );
        (r, Instant::now())
    });
    // Espera a escrita ficar presa: a conta tem de sair do zero e parar por 300 ms seguidos. Com
    // tempo fixo, um Windows lento falhava sem defeito nenhum. Teto de 10 s.
    let inicio_espera = Instant::now();
    let mut visto = 0u64;
    let mut parado_desde = Instant::now();
    loop {
        if handle.is_finished() {
            let (r, _) = handle.join().expect("thread do envio");
            panic!("o envio acabou antes de a escrita ficar presa: {r:?}");
        }
        let agora = lidos.load(Ordering::SeqCst);
        if agora != visto {
            visto = agora;
            parado_desde = Instant::now();
        }
        if visto > 0 && parado_desde.elapsed() >= Duration::from_millis(300) {
            break;
        }
        if inicio_espera.elapsed() >= Duration::from_secs(10) {
            cancelamento.cancelar();
            let (r, _) = handle.join().expect("thread do envio");
            let no_teto = lidos.load(Ordering::SeqCst);
            if no_teto == 0 {
                panic!("nada foi lido em 10 s: o envio não chegou a escrever (resultado: {r:?})");
            }
            panic!("a conta não parou em 10 s: {no_teto} bytes lidos (resultado: {r:?})");
        }
        thread::sleep(Duration::from_millis(20));
    }
    let pedido_de_cancelar = Instant::now();
    cancelamento.cancelar();
    let (r, fim) = handle.join().expect("thread do envio");
    assert!(matches!(r, Err(ErroDeRede::Cancelado)), "{r:?}");
    assert!(
        fim.duration_since(pedido_de_cancelar) < Duration::from_secs(2),
        "cancelou devagar"
    );
    let no_fim = lidos.load(Ordering::SeqCst);
    assert!(
        no_fim < 100 * MEGA,
        "o corpo inteiro saiu: o teste não prendeu a escrita ({no_fim} bytes)"
    );
}

#[test]
fn escrita_pendente_com_prazo_de_1_s_da_erro() {
    let s = ServidorDeMentira::iniciar();
    let srv = servidor_local(s.porta());
    let prazos = Prazos {
        conectar: Duration::from_secs(10),
        parado: Duration::from_secs(1),
    };
    let mut leitor = Padrao::novo(100 * MEGA);
    let inicio = Instant::now();
    let r = enviar(
        post_que_nao_e_lido(&srv, &mut leitor),
        &mut io::sink(),
        MEGA,
        &prazos,
        &Cancelamento::default(),
    );
    assert!(r.is_err(), "{r:?}");
    assert!(
        inicio.elapsed() < Duration::from_secs(10),
        "demorou {:?}",
        inicio.elapsed()
    );
    assert!(
        leitor.posicao < leitor.tamanho,
        "o corpo inteiro saiu: o teste não prendeu a escrita"
    );
}

#[test]
fn trinta_cancelamentos_seguidos_e_depois_um_ok() {
    let s = ServidorDeMentira::iniciar();
    let porta = s.porta();
    for indice in 0..30u64 {
        let cancelamento = Cancelamento::default();
        let para_thread = cancelamento.clone();
        let handle = thread::spawn(move || {
            let srv = servidor_local(porta);
            if indice % 2 == 0 {
                enviar(
                    get(&srv, "/lento"),
                    &mut io::sink(),
                    1 << 40,
                    &Prazos::default(),
                    &para_thread,
                )
            } else {
                let mut leitor = Padrao::novo(100 * MEGA);
                enviar(
                    post_que_nao_e_lido(&srv, &mut leitor),
                    &mut io::sink(),
                    1 << 40,
                    &Prazos::default(),
                    &para_thread,
                )
            }
        });
        // Espera de 0 a 100 ms, variando pelo índice.
        thread::sleep(Duration::from_millis((indice * 37) % 101));
        cancelamento.cancelar();
        let r = handle.join().expect("thread do envio");
        assert!(
            matches!(r, Err(ErroDeRede::Cancelado)),
            "pedido {indice}: {r:?}"
        );
    }
    let srv = servidor_local(porta);
    let mut destino = Vec::new();
    let r = enviar(
        get(&srv, "/ok"),
        &mut destino,
        MEGA,
        &Prazos::default(),
        &Cancelamento::default(),
    )
    .expect("envio depois dos cancelamentos");
    assert_eq!(r.status, 200);
    assert!(destino == corpo_do_ok(), "conteúdo diferente");
}

#[test]
fn servidor_mudo_da_tempo_com_prazo_de_1_s() {
    let s = ServidorDeMentira::iniciar();
    let srv = servidor_local(s.porta());
    let prazos = Prazos {
        conectar: Duration::from_secs(10),
        parado: Duration::from_secs(1),
    };
    let inicio = Instant::now();
    let r = enviar(
        get(&srv, "/mudo"),
        &mut io::sink(),
        MEGA,
        &prazos,
        &Cancelamento::default(),
    );
    assert!(matches!(r, Err(ErroDeRede::Tempo)), "{r:?}");
    assert!(inicio.elapsed() < Duration::from_secs(10));
}

#[test]
fn resposta_cortada_nao_e_ok() {
    let s = ServidorDeMentira::iniciar();
    let srv = servidor_local(s.porta());
    let r = enviar(
        get(&srv, "/cortado"),
        &mut io::sink(),
        MEGA,
        &Prazos::default(),
        &Cancelamento::default(),
    );
    // Depende de como o Windows avisa a queda: incompleta, ou sem conexão. O que não pode é Ok.
    assert!(
        matches!(
            r,
            Err(ErroDeRede::RespostaIncompleta) | Err(ErroDeRede::SemConexao)
        ),
        "{r:?}"
    );
}

#[test]
fn resposta_sem_content_length_chega_inteira() {
    let s = ServidorDeMentira::iniciar();
    let srv = servidor_local(s.porta());
    let mut destino = Vec::new();
    let r = enviar(
        get(&srv, "/sem-tamanho"),
        &mut destino,
        MEGA,
        &Prazos::default(),
        &Cancelamento::default(),
    )
    .expect("envio");
    assert_eq!(r.status, 200);
    assert_eq!(r.tamanho_anunciado, None);
    assert_eq!(r.recebidos, 5000);
    assert_eq!(destino.len(), 5000);
}

/// Resposta em blocos (`chunked`, sem `Content-Length`): chega inteira, com o conteúdo certo.
#[test]
fn resposta_em_blocos_chega_inteira() {
    let s = ServidorDeMentira::iniciar();
    let srv = servidor_local(s.porta());
    let mut destino = Vec::new();
    let r = enviar(
        get(&srv, "/em-blocos"),
        &mut destino,
        MEGA,
        &Prazos::default(),
        &Cancelamento::default(),
    )
    .expect("envio");
    assert_eq!(r.status, 200);
    assert_eq!(r.tamanho_anunciado, None);
    assert_eq!(r.recebidos, 200_000);
    assert!(destino == corpo_em_blocos(), "conteúdo diferente");
}

/// Resposta em blocos cortada: `enviar` tem de voltar logo. `Ok` ou `Err` valem; se vier `Ok`, o
/// que chegou tem de ser o primeiro bloco inteiro, porque quem chama confere o conteúdo.
#[test]
fn resposta_em_blocos_cortada_nao_trava() {
    let s = ServidorDeMentira::iniciar();
    let srv = servidor_local(s.porta());
    let mut destino = Vec::new();
    let inicio = Instant::now();
    let r = enviar(
        get(&srv, "/em-blocos-cortado"),
        &mut destino,
        MEGA,
        &Prazos::default(),
        &Cancelamento::default(),
    );
    let tempo = inicio.elapsed();
    eprintln!("/em-blocos-cortado: {r:?} em {tempo:?}");
    assert!(tempo < Duration::from_secs(10), "demorou {tempo:?}");
    if let Ok(x) = &r {
        assert_eq!(x.recebidos, 1000, "{x:?}");
        assert_eq!(x.tamanho_anunciado, None, "{x:?}");
        assert!(destino == corpo_do_ok()[..1000], "conteúdo diferente");
    }
}

/// Download de 50 MB: o corpo não fica na memória, só o sha256 conta.
#[test]
fn download_de_50_mb_chega_com_o_mesmo_sha256() {
    let s = ServidorDeMentira::iniciar();
    let srv = servidor_local(s.porta());
    let mut digerido = Digerido::novo();
    let r = enviar(
        get(&srv, "/grande"),
        &mut digerido,
        TAMANHO_DO_GRANDE + MEGA,
        &Prazos::default(),
        &Cancelamento::default(),
    )
    .expect("download de 50 MB");
    assert_eq!(r.status, 200);
    assert_eq!(r.tamanho_anunciado, Some(TAMANHO_DO_GRANDE));
    assert_eq!(r.recebidos, TAMANHO_DO_GRANDE);
    assert_eq!(
        digerido.sha_em_hex(),
        sha_do_leitor(Padrao::novo(TAMANHO_DO_GRANDE))
    );
}

#[test]
fn limite_de_resposta_e_respeitado() {
    let s = ServidorDeMentira::iniciar();
    let srv = servidor_local(s.porta());
    let r = enviar(
        get(&srv, "/ok"),
        &mut io::sink(),
        50_000,
        &Prazos::default(),
        &Cancelamento::default(),
    );
    assert!(matches!(r, Err(ErroDeRede::RespostaGrande)), "{r:?}");

    let r = enviar(
        get(&srv, "/sem-tamanho"),
        &mut io::sink(),
        4000,
        &Prazos::default(),
        &Cancelamento::default(),
    );
    assert!(matches!(r, Err(ErroDeRede::RespostaGrande)), "{r:?}");

    // No limite exato, passa.
    let r = enviar(
        get(&srv, "/ok"),
        &mut io::sink(),
        TAMANHO_DO_OK as u64,
        &Prazos::default(),
        &Cancelamento::default(),
    );
    assert!(r.is_ok(), "{r:?}");
}

#[test]
fn cabecalhos_do_programa_chegam_e_nada_extra_sai() {
    let s = ServidorDeMentira::iniciar();
    let srv = servidor_local(s.porta());
    let cabecalhos = [("X-Teste-Ligacao", "valor-1")];
    let pedido = Pedido {
        metodo: Metodo::Get,
        servidor: &srv,
        caminho: "/cabecalhos",
        cabecalhos: &cabecalhos,
        corpo: None,
    };
    let mut destino = Vec::new();
    enviar(
        pedido,
        &mut destino,
        MEGA,
        &Prazos::default(),
        &Cancelamento::default(),
    )
    .expect("envio");
    let texto = String::from_utf8(destino).expect("cabeça em texto");
    let minusculas = texto.to_ascii_lowercase();
    assert!(texto.contains(&format!(
        "User-Agent: AxiordosArq/{}",
        env!("CARGO_PKG_VERSION")
    )));
    assert!(texto.contains("X-Teste-Ligacao: valor-1"));
    assert!(
        !minusculas.contains("cookie:"),
        "cookie não enviado pelo programa"
    );
    assert!(
        !minusculas.contains("authorization:"),
        "autorização não enviada"
    );
}

#[test]
fn porta_fechada_da_sem_conexao() {
    // A porta usada é a local deste `TcpStream`: ninguém escuta nela, e nenhum teste paralelo a
    // ocupa, porque a conexão fica viva até o fim (os nomes com `_` mantêm as duas).
    let _ouvinte = TcpListener::bind("127.0.0.1:0").expect("porta livre");
    let _cliente =
        TcpStream::connect(_ouvinte.local_addr().expect("endereço")).expect("conexão de teste");
    let porta = _cliente.local_addr().expect("porta local").port();
    let srv = servidor_local(porta);
    let r = enviar(
        get(&srv, "/ok"),
        &mut io::sink(),
        MEGA,
        &Prazos::default(),
        &Cancelamento::default(),
    );
    assert!(matches!(r, Err(ErroDeRede::SemConexao)), "{r:?}");
}

#[test]
fn pedidos_invalidos_nao_saem() {
    let srv = servidor_local(9);
    let quebra = [("X-Teste", "a\r\nX-Extra: b")];
    let nome_ruim = [("X Teste", "a")];
    let acento = [("X-Teste", "ação")];
    let com_nul = [("X-Teste", "a\0b")];
    let nome_vazio = [("", "a")];
    let casos: Vec<Pedido<'_>> = vec![
        Pedido {
            metodo: Metodo::Get,
            servidor: &srv,
            caminho: "/ok",
            cabecalhos: &quebra,
            corpo: None,
        },
        Pedido {
            metodo: Metodo::Get,
            servidor: &srv,
            caminho: "/ok",
            cabecalhos: &nome_ruim,
            corpo: None,
        },
        Pedido {
            metodo: Metodo::Get,
            servidor: &srv,
            caminho: "ok",
            cabecalhos: &[],
            corpo: None,
        },
        Pedido {
            metodo: Metodo::Get,
            servidor: &srv,
            caminho: "/a b",
            cabecalhos: &[],
            corpo: None,
        },
        Pedido {
            metodo: Metodo::Get,
            servidor: &srv,
            caminho: "/ok",
            cabecalhos: &acento,
            corpo: None,
        },
        Pedido {
            metodo: Metodo::Get,
            servidor: &srv,
            caminho: "/ok",
            cabecalhos: &com_nul,
            corpo: None,
        },
        Pedido {
            metodo: Metodo::Get,
            servidor: &srv,
            caminho: "/ok",
            cabecalhos: &nome_vazio,
            corpo: None,
        },
    ];
    for pedido in casos {
        let r = enviar(
            pedido,
            &mut io::sink(),
            MEGA,
            &Prazos::default(),
            &Cancelamento::default(),
        );
        assert!(matches!(r, Err(ErroDeRede::PedidoInvalido)), "{r:?}");
    }

    let mut vazio = io::empty();
    let get_com_corpo = Pedido {
        metodo: Metodo::Get,
        servidor: &srv,
        caminho: "/ok",
        cabecalhos: &[],
        corpo: Some(Corpo {
            tamanho: 1,
            leitor: &mut vazio,
        }),
    };
    let r = enviar(
        get_com_corpo,
        &mut io::sink(),
        MEGA,
        &Prazos::default(),
        &Cancelamento::default(),
    );
    assert!(matches!(r, Err(ErroDeRede::PedidoInvalido)), "{r:?}");

    let mut vazio = io::empty();
    let grande = Pedido {
        metodo: Metodo::Post,
        servidor: &srv,
        caminho: "/recebe",
        cabecalhos: &[],
        corpo: Some(Corpo {
            tamanho: 400 * MEGA + 1,
            leitor: &mut vazio,
        }),
    };
    let r = enviar(
        grande,
        &mut io::sink(),
        MEGA,
        &Prazos::default(),
        &Cancelamento::default(),
    );
    assert!(matches!(r, Err(ErroDeRede::PedidoInvalido)), "{r:?}");
}

#[test]
fn leitor_que_acaba_antes_da_erro_de_corpo() {
    let s = ServidorDeMentira::iniciar();
    let srv = servidor_local(s.porta());
    let mut curto: &[u8] = &[1u8; 10];
    let pedido = Pedido {
        metodo: Metodo::Post,
        servidor: &srv,
        caminho: "/recebe",
        cabecalhos: &[],
        corpo: Some(Corpo {
            tamanho: 1000,
            leitor: &mut curto,
        }),
    };
    let r = enviar(
        pedido,
        &mut io::sink(),
        MEGA,
        &Prazos::default(),
        &Cancelamento::default(),
    );
    assert!(matches!(r, Err(ErroDeRede::Corpo(_))), "{r:?}");
}

#[test]
fn destino_que_falha_da_erro_de_destino() {
    let s = ServidorDeMentira::iniciar();
    let srv = servidor_local(s.porta());
    let r = enviar(
        get(&srv, "/ok"),
        &mut Falha,
        MEGA,
        &Prazos::default(),
        &Cancelamento::default(),
    );
    assert!(matches!(r, Err(ErroDeRede::Destino(_))), "{r:?}");
}

#[test]
fn vinte_pedidos_seguidos_e_quatro_ao_mesmo_tempo() {
    let s = ServidorDeMentira::iniciar();
    let porta = s.porta();
    for _ in 0..20 {
        let srv = servidor_local(porta);
        let mut destino = Vec::new();
        let r = enviar(
            get(&srv, "/ok"),
            &mut destino,
            MEGA,
            &Prazos::default(),
            &Cancelamento::default(),
        )
        .expect("envio em sequência");
        assert_eq!(r.status, 200);
        assert!(destino == corpo_do_ok());
    }
    let threads: Vec<_> = (0..4)
        .map(|_| {
            thread::spawn(move || {
                let srv = servidor_local(porta);
                for _ in 0..5 {
                    let mut destino = Vec::new();
                    let r = enviar(
                        get(&srv, "/ok"),
                        &mut destino,
                        MEGA,
                        &Prazos::default(),
                        &Cancelamento::default(),
                    )
                    .expect("envio em paralelo");
                    assert_eq!(r.status, 200);
                    assert!(destino == corpo_do_ok());
                }
            })
        })
        .collect();
    for t in threads {
        t.join().expect("thread do teste");
    }
}

#[test]
fn recusa_com_corpo_grande_termina_rapido() {
    const TAMANHO: u64 = 5 * MEGA;
    let s = ServidorDeMentira::iniciar();
    let srv = servidor_local(s.porta());
    let mut leitor = Padrao::novo(TAMANHO);
    let pedido = Pedido {
        metodo: Metodo::Post,
        servidor: &srv,
        caminho: "/recusa",
        cabecalhos: &[],
        corpo: Some(Corpo {
            tamanho: TAMANHO,
            leitor: &mut leitor,
        }),
    };
    let inicio = Instant::now();
    let r = enviar(
        pedido,
        &mut io::sink(),
        MEGA,
        &Prazos::default(),
        &Cancelamento::default(),
    );
    let tempo = inicio.elapsed();
    // Observação para o próximo PR: o Windows pode devolver o 413 ou só um erro.
    println!("/recusa com corpo de 5 MB: {r:?} em {tempo:?}");
    assert!(tempo < Duration::from_secs(10), "demorou {tempo:?}");
    if let Ok(resposta) = r {
        assert_eq!(resposta.status, 413);
    }
}

#[test]
fn cabecalho_que_o_windows_controla_nao_sai() {
    let srv = servidor_local(9);
    for nome in [
        "Host",
        "content-length",
        "TRANSFER-ENCODING",
        "Cookie",
        "connection",
        "Proxy-Authorization",
    ] {
        let cabecalhos = [(nome, "x")];
        let pedido = Pedido {
            metodo: Metodo::Get,
            servidor: &srv,
            caminho: "/ok",
            cabecalhos: &cabecalhos,
            corpo: None,
        };
        let r = enviar(
            pedido,
            &mut io::sink(),
            MEGA,
            &Prazos::default(),
            &Cancelamento::default(),
        );
        assert!(
            matches!(r, Err(ErroDeRede::PedidoInvalido)),
            "{nome}: {r:?}"
        );
    }
}

#[test]
fn post_sem_corpo_chega_com_sha_do_vazio() {
    let s = ServidorDeMentira::iniciar();
    let srv = servidor_local(s.porta());
    let pedido = Pedido {
        metodo: Metodo::Post,
        servidor: &srv,
        caminho: "/recebe",
        cabecalhos: &[],
        corpo: None,
    };
    let mut destino = Vec::new();
    let r = enviar(
        pedido,
        &mut destino,
        MEGA,
        &Prazos::default(),
        &Cancelamento::default(),
    )
    .expect("envio sem corpo");
    assert_eq!(r.status, 200);
    let recebido = String::from_utf8(destino).expect("sha em texto");
    assert_eq!(recebido, sha_do_leitor(io::empty()));
}

/// Pede senha ao servidor, que responde 401 com Negotiate e NTLM. O Windows não pode refazer o
/// pedido nem mandar credencial sozinho. Cookie não é observável aqui, porque cada `enviar` abre
/// uma sessão nova.
#[test]
fn pede_senha_nao_gera_autenticacao_automatica() {
    let s = ServidorDeMentira::iniciar();
    let srv = servidor_local(s.porta());
    let r = enviar(
        get(&srv, "/pede-senha"),
        &mut io::sink(),
        MEGA,
        &Prazos::default(),
        &Cancelamento::default(),
    );
    assert!(matches!(&r, Ok(x) if x.status == 401), "{r:?}");
    assert_eq!(s.pedidos_em_pede_senha(), 1, "o Windows refez o pedido");
    assert!(!s.mandou_autorizacao(), "o Windows mandou Authorization");
}

#[test]
fn cofre_ida_e_volta_e_adulteracao() {
    let amostras: Vec<Vec<u8>> = vec![
        Vec::new(),
        b"0123456789abcdefghijklmnopqrstuvwxyz0123456".to_vec(),
        vec![7u8; 10 * 1024],
    ];
    for dados in amostras {
        let cifrado = cofre_windows::cifrar(&dados).expect("cifra");
        let aberto = cofre_windows::decifrar(&cifrado).expect("decifra");
        assert_eq!(aberto, dados);
        if !dados.is_empty() {
            assert!(
                !cifrado.windows(dados.len()).any(|w| w == dados.as_slice()),
                "o cifrado contém o original"
            );
            let mut adulterado = cifrado.clone();
            let meio = adulterado.len() / 2;
            adulterado[meio] ^= 0x01;
            assert!(cofre_windows::decifrar(&adulterado).is_err());
        }
    }
}
