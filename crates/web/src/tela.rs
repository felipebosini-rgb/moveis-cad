//! As telas do iPad (Leptos, em português): a tela inicial com os projetos guardados neste iPad
//! (abrir, exportar, apagar) e a importação de um ou mais `.axarq`; os projetos abertos, cada um numa
//! aba da faixa de cima (ver `tela/abas.rs` e `tela/faixa.rs`), com a planta, a vista 3D, renomear e
//! salvar; a recuperação de alterações não salvas; e o rodapé com a situação da gravação. Se a gravação
//! para, um aviso forte fica no alto da tela, com "Exportar agora" (um botão por projeto, se há mais de um).
//!
//! Os alvos de toque têm pelo menos 44 px. A área da planta é a única com `touch-action: none`
//! (o CSS está em `index.html`), para a página não rolar nem dar zoom enquanto se desenha.

mod abas;
mod barra;
mod barra_da_parede;
mod cabecalho;
mod caixa_dos_moveis;
mod celular;
mod faixa;
mod folha;
pub(crate) mod icones;
mod mais_do_projeto;
mod painel;
mod painel_da_parede;
mod parede;
mod parede_do_tablet;
mod passagem;
mod tablet;

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use arquivo::{Armazenamento, AvisoLocal, DocumentoLocal};
use js_sys::{Array, JsString, Uint8Array};
use leptos::html;
use leptos::prelude::*;
use leptos::reactive::owner::LocalStorage;
use leptos::task::spawn_local;
use modelo::Projeto;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{BroadcastChannel, Element, MessageEvent, PointerEvent};

use crate::abertos;
use crate::abrir::{
    LIMITES_IPAD, so_avisos_de_conversao, texto_do_aviso, texto_do_aviso_com_reserva,
    verificar_tamanho,
};
use crate::gesto::{Gestos, Ponto, Vista, ZOOM_MAXIMO, ZOOM_MINIMO};
use crate::guarda::Situacao;
use crate::opfs::{self, ArmazenamentoOpfs};
use crate::orbita::Orbita;
use crate::pe_do_desenho::{grupo_do_zoom, pe_do_desenho};
use crate::planta::{self, PlantaSvg};
use crate::projetos::{
    self, EXTENSAO, Guardado, SUFIXO_TEMPORARIO, base_do_arquivo, candidatos_de, nome_base_seguro,
};
use crate::relogio::RelogioNavegador;
use crate::resumo::Resumo;

use abas::Faixa;
use icones::{Icone, icone};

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
        id: u64,
        base: String,
        passos: usize,
        erro: Option<String>,
    },
    /// Um projeto aberto (a aba da frente).
    Aberto(Box<Visto>),
    /// Falha que impede tudo (por exemplo, o armazenamento não sobe).
    Erro(String),
}

/// Os controles de uma aba que a tela do projeto usa: o id, a aba escolhida (planta ou 3D), a vista da
/// planta e a órbita do 3D. Tudo é um sinal (copiável), então a tela se refaz sem perder a vista.
#[derive(Clone, Copy, Debug)]
struct Controles {
    id: u64,
    aba: RwSignal<Aba>,
    vista: RwSignal<Vista>,
    orbita: RwSignal<Orbita>,
    /// O rascunho do nome no campo (sobrevive a trocar de aba).
    nome: RwSignal<String>,
}

/// A pergunta de fechar (ou a espera) de uma aba: `esperando` quando o aparelho ainda confirma o que ela
/// mandou, com os botões desligados.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Fechamento {
    id: u64,
    esperando: bool,
}

/// Um projeto aberto, já convertido em texto e em planta para a tela. O projeto fica guardado
/// (em `Arc`) para a vista 3D, que monta a cena dele quando a aba é escolhida.
#[derive(Clone, Debug)]
struct Visto {
    /// A revisão do projeto quando este `Visto` foi feito (ver `abas::mudar_aba`).
    revisao: u64,
    controles: Controles,
    somente_leitura: bool,
    alteracoes_pendentes: bool,
    resumo: Resumo,
    planta: Result<PlantaSvg, String>,
    avisos: Vec<String>,
    projeto: Arc<Projeto>,
}

/// Uma mensagem para a pessoa: erro (caixa vermelha, com o alerta) ou aviso comum. Com mais de uma
/// linha (importar vários), cada linha é um parágrafo; `abrir` são os projetos que o botão "Abrir" abre.
#[derive(Clone, Debug, Default, PartialEq)]
struct Aviso {
    erro: bool,
    linhas: Vec<String>,
    abrir: Vec<String>,
}

/// Mostra uma falha na tela (fica até a próxima ação).
fn aviso_erro(ctx: Ctx, texto: impl Into<String>) {
    ctx.aviso.set(Some(Aviso {
        erro: true,
        linhas: vec![texto.into()],
        abrir: Vec::new(),
    }));
}

/// Mostra uma confirmação na tela (fica até a próxima ação).
fn aviso_ok(ctx: Ctx, texto: impl Into<String>) {
    ctx.aviso.set(Some(Aviso {
        erro: false,
        linhas: vec![texto.into()],
        abrir: Vec::new(),
    }));
}

/// A mensagem da tela, se há uma: erro com `role="alert"`, ou aviso com `role="status"`. Com o botão
/// "Abrir" (um) ou "Abrir os N" (vários), abre os projetos recém-importados.
fn aviso_da_tela(ctx: Ctx) -> Option<AnyView> {
    ctx.aviso.get().map(|aviso| {
        let (classe, papel) = if aviso.erro {
            ("erro", "alert")
        } else {
            ("aviso", "status")
        };
        let botao = (!aviso.abrir.is_empty()).then(|| {
            let rotulo = match aviso.abrir.len() {
                1 => "Abrir".to_owned(),
                n => format!("Abrir os {n}"),
            };
            let bases = aviso.abrir.clone();
            view! {
                <button
                    class="botao"
                    disabled=move || ctx.ocupado.get()
                    on:click=move |_| {
                        // Com medida digitada na frente, o "Abrir" recusa: a frase aparece e o número fica.
                        if !abas::segura_a_saida(ctx) {
                            abas::abrir_varios(ctx, bases.clone(), ctx.frente.get_untracked());
                        }
                    }
                >
                    {rotulo}
                </button>
            }
        });
        if aviso.linhas.len() == 1 {
            // Um texto só continua num `<p>` com o papel (o botão "Abrir", se há, vem logo depois dele).
            let texto = aviso.linhas[0].clone();
            view! { <p class=classe role=papel>{texto}</p> {botao} }.into_any()
        } else {
            let linhas: Vec<_> = aviso
                .linhas
                .into_iter()
                .map(|linha| view! { <p>{linha}</p> })
                .collect();
            view! {
                <div class=format!("{classe} aviso-lista") role=papel>
                    {linhas}
                    {botao}
                </div>
            }
            .into_any()
        }
    })
}

/// Os sinais e os armazenamentos que as telas compartilham. Tudo `Copy`, para os manipuladores
/// de evento e as tarefas assíncronas levarem uma cópia.
#[derive(Clone, Copy)]
struct Ctx {
    estado: RwSignal<Estado>,
    lista: RwSignal<Vec<Guardado>>,
    aviso: RwSignal<Option<Aviso>>,
    confirmar_apagar: RwSignal<Option<String>>,
    /// Com a gravação parada e alterações só na memória, "Recarregar" pede confirmação na tela do aviso forte.
    confirmar_saida: RwSignal<bool>,
    /// Uma aba com alteração não salva espera a resposta da pessoa, ou o aparelho confirmar (ver `Fechamento`).
    fechando: RwSignal<Option<Fechamento>>,
    /// Uma importação ou um apagar espera o armazenamento: as ações da lista ficam desligadas.
    ocupado: RwSignal<bool>,
    situacao: RwSignal<Situacao>,
    persistencia: RwSignal<Option<bool>>,
    /// As abas da faixa: nome, "•" e só leitura, na ordem de abertura.
    faixa: RwSignal<Vec<Faixa>>,
    /// O nome do projeto novo, enquanto a tela pergunta (`None`: a pergunta está fechada).
    novo: RwSignal<Option<String>>,
    /// O aparelho já viu uma caneta nesta página (a partir daí "Desenhar com o dedo" não liga sozinho).
    caneta_vista: RwSignal<bool>,
    /// A aba da frente (o id), ou `None` quando a lista está na frente.
    frente: RwSignal<Option<u64>>,
    /// Celular (até 600 px de largura, ou até 500 px de altura deitado e com toque): ver `celular.rs`.
    celular: RwSignal<bool>,
    guarda: StoredValue<Option<ArmazenamentoOpfs>, LocalStorage>,
    /// Os projetos abertos nesta página, com a situação de cada um (ver `abas::Aberta`).
    abertos: StoredValue<Vec<abas::Aberta>, LocalStorage>,
    proximo_id: StoredValue<u64, LocalStorage>,
    /// O canal com as outras abas deste aparelho (a lista de projetos).
    canal: StoredValue<Option<BroadcastChannel>, LocalStorage>,
}

/// Qual vista do projeto aberto está na tela. A ordem da faixa é Croqui, Planta e 3D.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Aba {
    Croqui,
    Planta,
    Tres,
}

/// A marca de `aria-selected` de uma aba.
fn marca(selecionada: bool) -> &'static str {
    if selecionada { "true" } else { "false" }
}

/// A cena 3D do projeto aberto, com a revisão do projeto de que foi montada: montada na primeira ida à aba 3D
/// e guardada até a revisão mudar (aí é montada de novo). Fora do navegador não há vista 3D, então não há cena.
#[cfg(target_arch = "wasm32")]
type Cena3d = Option<(u64, crate::vista_3d::CenaDaVista)>;
#[cfg(not(target_arch = "wasm32"))]
type Cena3d = ();

/// A frase da vista 3D do iPad quando o projeto tem modelos livres: a vista daqui não os desenha, e a frase
/// diz isso em vez de calar. `None` sem modelo livre.
fn texto_modelos_livres_no_ipad(quantos: usize) -> Option<String> {
    match quantos {
        0 => None,
        1 => Some("Este projeto tem 1 modelo livre, que este aparelho ainda não mostra na vista 3D. Ele continua no arquivo e aparece no computador.".into()),
        n => Some(format!("Este projeto tem {n} modelos livres, que este aparelho ainda não mostra na vista 3D. Eles continuam no arquivo e aparecem no computador.")),
    }
}

/// O corpo da vista 3D: no navegador, o canvas com WebGPU, com a cena e a órbita guardadas no
/// projeto aberto; fora dele (só nos testes do Linux), uma frase no lugar.
#[cfg(target_arch = "wasm32")]
fn corpo_3d(
    projeto: &Projeto,
    revisao: u64,
    cena: StoredValue<Cena3d, LocalStorage>,
    orbita: RwSignal<Orbita>,
) -> AnyView {
    // A cena guardada só vale para a revisão em que foi montada: se o projeto mudou (um traço, um desfazer),
    // a cena é montada de novo com o projeto atual.
    let pronta = match cena.get_value() {
        Some((montada_em, pronta)) if montada_em == revisao => pronta,
        _ => {
            let nova = crate::vista_3d::CenaDaVista::montar(projeto);
            cena.set_value(Some((revisao, nova.clone())));
            nova
        }
    };
    view! { <crate::vista_3d::Vista3d cena=pronta revisao=revisao orbita=orbita /> }.into_any()
}

#[cfg(not(target_arch = "wasm32"))]
fn corpo_3d(
    _projeto: &Projeto,
    _revisao: u64,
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
/// vale (quem tem a posse é a outra janela). `reserva`: a abertura usou a cópia de reserva.
fn textos_dos_avisos(avisos: &[AvisoLocal], somente_leitura: bool, reserva: bool) -> Vec<String> {
    avisos
        .iter()
        .filter(|aviso| !(somente_leitura && matches!(aviso, AvisoLocal::SemProtecao { .. })))
        .map(|aviso| {
            if reserva {
                texto_do_aviso_com_reserva(aviso)
            } else {
                texto_do_aviso(aviso)
            }
        })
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

/// A falha do aparelho em português (o rodapé e a folha do croqui usam este texto).
pub(super) fn texto_da_falha_do_aparelho(erro: &str) -> String {
    format!("Não foi possível guardar: {erro}. Exporte para não perder.")
}

/// O rodapé: o que está no aparelho e o que ainda está sendo guardado.
fn texto_do_rodape(situacao: &Situacao) -> String {
    if let Some(erro) = &situacao.erro {
        return texto_da_falha_do_aparelho(erro);
    }
    if situacao.pendentes > 0 {
        "Guardando…".to_owned()
    } else {
        "Guardado só aqui: exporte para não perder".to_owned()
    }
}

/// A linha sobre a proteção do navegador, quando já se sabe a resposta.
fn texto_da_persistencia(persistido: Option<bool>) -> Option<&'static str> {
    match persistido {
        Some(true) => Some("Armazenamento protegido pelo navegador."),
        Some(false) => Some(
            "O Safari pode apagar estes projetos se o aparelho ficar sem espaço. Exporte-os para não perder.",
        ),
        None => None,
    }
}

/// Recarrega a lista de projetos a partir do armazenamento (mais recentes primeiro).
fn atualizar_lista(ctx: Ctx) {
    let Some(guarda) = ctx.guarda.get_value() else {
        return;
    };
    spawn_local(async move {
        if let Ok(entradas) = guarda.listar_guardados().await {
            ctx.lista.set(projetos::lista(&entradas));
        }
    });
}

/// Avisa as outras abas deste aparelho que a lista de projetos mudou.
fn avisar_outras_abas(ctx: Ctx) {
    ctx.canal.with_value(|canal| {
        if let Some(canal) = canal {
            opfs::avisar_outras_abas(canal);
        }
    });
}

/// Solta a posse do projeto `base` nesta aba. O worker libera o lock depois das gravações pendentes.
fn soltar(ctx: Ctx, base: &str) {
    if let Some(guarda) = ctx.guarda.get_value() {
        guarda.soltar(base);
    }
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

/// Recarrega a página (o armazenamento volta a subir do zero).
fn recarregar() {
    if let Some(janela) = web_sys::window() {
        let _ = janela.location().reload();
    }
}

/// Exporta um projeto da lista: os bytes do `.axarq` como estão no aparelho, ou seja, o último
/// salvo. As alterações não salvas, se houver, ficam de fora, e a tela diz isso. Se só o temporário
/// de uma troca existe (a cópia de reserva), exporta ele. Não mexe na posse: lê o que está no aparelho.
fn exportar_da_lista(ctx: Ctx, base: String) {
    let Some(guarda) = ctx.guarda.get_value() else {
        return;
    };
    ctx.aviso.set(None);
    spawn_local(async move {
        let nome = format!("{base}{EXTENSAO}");
        let temporario = format!("{nome}{SUFIXO_TEMPORARIO}");
        let lido = match guarda.ler_arquivo(&nome).await {
            Ok(Some(bytes)) => Some((bytes, false)),
            Ok(None) => guarda
                .ler_arquivo(&temporario)
                .await
                .ok()
                .flatten()
                .map(|bytes| (bytes, true)),
            Err(_) => None,
        };
        let Some((bytes, de_reserva)) = lido else {
            aviso_erro(ctx, format!("Não foi possível exportar “{base}”."));
            return;
        };
        match compartilhar_ou_baixar(&nome, &bytes).await {
            Ok(()) if de_reserva => aviso_ok(
                ctx,
                format!(
                    "“{base}” exportado da cópia de reserva da última gravação. Alterações não salvas, se houver, ficam de fora."
                ),
            ),
            Ok(()) => aviso_ok(
                ctx,
                format!(
                    "“{base}” exportado como foi salvo. Alterações não salvas, se houver, ficam de fora."
                ),
            ),
            Err(motivo) => aviso_erro(ctx, motivo),
        }
    });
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

/// Download pelo `<a download>` (o caminho quando o navegador não compartilha arquivos). O endereço
/// do blob é solto alguns segundos depois do clique, quando o download já começou.
fn baixar(nome: &str, bytes: &[u8]) -> Result<(), String> {
    let janela = web_sys::window().ok_or_else(|| "Sem janela para exportar.".to_owned())?;
    let documento = janela
        .document()
        .ok_or_else(|| "Sem página para exportar.".to_owned())?;
    let corpo = documento
        .body()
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
    corpo
        .append_child(&ancora)
        .map_err(|_| "Não foi possível exportar o arquivo.".to_owned())?;
    ancora.click();
    let _ = corpo.remove_child(&ancora);
    let soltar = Closure::once_into_js(move || {
        let _ = web_sys::Url::revoke_object_url(&endereco);
    });
    let _ = janela
        .set_timeout_with_callback_and_timeout_and_arguments_0(soltar.unchecked_ref(), 10_000);
    Ok(())
}

/// Um arquivo importado: o nome que ele pediu (sem extensão) e o nome em que ficou (outro, se já existia).
struct Importado {
    primeiro: String,
    base: String,
}

/// O aviso de uma importação. Um arquivo só: o texto de sempre. Vários: uma linha de contagem, uma por
/// renomeado e uma por falha (com `role="alert"` se houve falha). Os guardados vão no botão "Abrir".
fn aviso_da_importacao(guardados: &[Importado], falhas: &[(String, String)]) -> Aviso {
    if let ([item], []) = (guardados, falhas) {
        let texto = if item.base == item.primeiro {
            format!("Projeto “{}” guardado neste aparelho.", item.base)
        } else {
            format!(
                "O nome “{}” já estava em uso neste aparelho. Projeto guardado como “{}”.",
                item.primeiro, item.base
            )
        };
        return Aviso {
            erro: false,
            linhas: vec![texto],
            abrir: vec![item.base.clone()],
        };
    }
    if let ([], [(_, motivo)]) = (guardados, falhas) {
        return Aviso {
            erro: true,
            linhas: vec![motivo.clone()],
            abrir: Vec::new(),
        };
    }
    let mut linhas = Vec::new();
    match guardados.len() {
        0 => {}
        1 => linhas.push("1 projeto guardado neste aparelho.".to_owned()),
        n => linhas.push(format!("{n} projetos guardados neste aparelho.")),
    }
    for item in guardados.iter().filter(|item| item.base != item.primeiro) {
        linhas.push(format!(
            "“{}” já existia: guardado como “{}”.",
            item.primeiro, item.base
        ));
    }
    for (nome, motivo) in falhas {
        linhas.push(format!("“{nome}”: {}.", motivo.trim_end_matches('.')));
    }
    Aviso {
        erro: !falhas.is_empty(),
        linhas,
        abrir: guardados.iter().map(|item| item.base.clone()).collect(),
    }
}

/// Importa os `.axarq` escolhidos, um depois do outro, na ordem da escolha. Uma falha não para os
/// seguintes. No fim, um aviso só. Com vários, mostra "Guardando N de M…" enquanto importa.
fn importar(ctx: Ctx, arquivos: Vec<web_sys::File>) {
    ctx.aviso.set(None);
    ctx.ocupado.set(true);
    spawn_local(async move {
        let total = arquivos.len();
        let mut guardados = Vec::new();
        let mut falhas = Vec::new();
        for (i, arquivo) in arquivos.iter().enumerate() {
            if total > 1 {
                aviso_ok(ctx, format!("Guardando {} de {total}…", i + 1));
            }
            match importar_arquivo(ctx, arquivo).await {
                Ok(item) => guardados.push(item),
                Err(motivo) => falhas.push((nome_normalizado(arquivo), motivo)),
            }
        }
        ctx.ocupado.set(false);
        ctx.aviso
            .set(Some(aviso_da_importacao(&guardados, &falhas)));
        avisar_outras_abas(ctx);
        atualizar_lista(ctx);
        pedir_persistencia_uma_vez(ctx);
    });
}

/// A importação de fato: escolhe o nome, grava pelo `DocumentoLocal`, espera o worker e solta a
/// posse. Se algo falhou, apaga o que a importação deixou pela metade.
async fn importar_arquivo(ctx: Ctx, arquivo: &web_sys::File) -> Result<Importado, String> {
    verificar_tamanho(arquivo.size().max(0.0) as u64, &LIMITES_IPAD)?;
    let bytes = ler_bytes(arquivo).await?;
    let mut guarda = ctx.guarda.get_value().ok_or_else(|| {
        "O armazenamento deste aparelho ainda está subindo. Tente de novo em instantes.".to_owned()
    })?;
    let primeiro = nome_base_seguro(&nome_normalizado(arquivo));
    // Um nome com aba aberta nesta página (ou fechando, com a posse ainda a caminho) não serve.
    let candidatos: Vec<String> = candidatos_de(&primeiro)
        .into_iter()
        .filter(|candidato| abas::aberta_de_base(ctx, candidato).is_none())
        .collect();
    let base = guarda
        .reservar(&candidatos)
        .await?
        .ok_or_else(|| "Não há nome livre para guardar este arquivo.".to_owned())?;
    let gravado = DocumentoLocal::importar(guarda.clone(), &base, &bytes, relogio(), LIMITES_IPAD)
        .map(|_| ())
        .map_err(|erro| format!("Não foi possível guardar este arquivo: {erro}."));
    if gravado.is_err() {
        apagar_arquivos_da_base(&mut guarda, &base);
    }
    let concluido = guarda.concluir().await;
    guarda.soltar(&base);
    gravado?;
    concluido.map_err(|motivo| format!("Não foi possível guardar este arquivo: {motivo}."))?;
    Ok(Importado { primeiro, base })
}

/// O texto em NFC (a letra única, como o app grava). O iPad às vezes entrega o nome decomposto (letra e
/// acento separados), e a limpeza do nome trocaria o acento por `-`; e o Safari guarda assim.
fn em_nfc(texto: &str) -> String {
    JsString::from(texto)
        .normalize("NFC")
        .as_string()
        .unwrap_or_else(|| texto.to_owned())
}

/// O nome do arquivo escolhido em NFC.
fn nome_normalizado(arquivo: &web_sys::File) -> String {
    em_nfc(&arquivo.name())
}

/// Apaga do espelho os arquivos de `base` (o que uma importação que falhou deixou para trás).
fn apagar_arquivos_da_base(guarda: &mut ArmazenamentoOpfs, base: &str) {
    let nomes = guarda.listar().unwrap_or_default();
    for nome in nomes.iter().filter(|nome| base_do_arquivo(nome) == base) {
        let _ = guarda.apagar(nome);
    }
}

/// Apaga o projeto `base` deste iPad (todos os arquivos dele, o diário e o temporário), se outra
/// aba não o estiver usando.
fn apagar(ctx: Ctx, base: String) {
    ctx.confirmar_apagar.set(None);
    ctx.aviso.set(None);
    ctx.ocupado.set(true);
    spawn_local(async move {
        let resultado = apagar_projeto(ctx, &base).await;
        ctx.ocupado.set(false);
        match resultado {
            Ok(true) => {
                aviso_ok(ctx, format!("Projeto “{base}” apagado deste aparelho."));
                avisar_outras_abas(ctx);
            }
            Ok(false) => aviso_erro(
                ctx,
                "Este projeto está aberto em outra janela deste aparelho.".to_owned(),
            ),
            Err(motivo) => aviso_erro(ctx, format!("Não foi possível apagar: {motivo}.")),
        }
        atualizar_lista(ctx);
    });
}

/// `Ok(false)` se outra aba tem o projeto. Senão, apaga os arquivos, espera o worker e solta a posse.
/// Um projeto aberto nesta página não se apaga: `Err` antes de pedir a posse.
async fn apagar_projeto(ctx: Ctx, base: &str) -> Result<bool, String> {
    if abas::aberta_de_base(ctx, base).is_some() {
        return Err("Feche o projeto para apagar".to_owned());
    }
    let Some(mut guarda) = ctx.guarda.get_value() else {
        return Err("O armazenamento deste aparelho ainda está subindo.".to_owned());
    };
    let Some(nomes) = guarda.posse_para_apagar(base).await? else {
        return Ok(false);
    };
    let mut falha = None;
    for nome in &nomes {
        if let Err(erro) = guarda.apagar(nome) {
            falha = Some(erro.to_string());
            break;
        }
    }
    let concluido = guarda.concluir().await;
    guarda.soltar(base);
    if let Some(motivo) = falha {
        return Err(motivo);
    }
    concluido?;
    Ok(true)
}

/// A tela inteira: cabeçalho com o botão de importar, a faixa de projetos abertos, o aviso forte se a
/// gravação parou, a confirmação de fechar uma aba, o corpo conforme o estado, e o rodapé.
#[component]
pub fn App() -> impl IntoView {
    let ctx = Ctx {
        estado: RwSignal::new(Estado::Iniciando),
        lista: RwSignal::new(Vec::new()),
        aviso: RwSignal::new(None),
        confirmar_apagar: RwSignal::new(None),
        confirmar_saida: RwSignal::new(false),
        fechando: RwSignal::new(None),
        ocupado: RwSignal::new(false),
        situacao: RwSignal::new(Situacao::default()),
        persistencia: RwSignal::new(None),
        faixa: RwSignal::new(Vec::new()),
        novo: RwSignal::new(None),
        caneta_vista: RwSignal::new(false),
        frente: RwSignal::new(None),
        celular: RwSignal::new(false),
        guarda: StoredValue::new_local(None),
        abertos: StoredValue::new_local(Vec::new()),
        proximo_id: StoredValue::new_local(0),
        canal: StoredValue::new_local(None),
    };

    // A faixa mostra "•" também para o que o aparelho ainda não confirmou: refaz-se a cada mudança da situação.
    Effect::new(move |_| {
        ctx.situacao.track();
        abas::atualizar_faixa(ctx);
    });

    celular::acompanhar(ctx);

    // Sobe o armazenamento (worker e lista dos projetos) antes de qualquer abertura.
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

    // As outras abas deste aparelho avisam quando importam, apagam ou salvam: a lista recarrega.
    if let Ok(canal) = BroadcastChannel::new("axiordos-projetos") {
        let ao_saber = Closure::<dyn FnMut(MessageEvent)>::new(move |_: MessageEvent| {
            atualizar_lista(ctx);
        });
        canal.set_onmessage(Some(ao_saber.as_ref().unchecked_ref()));
        ao_saber.forget();
        ctx.canal.set_value(Some(canal));
    }

    view! {
        {cabecalho::cabecalho(ctx)}
        {move || {
            // Com a tela de erro do arranque (o armazenamento não subiu), ela já diz tudo.
            if matches!(ctx.estado.get(), Estado::Erro(_)) {
                return None;
            }
            ctx.situacao
                .get()
                .erro
                .map(|motivo| {
                    view! {
                        <section class="erro-forte" role="alert">
                            <h2>"Não foi possível guardar neste aparelho"</h2>
                            <p>{format!("{motivo}. As alterações feitas depois disso não estão guardadas aqui.")}</p>
                            {move || {
                                if ctx.confirmar_saida.get() {
                                    view! {
                                        <div class="confirmar">
                                            <p>"Há alterações só na memória. Exporte antes de sair."</p>
                                            <div class="acoes">
                                                {faixa::botoes_de_exportar(ctx)}
                                                <button class="botao secundario" on:click=move |_| recarregar()>
                                                    "Sair sem exportar"
                                                </button>
                                                <button class="botao secundario" on:click=move |_| ctx.confirmar_saida.set(false)>
                                                    "Cancelar"
                                                </button>
                                            </div>
                                        </div>
                                    }
                                    .into_any()
                                } else {
                                    view! {
                                        <div class="acoes">
                                            {faixa::botoes_de_exportar(ctx)}
                                            <button class="botao secundario" on:click=move |_| abas::pedir_recarregar(ctx)>
                                                "Recarregar"
                                            </button>
                                        </div>
                                    }
                                    .into_any()
                                }
                            }}
                        </section>
                    }
                })
        }}
        {faixa::confirmacao_de_fechar(ctx)}
        <main class="corpo">
            {move || match ctx.estado.get() {
                Estado::Iniciando => view! {
                    <p class="aviso">"Preparando o armazenamento deste aparelho…"</p>
                }
                .into_any(),
                Estado::Inicial => view! { <Inicio ctx=ctx /> }.into_any(),
                Estado::Carregando => view! { <p class="aviso">"Abrindo o projeto…"</p> }.into_any(),
                Estado::Recuperar { id, base, passos, erro } => view! {
                    <Recuperacao ctx=ctx id=id base=base passos=passos erro=erro />
                }
                .into_any(),
                Estado::Erro(motivo) => view! {
                    <section class="erro-forte" role="alert">
                        <p>{motivo}</p>
                        <div class="acoes">
                            <button class="botao" on:click=move |_| recarregar()>"Recarregar"</button>
                        </div>
                    </section>
                }
                .into_any(),
                Estado::Aberto(visto) => view! { <ProjetoAberto ctx=ctx visto=*visto /> }.into_any(),
            }}
        </main>
        <footer class="rodape" role="status">
            {move || {
                if ctx.estado.with(|estado| matches!(estado, Estado::Erro(_) | Estado::Iniciando)) {
                    String::new()
                } else {
                    texto_do_rodape(&ctx.situacao.get())
                }
            }}
        </footer>
    }
}

/// Cria um projeto novo (com o nome que a pessoa deu) e o abre na aba Croqui. Antes de criar, recusa se o
/// teto de abas não deixa abrir mais um. Segue o caminho da importação: reserva o nome, grava, espera o
/// aparelho confirmar, solta a posse e abre pela via normal.
fn criar_projeto(ctx: Ctx, nome: String) {
    // O nome digitado também em NFC: o que o teclado do iPad manda pode vir decomposto.
    let nome = em_nfc(&nome);
    // Um toque de "Criar" já em andamento segue: o segundo toque (antes de o botão desligar) não cria outro.
    if ctx.ocupado.get_untracked() {
        return;
    }
    let nome = nome.trim().to_owned();
    if nome.is_empty() {
        aviso_erro(ctx, "Dê um nome ao projeto.");
        return;
    }
    if !abertos::cabe(abas::quantas_visiveis(ctx), 0, 0) {
        aviso_erro(
            ctx,
            format!(
                "Há projetos demais abertos para a memória do aparelho. Feche um para criar “{nome}”."
            ),
        );
        return;
    }
    ctx.aviso.set(None);
    ctx.ocupado.set(true);
    let pedido = nome_base_seguro(&nome);
    spawn_local(async move {
        let resultado = criar_no_armazenamento(ctx, &nome).await;
        ctx.ocupado.set(false);
        match resultado {
            Ok(base) => {
                ctx.novo.set(None);
                avisar_outras_abas(ctx);
                atualizar_lista(ctx);
                pedir_persistencia_uma_vez(ctx);
                abas::abrir_varios_em(
                    ctx,
                    vec![base.clone()],
                    ctx.frente.get_untracked(),
                    Aba::Croqui,
                );
                // O nome pedido já existia: o projeto ficou com outro nome, e a pessoa é avisada disso.
                if base != pedido {
                    aviso_ok(
                        ctx,
                        format!("Já havia um projeto com esse nome: guardei este como “{base}”."),
                    );
                }
            }
            Err(motivo) => aviso_erro(ctx, motivo),
        }
    });
}

/// A gravação do projeto novo: `Ok(base)` com o nome em que ficou guardado.
async fn criar_no_armazenamento(ctx: Ctx, nome: &str) -> Result<String, String> {
    let mut guarda = ctx.guarda.get_value().ok_or_else(|| {
        "O armazenamento deste aparelho ainda está subindo. Tente de novo em instantes.".to_owned()
    })?;
    let (projeto, _ambiente, _nivel) = croqui::criar::projeto_novo(nome);
    let primeiro = nome_base_seguro(nome);
    let candidatos: Vec<String> = candidatos_de(&primeiro)
        .into_iter()
        .filter(|candidato| abas::aberta_de_base(ctx, candidato).is_none())
        .collect();
    let base = guarda
        .reservar(&candidatos)
        .await?
        .ok_or_else(|| "Não há nome livre para guardar este projeto.".to_owned())?;
    let gravado = DocumentoLocal::novo(guarda.clone(), &base, &projeto, relogio())
        .map(|_| ())
        .map_err(|erro| format!("Não foi possível criar o projeto: {erro}."));
    if gravado.is_err() {
        apagar_arquivos_da_base(&mut guarda, &base);
    }
    let concluido = guarda.concluir().await;
    guarda.soltar(&base);
    gravado?;
    concluido.map_err(|motivo| format!("Não foi possível criar o projeto: {motivo}."))?;
    Ok(base)
}

/// A pergunta do nome do projeto novo: o campo já vem com "Projeto novo"; "Criar" e "Cancelar".
#[component]
fn NovoProjeto(ctx: Ctx) -> impl IntoView {
    view! {
        <section class="novo-projeto" aria-label="Novo projeto">
            <label class="rotulo-campo">
                "Nome do projeto"
                <input
                    type="text"
                    class="campo"
                    prop:value=move || ctx.novo.get().unwrap_or_default()
                    on:input=move |ev| ctx.novo.set(Some(event_target_value(&ev)))
                />
            </label>
            <div class="acoes">
                <button
                    class="botao"
                    disabled=move || ctx.ocupado.get()
                    on:click=move |_| {
                        let nome = ctx.novo.get_untracked().unwrap_or_default();
                        criar_projeto(ctx, nome);
                    }
                >
                    "Criar"
                </button>
                <button class="botao secundario" on:click=move |_| ctx.novo.set(None)>
                    "Cancelar"
                </button>
            </div>
        </section>
    }
}

/// A tela inicial: os projetos deste iPad, com abrir, exportar e apagar, e o "Novo projeto".
#[component]
fn Inicio(ctx: Ctx) -> impl IntoView {
    view! {
        <section class="inicio">
            <p>
                "Os projetos ficam guardados neste aparelho. Escolha um ou mais arquivos .axarq para "
                "trazê-los para cá, ou abra um dos projetos da lista."
            </p>
            <div class="inicio-acoes">
                {move || match ctx.novo.get() {
                    None => view! {
                        <button class="botao" on:click=move |_| ctx.novo.set(Some("Projeto novo".to_owned()))>
                            "Novo projeto"
                        </button>
                    }
                    .into_any(),
                    Some(_) => view! { <NovoProjeto ctx=ctx /> }.into_any(),
                }}
            </div>
        </section>
        <section class="projetos">
            <h2>"Projetos neste aparelho"</h2>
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
                            "Nenhum projeto guardado neste aparelho. Escolha um arquivo .axarq para guardá-lo aqui."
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
/// na própria linha). Enquanto uma importação ou um apagar espera o armazenamento, as ações ficam
/// desligadas. Um projeto já aberto aqui mostra "Ir para o projeto", e não se apaga.
fn linha_projeto(ctx: Ctx, item: Guardado) -> AnyView {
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
                            <p>{format!("Apagar “{base_da_linha}” deste aparelho? Os arquivos saem daqui e não voltam.")}</p>
                            <div class="acoes">
                                <button
                                    class="botao"
                                    disabled=move || ctx.ocupado.get()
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
                    let aberto = abas::aberto_na_faixa(ctx, &base_da_linha);
                    let reservado = abas::aberta_de_base(ctx, &base_da_linha).is_some();
                    let base_abrir = base_da_linha.clone();
                    let base_exportar = base_da_linha.clone();
                    let base_pedir_apagar = base_da_linha.clone();
                    view! {
                        <div class="acoes">
                            <button
                                class="botao"
                                disabled=move || ctx.ocupado.get()
                                on:click=move |_| abas::abrir_projeto(ctx, base_abrir.clone())
                            >
                                {if aberto { "Ir para o projeto" } else { "Abrir" }}
                            </button>
                            <button
                                class="botao secundario"
                                disabled=move || ctx.ocupado.get()
                                on:click=move |_| exportar_da_lista(ctx, base_exportar.clone())
                            >
                                "Exportar"
                            </button>
                            <button
                                class="botao secundario apagar"
                                disabled=move || ctx.ocupado.get() || reservado
                                on:click=move |_| ctx.confirmar_apagar.set(Some(base_pedir_apagar.clone()))
                            >
                                "Apagar"
                            </button>
                            {reservado.then(|| view! { <p class="dica">"Feche o projeto para apagar."</p> })}
                        </div>
                    }
                    .into_any()
                }
            }}
        </article>
    }
    .into_any()
}

/// A tela de recuperação: o projeto da aba tinha alterações que não chegaram ao arquivo. Recuperar,
/// descartar, ou voltar à lista (que fecha a aba e deixa o diário como estava).
#[component]
fn Recuperacao(
    ctx: Ctx,
    id: u64,
    base: String,
    passos: usize,
    erro: Option<String>,
) -> impl IntoView {
    let quantidade = if passos == 1 {
        "1 alteração não salva".to_owned()
    } else {
        format!("{passos} alterações não salvas")
    };
    view! {
        <section class="recuperacao">
            // O aviso da tela (importação, abertura que falhou) fica visível também com a recuperação na frente.
            {move || aviso_da_tela(ctx)}
            <h2>{format!("Há {quantidade}")}</h2>
            <p>
                {format!(
                    "O projeto “{base}” foi fechado antes de salvar. Recupere as alterações para \
                     continuar de onde parou, ou descarte-as e abra o último salvo."
                )}
            </p>
            {erro.map(|motivo| view! { <p class="erro" role="alert">{motivo}</p> })}
            <div class="acoes">
                <button class="botao" on:click=move |_| abas::resolver_recuperacao(ctx, id, true)>
                    "Recuperar"
                </button>
                <button class="botao secundario" on:click=move |_| abas::resolver_recuperacao(ctx, id, false)>
                    "Descartar"
                </button>
                <button class="botao secundario" on:click=move |_| abas::voltar_a_lista(ctx, id)>
                    "Voltar à lista"
                </button>
            </div>
        </section>
    }
}

/// O resumo, os avisos, o nome e as ações do projeto aberto, e a escolha entre a planta e a vista
/// 3D. A aba escolhida, a vista da planta e a órbita do 3D são da aba (ver `Controles`).
#[component]
fn ProjetoAberto(ctx: Ctx, visto: Visto) -> impl IntoView {
    let linhas = visto.resumo.linhas();
    let avisos = visto.avisos;
    // Só o aviso de conversão de versão some no tablet (ele está no "Mais"); um aviso de perda de dados fica.
    let so_conversao = so_avisos_de_conversao(&avisos);
    let planta = visto.planta;
    let projeto = visto.projeto;
    let revisao = visto.revisao;
    let somente_leitura = visto.somente_leitura;
    let alteracoes_pendentes = visto.alteracoes_pendentes;
    let Controles {
        id,
        aba,
        vista,
        orbita,
        nome,
    } = visto.controles;
    // Fora do wasm `Cena3d` é `()` (não há vista 3D): o clippy nativo acusaria `unit_arg`.
    #[allow(clippy::unit_arg)]
    let cena3d =
        abas::cena_da_aba(ctx, id).unwrap_or_else(|| StoredValue::new_local(Cena3d::default()));
    // A aba Croqui mostra a parede vista de frente quando há um detalhe aberto. Só este sinal conta: trocar de
    // lado da parede não remonta a vista.
    let detalhe_aberto = abas::sinais_do_croqui(ctx, id)
        .map(|s| Memo::new(move |_| s.detalhe.with(Option::is_some)));
    view! {
        <section class="acoes-projeto" class:oculto=move || aba.get() != Aba::Planta>
            <button class="botao secundario" on:click=move |_| abas::ir_para_lista(ctx)>
                "Projetos"
            </button>
            <button class="botao secundario" on:click=move |_| abas::exportar_id(ctx, id)>
                "Exportar"
            </button>
            {(!somente_leitura).then(|| view! {
                <button class="botao" on:click=move |_| {
                    let _ = abas::salvar_id(ctx, id);
                }>
                    {if alteracoes_pendentes { "Salvar alterações" } else { "Salvar" }}
                </button>
            })}
        </section>
        {somente_leitura.then(|| view! {
            <p class="aviso" role="status">"Aberto em outra janela deste aparelho: só leitura."</p>
        })}
        {(!somente_leitura).then(|| view! {
            <section class="renomear" class:oculto=move || aba.get() != Aba::Planta>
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
                    on:click=move |_| abas::renomear(ctx, id, nome.get_untracked())
                >
                    "Renomear"
                </button>
            </section>
        })}
        {move || aviso_da_tela(ctx)}
        <section class="resumo" class:oculto=move || aba.get() != Aba::Planta>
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
        // No tablet, "Salvar" e "Renomear" valem também no 3D: a falha deles precisa aparecer ali.
        {(!avisos.is_empty()).then(|| {
            let oculto = move || match aba.get() {
                Aba::Planta => false,
                Aba::Croqui => true,
                Aba::Tres => so_conversao || ctx.celular.get(),
            };
            view! {
                <p class="avisos" class:oculto=oculto class:so-conversao=move || so_conversao>{avisos.join(" ")}</p>
            }
        })}
        <nav class="abas" role="tablist" aria-label="Vista do projeto">
            <button
                type="button"
                role="tab"
                class="aba"
                aria-selected=move || marca(aba.get() == Aba::Croqui)
                on:click=move |_| abas::mudar_aba(ctx, id, Aba::Croqui)
            >
                {icone(Icone::Croqui)}
                "Croqui"
            </button>
            <button
                type="button"
                role="tab"
                class="aba"
                aria-selected=move || marca(aba.get() == Aba::Planta)
                on:click=move |_| {
                    if !abas::segura_a_saida(ctx) {
                        abas::mudar_aba(ctx, id, Aba::Planta);
                    }
                }
            >
                {icone(Icone::Planta)}
                "Planta"
            </button>
            <button
                type="button"
                role="tab"
                class="aba"
                aria-selected=move || marca(aba.get() == Aba::Tres)
                on:click=move |_| {
                    if !abas::segura_a_saida(ctx) {
                        abas::mudar_aba(ctx, id, Aba::Tres);
                    }
                }
            >
                {icone(Icone::Tres)}
                "3D"
            </button>
        </nav>
        {mais_do_projeto::painel(ctx, id, aba)}
        {move || (aba.get() == Aba::Croqui).then(|| view! { <passagem::Camada ctx=ctx id=id /> })}
        {move || match aba.get() {
            Aba::Croqui => match detalhe_aberto {
                Some(aberto) if aberto.get() => {
                    view! { <parede::VistaDaParede ctx=ctx id=id /> }.into_any()
                }
                _ => view! { <folha::Folha ctx=ctx id=id /> }.into_any(),
            },
            Aba::Planta => match planta.clone() {
                Ok(planta) => view! { <Planta planta=planta vista=vista /> }.into_any(),
                Err(motivo) => view! { <p class="aviso">{motivo}</p> }.into_any(),
            },
            Aba::Tres => match texto_modelos_livres_no_ipad(projeto.modelos_livres().iter().count()) {
                Some(texto) => view! {
                    <div class="vista3d-com-aviso">
                        <p class="aviso" role="status">{texto}</p>
                        {corpo_3d(&projeto, revisao, cena3d, orbita)}
                    </div>
                }
                .into_any(),
                None => corpo_3d(&projeto, revisao, cena3d, orbita),
            },
        }}
    }
}

/// A planta do primeiro nível, com arrastar (um dedo ou caneta) e pinça (dois dedos). A vista (zoom e
/// posição) é da aba: volta igual ao trocar de aba e ao voltar.
#[component]
fn Planta(planta: PlantaSvg, vista: RwSignal<Vista>) -> impl IntoView {
    let palco = NodeRef::<html::Div>::new();
    // O zoom do pé: pelo centro da área (o `.palco`), como o croqui. Cada toque parte da vista atual.
    let aproximar = move |fator: f64| {
        let (largura, altura) = palco.get_untracked().map_or((0.0, 0.0), |el| {
            (f64::from(el.client_width()), f64::from(el.client_height()))
        });
        vista.set(
            vista
                .get_untracked()
                .com_zoom_no_centro(fator, largura, altura),
        );
    };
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
                node_ref=palco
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
            {pe_do_desenho(
                "Arraste para mover. Dois dedos ampliam.",
                grupo_do_zoom(
                    move || vista.get().zoom <= ZOOM_MINIMO,
                    move || vista.get().zoom >= ZOOM_MAXIMO,
                    aproximar,
                    move || vista.set(Vista::AJUSTADA),
                ),
            )}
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

#[cfg(test)]
mod testes_modelo_livre {
    use super::texto_modelos_livres_no_ipad;

    #[test]
    fn sem_modelo_livre_nao_ha_frase_e_com_modelo_a_frase_diz_o_que_falta() {
        assert_eq!(texto_modelos_livres_no_ipad(0), None);
        let um = texto_modelos_livres_no_ipad(1).expect("uma frase");
        assert!(
            um.contains("1 modelo livre") && um.contains("este aparelho"),
            "{um}"
        );
        let dois = texto_modelos_livres_no_ipad(2).expect("uma frase");
        assert!(dois.contains("2 modelos livres"), "{dois}");
    }
}

#[cfg(test)]
mod testes_importacao {
    use super::{Aviso, Importado, aviso_da_importacao};

    fn guardado(primeiro: &str, base: &str) -> Importado {
        Importado {
            primeiro: primeiro.to_owned(),
            base: base.to_owned(),
        }
    }

    fn falha(nome: &str, motivo: &str) -> (String, String) {
        (nome.to_owned(), motivo.to_owned())
    }

    #[test]
    fn um_arquivo_so_mantem_os_textos_de_sempre() {
        let aviso = aviso_da_importacao(&[guardado("obra", "obra")], &[]);
        assert_eq!(
            aviso,
            Aviso {
                erro: false,
                linhas: vec!["Projeto “obra” guardado neste aparelho.".to_owned()],
                abrir: vec!["obra".to_owned()],
            }
        );
        let renomeado = aviso_da_importacao(&[guardado("sala", "sala-2")], &[]);
        assert_eq!(
            renomeado.linhas,
            vec![
                "O nome “sala” já estava em uso neste aparelho. Projeto guardado como “sala-2”."
                    .to_owned()
            ]
        );
        let so_falha = aviso_da_importacao(&[], &[falha("x.axarq", "Arquivo inválido.")]);
        assert!(so_falha.erro && so_falha.abrir.is_empty());
        assert_eq!(so_falha.linhas, vec!["Arquivo inválido.".to_owned()]);
    }

    #[test]
    fn varios_arquivos_dizem_a_contagem_os_renomeados_e_as_falhas() {
        let aviso = aviso_da_importacao(
            &[
                guardado("sala", "sala"),
                guardado("sala", "sala-2"),
                guardado("quarto", "quarto"),
            ],
            &[falha("x.axarq", "Arquivo inválido.")],
        );
        assert!(aviso.erro, "com falha, o aviso é de erro");
        assert_eq!(aviso.linhas[0], "3 projetos guardados neste aparelho.");
        assert_eq!(
            aviso.linhas[1],
            "“sala” já existia: guardado como “sala-2”."
        );
        assert_eq!(aviso.linhas[2], "“x.axarq”: Arquivo inválido.");
        assert_eq!(aviso.abrir, vec!["sala", "sala-2", "quarto"]);
    }

    #[test]
    fn varios_sem_falha_e_aviso_de_status_com_um_so_projeto() {
        let aviso = aviso_da_importacao(&[guardado("a", "a"), guardado("b", "b")], &[]);
        assert!(!aviso.erro);
        assert_eq!(
            aviso.linhas,
            vec!["2 projetos guardados neste aparelho.".to_owned()]
        );
        let um = aviso_da_importacao(&[guardado("a", "a")], &[falha("b.axarq", "ruim.")]);
        assert_eq!(um.linhas[0], "1 projeto guardado neste aparelho.");
        assert_eq!(um.linhas[1], "“b.axarq”: ruim.");
    }
}
