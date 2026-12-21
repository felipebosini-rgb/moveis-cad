//! O armazenamento do iPad (T0-c3): o espelho de [`crate::guarda`] ligado ao worker de OPFS
//! (`opfs-worker.js`). O `arquivo` usa o trait síncrono; o que o Safari exige (sync access handle)
//! só existe no worker, então cada gravação vira uma mensagem numerada para ele, em ordem.
//!
//! - [`abrir`]: sobe o worker, carrega no espelho tudo o que está em `projetos/` e devolve o
//!   armazenamento. Só depois disso se abre um projeto.
//! - [`ArmazenamentoOpfs::posse`]: pede o lock do projeto (Web Locks, no worker). Sem o lock, o
//!   projeto abre só para leitura, porque outra aba já o está editando.
//! - [`ArmazenamentoOpfs::situacao`] e o `on_mudanca`: o que a tela mostra no rodapé.
//!
//! Compila em todos os alvos (o `web-sys` é o mesmo); só roda no navegador.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::io;
use std::rc::Rc;

use arquivo::Armazenamento;
use js_sys::{Array, Function, Object, Promise, Reflect, Uint8Array};
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{MessageEvent, Worker};

use crate::guarda::{Guarda, Operacao, Saida, Situacao};

/// O caminho do worker na pasta do build (o trunk o copia por `data-trunk rel="copy-file"`).
const CAMINHO_WORKER: &str = "opfs-worker.js";

/// O armazenamento do iPad: um espelho compartilhado, clonável, que o `arquivo` usa como trait.
#[derive(Clone, Debug)]
pub struct ArmazenamentoOpfs {
    guarda: Rc<RefCell<Guarda>>,
    canal: Rc<Canal>,
}

impl Armazenamento for ArmazenamentoOpfs {
    fn ler(&self, nome: &str) -> io::Result<Option<Vec<u8>>> {
        self.guarda.borrow().ler(nome)
    }

    fn gravar(&mut self, nome: &str, bytes: &[u8]) -> io::Result<()> {
        self.guarda.borrow_mut().gravar(nome, bytes)
    }

    fn acrescentar(&mut self, nome: &str, bytes: &[u8]) -> io::Result<()> {
        self.guarda.borrow_mut().acrescentar(nome, bytes)
    }

    fn apagar(&mut self, nome: &str) -> io::Result<()> {
        self.guarda.borrow_mut().apagar(nome)
    }

    fn listar(&self) -> io::Result<Vec<String>> {
        self.guarda.borrow().listar()
    }
}

impl ArmazenamentoOpfs {
    /// Pede a posse do projeto `base` ao worker. `Ok(true)`: esta aba escreve. `Ok(false)`: outra
    /// aba tem o projeto, e aqui ele fica só de leitura até [`soltar`](Self::soltar).
    pub async fn posse(&self, base: &str) -> Result<bool, String> {
        let resposta = self
            .canal
            .pedir("posse", &[("base", JsValue::from_str(base))])
            .await?;
        let ok = campo(&resposta, "ok").as_bool().unwrap_or(false);
        self.guarda.borrow_mut().definir_somente_leitura(!ok);
        Ok(ok)
    }

    /// Solta a posse e volta a permitir escrita (sem projeto aberto, nada é só de leitura).
    pub fn soltar(&self) {
        self.canal
            .enviar_mensagem(&[("tipo", JsValue::from_str("soltar"))]);
        self.guarda.borrow_mut().definir_somente_leitura(false);
    }

    pub fn somente_leitura(&self) -> bool {
        self.guarda.borrow().somente_leitura()
    }

    /// A data (ms) da última gravação do arquivo `nome`, se ele está guardado.
    pub fn data_de(&self, nome: &str) -> Option<f64> {
        self.guarda.borrow().data_de(nome)
    }
}

/// Abre o armazenamento: sobe o worker e carrega o que já está guardado no aparelho. `on_mudanca`
/// é chamado a cada operação confirmada (ou com erro), com a situação nova.
pub async fn abrir(on_mudanca: Rc<dyn Fn(Situacao)>) -> Result<ArmazenamentoOpfs, String> {
    let worker = Worker::new(CAMINHO_WORKER)
        .map_err(|_| "Este navegador não consegue guardar projetos neste iPad.".to_owned())?;
    let esperando: Rc<RefCell<HashMap<u64, Function>>> = Rc::new(RefCell::new(HashMap::new()));
    let guarda = Rc::new(RefCell::new(Guarda::nova(
        Box::new(PonteWorker {
            worker: worker.clone(),
        }),
        Box::new(js_sys::Date::now),
    )));

    let guarda_da_mensagem = Rc::clone(&guarda);
    let esperando_da_mensagem = Rc::clone(&esperando);
    let ao_receber = Closure::<dyn FnMut(MessageEvent)>::new(move |evento: MessageEvent| {
        tratar_mensagem(
            &evento.data(),
            &guarda_da_mensagem,
            &esperando_da_mensagem,
            &on_mudanca,
        );
    });
    worker.set_onmessage(Some(ao_receber.as_ref().unchecked_ref()));
    // O worker vive com a aba: o callback também.
    ao_receber.forget();

    let canal = Rc::new(Canal {
        worker,
        esperando,
        proximo_id: Cell::new(0),
    });
    let armazenamento = ArmazenamentoOpfs {
        guarda,
        canal: Rc::clone(&canal),
    };

    let resposta = canal.pedir("carregar", &[]).await?;
    let arquivos = Array::from(&campo(&resposta, "arquivos"));
    for arquivo in arquivos.iter() {
        let nome = campo(&arquivo, "nome").as_string();
        let bytes = Uint8Array::new(&campo(&arquivo, "bytes")).to_vec();
        let data = campo(&arquivo, "data").as_f64().unwrap_or(0.0);
        if let Some(nome) = nome {
            // Um nome que o espelho recusa (não deveria existir) fica de fora da lista.
            let _ = armazenamento
                .guarda
                .borrow_mut()
                .carregar(&nome, &bytes, data);
        }
    }
    Ok(armazenamento)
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

/// A ligação com o worker: manda mensagens e espera as respostas que têm `id` (carregar, posse).
#[derive(Debug)]
struct Canal {
    worker: Worker,
    /// Respostas pendentes, pelo `id` da mensagem: a `resolve` da promessa de quem pediu.
    esperando: Rc<RefCell<HashMap<u64, Function>>>,
    proximo_id: Cell<u64>,
}

impl Canal {
    fn enviar_mensagem(&self, pares: &[(&str, JsValue)]) {
        let _ = self.worker.post_message(&objeto(pares));
    }

    /// Manda um pedido com `id` e espera a resposta do worker. `Err` se o worker respondeu
    /// `falha` ou se a mensagem não saiu.
    async fn pedir(&self, tipo: &str, extra: &[(&str, JsValue)]) -> Result<JsValue, String> {
        let id = self.proximo_id.get() + 1;
        self.proximo_id.set(id);
        let esperando = Rc::clone(&self.esperando);
        let promessa = Promise::new(&mut |resolve, _rejeitar| {
            esperando.borrow_mut().insert(id, resolve);
        });
        let mut pares: Vec<(&str, JsValue)> = vec![
            ("tipo", JsValue::from_str(tipo)),
            ("id", JsValue::from_f64(id as f64)),
        ];
        pares.extend(extra.iter().map(|(k, v)| (*k, v.clone())));
        self.worker
            .post_message(&objeto(&pares))
            .map_err(|_| "o navegador não aceitou o pedido ao armazenamento".to_owned())?;
        let resposta = JsFuture::from(promessa)
            .await
            .map_err(|_| "o armazenamento não respondeu".to_owned())?;
        if campo(&resposta, "tipo").as_string().as_deref() == Some("falha") {
            return Err(campo(&resposta, "mensagem")
                .as_string()
                .unwrap_or_else(|| "falha no armazenamento".to_owned()));
        }
        Ok(resposta)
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

/// Trata uma resposta do worker: confirma ou falha uma operação, ou entrega a uma espera.
fn tratar_mensagem(
    dados: &JsValue,
    guarda: &RefCell<Guarda>,
    esperando: &RefCell<HashMap<u64, Function>>,
    on_mudanca: &Rc<dyn Fn(Situacao)>,
) {
    match campo(dados, "tipo").as_string().as_deref() {
        Some("feito") | Some("erro") => {
            let n = campo(dados, "n").as_f64().unwrap_or(0.0) as u64;
            {
                let mut g = guarda.borrow_mut();
                if campo(dados, "tipo").as_string().as_deref() == Some("feito") {
                    g.confirmar(n);
                } else {
                    let motivo = campo(dados, "mensagem")
                        .as_string()
                        .unwrap_or_else(|| "falha ao gravar".to_owned());
                    g.falhar(n, motivo);
                }
            }
            let situacao = guarda.borrow().situacao();
            on_mudanca(situacao);
        }
        Some("carregado") | Some("posse") | Some("falha") => {
            let id = campo(dados, "id").as_f64().unwrap_or(0.0) as u64;
            // Tira do mapa antes de chamar: a `resolve` não pode segurar o empréstimo.
            let espera = esperando.borrow_mut().remove(&id);
            if let Some(resolve) = espera {
                let _ = resolve.call1(&JsValue::NULL, dados);
            }
        }
        _ => {}
    }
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
