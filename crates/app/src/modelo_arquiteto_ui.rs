//! O painel "Modelo do arquiteto" (B3a-b): a lista de blocos da remessa aberta, com a busca, "Só os marcados", a
//! caixinha "É marcenaria", a recusa de marcar e as remessas do projeto quando há duas ou mais. As regras estão no
//! `editor` (`sessao::blocos_do_arquiteto`, `sessao::lista_de_blocos`); aqui se traduz cada clique numa ação
//! (`aplicar_acao`) e se espelha o que a sessão diz (`espelhar_sessao`). `ligar` e os testes chamam as mesmas duas
//! funções. As funções de texto são puras: o teste as lê sem janela.

#[cfg(test)]
use std::cell::Cell;
use std::collections::BTreeSet;
use std::rc::Rc;

use editor::blocos_do_arquiteto::{FiltroDosBlocos, LinhaDeBloco};
use editor::{Item, Sessao};
use modelo::{Id, Remessa};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use crate::acervo_tela::milhar;
use crate::arquivo_ui::Ctx;
use crate::{EncaixeUi, Estado, Janela, LinhaBlocoUi, LinhaRemessaUi, ModeloArquitetoUi};

/// O recuo da linha aparece no máximo neste número de níveis.
const LIMITE_DO_RECUO: u32 = 6;

/// A data gravada (AAAA-MM-DD) como a tela mostra: DD/MM/AAAA. O que não tem esse formato sai como está.
pub fn data_texto(data: &str) -> String {
    let partes: Vec<&str> = data.split('-').collect();
    match partes.as_slice() {
        [ano, mes, dia]
            if ano.len() == 4
                && mes.len() == 2
                && dia.len() == 2
                && partes.iter().all(|p| p.bytes().all(|b| b.is_ascii_digit())) =>
        {
            format!("{dia}/{mes}/{ano}")
        }
        _ => data.to_owned(),
    }
}

/// O "12/03/2026, de Fulano" da linha da remessa. Sem quem mandou, sem o "de"; sem nada, vazio.
pub fn detalhe_texto(data: &str, de_quem: &str) -> String {
    let data = data_texto(data);
    let de_quem = de_quem.trim();
    match (data.is_empty(), de_quem.is_empty()) {
        (false, false) => format!("{data}, de {de_quem}"),
        (false, true) => data,
        (true, false) => format!("de {de_quem}"),
        (true, true) => String::new(),
    }
}

/// O estado da remessa na linha: sem desenho, ainda não encaixado, travado ou destravado, nessa ordem.
pub fn estado_texto(tem_desenho: bool, encaixada: bool, travada: bool) -> &'static str {
    if !tem_desenho {
        "sem desenho"
    } else if !encaixada {
        "ainda não encaixado"
    } else if travada {
        "travado"
    } else {
        "destravado"
    }
}

/// As medidas do bloco em milímetros inteiros, com ponto de milhar: "2.400 × 600 × 720".
pub fn medidas_texto(medidas: [f64; 3]) -> String {
    medidas
        .map(|m| milhar(m.round().max(0.0) as u64))
        .join(" × ")
}

/// A conta dos marcados, curta para caber na linha: "Nenhum marcado", "1 marcado", "12 marcados".
pub fn conta_texto(marcados: usize) -> String {
    match marcados {
        0 => "Nenhum marcado".to_owned(),
        1 => "1 marcado".to_owned(),
        n => format!("{} marcados", milhar(n as u64)),
    }
}

/// A recusa com cara de frase: a primeira letra maiúscula e um ponto no fim. Vazio fica vazio; quem já termina em
/// ".", "!" ou "?" não ganha outro.
pub fn frase(texto: &str) -> String {
    let mut letras = texto.chars();
    let Some(primeira) = letras.next() else {
        return String::new();
    };
    let mut pronto: String = primeira.to_uppercase().collect();
    pronto.push_str(letras.as_str());
    if !pronto.ends_with(['.', '!', '?']) {
        pronto.push('.');
    }
    pronto
}

/// O texto do lugar da lista quando ela está vazia. Com busca, o nome não achado; sem busca e com "Só os
/// marcados", a frase de quem ainda não marcou. Lista com linhas, ou vazia sem filtro: vazio (nada escrito).
pub fn vazio_texto(busca: &str, so_marcados: bool, linhas: usize) -> &'static str {
    if linhas > 0 {
        ""
    } else if !busca.trim().is_empty() {
        "Nenhum bloco com esse nome."
    } else if so_marcados {
        "Nenhum bloco marcado ainda. Marque os que a marcenaria vai fazer."
    } else {
        ""
    }
}

/// O aviso de a malha da remessa estar fora da vista: o que fazer depende do modo Realista.
pub fn escondido_texto(realista: bool) -> &'static str {
    if realista {
        "No Realista o modelo do arquiteto não aparece. Troque o modo para clicar nele."
    } else {
        "O modelo do arquiteto está escondido. Ligue em Exibir para clicar nele."
    }
}

/// O que o painel guarda entre uma sincronização e outra: as setas abertas, a busca, "Só os marcados", a recusa e
/// a chave do último espelho (se a chave não mudou, a lista não é refeita).
#[derive(Default)]
pub struct EstadoDoPainel {
    abertos: BTreeSet<u32>,
    busca: String,
    so_marcados: bool,
    recusa: String,
    /// A versão do projeto quando a recusa foi escrita: se o projeto mudou depois (desfazer, refazer, outra
    /// mudança), a recusa não vale mais e o espelho a tira.
    versao_da_recusa: u64,
    /// A troca de projeto e a remessa com que o painel foi zerado por último: trocar qualquer uma zera o painel.
    trocas: u64,
    remessa: Option<Id<Remessa>>,
    chave: Option<ChaveDoEspelho>,
    /// O único modelo da lista, que recebe as linhas com `set_vec`.
    linhas: Option<Rc<VecModel<LinhaBlocoUi>>>,
    /// O escolhido que o painel viu por último (`None`: nenhum visto ainda). Um clique na lista o anota ao escolher,
    /// então só a escolha feita na 3D abre os pais e pede a rolagem.
    escolhido_visto: Option<Option<u32>>,
    /// O bloco escolhido na 3D que a lista deve mostrar na próxima montagem.
    rolar_ate: Option<u32>,
}

/// O que a lista depende: o projeto, a versão do projeto, a remessa com o escolhido, o nível e a sobe, a busca,
/// "Só os marcados" e as setas abertas.
#[derive(Clone, PartialEq)]
struct ChaveDoEspelho {
    trocas: u64,
    versao: u64,
    remessa: Id<Remessa>,
    nivel: Option<u32>,
    escolhido: Option<u32>,
    busca: String,
    so_marcados: bool,
    abertos: BTreeSet<u32>,
}

impl EstadoDoPainel {
    /// Zera as setas, a busca, "Só os marcados", a recusa e a escolha vista se o projeto ou a remessa mudou.
    fn zerar_se_trocou(&mut self, trocas: u64, remessa: Option<Id<Remessa>>) {
        if self.trocas != trocas || self.remessa != remessa {
            self.abertos.clear();
            self.busca.clear();
            self.so_marcados = false;
            self.recusa.clear();
            self.chave = None;
            self.escolhido_visto = None;
            self.rolar_ate = None;
            self.trocas = trocas;
            self.remessa = remessa;
        }
    }
}

#[cfg(test)]
thread_local! {
    /// Quantas vezes a lista foi refeita nesta thread (o teste prova que um espelho sem mudança não a refaz).
    static MONTAGENS: Cell<u32> = const { Cell::new(0) };
}

/// Conta uma montagem da lista (só no teste).
#[cfg(test)]
fn contar_montagem() {
    MONTAGENS.with(|n| n.set(n.get() + 1));
}

#[cfg(not(test))]
fn contar_montagem() {}

/// Quantas vezes a lista foi refeita nesta thread.
#[cfg(test)]
pub fn montagens_da_lista() -> u32 {
    MONTAGENS.with(|n| n.get())
}

/// A linha de bloco como a tela a lê. Numa lista plana (busca ou "Só os marcados") não há seta.
pub fn linha_da_tela(l: &LinhaDeBloco, plana: bool) -> LinhaBlocoUi {
    LinhaBlocoUi {
        bloco: l.bloco as i32,
        nome: l.nome.as_str().into(),
        medidas: medidas_texto(l.medidas).into(),
        recuo: l.recuo.min(LIMITE_DO_RECUO) as i32,
        tem_filhos: l.tem_filhos && !plana,
        aberto: l.aberto,
        marcado: l.marcado,
        marcado_dentro: l.marcado_dentro,
        bloqueado: l.bloqueado,
        escolhido: l.escolhido,
    }
}

/// As linhas de bloco da tela, na ordem da sessão (a conversão da lista inteira, sem janela).
pub fn linhas_da_tela(linhas: &[LinhaDeBloco], plana: bool) -> Vec<LinhaBlocoUi> {
    linhas.iter().map(|l| linha_da_tela(l, plana)).collect()
}

/// A posição do bloco na lista que a tela mostra (`None` se o bloco não está nela).
fn linha_do_bloco(linhas: &[LinhaBlocoUi], bloco: u32) -> Option<usize> {
    linhas.iter().position(|l| l.bloco == bloco as i32)
}

/// As remessas do projeto, na ordem da tabela (a mesma ordem que `abrir-remessa` usa).
fn lista_das_remessas(s: &Sessao, aberta: Id<Remessa>) -> Vec<LinhaRemessaUi> {
    s.projeto()
        .remessas()
        .iter()
        .map(|(id, r)| LinhaRemessaUi {
            nome: r.arquivo.nome.as_str().into(),
            detalhe: detalhe_texto(&r.data, &r.de_quem).into(),
            estado: estado_texto(r.malha.is_some(), r.encaixe.is_some(), r.travada).into(),
            escolhida: id == aberta,
        })
        .collect()
}

/// A remessa que o painel abre: a da malha selecionada; sem ela, a de data mais nova (empate: a última da tabela).
fn remessa_para_abrir(s: &Sessao) -> Option<Id<Remessa>> {
    let mut itens = s.selecao().itens();
    let malha = match (itens.next(), itens.next()) {
        (Some(Item::Decoracao(id)), None) => Some(id),
        _ => None,
    };
    if let Some((id, _)) = malha.and_then(|m| s.projeto().remessa_da_malha(m)) {
        return Some(id);
    }
    s.projeto()
        .remessas()
        .iter()
        .max_by(|a, b| a.1.data.cmp(&b.1.data))
        .map(|(id, _)| id)
}

/// Os pais do bloco entram nas setas abertas (o índice tem o pai sempre antes do filho; o limite só protege de um
/// índice torto).
fn abrir_pais(s: &Sessao, painel: &mut EstadoDoPainel, remessa: Id<Remessa>, bloco: u32) {
    let Some(indice) = s.indice_da_remessa(remessa) else {
        return;
    };
    let mut atual = indice.blocos.get(bloco as usize).and_then(|b| b.pai);
    let mut passos = 0;
    while let Some(pai) = atual {
        if passos > indice.blocos.len() {
            break;
        }
        painel.abertos.insert(pai);
        atual = indice.blocos.get(pai as usize).and_then(|b| b.pai);
        passos += 1;
    }
}

/// O que a tela pede ao painel. Cada callback da global `ModeloArquitetoUi` (e o "Ver blocos" do encaixe) vira uma
/// ação; `ligar` e os testes a passam a `aplicar_acao`.
#[derive(Clone, Debug, PartialEq)]
pub enum Acao {
    Alternar,
    VerBlocos,
    Fechar,
    AbrirRemessa(usize),
    Buscar(String),
    LimparBusca,
    AlternarSoMarcados,
    Subir,
    Seta(u32),
    Escolher(u32),
    Marcar(u32, bool),
}

/// Abre o painel na remessa para abrir. Falso, e nada muda, se o projeto não tem remessa.
fn abrir_na_sessao(s: &mut Sessao) -> bool {
    let Some(id) = remessa_para_abrir(s) else {
        return false;
    };
    s.abrir_blocos(id)
}

/// Faz a ação na sessão e no estado do painel. Devolve verdadeiro se o painel acabou de abrir (a tela leva à vista
/// 3D). Cada tecla e clique do painel passa por aqui.
pub fn aplicar_acao(s: &mut Sessao, painel: &mut EstadoDoPainel, acao: Acao) -> bool {
    match acao {
        Acao::Alternar => {
            if s.blocos_abertos().is_some() {
                s.fechar_blocos();
                false
            } else {
                abrir_na_sessao(s)
            }
        }
        Acao::VerBlocos => s.blocos_abertos().is_none() && abrir_na_sessao(s),
        Acao::Fechar => {
            s.fechar_blocos();
            false
        }
        Acao::AbrirRemessa(indice) => {
            let id = s.projeto().remessas().iter().nth(indice).map(|(id, _)| id);
            if let Some(id) = id {
                s.abrir_blocos(id);
            }
            painel.recusa.clear();
            false
        }
        Acao::Buscar(texto) => {
            painel.busca = texto;
            painel.recusa.clear();
            false
        }
        Acao::LimparBusca => {
            painel.busca.clear();
            painel.recusa.clear();
            false
        }
        Acao::AlternarSoMarcados => {
            painel.so_marcados = !painel.so_marcados;
            painel.recusa.clear();
            false
        }
        Acao::Subir => {
            s.subir_de_nivel();
            painel.recusa.clear();
            false
        }
        Acao::Seta(bloco) => {
            if !painel.abertos.remove(&bloco) {
                painel.abertos.insert(bloco);
            }
            painel.recusa.clear();
            false
        }
        Acao::Escolher(bloco) => {
            s.escolher_bloco(bloco);
            painel.recusa.clear();
            // A escolha veio da lista: o espelho não a trata como escolha da 3D.
            painel.escolhido_visto = Some(s.blocos_abertos().and_then(|a| a.escolhido));
            false
        }
        Acao::Marcar(bloco, marcar) => {
            if let Some(remessa) = s.blocos_abertos().map(|a| a.remessa) {
                painel.recusa = match s.marcar_bloco(remessa, bloco, marcar) {
                    Ok(()) => String::new(),
                    Err(erro) => frase(&erro.to_string()),
                };
                painel.versao_da_recusa = s.versao_do_projeto();
            }
            false
        }
    }
}

/// Espelha o painel na tela, a cada sincronização. A lista só é refeita quando a chave muda; a recusa some quando o
/// escolhido muda. Cada montagem anota em `linha-a-mostrar` a linha do escolhido (-1 se não há).
pub fn espelhar(app: &Janela, e: &mut Estado) {
    espelhar_sessao(
        app,
        &mut e.projeto.sessao,
        &mut e.modelo_arquiteto,
        e.trocas_de_projeto,
    );
}

/// O espelho do painel com a sessão, o estado do painel e o número de trocas de projeto. `espelhar` o chama com o
/// estado do programa; o teste o chama com uma sessão e uma janela de verdade.
pub fn espelhar_sessao(app: &Janela, s: &mut Sessao, painel: &mut EstadoDoPainel, trocas: u64) {
    let ui = app.global::<ModeloArquitetoUi>();
    app.set_tem_remessa_do_arquiteto(s.tem_remessa_do_arquiteto());
    let situacao = s.blocos_abertos();
    app.global::<EncaixeUi>()
        .set_blocos_abertos(situacao.is_some());
    ui.set_aberto(situacao.is_some());
    let Some(situacao) = situacao else {
        return;
    };
    painel.zerar_se_trocou(trocas, Some(situacao.remessa));
    let versao = s.versao_do_projeto();
    // A recusa vale só para a versão do projeto em que foi escrita: desfazer ou mudar o projeto a tira.
    if painel.versao_da_recusa != versao {
        painel.recusa.clear();
    }
    let Some(remessa) = s.projeto().remessas().obter(situacao.remessa) else {
        return;
    };
    let malhas_escondidas = s.malhas_fora_da_vista();
    let escondido = match remessa.malha {
        Some(m) if malhas_escondidas.contains(&m) => {
            escondido_texto(s.modo_vista() == vista3d::ModoVista::Realista)
        }
        _ => "",
    };
    // Um escolhido que mudou sem passar pela lista veio da 3D: os pais abrem e a lista pede a rolagem até ele.
    let veio_da_3d = painel
        .escolhido_visto
        .is_some_and(|antes| antes != situacao.escolhido);
    painel.escolhido_visto = Some(situacao.escolhido);
    if let (true, Some(bloco)) = (veio_da_3d, situacao.escolhido) {
        abrir_pais(s, painel, situacao.remessa, bloco);
        painel.rolar_ate = Some(bloco);
    }
    let plana = !painel.busca.trim().is_empty() || painel.so_marcados;
    let chave = ChaveDoEspelho {
        trocas,
        versao,
        remessa: situacao.remessa,
        nivel: situacao.nivel,
        escolhido: situacao.escolhido,
        busca: painel.busca.clone(),
        so_marcados: painel.so_marcados,
        abertos: painel.abertos.clone(),
    };
    if painel.chave.as_ref() != Some(&chave) {
        if painel
            .chave
            .as_ref()
            .is_some_and(|antiga| antiga.escolhido != chave.escolhido)
        {
            painel.recusa.clear();
        }
        if painel.linhas.is_none() {
            let modelo = Rc::new(VecModel::default());
            ui.set_linhas(ModelRc::from(modelo.clone()));
            painel.linhas = Some(modelo);
        }
        let filtro = FiltroDosBlocos {
            abertos: &painel.abertos,
            busca: &painel.busca,
            so_marcados: painel.so_marcados,
        };
        let linhas = linhas_da_tela(&s.linhas_dos_blocos(&filtro), plana);
        contar_montagem();
        // A linha do escolhido vale a cada montagem: quando o painel nasce de novo (o encaixe o tira e o põe), o Timer
        // rola até ela. O pedido de rolagem sobe só quando a escolha veio da 3D.
        let linha_do_escolhido = situacao
            .escolhido
            .and_then(|bloco| linha_do_bloco(&linhas, bloco));
        ui.set_linha_a_mostrar(linha_do_escolhido.map_or(-1, |posicao| posicao as i32));
        let rolar = painel
            .rolar_ate
            .take()
            .and_then(|bloco| linha_do_bloco(&linhas, bloco));
        if rolar.is_some() {
            ui.set_pedido_de_rolar(ui.get_pedido_de_rolar() + 1);
        }
        ui.set_vazio_texto(vazio_texto(&painel.busca, painel.so_marcados, linhas.len()).into());
        if let Some(modelo) = &painel.linhas {
            modelo.set_vec(linhas);
        }
        ui.set_remessas(ModelRc::new(VecModel::from(lista_das_remessas(
            s,
            situacao.remessa,
        ))));
        ui.set_sem_indice(s.indice_da_remessa(situacao.remessa).is_none());
        painel.chave = Some(chave);
    }
    ui.set_varias(s.projeto().remessas().iter().nth(1).is_some());
    ui.set_nome(remessa.arquivo.nome.as_str().into());
    ui.set_detalhe(detalhe_texto(&remessa.data, &remessa.de_quem).into());
    ui.set_estado(
        estado_texto(
            remessa.malha.is_some(),
            remessa.encaixe.is_some(),
            remessa.travada,
        )
        .into(),
    );
    ui.set_conta(conta_texto(remessa.blocos_da_marcenaria.len()).into());
    ui.set_pode_subir(situacao.pode_subir);
    ui.set_so_marcados(painel.so_marcados);
    if ui.get_busca().as_str() != painel.busca {
        ui.set_busca(painel.busca.as_str().into());
    }
    ui.set_recusa(painel.recusa.as_str().into());
    ui.set_escondido(escondido.into());
}

/// Faz uma ação no programa: a sessão e o painel mudam pela `aplicar_acao`, e a tela leva à vista 3D se o painel
/// abriu. Depois, o programa redesenha (o que espelha o painel).
fn fazer_no_programa(ctx: &Ctx, acao: Acao) {
    // Digitar na busca fica no campo; as outras ações devolvem o teclado à vista 3D (A3).
    let buscando = matches!(acao, Acao::Buscar(_));
    ctx.com_estado_e_janela(|app, e| {
        if aplicar_acao(&mut e.projeto.sessao, &mut e.modelo_arquiteto, acao)
            && !crate::corte_3d::vista_3d_na_tela(e)
        {
            crate::trocar_de_aba(app, e, editor::Aba::Vista3d);
        }
        crate::redesenhar(app, e);
    });
    if !buscando {
        devolver_foco(ctx);
    }
}

/// Devolve o teclado à vista 3D. Chamada depois de soltar o estado: o foco pode disparar callbacks que o leem.
pub(crate) fn devolver_foco(ctx: &Ctx) {
    if let Some(app) = ctx.app.upgrade() {
        app.invoke_focar_vista();
    }
}

/// Liga o painel: o item do menu Exibir, a lista, os botões e o "Ver blocos" do encaixe. Chamada por `encaixe_ui::ligar`.
pub fn ligar(ctx: &Ctx) {
    let Some(app) = ctx.app.upgrade() else {
        return;
    };
    let ui = app.global::<ModeloArquitetoUi>();
    {
        let ctx = ctx.clone();
        ui.on_alternar(move || fazer_no_programa(&ctx, Acao::Alternar));
    }
    {
        let ctx = ctx.clone();
        ui.on_fechar(move || fazer_no_programa(&ctx, Acao::Fechar));
    }
    {
        let ctx = ctx.clone();
        ui.on_abrir_remessa(move |indice: i32| {
            fazer_no_programa(&ctx, Acao::AbrirRemessa(indice as usize));
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_buscar(move |texto: SharedString| {
            fazer_no_programa(&ctx, Acao::Buscar(texto.to_string()));
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_limpar_busca(move || fazer_no_programa(&ctx, Acao::LimparBusca));
    }
    {
        let ctx = ctx.clone();
        ui.on_alternar_so_marcados(move || fazer_no_programa(&ctx, Acao::AlternarSoMarcados));
    }
    {
        let ctx = ctx.clone();
        ui.on_subir(move || fazer_no_programa(&ctx, Acao::Subir));
    }
    {
        let ctx = ctx.clone();
        ui.on_seta(move |bloco: i32| fazer_no_programa(&ctx, Acao::Seta(bloco as u32)));
    }
    {
        let ctx = ctx.clone();
        ui.on_escolher(move |bloco: i32| fazer_no_programa(&ctx, Acao::Escolher(bloco as u32)));
    }
    {
        let ctx = ctx.clone();
        ui.on_marcar(move |bloco: i32, marcar: bool| {
            fazer_no_programa(&ctx, Acao::Marcar(bloco as u32, marcar));
        });
    }
    {
        // Enter ou Esc na busca: o teclado volta à vista 3D (o texto da busca fica).
        let ctx = ctx.clone();
        ui.on_sair_da_busca(move || devolver_foco(&ctx));
    }
    {
        let ctx = ctx.clone();
        app.global::<EncaixeUi>()
            .on_ver_blocos(move || fazer_no_programa(&ctx, Acao::VerBlocos));
    }
}
