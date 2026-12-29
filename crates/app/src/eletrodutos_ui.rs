//! Eletrodutos na planta (E6c): a faixa embaixo da planta com "Sugerir", "Ligar" e "Esquecer apagados"
//! (Luz, Força, Dados e TV) e, com só eletrodutos selecionados, o "Percurso" e o "Apagar". O modo da
//! faixa sai de [`faixa_da_planta`], uma função sobre a sessão; a janela recebe o resultado em
//! [`espelhar`]. As regras de sugerir, ligar, mudar o percurso e apagar são as da sessão
//! (`crates/editor/src/sessao/eletrodutos.rs`); aqui só se monta a tela e se chama essas funções.
//! As mensagens saem na linha de comando da planta (`Planta::dizer` e `Planta::dizer_erro`).

use editor::planta::Ferramenta2D;
use editor::{Item, Sessao};
use modelo::{Eletroduto, FamiliaDoPonto, Id, Nivel, PercursoDoEletroduto};
use slint::{ModelRc, SharedString, VecModel};

/// Os modos da faixa, na ordem de `FaixaDosEletrodutos::modo` em `faixa_dos_eletrodutos.slint`:
/// 0 é escondida (o padrão de `FaixaDosEletrodutos::default`).
pub const ACOES: i32 = 1;
pub const SELECAO: i32 = 2;

/// Os percursos da caixa "Percurso", na ordem em que aparecem.
const PERCURSOS: [&str; 3] = ["Teto", "Piso", "Parede"];
/// A primeira opção da caixa quando os eletrodutos selecionados têm percursos diferentes.
const VARIOS: &str = "Vários";

/// O que a faixa mostra agora (o que [`espelhar`] escreve na janela).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FaixaDosEletrodutos {
    pub modo: i32,
    pub mostra_sugerir: bool,
    pub esquecer_habilitado: bool,
    pub texto_selecao: String,
    pub percursos: Vec<&'static str>,
    pub percurso_atual: i32,
    pub dica: bool,
}

/// A conta "há eletroduto apagado no nível e na família?", guardada com a versão do projeto que a fez:
/// só se refaz quando a versão, o nível ou a família mudam (não a cada movimento do mouse).
#[derive(Default)]
pub struct CacheDosApagados {
    chave: Option<(u64, u64, Option<Id<Nivel>>, FamiliaDoPonto)>,
    valor: bool,
    /// Quantas vezes a conta foi refeita (só nos testes, para provar o cache).
    #[cfg(test)]
    recalculos: usize,
}

impl CacheDosApagados {
    pub(crate) fn ha(
        &mut self,
        sessao: &Sessao,
        nivel: Option<Id<Nivel>>,
        familia: FamiliaDoPonto,
    ) -> bool {
        // A identidade da sessão entra na chave: a versão começa em 0 em toda sessão.
        let chave = (
            sessao.identidade(),
            sessao.versao_do_projeto(),
            nivel,
            familia,
        );
        if self.chave != Some(chave) {
            self.valor = sessao.ha_eletrodutos_apagados(nivel, familia);
            self.chave = Some(chave);
            #[cfg(test)]
            {
                self.recalculos += 1;
            }
        }
        self.valor
    }

    /// Quantas vezes a conta foi refeita desde a criação do cache (só nos testes).
    #[cfg(test)]
    pub fn recalculos(&self) -> usize {
        self.recalculos
    }
}

/// Os eletrodutos da seleção (vazio se a seleção não tem nenhum).
fn eletrodutos_selecionados(sessao: &Sessao) -> Vec<Id<Eletroduto>> {
    sessao
        .selecao()
        .itens()
        .filter_map(|item| match item {
            Item::Eletroduto(id) => Some(id),
            _ => None,
        })
        .collect()
}

/// A seleção tem só eletrodutos (e pelo menos um)?
fn so_eletrodutos(sessao: &Sessao) -> bool {
    let mut itens = sessao.selecao().itens().peekable();
    itens.peek().is_some() && itens.all(|item| matches!(item, Item::Eletroduto(_)))
}

fn rotulo_do_percurso(p: PercursoDoEletroduto) -> &'static str {
    match p {
        PercursoDoEletroduto::Teto => "Teto",
        PercursoDoEletroduto::Piso => "Piso",
        PercursoDoEletroduto::Parede => "Parede",
    }
}

/// O percurso de um rótulo da caixa. "Vários" e rótulo desconhecido dão `None`: a escolha não muda nada.
pub fn percurso_do_rotulo(rotulo: &str) -> Option<PercursoDoEletroduto> {
    match rotulo {
        "Teto" => Some(PercursoDoEletroduto::Teto),
        "Piso" => Some(PercursoDoEletroduto::Piso),
        "Parede" => Some(PercursoDoEletroduto::Parede),
        _ => None,
    }
}

/// O nível e a família em exibição para os eletrodutos (`None` fora da planta gerada).
pub(crate) fn nivel_e_familia(sessao: &Sessao) -> Option<(Option<Id<Nivel>>, FamiliaDoPonto)> {
    sessao
        .planta()
        .nivel_e_familia_dos_eletrodutos(sessao.projeto())
}

/// O modo e os textos da faixa. Com ponto, Comanda ou outro comando ativo a faixa some; a tela
/// esconde o ponto e a Comanda por conta própria (regra 1 da tela).
pub fn faixa_da_planta(sessao: &Sessao, apagados: &mut CacheDosApagados) -> FaixaDosEletrodutos {
    let Some((nivel, familia)) = nivel_e_familia(sessao) else {
        return FaixaDosEletrodutos::default();
    };
    if sessao.planta().comando_ativo().is_some() {
        return FaixaDosEletrodutos::default();
    }
    if so_eletrodutos(sessao) {
        let ids = eletrodutos_selecionados(sessao);
        let percursos: Vec<PercursoDoEletroduto> = ids
            .iter()
            .filter_map(|id| sessao.projeto().eletrodutos().obter(*id))
            .map(|e| e.percurso)
            .collect();
        let primeiro = percursos.first().copied();
        let misto = percursos.iter().any(|p| Some(*p) != primeiro);
        let mut lista: Vec<&'static str> = Vec::new();
        if misto {
            lista.push(VARIOS);
        }
        lista.extend(PERCURSOS);
        let atual = match primeiro {
            Some(p) if !misto => lista
                .iter()
                .position(|t| *t == rotulo_do_percurso(p))
                .unwrap_or(0),
            _ => 0,
        };
        let n = ids.len();
        return FaixaDosEletrodutos {
            modo: SELECAO,
            percursos: lista,
            percurso_atual: atual as i32,
            texto_selecao: if n == 1 {
                "1 eletroduto".to_owned()
            } else {
                format!("{n} eletrodutos")
            },
            dica: n == 1,
            ..FaixaDosEletrodutos::default()
        };
    }
    FaixaDosEletrodutos {
        modo: ACOES,
        mostra_sugerir: familia != FamiliaDoPonto::Dados,
        esquecer_habilitado: apagados.ha(sessao, nivel, familia),
        ..FaixaDosEletrodutos::default()
    }
}

/// Escreve a faixa na janela, só se ela mudou desde a última vez (a caixa de percurso fecha quando
/// o modelo da lista é trocado, então não se troca à toa).
pub fn espelhar(
    app: &crate::Janela,
    f: &FaixaDosEletrodutos,
    anterior: Option<&FaixaDosEletrodutos>,
) {
    if anterior == Some(f) {
        return;
    }
    app.set_planta_eletrodutos_modo(f.modo);
    app.set_planta_eletrodutos_sugerir(f.mostra_sugerir);
    app.set_planta_eletrodutos_esquecer(f.esquecer_habilitado);
    app.set_planta_eletrodutos_texto(f.texto_selecao.as_str().into());
    app.set_planta_eletrodutos_percursos(ModelRc::new(VecModel::from(
        f.percursos
            .iter()
            .map(|t| SharedString::from(*t))
            .collect::<Vec<_>>(),
    )));
    app.set_planta_eletrodutos_percurso(f.percurso_atual);
    app.set_planta_eletrodutos_dica(f.dica);
}

/// Recalcula a faixa a partir da sessão e a escreve na janela (chamar depois de cada mudança).
pub fn atualizar(app: &crate::Janela, e: &mut crate::Estado) {
    let faixa = faixa_da_planta(&e.projeto.sessao, &mut e.planta.apagados);
    espelhar(app, &faixa, e.planta.faixa_dos_eletrodutos.as_ref());
    e.planta.faixa_dos_eletrodutos = Some(faixa);
    // O botão "Avisos (N)" e, com a lista aberta, a lista (E6d).
    crate::avisos_da_eletrica_ui::atualizar(app, e);
}

/// Escreve o resultado na linha de comando da planta: a mensagem da sessão, ou o erro da ação.
fn mostrar(sessao: &mut Sessao, resultado: Result<(), String>) {
    match resultado {
        Ok(()) => {
            let texto = sessao.mensagem().to_owned();
            sessao.planta_com(|p, _| p.dizer(&texto));
        }
        Err(erro) => sessao.planta_com(|p, _| p.dizer_erro(&erro)),
    }
}

/// O botão "Sugerir": a sessão sugere no nível e na família em exibição, e a mensagem sai na linha.
pub fn sugerir_em(sessao: &mut Sessao) {
    if let Some((nivel, familia)) = nivel_e_familia(sessao) {
        let resultado = sessao.sugerir_eletrodutos(nivel, familia).map(|_| ());
        mostrar(sessao, resultado);
    }
}

/// O botão "Esquecer apagados": tira de vez os apagados do nível e da família.
pub fn esquecer_em(sessao: &mut Sessao) {
    if let Some((nivel, familia)) = nivel_e_familia(sessao) {
        let resultado = sessao
            .esquecer_eletrodutos_apagados(nivel, familia)
            .map(|_| ());
        mostrar(sessao, resultado);
    }
}

/// A caixa "Percurso": troca o percurso dos selecionados. "Vários" não muda nada.
pub fn escolher_percurso_em(sessao: &mut Sessao, rotulo: &str) {
    if let Some(percurso) = percurso_do_rotulo(rotulo) {
        let antes = sessao.versao_do_projeto();
        let ids = eletrodutos_selecionados(sessao);
        let resultado = sessao.mudar_percurso_dos_eletrodutos(&ids, percurso);
        // Escolher o percurso que já está não muda nada: a linha de comando não repete a mensagem velha.
        if resultado.is_ok() && sessao.versao_do_projeto() == antes {
            return;
        }
        mostrar(sessao, resultado);
    }
}

/// O botão "Apagar": apaga os eletrodutos selecionados.
pub fn apagar_em(sessao: &mut Sessao) {
    let ids = eletrodutos_selecionados(sessao);
    let resultado = sessao.apagar_eletrodutos(&ids);
    mostrar(sessao, resultado);
}

/// Sugerir, com a planta marcada para refazer o quadro: a mensagem e o deslocamento aparecem sem
/// esperar o mouse (`suja`).
pub fn sugerir_na_planta(sessao: &mut Sessao, planta: &mut crate::planta_ui::EstadoDaPlanta) {
    planta.suja = true;
    sugerir_em(sessao);
}

/// Esquecer apagados, com a planta marcada para refazer o quadro.
pub fn esquecer_na_planta(sessao: &mut Sessao, planta: &mut crate::planta_ui::EstadoDaPlanta) {
    planta.suja = true;
    esquecer_em(sessao);
}

/// A caixa "Percurso", com a planta marcada para refazer o quadro.
pub fn escolher_percurso_na_planta(
    sessao: &mut Sessao,
    planta: &mut crate::planta_ui::EstadoDaPlanta,
    rotulo: &str,
) {
    planta.suja = true;
    escolher_percurso_em(sessao, rotulo);
}

/// Apagar, com a planta marcada para refazer o quadro.
pub fn apagar_na_planta(sessao: &mut Sessao, planta: &mut crate::planta_ui::EstadoDaPlanta) {
    planta.suja = true;
    apagar_em(sessao);
}

/// O botão "Sugerir" (a tela): a ação e a volta da faixa e da planta.
pub fn sugerir(app: &crate::Janela, e: &mut crate::Estado) {
    sugerir_na_planta(&mut e.projeto.sessao, &mut e.planta);
    atualizar(app, e);
    crate::depois_da_planta(app, e);
}

/// O botão "Ligar": começa o comando Ligar da planta (dois cliques em pontos).
pub fn ligar(app: &crate::Janela, e: &mut crate::Estado) {
    e.planta.acionar(&mut e.projeto.sessao, Ferramenta2D::Ligar);
    atualizar(app, e);
    crate::depois_da_planta(app, e);
}

/// O botão "Esquecer apagados" (a tela).
pub fn esquecer_apagados(app: &crate::Janela, e: &mut crate::Estado) {
    esquecer_na_planta(&mut e.projeto.sessao, &mut e.planta);
    atualizar(app, e);
    crate::depois_da_planta(app, e);
}

/// A caixa "Percurso" (a tela).
pub fn escolher_percurso(app: &crate::Janela, e: &mut crate::Estado, rotulo: &str) {
    escolher_percurso_na_planta(&mut e.projeto.sessao, &mut e.planta, rotulo);
    atualizar(app, e);
    // A caixa volta ao percurso da faixa, mesmo quando a escolha foi recusada.
    if let Some(faixa) = &e.planta.faixa_dos_eletrodutos {
        regravar_percurso(app, faixa);
    }
    crate::depois_da_planta(app, e);
}

/// O botão "Apagar" (a tela).
pub fn apagar(app: &crate::Janela, e: &mut crate::Estado) {
    apagar_na_planta(&mut e.projeto.sessao, &mut e.planta);
    atualizar(app, e);
    crate::depois_da_planta(app, e);
}

/// Põe a caixa "Percurso" no percurso da faixa. `espelhar` só escreve quando a faixa muda, então uma
/// escolha recusada deixaria a caixa com o valor que o usuário pôs; por isso esta função a regrava.
pub fn regravar_percurso(app: &crate::Janela, f: &FaixaDosEletrodutos) {
    app.set_planta_eletrodutos_percurso(f.percurso_atual);
}
