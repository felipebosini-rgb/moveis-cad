//! Prova de rede do Axiordos pelo WinHTTP (o cliente de internet do Windows).
//!
//! No Windows, sem argumento, roda tudo: a prova local (servidor de mentira), a internet (um
//! arquivo público do crates.io com sha256 conferido), os certificados recusados de sites de teste
//! e um redirecionamento que não pode ser seguido. Cada item sai como `[OK]`, `[FALHOU]` ou
//! `[NÃO CONFERIDO]`, com o motivo. O resultado vai para `resultado-prova-rede.txt`, ao lado do
//! `.exe`, em UTF-8 com BOM, e é regravado a cada item.
//!
//! `--sem-pausa` não espera a tecla Enter no fim. Fora do Windows, o exemplo só avisa.

#[cfg(not(windows))]
fn main() {
    println!("A prova de rede é do Windows: rode este exemplo no Windows.");
}

#[cfg(windows)]
#[path = "../tests/comum/mod.rs"]
mod comum;

#[cfg(windows)]
fn main() {
    prova::rodar();
}

#[cfg(windows)]
mod prova {
    use std::io::{self, Write};
    use std::panic::{self, AssertUnwindSafe};
    use std::time::{Duration, Instant};

    use ligacao::cofre_windows;
    use ligacao::endereco::Servidor;
    use ligacao::winhttp::{Cancelamento, Corpo, ErroDeRede, Metodo, Pedido, Prazos, enviar};
    use sha2::{Digest, Sha256};

    use crate::comum::{Padrao, ServidorDeMentira, TAMANHO_DO_OK, corpo_do_ok, hex, sha_do_leitor};

    const MEGA: u64 = 1024 * 1024;
    const ARQUIVO_PUBLICO: &str = "/crates/serde/serde-1.0.200.crate";
    /// sha256 do arquivo público, conferido com `curl -s ... | sha256sum`.
    const SHA_DO_ARQUIVO: &str = "ddc6f9cc94d67c0e21aaf7eda3a010fd3af78ebf6e096aa6e2e13c79749cce4f";
    const ARQUIVO_DE_RESULTADO: &str = "resultado-prova-rede.txt";
    const AVISO_DE_TEMPO: &str =
        "Leva cerca de 1 minuto. Sem internet pode demorar mais. Não feche a janela.";

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Veredito {
        Ok,
        Falhou,
        NaoConferido,
    }

    /// Acumula as linhas do resultado, mostra cada uma na hora e conta os vereditos.
    struct Relato {
        linhas: Vec<String>,
        certos: usize,
        falhas: usize,
        nao_conferidos: usize,
        avisou_gravacao: bool,
        /// Se a última gravação do arquivo deu certo.
        ultimo_gravado: bool,
    }

    impl Relato {
        fn novo() -> Relato {
            Relato {
                linhas: Vec::new(),
                certos: 0,
                falhas: 0,
                nao_conferidos: 0,
                avisou_gravacao: false,
                ultimo_gravado: false,
            }
        }

        /// Regrava o arquivo inteiro. Com `testando`, põe a linha do item que está rodando, para
        /// saber onde parou se o programa cair.
        fn regravar(&mut self, testando: Option<&str>) {
            let mut texto = String::from("\u{feff}");
            texto.push_str(&format!(
                "Prova de rede do Axiordos Arq, versão {}\n",
                env!("CARGO_PKG_VERSION")
            ));
            texto.push_str(AVISO_DE_TEMPO);
            texto.push('\n');
            for linha in &self.linhas {
                texto.push_str(linha);
                texto.push('\n');
            }
            if let Some(item) = testando {
                texto.push_str(&format!("Testando: {item}\n"));
            }
            self.ultimo_gravado = gravar_resultado(&texto);
            if !self.ultimo_gravado && !self.avisou_gravacao {
                self.avisou_gravacao = true;
                println!("Não foi possível gravar o arquivo de resultado; o resultado acima vale.");
            }
        }

        /// Guarda uma linha: mostra no console (etiquetas sem acento) e grava no arquivo.
        fn guardar(&mut self, linha: String) {
            println!("{}", sem_acento_nas_etiquetas(&linha));
            self.linhas.push(linha);
            self.regravar(None);
        }

        fn rotulo(&mut self, veredito: Veredito) -> &'static str {
            match veredito {
                Veredito::Ok => {
                    self.certos += 1;
                    "OK"
                }
                Veredito::Falhou => {
                    self.falhas += 1;
                    "FALHOU"
                }
                Veredito::NaoConferido => {
                    self.nao_conferidos += 1;
                    "NÃO CONFERIDO"
                }
            }
        }

        /// Roda um item. Antes, grava e mostra "Testando: ...". O teste roda dentro de
        /// `catch_unwind`: se o programa entrar em pânico, a linha é `[FALHOU]` e a prova segue.
        fn item(&mut self, testando: &str, teste: impl FnOnce() -> (Veredito, String)) {
            self.regravar(Some(testando));
            println!("Testando: {testando}");
            let inicio = Instant::now();
            let linha = match panic::catch_unwind(AssertUnwindSafe(teste)) {
                Ok((veredito, descricao)) => {
                    let rotulo = self.rotulo(veredito);
                    let ms = inicio.elapsed().as_millis();
                    format!("[{rotulo}] {descricao} ({ms} ms)")
                }
                Err(_) => {
                    self.falhas += 1;
                    format!("[FALHOU] {testando}: o programa parou no meio")
                }
            };
            self.guardar(linha);
        }

        /// Observação para o próximo PR: não entra na contagem.
        fn observacao(&mut self, testando: &str, teste: impl FnOnce() -> String) {
            self.regravar(Some(testando));
            println!("Testando: {testando}");
            let texto = panic::catch_unwind(AssertUnwindSafe(teste))
                .unwrap_or_else(|_| format!("{testando}: o programa parou no meio"));
            self.guardar(format!("[OBSERVAÇÃO] {texto}"));
        }

        fn resumo(&self) -> String {
            format!(
                "Resultado: {} certos, {} falharam, {} não conferidos",
                self.certos, self.falhas, self.nao_conferidos
            )
        }
    }

    /// Etiquetas sem acento para o console do Windows, que pode trocar o acento.
    fn sem_acento_nas_etiquetas(linha: &str) -> String {
        linha
            .replace("NÃO CONFERIDO", "NAO CONFERIDO")
            .replace("OBSERVAÇÃO", "OBSERVACAO")
    }

    /// Escreve o sha256 e o total dos bytes recebidos, sem guardar o conteúdo.
    struct Digerido {
        sha: Sha256,
        bytes: u64,
    }

    impl Write for Digerido {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.sha.update(buf);
            self.bytes += buf.len() as u64;
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn servidor(texto: &str) -> Servidor {
        Servidor::ler(texto).expect("endereço de teste válido")
    }

    fn local(porta: u16) -> Servidor {
        servidor(&format!("127.0.0.1:{porta}"))
    }

    fn get<'a>(srv: &'a Servidor, caminho: &'a str) -> Pedido<'a> {
        Pedido {
            metodo: Metodo::Get,
            servidor: srv,
            caminho,
            cabecalhos: &[],
            corpo: None,
        }
    }

    /// Sem internet ou sem resposta: não dá para conferir. Outros erros não contam como conferido.
    fn sem_conferir(erro: &ErroDeRede) -> bool {
        matches!(erro, ErroDeRede::SemConexao | ErroDeRede::Tempo)
    }

    pub fn rodar() {
        let sem_pausa = std::env::args().any(|a| a == "--sem-pausa");
        let mut relato = Relato::novo();
        println!(
            "Prova de rede do Axiordos Arq, versão {}",
            env!("CARGO_PKG_VERSION")
        );
        println!("{AVISO_DE_TEMPO}");
        relato.regravar(None);

        // Pânico fora de um item (por exemplo, ao subir o servidor de mentira) vira falha, e a prova
        // segue para o resumo, a gravação e a pausa.
        if panic::catch_unwind(AssertUnwindSafe(|| testes(&mut relato))).is_err() {
            relato.falhas += 1;
            relato.guardar("[FALHOU] O programa parou no meio".to_string());
        }

        let resumo = relato.resumo();
        relato.guardar(resumo);

        if relato.ultimo_gravado {
            println!("O resultado está no arquivo {ARQUIVO_DE_RESULTADO}, ao lado deste programa.");
        } else {
            println!("Não foi possível gravar o arquivo de resultado. Copie o texto desta janela.");
        }

        if !sem_pausa {
            println!("Aperte Enter para fechar.");
            let mut linha = String::new();
            let _ = io::stdin().read_line(&mut linha);
        }
        std::process::exit(if relato.falhas == 0 { 0 } else { 1 });
    }

    /// Os itens da prova, na ordem da tela. Um item que entra em pânico vira `[FALHOU]` com o nome dele.
    fn testes(relato: &mut Relato) {
        let s = ServidorDeMentira::iniciar();
        let porta = s.porta();
        let prazos = Prazos::default();
        let sem_cancelar = Cancelamento::default();
        let srv = local(porta);

        relato.item("página de teste local", || {
            let mut destino = Vec::new();
            let r = enviar(get(&srv, "/ok"), &mut destino, MEGA, &prazos, &sem_cancelar);
            match &r {
                Ok(x)
                    if x.status == 200
                        && x.recebidos == TAMANHO_DO_OK as u64
                        && destino == corpo_do_ok() =>
                {
                    (
                        Veredito::Ok,
                        "Local: página de teste (200, 100 000 bytes, conteúdo igual)".to_string(),
                    )
                }
                Ok(x) => (
                    Veredito::Falhou,
                    format!(
                        "Local: página de teste fora do esperado (status {}, {} bytes)",
                        x.status, x.recebidos
                    ),
                ),
                Err(e) => (Veredito::Falhou, format!("Local: página de teste: {e}")),
            }
        });

        relato.item("redirecionamento que não pode ser seguido", || {
            // A contagem de `/ok` já tem os pedidos anteriores: compara com a de antes deste pedido.
            let antes = s.pedidos_em_ok();
            let r = enviar(
                get(&srv, "/redireciona"),
                &mut io::sink(),
                MEGA,
                &prazos,
                &sem_cancelar,
            );
            match &r {
                Ok(x) if x.status == 302 && s.pedidos_em_ok() == antes => (
                    Veredito::Ok,
                    "Local: redirecionamento 302 não seguido".to_string(),
                ),
                Ok(x) if x.status == 302 => (
                    Veredito::Falhou,
                    "Local: o redirecionamento foi seguido".to_string(),
                ),
                Ok(x) => (
                    Veredito::Falhou,
                    format!(
                        "Local: redirecionamento com status {}, esperado 302",
                        x.status
                    ),
                ),
                Err(e) => (Veredito::Falhou, format!("Local: redirecionamento: {e}")),
            }
        });

        relato.item("envio de 50 MB com sha256", || {
            const TAMANHO: u64 = 50 * MEGA;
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
            match enviar(pedido, &mut destino, MEGA, &prazos, &sem_cancelar) {
                Ok(x) if x.status == 200 => {
                    let esperado = sha_do_leitor(Padrao::novo(TAMANHO));
                    if String::from_utf8(destino).ok().as_deref() == Some(esperado.as_str()) {
                        (
                            Veredito::Ok,
                            "Local: envio de 50 MB com sha256 igual".to_string(),
                        )
                    } else {
                        (
                            Veredito::Falhou,
                            "Local: envio de 50 MB, sha256 diferente".to_string(),
                        )
                    }
                }
                Ok(x) => (
                    Veredito::Falhou,
                    format!("Local: envio de 50 MB, status {}, esperado 200", x.status),
                ),
                Err(e) => (Veredito::Falhou, format!("Local: envio de 50 MB: {e}")),
            }
        });

        relato.item("cancelamento em menos de 2 s", || {
            let resultado =
                cancelar_rapido(porta, "/lento").and_then(|()| cancelar_rapido(porta, "/mudo"));
            match resultado {
                Ok(()) => (
                    Veredito::Ok,
                    "Local: cancelamento em menos de 2 s (resposta lenta e pedido mudo)"
                        .to_string(),
                ),
                Err(e) => (Veredito::Falhou, format!("Local: cancelamento: {e}")),
            }
        });

        relato.item("cofre do Windows", || {
            let dado = b"dado de teste do cofre".to_vec();
            match cofre_windows::cifrar(&dado) {
                Ok(cifrado) if cifrado != dado => match cofre_windows::decifrar(&cifrado) {
                    Ok(aberto) if aberto == dado => (
                        Veredito::Ok,
                        "Local: cofre do Windows (ida e volta, cifrado diferente)".to_string(),
                    ),
                    Ok(_) => (
                        Veredito::Falhou,
                        "Local: cofre do Windows, a volta não bate".to_string(),
                    ),
                    Err(e) => (
                        Veredito::Falhou,
                        format!("Local: cofre do Windows, decifrar falhou: {e}"),
                    ),
                },
                Ok(_) => (
                    Veredito::Falhou,
                    "Local: cofre do Windows, o cifrado é igual ao original".to_string(),
                ),
                Err(e) => (
                    Veredito::Falhou,
                    format!("Local: cofre do Windows, cifrar falhou: {e}"),
                ),
            }
        });

        relato.item("arquivo público do crates.io", || {
            let crates = servidor("static.crates.io");
            let mut digerido = Digerido {
                sha: Sha256::new(),
                bytes: 0,
            };
            let r = enviar(
                get(&crates, ARQUIVO_PUBLICO),
                &mut digerido,
                400 * MEGA,
                &prazos,
                &sem_cancelar,
            );
            match r {
                Ok(x) => {
                    let sha = hex(digerido.sha.finalize().as_slice());
                    if x.status == 200
                        && x.tamanho_anunciado == Some(digerido.bytes)
                        && sha == SHA_DO_ARQUIVO
                    {
                        (
                            Veredito::Ok,
                            "Internet: crates.io, arquivo com tamanho e sha256 conferidos"
                                .to_string(),
                        )
                    } else {
                        (
                            Veredito::Falhou,
                            format!(
                                "Internet: crates.io, status {} e {} bytes, sha256 não confere",
                                x.status, digerido.bytes
                            ),
                        )
                    }
                }
                Err(e) if sem_conferir(&e) => {
                    (Veredito::NaoConferido, format!("Internet: crates.io: {e}"))
                }
                Err(e) => (Veredito::Falhou, format!("Internet: crates.io: {e}")),
            }
        });

        // Cada site tem um motivo de recusa esperado (bits do Windows, em hexadecimal).
        for (host, motivo_esperado) in [
            ("expired.badssl.com", 0x20u32),
            ("untrusted-root.badssl.com", 0x8),
            ("wrong.host.badssl.com", 0x10),
            ("self-signed.badssl.com", 0x8),
        ] {
            let testando = format!("certificado de {host}");
            relato.item(&testando, || {
                let nome = servidor(host);
                let r = enviar(
                    get(&nome, "/"),
                    &mut io::sink(),
                    MEGA,
                    &prazos,
                    &sem_cancelar,
                );
                match r {
                    Err(ErroDeRede::Certificado { motivo }) => {
                        // O Windows pode somar motivos: basta um bit do esperado para contar.
                        let nota = if motivo & motivo_esperado != 0 {
                            String::new()
                        } else {
                            " (motivo diferente do esperado)".to_string()
                        };
                        (
                            Veredito::Ok,
                            format!("Certificado recusado: {host} (motivo 0x{motivo:X}){nota}"),
                        )
                    }
                    Err(e) if sem_conferir(&e) => (
                        Veredito::NaoConferido,
                        format!("Certificado: não deu para conferir {host}: {e}"),
                    ),
                    Err(e) => (
                        Veredito::Falhou,
                        format!("Certificado: {host} falhou por outro motivo: {e}"),
                    ),
                    Ok(x) => (
                        Veredito::Falhou,
                        format!(
                            "Certificado aceito indevidamente: {host} (status {})",
                            x.status
                        ),
                    ),
                }
            });
        }

        relato.item("docs.rs, redirecionamento", || {
            let docs = servidor("docs.rs");
            let r = enviar(
                get(&docs, "/serde"),
                &mut io::sink(),
                MEGA,
                &prazos,
                &sem_cancelar,
            );
            match r {
                Ok(x) if (300..400).contains(&x.status) => (
                    Veredito::Ok,
                    format!(
                        "Internet: docs.rs respondeu {} e o redirecionamento não foi seguido",
                        x.status
                    ),
                ),
                Ok(x) => (
                    Veredito::Falhou,
                    format!("Internet: docs.rs, status {}, esperado 3xx", x.status),
                ),
                Err(e) if sem_conferir(&e) => {
                    (Veredito::NaoConferido, format!("Internet: docs.rs: {e}"))
                }
                Err(e) => (Veredito::Falhou, format!("Internet: docs.rs: {e}")),
            }
        });

        relato.observacao("POST /recusa com 5 MB", || {
            const TAMANHO: u64 = 5 * MEGA;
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
            let r = enviar(pedido, &mut io::sink(), MEGA, &prazos, &sem_cancelar);
            let ms = inicio.elapsed().as_millis();
            match r {
                Ok(x) => format!("POST /recusa com 5 MB: status {} em {ms} ms", x.status),
                Err(e) => format!("POST /recusa com 5 MB: {e} em {ms} ms"),
            }
        });
    }

    /// Pede cancelamento após 300 ms. Vale só se o retorno for rápido e for `Cancelado`.
    fn cancelar_rapido(porta: u16, caminho: &'static str) -> Result<(), String> {
        let cancelamento = Cancelamento::default();
        let para_thread = cancelamento.clone();
        let handle = std::thread::spawn(move || {
            let srv = local(porta);
            let r = enviar(
                get(&srv, caminho),
                &mut io::sink(),
                1 << 40,
                &Prazos::default(),
                &para_thread,
            );
            (r, Instant::now())
        });
        std::thread::sleep(Duration::from_millis(300));
        let pedido = Instant::now();
        cancelamento.cancelar();
        match handle.join() {
            Ok((Err(ErroDeRede::Cancelado), fim)) => {
                let demorou = fim.duration_since(pedido);
                if demorou < Duration::from_secs(2) {
                    Ok(())
                } else {
                    Err(format!("{caminho} cancelou em {demorou:?}"))
                }
            }
            Ok((Ok(x), _)) => Err(format!(
                "{caminho} terminou sem cancelar (status {})",
                x.status
            )),
            Ok((Err(e), _)) => Err(format!("{caminho}: {e}")),
            Err(_) => Err(format!("{caminho}: a thread do envio parou")),
        }
    }

    /// Grava o resultado ao lado do `.exe`. Devolve `false` se não deu; o caminho não aparece.
    fn gravar_resultado(texto: &str) -> bool {
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join(ARQUIVO_DE_RESULTADO)))
            .is_some_and(|d| std::fs::write(d, texto).is_ok())
    }
}
