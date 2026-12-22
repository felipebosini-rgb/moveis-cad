//! As telas do iPad (Leptos, em português): a tela inicial com os projetos guardados neste iPad
//! (abrir, exportar, apagar) e a importação de um `.axarq`; o projeto aberto, com a planta, a
//! vista 3D, renomear e salvar; a recuperação de alterações não salvas; e o rodapé com a situação
//! da gravação. Se a gravação para, um aviso forte fica no alto da tela, com "Exportar agora".
//!
//! Os alvos de toque têm pelo menos 44 px. A área da planta é a única com `touch-action: none`
//! (o CSS está em `index.html`), para a página não rolar nem dar zoom enquanto se desenha.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use arquivo::{
    AberturaLocal, Armazenamento, AvisoLocal, DocumentoLocal, FalhaRecuperacao, Pronto,
    RecuperacaoLocal,
};
use js_sys::{Array, JsString, Uint8Array};
use leptos::prelude::*;
use leptos::reactive::owner::LocalStorage;
use leptos::task::spawn_local;
use modelo::Projeto;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{BroadcastChannel, Element, MessageEvent, PointerEvent};

use crate::abrir::{
    Aberto, LIMITES_IPAD, texto_do_aviso, texto_do_aviso_com_reserva, verificar_tamanho,
};
use crate::gesto::{Gestos, Ponto, Vista};
use crate::guarda::Situacao;
use crate::opfs::{self, ArmazenamentoOpfs};
use crate::orbita::Orbita;
use crate::planta::{self, PlantaSvg};
use crate::projetos::{
    self, EXTENSAO, Guardado, SUFIXO_TEMPORARIO, base_do_arquivo, candidatos_de, nome_base_seguro,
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

/// O que a pessoa quer fazer e que descarta o que está só na memória: sair do projeto ou recarregar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AcaoSaida {
    Projetos,
    Recarregar,
}

/// Os sinais e os armazenamentos que as telas compartilham. Tudo `Copy`, para os manipuladores
/// de evento e as tarefas assíncronas levarem uma cópia.
#[derive(Clone, Copy)]
struct Ctx {
    estado: RwSignal<Estado>,
    lista: RwSignal<Vec<Guardado>>,
    aviso: RwSignal<Option<Aviso>>,
    confirmar_apagar: RwSignal<Option<String>>,
    /// Com a gravação parada e alterações só na memória, a saída pede confirmação na tela do aviso forte.
    confirmar_saida: RwSignal<Option<AcaoSaida>>,
    /// Uma importação ou um apagar espera o armazenamento: as ações da lista ficam desligadas.
    ocupado: RwSignal<bool>,
    situacao: RwSignal<Situacao>,
    persistencia: RwSignal<Option<bool>>,
    guarda: StoredValue<Option<ArmazenamentoOpfs>, LocalStorage>,
    sessao: StoredValue<Option<Sessao>, LocalStorage>,
    recuperacao: StoredValue<Option<RecuperacaoLocal<ArmazenamentoOpfs>>, LocalStorage>,
    /// O canal com as outras abas deste aparelho (a lista de projetos).
    canal: StoredValue<Option<BroadcastChannel>, LocalStorage>,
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

/// A frase da vista 3D do iPad quando o projeto tem modelos livres: a vista daqui não os desenha, e a frase
/// diz isso em vez de calar. `None` sem modelo livre.
fn texto_modelos_livres_no_ipad(quantos: usize) -> Option<String> {
    match quantos {
        0 => None,
        1 => Some("Este projeto tem 1 modelo livre, que o iPad ainda não mostra na vista 3D. Ele continua no arquivo e aparece no computador.".into()),
        n => Some(format!("Este projeto tem {n} modelos livres, que o iPad ainda não mostra na vista 3D. Eles continuam no arquivo e aparecem no computador.")),
    }
}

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

/// Volta à lista: fecha o projeto desta aba (a posse é solta) e recarrega a lista.
fn voltar_inicio(ctx: Ctx) {
    let base = ctx
        .sessao
        .with_value(|sessao| sessao.as_ref().map(|s| s.base.clone()));
    ctx.sessao.set_value(None);
    ctx.recuperacao.set_value(None);
    ctx.confirmar_apagar.set(None);
    ctx.confirmar_saida.set(None);
    if let Some(base) = base {
        soltar(ctx, &base);
    }
    ctx.estado.set(Estado::Inicial);
    atualizar_lista(ctx);
}

/// `true` se a gravação parou e a sessão desta aba tem alterações que só estão na memória: sair
/// ou recarregar as perde.
fn so_na_memoria(ctx: Ctx) -> bool {
    ctx.situacao
        .with_untracked(|situacao| situacao.erro.is_some())
        && ctx
            .sessao
            .with_value(|sessao| sessao.as_ref().is_some_and(|s| s.alteracoes_pendentes))
}

/// Pede a saída (Projetos ou Recarregar). Se as alterações só estão na memória, a confirmação aparece
/// na tela do aviso forte, com "Exportar agora" ao lado; senão, a saída acontece já.
fn pedir_saida(ctx: Ctx, acao: AcaoSaida) {
    if so_na_memoria(ctx) {
        ctx.confirmar_saida.set(Some(acao));
    } else {
        executar_saida(ctx, acao);
    }
}

/// A saída de fato, depois da confirmação (se houve).
fn executar_saida(ctx: Ctx, acao: AcaoSaida) {
    ctx.confirmar_saida.set(None);
    match acao {
        AcaoSaida::Projetos => voltar_inicio(ctx),
        AcaoSaida::Recarregar => recarregar(),
    }
}

/// Sai da recuperação de `base` sem mexer no diário: solta a posse e volta à lista.
fn voltar_da_recuperacao(ctx: Ctx, base: &str) {
    ctx.recuperacao.set_value(None);
    soltar(ctx, base);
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

/// Abre o projeto `base`: pede a posse (se outra aba o tem, abre só para leitura), carrega os
/// arquivos dele do aparelho e abre o documento. Mostra o projeto, ou a recuperação se há
/// alterações não salvas.
fn abrir_projeto(ctx: Ctx, base: String) {
    ctx.aviso.set(None);
    ctx.estado.set(Estado::Carregando);
    let Some(guarda) = ctx.guarda.get_value() else {
        return;
    };
    spawn_local(async move {
        let posse = match guarda.abrir_projeto(&base).await {
            Ok(posse) => posse,
            Err(motivo) => {
                // A posse pode ter sido concedida antes da falha (ou a resposta chegou depois do
                // prazo): soltar aqui evita deixar o projeto preso nesta aba.
                aviso_erro(ctx, motivo);
                soltar(ctx, &base);
                voltar_inicio(ctx);
                return;
            }
        };
        let escreve = posse.escreve;
        match abrir_documento(guarda, &base, escreve, posse.reserva_usada) {
            Ok((AberturaLocal::Pronto(pronto), avisos)) => {
                abrir_pronto(ctx, base, *pronto, !escreve, false, avisos);
            }
            Ok((AberturaLocal::Recuperacao(recuperacao), _)) => {
                if escreve {
                    let passos = recuperacao.passos();
                    ctx.recuperacao.set_value(Some(*recuperacao));
                    ctx.estado.set(Estado::Recuperar {
                        base,
                        passos,
                        erro: None,
                    });
                } else {
                    aviso_erro(
                        ctx,
                        "Este projeto tem alterações não salvas em outra janela deste iPad. \
                         Feche essa janela ou salve nela, e abra de novo."
                            .to_owned(),
                    );
                    soltar(ctx, &base);
                    voltar_inicio(ctx);
                }
            }
            Err(erro) => {
                aviso_erro(ctx, erro);
                soltar(ctx, &base);
                voltar_inicio(ctx);
            }
        }
    });
}

/// O aviso quando a posse completou a troca do `.axarq`: a cópia de reserva (o temporário) virou o
/// arquivo na abertura, porque a última gravação parou antes de trocá-lo.
const AVISO_RESERVA_COMPLETADA: &str = "A última gravação não tinha terminado a troca do arquivo principal: \
     abri a cópia de reserva dela, e a troca foi completada.";

/// Abre o `.axarq` do projeto. Se ele falta ou não abre, e há um temporário de uma troca que não
/// terminou, abre o temporário (com aviso) e completa a troca, se a posse é de escrita. Com o
/// definitivo bom, um temporário que sobrou é de uma troca que já terminou, e sai. `reserva_usada`:
/// a posse já completou a troca (ver `Posse`), e o aviso é o da cópia de reserva.
fn abrir_documento(
    mut guarda: ArmazenamentoOpfs,
    base: &str,
    escreve: bool,
    reserva_usada: bool,
) -> Result<(AberturaLocal<ArmazenamentoOpfs>, Vec<String>), String> {
    let axarq = format!("{base}{EXTENSAO}");
    let temporario = format!("{axarq}{SUFIXO_TEMPORARIO}");
    let erro_do_principal =
        match DocumentoLocal::abrir(guarda.clone(), base, relogio(), LIMITES_IPAD) {
            Ok(aberto) => {
                if escreve && guarda.ler(&temporario).ok().flatten().is_some() {
                    let _ = guarda.apagar(&temporario);
                }
                let avisos = if reserva_usada {
                    vec![AVISO_RESERVA_COMPLETADA.to_owned()]
                } else {
                    Vec::new()
                };
                return Ok((aberto, avisos));
            }
            Err(erro) => erro,
        };
    let Some(reserva) = guarda.ler(&temporario).ok().flatten() else {
        return Err(erro_do_principal.to_string());
    };
    // Só o espelho: o definitivo é trocado depois, quando o temporário já abriu.
    guarda.espelhar(&axarq, &reserva)?;
    let aberto = DocumentoLocal::abrir(guarda.clone(), base, relogio(), LIMITES_IPAD)
        .map_err(|_| erro_do_principal.to_string())?;
    let mut avisos = vec![
        "O arquivo principal deste projeto não pôde ser aberto. Abri a cópia de reserva da última \
         gravação."
            .to_owned(),
    ];
    if escreve {
        guarda
            .gravar(&axarq, &reserva)
            .map_err(|erro| format!("Não foi possível completar a gravação: {erro}."))?;
    } else {
        avisos.push("Aberto só para leitura: a gravação não foi completada.".to_owned());
    }
    Ok((aberto, avisos))
}

/// Guarda o projeto aberto como sessão desta aba e o mostra. `avisos_antes` são os avisos da
/// abertura (por exemplo, a cópia de reserva usada).
fn abrir_pronto(
    ctx: Ctx,
    base: String,
    pronto: Pronto<ArmazenamentoOpfs>,
    somente_leitura: bool,
    alteracoes_pendentes: bool,
    avisos_antes: Vec<String>,
) {
    // A abertura só traz avisos antes quando usou a cópia de reserva (ver `abrir_documento`).
    let reserva = !avisos_antes.is_empty();
    let mut avisos = avisos_antes;
    avisos.extend(textos_dos_avisos(&pronto.avisos, somente_leitura, reserva));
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
            abrir_pronto(ctx, base, pronto, false, pendentes, Vec::new());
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
    let mut gravou = false;
    ctx.sessao.update_value(|opcao| {
        let Some(sessao) = opcao.as_mut() else {
            return;
        };
        if sessao.somente_leitura {
            return;
        }
        match sessao.doc.salvar(&sessao.projeto) {
            Ok(avisos) => {
                gravou = true;
                sessao.alteracoes_pendentes = false;
                sessao.avisos = textos_dos_avisos(&avisos, false, false);
            }
            Err(erro) => sessao.avisos = vec![format!("Não foi possível salvar: {erro}.")],
        }
    });
    if gravou {
        avisar_outras_abas(ctx);
    }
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

/// Exporta um projeto da lista: os bytes do `.axarq` como estão no aparelho, ou seja, o último
/// salvo. As alterações não salvas, se houver, ficam de fora, e a tela diz isso. Se só o temporário
/// de uma troca existe (a cópia de reserva), exporta ele.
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

/// Importa um `.axarq` escolhido para o armazenamento do iPad, com um nome base livre. Se o nome
/// já está em uso (aqui ou em outra janela), o projeto vai com o próximo nome livre, e a tela diz qual.
fn importar(ctx: Ctx, arquivo: web_sys::File) {
    ctx.aviso.set(None);
    ctx.ocupado.set(true);
    spawn_local(async move {
        let resultado = importar_arquivo(ctx, &arquivo).await;
        ctx.ocupado.set(false);
        match resultado {
            Ok(texto) => {
                aviso_ok(ctx, texto);
                avisar_outras_abas(ctx);
                atualizar_lista(ctx);
                pedir_persistencia_uma_vez(ctx);
            }
            Err(motivo) => aviso_erro(ctx, motivo),
        }
    });
}

/// A importação de fato: escolhe o nome, grava pelo `DocumentoLocal`, espera o worker e solta a
/// posse. Se algo falhou, apaga o que a importação deixou pela metade.
async fn importar_arquivo(ctx: Ctx, arquivo: &web_sys::File) -> Result<String, String> {
    verificar_tamanho(arquivo.size().max(0.0) as u64, &LIMITES_IPAD)?;
    let bytes = ler_bytes(arquivo).await?;
    let mut guarda = ctx.guarda.get_value().ok_or_else(|| {
        "O armazenamento deste iPad ainda está subindo. Tente de novo em instantes.".to_owned()
    })?;
    let primeiro = nome_base_seguro(&nome_normalizado(arquivo));
    let base = guarda
        .reservar(&candidatos_de(&primeiro))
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
    Ok(if base == primeiro {
        format!("Projeto “{base}” guardado neste iPad.")
    } else {
        format!("O nome “{primeiro}” já estava em uso neste iPad. Projeto guardado como “{base}”.")
    })
}

/// O nome do arquivo escolhido em NFC: o iPad às vezes entrega o nome decomposto (letra e acento
/// separados), e a limpeza do nome trocaria o acento por `-`.
fn nome_normalizado(arquivo: &web_sys::File) -> String {
    let nome = arquivo.name();
    JsString::from(nome.as_str())
        .normalize("NFC")
        .as_string()
        .unwrap_or(nome)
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
    ctx.ocupado.set(true);
    spawn_local(async move {
        let resultado = apagar_projeto(ctx, &base).await;
        ctx.ocupado.set(false);
        match resultado {
            Ok(true) => {
                aviso_ok(ctx, format!("Projeto “{base}” apagado deste iPad."));
                avisar_outras_abas(ctx);
            }
            Ok(false) => aviso_erro(
                ctx,
                "Este projeto está aberto em outra janela deste iPad.".to_owned(),
            ),
            Err(motivo) => aviso_erro(ctx, format!("Não foi possível apagar: {motivo}.")),
        }
        atualizar_lista(ctx);
    });
}

/// `Ok(false)` se outra aba tem o projeto. Senão, apaga os arquivos, espera o worker e solta a posse.
async fn apagar_projeto(ctx: Ctx, base: &str) -> Result<bool, String> {
    let Some(mut guarda) = ctx.guarda.get_value() else {
        return Err("O armazenamento deste iPad ainda está subindo.".to_owned());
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

/// O "Exportar agora" do aviso forte: só com um projeto aberto (é a saída que a pessoa tem).
fn botao_exportar(ctx: Ctx) -> impl IntoView {
    move || {
        matches!(ctx.estado.get(), Estado::Aberto(_)).then(|| {
            view! {
                <button class="botao" on:click=move |_| exportar_aberto(ctx)>
                    "Exportar agora"
                </button>
            }
        })
    }
}

/// Recarrega a página (o armazenamento volta a subir do zero).
fn recarregar() {
    if let Some(janela) = web_sys::window() {
        let _ = janela.location().reload();
    }
}

/// A tela inteira: cabeçalho com o botão de importar, o aviso forte se a gravação parou, o corpo
/// conforme o estado, e o rodapé.
#[component]
pub fn App() -> impl IntoView {
    let ctx = Ctx {
        estado: RwSignal::new(Estado::Iniciando),
        lista: RwSignal::new(Vec::new()),
        aviso: RwSignal::new(None),
        confirmar_apagar: RwSignal::new(None),
        confirmar_saida: RwSignal::new(None),
        ocupado: RwSignal::new(false),
        situacao: RwSignal::new(Situacao::default()),
        persistencia: RwSignal::new(None),
        guarda: StoredValue::new_local(None),
        sessao: StoredValue::new_local(None),
        recuperacao: StoredValue::new_local(None),
        canal: StoredValue::new_local(None),
    };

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
                <input
                    type="file"
                    accept=".axarq"
                    class="escolher"
                    disabled=move || ctx.ocupado.get()
                    on:change=ao_escolher
                />
            </label>
        </header>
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
                            <h2>"Não foi possível guardar neste iPad"</h2>
                            <p>{format!("{motivo}. As alterações feitas depois disso não estão guardadas aqui.")}</p>
                            {move || match ctx.confirmar_saida.get() {
                                Some(acao) => view! {
                                    <div class="confirmar">
                                        <p>"Há alterações só na memória. Exporte antes de sair."</p>
                                        <div class="acoes">
                                            {botao_exportar(ctx)}
                                            <button class="botao secundario" on:click=move |_| executar_saida(ctx, acao)>
                                                "Sair sem exportar"
                                            </button>
                                            <button class="botao secundario" on:click=move |_| ctx.confirmar_saida.set(None)>
                                                "Cancelar"
                                            </button>
                                        </div>
                                    </div>
                                }
                                .into_any(),
                                None => view! {
                                    <div class="acoes">
                                        {botao_exportar(ctx)}
                                        <button class="botao secundario" on:click=move |_| pedir_saida(ctx, AcaoSaida::Recarregar)>
                                            "Recarregar"
                                        </button>
                                    </div>
                                }
                                .into_any(),
                            }}
                        </section>
                    }
                })
        }}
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
/// na própria linha). Enquanto uma importação ou um apagar espera o armazenamento, as ações ficam
/// desligadas.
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
                            <p>{format!("Apagar “{base_da_linha}” deste iPad? Os arquivos saem daqui e não voltam.")}</p>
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
                    let base_abrir = base_da_linha.clone();
                    let base_exportar = base_da_linha.clone();
                    let base_pedir_apagar = base_da_linha.clone();
                    view! {
                        <div class="acoes">
                            <button
                                class="botao"
                                disabled=move || ctx.ocupado.get()
                                on:click=move |_| abrir_projeto(ctx, base_abrir.clone())
                            >
                                "Abrir"
                            </button>
                            <button
                                class="botao secundario"
                                disabled=move || ctx.ocupado.get()
                                on:click=move |_| exportar_da_lista(ctx, base_exportar.clone())
                            >
                                "Exportar"
                            </button>
                            <button
                                class="botao secundario"
                                disabled=move || ctx.ocupado.get()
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

/// A tela de recuperação: o projeto tinha alterações que não chegaram ao arquivo. Recuperar,
/// descartar, ou voltar à lista (que solta o projeto e deixa o diário como está).
#[component]
fn Recuperacao(ctx: Ctx, base: String, passos: usize, erro: Option<String>) -> impl IntoView {
    let base_recuperar = base.clone();
    let base_descartar = base.clone();
    let base_voltar = base.clone();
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
                <button class="botao secundario" on:click=move |_| voltar_da_recuperacao(ctx, &base_voltar)>
                    "Voltar à lista"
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
    // Fora do wasm `Cena3d` é `()` (não há vista 3D): o clippy nativo acusaria `unit_arg`.
    #[allow(clippy::unit_arg)]
    let cena3d = StoredValue::new_local(Cena3d::default());
    view! {
        <section class="acoes-projeto" class:oculto=move || aba.get() == Aba::Tres>
            <button class="botao secundario" on:click=move |_| pedir_saida(ctx, AcaoSaida::Projetos)>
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
            Aba::Tres => match texto_modelos_livres_no_ipad(projeto.modelos_livres().iter().count()) {
                Some(texto) => view! {
                    <div>
                        <p class="aviso" role="status">{texto}</p>
                        {corpo_3d(&projeto, cena3d, orbita)}
                    </div>
                }
                .into_any(),
                None => corpo_3d(&projeto, cena3d, orbita),
            },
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

#[cfg(test)]
mod testes_modelo_livre {
    use super::texto_modelos_livres_no_ipad;

    #[test]
    fn sem_modelo_livre_nao_ha_frase_e_com_modelo_a_frase_diz_o_que_falta() {
        assert_eq!(texto_modelos_livres_no_ipad(0), None);
        let um = texto_modelos_livres_no_ipad(1).expect("uma frase");
        assert!(um.contains("1 modelo livre") && um.contains("iPad"), "{um}");
        let dois = texto_modelos_livres_no_ipad(2).expect("uma frase");
        assert!(dois.contains("2 modelos livres"), "{dois}");
    }
}
