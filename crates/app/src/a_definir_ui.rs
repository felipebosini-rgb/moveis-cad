//! O painel "A DEFINIR" (PR 9b, item 6): as pendências do caderno, uma por linha, abertas pelo
//! botão "Pendências (A DEFINIR)" da tela do caderno. A conta (o que é pendência, o nível, a seleção
//! e a transação de conferir) mora no `editor` (`Sessao::linhas_a_definir` e os `*_a_definir`); aqui
//! se traduz para a tela e se devolvem os cliques. A tela fica em `ui/a_definir.slint`.
//!
//! Ver na planta seleciona o objeto e fecha o painel para a planta aparecer enquadrada. Propriedades
//! (altura e peitoril de parede ou abertura) seleciona e abre o painel de propriedades do objeto.

use editor::{LinhaADefinir, Sessao};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use crate::arquivo_ui::Ctx;
use crate::{
    ADefinirUi, Estado, Janela, LinhaADefinirUi, PropriedadesObjetoUi, propriedades_objeto_ui,
    redesenhar, sincronizar,
};

/// O que o painel guarda: se está aberto, as linhas (recalculadas ao abrir e a cada ação) e a
/// mensagem da última ação.
#[derive(Default)]
pub struct EstadoADefinir {
    pub aberto: bool,
    pub linhas: Vec<LinhaADefinir>,
    pub mensagem: String,
}

/// Os botões que a linha mostra.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AcoesDaLinha {
    pub ver: bool,
    pub propriedades: bool,
    pub conferir: bool,
    pub conferir_nivel: bool,
}

/// Quais botões a linha tem: "Ver na planta" se a planta seleciona o objeto; "Propriedades" se é
/// altura ou peitoril de parede ou abertura; "Conferido" se leva a marca do DWG; "Conferir nível
/// inteiro" se leva a marca e tem nível.
pub fn acoes_da_linha(linha: &LinhaADefinir) -> AcoesDaLinha {
    AcoesDaLinha {
        ver: linha.selecionavel,
        propriedades: linha.abre_propriedades,
        conferir: linha.reconhecido_do_dwg,
        conferir_nivel: linha.reconhecido_do_dwg && linha.nivel.is_some(),
    }
}

/// A frase do topo do painel: quantas pendências, e se o PDF final libera.
pub fn resumo(quantas: usize) -> String {
    match quantas {
        0 => "Nenhuma pendência em aberto: o PDF final está liberado.".to_owned(),
        1 => "1 pendência em aberto: o PDF final fica recusado até resolvê-la.".to_owned(),
        n => format!("{n} pendências em aberto: o PDF final fica recusado até resolvê-las."),
    }
}

/// O nome do nível da linha (vazio se a linha não tem nível).
fn nome_do_nivel(sessao: &Sessao, linha: &LinhaADefinir) -> String {
    linha
        .nivel
        .and_then(|n| sessao.projeto().obter(n).map(|nivel| nivel.nome.clone()))
        .unwrap_or_default()
}

/// A linha como a tela a desenha.
fn linha_da_tela(sessao: &Sessao, linha: &LinhaADefinir) -> LinhaADefinirUi {
    let acoes = acoes_da_linha(linha);
    let detalhe = format!(
        "Campo: {} · Motivo: {} · Prancha: {}",
        linha.pendencia.campo, linha.pendencia.motivo, linha.pendencia.prancha
    );
    LinhaADefinirUi {
        descricao: SharedString::from(linha.pendencia.descricao.as_str()),
        detalhe: SharedString::from(detalhe),
        nivel: SharedString::from(nome_do_nivel(sessao, linha)),
        pode_ver: acoes.ver,
        pode_propriedades: acoes.propriedades,
        pode_conferir: acoes.conferir,
        pode_nivel: acoes.conferir_nivel,
    }
}

/// Recalcula as linhas a partir do projeto. Não muda nada.
fn atualizar(e: &mut Estado) {
    e.a_definir.linhas = e.projeto.sessao.linhas_a_definir();
}

/// Abre o painel com as pendências de agora.
pub fn abrir(app: &Janela, e: &mut Estado) {
    atualizar(e);
    e.a_definir.mensagem.clear();
    e.a_definir.aberto = true;
    espelhar(app, e);
    redesenhar(app, e);
}

/// Fecha o painel.
fn fechar(app: &Janela, e: &mut Estado) {
    e.a_definir.aberto = false;
    espelhar(app, e);
}

/// Manda o estado do painel para a tela.
fn espelhar(app: &Janela, e: &Estado) {
    let ui = app.global::<ADefinirUi>();
    ui.set_aberto(e.a_definir.aberto);
    let linhas: Vec<LinhaADefinirUi> = e
        .a_definir
        .linhas
        .iter()
        .map(|l| linha_da_tela(&e.projeto.sessao, l))
        .collect();
    ui.set_linhas(ModelRc::new(VecModel::from(linhas)));
    ui.set_resumo(SharedString::from(resumo(e.a_definir.linhas.len())));
    ui.set_mensagem(SharedString::from(e.a_definir.mensagem.as_str()));
}

/// A linha de índice `i`, se existe.
fn linha(e: &Estado, i: i32) -> Option<LinhaADefinir> {
    usize::try_from(i)
        .ok()
        .and_then(|i| e.a_definir.linhas.get(i).cloned())
}

/// "Ver na planta": seleciona o objeto e o enquadra. Se a planta não mostra o objeto agora, o
/// painel fica aberto com o motivo. Se mostra, o painel fecha para a planta aparecer.
fn ver(app: &Janela, e: &mut Estado, i: i32) {
    let Some(linha) = linha(e, i) else { return };
    let Some(objeto) = linha.pendencia.objeto else {
        return;
    };
    match e.projeto.sessao.selecionar_objeto_a_definir(objeto) {
        Err(erro) => e.a_definir.mensagem = erro,
        Ok(()) => {
            if e.projeto.sessao.enquadrar_selecao_na_planta() {
                e.a_definir.mensagem.clear();
                e.a_definir.aberto = false;
            } else {
                e.a_definir.mensagem = "O objeto não aparece na vista atual da planta: troque o nível ou o seletor da planta e clique de novo.".into();
            }
        }
    }
    sincronizar(app, e);
    espelhar(app, e);
    redesenhar(app, e);
}

/// "Propriedades": seleciona a parede ou a abertura e abre o painel de propriedades do objeto.
fn propriedades(app: &Janela, e: &mut Estado, i: i32) {
    let Some(linha) = linha(e, i) else { return };
    let Some(objeto) = linha.pendencia.objeto else {
        return;
    };
    if !acoes_da_linha(&linha).propriedades {
        return;
    }
    match e.projeto.sessao.selecionar_objeto_a_definir(objeto) {
        Err(erro) => e.a_definir.mensagem = erro,
        Ok(()) => {
            e.a_definir.aberto = false;
            let ui = app.global::<PropriedadesObjetoUi>();
            ui.set_aviso("".into());
            propriedades_objeto_ui::espelhar(app, &e.projeto.sessao);
            ui.set_aberto(true);
        }
    }
    sincronizar(app, e);
    espelhar(app, e);
    redesenhar(app, e);
}

/// Concluir uma ação de conferir: a mensagem da sessão (ou o erro) vai para o painel, e as linhas
/// são refeitas, para a pendência conferida sair da lista.
fn concluir(app: &Janela, e: &mut Estado, resultado: Result<usize, String>) {
    e.a_definir.mensagem = match resultado {
        Ok(_) => e.projeto.sessao.mensagem().to_owned(),
        Err(erro) => erro,
    };
    atualizar(e);
    sincronizar(app, e);
    espelhar(app, e);
    redesenhar(app, e);
}

/// "Conferido": tira a marca do DWG do objeto da linha.
fn conferir(app: &Janela, e: &mut Estado, i: i32) {
    let Some(linha) = linha(e, i) else { return };
    let Some(objeto) = linha.pendencia.objeto else {
        return;
    };
    let resultado = e.projeto.sessao.conferir_objeto_a_definir(objeto);
    concluir(app, e, resultado);
}

/// "Conferir nível inteiro": tira a marca do DWG de todo objeto do nível da linha.
fn conferir_nivel(app: &Janela, e: &mut Estado, i: i32) {
    let Some(linha) = linha(e, i) else { return };
    let Some(nivel) = linha.nivel else { return };
    let resultado = e.projeto.sessao.conferir_nivel_a_definir(nivel);
    concluir(app, e, resultado);
}

/// Liga os callbacks da global `ADefinirUi` (a tela fica em `ui/a_definir.slint`).
pub fn ligar(ctx: &Ctx) {
    let Some(app) = ctx.app.upgrade() else {
        return;
    };
    let g = app.global::<ADefinirUi>();
    {
        let ctx = ctx.clone();
        g.on_abrir(move || ctx.com_estado_e_janela(abrir));
    }
    {
        let ctx = ctx.clone();
        g.on_fechar(move || ctx.com_estado_e_janela(fechar));
    }
    {
        let ctx = ctx.clone();
        g.on_ver(move |i| ctx.com_estado_e_janela(|app, e| ver(app, e, i)));
    }
    {
        let ctx = ctx.clone();
        g.on_propriedades(move |i| ctx.com_estado_e_janela(|app, e| propriedades(app, e, i)));
    }
    {
        let ctx = ctx.clone();
        g.on_conferir(move |i| ctx.com_estado_e_janela(|app, e| conferir(app, e, i)));
    }
    {
        let ctx = ctx.clone();
        g.on_conferir_nivel(move |i| ctx.com_estado_e_janela(|app, e| conferir_nivel(app, e, i)));
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use modelo::{Id, IdQualquer, Nivel, NomeTabela};

    fn linha_de_teste(
        tabela: NomeTabela,
        campo: &str,
        selecionavel: bool,
        propriedades: bool,
        dwg: bool,
        nivel: Option<Id<Nivel>>,
    ) -> LinhaADefinir {
        LinhaADefinir {
            pendencia: cad2d::caderno::Pendencia {
                tipo: cad2d::caderno::TipoDePendencia::ValorDoPerfil,
                objeto: Some(IdQualquer {
                    tabela,
                    id: modelo::Uuid::nil(),
                }),
                campo: campo.into(),
                descricao: "descrição".into(),
                motivo: "motivo".into(),
                prancha: "Cortes".into(),
            },
            nivel,
            reconhecido_do_dwg: dwg,
            selecionavel,
            abre_propriedades: propriedades,
        }
    }

    #[test]
    fn parede_com_altura_a_definir_tem_ver_propriedades_e_conferir() {
        let l = linha_de_teste(
            NomeTabela::Paredes,
            "altura",
            true,
            true,
            true,
            Some(Id::novo()),
        );
        assert_eq!(
            acoes_da_linha(&l),
            AcoesDaLinha {
                ver: true,
                propriedades: true,
                conferir: true,
                conferir_nivel: true
            }
        );
    }

    #[test]
    fn comodo_sem_selecao_so_tem_conferir_e_nao_propriedades() {
        let l = linha_de_teste(NomeTabela::Comodos, "comodo", false, false, true, None);
        assert_eq!(
            acoes_da_linha(&l),
            AcoesDaLinha {
                ver: false,
                propriedades: false,
                conferir: true,
                conferir_nivel: false
            },
            "sem nível, o conferir do nível não aparece"
        );
    }

    #[test]
    fn linha_sem_marca_do_dwg_nao_oferece_conferir() {
        let l = linha_de_teste(
            NomeTabela::Pontos,
            "altura",
            true,
            false,
            false,
            Some(Id::novo()),
        );
        let a = acoes_da_linha(&l);
        assert!(a.ver);
        assert!(!a.conferir && !a.conferir_nivel && !a.propriedades);
    }

    #[test]
    fn resumo_diz_se_o_pdf_final_libera() {
        assert!(resumo(0).contains("liberado"));
        assert!(resumo(1).contains("1 pendência"));
        assert!(resumo(3).contains("3 pendências") && resumo(3).contains("recusado"));
    }
}
