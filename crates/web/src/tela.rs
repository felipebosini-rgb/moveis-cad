//! As telas do iPad (Leptos, em português): a tela inicial com os projetos guardados neste iPad
//! (abrir, exportar, apagar) e a importação de um `.axarq`; o projeto aberto, com a planta, a
//! vista 3D, renomear e salvar; a recuperação de alterações não salvas; e o rodapé com a situação
//! da gravação.
//!
//! Os alvos de toque têm pelo menos 44 px. A área da planta é a única com `touch-action: none`
//! (o CSS está em `index.html`), para a página não rolar nem dar zoom enquanto se desenha.

use std::cell::RefCell;
use std::cmp::Ordering;
use std::rc::Rc;
use std::sync::Arc;

use arquivo::{
    AberturaLocal, Armazenamento, AvisoLocal, DocumentoLocal, FalhaRecuperacao, Pronto,
    RecuperacaoLocal,
};
use js_sys::{Array, Uint8Array};
use leptos::prelude::*;
use leptos::reactive::owner::LocalStorage;
use leptos::task::spawn_local;
use modelo::Projeto;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{Element, PointerEvent};

use crate::abrir::{Aberto, LIMITES_IPAD, texto_do_aviso, verificar_tamanho};
use crate::gesto::{Gestos, Ponto, Vista};
use crate::guarda::Situacao;
use crate::opfs::{self, ArmazenamentoOpfs};
use crate::orbita::Orbita;
use crate::planta::{self, PlantaSvg};
use crate::projetos::{
    EXTENSAO, base_do_axarq, e_do_projeto, escolher_base_livre, nome_base_seguro,
};
use crate::relogio::RelogioNavegador;
use crate::resumo::Resumo;

/// O que a tela mostra agora.
#[derive(Clone, Debug)]
enum Estado {
    /// Subindo o armazenamento do aparelho (o worker e a carga dos projetos).
    Iniciando,
    /// A lista de projetos deste iPad.
    Inicial,
    /// Abrindo um projeto (posse, leitura).
    Carregando,
    /// Um projeto com alterações não salvas: recuperar ou descartar.
    Recuperar {
        base: String,
        passos: usize,
        erro: Option<String>,
    },
    /// Um projeto aberto.
    Aberto(Box<Visto>),
    /// Falha que impede tudo (por exemplo, o armazenamento não sobe).
    Erro(String),
}

/// Um projeto aberto, já convertido em texto e em planta para a tela. O projeto fica guardado
/// (em `Arc`) para a vista 3D, que monta a cena dele quando a aba é escolhida.
#[derive(Clone, Debug)]
struct Visto {
    somente_leitura: bool,
    alteracoes_pendentes: bool,
    resumo: Resumo,
    planta: Result<PlantaSvg, String>,
    avisos: Vec<String>,
    projeto: Arc<Projeto>,
}

impl Visto {
    fn de(aberto: Aberto, somente_leitura: bool, alteracoes_pendentes: bool) -> Visto {
        Visto {
            somente_leitura,
            alteracoes_pendentes,
            resumo: Resumo::de(&aberto.projeto),
            planta: planta::gerar(&aberto.projeto).map_err(|motivo| motivo.mensagem().to_owned()),
            avisos: aberto.avisos,
            projeto: Arc::new(aberto.projeto),
        }
    }
}

/// O projeto aberto nesta aba: o documento (com o diário), o projeto em memória e o que a tela
/// mostra sobre ele. Fica numa `StoredValue` local (o documento não é `Send`).
struct Sessao {
    base: String,
    doc: DocumentoLocal<ArmazenamentoOpfs>,
    projeto: Projeto,
    avisos: Vec<String>,
    somente_leitura: bool,
    alteracoes_pendentes: bool,
}

/// Um projeto da lista da tela inicial.
#[derive(Clone, Debug, PartialEq)]
struct Item {
    base: String,
    gravado_em: Option<f64>,
}

/// Uma mensagem para a pessoa: erro (caixa vermelha, com o alerta) ou aviso comum.
#[derive(Clone, Debug, PartialEq)]
struct Aviso {
    erro: bool,
    texto: String,
}

/// Mostra uma falha na tela (fica até a próxima ação).
fn aviso_erro(ctx: Ctx, texto: impl Into<String>) {
    ctx.aviso.set(Some(Aviso {
        erro: true,
        texto: texto.into(),
    }));
}

/// Mostra uma confirmação na tela (fica até a próxima ação).
fn aviso_ok(ctx: Ctx, texto: impl Into<String>) {
    ctx.aviso.set(Some(Aviso {
        erro: false,
        texto: texto.into(),
    }));
}

/// A mensagem da tela, se há uma: erro com `role="alert"`, ou aviso com `role="status"`.
fn aviso_da_tela(ctx: Ctx) -> Option<AnyView> {
    ctx.aviso.get().map(|aviso| {
        if aviso.erro {
            view! { <p class="erro" role="alert">{aviso.texto}</p> }.into_any()
        } else {
            view! { <p class="aviso" role="status">{aviso.texto}</p> }.into_any()
        }
    })
}

/// Os sinais e os armazenamentos que as telas compartilham. Tudo `Copy`, para os manipuladores
/// de evento e as tarefas assíncronas levarem uma cópia.
#[derive(Clone, Copy)]
struct Ctx {
    estado: RwSignal<Estado>,
    lista: RwSignal<Vec<Item>>,
    aviso: RwSignal<Option<Aviso>>,
    confirmar_apagar: RwSignal<Option<String>>,
    situacao: RwSignal<Situacao>,
    persistencia: RwSignal<Option<bool>>,
    guarda: StoredValue<Option<ArmazenamentoOpfs>, LocalStorage>,
    sessao: StoredValue<Option<Sessao>, LocalStorage>,
    recuperacao: StoredValue<Option<RecuperacaoLocal<ArmazenamentoOpfs>>, LocalStorage>,
}

/// Qual vista do projeto aberto está na tela.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Aba {
    Planta,
    Tres,
}

/// A marca de `aria-selected` de uma aba.
fn marca(selecionada: bool) -> &'static str {
    if selecionada { "true" } else { "false" }
}

/// A cena 3D do projeto aberto: montada na primeira ida à aba 3D e guardada até o projeto ser
/// fechado (não se remonta a cada volta). Fora do navegador não há vista 3D, então não há cena.
#[cfg(target_arch = "wasm32")]
type Cena3d = Option<crate::vista_3d::CenaDaVista>;
#[cfg(not(target_arch = "wasm32"))]
type Cena3d = ();

/// O corpo da vista 3D: no navegador, o canvas com WebGPU, com a cena e a órbita guardadas no
/// projeto aberto; fora dele (só nos testes do Linux), uma frase no lugar.
#[cfg(target_arch = "wasm32")]
fn corpo_3d(
    projeto: &Projeto,
    cena: StoredValue<Cena3d, LocalStorage>,
    orbita: RwSignal<Orbita>,
) -> AnyView {
    let pronta = match cena.get_value() {
        Some(pronta) => pronta,
        None => {
            let nova = crate::vista_3d::CenaDaVista::montar(projeto);
            cena.set_value(Some(nova.clone()));
            nova
        }
    };
    view! { <crate::vista_3d::Vista3d cena=pronta orbita=orbita /> }.into_any()
}

#[cfg(not(target_arch = "wasm32"))]
fn corpo_3d(
    _projeto: &Projeto,
    _cena: StoredValue<Cena3d, LocalStorage>,
    _orbita: RwSignal<Orbita>,
) -> AnyView {
    view! { <p class="aviso">"A vista 3D só existe no navegador."</p> }.into_any()
}

/// O relógio do navegador para o documento local.
fn relogio() -> Arc<dyn arquivo::Relogio> {
    Arc::new(RelogioNavegador)
}

/// Lê os bytes de um arquivo escolhido (o `File` do navegador).
async fn ler_bytes(arquivo: &web_sys::File) -> Result<Vec<u8>, String> {
    let buffer = JsFuture::from(arquivo.array_buffer())
        .await
        .map_err(|_| "Não foi possível ler o arquivo escolhido.".to_owned())?;
    Ok(Uint8Array::new(&buffer).to_vec())
}

/// Os avisos do `arquivo` em português. Aberto só para leitura, o aviso de "sem proteção" não
/// vale (quem tem a posse é a outra janela).
fn textos_dos_avisos(avisos: &[AvisoLocal], somente_leitura: bool) -> Vec<String> {
    avisos
        .iter()
        .filter(|aviso| !(somente_leitura && matches!(aviso, AvisoLocal::SemProtecao { .. })))
        .map(texto_do_aviso)
        .collect()
}

/// A data (ms) em dia/mês/ano e hora, pelo fuso do aparelho.
fn data_local(ms: f64) -> String {
    let data = js_sys::Date::new(&JsValue::from_f64(ms));
    format!(
        "{:02}/{:02}/{} {:02}:{:02}",
        data.get_date(),
        data.get_month() + 1,
        data.get_full_year(),
        data.get_hours(),
        data.get_minutes()
    )
}

/// O rodapé: o que está no aparelho e o que ainda está sendo guardado.
fn texto_do_rodape(situacao: &Situacao) -> String {
    if let Some(erro) = &situacao.erro {
        return format!("Não foi possível guardar: {erro}. Exporte para não perder.");
    }
    if situacao.pendentes > 0 {
        "Guardando…".to_owned()
    } else {
        "Guardado só neste iPad: exporte para não perder".to_owned()
    }
}

/// A linha sobre a proteção do navegador, quando já se sabe a resposta.
fn texto_da_persistencia(persistido: Option<bool>) -> Option<&'static str> {
    match persistido {
        Some(true) => Some("Armazenamento protegido pelo navegador."),
        Some(false) => Some(
            "O Safari pode apagar estes projetos se o iPad ficar sem espaço. Exporte-os para não perder.",
        ),
        None => None,
    }
}

/// Recarrega a lista de projetos a partir do armazenamento (mais recentes primeiro).
fn atualizar_lista(ctx: Ctx) {
    let itens = ctx.guarda.with_value(|guarda| {
        let Some(guarda) = guarda else {
            return Vec::new();
        };
        let nomes = guarda.listar().unwrap_or_default();
        let mut itens: Vec<Item> = nomes
            .iter()
            .filter_map(|nome| base_do_axarq(nome))
            .map(|base| Item {
                gravado_em: guarda.data_de(&format!("{base}{EXTENSAO}")),
                base: base.to_owned(),
            })
            .collect();
        itens.sort_by(|a, b| {
            b.gravado_em
                .partial_cmp(&a.gravado_em)
                .unwrap_or(Ordering::Equal)
                .then_with(|| a.base.cmp(&b.base))
        });
        itens
    });
    ctx.lista.set(itens);
}

/// Volta à lista: fecha o projeto desta aba (a posse é solta) e recarrega a lista.
fn voltar_inicio(ctx: Ctx) {
    ctx.sessao.set_value(None);
    ctx.recuperacao.set_value(None);
    ctx.confirmar_apagar.set(None);
    ctx.guarda.with_value(|guarda| {
        if let Some(guarda) = guarda {
            guarda.soltar();
        }
    });
    ctx.estado.set(Estado::Inicial);
    atualizar_lista(ctx);
}

/// Pede a persistência do navegador uma vez (na primeira gravação) e guarda a resposta.
fn pedir_persistencia_uma_vez(ctx: Ctx) {
    if ctx.persistencia.get_untracked().is_some() {
        return;
    }
    spawn_local(async move {
        let aceita = opfs::pedir_persistencia().await;
        ctx.persistencia.set(Some(aceita));
    });
}

/// Mostra um projeto já aberto na tela (com a sessão guardada nesta aba).
fn mostrar_sessao(ctx: Ctx) {
    let visto = ctx.sessao.with_value(|sessao| {
        sessao.as_ref().map(|s| {
            Visto::de(
                Aberto {
                    projeto: s.projeto.clone(),
                    avisos: s.avisos.clone(),
                },
                s.somente_leitura,
                s.alteracoes_pendentes,
            )
        })
    });
    if let Some(visto) = visto {
        ctx.estado.set(Estado::Aberto(Box::new(visto)));
    }
}

/// Abre o projeto `base`: pede a posse (se outra aba o tem, abre só para leitura), abre o
/// documento e mostra o projeto, ou a recuperação se há alterações não salvas.
fn abrir_projeto(ctx: Ctx, base: String) {
    ctx.aviso.set(None);
    ctx.estado.set(Estado::Carregando);
    let Some(guarda) = ctx.guarda.get_value() else {
        return;
    };
    spawn_local(async move {
        let somente_leitura = match guarda.posse(&base).await {
            Ok(posse) => !posse,
            Err(motivo) => {
                aviso_erro(ctx, motivo);
                voltar_inicio(ctx);
                return;
            }
        };
        match DocumentoLocal::abrir(guarda, &base, relogio(), LIMITES_IPAD) {
            Ok(AberturaLocal::Pronto(pronto)) => {
                abrir_pronto(ctx, base, *pronto, somente_leitura, false);
            }
            Ok(AberturaLocal::Recuperacao(recuperacao)) => {
                if somente_leitura {
                    aviso_erro(
                        ctx,
                        "Este projeto tem alterações não salvas em outra janela deste iPad. \
                         Feche essa janela ou salve nela, e abra de novo."
                            .to_owned(),
                    );
                    voltar_inicio(ctx);
                } else {
                    let passos = recuperacao.passos();
                    ctx.recuperacao.set_value(Some(*recuperacao));
                    ctx.estado.set(Estado::Recuperar {
                        base,
                        passos,
                        erro: None,
                    });
                }
            }
            Err(erro) => {
                aviso_erro(ctx, erro.to_string());
                voltar_inicio(ctx);
            }
        }
    });
}

/// Guarda o projeto aberto como sessão desta aba e o mostra.
fn abrir_pronto(
    ctx: Ctx,
    base: String,
    pronto: Pronto<ArmazenamentoOpfs>,
    somente_leitura: bool,
    alteracoes_pendentes: bool,
) {
    let avisos = textos_dos_avisos(&pronto.avisos, somente_leitura);
    ctx.sessao.set_value(Some(Sessao {
        base,
        doc: pronto.documento,
        projeto: pronto.projeto,
        avisos,
        somente_leitura,
        alteracoes_pendentes,
    }));
    mostrar_sessao(ctx);
}

/// Aplica (ou descarta) a recuperação de um projeto e o mostra.
fn resolver_recuperacao(ctx: Ctx, recuperar: bool, base: String) {
    let mut tomada = None;
    ctx.recuperacao.update_value(|opcao| tomada = opcao.take());
    let Some(recuperacao) = tomada else {
        return;
    };
    let passos = recuperacao.passos();
    let resultado = if recuperar {
        recuperacao.aplicar()
    } else {
        recuperacao.descartar()
    };
    match resultado {
        Ok(pronto) => {
            // O que foi recuperado ainda não está no arquivo: fica pendente até salvar.
            let pendentes = recuperar && passos > 0;
            abrir_pronto(ctx, base, pronto, false, pendentes);
        }
        Err(falha) => {
            let FalhaRecuperacao { recuperacao, erro } = *falha;
            ctx.recuperacao.set_value(Some(recuperacao));
            ctx.estado.set(Estado::Recuperar {
                base,
                passos,
                erro: Some(erro.to_string()),
            });
        }
    }
}

/// Renomeia o projeto aberto: uma transação real do `modelo`, registrada no diário. Só vai para o
/// `.axarq` com [`salvar`].
fn renomear(ctx: Ctx, novo: String) {
    let novo = novo.trim().to_owned();
    ctx.sessao.update_value(|opcao| {
        let Some(sessao) = opcao.as_mut() else {
            return;
        };
        if sessao.somente_leitura {
            return;
        }
        match sessao.projeto.transacao("Renomear projeto", |tx| {
            tx.alterar_meta(|meta| meta.nome = novo.clone());
            Ok(())
        }) {
            Ok((_, registro)) => {
                sessao.alteracoes_pendentes = true;
                sessao.avisos.clear();
                if let Err(erro) = sessao.doc.registrar(&registro) {
                    sessao
                        .avisos
                        .push(format!("Nome alterado, mas ainda não protegido: {erro}."));
                }
            }
            Err(erro) => sessao
                .avisos
                .push(format!("Não foi possível renomear: {erro}.")),
        }
    });
    mostrar_sessao(ctx);
}

/// Salva o projeto aberto no `.axarq` (a gravação nova vira a base do diário).
fn salvar(ctx: Ctx) {
    pedir_persistencia_uma_vez(ctx);
    ctx.sessao.update_value(|opcao| {
        let Some(sessao) = opcao.as_mut() else {
            return;
        };
        if sessao.somente_leitura {
            return;
        }
        match sessao.doc.salvar(&sessao.projeto) {
            Ok(avisos) => {
                sessao.alteracoes_pendentes = false;
                sessao.avisos = textos_dos_avisos(&avisos, false);
            }
            Err(erro) => sessao.avisos = vec![format!("Não foi possível salvar: {erro}.")],
        }
    });
    mostrar_sessao(ctx);
}

/// Exporta o projeto aberto (com as alterações feitas, salvas ou não).
fn exportar_aberto(ctx: Ctx) {
    let resultado = ctx.sessao.with_value(|opcao| {
        opcao
            .as_ref()
            .map(|s| (s.base.clone(), s.doc.exportar(&s.projeto)))
    });
    match resultado {
        Some((base, Ok(bytes))) => exportar_arquivo(ctx, base, bytes),
        Some((_, Err(erro))) => aviso_erro(ctx, format!("Não foi possível exportar: {erro}.")),
        None => {}
    }
}

/// Exporta um projeto da lista (o `.axarq` como está guardado).
fn exportar_da_lista(ctx: Ctx, base: String) {
    let lido = ctx
        .guarda
        .with_value(|guarda| guarda.as_ref().map(|g| g.ler(&format!("{base}{EXTENSAO}"))));
    match lido {
        Some(Ok(Some(bytes))) => exportar_arquivo(ctx, base, bytes),
        _ => aviso_erro(ctx, format!("Não foi possível exportar “{base}”.")),
    }
}

/// Entrega o arquivo pela folha de compartilhar do iPad (Salvar em Arquivos, AirDrop...) ou, se
/// o navegador não compartilha arquivos, por download.
fn exportar_arquivo(ctx: Ctx, base: String, bytes: Vec<u8>) {
    spawn_local(async move {
        let nome = format!("{base}{EXTENSAO}");
        if let Err(motivo) = compartilhar_ou_baixar(&nome, &bytes).await {
            aviso_erro(ctx, motivo);
        }
    });
}

async fn compartilhar_ou_baixar(nome: &str, bytes: &[u8]) -> Result<(), String> {
    let janela = web_sys::window().ok_or_else(|| "Sem janela para exportar.".to_owned())?;
    let partes = Array::new();
    partes.push(&Uint8Array::from(bytes));
    let propriedades = web_sys::FilePropertyBag::new();
    propriedades.set_type("application/octet-stream");
    let arquivo =
        web_sys::File::new_with_u8_array_sequence_and_options(&partes, nome, &propriedades)
            .map_err(|_| "Não foi possível preparar o arquivo.".to_owned())?;
    let arquivos = Array::new();
    arquivos.push(&arquivo);
    let dados = web_sys::ShareData::new();
    dados.set_files(&arquivos);
    let navegador = janela.navigator();
    // Só chama a folha de compartilhar se o navegador a tem (sem `navigator.canShare`, o
    // download é o caminho).
    if tem_funcao(&navegador, "canShare")
        && tem_funcao(&navegador, "share")
        && navegador.can_share_with_data(&dados)
    {
        match JsFuture::from(navegador.share_with_data(&dados)).await {
            Ok(_) => return Ok(()),
            // A pessoa fechou a folha de compartilhar: não é erro.
            Err(erro) if nome_do_erro(&erro) == "AbortError" => return Ok(()),
            Err(_) => {}
        }
    }
    baixar(nome, bytes)
}

/// `true` se o objeto tem a função `nome` (o navegador pode não ter a API).
fn tem_funcao(objeto: &JsValue, nome: &str) -> bool {
    js_sys::Reflect::get(objeto, &JsValue::from_str(nome))
        .map(|valor| valor.is_function())
        .unwrap_or(false)
}

fn nome_do_erro(erro: &JsValue) -> String {
    js_sys::Reflect::get(erro, &JsValue::from_str("name"))
        .ok()
        .and_then(|nome| nome.as_string())
        .unwrap_or_default()
}

/// Download pelo `<a download>` (o caminho quando o navegador não compartilha arquivos).
fn baixar(nome: &str, bytes: &[u8]) -> Result<(), String> {
    let janela = web_sys::window().ok_or_else(|| "Sem janela para exportar.".to_owned())?;
    let documento = janela
        .document()
        .ok_or_else(|| "Sem página para exportar.".to_owned())?;
    let partes = Array::new();
    partes.push(&Uint8Array::from(bytes));
    let propriedades = web_sys::BlobPropertyBag::new();
    propriedades.set_type("application/octet-stream");
    let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&partes, &propriedades)
        .map_err(|_| "Não foi possível preparar o arquivo.".to_owned())?;
    let endereco = web_sys::Url::create_object_url_with_blob(&blob)
        .map_err(|_| "Não foi possível exportar o arquivo.".to_owned())?;
    let ancora: web_sys::HtmlAnchorElement = documento
        .create_element("a")
        .map_err(|_| "Não foi possível exportar o arquivo.".to_owned())?
        .dyn_into()
        .map_err(|_| "Não foi possível exportar o arquivo.".to_owned())?;
    ancora.set_href(&endereco);
    ancora.set_download(nome);
    ancora.click();
    Ok(())
}

/// Importa um `.axarq` escolhido para o armazenamento do iPad, com um nome base livre.
fn importar(ctx: Ctx, arquivo: web_sys::File) {
    ctx.aviso.set(None);
    spawn_local(async move {
        if let Err(motivo) = verificar_tamanho(arquivo.size().max(0.0) as u64, &LIMITES_IPAD) {
            aviso_erro(ctx, motivo);
            return;
        }
        let bytes = match ler_bytes(&arquivo).await {
            Ok(bytes) => bytes,
            Err(motivo) => {
                aviso_erro(ctx, motivo);
                return;
            }
        };
        let Some(guarda) = ctx.guarda.get_value() else {
            aviso_erro(
                ctx,
                "O armazenamento deste iPad ainda está subindo. Tente de novo em instantes.",
            );
            return;
        };
        let nomes = guarda.listar().unwrap_or_default();
        let base = escolher_base_livre(&nome_base_seguro(&arquivo.name()), &nomes);
        match DocumentoLocal::importar(guarda, &base, &bytes, relogio(), LIMITES_IPAD) {
            Ok(_) => {
                aviso_ok(ctx, format!("Projeto “{base}” guardado neste iPad."));
                atualizar_lista(ctx);
                pedir_persistencia_uma_vez(ctx);
            }
            Err(erro) => aviso_erro(
                ctx,
                format!("Não foi possível guardar este arquivo: {erro}."),
            ),
        }
    });
}

/// Apaga o projeto (todos os arquivos dele), se nenhuma outra aba o estiver usando.
fn apagar(ctx: Ctx, base: String) {
    ctx.confirmar_apagar.set(None);
    let Some(mut guarda) = ctx.guarda.get_value() else {
        return;
    };
    spawn_local(async move {
        match guarda.posse(&base).await {
            Ok(true) => {
                let nomes = guarda.listar().unwrap_or_default();
                let mut falha = None;
                for nome in nomes.iter().filter(|nome| e_do_projeto(&base, nome)) {
                    if let Err(erro) = guarda.apagar(nome) {
                        falha = Some(erro.to_string());
                        break;
                    }
                }
                guarda.soltar();
                match falha {
                    None => aviso_ok(ctx, format!("Projeto “{base}” apagado deste iPad.")),
                    Some(motivo) => aviso_erro(ctx, format!("Não foi possível apagar: {motivo}.")),
                }
            }
            Ok(false) => {
                guarda.soltar();
                aviso_erro(
                    ctx,
                    "Este projeto está aberto em outra janela deste iPad.".to_owned(),
                );
            }
            Err(motivo) => aviso_erro(ctx, motivo),
        }
        atualizar_lista(ctx);
    });
}

/// A tela inteira: cabeçalho com o botão de importar, o corpo conforme o estado, e o rodapé.
#[component]
pub fn App() -> impl IntoView {
    let ctx = Ctx {
        estado: RwSignal::new(Estado::Iniciando),
        lista: RwSignal::new(Vec::new()),
        aviso: RwSignal::new(None),
        confirmar_apagar: RwSignal::new(None),
        situacao: RwSignal::new(Situacao::default()),
        persistencia: RwSignal::new(None),
        guarda: StoredValue::new_local(None),
        sessao: StoredValue::new_local(None),
        recuperacao: StoredValue::new_local(None),
    };

    // Sobe o armazenamento (worker e carga dos projetos) antes de qualquer abertura.
    let situacao = ctx.situacao;
    spawn_local(async move {
        let ao_mudar: Rc<dyn Fn(Situacao)> = Rc::new(move |nova| situacao.set(nova));
        match opfs::abrir(ao_mudar).await {
            Ok(guarda) => {
                ctx.guarda.set_value(Some(guarda));
                atualizar_lista(ctx);
                ctx.estado.set(Estado::Inicial);
            }
            Err(motivo) => ctx.estado.set(Estado::Erro(motivo)),
        }
    });

    let ao_escolher = move |ev: web_sys::Event| {
        let Some(entrada) = ev
            .target()
            .and_then(|alvo| alvo.dyn_into::<web_sys::HtmlInputElement>().ok())
        else {
            return;
        };
        let arquivo = entrada.files().and_then(|lista| lista.get(0));
        // Limpa a escolha (o `File` já está na mão): assim o mesmo arquivo pode ser escolhido de
        // novo, porque o `change` não dispara para um valor que não mudou.
        entrada.set_value("");
        if let Some(arquivo) = arquivo {
            importar(ctx, arquivo);
        }
    };

    view! {
        <header class="barra">
            <h1>"Axiordos Arq"</h1>
            <label class="botao">
                "Abrir projeto (.axarq)"
                <input type="file" accept=".axarq" class="escolher" on:change=ao_escolher />
            </label>
        </header>
        <main class="corpo">
            {move || match ctx.estado.get() {
                Estado::Iniciando => view! {
                    <p class="aviso">"Preparando o armazenamento deste iPad…"</p>
                }
                .into_any(),
                Estado::Inicial => view! { <Inicio ctx=ctx /> }.into_any(),
                Estado::Carregando => view! { <p class="aviso">"Abrindo o projeto…"</p> }.into_any(),
                Estado::Recuperar { base, passos, erro } => view! {
                    <Recuperacao ctx=ctx base=base passos=passos erro=erro />
                }
                .into_any(),
                Estado::Erro(motivo) => view! {
                    <p class="erro" role="alert">{motivo}</p>
                }
                .into_any(),
                Estado::Aberto(visto) => view! { <ProjetoAberto ctx=ctx visto=*visto /> }.into_any(),
            }}
        </main>
        <footer class="rodape" role="status">
            {move || texto_do_rodape(&ctx.situacao.get())}
        </footer>
    }
}

/// A tela inicial: os projetos deste iPad, com abrir, exportar e apagar.
#[component]
fn Inicio(ctx: Ctx) -> impl IntoView {
    view! {
        <section class="inicio">
            <p>
                "Os projetos ficam guardados neste iPad. Escolha um arquivo .axarq para "
                "trazê-lo para cá, ou abra um dos projetos da lista."
            </p>
        </section>
        <section class="projetos">
            <h2>"Projetos neste iPad"</h2>
            {move || aviso_da_tela(ctx)}
            {move || {
                texto_da_persistencia(ctx.persistencia.get())
                    .map(|texto| view! { <p class="dica">{texto}</p> })
            }}
            {move || {
                let itens = ctx.lista.get();
                if itens.is_empty() {
                    view! {
                        <p class="aviso">
                            "Nenhum projeto guardado neste iPad. Escolha um arquivo .axarq para guardá-lo aqui."
                        </p>
                    }
                    .into_any()
                } else {
                    itens
                        .into_iter()
                        .map(|item| linha_projeto(ctx, item))
                        .collect_view()
                        .into_any()
                }
            }}
        </section>
    }
}

/// Uma linha da lista: o nome, a data da última gravação e as ações (com a confirmação de apagar
/// na própria linha).
fn linha_projeto(ctx: Ctx, item: Item) -> AnyView {
    let rotulo = match item.gravado_em {
        Some(ms) => format!("Última gravação: {}", data_local(ms)),
        None => "Sem data de gravação".to_owned(),
    };
    let base = item.base;
    view! {
        <article class="projeto">
            <div class="projeto-texto">
                <h3>{base.clone()}</h3>
                <p class="dica">{rotulo}</p>
            </div>
            {move || {
                let base_da_linha = base.clone();
                if ctx.confirmar_apagar.get().as_deref() == Some(base_da_linha.as_str()) {
                    let base_para_apagar = base_da_linha.clone();
                    view! {
                        <div class="confirmar">
                            <p>{format!("Apagar “{base_da_linha}” deste iPad? Os arquivos saem daqui e não voltam.")}</p>
                            <div class="acoes">
                                <button
                                    class="botao"
                                    on:click=move |_| apagar(ctx, base_para_apagar.clone())
                                >
                                    "Apagar"
                                </button>
                                <button
                                    class="botao secundario"
                                    on:click=move |_| ctx.confirmar_apagar.set(None)
                                >
                                    "Cancelar"
                                </button>
                            </div>
                        </div>
                    }
                    .into_any()
                } else {
                    let base_abrir = base_da_linha.clone();
                    let base_exportar = base_da_linha.clone();
                    let base_pedir_apagar = base_da_linha.clone();
                    view! {
                        <div class="acoes">
                            <button class="botao" on:click=move |_| abrir_projeto(ctx, base_abrir.clone())>
                                "Abrir"
                            </button>
                            <button
                                class="botao secundario"
                                on:click=move |_| exportar_da_lista(ctx, base_exportar.clone())
                            >
                                "Exportar"
                            </button>
                            <button
                                class="botao secundario"
                                on:click=move |_| ctx.confirmar_apagar.set(Some(base_pedir_apagar.clone()))
                            >
                                "Apagar"
                            </button>
                        </div>
                    }
                    .into_any()
                }
            }}
        </article>
    }
    .into_any()
}

/// A tela de recuperação: o projeto tinha alterações que não chegaram ao arquivo.
#[component]
fn Recuperacao(ctx: Ctx, base: String, passos: usize, erro: Option<String>) -> impl IntoView {
    let base_recuperar = base.clone();
    let base_descartar = base.clone();
    let quantidade = if passos == 1 {
        "1 alteração não salva".to_owned()
    } else {
        format!("{passos} alterações não salvas")
    };
    view! {
        <section class="recuperacao">
            <h2>{format!("Há {quantidade}")}</h2>
            <p>
                {format!(
                    "O projeto “{base}” foi fechado antes de salvar. Recupere as alterações para \
                     continuar de onde parou, ou descarte-as e abra o último salvo."
                )}
            </p>
            {erro.map(|motivo| view! { <p class="erro" role="alert">{motivo}</p> })}
            <div class="acoes">
                <button class="botao" on:click=move |_| resolver_recuperacao(ctx, true, base_recuperar.clone())>
                    "Recuperar"
                </button>
                <button class="botao secundario" on:click=move |_| resolver_recuperacao(ctx, false, base_descartar.clone())>
                    "Descartar"
                </button>
            </div>
        </section>
    }
}

/// O resumo, os avisos, o nome e as ações do projeto aberto, e a escolha entre a planta e a vista
/// 3D.
#[component]
fn ProjetoAberto(ctx: Ctx, visto: Visto) -> impl IntoView {
    let linhas = visto.resumo.linhas();
    let avisos = visto.avisos;
    let planta = visto.planta;
    let projeto = visto.projeto;
    let somente_leitura = visto.somente_leitura;
    let alteracoes_pendentes = visto.alteracoes_pendentes;
    let nome = RwSignal::new(projeto.meta().nome.clone());
    let aba = RwSignal::new(Aba::Planta);
    // A órbita e a cena 3D são do projeto aberto: voltar à aba 3D mostra a mesma vista, sem montar
    // a cena de novo.
    let orbita = RwSignal::new(Orbita::INICIAL);
    let cena3d = StoredValue::new_local(Cena3d::default());
    view! {
        <section class="acoes-projeto" class:oculto=move || aba.get() == Aba::Tres>
            <button class="botao secundario" on:click=move |_| voltar_inicio(ctx)>
                "Projetos"
            </button>
            <button class="botao secundario" on:click=move |_| exportar_aberto(ctx)>
                "Exportar"
            </button>
            {(!somente_leitura).then(|| view! {
                <button class="botao" on:click=move |_| salvar(ctx)>
                    {if alteracoes_pendentes { "Salvar alterações" } else { "Salvar" }}
                </button>
            })}
        </section>
        {somente_leitura.then(|| view! {
            <p class="aviso" role="status">"Aberto em outra janela deste iPad: só leitura."</p>
        })}
        {(!somente_leitura).then(|| view! {
            <section class="renomear" class:oculto=move || aba.get() == Aba::Tres>
                <label class="rotulo-campo">
                    "Nome do projeto"
                    <input
                        type="text"
                        class="campo"
                        prop:value=move || nome.get()
                        on:input=move |ev| nome.set(event_target_value(&ev))
                    />
                </label>
                <button
                    class="botao secundario"
                    on:click=move |_| renomear(ctx, nome.get_untracked())
                >
                    "Renomear"
                </button>
            </section>
        })}
        {move || aviso_da_tela(ctx)}
        <section class="resumo" class:oculto=move || aba.get() == Aba::Tres>
            <h2>"Resumo"</h2>
            <dl>
                {linhas
                    .into_iter()
                    .map(|(rotulo, valor)| {
                        view! {
                            <div class="linha">
                                <dt>{rotulo}</dt>
                                <dd>{valor}</dd>
                            </div>
                        }
                    })
                    .collect_view()}
            </dl>
        </section>
        {(!avisos.is_empty()).then(|| {
            view! {
                <p class="avisos" class:oculto=move || aba.get() == Aba::Tres>{avisos.join(" ")}</p>
            }
        })}
        <nav class="abas" role="tablist" aria-label="Vista do projeto">
            <button
                type="button"
                role="tab"
                class="aba"
                aria-selected=move || marca(aba.get() == Aba::Planta)
                on:click=move |_| aba.set(Aba::Planta)
            >
                "Planta"
            </button>
            <button
                type="button"
                role="tab"
                class="aba"
                aria-selected=move || marca(aba.get() == Aba::Tres)
                on:click=move |_| aba.set(Aba::Tres)
            >
                "3D"
            </button>
        </nav>
        {move || match aba.get() {
            Aba::Planta => match planta.clone() {
                Ok(planta) => view! { <Planta planta=planta /> }.into_any(),
                Err(motivo) => view! { <p class="aviso">{motivo}</p> }.into_any(),
            },
            Aba::Tres => corpo_3d(&projeto, cena3d, orbita),
        }}
    }
}

/// A planta do primeiro nível, com arrastar (um dedo ou caneta) e pinça (dois dedos).
#[component]
fn Planta(planta: PlantaSvg) -> impl IntoView {
    let vista = RwSignal::new(Vista::AJUSTADA);
    // Os ponteiros da área: fica num Rc porque os três manipuladores de evento o compartilham.
    let gestos = Rc::new(RefCell::new(Gestos::default()));
    let url = planta::url_do_svg(&planta.svg);
    let formas = planta.formas.to_string();
    // A pessoa precisa saber qual nível está vendo (o subsolo, se for ele, não é o térreo).
    let rotulo = format!("Planta: {}", planta.nivel);
    let alternativo = rotulo.clone();

    let g_pressionar = Rc::clone(&gestos);
    let ao_pressionar = move |ev: PointerEvent| {
        let Some(el) = elemento_do_evento(&ev) else {
            return;
        };
        let _ = el.set_pointer_capture(ev.pointer_id());
        let ponto = ponto_na_area(&el, &ev);
        g_pressionar
            .borrow_mut()
            .pressionar(ev.pointer_id(), ponto, vista.get_untracked());
    };

    let g_mover = Rc::clone(&gestos);
    let ao_mover = move |ev: PointerEvent| {
        let Some(el) = elemento_do_evento(&ev) else {
            return;
        };
        let ponto = ponto_na_area(&el, &ev);
        let largura = f64::from(el.client_width());
        let altura = f64::from(el.client_height());
        let nova = g_mover
            .borrow_mut()
            .mover(ev.pointer_id(), ponto, largura, altura);
        if let Some(nova) = nova {
            vista.set(nova);
        }
    };

    let g_soltar = Rc::clone(&gestos);
    let ao_soltar = move |ev: PointerEvent| {
        let Some(el) = elemento_do_evento(&ev) else {
            return;
        };
        let _ = el.release_pointer_capture(ev.pointer_id());
        g_soltar
            .borrow_mut()
            .soltar(ev.pointer_id(), vista.get_untracked());
    };
    let ao_cancelar = ao_soltar.clone();

    let estilo = move || {
        let v = vista.get();
        format!(
            "transform: translate({}px, {}px) scale({});",
            v.x, v.y, v.zoom
        )
    };

    view! {
        <section class="planta-secao">
            <h2 class="planta-nivel">{rotulo}</h2>
            <div class="planta-barra">
                <p class="dica">"Arraste com o dedo ou a caneta. Pince com dois dedos para ampliar."</p>
                <button class="botao secundario" on:click=move |_| vista.set(Vista::AJUSTADA)>
                    "Ajustar"
                </button>
            </div>
            <div
                class="palco"
                on:pointerdown=ao_pressionar
                on:pointermove=ao_mover
                on:pointerup=ao_soltar
                on:pointercancel=ao_cancelar
            >
                <div class="lamina" style=estilo>
                    <img
                        class="planta-img"
                        src=url
                        alt=alternativo
                        draggable="false"
                        data-formas=formas
                    />
                </div>
            </div>
        </section>
    }
}

/// O elemento que recebeu o evento de ponteiro (a área da planta).
fn elemento_do_evento(ev: &PointerEvent) -> Option<Element> {
    ev.current_target()?.dyn_into::<Element>().ok()
}

/// A posição do ponteiro dentro da área da planta, em pixels.
fn ponto_na_area(el: &Element, ev: &PointerEvent) -> Ponto {
    let caixa = el.get_bounding_client_rect();
    Ponto {
        x: f64::from(ev.client_x()) - caixa.left(),
        y: f64::from(ev.client_y()) - caixa.top(),
    }
}
