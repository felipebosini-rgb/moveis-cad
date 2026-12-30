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

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use arquivo::{
    AberturaLocal, Armazenamento, AvisoLocal, DocumentoLocal, FalhaRecuperacao, Pronto,
    RecuperacaoLocal,
};
use croqui::elevacao::AlvoDaFace;
use leptos::prelude::*;
use leptos::reactive::owner::LocalStorage;
use leptos::task::spawn_local;
use modelo::{Historico, Id, Nivel, Parede, PontoPlanta, Projeto, Registro};

use crate::abertos;
use crate::abrir::LIMITES_IPAD;
use crate::croqui_tela::{Camera, PosicaoDoPainel};
use crate::gesto::Vista;
use crate::guarda;
use crate::movel_na_parede::PainelDoMovelNovo;
use crate::opfs::ArmazenamentoOpfs;
use crate::orbita::Orbita;
use crate::planta;
use crate::projetos::{EXTENSAO, SUFIXO_TEMPORARIO};
use crate::resumo::Resumo;

use super::parede::MSG_CONFIRME_PRIMEIRO;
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
    /// Quantas vezes o projeto mudou nesta aba (espelha `Sessao::revisao`). A folha do croqui relê a planta
    /// quando ele muda; as outras telas só são refeitas ao sair do croqui (ver `mudar_aba`).
    pub revisao: RwSignal<u64>,
    /// A vista do croqui desta aba: sobrevive a trocar de aba.
    pub croqui: CroquiSinais,
}

/// A parede vista de frente (`VistaDaParede`), aberta sobre a folha: a face e a revisão do topo do histórico
/// quando a vista abriu (o "Desfazer" da vista não passa dali; ver `topo_do_historico`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Detalhe {
    pub alvo: AlvoDaFace,
    pub topo: Option<u64>,
    /// O aviso de medida estimada (ou de parede solta) já saiu nesta entrada. Volta a `false` ao trocar de lado.
    pub avisado: bool,
}

/// A prévia do "Móvel novo" que estava aberta quando "Salvar" na vista da parede salvou. A vista que o salvar monta
/// de novo a põe de volta (ver `VistaDaParede`), se é da mesma parede e da mesma revisão. Sai com qualquer outro
/// caminho que fecha o painel (`fechar`, `abrir_painel`, `voltar`).
#[derive(Clone, Debug, PartialEq)]
pub struct PreviaGuardada {
    pub alvo: AlvoDaFace,
    /// A revisão em que a prévia valia (a do painel).
    pub rev: u64,
    pub painel: PainelDoMovelNovo,
    pub posicao: PosicaoDoPainel,
}

/// O que o cabeçalho (do celular e do tablet) pede à vista da parede de frente (ela é quem age; ver `VistaDaParede`). O cabeçalho
/// não mexe no desfazer, no refazer nem no salvar da vista: põe o pedido, e a vista consome e faz o mesmo do botão.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum PedidoDaVista {
    Voltar,
    Desfazer,
    Refazer,
    Salvar,
    /// Uma saída do croqui com medida digitada: a vista recusa com a frase dentro do painel, e não sai (a lista das
    /// saídas está em `segura_a_saida`).
    Recusar,
    /// O "Mais" do cabeçalho do tablet: a folha do croqui ou a vista da parede abre ou fecha o painel dela.
    Mais,
}

/// Os sinais da folha do croqui de uma aba (todos `Copy`): câmera, nível, espessura, "desenhar com o dedo"
/// e o aviso da faixa sobre a folha (ver `avisar_folha` e `avisar_falha`).
#[derive(Clone, Copy)]
pub struct CroquiSinais {
    pub camera: RwSignal<Camera>,
    pub nivel: RwSignal<Option<Id<Nivel>>>,
    pub espessura: RwSignal<f64>,
    /// Altura das paredes novas (mm); `None` é a altura do nível (o padrão).
    pub altura: RwSignal<Option<f64>>,
    pub dedo: RwSignal<bool>,
    /// A pessoa ligou ou desligou "Desenhar com o dedo" à mão: a caneta não o desliga mais.
    pub dedo_manual: RwSignal<bool>,
    /// A câmera e o nível iniciais já foram escolhidos (na primeira vez que a folha aparece).
    pub iniciado: RwSignal<bool>,
    /// A informação da faixa (a recusa de um traço, um aviso do salvar que deu certo): some em 6 s.
    pub aviso: RwSignal<Option<AvisoDaFolha>>,
    /// A falha da faixa, com o "×": fica até o "×" ou até um salvar que dê certo. Pode aparecer junto com a
    /// informação (outra linha).
    pub falha: RwSignal<Option<AvisoDaFolha>>,
    /// O erro do aparelho que a folha já mostrou. A folha pode ser montada de novo (trocar de aba, salvar): o
    /// mesmo erro não volta a ser anunciado, nem por cima de um salvar que acabou de falhar.
    pub erro_do_aparelho_visto: RwSignal<Option<String>>,
    /// A parede vista de frente, se a pessoa abriu uma ("Detalhar parede"). Sobrevive a trocar de aba.
    pub detalhe: RwSignal<Option<Detalhe>>,
    /// A câmera que a pessoa deixou na vista, com a parede: a vista montada de novo (salvar, trocar de aba) a usa.
    /// Apagada no "Ajustar", ao trocar de lado e ao voltar para a planta.
    pub camera_da_parede: RwSignal<Option<(AlvoDaFace, Camera)>>,
    /// A prévia do "Móvel novo" que o "Salvar" da vista da parede deixou para a vista montada de novo (ver
    /// `PreviaGuardada`). Só existe entre o salvar e a montagem seguinte.
    pub previa_guardada: RwSignal<Option<PreviaGuardada>>,
    /// A passagem pedida ou em curso entre a planta e a parede (só desenho; ver `tela/passagem.rs`).
    pub passagem: RwSignal<Option<super::passagem::Passagem>>,
    /// A câmera de agora da vista da parede, para a passagem saber onde chegar. `None` sem vista montada e medida.
    pub camera_da_vista: RwSignal<Option<Camera>>,
    /// Há uma medida digitada no painel da folha ou da parede de frente (um campo de cota, de abertura ou de parede
    /// mexido; "–" conta). Segura o "Salvar" do cabeçalho e, no croqui, o "Desfazer" e o "Refazer" (ver `cabecalho.rs`),
    /// e as saídas do croqui (ver `segura_a_saida`). Quem a mantém é a folha (`folha.rs`) ou a vista da parede
    /// (`barra_da_parede.rs`). Com o painel recém-aberto, sem campo mexido, vale false.
    pub medida_digitada: RwSignal<bool>,
    /// O pedido do cabeçalho para a vista da parede de frente (Voltar, Desfazer, Refazer ou Salvar) e a
    /// recusa de `segura_a_saida` (Recusar). A
    /// vista o consome: põe `None` antes de agir. Só existe com a parede de frente aberta na aba do croqui.
    pub pedido_da_vista: RwSignal<Option<PedidoDaVista>>,
    /// Se o "Móvel novo" (a prévia) está aberto na vista da parede. Copiado pela vista; o cabeçalho lê para ligar o
    /// "Desfazer" (que, com a prévia, só a fecha).
    pub previa_na_vista: RwSignal<bool>,
    /// O painel "Mais" está aberto na folha ou na parede de frente: o cabeçalho do tablet lê para o `aria-expanded`.
    pub mais_aberto: RwSignal<bool>,
    /// A ferramenta Selecionar está ligada. A folha montada de novo (salvar, trocar de aba, voltar da parede de frente)
    /// a mantém: sem isto ela voltaria a Parede, e quem só queria mover a vista riscaria sem querer.
    pub selecionando: RwSignal<bool>,
}

/// Um aviso da faixa da folha. `numero` identifica o aviso: o timer de 6 s só apaga o que ainda é ele. Quem
/// guarda o aviso (`CroquiSinais::aviso` ou `CroquiSinais::falha`) diz se ele some sozinho.
#[derive(Clone, Debug, PartialEq)]
pub struct AvisoDaFolha {
    pub numero: u64,
    pub texto: String,
    /// O gesto da caneta que o aviso comenta: a faixa oferece "Era parede" enquanto a revisão for a dele.
    pub gesto: Option<GestoDesfazivel>,
}

/// O traço da caneta, com o que o croqui usou para lê-lo: o nível da folha, a tolerância e o encaixe do zoom do
/// momento. O "Era parede" cria as paredes com isto, não com o zoom de agora (mesma parede que sairia no gesto).
#[derive(Clone, Debug, PartialEq)]
pub struct TracoDoGesto {
    pub pontos: Vec<PontoPlanta>,
    pub nivel: Option<Id<Nivel>>,
    pub tolerancia: f64,
    pub encaixe: f64,
}

/// Um gesto da caneta que "Era parede" pode desfazer: a revisão do projeto depois dele (o botão só vale nela), o
/// traço (ver `TracoDoGesto`), e se o gesto deixou um passo no histórico (porta, janela ou apagar; a recusa não
/// deixa, e o "Era parede" só cria as paredes). `apagou`: o gesto foi apagar, e a faixa diz que nada foi apagado
/// quando nenhuma parede nasce.
#[derive(Clone, Debug, PartialEq)]
pub struct GestoDesfazivel {
    pub rev: u64,
    pub traco: TracoDoGesto,
    pub passo: bool,
    pub apagou: bool,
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
    /// Desfazer e refazer do croqui e das outras edições desta sessão (não é gravado no `.axarq`).
    pub historico: Historico,
    /// As paredes que o croqui criou nesta sessão: só elas podem trocar de lado (ver `criar_paredes`).
    pub do_croqui: BTreeSet<Id<Parede>>,
    /// Contador de mudanças do projeto nesta sessão.
    pub revisao: u64,
}

/// Limites do histórico de cada projeto aberto (ver `Historico::com_limites`).
const PASSOS_DO_HISTORICO: usize = 200;
const BYTES_DO_HISTORICO: usize = 16 * 1024 * 1024;
/// Tempo (ms) que um aviso da folha do croqui fica na faixa.
const AVISO_DA_FOLHA_MS: i32 = 6_000;
/// A recusa de quem só pode ler (a outra janela tem a posse).
pub const SO_LEITURA: &str = "Aberto em outra janela deste aparelho: só leitura.";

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
pub fn quantas_visiveis(ctx: Ctx) -> usize {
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
            revisao: sessao.revisao,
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
/// Os campos são listados todos pelo nome (sem `..`): um campo novo de `Aberta` sem destino aqui não compila.
fn descartar_aba(aba: Aberta) {
    let Aberta {
        id: _,
        base: _,
        estagio: _,
        memoria: _,
        ultima: _,
        aba: sinal_da_aba,
        vista,
        orbita,
        nome,
        cena3d,
        revisao,
        croqui,
    } = aba;
    soltar_cena(cena3d);
    let CroquiSinais {
        camera,
        nivel,
        espessura,
        altura,
        dedo,
        dedo_manual,
        iniciado,
        aviso,
        falha,
        erro_do_aparelho_visto,
        detalhe,
        camera_da_parede,
        previa_guardada,
        passagem,
        camera_da_vista,
        medida_digitada,
        pedido_da_vista,
        previa_na_vista,
        mais_aberto,
        selecionando,
    } = croqui;
    depois_de_desmontar(move || {
        sinal_da_aba.dispose();
        vista.dispose();
        orbita.dispose();
        nome.dispose();
        cena3d.dispose();
        revisao.dispose();
        camera.dispose();
        nivel.dispose();
        espessura.dispose();
        altura.dispose();
        dedo.dispose();
        dedo_manual.dispose();
        iniciado.dispose();
        aviso.dispose();
        falha.dispose();
        erro_do_aparelho_visto.dispose();
        detalhe.dispose();
        camera_da_parede.dispose();
        previa_guardada.dispose();
        passagem.dispose();
        camera_da_vista.dispose();
        medida_digitada.dispose();
        pedido_da_vista.dispose();
        previa_na_vista.dispose();
        mais_aberto.dispose();
        selecionando.dispose();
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
fn abrir_aba(ctx: Ctx, base: String, na_frente: bool, aba_inicial: Aba) -> u64 {
    let id = novo_id(ctx);
    // Fora do wasm `Cena3d` é `()` (não há vista 3D): o clippy nativo acusaria `unit_arg`.
    #[allow(clippy::unit_arg)]
    let cena3d = StoredValue::new_local(Cena3d::default());
    // "Desenhar com o dedo" começa ligado enquanto o aparelho não viu caneta (ver `caneta_chegou`).
    let dedo = !ctx.caneta_vista.get_untracked();
    let aba = Aberta {
        id,
        base,
        estagio: Estagio::Abrindo,
        memoria: 0,
        ultima: 0,
        aba: RwSignal::new(aba_inicial),
        vista: RwSignal::new(Vista::AJUSTADA),
        orbita: RwSignal::new(Orbita::INICIAL),
        nome: RwSignal::new(String::new()),
        cena3d,
        revisao: RwSignal::new(0),
        croqui: CroquiSinais {
            camera: RwSignal::new(Camera {
                centro: modelo::PontoPlanta { x: 0.0, y: 0.0 },
                px_por_mm: 0.1,
            }),
            nivel: RwSignal::new(None),
            espessura: RwSignal::new(150.0),
            altura: RwSignal::new(None),
            dedo: RwSignal::new(dedo),
            dedo_manual: RwSignal::new(false),
            iniciado: RwSignal::new(false),
            aviso: RwSignal::new(None),
            falha: RwSignal::new(None),
            erro_do_aparelho_visto: RwSignal::new(None),
            detalhe: RwSignal::new(None),
            camera_da_parede: RwSignal::new(None),
            previa_guardada: RwSignal::new(None),
            passagem: RwSignal::new(None),
            camera_da_vista: RwSignal::new(None),
            medida_digitada: RwSignal::new(false),
            pedido_da_vista: RwSignal::new(None),
            previa_na_vista: RwSignal::new(false),
            mais_aberto: RwSignal::new(false),
            selecionando: RwSignal::new(false),
        },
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
    // O aviso da folha: a falha de salvar fica até o próximo salvar que dê certo; o que o salvar disse
    // (quando deu certo) some em 6 s.
    let mut aviso_da_folha: Option<(bool, String)> = None;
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
                // Sem proteção de alterações é falha mesmo com o salvar dado como feito: fica na folha.
                let sem_protecao = avisos
                    .iter()
                    .any(|aviso| matches!(aviso, AvisoLocal::SemProtecao { .. }));
                sessao.avisos = textos_dos_avisos(&avisos, false, false);
                if !sessao.avisos.is_empty() {
                    aviso_da_folha = Some((sem_protecao, sessao.avisos.join(" ")));
                }
            }
            Err(erro) => {
                let texto = format!("Não foi possível salvar: {erro}.");
                sessao.avisos = vec![texto.clone()];
                aviso_da_folha = Some((true, texto.clone()));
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
        limpar_falha_da_folha(ctx, id);
    }
    match aviso_da_folha {
        Some((true, texto)) => avisar_falha(ctx, id, texto),
        Some((false, texto)) => avisar_folha(ctx, id, texto),
        None => {}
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
/// projeto mudou). Devolve `true` se renomeou. A falha, e o nome que não ficou protegido, vão para a faixa
/// da folha (`avisar_falha`), como o salvar.
pub fn renomear_e_dizer(ctx: Ctx, id: u64, novo: String) -> bool {
    let novo = novo.trim().to_owned();
    let mut renomeou = false;
    let mut falha: Option<String> = None;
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
                        let texto = format!("Nome alterado, mas ainda não protegido: {erro}.");
                        sessao.avisos.push(texto.clone());
                        falha = Some(texto);
                    }
                    true
                }
                Err(erro) => {
                    let texto = format!("Não foi possível renomear: {erro}.");
                    sessao.avisos.push(texto.clone());
                    falha = Some(texto);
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
            renomeou = true;
        }
    });
    atualizar_faixa(ctx);
    if ctx.frente.get_untracked() == Some(id) {
        renderizar_frente(ctx);
    }
    if let Some(texto) = falha {
        avisar_falha(ctx, id, texto);
    }
    renomeou
}

/// Renomeia e não diz se deu certo: a aba Planta (`tela.rs`) não usa o resultado. Ver `renomear_e_dizer`.
pub fn renomear(ctx: Ctx, id: u64, novo: String) {
    renomear_e_dizer(ctx, id, novo);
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
            ajustar_nivel_da_folha(ctx, id);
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
    abrir_varios_em(ctx, bases, frente_do_toque, Aba::Planta);
}

/// Como `abrir_varios`, mas cada projeto que abre começa na aba `aba_inicial` (o projeto novo começa no croqui).
pub fn abrir_varios_em(
    ctx: Ctx,
    bases: Vec<String>,
    frente_do_toque: Option<u64>,
    aba_inicial: Aba,
) {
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
            let id = abrir_aba(ctx, base.clone(), na_frente, aba_inicial);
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
            "O armazenamento deste aparelho ainda está subindo. Tente de novo em instantes."
                .to_owned(),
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
                "Este projeto tem alterações não salvas em outra janela deste aparelho. Feche essa \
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
        historico: Historico::com_limites(PASSOS_DO_HISTORICO, BYTES_DO_HISTORICO),
        do_croqui: BTreeSet::new(),
        revisao: 0,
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

// ---------------------------------------------------------------------------------------------------------
// Croqui (T1, PR 5a): toda edição do projeto passa por `editar`, `desfazer` e `refazer`, que registram no
// histórico da sessão e no diário. A folha do croqui lê o projeto com `ler`. Nada disso refaz a tela: a
// folha não pode ser desmontada no meio do desenho. Quem mostra o projeto de novo é `mudar_aba` (ao sair
// do croqui) e o salvar.
// ---------------------------------------------------------------------------------------------------------

/// Os sinais do croqui da aba `id`, se ela está aberta.
pub fn sinais_do_croqui(ctx: Ctx, id: u64) -> Option<CroquiSinais> {
    ctx.abertos.with_value(|abertas| {
        abertas
            .iter()
            .find(|aba| aba.id == id)
            .map(|aba| aba.croqui)
    })
}

/// Os sinais de `revisao` da aba `id` (a folha relê a planta quando mudam).
pub fn revisao_da_aba(ctx: Ctx, id: u64) -> Option<RwSignal<u64>> {
    ctx.abertos.with_value(|abertas| {
        abertas
            .iter()
            .find(|aba| aba.id == id)
            .map(|aba| aba.revisao)
    })
}

/// Lê o projeto da aba `id` (e as paredes do croqui dela) sem mudar nada. `None` se a aba não está pronta.
pub fn ler<T>(
    ctx: Ctx,
    id: u64,
    f: impl FnOnce(&Projeto, &BTreeSet<Id<Parede>>) -> T,
) -> Option<T> {
    ctx.abertos.with_value(|abertas| {
        let aba = abertas.iter().find(|aba| aba.id == id)?;
        let Estagio::Pronta(sessao) = &aba.estagio else {
            return None;
        };
        Some(f(&sessao.projeto, &sessao.do_croqui))
    })
}

/// Se a aba `id` é só leitura (outra janela tem a posse).
pub fn somente_leitura(ctx: Ctx, id: u64) -> bool {
    ctx.abertos.with_value(|abertas| {
        abertas
            .iter()
            .find(|aba| aba.id == id)
            .is_some_and(Aberta::so_leitura)
    })
}

/// Se a aba `id` tem alteração não salva (o botão "Salvar alterações").
pub fn alteracoes_pendentes(ctx: Ctx, id: u64) -> bool {
    ctx.abertos.with_value(|abertas| {
        abertas
            .iter()
            .find(|aba| aba.id == id)
            .is_some_and(Aberta::alteracao_nao_salva)
    })
}

/// O número de revisão do projeto da aba `id`, como a sessão o tem.
fn revisao_da_sessao(ctx: Ctx, id: u64) -> Option<u64> {
    ctx.abertos.with_value(|abertas| {
        let aba = abertas.iter().find(|aba| aba.id == id)?;
        match &aba.estagio {
            Estagio::Pronta(sessao) => Some(sessao.revisao),
            _ => None,
        }
    })
}

/// O nome do passo que "Desfazer" desfaria (`None` se não há).
pub fn nome_do_desfazer(ctx: Ctx, id: u64) -> Option<String> {
    com_historico(ctx, id, |h| h.proximo_desfazer().map(str::to_owned)).flatten()
}

/// O nome do passo que "Refazer" refaria (`None` se não há).
pub fn nome_do_refazer(ctx: Ctx, id: u64) -> Option<String> {
    com_historico(ctx, id, |h| h.proximo_refazer().map(str::to_owned)).flatten()
}

/// O passo do topo do histórico da aba `id` (`None` se não há passo). A vista da parede guarda o do momento em
/// que abriu: o "Desfazer" dela não passa daí.
pub fn topo_do_historico(ctx: Ctx, id: u64) -> Option<u64> {
    com_historico(ctx, id, |h| h.id_do_topo()).flatten()
}

fn com_historico<T>(ctx: Ctx, id: u64, f: impl FnOnce(&Historico) -> T) -> Option<T> {
    ctx.abertos.with_value(|abertas| {
        let aba = abertas.iter().find(|aba| aba.id == id)?;
        match &aba.estagio {
            Estagio::Pronta(sessao) => Some(f(&sessao.historico)),
            _ => None,
        }
    })
}

/// Mostra um aviso de informação na faixa da folha por seis segundos (ou até o próximo aviso). Cada aviso
/// tem um número, e o timer só apaga o aviso que ainda é o mesmo. Uma falha que está na faixa não é trocada:
/// ela fica na sua própria linha (`CroquiSinais::falha`), e a informação aparece abaixo dela.
pub fn avisar_folha(ctx: Ctx, id: u64, texto: String) {
    mostrar_aviso(ctx, id, texto, None);
}

/// Uma saída do croqui com medida digitada na frente (Planta, 3D, Projetos, o nome de um projeto, o "×" e o "Salvar e
/// fechar" do projeto da frente, "Abrir…", o "Abrir" do aviso ou "Mais"): devolve `true` e a saída não acontece. Com a
/// parede de frente aberta, a vista recusa dentro do painel (`PedidoDaVista::Recusar`); na folha, a frase vai para a
/// faixa. Quem chama consulta isto no próprio toque, antes de agir (nunca dentro de `mudar_aba`, `trocar_para`,
/// `ir_para_lista` ou `pedir_fechar`).
pub(super) fn segura_a_saida(ctx: Ctx) -> bool {
    let Some(id) = ctx.frente.get_untracked() else {
        return false;
    };
    let Some(s) = sinais_do_croqui(ctx, id) else {
        return false;
    };
    if !s.medida_digitada.get_untracked() {
        return false;
    }
    if s.detalhe.with_untracked(Option::is_some) {
        s.pedido_da_vista.set(Some(PedidoDaVista::Recusar));
    } else {
        avisar_folha(ctx, id, MSG_CONFIRME_PRIMEIRO.to_owned());
    }
    true
}

/// Como `avisar_folha`, e com o gesto que o aviso comenta (ver `GestoDesfazivel`).
pub fn avisar_gesto(ctx: Ctx, id: u64, texto: String, gesto: GestoDesfazivel) {
    mostrar_aviso(ctx, id, texto, Some(gesto));
}

fn mostrar_aviso(ctx: Ctx, id: u64, texto: String, gesto: Option<GestoDesfazivel>) {
    let Some(sinais) = sinais_do_croqui(ctx, id) else {
        return;
    };
    let numero = novo_id(ctx);
    sinais.aviso.set(Some(AvisoDaFolha {
        numero,
        texto,
        gesto,
    }));
    depois_de_ms(AVISO_DA_FOLHA_MS, move || {
        let ainda_o_mesmo = sinais
            .aviso
            .try_with_untracked(|atual| matches!(atual, Some(aviso) if aviso.numero == numero))
            .unwrap_or(false);
        if ainda_o_mesmo {
            let _ = sinais.aviso.try_set(None);
        }
    });
}

/// Mostra uma falha na faixa da folha. A falha não some sozinha: fica até o "×" (`fechar_aviso_da_folha`) ou
/// até um salvar que dê certo (`limpar_falha_da_folha`). Falar explicitamente de uma falha (salvar, proteger)
/// sempre a mostra, mesmo a que a pessoa fechou antes.
pub fn avisar_falha(ctx: Ctx, id: u64, texto: String) {
    let Some(sinais) = sinais_do_croqui(ctx, id) else {
        return;
    };
    let numero = novo_id(ctx);
    sinais.falha.set(Some(AvisoDaFolha {
        numero,
        texto,
        gesto: None,
    }));
}

/// O aparelho parou de guardar (a fila não anda mais). Aparece uma vez como falha: a folha pode ser montada de
/// novo, e o mesmo erro não volta por cima do que estiver na faixa.
pub fn avisar_parada_do_aparelho(ctx: Ctx, id: u64, erro: String) {
    let Some(sinais) = sinais_do_croqui(ctx, id) else {
        return;
    };
    let ja_mostrado = sinais
        .erro_do_aparelho_visto
        .try_with_untracked(|visto| visto.as_deref() == Some(erro.as_str()))
        .unwrap_or(false);
    if ja_mostrado {
        return;
    }
    sinais.erro_do_aparelho_visto.set(Some(erro.clone()));
    avisar_falha(ctx, id, erro);
}

/// Fecha a falha pelo "×" da faixa. O erro do aparelho que ela mostrava não volta sozinho (ver
/// `avisar_parada_do_aparelho`).
pub fn fechar_aviso_da_folha(ctx: Ctx, id: u64) {
    let Some(sinais) = sinais_do_croqui(ctx, id) else {
        return;
    };
    let _ = sinais.falha.try_set(None);
}

/// Um salvar que deu certo tira a falha da folha (e esquece a que a pessoa fechou).
pub fn limpar_falha_da_folha(ctx: Ctx, id: u64) {
    let Some(sinais) = sinais_do_croqui(ctx, id) else {
        return;
    };
    if sinais
        .falha
        .try_with_untracked(Option::is_some)
        .unwrap_or(false)
    {
        sinais.falha.set(None);
    }
}

/// Roda `tarefa` daqui a `ms` milissegundos (só no navegador; nos testes do Linux não há relógio de página).
#[cfg(target_arch = "wasm32")]
fn depois_de_ms(ms: i32, tarefa: impl FnOnce() + 'static) {
    let Some(janela) = web_sys::window() else {
        return;
    };
    let tarefa = wasm_bindgen::closure::Closure::once_into_js(tarefa);
    let _ = janela.set_timeout_with_callback_and_timeout_and_arguments_0(
        wasm_bindgen::JsCast::unchecked_ref(&tarefa),
        ms,
    );
}

#[cfg(not(target_arch = "wasm32"))]
fn depois_de_ms(_ms: i32, _tarefa: impl FnOnce() + 'static) {}

/// O aparelho viu uma caneta: a partir daí "Desenhar com o dedo" só liga e desliga à mão. Desliga nas abas
/// que a pessoa não ligou à mão.
pub fn caneta_chegou(ctx: Ctx) {
    if ctx.caneta_vista.get_untracked() {
        return;
    }
    ctx.caneta_vista.set(true);
    ctx.abertos.with_value(|abertas| {
        for aba in abertas
            .iter()
            .filter(|aba| !aba.croqui.dedo_manual.get_untracked())
        {
            aba.croqui.dedo.set(false);
        }
    });
}

/// Troca a aba do projeto `id` (Croqui, Planta ou 3D). Sair do croqui com o projeto mudado mostra o projeto
/// novo na planta e no 3D: a tela da aba é refeita só nesse caso (se a revisão não mudou, nada é recalculado).
pub fn mudar_aba(ctx: Ctx, id: u64, nova: Aba) {
    let antiga = ctx.abertos.with_value(|abertas| {
        abertas
            .iter()
            .find(|aba| aba.id == id)
            .map(|aba| aba.aba.get_untracked())
    });
    // A tela nova (Planta ou 3D) só monta depois que a frente já mostra o projeto mudado: refazer antes de
    // trocar a aba evita que a 3D monte com a cena velha e só depois se corrija.
    if antiga == Some(Aba::Croqui) && nova != Aba::Croqui && ctx.frente.get_untracked() == Some(id)
    {
        let mostrada = ctx.estado.with_untracked(|estado| match estado {
            Estado::Aberto(visto) => Some(visto.revisao),
            _ => None,
        });
        if mostrada != revisao_da_sessao(ctx, id) {
            renderizar_frente(ctx);
        }
    }
    ctx.abertos.with_value(|abertas| {
        if let Some(aba) = abertas.iter().find(|aba| aba.id == id) {
            aba.aba.set(nova);
        }
    });
    // Trocar de aba fecha o "Mais" dessa aba (ele é do tablet, e a Planta e o 3D não o trazem aberto).
    if let Some(s) = sinais_do_croqui(ctx, id).filter(|_| antiga != Some(nova)) {
        s.mais_aberto.set(false);
    }
}

/// Aplica uma edição do projeto da aba `id` e a registra (histórico e diário). `f` recebe o projeto e as
/// paredes do croqui, e devolve o resultado e o registro. Recusa (`Err`) não muda nada. Registro vazio não
/// conta. Se o diário não consegue guardar, a edição fica aplicada e o aviso diz que ainda não está protegida.
/// Não refaz a tela.
pub fn editar<T>(
    ctx: Ctx,
    id: u64,
    f: impl FnOnce(&mut Projeto, &mut BTreeSet<Id<Parede>>) -> Result<(T, Registro), String>,
) -> Result<T, String> {
    let antes = ultima_operacao(ctx);
    let mut resultado: Result<T, String> = Err("Este projeto ainda está abrindo.".to_owned());
    let mut nova_revisao = None;
    let mut cena = None;
    let mut falha_de_protecao: Option<String> = None;
    ctx.abertos.update_value(|abertas| {
        let Some(aba) = abertas.iter_mut().find(|aba| aba.id == id) else {
            return;
        };
        cena = Some(aba.cena3d);
        {
            let Estagio::Pronta(sessao) = &mut aba.estagio else {
                return;
            };
            if sessao.somente_leitura {
                resultado = Err(SO_LEITURA.to_owned());
                return;
            }
            let Sessao {
                doc,
                projeto,
                avisos,
                alteracoes_pendentes,
                historico,
                do_croqui,
                revisao,
                ..
            } = &mut **sessao;
            match f(projeto, do_croqui) {
                Err(motivo) => resultado = Err(motivo),
                Ok((valor, registro)) => {
                    resultado = Ok(valor);
                    if !registro.e_vazio() {
                        historico.registrar(registro.clone());
                        *alteracoes_pendentes = true;
                        *revisao += 1;
                        nova_revisao = Some(*revisao);
                        if let Err(erro) = doc.registrar(&registro) {
                            let texto =
                                format!("Alteração feita, mas ainda não protegido: {erro}.");
                            *avisos = vec![texto.clone()];
                            falha_de_protecao = Some(texto);
                        }
                    }
                }
            }
        }
        let depois = ultima_operacao(ctx);
        if depois > antes {
            aba.ultima = depois;
        }
    });
    if let Some(revisao) = nova_revisao {
        if let Some(sinal) = revisao_da_aba(ctx, id) {
            sinal.set(revisao);
        }
        if let Some(cena) = cena {
            soltar_cena(cena);
        }
    }
    if let Some(texto) = falha_de_protecao {
        avisar_falha(ctx, id, texto);
    }
    atualizar_faixa(ctx);
    resultado
}

/// Desfaz (`desfazer = true`) ou refaz o último passo da aba `id`. O registro aplicado vai ao diário.
fn passo_do_historico(ctx: Ctx, id: u64, desfazer: bool) {
    let antes = ultima_operacao(ctx);
    let mut recusa = None;
    let mut nova_revisao = None;
    let mut cena = None;
    let mut falha_de_protecao: Option<String> = None;
    ctx.abertos.update_value(|abertas| {
        let Some(aba) = abertas.iter_mut().find(|aba| aba.id == id) else {
            return;
        };
        cena = Some(aba.cena3d);
        {
            let Estagio::Pronta(sessao) = &mut aba.estagio else {
                return;
            };
            if sessao.somente_leitura {
                recusa = Some(SO_LEITURA.to_owned());
                return;
            }
            let Sessao {
                doc,
                projeto,
                avisos,
                alteracoes_pendentes,
                historico,
                revisao,
                ..
            } = &mut **sessao;
            let feito = if desfazer {
                historico.desfazer(projeto)
            } else {
                historico.refazer(projeto)
            };
            match feito {
                Err(erro) => {
                    let acao = if desfazer { "desfazer" } else { "refazer" };
                    recusa = Some(format!("Não foi possível {acao}: {erro}."));
                }
                Ok(None) => {}
                Ok(Some(registro)) => {
                    *alteracoes_pendentes = true;
                    *revisao += 1;
                    nova_revisao = Some(*revisao);
                    if let Err(erro) = doc.registrar(&registro) {
                        let texto = format!("Alteração feita, mas ainda não protegido: {erro}.");
                        *avisos = vec![texto.clone()];
                        falha_de_protecao = Some(texto);
                    }
                }
            }
        }
        let depois = ultima_operacao(ctx);
        if depois > antes {
            aba.ultima = depois;
        }
    });
    if let Some(revisao) = nova_revisao {
        if let Some(sinal) = revisao_da_aba(ctx, id) {
            sinal.set(revisao);
        }
        if let Some(cena) = cena {
            soltar_cena(cena);
        }
        ajustar_nivel_da_folha(ctx, id);
    }
    if let Some(texto) = falha_de_protecao {
        avisar_falha(ctx, id, texto);
    }
    if let Some(texto) = recusa {
        avisar_folha(ctx, id, texto);
    }
    atualizar_faixa(ctx);
}

/// Depois de uma mudança que pode tirar ou trazer níveis (desfazer, refazer, recuperação), a folha passa a um
/// nível que existe (ver `croqui_tela::nivel_depois_do_passo`). A câmera não se mexe.
fn ajustar_nivel_da_folha(ctx: Ctx, id: u64) {
    let Some(sinais) = sinais_do_croqui(ctx, id) else {
        return;
    };
    let atual = sinais.nivel.get_untracked();
    if let Some(novo) = ler(ctx, id, |projeto, _| {
        crate::croqui_tela::nivel_depois_do_passo(projeto, atual)
    }) && novo != atual
    {
        sinais.nivel.set(novo);
    }
}

/// "Desfazer" do croqui (e de qualquer edição desta sessão).
pub fn desfazer(ctx: Ctx, id: u64) {
    passo_do_historico(ctx, id, true);
}

/// "Refazer" do croqui.
pub fn refazer(ctx: Ctx, id: u64) {
    passo_do_historico(ctx, id, false);
}

/// Preenche a folha com a câmera e o nível iniciais, na primeira vez que ela aparece. Com paredes, o nível
/// é o primeiro com paredes; a câmera enquadra as paredes dele.
pub fn iniciar_croqui(ctx: Ctx, id: u64, tela: crate::croqui_tela::Tela) {
    let Some(sinais) = sinais_do_croqui(ctx, id) else {
        return;
    };
    if sinais.iniciado.get_untracked() {
        return;
    }
    let alto = crate::croqui_tela::alto_do_contador(ctx.celular.get_untracked(), tela);
    let Some((nivel, camera)) = ler(ctx, id, |projeto, _| {
        let nivel = crate::croqui_tela::nivel_inicial(projeto);
        let caixa = crate::croqui_tela::caixa_do_nivel(projeto, nivel);
        (nivel, Camera::enquadrar_abaixo(caixa, tela, alto))
    }) else {
        return;
    };
    sinais.nivel.set(nivel);
    sinais.camera.set(camera);
    sinais.iniciado.set(true);
}
