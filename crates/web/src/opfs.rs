//! O armazenamento do iPad (T0-c3): o espelho de [`crate::guarda`] ligado ao worker de OPFS
//! (`opfs-worker.js`). O `arquivo` usa o trait síncrono; o que o Safari exige (sync access handle)
//! só existe no worker, então cada gravação vira uma mensagem numerada para ele, em ordem.
//!
//! - [`abrir`]: sobe o worker e lista os arquivos guardados (nomes e datas, sem bytes). Nada é
//!   carregado ainda: um projeto só entra no espelho depois da posse dele.
//! - [`ArmazenamentoOpfs::abrir_projeto`] e [`ArmazenamentoOpfs::reservar`]: pedem a posse (Web
//!   Locks, no worker) e põem os arquivos do projeto no espelho. Sem a posse de escrita, o projeto
//!   fica só de leitura, porque outra aba o está editando.
//! - [`ArmazenamentoOpfs::concluir`]: espera o worker chegar até aqui (com a situação da fila). É
//!   assim que a importação e o apagar sabem se deram certo.
//! - Se o worker morre ou falha uma gravação, a guarda para (ver [`crate::guarda`]) e o
//!   `on_mudanca` leva o motivo para a tela. Um pedido só falha ele: a gravação continua. O prazo de
//!   um pedido conta do início dele no worker (a mensagem `comecou`); enquanto ele espera na fila, a página
//!   pergunta ao worker com `ping` (a cada 5 s) e só desiste se o worker não responde a um ping por 10 s,
//!   ou se a gravação na frente está parada há mais de 60 s (ver [`crate::prazo`]). Uma posse ou reserva
//!   que desiste manda `desistir` ao worker, para ele não pegar a posse depois.
//!
//! Compila em todos os alvos (o `web-sys` é o mesmo); só roda no navegador.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fmt;
use std::io;
use std::rc::{Rc, Weak};

use arquivo::Armazenamento;
use js_sys::{Array, Function, Object, Promise, Reflect, Uint8Array};
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{ErrorEvent, MessageEvent, Worker};

use crate::guarda::{Guarda, Operacao, Saida, Situacao};
use crate::prazo::{Acao, Acompanhamento, INTERVALO_MS, LIMITE_OCUPADO_MS, Motivo};
use crate::projetos::EXTENSAO;

/// FNV-1a de 64 bits: o hash do conteúdo do worker, que vai na URL (`?v=`). O nome do arquivo não muda
/// entre versões, e sem o hash o navegador (e o cache do service worker) entregaria o worker velho.
pub const fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut i = 0;
    while i < bytes.len() {
        hash ^= bytes[i] as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        i += 1;
    }
    hash
}

/// O hash do `opfs-worker.js` deste build (o arquivo entra no binário).
const HASH_WORKER: u64 = fnv1a64(include_bytes!("../opfs-worker.js"));

/// O caminho do worker na pasta do build: `opfs-worker.js?v=<hash de 16 dígitos>`. O trunk copia o arquivo
/// por `data-trunk rel="copy-file"`; o `?v=` muda com o conteúdo, então uma versão nova não pega a velha.
fn caminho_worker() -> String {
    format!("opfs-worker.js?v={HASH_WORKER:016x}")
}

/// Prazos de um pedido, contados a partir de quando o worker o começa (não da hora em que a página o
/// envia: o tempo na fila é coberto pelos pings, ver `crate::prazo`). A carga inicial (a lista dos
/// projetos) tem 10 s: passado isso, o armazenamento não subiu e a tela diz para recarregar. As demais
/// têm 15 s. A posse carrega os arquivos do projeto, então tem 60 s.
const PRAZO_CARGA_MS: u64 = 10_000;
const PRAZO_MS: u64 = 15_000;
const PRAZO_POSSE_MS: u64 = 60_000;

/// O que a posse de um projeto trouxe: se esta aba pode escrever, se a troca do `.axarq` estava
/// parada (ver [`ArmazenamentoOpfs::abrir_projeto`]), e o tamanho do `.axarq` (para a memória estimada
/// das abas, ver `crate::abertos`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Posse {
    pub escreve: bool,
    pub reserva_usada: bool,
    pub tamanho_axarq: u64,
}

/// O armazenamento do iPad: um espelho compartilhado, clonável, que o `arquivo` usa como trait.
#[derive(Clone)]
pub struct ArmazenamentoOpfs {
    canal: Rc<Canal>,
}

impl fmt::Debug for ArmazenamentoOpfs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ArmazenamentoOpfs")
            .field("canal", &self.canal)
            .finish()
    }
}

impl Armazenamento for ArmazenamentoOpfs {
    fn ler(&self, nome: &str) -> io::Result<Option<Vec<u8>>> {
        self.canal.guarda.borrow().ler(nome)
    }

    fn gravar(&mut self, nome: &str, bytes: &[u8]) -> io::Result<()> {
        let resultado = self.canal.guarda.borrow_mut().gravar(nome, bytes);
        self.avisar();
        resultado
    }

    fn acrescentar(&mut self, nome: &str, bytes: &[u8]) -> io::Result<()> {
        let resultado = self.canal.guarda.borrow_mut().acrescentar(nome, bytes);
        self.avisar();
        resultado
    }

    fn apagar(&mut self, nome: &str) -> io::Result<()> {
        let resultado = self.canal.guarda.borrow_mut().apagar(nome);
        self.avisar();
        resultado
    }

    fn listar(&self) -> io::Result<Vec<String>> {
        self.canal.guarda.borrow().listar()
    }
}

impl ArmazenamentoOpfs {
    /// Pede a posse do projeto `base` e carrega os arquivos dele no espelho (depois da posse, para
    /// ler o que está no aparelho agora). `escreve` é `false` quando outra aba tem o projeto: aqui ele
    /// fica só de leitura. `reserva_usada`: a posse completou a troca do `.axarq` (o temporário virou o
    /// definitivo), então a abertura usa a cópia de reserva.
    pub async fn abrir_projeto(&self, base: &str) -> Result<Posse, String> {
        let resposta = self
            .canal
            .pedir(
                "posse",
                &[
                    ("base", JsValue::from_str(base)),
                    ("carregar", JsValue::TRUE),
                ],
                PRAZO_POSSE_MS,
            )
            .await?;
        let escreve = campo(&resposta, "ok").as_bool().unwrap_or(false);
        let arquivos = arquivos_com_bytes(&resposta);
        let axarq = format!("{base}{EXTENSAO}");
        let reserva_usada = Array::from(&campo(&resposta, "promovidos"))
            .iter()
            .any(|nome| nome.as_string().as_deref() == Some(axarq.as_str()));
        let tamanho_axarq = arquivos
            .iter()
            .find(|(nome, _)| *nome == axarq)
            .map_or(0, |(_, bytes)| bytes.len() as u64);
        self.canal
            .guarda
            .borrow_mut()
            .abrir_base(base, escreve, &arquivos);
        Ok(Posse {
            escreve,
            reserva_usada,
            tamanho_axarq,
        })
    }

    /// Pede a posse de escrita do projeto `base` para apagá-lo, sem carregar os bytes. `None` se
    /// outra aba o tem. Senão, os nomes dos arquivos do projeto (o apagar deles é feito pela guarda).
    pub async fn posse_para_apagar(&self, base: &str) -> Result<Option<Vec<String>>, String> {
        let resposta = self
            .canal
            .pedir(
                "posse",
                &[
                    ("base", JsValue::from_str(base)),
                    ("carregar", JsValue::FALSE),
                ],
                PRAZO_POSSE_MS,
            )
            .await?;
        if !campo(&resposta, "ok").as_bool().unwrap_or(false) {
            return Ok(None);
        }
        self.canal.guarda.borrow_mut().abrir_base(base, true, &[]);
        Ok(Some(nomes_da_resposta(&resposta)))
    }

    /// Escolhe o primeiro nome livre entre `candidatos` (sem arquivos no OPFS e sem outra aba com
    /// ele) e dá a posse de escrita dele a esta aba. `None` se nenhum serve.
    pub async fn reservar(&self, candidatos: &[String]) -> Result<Option<String>, String> {
        let lista = Array::new();
        for candidato in candidatos {
            lista.push(&JsValue::from_str(candidato));
        }
        let resposta = self
            .canal
            .pedir("reservar", &[("candidatos", lista.into())], PRAZO_MS)
            .await?;
        let Some(base) = campo(&resposta, "base").as_string() else {
            return Ok(None);
        };
        self.canal.guarda.borrow_mut().abrir_base(&base, true, &[]);
        Ok(Some(base))
    }

    /// Solta a posse do projeto `base` e tira os arquivos dele do espelho. Depois das operações que
    /// já estão na fila: o worker só solta o lock quando elas terminam.
    pub fn soltar(&self, base: &str) {
        self.canal.enviar_mensagem(&[
            ("tipo", JsValue::from_str("soltar")),
            ("base", JsValue::from_str(base)),
        ]);
        self.canal.guarda.borrow_mut().fechar_base(base);
    }

    /// Espera o worker chegar até as operações já enviadas. `Err` se alguma delas falhou (ou se a
    /// gravação parou antes): então o que foi pedido não está no aparelho.
    pub async fn concluir(&self) -> Result<(), String> {
        self.canal.pedir("sincronizar", &[], PRAZO_MS).await?;
        match self.canal.guarda.borrow().erro() {
            Some(motivo) => Err(motivo.to_owned()),
            None => Ok(()),
        }
    }

    /// Espera o worker chegar até a operação de número `n` (e as anteriores). `Err` se ela, ou uma antes
    /// dela, não foi confirmada: então o que foi pedido não está no aparelho (B2: nada é dado como salvo
    /// antes de o aparelho confirmar). Diferente de [`Self::concluir`], não falha por outra aba.
    pub async fn concluir_ate(&self, n: u64) -> Result<(), String> {
        self.canal.pedir("sincronizar", &[], PRAZO_MS).await?;
        let guarda = self.canal.guarda.borrow();
        if guarda.confirmadas() >= n {
            return Ok(());
        }
        Err(guarda.erro().map_or_else(
            || "a gravação não chegou ao aparelho".to_owned(),
            str::to_owned,
        ))
    }

    /// O número da última operação enfileirada no armazenamento (ver [`crate::guarda::Guarda::ultima`]).
    pub fn ultima(&self) -> u64 {
        self.canal.guarda.borrow().ultima()
    }

    /// O número da última operação que o aparelho confirmou.
    pub fn confirmadas(&self) -> u64 {
        self.canal.guarda.borrow().confirmadas()
    }

    /// Põe um arquivo no espelho sem gravar nada no aparelho. Serve para conferir um temporário antes
    /// de trocá-lo pelo definitivo.
    pub fn espelhar(&self, nome: &str, bytes: &[u8]) -> Result<(), String> {
        self.canal
            .guarda
            .borrow_mut()
            .espelhar(nome, bytes)
            .map_err(|erro| erro.to_string())
    }

    /// Os bytes de um arquivo como estão no aparelho (lidos pelo worker, sem posse).
    pub async fn ler_arquivo(&self, nome: &str) -> Result<Option<Vec<u8>>, String> {
        let resposta = self
            .canal
            .pedir("ler", &[("nome", JsValue::from_str(nome))], PRAZO_MS)
            .await?;
        let bytes = campo(&resposta, "bytes");
        Ok((!bytes.is_null() && !bytes.is_undefined()).then(|| Uint8Array::new(&bytes).to_vec()))
    }

    /// Os arquivos guardados no aparelho, com a data de cada um (ms): a matéria da lista.
    pub async fn listar_guardados(&self) -> Result<Vec<(String, f64)>, String> {
        let resposta = self.canal.pedir("listar", &[], PRAZO_MS).await?;
        let arquivos = Array::from(&campo(&resposta, "arquivos"));
        Ok(arquivos
            .iter()
            .filter_map(|arquivo| {
                let nome = campo(&arquivo, "nome").as_string()?;
                let data = campo(&arquivo, "data").as_f64().unwrap_or(0.0);
                Some((nome, data))
            })
            .collect())
    }

    /// A situação da gravação para a tela (pendentes e o motivo, se parou).
    pub fn situacao(&self) -> Situacao {
        self.canal.guarda.borrow().situacao()
    }

    /// Avisa a tela da situação nova (depois de cada gravação enfileirada, confirmada ou falha).
    fn avisar(&self) {
        let situacao = self.canal.guarda.borrow().situacao();
        (self.canal.aviso)(situacao);
    }
}

/// Abre o armazenamento: sobe o worker e lista os projetos guardados. `on_mudanca` é chamado a cada
/// operação enfileirada, confirmada ou falha, e quando o armazenamento para, com a situação nova.
pub async fn abrir(on_mudanca: Rc<dyn Fn(Situacao)>) -> Result<ArmazenamentoOpfs, String> {
    let worker = Worker::new(&caminho_worker())
        .map_err(|_| "Este navegador não consegue guardar projetos neste aparelho.".to_owned())?;
    let esperando: Rc<RefCell<HashMap<u64, Pendente>>> = Rc::new(RefCell::new(HashMap::new()));
    let guarda = Rc::new(RefCell::new(Guarda::nova(Box::new(PonteWorker {
        worker: worker.clone(),
    }))));

    let guarda_da_mensagem = Rc::clone(&guarda);
    let esperando_da_mensagem = Rc::clone(&esperando);
    let aviso_da_mensagem = Rc::clone(&on_mudanca);
    let ao_receber = Closure::<dyn FnMut(MessageEvent)>::new(move |evento: MessageEvent| {
        tratar_mensagem(
            &evento.data(),
            &guarda_da_mensagem,
            &esperando_da_mensagem,
            &aviso_da_mensagem,
        );
    });
    worker.set_onmessage(Some(ao_receber.as_ref().unchecked_ref()));
    // O worker vive com a aba: o callback também.
    ao_receber.forget();

    // Se o script não carrega (404, erro de sintaxe) ou o worker morre, nada responde: a guarda
    // para e as esperas em curso voltam com falha, para a tela dizer o que aconteceu.
    let guarda_do_erro = Rc::clone(&guarda);
    let esperando_do_erro = Rc::clone(&esperando);
    let aviso_do_erro = Rc::clone(&on_mudanca);
    let ao_falhar = Closure::<dyn FnMut(ErrorEvent)>::new(move |_evento: ErrorEvent| {
        const MOTIVO: &str = "o armazenamento deste aparelho parou de responder";
        guarda_do_erro.borrow_mut().falhar(MOTIVO.to_owned());
        rejeitar_esperas(&esperando_do_erro, MOTIVO);
        aviso_do_erro(guarda_do_erro.borrow().situacao());
    });
    worker.set_onerror(Some(ao_falhar.as_ref().unchecked_ref()));
    ao_falhar.forget();

    let canal = Rc::new(Canal {
        worker,
        esperando,
        proximo_id: Cell::new(0),
        guarda,
        aviso: on_mudanca,
    });
    let armazenamento = ArmazenamentoOpfs { canal };
    armazenamento
        .canal
        .pedir("listar", &[], PRAZO_CARGA_MS)
        .await
        .map_err(|motivo| {
            web_sys::console::warn_1(&JsValue::from_str(&format!(
                "armazenamento não subiu: {motivo}"
            )));
            texto_da_falha_ao_preparar(&motivo)
        })?;
    Ok(armazenamento)
}

/// Texto fixo do `UnknownError` do WebKit: é o que `navigator.storage.getDirectory()` devolve na aba
/// privada do Safari, onde não há OPFS.
const MOTIVO_ABA_PRIVADA: &str = "unknown transient reason";

/// A mensagem da tela quando o armazenamento não sobe. Na aba privada a mensagem crua do navegador
/// não diz o que fazer, então vira a instrução de abrir o endereço numa aba normal.
fn texto_da_falha_ao_preparar(motivo: &str) -> String {
    if motivo.contains(MOTIVO_ABA_PRIVADA) {
        "O navegador não deixou guardar projetos neste aparelho. Isso costuma acontecer quando a página está \
         numa aba privada (anônima). Abra este mesmo endereço numa aba normal. Se você já está numa aba normal, \
         toque em Recarregar."
            .to_owned()
    } else {
        format!("Não foi possível preparar o armazenamento deste aparelho ({motivo}).")
    }
}

/// Pede ao navegador que não apague os dados deste site quando o aparelho ficar sem espaço.
/// `true` se ele aceitou.
pub async fn pedir_persistencia() -> bool {
    let Some(janela) = web_sys::window() else {
        return false;
    };
    let Ok(promessa) = janela.navigator().storage().persist() else {
        return false;
    };
    JsFuture::from(promessa)
        .await
        .ok()
        .and_then(|valor| valor.as_bool())
        .unwrap_or(false)
}

/// Avisa as outras abas deste aparelho que a lista de projetos mudou (importar, apagar, salvar).
/// Elas recarregam a lista; nenhuma delas tem o projeto aberto de graça.
pub fn avisar_outras_abas(canal: &web_sys::BroadcastChannel) {
    let _ = canal.post_message(&JsValue::from_str("mudou"));
}

/// Um pedido sem resposta: a `resolve` da promessa de quem pediu, o intervalo do relógio da página
/// que confere o prazo dele, e o acompanhamento (fase, prazo, último pong; ver `crate::prazo`).
struct Pendente {
    resolve: Function,
    intervalo: i32,
    acompanhamento: Acompanhamento,
}

/// A ligação com o worker: manda mensagens e espera as respostas que têm `id`.
struct Canal {
    worker: Worker,
    /// Pedidos sem resposta, pelo `id` da mensagem.
    esperando: Rc<RefCell<HashMap<u64, Pendente>>>,
    proximo_id: Cell<u64>,
    guarda: Rc<RefCell<Guarda>>,
    aviso: Rc<dyn Fn(Situacao)>,
}

impl fmt::Debug for Canal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Canal")
            .field("worker", &self.worker)
            .field("guarda", &self.guarda)
            .finish_non_exhaustive()
    }
}

impl Canal {
    fn enviar_mensagem(&self, pares: &[(&str, JsValue)]) {
        let _ = self.worker.post_message(&objeto(pares));
    }

    /// Manda um pedido com `id` e espera a resposta. `Err` se o worker respondeu `falha`, se não deu
    /// sinal de vida (ver `crate::prazo`), se a operação dele ficou parada numa gravação, se o prazo
    /// venceu depois de ele começar, ou se a mensagem não saiu. Nenhuma dessas falhas para a gravação:
    /// o worker pode estar só atrás de uma gravação lenta, e o disco continua certo. Só a falha de uma
    /// gravação (`erro` ou morte do worker) para a guarda. A resposta atrasada de um pedido já vencido
    /// não chega a ninguém: o pedido saiu da espera antes.
    async fn pedir(
        &self,
        tipo: &str,
        extra: &[(&str, JsValue)],
        prazo_ms: u64,
    ) -> Result<JsValue, String> {
        let id = self.proximo_id.get() + 1;
        self.proximo_id.set(id);
        let mut resolve_guardada: Option<Function> = None;
        let resposta = Promise::new(&mut |resolve, _rejeitar| resolve_guardada = Some(resolve));
        let resolve =
            resolve_guardada.ok_or_else(|| "a promessa do pedido não nasceu".to_owned())?;
        // O relógio da página: a cada 5 s confere o pedido (ping na fila, prazo depois de começar).
        // O closure vive aqui, no `pedir`: sai de cena quando o pedido termina, junto com o relógio.
        let relogio = Closure::<dyn FnMut()>::new({
            let esperando = Rc::downgrade(&self.esperando);
            let worker = self.worker.clone();
            move || tique_do_pedido(&esperando, &worker, id)
        });
        let janela = web_sys::window().ok_or_else(|| "sem janela".to_owned())?;
        let intervalo = janela
            .set_interval_with_callback_and_timeout_and_arguments_0(
                relogio.as_ref().unchecked_ref(),
                INTERVALO_MS as i32,
            )
            .map_err(|_| "o navegador não aceitou o relógio do pedido".to_owned())?;
        self.esperando.borrow_mut().insert(
            id,
            Pendente {
                resolve,
                intervalo,
                acompanhamento: Acompanhamento::novo(agora(), prazo_ms),
            },
        );
        let mut pares: Vec<(&str, JsValue)> = vec![
            ("tipo", JsValue::from_str(tipo)),
            ("id", JsValue::from_f64(id as f64)),
        ];
        pares.extend(extra.iter().map(|(k, v)| (*k, v.clone())));
        if self.worker.post_message(&objeto(&pares)).is_err() {
            tirar_pedido(&self.esperando, id);
            return Err("o navegador não aceitou o pedido ao armazenamento".to_owned());
        }
        let chegou = JsFuture::from(resposta).await;
        // Ou a resposta chegou, ou o pedido foi dado como falho e já saiu da espera: o relógio para aqui.
        tirar_pedido(&self.esperando, id);
        let resposta = chegou.map_err(|_| "o armazenamento não respondeu".to_owned())?;
        match campo(&resposta, "tipo").as_string().as_deref() {
            Some("prazo") => {
                // Uma posse ou reserva vencida pode ainda rodar no worker e pegar o lock depois: `desistir`
                // faz o worker soltar o que este pedido pegou (ou não rodá-lo, se ainda está na fila).
                if matches!(tipo, "posse" | "reservar") {
                    let _ = self.worker.post_message(&objeto(&[
                        ("tipo", JsValue::from_str("desistir")),
                        ("id", JsValue::from_f64(id as f64)),
                    ]));
                }
                Err(campo(&resposta, "mensagem")
                    .as_string()
                    .unwrap_or_else(|| "o armazenamento não respondeu".to_owned()))
            }
            Some("falha") => Err(campo(&resposta, "mensagem")
                .as_string()
                .unwrap_or_else(|| "falha no armazenamento".to_owned())),
            _ => Ok(resposta),
        }
    }
}

/// Envia as operações do espelho para o worker, no formato que `opfs-worker.js` lê.
#[derive(Debug)]
struct PonteWorker {
    worker: Worker,
}

impl Saida for PonteWorker {
    fn enviar(&self, n: u64, operacao: &Operacao) -> Result<(), String> {
        let mut pares: Vec<(&str, JsValue)> = vec![("tipo", JsValue::from_str("op"))];
        pares.push(("n", JsValue::from_f64(n as f64)));
        match operacao {
            Operacao::Gravar { nome, bytes } => {
                pares.push(("operacao", JsValue::from_str("gravar")));
                pares.push(("nome", JsValue::from_str(nome)));
                pares.push(("bytes", Uint8Array::from(bytes.as_slice()).into()));
            }
            Operacao::Acrescentar { nome, bytes } => {
                pares.push(("operacao", JsValue::from_str("acrescentar")));
                pares.push(("nome", JsValue::from_str(nome)));
                pares.push(("bytes", Uint8Array::from(bytes.as_slice()).into()));
            }
            Operacao::Apagar { nome } => {
                pares.push(("operacao", JsValue::from_str("apagar")));
                pares.push(("nome", JsValue::from_str(nome)));
            }
        }
        self.worker
            .post_message(&objeto(&pares))
            .map_err(|_| "o navegador não aceitou a gravação".to_owned())
    }
}

/// Trata uma mensagem do worker: confirma ou falha uma operação, ou entrega a uma espera. `comecou` e
/// `pong` não entregam nada: são sinais para o acompanhamento do pedido (ver `crate::prazo`).
fn tratar_mensagem(
    dados: &JsValue,
    guarda: &RefCell<Guarda>,
    esperando: &RefCell<HashMap<u64, Pendente>>,
    aviso: &Rc<dyn Fn(Situacao)>,
) {
    match campo(dados, "tipo").as_string().as_deref() {
        Some("feito") => {
            let n = campo(dados, "n").as_f64().unwrap_or(0.0) as u64;
            guarda.borrow_mut().confirmar(n);
            aviso(guarda.borrow().situacao());
        }
        Some("erro") => {
            let motivo = campo(dados, "mensagem")
                .as_string()
                .unwrap_or_else(|| "falha ao gravar".to_owned());
            guarda
                .borrow_mut()
                .falhar(format!("uma gravação falhou ({motivo})"));
            aviso(guarda.borrow().situacao());
        }
        // Depois de uma falha, o worker recusa as seguintes: a falha já está na guarda.
        Some("recusada") => {}
        Some("comecou") => {
            let id = campo(dados, "id").as_f64().unwrap_or(0.0) as u64;
            if let Some(pendente) = esperando.borrow_mut().get_mut(&id) {
                pendente.acompanhamento.comecou(agora());
            }
        }
        Some("pong") => {
            let id = campo(dados, "id").as_f64().unwrap_or(0.0) as u64;
            let ocupado = campo(dados, "ocupadoHaMs").as_f64().unwrap_or(0.0) as u64;
            let limite = campo(dados, "limiteMs")
                .as_f64()
                .map_or(LIMITE_OCUPADO_MS, |ms| ms as u64);
            // Calcula dentro de um bloco: o empréstimo do mapa acaba antes de a espera ser tirada.
            let acao = esperando
                .borrow_mut()
                .get_mut(&id)
                .map(|pendente| pendente.acompanhamento.pong(ocupado, limite));
            if let Some(Acao::Falhar(motivo)) = acao {
                concluir_pedido(esperando, id, &falha_de("prazo", texto_do_motivo(motivo)));
            }
        }
        Some("listado") | Some("posse") | Some("reservado") | Some("lido")
        | Some("sincronizado") | Some("falha") => {
            let id = campo(dados, "id").as_f64().unwrap_or(0.0) as u64;
            concluir_pedido(esperando, id, dados);
        }
        _ => {}
    }
}

/// O relógio da página para o pedido `id`: pergunta ao acompanhamento o que fazer e age (ping ou falha).
/// Se o pedido já saiu da espera (ou a casca já não existe), não faz nada.
fn tique_do_pedido(esperando: &Weak<RefCell<HashMap<u64, Pendente>>>, worker: &Worker, id: u64) {
    let Some(esperando) = esperando.upgrade() else {
        return;
    };
    let acao = esperando
        .borrow_mut()
        .get_mut(&id)
        .map(|pendente| pendente.acompanhamento.tique(agora()));
    match acao {
        Some(Acao::Pingar) => {
            let _ = worker.post_message(&objeto(&[
                ("tipo", JsValue::from_str("ping")),
                ("id", JsValue::from_f64(id as f64)),
            ]));
        }
        Some(Acao::Falhar(motivo)) => {
            concluir_pedido(&esperando, id, &falha_de("prazo", texto_do_motivo(motivo)));
        }
        Some(Acao::Esperar) | None => {}
    }
}

/// Tira o pedido `id` da espera e para o relógio dele. Não entrega nada: quem pediu já saiu, ou nunca
/// chegou a sair (o envio falhou).
fn tirar_pedido(esperando: &RefCell<HashMap<u64, Pendente>>, id: u64) {
    let pendente = esperando.borrow_mut().remove(&id);
    if let Some(pendente) = pendente {
        parar_relogio(pendente.intervalo);
    }
}

/// Tira o pedido `id` da espera e entrega `valor` a quem pediu. O relógio para antes da entrega.
fn concluir_pedido(esperando: &RefCell<HashMap<u64, Pendente>>, id: u64, valor: &JsValue) {
    // Tira do mapa antes de chamar: a `resolve` não pode segurar o empréstimo.
    let pendente = esperando.borrow_mut().remove(&id);
    if let Some(pendente) = pendente {
        parar_relogio(pendente.intervalo);
        let _ = pendente.resolve.call1(&JsValue::NULL, valor);
    }
}

/// Entrega uma falha a todas as esperas em curso (o worker morreu ou não carregou).
fn rejeitar_esperas(esperando: &RefCell<HashMap<u64, Pendente>>, motivo: &str) {
    let pendentes: Vec<Pendente> = esperando.borrow_mut().drain().map(|(_, p)| p).collect();
    for pendente in pendentes {
        parar_relogio(pendente.intervalo);
        let _ = pendente
            .resolve
            .call1(&JsValue::NULL, &falha_de("falha", motivo));
    }
}

/// Para o relógio de um pedido (`clearInterval`).
fn parar_relogio(intervalo: i32) {
    if let Some(janela) = web_sys::window() {
        janela.clear_interval_with_handle(intervalo);
    }
}

/// A mensagem da tela para um pedido que a página deu como falho pelo acompanhamento.
fn texto_do_motivo(motivo: Motivo) -> &'static str {
    match motivo {
        Motivo::SemPong | Motivo::PrazoVencido => "o armazenamento não respondeu a tempo",
        Motivo::Parado => "o armazenamento está parado há mais de um minuto; exporte o projeto",
    }
}

/// O instante atual do relógio da página, em milissegundos.
fn agora() -> u64 {
    js_sys::Date::now() as u64
}

/// Um objeto `{tipo, mensagem}`, a resposta de falha de um pedido.
fn falha_de(tipo: &str, mensagem: &str) -> JsValue {
    objeto(&[
        ("tipo", JsValue::from_str(tipo)),
        ("mensagem", JsValue::from_str(mensagem)),
    ])
}

/// Os nomes dos arquivos de uma resposta `posse` ou `listado`.
fn nomes_da_resposta(resposta: &JsValue) -> Vec<String> {
    Array::from(&campo(resposta, "arquivos"))
        .iter()
        .filter_map(|arquivo| campo(&arquivo, "nome").as_string())
        .collect()
}

/// Os arquivos de uma resposta `posse` com bytes: (nome, bytes).
fn arquivos_com_bytes(resposta: &JsValue) -> Vec<(String, Vec<u8>)> {
    Array::from(&campo(resposta, "arquivos"))
        .iter()
        .filter_map(|arquivo| {
            let nome = campo(&arquivo, "nome").as_string()?;
            let bytes = campo(&arquivo, "bytes");
            (!bytes.is_undefined()).then(|| (nome, Uint8Array::new(&bytes).to_vec()))
        })
        .collect()
}

/// Um objeto JavaScript com as propriedades dadas.
fn objeto(pares: &[(&str, JsValue)]) -> JsValue {
    let objeto = Object::new();
    for (chave, valor) in pares {
        let _ = Reflect::set(&objeto, &JsValue::from_str(chave), valor);
    }
    objeto.into()
}

/// A propriedade `nome` de um objeto JavaScript (`undefined` se não existe).
fn campo(valor: &JsValue, nome: &str) -> JsValue {
    Reflect::get(valor, &JsValue::from_str(nome)).unwrap_or(JsValue::UNDEFINED)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn falha_da_aba_privada_manda_abrir_numa_aba_normal() {
        let motivo = "The operation failed for an unknown transient reason (e.g. out of memory).";
        assert_eq!(
            texto_da_falha_ao_preparar(motivo),
            "O navegador não deixou guardar projetos neste aparelho. Isso costuma acontecer quando a página está \
             numa aba privada (anônima). Abra este mesmo endereço numa aba normal. Se você já está numa aba normal, \
             toque em Recarregar."
        );
    }

    #[test]
    fn outra_falha_mantem_o_motivo_entre_parenteses() {
        assert_eq!(
            texto_da_falha_ao_preparar("o armazenamento não respondeu a tempo"),
            "Não foi possível preparar o armazenamento deste aparelho (o armazenamento não respondeu a tempo)."
        );
    }

    #[test]
    fn motivo_vazio_cai_na_mensagem_geral() {
        assert_eq!(
            texto_da_falha_ao_preparar(""),
            "Não foi possível preparar o armazenamento deste aparelho ()."
        );
    }

    #[test]
    fn fnv1a64_do_vazio_e_o_deslocamento_inicial() {
        assert_eq!(fnv1a64(b""), 0xcbf2_9ce4_8422_2325);
    }

    #[test]
    fn fnv1a64_de_a() {
        assert_eq!(fnv1a64(b"a"), 0xaf63_dc4c_8601_ec8c);
    }

    #[test]
    fn caminho_do_worker_leva_o_hash_de_16_digitos_do_arquivo() {
        let caminho = caminho_worker();
        let (arquivo, hash) = caminho.split_once("?v=").expect("o caminho tem ?v=");
        assert_eq!(arquivo, "opfs-worker.js");
        assert_eq!(hash.len(), 16);
        assert!(
            hash.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        );
        assert_eq!(
            hash,
            format!("{:016x}", fnv1a64(include_bytes!("../opfs-worker.js")))
        );
    }
}
