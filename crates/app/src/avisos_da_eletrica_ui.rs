//! Os avisos da elétrica na planta (E6d): a conta do botão "Avisos (N)" e da lista, com cache pela versão
//! do projeto e pelo nível em exibição, o texto de cada linha e o toque num aviso ([`ir_ao_aviso_em`]).
//! A conta dos avisos é do `editor` (`avisos_da_eletrica`); aqui fica a tela. As ações recebem a
//! `Sessao` e não o `Estado` do `main.rs`, para o teste chamá-las.

use std::cell::RefCell;
use std::rc::Rc;

use editor::{AvisoDaEletrica, InstalacoesNaPlanta, Item, Sessao, avisos_da_eletrica};
use modelo::{ApoioDoPonto, EstadoDoEletroduto, FamiliaDoPonto, Id, Nivel, Projeto, TipoDePonto};
use slint::{ComponentHandle, ModelRc, VecModel};

use crate::eletrodutos_ui::{self, nivel_e_familia};
use crate::planta_ui::EstadoDaPlanta;
use crate::{AvisosDaEletricaUi, Janela, LinhaAvisoUi};

/// Uma linha da lista: o texto do aviso, a linha menor com o lugar (se houver) e se tocar leva a algum
/// item (ponto ou eletroduto).
#[derive(Clone, Debug, PartialEq)]
pub struct LinhaDoAviso {
    pub texto: String,
    pub onde: Option<String>,
    pub tocavel: bool,
}

/// O nível dos avisos: `None` quando a planta não está gerada (sem nível, sem avisos); `Some(n)` com o
/// nível em exibição (`n` é `None` quando o projeto não tem nível).
type ChaveDoNivel = Option<Option<Id<Nivel>>>;

/// Os avisos do nível em exibição, guardados com a versão do projeto que os fez: só se refazem quando a
/// versão ou o nível mudam. A lista e o botão "Avisos (N)" usam o mesmo cache.
#[derive(Default)]
pub struct CacheDosAvisos {
    chave: Option<(u64, u64, ChaveDoNivel)>,
    valor: Vec<AvisoDaEletrica>,
    /// Quantas vezes a conta foi refeita (só nos testes, para provar o cache).
    #[cfg(test)]
    recalculos: usize,
}

impl CacheDosAvisos {
    /// Os avisos do nível em exibição (todas as famílias).
    pub fn avisos(&mut self, sessao: &Sessao) -> &[AvisoDaEletrica] {
        let nivel: ChaveDoNivel = nivel_e_familia(sessao).map(|(n, _)| n);
        // A identidade da sessão entra na chave: a versão começa em 0 em toda sessão.
        let chave = (sessao.identidade(), sessao.versao_do_projeto(), nivel);
        if self.chave != Some(chave) {
            self.valor = match nivel {
                Some(n) => avisos_da_eletrica(sessao.projeto(), n),
                None => Vec::new(),
            };
            self.chave = Some(chave);
            #[cfg(test)]
            {
                self.recalculos += 1;
            }
        }
        &self.valor
    }

    /// O N do botão "Avisos (N)".
    pub fn contagem(&mut self, sessao: &Sessao) -> usize {
        self.avisos(sessao).len()
    }

    /// Quantas vezes a conta foi refeita desde a criação do cache (só nos testes).
    #[cfg(test)]
    pub fn recalculos(&self) -> usize {
        self.recalculos
    }
}

/// As linhas da lista, na ordem dos avisos.
pub fn linhas(projeto: &Projeto, avisos: &[AvisoDaEletrica]) -> Vec<LinhaDoAviso> {
    avisos
        .iter()
        .map(|a| LinhaDoAviso {
            texto: a.texto.clone(),
            onde: onde_e(projeto, a),
            tocavel: a.ponto.is_some() || a.eletroduto.is_some(),
        })
        .collect()
}

/// A linha menor: "<tipo>, <cômodo>" para ponto de piso ou forro, "<tipo>" para ponto de parede, e
/// "<tipo a> a <tipo b>" para eletroduto. "Nível sem quadro" não tem linha menor.
fn onde_e(projeto: &Projeto, a: &AvisoDaEletrica) -> Option<String> {
    if let Some(ponto) = a.ponto.and_then(|id| projeto.pontos().obter(id)) {
        let tipo = ponto.tipo.nome();
        return Some(match ponto.apoio {
            ApoioDoPonto::Piso { comodo, .. } | ApoioDoPonto::Forro { comodo, .. } => {
                match projeto.comodos().obter(comodo) {
                    Some(c) if !c.nome.is_empty() => format!("{tipo}, {}", c.nome),
                    _ => tipo.to_owned(),
                }
            }
            ApoioDoPonto::Parede { .. } => tipo.to_owned(),
        });
    }
    let eletroduto = projeto.eletrodutos().obter(a.eletroduto?)?;
    let pa = projeto.pontos().obter(eletroduto.a)?;
    let pb = projeto.pontos().obter(eletroduto.b)?;
    Some(format!("{} a {}", pa.tipo.nome(), pb.tipo.nome()))
}

/// O seletor que mostra um ponto desse tipo: Luz -> Luz; Força -> Força; Dados -> Dados e TV com a folha
/// própria, senão Força; quadro -> Luz (o quadro é das três famílias, e Luz é a primeira).
fn seletor_do_tipo(tipo: TipoDePonto, folha: bool) -> InstalacoesNaPlanta {
    match tipo.familia() {
        FamiliaDoPonto::Luz | FamiliaDoPonto::Quadro => InstalacoesNaPlanta::Luz,
        FamiliaDoPonto::Forca => InstalacoesNaPlanta::Forca,
        FamiliaDoPonto::Dados if folha => InstalacoesNaPlanta::DadosETv,
        FamiliaDoPonto::Dados => InstalacoesNaPlanta::Forca,
        FamiliaDoPonto::Hidraulica => InstalacoesNaPlanta::Hidraulica,
    }
}

/// O seletor que o toque pede para mostrar o item, ou `None` se o seletor em exibição já o mostra.
/// Eletroduto: a família da ponta que não é quadro (entre dois quadros, Luz).
fn seletor_para(sessao: &Sessao, item: Item) -> Option<InstalacoesNaPlanta> {
    let projeto = sessao.projeto();
    let folha = projeto.meta().dados_e_tv_em_folha_propria;
    let conteudo = sessao.planta().instalacoes(projeto).conteudo();
    let mostra = |tipo: TipoDePonto| conteudo.is_none_or(|c| c.mostra_ponto(tipo, folha));
    match item {
        Item::Ponto(id) => {
            let tipo = projeto.pontos().obter(id)?.tipo;
            if mostra(tipo) {
                None
            } else {
                Some(seletor_do_tipo(tipo, folha))
            }
        }
        Item::Eletroduto(id) => {
            let e = projeto.eletrodutos().obter(id)?;
            let pa = projeto.pontos().obter(e.a)?;
            let pb = projeto.pontos().obter(e.b)?;
            // Eletroduto só aparece com um seletor de conteúdo (fora de "Só símbolos").
            if conteudo.is_some() && mostra(pa.tipo) && mostra(pb.tipo) {
                return None;
            }
            let ponta = [pa, pb]
                .into_iter()
                .find(|p| p.tipo.familia() != FamiliaDoPonto::Quadro);
            Some(ponta.map_or(InstalacoesNaPlanta::Luz, |p| seletor_do_tipo(p.tipo, folha)))
        }
        _ => None,
    }
}

/// O toque numa linha da lista: leva ao ponto ou ao eletroduto do aviso. Troca o seletor se ele não
/// mostra o item, seleciona só esse item e o põe na vista (`mostrar_item` só desloca se estiver fora).
/// Sem ponto nem eletroduto ("Nível sem quadro"), não faz nada. Item que não existe mais dá a mensagem
/// na linha de comando e não seleciona nada. Devolve se selecionou.
pub fn ir_ao_aviso_em(sessao: &mut Sessao, aviso: &AvisoDaEletrica) -> bool {
    let item = match (aviso.ponto, aviso.eletroduto) {
        (Some(id), _) => Item::Ponto(id),
        (None, Some(id)) => Item::Eletroduto(id),
        (None, None) => return false,
    };
    let existe = match item {
        Item::Ponto(id) => sessao.projeto().pontos().contem(id),
        // Eletroduto recusado conta como inexistente: não é desenhado nem selecionável.
        Item::Eletroduto(id) => sessao
            .projeto()
            .eletrodutos()
            .obter(id)
            .is_some_and(|e| e.estado != EstadoDoEletroduto::Recusado),
        _ => false,
    };
    if !existe {
        sessao.planta_com(|p, _| p.dizer_erro("Esse item não existe mais."));
        return false;
    }
    if let Some(seletor) = seletor_para(sessao, item) {
        sessao.planta_com(|p, m| p.mostrar_instalacoes(m, seletor));
    }
    sessao.planta_com(|p, m| {
        // Sem a limpeza, a seleção do desenho livre sobrava junto com o item do aviso.
        p.limpar_selecao();
        if let Some(selecao) = m.selecao_do_modelo.as_deref_mut() {
            selecao.selecionar_so(item);
        }
        p.mostrar_item(&*m.projeto, item);
    });
    true
}

/// O aviso que a linha `i` da lista aberta mostra (`None` com o diálogo fechado ou fora da lista).
pub fn aviso_da_linha(planta: &EstadoDaPlanta, i: usize) -> Option<AvisoDaEletrica> {
    planta.lista_aberta.as_ref()?.get(i).cloned()
}

/// Abre a lista: a foto dos avisos do nível em exibição agora.
pub fn abrir_lista(planta: &mut EstadoDaPlanta, sessao: &Sessao) {
    planta.lista_aberta = Some(planta.avisos.avisos(sessao).to_vec());
}

/// Fecha a lista (Esc, "Fechar", ou um toque que leva ao item).
pub fn fechar_lista(planta: &mut EstadoDaPlanta) {
    planta.lista_aberta = None;
}

/// Põe o botão e a lista em dia com a tela: o N do botão e, com a lista aberta, a foto nova.
pub fn atualizar(app: &Janela, e: &mut crate::Estado) {
    let n = e.planta.avisos.contagem(&e.projeto.sessao);
    app.set_planta_eletrodutos_avisos(n as i32);
    if e.planta.lista_aberta.is_some() {
        abrir_lista(&mut e.planta, &e.projeto.sessao);
        espelhar(app, e);
    }
}

/// Escreve no diálogo a lista aberta e se ele está aberto.
fn espelhar(app: &Janela, e: &crate::Estado) {
    let g = app.global::<AvisosDaEletricaUi>();
    let modelo: Vec<LinhaAvisoUi> = match &e.planta.lista_aberta {
        Some(lista) => linhas(e.projeto.sessao.projeto(), lista)
            .into_iter()
            .map(|l| LinhaAvisoUi {
                texto: l.texto.into(),
                onde: l.onde.unwrap_or_default().into(),
                tocavel: l.tocavel,
            })
            .collect(),
        None => Vec::new(),
    };
    g.set_linhas(ModelRc::new(VecModel::from(modelo)));
    g.set_aberta(e.planta.lista_aberta.is_some());
}

/// Abre o diálogo (o botão "Avisos (N)").
fn abrir(app: &Janela, e: &mut crate::Estado) {
    abrir_lista(&mut e.planta, &e.projeto.sessao);
    espelhar(app, e);
}

/// Fecha o diálogo na janela e devolve o teclado à linha de comando da planta, como depois dos botões
/// da faixa.
pub fn fechar_na_janela(app: &Janela) {
    app.global::<AvisosDaEletricaUi>().set_aberta(false);
    app.invoke_focar_linha_da_planta();
}

/// Fecha o diálogo (Esc e "Fechar").
fn fechar(app: &Janela, e: &mut crate::Estado) {
    fechar_lista(&mut e.planta);
    espelhar(app, e);
    fechar_na_janela(app);
}

/// O toque numa linha, sem a janela: marca a planta para desenhar de novo e leva ao aviso
/// (`ir_ao_aviso_em`). Devolve se selecionou; com o item apagado, `ir_ao_aviso_em` já escreveu a
/// mensagem na linha de comando.
pub fn tocar_na_planta(
    sessao: &mut Sessao,
    planta: &mut EstadoDaPlanta,
    aviso: &AvisoDaEletrica,
) -> bool {
    planta.suja = true;
    ir_ao_aviso_em(sessao, aviso)
}

/// O toque numa linha: fecha o diálogo, leva ao item (`tocar_na_planta`) e a planta e a faixa voltam.
/// A linha sem item não chega aqui (a tela não a deixa tocar).
pub fn tocar(app: &Janela, e: &mut crate::Estado, i: usize) {
    let Some(aviso) = aviso_da_linha(&e.planta, i) else {
        return;
    };
    fechar(app, e);
    tocar_na_planta(&mut e.projeto.sessao, &mut e.planta, &aviso);
    eletrodutos_ui::atualizar(app, e);
    crate::depois_da_planta(app, e);
}

/// Roda `f` com a janela e o estado, se os dois ainda existem e o estado está livre.
fn com_estado(
    janela: &slint::Weak<Janela>,
    estado: &Rc<RefCell<crate::Estado>>,
    f: impl FnOnce(&Janela, &mut crate::Estado),
) {
    if let (Some(app), Ok(mut e)) = (janela.upgrade(), estado.try_borrow_mut()) {
        f(&app, &mut e);
    }
}

/// Liga o botão "Avisos (N)" e o diálogo (abrir, fechar e tocar uma linha) ao estado.
pub fn ligar(app: &Janela, estado: &Rc<RefCell<crate::Estado>>) {
    let janela = app.as_weak();
    {
        let (j, est) = (janela.clone(), Rc::clone(estado));
        app.on_planta_eletrodutos_avisos_clique(move || com_estado(&j, &est, abrir));
    }
    let g = app.global::<AvisosDaEletricaUi>();
    {
        let (j, est) = (janela.clone(), Rc::clone(estado));
        g.on_fechar(move || com_estado(&j, &est, fechar));
    }
    {
        let (j, est) = (janela.clone(), Rc::clone(estado));
        g.on_tocar(move |i| com_estado(&j, &est, |app, e| tocar(app, e, i as usize)));
    }
}
