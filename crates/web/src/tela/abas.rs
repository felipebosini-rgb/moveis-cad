//! As abas dos projetos abertos no iPad (T1, PR 1). Cada projeto aberto tem a sua aba, com a situação
//! (abrindo, recuperação ou pronto) e a vista dele (planta ou 3D, zoom, órbita). Trocar de aba ou ir à
//! lista não fecha nada e não solta a posse; fechar solta a posse uma vez só. As regras puras (ordem,
//! quem fica na frente, teto, o que é "só na memória") estão em `crate::abertos` e `crate::guarda`; aqui
//! fica o que mexe no armazenamento e na tela.
//!
//! Quem muda `ctx.abertos` não chama outra função que também o lê dentro da mesma mudança: o
//! `StoredValue` não empresta duas vezes. Por isso cada função pega o que precisa, solta, e só então
//! atualiza a faixa (`ctx.faixa`) e a tela (`ctx.estado`).
//!
//! Três regras que o resto da tela conta com:
//! - Fechar uma aba que ainda abre (posse pedida, sem resposta) a põe em `Cancelando`: sai da faixa e
//!   do teto, mas a base continua reservada (`aberta_de_base`). Quem termina a abertura solta a posse.
//! - Nada é dado como salvo antes de o aparelho confirmar: cada aba guarda o número da sua última
//!   operação (`ultima`), e "Salvar e fechar" e o fechar esperam a confirmação (`fechar_depois_de_confirmar`).
//! - Uma aba com alteração que pode não estar no aparelho nunca fecha sem pergunta.

use std::collections::BTreeMap;
use std::sync::Arc;

use arquivo::{
    AberturaLocal, Armazenamento, DocumentoLocal, FalhaRecuperacao, Pronto, RecuperacaoLocal,
};
use leptos::prelude::*;
use leptos::reactive::owner::LocalStorage;
use leptos::task::spawn_local;
use modelo::Projeto;

use crate::abertos;
use crate::abrir::LIMITES_IPAD;
use crate::gesto::Vista;
use crate::guarda;
use crate::opfs::ArmazenamentoOpfs;
use crate::orbita::Orbita;
use crate::planta;
use crate::projetos::{EXTENSAO, SUFIXO_TEMPORARIO};
use crate::resumo::Resumo;

use super::{
    Aba, Aviso, Cena3d, Controles, Ctx, Estado, Fechamento, Visto, atualizar_lista,
    avisar_outras_abas, aviso_erro, pedir_persistencia_uma_vez, recarregar, relogio, soltar,
    textos_dos_avisos,
};

/// O aviso quando a posse completou a troca do `.axarq`: a cópia de reserva (o temporário) virou o
/// arquivo na abertura, porque a última gravação parou antes de trocá-lo.
const AVISO_RESERVA_COMPLETADA: &str = "A última gravação não tinha terminado a troca do arquivo principal: \
     abri a cópia de reserva dela, e a troca foi completada.";

/// Uma aba: um projeto aberto, abrindo, ou à espera da recuperação, nesta página.
pub struct Aberta {
    /// Identifica a aba (o nome do projeto pode repetir depois de fechar; o id não).
    pub id: u64,
    pub base: String,
    pub estagio: Estagio,
    /// Memória estimada do projeto (bytes), depois que ele abre. Enquanto abre, zero.
    pub memoria: u64,
    /// O número da última operação que esta aba mandou ao armazenamento (0 se nenhuma). Enquanto o
    /// aparelho não confirma até ele, a aba não está salva (ver `Gravacao`).
    pub ultima: u64,
    /// A aba escolhida (planta ou 3D) e a vista de cada uma: sobrevivem a trocar de aba.
    pub aba: RwSignal<Aba>,
    pub vista: RwSignal<Vista>,
    pub orbita: RwSignal<Orbita>,
    /// O rascunho do nome (o que está no campo, mesmo sem "Renomear"): sobrevive a trocar de aba.
    pub nome: RwSignal<String>,
    /// A cena 3D montada: solta quando a aba sai da frente (memória de GPU), e montada de novo na volta.
    pub cena3d: StoredValue<Cena3d, LocalStorage>,
}

/// Em que pé está a aba.
pub enum Estagio {
    /// Posse pedida e documento sendo aberto.
    Abrindo,
    /// Fechada enquanto abria: a posse ainda não voltou. Fora da faixa e da contagem do teto, mas a base
    /// continua reservada (`aberta_de_base`) até a posse voltar e ser solta. Abrir de novo nesse
    /// intervalo volta a `Abrindo`, sem outra posse.
    Cancelando,
    /// Alterações não salvas no diário: recuperar ou descartar.
    Recuperar {
        recuperacao: Box<RecuperacaoLocal<ArmazenamentoOpfs>>,
        passos: usize,
        erro: Option<String>,
    },
    /// Projeto aberto, pronto para editar.
    Pronta(Box<Sessao>),
}

/// O documento (com o diário), o projeto em memória e o que a tela mostra sobre ele.
pub struct Sessao {
    pub doc: DocumentoLocal<ArmazenamentoOpfs>,
    pub projeto: Projeto,
    pub avisos: Vec<String>,
    pub somente_leitura: bool,
    pub alteracoes_pendentes: bool,
}

/// Uma aba na faixa: o que a faixa precisa desenhar.
#[derive(Clone, Debug, PartialEq)]
pub struct Faixa {
    pub id: u64,
    pub base: String,
    /// Há alteração que não está no `.axarq` (salva ou pendente de recuperação), ou que o aparelho
    /// ainda não confirmou.
    pub pendente: bool,
    pub so_leitura: bool,
}

/// Como terminou a abertura de uma aba.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Fim {
    /// O projeto está aberto (pronto ou à espera da recuperação).
    Aberta,
    /// O teto de memória não deixa abrir: a aba saiu e a posse foi solta.
    PorMemoria,
    /// A abertura falhou: a aba saiu e a posse foi solta. O motivo vai para o aviso de quem chamou.
    Falhou(String),
    /// A aba foi fechada enquanto abria: nada a mostrar.
    Cancelada,
}

/// Para onde a frente vai quando a aba sai.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Destino {
    /// A vizinha da direita, senão a da esquerda, senão a lista.
    Vizinha,
    /// Sempre a lista ("Voltar à lista").
    Lista,
    /// A abertura não deu certo: a frente volta à de onde a pessoa tocou (`None`, a lista), se ela ainda
    /// está aberta (ver `abertos::frente_do_toque_depois_de_falhar`).
    Toque(Option<u64>),
}

/// O que se confere, depois de o aparelho confirmar, antes de fechar uma aba (ver `fechar_conferido`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Conferir {
    /// Volta à pergunta se a aba ainda tem alteração não salva, ou só existe na memória.
    SeMudou,
    /// "Fechar sem salvar": volta à pergunta se o diário não está protegido, ou se a alteração só existe
    /// na memória (a alteração não salva é esperada aqui, porque fica no diário).
    SeSemProtecao,
}

/// O que o armazenamento sabe agora: se a gravação parou, e até qual operação o aparelho confirmou.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Gravacao {
    parou: bool,
    confirmadas: u64,
}

fn gravacao(ctx: Ctx) -> Gravacao {
    let parou = ctx
        .situacao
        .with_untracked(|situacao| situacao.erro.is_some());
    let confirmadas = ctx
        .guarda
        .with_value(|guarda| guarda.as_ref().map_or(0, ArmazenamentoOpfs::confirmadas));
    Gravacao { parou, confirmadas }
}

/// O número da última operação enfileirada no armazenamento (0 se ainda não há armazenamento).
fn ultima_operacao(ctx: Ctx) -> u64 {
    ctx.guarda
        .with_value(|guarda| guarda.as_ref().map_or(0, ArmazenamentoOpfs::ultima))
}

impl Aberta {
    fn cancelando(&self) -> bool {
        matches!(self.estagio, Estagio::Cancelando)
    }

    /// Alteração não salva no diário desta aba (a pessoa ainda não mandou salvar).
    fn alteracao_nao_salva(&self) -> bool {
        matches!(&self.estagio, Estagio::Pronta(sessao) if sessao.alteracoes_pendentes)
    }

    /// A última operação desta aba ainda não está no aparelho.
    fn sem_confirmacao(&self, g: Gravacao) -> bool {
        guarda::sem_confirmacao(self.ultima, g.confirmadas)
    }

    /// Há alteração que ainda não está no `.axarq`: aparece como "•" na faixa.
    fn pendente(&self, g: Gravacao) -> bool {
        match &self.estagio {
            Estagio::Abrindo | Estagio::Cancelando => false,
            Estagio::Recuperar { passos, .. } => *passos > 0 || self.sem_confirmacao(g),
            Estagio::Pronta(_) => self.alteracao_nao_salva() || self.sem_confirmacao(g),
        }
    }

    /// Alteração que só existe na memória desta aba: a gravação parou e a aba tem alteração não salva,
    /// ou uma operação que o aparelho não confirmou (ver `guarda::so_na_memoria`).
    fn so_na_memoria(&self, g: Gravacao) -> bool {
        matches!(self.estagio, Estagio::Pronta(_))
            && guarda::so_na_memoria(
                g.parou,
                self.alteracao_nao_salva(),
                self.ultima,
                g.confirmadas,
            )
    }

    /// O fechar pergunta na tela: a aba tem alteração não salva, ou só existe na memória.
    fn pergunta_de_fechar(&self, g: Gravacao) -> bool {
        self.alteracao_nao_salva() || self.so_na_memoria(g)
    }

    /// Fechar sem salvar só é seguro se o diário está protegido e a alteração não está só na memória.
    fn sem_protecao_ou_so_na_memoria(&self, g: Gravacao) -> bool {
        let sem_protecao =
            matches!(&self.estagio, Estagio::Pronta(sessao) if !sessao.doc.protegido());
        sem_protecao || self.so_na_memoria(g)
    }

    /// Depois que o aparelho confirmou, a aba volta à pergunta pelo critério `conferir`.
    fn volta_a_pergunta(&self, g: Gravacao, conferir: Conferir) -> bool {
        match conferir {
            Conferir::SeMudou => self.pergunta_de_fechar(g),
            Conferir::SeSemProtecao => self.sem_protecao_ou_so_na_memoria(g),
        }
    }

    fn so_leitura(&self) -> bool {
        matches!(&self.estagio, Estagio::Pronta(sessao) if sessao.somente_leitura)
    }
}

/// O id da aba do projeto `base` (sem diferenciar maiúsculas), se ele está aberto, abrindo, ou fechando
/// durante a abertura (a base continua reservada até a posse ser solta).
pub fn aberta_de_base(ctx: Ctx, base: &str) -> Option<u64> {
    ctx.abertos.with_value(|abertas| {
        let nomes: Vec<&str> = abertas.iter().map(|aba| aba.base.as_str()).collect();
        abertos::posicao(&nomes, base).map(|i| abertas[i].id)
    })
}

/// `true` se a aba `id` está em `Cancelando` (fechada enquanto abria).
fn cancelando(ctx: Ctx, id: u64) -> bool {
    ctx.abertos
        .with_value(|abertas| abertas.iter().any(|aba| aba.id == id && aba.cancelando()))
}

/// `true` se a aba `id` não existe mais ou foi fechada enquanto abria (a abertura devolve a posse).
fn cancelada(ctx: Ctx, id: u64) -> bool {
    ctx.abertos.with_value(|abertas| {
        abertas
            .iter()
            .find(|aba| aba.id == id)
            .is_none_or(Aberta::cancelando)
    })
}

/// `true` se o projeto `base` tem aba visível na faixa nesta página (reativo: a lista o usa para
/// "Ir para o projeto").
pub fn aberto_na_faixa(ctx: Ctx, base: &str) -> bool {
    ctx.faixa.with(|abas| {
        let nomes: Vec<&str> = abas.iter().map(|aba| aba.base.as_str()).collect();
        abertos::posicao(&nomes, base).is_some()
    })
}

/// O nome do projeto da aba `id`.
pub fn base_da_aba(ctx: Ctx, id: u64) -> Option<String> {
    ctx.abertos.with_value(|abertas| {
        abertas
            .iter()
            .find(|aba| aba.id == id)
            .map(|aba| aba.base.clone())
    })
}

/// A cena 3D da aba `id`, para a tela do projeto montar a vista 3D nela.
pub fn cena_da_aba(ctx: Ctx, id: u64) -> Option<StoredValue<Cena3d, LocalStorage>> {
    ctx.abertos.with_value(|abertas| {
        abertas
            .iter()
            .find(|aba| aba.id == id)
            .map(|aba| aba.cena3d)
    })
}

/// Os botões de exportar do aviso forte: as abas com alteração só na memória. Sem nenhuma, a aba da
/// frente (se estiver aberta), como antes. Pares (id, nome do projeto).
pub fn exportaveis(ctx: Ctx) -> Vec<(u64, String)> {
    let g = gravacao(ctx);
    let so_na_memoria: Vec<(u64, String)> = ctx.abertos.with_value(|abertas| {
        abertas
            .iter()
            .filter(|aba| aba.so_na_memoria(g))
            .map(|aba| (aba.id, aba.base.clone()))
            .collect()
    });
    if !so_na_memoria.is_empty() {
        return so_na_memoria;
    }
    let frente = ctx.frente.get_untracked();
    ctx.abertos.with_value(|abertas| {
        abertas
            .iter()
            .filter(|aba| Some(aba.id) == frente && matches!(aba.estagio, Estagio::Pronta(_)))
            .map(|aba| (aba.id, aba.base.clone()))
            .collect()
    })
}

/// A pergunta de fechar: o nome e se o diário está protegido. `None` se a aba não está pronta.
pub fn situacao_de_fechar(ctx: Ctx, id: u64) -> Option<(String, bool)> {
    ctx.abertos.with_value(|abertas| {
        let aba = abertas.iter().find(|aba| aba.id == id)?;
        match &aba.estagio {
            Estagio::Pronta(sessao) => Some((aba.base.clone(), sessao.doc.protegido())),
            _ => None,
        }
    })
}

/// `true` se a gravação parou e alguma aba tem alteração que só existe na memória: sair ou recarregar
/// as perde, então pede confirmação.
pub fn so_na_memoria(ctx: Ctx) -> bool {
    let g = gravacao(ctx);
    g.parou
        && ctx
            .abertos
            .with_value(|abertas| abertas.iter().any(|aba| aba.pergunta_de_fechar(g)))
}

/// Recarregar: pede confirmação se alguma aba tem alteração só na memória.
pub fn pedir_recarregar(ctx: Ctx) {
    if so_na_memoria(ctx) {
        ctx.confirmar_saida.set(true);
    } else {
        recarregar();
    }
}

/// Atualiza a faixa (base, "•" e só leitura de cada aba) a partir das abas. As abas que estão fechando
/// durante a abertura não aparecem. Só atribui se mudou (a faixa é relida a cada confirmação).
pub fn atualizar_faixa(ctx: Ctx) {
    let g = gravacao(ctx);
    let faixa: Vec<Faixa> = ctx.abertos.with_value(|abertas| {
        abertas
            .iter()
            .filter(|aba| !aba.cancelando())
            .map(|aba| Faixa {
                id: aba.id,
                base: aba.base.clone(),
                pendente: aba.pendente(g),
                so_leitura: aba.so_leitura(),
            })
            .collect()
    });
    if ctx.faixa.with_untracked(|atual| *atual != faixa) {
        ctx.faixa.set(faixa);
    }
}

/// Os ids das abas que aparecem na faixa, na ordem de abertura.
fn visiveis_em_ordem(ctx: Ctx) -> Vec<u64> {
    ctx.abertos.with_value(|abertas| {
        abertas
            .iter()
            .filter(|aba| !aba.cancelando())
            .map(|aba| aba.id)
            .collect()
    })
}

/// Quantas abas aparecem (para o teto de quantidade): as que fecham durante a abertura não contam.
fn quantas_visiveis(ctx: Ctx) -> usize {
    visiveis_em_ordem(ctx).len()
}

/// Põe a aba `nova` na frente (ou a lista, com `None`) e solta a cena 3D das outras abas.
fn trocar_frente(ctx: Ctx, nova: Option<u64>) {
    ctx.frente.set(nova);
    ctx.abertos.with_value(|abertas| {
        for aba in abertas.iter().filter(|aba| Some(aba.id) != nova) {
            soltar_cena(aba.cena3d);
        }
    });
}

/// A tela de uma aba: o que mostrar agora.
fn visao(aba: &Aberta) -> Estado {
    match &aba.estagio {
        Estagio::Abrindo | Estagio::Cancelando => Estado::Carregando,
        Estagio::Recuperar { passos, erro, .. } => Estado::Recuperar {
            id: aba.id,
            base: aba.base.clone(),
            passos: *passos,
            erro: erro.clone(),
        },
        Estagio::Pronta(sessao) => Estado::Aberto(Box::new(Visto {
            controles: Controles {
                id: aba.id,
                aba: aba.aba,
                vista: aba.vista,
                orbita: aba.orbita,
                nome: aba.nome,
            },
            somente_leitura: sessao.somente_leitura,
            alteracoes_pendentes: sessao.alteracoes_pendentes,
            resumo: Resumo::de(&sessao.projeto),
            planta: planta::gerar(&sessao.projeto).map_err(|motivo| motivo.mensagem().to_owned()),
            avisos: sessao.avisos.clone(),
            projeto: Arc::new(sessao.projeto.clone()),
        })),
    }
}

/// Mostra a aba da frente na tela (a partir do que ela tem agora).
fn renderizar_frente(ctx: Ctx) {
    let Some(id) = ctx.frente.get_untracked() else {
        return;
    };
    let estado = ctx
        .abertos
        .with_value(|abertas| abertas.iter().find(|aba| aba.id == id).map(visao));
    ctx.estado.set(estado.unwrap_or(Estado::Inicial));
}

/// Traz a aba `id` para a frente e a mostra.
fn mostrar(ctx: Ctx, id: u64) {
    trocar_frente(ctx, Some(id));
    renderizar_frente(ctx);
}

/// Troca de aba (pela faixa): não fecha nada, não solta a posse, não perde alteração.
pub fn trocar_para(ctx: Ctx, id: u64) {
    ctx.aviso.set(None);
    mostrar(ctx, id);
}

/// "Projetos": vai à lista sem fechar nenhuma aba. Os projetos continuam abertos, com a posse.
pub fn ir_para_lista(ctx: Ctx) {
    trocar_frente(ctx, None);
    ctx.fechando.set(None);
    ctx.confirmar_saida.set(false);
    ctx.confirmar_apagar.set(None);
    ctx.estado.set(Estado::Inicial);
    atualizar_lista(ctx);
}

/// Solta a cena 3D de uma aba que saiu da frente (memória de GPU).
#[cfg(target_arch = "wasm32")]
fn soltar_cena(cena: StoredValue<Cena3d, LocalStorage>) {
    cena.set_value(None);
}

#[cfg(not(target_arch = "wasm32"))]
fn soltar_cena(_cena: StoredValue<Cena3d, LocalStorage>) {}

/// Roda `tarefa` depois que a tela da aba saiu (um turno de evento à frente): os sinais da aba só são
/// descartados quando nada mais os lê.
#[cfg(target_arch = "wasm32")]
fn depois_de_desmontar(tarefa: impl FnOnce() + 'static) {
    let Some(janela) = web_sys::window() else {
        return;
    };
    let tarefa = wasm_bindgen::closure::Closure::once_into_js(tarefa);
    let _ = janela.set_timeout_with_callback_and_timeout_and_arguments_0(
        wasm_bindgen::JsCast::unchecked_ref(&tarefa),
        0,
    );
}

#[cfg(not(target_arch = "wasm32"))]
fn depois_de_desmontar(tarefa: impl FnOnce() + 'static) {
    tarefa();
}

/// Descarta uma aba que saiu: solta a cena 3D (a GPU) agora, e os sinais depois que a tela antiga desmontou.
fn descartar_aba(aba: Aberta) {
    let Aberta {
        aba: sinal_da_aba,
        vista,
        orbita,
        nome,
        cena3d,
        ..
    } = aba;
    soltar_cena(cena3d);
    depois_de_desmontar(move || {
        sinal_da_aba.dispose();
        vista.dispose();
        orbita.dispose();
        nome.dispose();
        cena3d.dispose();
    });
}

/// Um id novo para uma aba.
fn novo_id(ctx: Ctx) -> u64 {
    let mut id = 0;
    ctx.proximo_id.update_value(|atual| {
        *atual += 1;
        id = *atual;
    });
    id
}

/// Põe uma aba nova (abrindo) no fim da lista. Com `na_frente`, ela vai para a frente já agora.
fn abrir_aba(ctx: Ctx, base: String, na_frente: bool) -> u64 {
    let id = novo_id(ctx);
    // Fora do wasm `Cena3d` é `()` (não há vista 3D): o clippy nativo acusaria `unit_arg`.
    #[allow(clippy::unit_arg)]
    let cena3d = StoredValue::new_local(Cena3d::default());
    let aba = Aberta {
        id,
        base,
        estagio: Estagio::Abrindo,
        memoria: 0,
        ultima: 0,
        aba: RwSignal::new(Aba::Planta),
        vista: RwSignal::new(Vista::AJUSTADA),
        orbita: RwSignal::new(Orbita::INICIAL),
        nome: RwSignal::new(String::new()),
        cena3d,
    };
    ctx.abertos.update_value(|abertas| {
        abertas.push(aba);
    });
    atualizar_faixa(ctx);
    if na_frente {
        trocar_frente(ctx, Some(id));
        ctx.estado.set(Estado::Carregando);
    }
    id
}

/// Troca o estágio da aba `id` (e, se dado, a memória estimada) e a mostra se ela está na frente.
fn definir(ctx: Ctx, id: u64, estagio: Estagio, memoria: Option<u64>) {
    let mut estagio = Some(estagio);
    ctx.abertos.update_value(|abertas| {
        if let Some(aba) = abertas.iter_mut().find(|aba| aba.id == id) {
            if let Some(novo) = estagio.take() {
                aba.estagio = novo;
            }
            if let Some(bytes) = memoria {
                aba.memoria = bytes;
            }
        }
    });
    atualizar_faixa(ctx);
    if ctx.frente.get_untracked() == Some(id) {
        renderizar_frente(ctx);
    }
}

/// Guarda na aba `id` a última operação que ela mandou (quando a abertura ou a recuperação gravou
/// algo). `ultima` 0 não muda nada.
fn anotar_ultima(ctx: Ctx, id: u64, ultima: u64) {
    if ultima == 0 {
        return;
    }
    ctx.abertos.update_value(|abertas| {
        if let Some(aba) = abertas.iter_mut().find(|aba| aba.id == id) {
            aba.ultima = aba.ultima.max(ultima);
        }
    });
}

/// Se a aba `id` está na frente, a vizinha (ou a lista) passa à frente. Chamada antes de a aba sair da
/// lista, para a vizinha ser achada na ordem.
fn tirar_da_frente(ctx: Ctx, id: u64, destino: Destino) {
    if ctx.frente.get_untracked() != Some(id) {
        return;
    }
    match destino {
        Destino::Lista => ir_para_lista(ctx),
        Destino::Vizinha => {
            let ordem = visiveis_em_ordem(ctx);
            match abertos::frente_depois_de_fechar(&ordem, Some(id), id) {
                Some(outra) => mostrar(ctx, outra),
                None => ir_para_lista(ctx),
            }
        }
        Destino::Toque(de_onde) => {
            let ordem = visiveis_em_ordem(ctx);
            match abertos::frente_do_toque_depois_de_falhar(&ordem, de_onde, id) {
                Some(origem) => mostrar(ctx, origem),
                None => ir_para_lista(ctx),
            }
        }
    }
}

/// Limpa a pergunta de fechar (ou a espera) se ela é da aba `id`.
fn limpar_fechando(ctx: Ctx, id: u64) {
    if matches!(ctx.fechando.get_untracked(), Some(f) if f.id == id) {
        ctx.fechando.set(None);
    }
}

/// Tira a aba `id` da lista, sem soltar a posse (quem chama solta). Se ela era a da frente, a vizinha
/// (ou a lista) passa à frente. Devolve o nome do projeto, se a aba existia.
fn remover_aba(ctx: Ctx, id: u64, destino: Destino) -> Option<String> {
    tirar_da_frente(ctx, id, destino);
    let mut retirada = None;
    ctx.abertos.update_value(|abertas| {
        if let Some(i) = abertas.iter().position(|aba| aba.id == id) {
            retirada = Some(abertas.remove(i));
        }
    });
    let aba = retirada?;
    let base = aba.base.clone();
    limpar_fechando(ctx, id);
    atualizar_faixa(ctx);
    descartar_aba(aba);
    Some(base)
}

/// Tira a aba da lista e solta a posse do projeto dela (uma vez).
fn remover_e_soltar(ctx: Ctx, id: u64, base: &str, destino: Destino) {
    remover_aba(ctx, id, destino);
    soltar(ctx, base);
}

/// Fecha a aba `id` que ainda abre: ela sai da faixa já, a base fica reservada, e a abertura que
/// termina devolve a posse (ver `carregar`).
fn cancelar_abertura(ctx: Ctx, id: u64, destino: Destino) {
    tirar_da_frente(ctx, id, destino);
    ctx.abertos.update_value(|abertas| {
        if let Some(aba) = abertas.iter_mut().find(|aba| aba.id == id) {
            aba.estagio = Estagio::Cancelando;
        }
    });
    limpar_fechando(ctx, id);
    atualizar_faixa(ctx);
    if destino == Destino::Lista {
        ir_para_lista(ctx);
    }
}

/// Abre de novo uma aba que estava `Cancelando`: a posse dela ainda está a caminho, então a mesma
/// abertura continua (sem pedir outra posse).
fn reviver(ctx: Ctx, id: u64) {
    ctx.abertos.update_value(|abertas| {
        if let Some(aba) = abertas
            .iter_mut()
            .find(|aba| aba.id == id && aba.cancelando())
        {
            aba.estagio = Estagio::Abrindo;
        }
    });
    atualizar_faixa(ctx);
}

/// Fecha a aba `id` agora, sem perguntar e sem esperar o aparelho (quem chama já decidiu). Uma aba que
/// ainda abre não solta aqui: `cancelar_abertura` deixa a abertura que termina soltar a posse.
fn fechar_ja(ctx: Ctx, id: u64, destino: Destino) {
    let abrindo = ctx.abertos.with_value(|abertas| {
        abertas
            .iter()
            .any(|aba| aba.id == id && matches!(aba.estagio, Estagio::Abrindo))
    });
    if abrindo {
        cancelar_abertura(ctx, id, destino);
        return;
    }
    if let Some(base) = remover_aba(ctx, id, destino) {
        soltar(ctx, &base);
    }
    if destino == Destino::Lista {
        ir_para_lista(ctx);
    }
}

/// Fecha a aba `id` depois que o aparelho confirma a última operação dela (B2). Enquanto espera, a aba
/// fica em "Fechando…". Se a aba volta a precisar de pergunta enquanto espera (`conferir`), a pergunta
/// volta; se a confirmação falha ou vence o prazo, a aba segue aberta, com o aviso.
fn fechar_depois_de_confirmar(ctx: Ctx, id: u64, destino: Destino, conferir: Conferir) {
    let Some(guarda) = ctx.guarda.get_value() else {
        fechar_ja(ctx, id, destino);
        return;
    };
    ctx.fechando.set(Some(Fechamento {
        id,
        esperando: true,
    }));
    spawn_local(async move {
        loop {
            let Some((ultima, base)) = ctx.abertos.with_value(|abertas| {
                abertas
                    .iter()
                    .find(|aba| aba.id == id)
                    .map(|aba| (aba.ultima, aba.base.clone()))
            }) else {
                limpar_fechando(ctx, id);
                return;
            };
            if let Err(motivo) = guarda.concluir_ate(ultima).await {
                limpar_fechando(ctx, id);
                aviso_erro(
                    ctx,
                    format!(
                        "“{base}” não foi fechado. {}. As alterações ficam na aba.",
                        motivo.trim_end_matches('.')
                    ),
                );
                return;
            }
            // Uma operação nova, enfileirada enquanto esperava, também precisa chegar ao aparelho.
            let g = gravacao(ctx);
            let falta_mais = ctx.abertos.with_value(|abertas| {
                abertas
                    .iter()
                    .find(|aba| aba.id == id)
                    .is_some_and(|aba| aba.sem_confirmacao(g))
            });
            if !falta_mais {
                break;
            }
        }
        limpar_fechando(ctx, id);
        if deve_perguntar(ctx, id, conferir) {
            ctx.fechando.set(Some(Fechamento {
                id,
                esperando: false,
            }));
            return;
        }
        fechar_ja(ctx, id, destino);
    });
}

/// `true` se a aba `id` espera o aparelho confirmar a última operação dela. Com a gravação parada não
/// espera: nada mais vai chegar ao aparelho, e a pergunta (ou o fechar) é decidido na hora.
fn espera_de_confirmacao(ctx: Ctx, id: u64, g: Gravacao) -> bool {
    !g.parou
        && ctx.abertos.with_value(|abertas| {
            abertas.iter().any(|aba| {
                aba.id == id
                    && !matches!(aba.estagio, Estagio::Abrindo | Estagio::Cancelando)
                    && aba.sem_confirmacao(g)
            })
        })
}

/// `true` se a aba `id` deve voltar à pergunta pelo critério `conferir` (ver `Aberta::volta_a_pergunta`).
fn deve_perguntar(ctx: Ctx, id: u64, conferir: Conferir) -> bool {
    let g = gravacao(ctx);
    ctx.abertos.with_value(|abertas| {
        abertas
            .iter()
            .find(|aba| aba.id == id)
            .is_some_and(|aba| aba.volta_a_pergunta(g, conferir))
    })
}

/// Fecha a aba com o destino dado, conferindo antes (`conferir`): espera o aparelho se a última operação
/// dela ainda não chegou (B2); se a aba precisa de pergunta, pergunta; senão fecha na hora.
fn fechar_conferido(ctx: Ctx, id: u64, destino: Destino, conferir: Conferir) {
    let g = gravacao(ctx);
    if espera_de_confirmacao(ctx, id, g) {
        fechar_depois_de_confirmar(ctx, id, destino, conferir);
    } else if deve_perguntar(ctx, id, conferir) {
        ctx.fechando.set(Some(Fechamento {
            id,
            esperando: false,
        }));
    } else {
        fechar_ja(ctx, id, destino);
    }
}

/// Fecha a aba com o destino dado (o "×" sem alteração, a recuperação e "Voltar à lista"). Ver
/// `fechar_conferido`.
fn fechar_com(ctx: Ctx, id: u64, destino: Destino) {
    fechar_conferido(ctx, id, destino, Conferir::SeMudou);
}

/// O "×" de uma aba: com alteração (não salva, ou só na memória), pergunta na tela; senão fecha, depois
/// de o aparelho confirmar o que ela mandou. Com a aba já esperando o aparelho, o "×" não faz nada.
pub fn pedir_fechar(ctx: Ctx, id: u64) {
    if matches!(ctx.fechando.get_untracked(), Some(f) if f.id == id && f.esperando) {
        return;
    }
    let g = gravacao(ctx);
    let pergunta = ctx.abertos.with_value(|abertas| {
        abertas
            .iter()
            .find(|aba| aba.id == id)
            .is_some_and(|aba| aba.pergunta_de_fechar(g))
    });
    if pergunta {
        ctx.fechando.set(Some(Fechamento {
            id,
            esperando: false,
        }));
    } else {
        fechar_com(ctx, id, Destino::Vizinha);
    }
}

/// "Fechar sem salvar" da pergunta: a alteração fica no diário (para recuperar), e a aba fecha depois
/// de o aparelho confirmar o que ela já mandou. Antes de fechar, volta à pergunta se o diário não está
/// protegido ou se a alteração só existe na memória (ver `Conferir::SeSemProtecao`).
pub fn fechar_sem_salvar(ctx: Ctx, id: u64) {
    fechar_conferido(ctx, id, Destino::Vizinha, Conferir::SeSemProtecao);
}

/// "Fechar e perder" da pergunta (a gravação parada): a pessoa já foi avisada de que só a exportação
/// guarda a alteração.
pub fn fechar_e_perder(ctx: Ctx, id: u64) {
    fechar_ja(ctx, id, Destino::Vizinha);
}

/// "Voltar à lista" da recuperação: sempre vai à lista, e a aba sai (o diário fica como estava).
pub fn voltar_a_lista(ctx: Ctx, id: u64) {
    fechar_com(ctx, id, Destino::Lista);
}

/// Salva o projeto da aba `id` (a gravação nova vira a base do diário). Com erro, a aba fica como está.
pub fn salvar_id(ctx: Ctx, id: u64) -> Result<(), String> {
    pedir_persistencia_uma_vez(ctx);
    let mut resultado: Result<(), String> = Ok(());
    let mut gravou = false;
    ctx.abertos.update_value(|abertas| {
        let Some(aba) = abertas.iter_mut().find(|aba| aba.id == id) else {
            return;
        };
        let antes = ultima_operacao(ctx);
        let Estagio::Pronta(sessao) = &mut aba.estagio else {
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
            Err(erro) => {
                let texto = format!("Não foi possível salvar: {erro}.");
                sessao.avisos = vec![texto.clone()];
                resultado = Err(texto);
            }
        }
        let depois = ultima_operacao(ctx);
        if depois > antes {
            aba.ultima = depois;
        }
    });
    if gravou {
        avisar_outras_abas(ctx);
    }
    atualizar_faixa(ctx);
    if ctx.frente.get_untracked() == Some(id) {
        renderizar_frente(ctx);
    }
    resultado
}

/// "Salvar e fechar" da pergunta: se o salvar der certo, espera o aparelho confirmar e fecha; se não, a
/// aba fica aberta com o aviso.
pub fn salvar_e_fechar(ctx: Ctx, id: u64) {
    match salvar_id(ctx, id) {
        Ok(()) => fechar_depois_de_confirmar(ctx, id, Destino::Vizinha, Conferir::SeMudou),
        Err(motivo) => {
            limpar_fechando(ctx, id);
            let base = base_da_aba(ctx, id).unwrap_or_default();
            aviso_erro(ctx, format!("“{base}” não foi fechado. {motivo}"));
        }
    }
}

/// Renomeia o projeto da aba `id`: uma transação do `modelo`, registrada no diário. Só vai para o
/// `.axarq` com [`salvar_id`]. O rascunho do nome (`nome`) acompanha, e a cena 3D guardada sai (o
/// projeto mudou).
pub fn renomear(ctx: Ctx, id: u64, novo: String) {
    let novo = novo.trim().to_owned();
    ctx.abertos.update_value(|abertas| {
        let Some(aba) = abertas.iter_mut().find(|aba| aba.id == id) else {
            return;
        };
        let antes = ultima_operacao(ctx);
        let renomeado = {
            let Estagio::Pronta(sessao) = &mut aba.estagio else {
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
                    true
                }
                Err(erro) => {
                    sessao
                        .avisos
                        .push(format!("Não foi possível renomear: {erro}."));
                    false
                }
            }
        };
        let depois = ultima_operacao(ctx);
        if depois > antes {
            aba.ultima = depois;
        }
        if renomeado {
            aba.nome.set(novo.clone());
            soltar_cena(aba.cena3d);
        }
    });
    atualizar_faixa(ctx);
    if ctx.frente.get_untracked() == Some(id) {
        renderizar_frente(ctx);
    }
}

/// Exporta o projeto da aba `id` (com as alterações feitas, salvas ou não).
pub fn exportar_id(ctx: Ctx, id: u64) {
    let resultado = ctx.abertos.with_value(|abertas| {
        let aba = abertas.iter().find(|aba| aba.id == id)?;
        let Estagio::Pronta(sessao) = &aba.estagio else {
            return None;
        };
        Some((aba.base.clone(), sessao.doc.exportar(&sessao.projeto)))
    });
    match resultado {
        Some((base, Ok(bytes))) => super::exportar_arquivo(ctx, base, bytes),
        Some((_, Err(erro))) => aviso_erro(ctx, format!("Não foi possível exportar: {erro}.")),
        None => {}
    }
}

/// Aplica (ou descarta) a recuperação da aba `id` e a mostra. Se não der certo, a recuperação volta
/// para a aba, com o motivo.
pub fn resolver_recuperacao(ctx: Ctx, id: u64, recuperar: bool) {
    let mut tirada = None;
    ctx.abertos.update_value(|abertas| {
        let Some(aba) = abertas.iter_mut().find(|aba| aba.id == id) else {
            return;
        };
        if matches!(aba.estagio, Estagio::Recuperar { .. }) {
            tirada = Some(std::mem::replace(&mut aba.estagio, Estagio::Abrindo));
        }
    });
    let Some(Estagio::Recuperar {
        recuperacao,
        passos,
        ..
    }) = tirada
    else {
        return;
    };
    let recuperacao = *recuperacao;
    let antes = ultima_operacao(ctx);
    let resultado = if recuperar {
        recuperacao.aplicar()
    } else {
        recuperacao.descartar()
    };
    let depois = ultima_operacao(ctx);
    anotar_ultima(ctx, id, if depois > antes { depois } else { 0 });
    match resultado {
        Ok(pronto) => {
            // O que foi recuperado ainda não está no arquivo: fica pendente até salvar.
            let pendentes = recuperar && passos > 0;
            abrir_pronto(ctx, id, pronto, false, pendentes, Vec::new(), None);
        }
        Err(falha) => {
            let FalhaRecuperacao { recuperacao, erro } = *falha;
            definir(
                ctx,
                id,
                Estagio::Recuperar {
                    recuperacao: Box::new(recuperacao),
                    passos,
                    erro: Some(erro.to_string()),
                },
                None,
            );
        }
    }
}

/// Abre os projetos `bases`, um depois do outro, na ordem dada. O primeiro a abrir fica na frente, se
/// a frente ainda é a que estava no toque (`frente_do_toque`); se ele for recusado, a frente volta ao
/// toque e o próximo que couber toma a frente (se a pessoa não mudou de aba). Os que o teto deixa de
/// fora saem de vez. Um projeto já aberto aqui não é aberto de novo: se ele é o primeiro da lista, é
/// mostrado. Ao fim, um aviso só com as falhas e o teto (se algum).
///
/// Enquanto abre, a lista fica desligada (`ocupado`): as bases que ainda estão na fila não podem ser
/// apagadas nem abertas por outro toque, então nenhuma aba fica sem o lock da posse.
pub fn abrir_varios(ctx: Ctx, bases: Vec<String>, frente_do_toque: Option<u64>) {
    if ctx.ocupado.get_untracked() {
        return;
    }
    ctx.aviso.set(None);
    ctx.ocupado.set(true);
    spawn_local(async move {
        let mut de_fora: Vec<String> = Vec::new();
        let mut falhas: Vec<String> = Vec::new();
        let mut alguma_aberta = false;
        for base in bases {
            if let Some(id) = aberta_de_base(ctx, &base) {
                // Já aberta, ou fechada no meio da abertura (volta a abrir). Conta como a primeira e é mostrada.
                if cancelando(ctx, id) {
                    reviver(ctx, id);
                }
                if !alguma_aberta && ctx.frente.get_untracked() == frente_do_toque {
                    mostrar(ctx, id);
                }
                alguma_aberta = true;
                continue;
            }
            if !abertos::cabe(quantas_visiveis(ctx), 0, 0) {
                de_fora.push(base);
                continue;
            }
            let na_frente = !alguma_aberta && ctx.frente.get_untracked() == frente_do_toque;
            let id = abrir_aba(ctx, base.clone(), na_frente);
            match carregar(ctx, id, base.clone(), frente_do_toque).await {
                Fim::Aberta => alguma_aberta = true,
                Fim::PorMemoria => de_fora.push(base),
                Fim::Falhou(motivo) => falhas.push(format!(
                    "Não foi possível abrir “{base}”: {}.",
                    motivo.trim_end_matches('.')
                )),
                Fim::Cancelada => {}
            }
        }
        ctx.ocupado.set(false);
        let mut linhas = falhas;
        if !de_fora.is_empty() {
            linhas.push(abertos::aviso_do_teto(&de_fora));
        }
        if !linhas.is_empty() {
            ctx.aviso.set(Some(Aviso {
                erro: true,
                linhas,
                abrir: Vec::new(),
            }));
        }
    });
}

/// Abre um projeto (o "Abrir" da lista). Se ele já está aberto aqui, só traz a aba para a frente; se
/// ele estava fechando durante a abertura, a mesma abertura continua.
pub fn abrir_projeto(ctx: Ctx, base: String) {
    if ctx.ocupado.get_untracked() {
        return;
    }
    let frente = ctx.frente.get_untracked();
    if let Some(id) = aberta_de_base(ctx, &base) {
        ctx.aviso.set(None);
        if cancelando(ctx, id) {
            reviver(ctx, id);
        }
        mostrar(ctx, id);
        return;
    }
    abrir_varios(ctx, vec![base], frente);
}

/// Pede a posse, carrega o projeto e põe a aba `id` no estágio que couber (pronto ou recuperação).
/// Uma abertura que termina depois de a aba ter sido fechada devolve a posse e não mexe na tela. A
/// base só fica livre depois do `soltar`, que vai junto com a saída da aba (e, na fila do worker, antes
/// de qualquer pedido seguinte).
/// `toque` é a frente de quando a pessoa tocou (ver `abrir_varios`): se esta abertura falha ou não cabe, a
/// frente volta a ela.
async fn carregar(ctx: Ctx, id: u64, base: String, toque: Option<u64>) -> Fim {
    let Some(guarda) = ctx.guarda.get_value() else {
        remover_aba(ctx, id, Destino::Toque(toque));
        return Fim::Falhou(
            "O armazenamento deste iPad ainda está subindo. Tente de novo em instantes.".to_owned(),
        );
    };
    let posse = guarda.abrir_projeto(&base).await;
    if cancelada(ctx, id) {
        // Fechada enquanto abria: a posse que chegou agora volta para a guarda, e a lista é mostrada de novo
        // (o projeto já não está aberto aqui).
        soltar(ctx, &base);
        remover_aba(ctx, id, Destino::Vizinha);
        atualizar_lista(ctx);
        return Fim::Cancelada;
    }
    let posse = match posse {
        Ok(posse) => posse,
        Err(motivo) => {
            // A posse pode ter sido concedida antes da falha (ou o prazo venceu): soltar aqui evita deixar o
            // projeto preso.
            remover_e_soltar(ctx, id, &base, Destino::Toque(toque));
            return Fim::Falhou(motivo);
        }
    };
    let escreve = posse.escreve;
    let antes = guarda.ultima();
    let aberto = abrir_documento(guarda.clone(), &base, escreve, posse.reserva_usada);
    let depois = guarda.ultima();
    anotar_ultima(ctx, id, if depois > antes { depois } else { 0 });
    match aberto {
        Ok((AberturaLocal::Pronto(pronto), avisos)) => {
            let memoria = memoria_do(posse.tamanho_axarq, pronto.documento.recursos());
            if !couber(ctx, id, memoria) {
                remover_e_soltar(ctx, id, &base, Destino::Toque(toque));
                return Fim::PorMemoria;
            }
            abrir_pronto(ctx, id, *pronto, !escreve, false, avisos, Some(memoria));
            Fim::Aberta
        }
        Ok((AberturaLocal::Recuperacao(recuperacao), _)) if escreve => {
            let memoria = memoria_do(posse.tamanho_axarq, recuperacao.documento().recursos());
            if !couber(ctx, id, memoria) {
                remover_e_soltar(ctx, id, &base, Destino::Toque(toque));
                return Fim::PorMemoria;
            }
            let passos = recuperacao.passos();
            definir(
                ctx,
                id,
                Estagio::Recuperar {
                    recuperacao: Box::new(*recuperacao),
                    passos,
                    erro: None,
                },
                Some(memoria),
            );
            Fim::Aberta
        }
        Ok((AberturaLocal::Recuperacao(_), _)) => {
            remover_e_soltar(ctx, id, &base, Destino::Toque(toque));
            Fim::Falhou(
                "Este projeto tem alterações não salvas em outra janela deste iPad. Feche essa \
                 janela ou salve nela, e abra de novo."
                    .to_owned(),
            )
        }
        Err(erro) => {
            remover_e_soltar(ctx, id, &base, Destino::Toque(toque));
            Fim::Falhou(erro)
        }
    }
}

/// `true` se um projeto de `novo` bytes estimados cabe com as outras abas (a `id` não conta, e as que
/// fecham durante a abertura também não).
fn couber(ctx: Ctx, id: u64, novo: u64) -> bool {
    let (outros, memoria) = ctx.abertos.with_value(|abertas| {
        abertas
            .iter()
            .filter(|aba| aba.id != id && !aba.cancelando())
            .fold((0usize, 0u64), |(n, m), aba| {
                (n + 1, m.saturating_add(aba.memoria))
            })
    });
    abertos::cabe(outros, memoria, novo)
}

/// A memória estimada de um projeto (ver `crate::abertos::estimativa_de_memoria`).
fn memoria_do(tamanho_axarq: u64, recursos: &BTreeMap<String, Vec<u8>>) -> u64 {
    let bytes_recursos: u64 = recursos.values().map(|bytes| bytes.len() as u64).sum();
    abertos::estimativa_de_memoria(tamanho_axarq, bytes_recursos)
}

/// Põe o projeto aberto na aba (com os avisos da abertura) e o mostra se ela está na frente. O rascunho
/// do nome passa a ser o do projeto, e a cena 3D guardada (de outro projeto) sai.
fn abrir_pronto(
    ctx: Ctx,
    id: u64,
    pronto: Pronto<ArmazenamentoOpfs>,
    somente_leitura: bool,
    alteracoes_pendentes: bool,
    avisos_antes: Vec<String>,
    memoria: Option<u64>,
) {
    // A abertura só traz avisos antes quando usou a cópia de reserva (ver `abrir_documento`).
    let reserva = !avisos_antes.is_empty();
    let mut avisos = avisos_antes;
    avisos.extend(textos_dos_avisos(&pronto.avisos, somente_leitura, reserva));
    let nome = pronto.projeto.meta().nome.clone();
    let sessao = Sessao {
        doc: pronto.documento,
        projeto: pronto.projeto,
        avisos,
        somente_leitura,
        alteracoes_pendentes,
    };
    ctx.abertos.update_value(|abertas| {
        if let Some(aba) = abertas.iter_mut().find(|aba| aba.id == id) {
            aba.nome.set(nome);
            soltar_cena(aba.cena3d);
        }
    });
    definir(ctx, id, Estagio::Pronta(Box::new(sessao)), memoria);
}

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
