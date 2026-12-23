//! Cliente HTTPS pelo WinHTTP, o cliente de internet do Windows. Só compila no Windows.
//!
//! Garantias: o certificado é conferido pelo Windows (nenhum erro de certificado é aceito): validade,
//! nome e autoridade. A consulta de revogação não é ligada por padrão; ligá-la é decisão do próximo
//! PR. O redirecionamento não é seguido, cookies e autenticação automática ficam desligados, e um
//! pedido pode ser cancelado em poucas centenas de milissegundos.
//!
//! Por dentro o pedido é assíncrono (`WINHTTP_FLAG_ASYNC`): o Windows avisa cada etapa por um
//! retorno de chamada, que só empilha o aviso. Por fora [`enviar`] é bloqueante: quem a chama (uma
//! thread de trabalho, nunca a da tela) espera os avisos em pequenos intervalos e olha, a cada
//! 50 ms, se pediram para cancelar. Só essa thread abre e fecha identificadores.
//!
//! Nada aqui registra cabeçalho, corpo nem endereço completo: os erros guardam só o motivo.

#![allow(unsafe_code)]

use std::cell::UnsafeCell;
use std::collections::VecDeque;
use std::ffi::c_void;
use std::fmt;
use std::io::{self, Read, Write};
use std::mem;
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{ERROR_IO_PENDING, GetLastError};
use windows_sys::Win32::Networking::WinHttp::{
    ERROR_WINHTTP_CANNOT_CONNECT, ERROR_WINHTTP_CONNECTION_ERROR, ERROR_WINHTTP_HEADER_NOT_FOUND,
    ERROR_WINHTTP_NAME_NOT_RESOLVED, ERROR_WINHTTP_SECURE_FAILURE, ERROR_WINHTTP_TIMEOUT,
    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_ACCESS_TYPE_NO_PROXY, WINHTTP_ADDREQ_FLAG_ADD,
    WINHTTP_ADDREQ_FLAG_REPLACE, WINHTTP_ASYNC_RESULT, WINHTTP_CALLBACK_FLAG_SECURE_FAILURE,
    WINHTTP_CALLBACK_STATUS_DATA_AVAILABLE, WINHTTP_CALLBACK_STATUS_HANDLE_CLOSING,
    WINHTTP_CALLBACK_STATUS_HANDLE_CREATED, WINHTTP_CALLBACK_STATUS_HEADERS_AVAILABLE,
    WINHTTP_CALLBACK_STATUS_READ_COMPLETE, WINHTTP_CALLBACK_STATUS_REQUEST_ERROR,
    WINHTTP_CALLBACK_STATUS_SECURE_FAILURE, WINHTTP_CALLBACK_STATUS_SENDREQUEST_COMPLETE,
    WINHTTP_CALLBACK_STATUS_WRITE_COMPLETE, WINHTTP_DISABLE_AUTHENTICATION,
    WINHTTP_DISABLE_COOKIES, WINHTTP_DISABLE_REDIRECTS, WINHTTP_FLAG_ASYNC, WINHTTP_FLAG_SECURE,
    WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2, WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_3,
    WINHTTP_OPTION_CONTEXT_VALUE, WINHTTP_OPTION_DISABLE_FEATURE,
    WINHTTP_OPTION_RECEIVE_RESPONSE_TIMEOUT, WINHTTP_OPTION_REDIRECT_POLICY,
    WINHTTP_OPTION_REDIRECT_POLICY_NEVER, WINHTTP_OPTION_SECURE_PROTOCOLS,
    WINHTTP_QUERY_CONTENT_LENGTH, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
    WINHTTP_STATUS_CALLBACK, WinHttpAddRequestHeaders, WinHttpCloseHandle, WinHttpConnect,
    WinHttpOpen, WinHttpOpenRequest, WinHttpQueryDataAvailable, WinHttpQueryHeaders,
    WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetOption,
    WinHttpSetStatusCallback, WinHttpSetTimeouts, WinHttpWriteData,
};

use crate::endereco::Servidor;
use crate::protocolo::MAXIMO_DO_ARQUIVO;

/// Tamanho da área de troca com o Windows, em bytes (64 KB).
const TAMANHO_DA_AREA: usize = 64 * 1024;
/// Intervalo em que a espera olha se pediram para cancelar.
const INTERVALO: Duration = Duration::from_millis(50);
/// Folga acima do prazo de resposta: o Windows costuma avisar antes; é a rede de segurança.
const FOLGA: Duration = Duration::from_secs(5);
/// Avisos pedidos ao WinHTTP. O `windows-sys` não traz `WINHTTP_CALLBACK_FLAG_ALL_COMPLETIONS`
/// nem `..._HANDLES`, então a máscara é composta aqui com as mesmas constantes de estado.
const AVISOS: u32 = WINHTTP_CALLBACK_STATUS_SENDREQUEST_COMPLETE
    | WINHTTP_CALLBACK_STATUS_HEADERS_AVAILABLE
    | WINHTTP_CALLBACK_STATUS_DATA_AVAILABLE
    | WINHTTP_CALLBACK_STATUS_READ_COMPLETE
    | WINHTTP_CALLBACK_STATUS_WRITE_COMPLETE
    | WINHTTP_CALLBACK_STATUS_REQUEST_ERROR
    | WINHTTP_CALLBACK_STATUS_HANDLE_CREATED
    | WINHTTP_CALLBACK_STATUS_HANDLE_CLOSING
    | WINHTTP_CALLBACK_FLAG_SECURE_FAILURE;

/// Cabeçalhos que o Windows põe ou controla sozinho. O programa não manda nenhum deles.
const CABECALHOS_RESERVADOS: [&str; 6] = [
    "Host",
    "Content-Length",
    "Transfer-Encoding",
    "Cookie",
    "Connection",
    "Proxy-Authorization",
];

/// Conta de canais vivos, só nos testes: confere que nenhum fica preso depois do envio.
#[cfg(test)]
static CANAIS_VIVOS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Pedido de cancelamento, compartilhado entre quem chama e a rede. Clonável.
#[derive(Clone, Debug, Default)]
pub struct Cancelamento(Arc<AtomicBool>);

impl Cancelamento {
    /// Pede para parar. O efeito chega em até 50 ms.
    pub fn cancelar(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    /// `true` depois de [`Cancelamento::cancelar`].
    pub fn cancelado(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

/// Prazos de rede: para conectar e para o servidor parar de responder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Prazos {
    pub conectar: Duration,
    pub parado: Duration,
}

impl Default for Prazos {
    fn default() -> Self {
        Prazos {
            conectar: Duration::from_secs(10),
            parado: Duration::from_secs(30),
        }
    }
}

/// Método do pedido. Só estes dois.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Metodo {
    Get,
    Post,
}

/// Corpo do pedido: o tamanho anunciado e de onde ler. Nunca se manda mais que `tamanho`.
pub struct Corpo<'a> {
    pub tamanho: u64,
    pub leitor: &'a mut dyn Read,
}

/// O que se pede ao servidor.
pub struct Pedido<'a> {
    pub metodo: Metodo,
    /// Do `endereco.rs`: `https`, ou `http` só para `127.0.0.1`.
    pub servidor: &'a Servidor,
    /// Caminho completo, começando por `/`.
    pub caminho: &'a str,
    pub cabecalhos: &'a [(&'a str, &'a str)],
    pub corpo: Option<Corpo<'a>>,
}

/// O que o servidor respondeu. Qualquer status HTTP chega aqui como `Ok`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resposta {
    pub status: u16,
    /// `Content-Length` anunciado, se o servidor mandou um. Com `None`, `Ok` não prova que o corpo
    /// veio inteiro: quem chama confere o conteúdo (JSON completo ou sha256).
    pub tamanho_anunciado: Option<u64>,
    /// Bytes gravados no destino.
    pub recebidos: u64,
}

/// Por que o pedido não terminou bem. Nenhum caso guarda cabeçalho, corpo ou endereço completo.
#[derive(Debug)]
pub enum ErroDeRede {
    /// O pedido não passou na conferência antes de sair (caminho, cabeçalho, corpo ou método).
    PedidoInvalido,
    /// Pediram para cancelar.
    Cancelado,
    /// Um prazo estourou.
    Tempo,
    /// Não foi possível conectar, nem resolver o nome.
    SemConexao,
    /// O Windows recusou o certificado do servidor. `motivo` é o código dele (0 se não disse).
    Certificado { motivo: u32 },
    /// A resposta é maior que o limite pedido.
    RespostaGrande,
    /// A resposta chegou menor que o anunciado, ou com um cabeçalho ilegível.
    RespostaIncompleta,
    /// Não foi possível ler o corpo a enviar.
    Corpo(io::Error),
    /// Não foi possível gravar a resposta no destino.
    Destino(io::Error),
    /// Falha do Windows numa etapa. `codigo` é o código do Windows.
    Sistema { etapa: &'static str, codigo: u32 },
}

impl fmt::Display for ErroDeRede {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroDeRede::PedidoInvalido => f.write_str("O pedido não está no formato permitido."),
            ErroDeRede::Cancelado => f.write_str("O envio foi cancelado."),
            ErroDeRede::Tempo => f.write_str("A conexão demorou demais."),
            ErroDeRede::SemConexao => f.write_str("Não foi possível conectar ao servidor."),
            ErroDeRede::Certificado { motivo } => write!(
                f,
                "O certificado do servidor não foi aceito (motivo {motivo})."
            ),
            ErroDeRede::RespostaGrande => f.write_str("A resposta do servidor é grande demais."),
            ErroDeRede::RespostaIncompleta => {
                f.write_str("A resposta do servidor chegou incompleta.")
            }
            ErroDeRede::Corpo(e) => write!(f, "Não foi possível ler o conteúdo a enviar: {e}"),
            ErroDeRede::Destino(e) => write!(f, "Não foi possível gravar a resposta: {e}"),
            ErroDeRede::Sistema { etapa, codigo } => {
                write!(f, "Falha do Windows na etapa {etapa} (código {codigo}).")
            }
        }
    }
}

impl std::error::Error for ErroDeRede {}

/// Envia o pedido e grava a resposta em `destino`. Bloqueia até terminar ou cancelar.
/// Rode fora da thread da tela.
pub fn enviar(
    pedido: Pedido<'_>,
    destino: &mut dyn Write,
    maximo: u64,
    prazos: &Prazos,
    cancelamento: &Cancelamento,
) -> Result<Resposta, ErroDeRede> {
    conferir(&pedido)?;
    if cancelamento.cancelado() {
        return Err(ErroDeRede::Cancelado);
    }

    let Pedido {
        metodo,
        servidor,
        caminho,
        cabecalhos,
        corpo,
    } = pedido;
    let mut corpo = corpo;
    let neste = servidor.neste_computador();
    let limite_envio = prazos.conectar * 2 + prazos.parado;
    let limite_rede = prazos.parado + FOLGA;
    // A área e os avisos moram no `Canal`; o Windows guarda uma referência extra até o último aviso.
    let canal = Arc::new(Canal::novo());

    // Ordem das variáveis: o Drop fecha pedido, depois conexão, depois sessão.
    let agente = texto_wide(&format!("AxiordosArq/{}", env!("CARGO_PKG_VERSION")));
    let acesso = if neste {
        WINHTTP_ACCESS_TYPE_NO_PROXY
    } else {
        WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY
    };
    // SAFETY: `agente` é UTF-16 com NUL e vive até o fim da chamada; proxy nulo significa que
    // não há proxy nomeado. `WINHTTP_FLAG_ASYNC` faz as operações do pedido avisarem pelo retorno
    // de chamada.
    let sessao = Identificador::abrir("abrir sessão", unsafe {
        WinHttpOpen(
            agente.as_ptr(),
            acesso,
            ptr::null(),
            ptr::null(),
            WINHTTP_FLAG_ASYNC,
        )
    })?;
    let tls = WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2 | WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_3;
    if definir_u32(&sessao, WINHTTP_OPTION_SECURE_PROTOCOLS, tls, "protocolo").is_err() {
        // Windows antigo: só TLS 1.2. Se nem isso aceitar, o erro sobe.
        definir_u32(
            &sessao,
            WINHTTP_OPTION_SECURE_PROTOCOLS,
            WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2,
            "protocolo",
        )?;
    }
    let conectar_ms = i32::try_from(ms_do_prazo(prazos.conectar)).unwrap_or(i32::MAX);
    let parado_ms = i32::try_from(ms_do_prazo(prazos.parado)).unwrap_or(i32::MAX);
    // SAFETY: `sessao` é identificador vivo; os quatro valores são milissegundos (inteiros).
    let ok =
        unsafe { WinHttpSetTimeouts(sessao.0, conectar_ms, conectar_ms, parado_ms, parado_ms) };
    if ok == 0 {
        return Err(ultimo_erro("prazos"));
    }
    definir_u32(
        &sessao,
        WINHTTP_OPTION_RECEIVE_RESPONSE_TIMEOUT,
        ms_do_prazo(prazos.parado),
        "prazos",
    )?;

    let nome = texto_wide(servidor.nome());
    // SAFETY: `sessao` é vivo; `nome` é UTF-16 com NUL e vive até o fim da chamada.
    let conexao = Identificador::abrir("conectar", unsafe {
        WinHttpConnect(sessao.0, nome.as_ptr(), servidor.porta(), 0)
    })?;

    let verbo = texto_wide(match metodo {
        Metodo::Get => "GET",
        Metodo::Post => "POST",
    });
    let objeto = texto_wide(caminho);
    let sinalizadores = if neste { 0 } else { WINHTTP_FLAG_SECURE };
    // SAFETY: `conexao` é vivo; verbo e objeto são UTF-16 com NUL que vivem na chamada; os
    // ponteiros nulos (versão, referência, tipos aceitos) são opcionais na API.
    let requisicao = Identificador::abrir("abrir pedido", unsafe {
        WinHttpOpenRequest(
            conexao.0,
            verbo.as_ptr(),
            objeto.as_ptr(),
            ptr::null(),
            ptr::null(),
            ptr::null(),
            sinalizadores,
        )
    })?;
    definir_u32(
        &requisicao,
        WINHTTP_OPTION_REDIRECT_POLICY,
        WINHTTP_OPTION_REDIRECT_POLICY_NEVER,
        "redirecionamento",
    )?;
    definir_u32(
        &requisicao,
        WINHTTP_OPTION_DISABLE_FEATURE,
        WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_AUTHENTICATION | WINHTTP_DISABLE_REDIRECTS,
        "recursos",
    )?;

    // SAFETY: `requisicao` é vivo e `aviso` tem exatamente a assinatura do retorno de chamada.
    let anterior = unsafe { WinHttpSetStatusCallback(requisicao.0, Some(aviso), AVISOS, 0) };
    // Falha volta INVALID_STATUS_CALLBACK (-1), que não cabe num `Option<fn>`: compara-se o bit.
    // SAFETY: `Option<fn>` tem o mesmo tamanho de `usize`; o valor só é comparado, nunca chamado.
    let bruto: usize = unsafe { mem::transmute::<WINHTTP_STATUS_CALLBACK, usize>(anterior) };
    if bruto == usize::MAX {
        return Err(ultimo_erro("aviso"));
    }
    // A referência extra sai no HANDLE_CLOSING. Se o contexto não ligar, ela volta aqui.
    let contexto = Arc::into_raw(Arc::clone(&canal)) as usize;
    if let Err(erro) = definir_contexto(&requisicao, contexto) {
        // SAFETY: `contexto` veio de `Arc::into_raw` logo acima e o Windows nunca o recebeu.
        drop(unsafe { Arc::from_raw(contexto as *const Canal) });
        return Err(erro);
    }

    for (nome, valor) in cabecalhos {
        let linha: Vec<u16> = format!("{nome}: {valor}\r\n").encode_utf16().collect();
        // SAFETY: `linha` vive na chamada e o WinHTTP copia o texto antes de voltar; a conta é
        // em caracteres, sem o NUL final.
        let ok = unsafe {
            WinHttpAddRequestHeaders(
                requisicao.0,
                linha.as_ptr(),
                linha.len() as u32,
                WINHTTP_ADDREQ_FLAG_ADD | WINHTTP_ADDREQ_FLAG_REPLACE,
            )
        };
        if ok == 0 {
            return Err(ultimo_erro("cabeçalho"));
        }
    }

    let total = u32::try_from(corpo.as_ref().map_or(0, |c| c.tamanho))
        .map_err(|_| ErroDeRede::PedidoInvalido)?;
    // SAFETY: `requisicao` é vivo; o corpo não vai aqui (vai por WinHttpWriteData), e o contexto
    // é o mesmo que o identificador já tem.
    let ok = unsafe {
        WinHttpSendRequest(
            requisicao.0,
            ptr::null(),
            0,
            ptr::null(),
            0,
            total,
            contexto,
        )
    };
    pendente_ou_erro(ok, "enviar")?;
    esperar_aviso(&canal, "enviar", limite_envio, cancelamento, |a| {
        matches!(a, Aviso::Enviado)
    })?;

    if let Some(c) = corpo.as_mut() {
        enviar_corpo(&canal, &requisicao, c, cancelamento, limite_rede)?;
    }

    // SAFETY: `requisicao` é vivo; a resposta chega pelo aviso de cabeçalhos prontos.
    let ok = unsafe { WinHttpReceiveResponse(requisicao.0, ptr::null_mut()) };
    pendente_ou_erro(ok, "resposta")?;
    esperar_aviso(&canal, "resposta", limite_rede, cancelamento, |a| {
        matches!(a, Aviso::CabecalhosProntos)
    })?;

    let status = consulta_status(&requisicao)?;
    let anunciado = consulta_tamanho(&requisicao)?;
    if anunciado.is_some_and(|n| n > maximo) {
        return Err(ErroDeRede::RespostaGrande);
    }

    let mut recebidos: u64 = 0;
    loop {
        // Pergunta quanto já chegou e pede só isso. Sem a pergunta, `WinHttpReadData` com a área
        // cheia (64 KB) podia rodar na própria chamada e só voltar quando a área enchesse: com
        // 1 KB a cada 100 ms, eram 6,4 s sem olhar o cancelamento (medido no Wine; no Windows não
        // foi medido). Pedindo só o disponível, a leitura não tem o que esperar.
        // SAFETY: `requisicao` é vivo e nenhuma operação está pendente nele. Ponteiro nulo: em modo
        // assíncrono a contagem vem no aviso DATA_AVAILABLE.
        let ok = unsafe { WinHttpQueryDataAvailable(requisicao.0, ptr::null_mut()) };
        pendente_ou_erro(ok, "leitura")?;
        let disponivel = match esperar_aviso(&canal, "leitura", limite_rede, cancelamento, |a| {
            matches!(a, Aviso::Disponivel(_))
        })? {
            Aviso::Disponivel(n) => n as usize,
            _ => {
                return Err(ErroDeRede::Sistema {
                    etapa: "leitura",
                    codigo: 0,
                });
            }
        };
        if disponivel == 0 {
            break;
        }
        let pedido = disponivel.min(TAMANHO_DA_AREA);
        // SAFETY: a área vive no `canal`, que este escopo mantém, e nenhuma operação está pendente
        // nela (o aviso anterior já chegou). A contagem é nula: em modo assíncrono o número lido
        // chega no aviso READ_COMPLETE, e o único endereço que o Windows guarda é a área, que
        // vive até o HANDLE_CLOSING.
        let ok = unsafe {
            WinHttpReadData(
                requisicao.0,
                canal.area().cast(),
                pedido as u32,
                ptr::null_mut(),
            )
        };
        pendente_ou_erro(ok, "leitura")?;
        let n = match esperar_aviso(&canal, "leitura", limite_rede, cancelamento, |a| {
            matches!(a, Aviso::Lido(_))
        })? {
            Aviso::Lido(n) => n as usize,
            _ => {
                return Err(ErroDeRede::Sistema {
                    etapa: "leitura",
                    codigo: 0,
                });
            }
        };
        if n == 0 {
            break;
        }
        if n > pedido {
            return Err(ErroDeRede::Sistema {
                etapa: "leitura",
                codigo: 0,
            });
        }
        recebidos += n as u64;
        if recebidos > maximo {
            return Err(ErroDeRede::RespostaGrande);
        }
        // SAFETY: o aviso READ_COMPLETE chegou com `n` bytes (`n <= pedido <= TAMANHO_DA_AREA`),
        // então o Windows não escreve mais nesses bytes; só esta thread lê a área, e a leitura é
        // feita antes da próxima operação.
        let trecho = unsafe { std::slice::from_raw_parts(canal.area(), n) };
        destino.write_all(trecho).map_err(ErroDeRede::Destino)?;
    }
    if anunciado.is_some_and(|a| a != recebidos) {
        return Err(ErroDeRede::RespostaIncompleta);
    }

    Ok(Resposta {
        status,
        tamanho_anunciado: anunciado,
        recebidos,
    })
}

/// Confere o pedido antes de abrir qualquer coisa: caminho, cabeçalhos, corpo e método.
fn conferir(pedido: &Pedido<'_>) -> Result<(), ErroDeRede> {
    let caminho = pedido.caminho.as_bytes();
    if caminho.first() != Some(&b'/') || !caminho.iter().all(|c| (0x21..=0x7e).contains(c)) {
        return Err(ErroDeRede::PedidoInvalido);
    }
    for (nome, valor) in pedido.cabecalhos {
        if nome.is_empty() || !nome.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-') {
            return Err(ErroDeRede::PedidoInvalido);
        }
        // Valor com quebra de linha ou outro controle permitiria injetar outro cabeçalho.
        if !valor.bytes().all(|c| (0x20..=0x7e).contains(&c)) {
            return Err(ErroDeRede::PedidoInvalido);
        }
        if CABECALHOS_RESERVADOS
            .iter()
            .any(|reservado| reservado.eq_ignore_ascii_case(nome))
        {
            return Err(ErroDeRede::PedidoInvalido);
        }
    }
    match (&pedido.metodo, &pedido.corpo) {
        (Metodo::Get, Some(_)) => Err(ErroDeRede::PedidoInvalido),
        (_, Some(c)) if c.tamanho > MAXIMO_DO_ARQUIVO => Err(ErroDeRede::PedidoInvalido),
        _ => Ok(()),
    }
}

/// Lê do leitor para a área e manda ao Windows, pedaço por pedaço, até `tamanho` bytes.
fn enviar_corpo(
    canal: &Canal,
    requisicao: &Identificador,
    corpo: &mut Corpo<'_>,
    cancelamento: &Cancelamento,
    limite: Duration,
) -> Result<(), ErroDeRede> {
    let mut enviado: u64 = 0;
    while enviado < corpo.tamanho {
        let n = usize::try_from((corpo.tamanho - enviado).min(TAMANHO_DA_AREA as u64))
            .unwrap_or(TAMANHO_DA_AREA);
        let mut preenchido = 0usize;
        while preenchido < n {
            if cancelamento.cancelado() {
                return Err(ErroDeRede::Cancelado);
            }
            // SAFETY: a operação anterior já terminou (o Windows não usa mais a área), e só esta
            // thread a toca; o slice cobre a área inteira e fica só neste bloco.
            let area = unsafe { std::slice::from_raw_parts_mut(canal.area(), TAMANHO_DA_AREA) };
            let lidos = match corpo.leitor.read(&mut area[preenchido..n]) {
                Ok(k) => k,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(ErroDeRede::Corpo(e)),
            };
            if lidos == 0 {
                return Err(ErroDeRede::Corpo(io::Error::from(
                    io::ErrorKind::UnexpectedEof,
                )));
            }
            preenchido += lidos;
        }

        let mut escrito = 0usize;
        while escrito < n {
            if cancelamento.cancelado() {
                return Err(ErroDeRede::Cancelado);
            }
            // O ponteiro é só para o Windows; o pedaço restante começa em `escrito`.
            let ponteiro = canal.area().wrapping_add(escrito);
            // SAFETY: os `n - escrito` bytes a partir de `ponteiro` estão na área e vivem até o
            // aviso WRITE_COMPLETE, que esperamos logo abaixo. A contagem é nula: em modo assíncrono
            // o número gravado chega no próprio aviso, e o único endereço que o Windows guarda é a
            // área, que vive até o HANDLE_CLOSING.
            let ok = unsafe {
                WinHttpWriteData(
                    requisicao.0,
                    ponteiro.cast(),
                    (n - escrito) as u32,
                    ptr::null_mut(),
                )
            };
            pendente_ou_erro(ok, "corpo")?;
            let w = match esperar_aviso(canal, "corpo", limite, cancelamento, |a| {
                matches!(a, Aviso::Escrito(_))
            })? {
                Aviso::Escrito(w) => w as usize,
                _ => {
                    return Err(ErroDeRede::Sistema {
                        etapa: "corpo",
                        codigo: 0,
                    });
                }
            };
            if w == 0 || w > n - escrito {
                return Err(ErroDeRede::Sistema {
                    etapa: "corpo",
                    codigo: 0,
                });
            }
            escrito += w;
        }
        enviado += n as u64;
    }
    Ok(())
}

/// Status HTTP, como número.
fn consulta_status(requisicao: &Identificador) -> Result<u16, ErroDeRede> {
    let mut status: u32 = 0;
    let mut tamanho = mem::size_of::<u32>() as u32;
    // SAFETY: `status` é um u32 que vive na chamada, e `tamanho` diz o tamanho dele em bytes.
    let ok = unsafe {
        WinHttpQueryHeaders(
            requisicao.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            ptr::null(),
            (&mut status as *mut u32).cast(),
            &mut tamanho,
            ptr::null_mut(),
        )
    };
    if ok == 0 {
        return Err(ultimo_erro("status"));
    }
    u16::try_from(status).map_err(|_| ErroDeRede::RespostaIncompleta)
}

/// `Content-Length` como texto, convertido para número. Sem o cabeçalho, `None`.
fn consulta_tamanho(requisicao: &Identificador) -> Result<Option<u64>, ErroDeRede> {
    let mut texto = [0u16; 32];
    let mut bytes = (texto.len() * 2) as u32;
    // SAFETY: `texto` vive na chamada, e `bytes` diz o tamanho dele em bytes.
    let ok = unsafe {
        WinHttpQueryHeaders(
            requisicao.0,
            WINHTTP_QUERY_CONTENT_LENGTH,
            ptr::null(),
            texto.as_mut_ptr().cast(),
            &mut bytes,
            ptr::null_mut(),
        )
    };
    if ok == 0 {
        // SAFETY: GetLastError só lê o código da falha acabada de acontecer nesta thread.
        let codigo = unsafe { GetLastError() };
        return if codigo == ERROR_WINHTTP_HEADER_NOT_FOUND {
            Ok(None)
        } else {
            Err(ErroDeRede::RespostaIncompleta)
        };
    }
    let caracteres = (bytes as usize / 2).min(texto.len());
    let valor =
        String::from_utf16(&texto[..caracteres]).map_err(|_| ErroDeRede::RespostaIncompleta)?;
    if valor.is_empty() || !valor.bytes().all(|b| b.is_ascii_digit()) {
        return Err(ErroDeRede::RespostaIncompleta);
    }
    valor
        .parse::<u64>()
        .map(Some)
        .map_err(|_| ErroDeRede::RespostaIncompleta)
}

/// Identificador do WinHTTP. Só a thread de `enviar` o cria, usa e fecha.
struct Identificador(*mut c_void);

impl Identificador {
    /// Guarda o identificador, ou devolve o erro do Windows se veio nulo.
    fn abrir(etapa: &'static str, ponteiro: *mut c_void) -> Result<Identificador, ErroDeRede> {
        if ponteiro.is_null() {
            Err(ultimo_erro(etapa))
        } else {
            Ok(Identificador(ponteiro))
        }
    }
}

impl Drop for Identificador {
    fn drop(&mut self) {
        // SAFETY: `self.0` veio de WinHttpOpen, Connect ou OpenRequest e não é nulo; só este
        // dono o fecha, uma vez, na thread que o criou.
        unsafe { WinHttpCloseHandle(self.0) };
    }
}

/// Área de troca e fila de avisos, compartilhadas com o Windows por contagem de referências.
struct Canal {
    fila: Mutex<VecDeque<Aviso>>,
    sinal: Condvar,
    area: UnsafeCell<Box<[u8]>>,
}

// SAFETY: a fila e o sinal já são seguros entre threads. A área é lida e escrita só pela thread
// que chama `enviar`, e só quando nenhuma operação do WinHTTP está pendente nela. O aviso
// (retorno de chamada, que pode rodar em outra thread) nunca toca a área. Quem fica com uma
// referência ao `Canal` é o Windows, até o HANDLE_CLOSING; por isso a área não some antes dele.
unsafe impl Send for Canal {}
// SAFETY: mesma regra de `Send`: o acesso à área é exclusivo da thread de `enviar`, com a
// sequência de operações garantida por `enviar`; a fila tem Mutex.
unsafe impl Sync for Canal {}

impl Canal {
    fn novo() -> Canal {
        #[cfg(test)]
        CANAIS_VIVOS.fetch_add(1, Ordering::SeqCst);
        Canal {
            fila: Mutex::new(VecDeque::new()),
            sinal: Condvar::new(),
            area: UnsafeCell::new(vec![0u8; TAMANHO_DA_AREA].into_boxed_slice()),
        }
    }

    /// Endereço da área. Quem o usa precisa garantir a regra de acesso acima.
    fn area(&self) -> *mut u8 {
        // SAFETY: só se pega o endereço do primeiro byte; a área não é realocada nem trocada,
        // então o ponteiro continua válido enquanto o `Canal` existir.
        unsafe { (*self.area.get()).as_mut_ptr() }
    }

    /// Espera o próximo aviso útil. Olha antes o cancelamento, depois a fila e por último o
    /// limite. Um `Seguranca` é guardado e o `Erro` que vem depois vira `Certificado`.
    fn espere(
        &self,
        etapa: &'static str,
        limite: Duration,
        cancelamento: &Cancelamento,
    ) -> Result<Aviso, ErroDeRede> {
        let inicio = Instant::now();
        let mut seguranca: Option<u32> = None;
        let mut fila = self.fila.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if cancelamento.cancelado() {
                return Err(ErroDeRede::Cancelado);
            }
            if let Some(aviso) = fila.pop_front() {
                match aviso {
                    Aviso::Seguranca(motivo) => seguranca = Some(motivo),
                    Aviso::Erro(codigo) => return Err(erro_do_windows(etapa, codigo, seguranca)),
                    outro => return Ok(outro),
                }
                continue;
            }
            let decorrido = inicio.elapsed();
            if decorrido >= limite {
                return Err(ErroDeRede::Tempo);
            }
            let (nova, _) = self
                .sinal
                .wait_timeout(fila, INTERVALO.min(limite - decorrido))
                .unwrap_or_else(|e| e.into_inner());
            fila = nova;
        }
    }
}

/// Avisos que o retorno de chamada empilha.
#[derive(Debug)]
enum Aviso {
    Enviado,
    CabecalhosProntos,
    Disponivel(u32),
    Lido(u32),
    Escrito(u32),
    Seguranca(u32),
    Erro(u32),
}

#[cfg(test)]
impl Drop for Canal {
    fn drop(&mut self) {
        CANAIS_VIVOS.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Espera um aviso e confere que é o esperado; qualquer outro é falha do Windows.
fn esperar_aviso(
    canal: &Canal,
    etapa: &'static str,
    limite: Duration,
    cancelamento: &Cancelamento,
    esperado: impl Fn(&Aviso) -> bool,
) -> Result<Aviso, ErroDeRede> {
    let aviso = canal.espere(etapa, limite, cancelamento)?;
    if esperado(&aviso) {
        Ok(aviso)
    } else {
        Err(ErroDeRede::Sistema { etapa, codigo: 0 })
    }
}

/// Códigos de rede do Winsock (10xxx). O WinHTTP documenta os códigos 12xxx; estes aparecem
/// quando a conexão é cortada, recusada ou demora, e o Wine os repassa do mesmo jeito.
const WSAECONNABORTED: u32 = 10053;
const WSAECONNRESET: u32 = 10054;
const WSAECONNREFUSED: u32 = 10061;
const WSAETIMEDOUT: u32 = 10060;

/// Traduz o código de erro do WinHTTP para o motivo da recusa. `seguranca` é o motivo do
/// certificado, se o Windows avisou antes.
fn erro_do_windows(etapa: &'static str, codigo: u32, seguranca: Option<u32>) -> ErroDeRede {
    if seguranca.is_some() || codigo == ERROR_WINHTTP_SECURE_FAILURE {
        return ErroDeRede::Certificado {
            motivo: seguranca.unwrap_or(0),
        };
    }
    match codigo {
        ERROR_WINHTTP_TIMEOUT | WSAETIMEDOUT => ErroDeRede::Tempo,
        ERROR_WINHTTP_CANNOT_CONNECT
        | ERROR_WINHTTP_NAME_NOT_RESOLVED
        | ERROR_WINHTTP_CONNECTION_ERROR
        | WSAECONNABORTED
        | WSAECONNRESET
        | WSAECONNREFUSED => ErroDeRede::SemConexao,
        _ => ErroDeRede::Sistema { etapa, codigo },
    }
}

/// Retorno de chamada do WinHTTP. Roda na thread do Windows: não entra em pânico, não segura o
/// Mutex por mais que um `push`, e só a referência extra do HANDLE_CLOSING sai do `Canal`.
unsafe extern "system" fn aviso(
    _identificador: *mut c_void,
    contexto: usize,
    estado: u32,
    info: *mut c_void,
    tamanho_info: u32,
) {
    if contexto == 0 {
        return;
    }
    if estado == WINHTTP_CALLBACK_STATUS_HANDLE_CLOSING {
        // SAFETY: `contexto` é a referência extra criada em `enviar` com `Arc::into_raw`; o
        // último aviso do identificador a devolve, uma vez só.
        drop(unsafe { Arc::from_raw(contexto as *const Canal) });
        return;
    }
    // SAFETY: a referência extra só sai no HANDLE_CLOSING, que vem depois de todos os avisos;
    // então `contexto` aponta para um `Canal` vivo durante esta chamada.
    let canal = unsafe { &*(contexto as *const Canal) };
    let item = match estado {
        WINHTTP_CALLBACK_STATUS_SENDREQUEST_COMPLETE => Aviso::Enviado,
        WINHTTP_CALLBACK_STATUS_HEADERS_AVAILABLE => Aviso::CabecalhosProntos,
        WINHTTP_CALLBACK_STATUS_DATA_AVAILABLE => Aviso::Disponivel(dword_do_aviso(info)),
        WINHTTP_CALLBACK_STATUS_READ_COMPLETE => Aviso::Lido(tamanho_info),
        WINHTTP_CALLBACK_STATUS_WRITE_COMPLETE => Aviso::Escrito(dword_do_aviso(info)),
        WINHTTP_CALLBACK_STATUS_SECURE_FAILURE => Aviso::Seguranca(dword_do_aviso(info)),
        WINHTTP_CALLBACK_STATUS_REQUEST_ERROR => Aviso::Erro(erro_do_aviso(info)),
        _ => return,
    };
    let mut fila = canal.fila.lock().unwrap_or_else(|e| e.into_inner());
    fila.push_back(item);
    drop(fila);
    canal.sinal.notify_one();
}

/// Lê um DWORD que o WinHTTP deixa em `info` durante o retorno de chamada.
fn dword_do_aviso(info: *mut c_void) -> u32 {
    if info.is_null() {
        return 0;
    }
    // SAFETY: nestes avisos o WinHTTP põe um DWORD vivo em `info` durante o retorno de chamada.
    unsafe { *(info as *const u32) }
}

/// Lê o código de erro do `WINHTTP_ASYNC_RESULT` do aviso REQUEST_ERROR.
fn erro_do_aviso(info: *mut c_void) -> u32 {
    if info.is_null() {
        return 0;
    }
    // SAFETY: no aviso REQUEST_ERROR, `info` aponta para um `WINHTTP_ASYNC_RESULT` vivo durante o
    // retorno de chamada.
    unsafe { (*(info as *const WINHTTP_ASYNC_RESULT)).dwError }
}

/// Liga o contexto (ponteiro do `Canal`) ao identificador do pedido.
fn definir_contexto(identificador: &Identificador, contexto: usize) -> Result<(), ErroDeRede> {
    // SAFETY: o identificador é vivo; o valor é um `usize` que vive na chamada, com o tamanho dele.
    let ok = unsafe {
        WinHttpSetOption(
            identificador.0,
            WINHTTP_OPTION_CONTEXT_VALUE,
            (&contexto as *const usize).cast(),
            mem::size_of::<usize>() as u32,
        )
    };
    if ok == 0 {
        Err(ultimo_erro("contexto"))
    } else {
        Ok(())
    }
}

/// Liga uma opção de DWORD ao identificador.
fn definir_u32(
    identificador: &Identificador,
    opcao: u32,
    valor: u32,
    etapa: &'static str,
) -> Result<(), ErroDeRede> {
    // SAFETY: o identificador é vivo; o valor é um DWORD que vive na chamada, com o tamanho dele.
    let ok = unsafe {
        WinHttpSetOption(
            identificador.0,
            opcao,
            (&valor as *const u32).cast(),
            mem::size_of::<u32>() as u32,
        )
    };
    if ok == 0 {
        Err(ultimo_erro(etapa))
    } else {
        Ok(())
    }
}

/// Funções assíncronas: TRUE ou ERROR_IO_PENDING quer dizer que o aviso chega depois.
fn pendente_ou_erro(ok: i32, etapa: &'static str) -> Result<(), ErroDeRede> {
    if ok != 0 {
        return Ok(());
    }
    // SAFETY: GetLastError só lê o código da falha acabada de acontecer nesta thread.
    let codigo = unsafe { GetLastError() };
    if codigo == ERROR_IO_PENDING {
        Ok(())
    } else {
        Err(erro_do_windows(etapa, codigo, None))
    }
}

/// Erro do Windows lido logo depois de uma falha.
fn ultimo_erro(etapa: &'static str) -> ErroDeRede {
    // SAFETY: GetLastError só lê o código da falha acabada de acontecer nesta thread.
    let codigo = unsafe { GetLastError() };
    ErroDeRede::Sistema { etapa, codigo }
}

/// Texto em UTF-16 terminado em NUL, como o Windows quer.
fn texto_wide(texto: &str) -> Vec<u16> {
    texto.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Prazo em milissegundos, sem estourar.
fn ms_do_prazo(prazo: Duration) -> u32 {
    u32::try_from(prazo.as_millis()).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::net::{TcpListener, TcpStream};
    use std::thread;

    /// Trava para os testes que mexem em `CANAIS_VIVOS`: um não pode somar ou subtrair na conta
    /// do outro.
    static UM_POR_VEZ: Mutex<()> = Mutex::new(());

    /// Servidor mínimo: `/ok` responde certo, `/cortado` anuncia mais do que manda e fecha, e
    /// `/mudo` não responde. Roda até o fim do teste.
    fn servidor_de_teste() -> u16 {
        let ouvinte = TcpListener::bind("127.0.0.1:0").expect("porta livre");
        let porta = ouvinte.local_addr().expect("endereço").port();
        thread::spawn(move || {
            for mut conexao in ouvinte.incoming().flatten() {
                thread::spawn(move || atende(&mut conexao));
            }
        });
        porta
    }

    fn atende(conexao: &mut TcpStream) {
        let mut cabeca = Vec::new();
        let mut um = [0u8; 1];
        while !cabeca.ends_with(b"\r\n\r\n") {
            match conexao.read(&mut um) {
                Ok(1) => cabeca.push(um[0]),
                _ => return,
            }
        }
        let primeira = String::from_utf8_lossy(&cabeca).into_owned();
        let caminho = primeira.split(' ').nth(1).unwrap_or("").to_string();
        match caminho.as_str() {
            "/ok" => {
                let _ = conexao.write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nabcde",
                );
            }
            "/cortado" => {
                let _ = conexao.write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Length: 1000\r\nConnection: close\r\n\r\n",
                );
                let _ = conexao.write_all(&[0x42u8; 500]);
            }
            _ => thread::sleep(Duration::from_secs(3)),
        }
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

    /// Um sucesso, um erro (conexão cortada) e um cancelamento: no fim, nenhum canal fica vivo.
    /// É o único teste de unidade deste arquivo que chama `enviar`, para a conta não ser mexida
    /// por outro teste. Quem protege a conta é também a trava `UM_POR_VEZ`: os outros testes de
    /// unidade que mexem em `CANAIS_VIVOS` esperam por ela antes de começar.
    #[test]
    fn canais_voltam_a_zero_depois_de_sucesso_erro_e_cancelamento() {
        let _um_por_vez = UM_POR_VEZ.lock().unwrap_or_else(|e| e.into_inner());
        let porta = servidor_de_teste();
        let srv = Servidor::ler(&format!("127.0.0.1:{porta}")).expect("servidor local válido");
        let limite = 1 << 20;

        let mut corpo = Vec::new();
        let ok = enviar(
            get(&srv, "/ok"),
            &mut corpo,
            limite,
            &Prazos::default(),
            &Cancelamento::default(),
        );
        assert!(ok.is_ok(), "{ok:?}");

        let cortado = enviar(
            get(&srv, "/cortado"),
            &mut io::sink(),
            limite,
            &Prazos::default(),
            &Cancelamento::default(),
        );
        assert!(cortado.is_err(), "{cortado:?}");

        let cancelamento = Cancelamento::default();
        let para_thread = cancelamento.clone();
        let disparo = thread::spawn(move || {
            thread::sleep(Duration::from_millis(300));
            para_thread.cancelar();
        });
        let cancelado = enviar(
            get(&srv, "/mudo"),
            &mut io::sink(),
            limite,
            &Prazos::default(),
            &cancelamento,
        );
        disparo.join().expect("thread de cancelamento");
        assert!(
            matches!(cancelado, Err(ErroDeRede::Cancelado)),
            "{cancelado:?}"
        );

        let inicio = Instant::now();
        while CANAIS_VIVOS.load(Ordering::SeqCst) != 0 {
            assert!(
                inicio.elapsed() < Duration::from_secs(5),
                "canais ainda vivos: {}",
                CANAIS_VIVOS.load(Ordering::SeqCst)
            );
            thread::sleep(Duration::from_millis(20));
        }
    }

    /// Sem rede e sem `enviar`: o aviso de certificado vira `Certificado` com o motivo, e os
    /// códigos do Windows viram o erro certo (tempo, sem conexão ou falha do sistema).
    #[test]
    fn aviso_de_certificado_e_de_rede_viram_o_erro_certo() {
        let _um_por_vez = UM_POR_VEZ.lock().unwrap_or_else(|e| e.into_inner());
        let espera = Duration::from_secs(1);
        let sem_cancelar = Cancelamento::default();

        // Aviso de segurança com motivo 0x8, seguido do erro de certificado.
        let canal = Canal::novo();
        {
            let mut fila = canal.fila.lock().unwrap_or_else(|e| e.into_inner());
            fila.push_back(Aviso::Seguranca(0x8));
            fila.push_back(Aviso::Erro(ERROR_WINHTTP_SECURE_FAILURE));
        }
        let r = canal.espere("enviar", espera, &sem_cancelar);
        assert!(
            matches!(r, Err(ErroDeRede::Certificado { motivo: 0x8 })),
            "{r:?}"
        );

        // Aviso de segurança com motivo 0x8, seguido de um erro de conexão (12030): o motivo do
        // aviso vence, porque o certificado foi recusado antes da queda.
        let canal = Canal::novo();
        {
            let mut fila = canal.fila.lock().unwrap_or_else(|e| e.into_inner());
            fila.push_back(Aviso::Seguranca(0x8));
            fila.push_back(Aviso::Erro(12030));
        }
        let r = canal.espere("enviar", espera, &sem_cancelar);
        assert!(
            matches!(r, Err(ErroDeRede::Certificado { motivo: 0x8 })),
            "{r:?}"
        );

        // Só o erro de certificado, sem aviso antes: o motivo fica zero.
        let canal = Canal::novo();
        canal
            .fila
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push_back(Aviso::Erro(ERROR_WINHTTP_SECURE_FAILURE));
        let r = canal.espere("enviar", espera, &sem_cancelar);
        assert!(
            matches!(r, Err(ErroDeRede::Certificado { motivo: 0 })),
            "{r:?}"
        );

        for codigo in [12002, 10060] {
            let r = erro_do_windows("enviar", codigo, None);
            assert!(matches!(r, ErroDeRede::Tempo), "{codigo}: {r:?}");
        }
        for codigo in [12029, 12007, 12030, 10053, 10054, 10061] {
            let r = erro_do_windows("enviar", codigo, None);
            assert!(matches!(r, ErroDeRede::SemConexao), "{codigo}: {r:?}");
        }
        let r = erro_do_windows("enviar", 12345, None);
        assert!(
            matches!(
                r,
                ErroDeRede::Sistema {
                    etapa: "enviar",
                    codigo: 12345
                }
            ),
            "{r:?}"
        );
    }
}
