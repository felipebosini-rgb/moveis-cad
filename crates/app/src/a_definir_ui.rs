//! O painel "A DEFINIR" (PR 9b, item 6): as pendências do caderno, uma por linha, abertas pelo
//! botão "Pendências (A DEFINIR)" da tela do caderno. A conta (o que é pendência, o nível e a
//! seleção) mora no `editor` (`Sessao::linhas_a_definir` e `selecionar_objeto_a_definir`); aqui
//! se traduz para a tela e se devolvem os cliques. A tela fica em `ui/a_definir.slint`. A marca
//! "Reconhecido do DWG" é só de origem e não aparece aqui (decisão do Felipe, 16/12).
//!
//! Ver na planta seleciona o objeto e fecha o painel para a planta aparecer enquadrada. Propriedades
//! (altura e peitoril de parede ou abertura) seleciona e abre o painel de propriedades do objeto.

use editor::LinhaADefinir;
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
}

/// Quais botões a linha tem: "Ver na planta" se a planta seleciona o objeto; "Propriedades" se é
/// altura ou peitoril de parede ou abertura.
pub fn acoes_da_linha(linha: &LinhaADefinir) -> AcoesDaLinha {
    AcoesDaLinha {
        ver: linha.selecionavel,
        propriedades: linha.abre_propriedades,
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

/// O campo como a tela mostra. A chave interna (`Pendencia::campo`) não muda: o editor compara
/// "altura" e "peitoril" por ela. Aqui a chave vira um nome que a pessoa lê. A água é contada a
/// partir de 1, como na descrição ("água 4"). Chave que a lista não conhece sai como veio.
pub fn rotulo_do_campo(campo: &str) -> String {
    if let Some((indice, parte)) = campo
        .strip_prefix("aguas[")
        .and_then(|resto| resto.split_once("]."))
        .and_then(|(indice, parte)| Some((indice.parse::<usize>().ok()?, parte)))
    {
        return match parte {
            "caimento" => format!("caimento da água {}", indice + 1),
            _ => campo.to_owned(),
        };
    }
    let rotulo = match campo {
        "abertura" => "abertura",
        "acabamento" => "acabamento",
        "altura" => "altura",
        "cobertura" => "cobertura",
        "contorno" => "contorno",
        "cota" => "cota",
        "escala" => "escala",
        "forro" => "forro",
        "nivel" => "nível",
        "parede" => "parede",
        "patamar" => "patamar",
        "pe_direito" => "pé-direito",
        "peitoril" => "peitoril",
        "piso" => "piso",
        "ponto" => "ponto",
        outro => outro,
    };
    rotulo.to_owned()
}

/// A linha como a tela a desenha.
fn linha_da_tela(linha: &LinhaADefinir) -> LinhaADefinirUi {
    let acoes = acoes_da_linha(linha);
    let detalhe = format!(
        "Campo: {} · Motivo: {} · Prancha: {}",
        rotulo_do_campo(&linha.pendencia.campo),
        linha.pendencia.motivo,
        linha.pendencia.prancha
    );
    LinhaADefinirUi {
        descricao: SharedString::from(linha.pendencia.descricao.as_str()),
        detalhe: SharedString::from(detalhe),
        pode_ver: acoes.ver,
        pode_propriedades: acoes.propriedades,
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
    let linhas: Vec<LinhaADefinirUi> = e.a_definir.linhas.iter().map(linha_da_tela).collect();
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
            selecionavel,
            abre_propriedades: propriedades,
        }
    }

    #[test]
    fn parede_com_altura_a_definir_tem_ver_e_propriedades() {
        let l = linha_de_teste(NomeTabela::Paredes, "altura", true, true, Some(Id::novo()));
        assert_eq!(
            acoes_da_linha(&l),
            AcoesDaLinha {
                ver: true,
                propriedades: true,
            }
        );
    }

    #[test]
    fn comodo_sem_selecao_nao_tem_ver_nem_propriedades() {
        let l = linha_de_teste(NomeTabela::Comodos, "comodo", false, false, None);
        assert_eq!(
            acoes_da_linha(&l),
            AcoesDaLinha {
                ver: false,
                propriedades: false,
            }
        );
    }

    #[test]
    fn campo_vira_rotulo_legivel_e_a_agua_conta_a_partir_de_1() {
        assert_eq!(rotulo_do_campo("aguas[3].caimento"), "caimento da água 4");
        assert_eq!(rotulo_do_campo("aguas[0].caimento"), "caimento da água 1");
        assert_eq!(rotulo_do_campo("pe_direito"), "pé-direito");
        assert_eq!(rotulo_do_campo("nivel"), "nível");
        assert_eq!(rotulo_do_campo("altura"), "altura");
        assert_eq!(rotulo_do_campo("peitoril"), "peitoril");
        // Chave que a lista não conhece sai como veio.
        assert_eq!(rotulo_do_campo("campo_novo"), "campo_novo");
    }

    #[test]
    fn nenhum_campo_conhecido_aparece_com_chave_interna() {
        for campo in [
            "abertura",
            "acabamento",
            "altura",
            "cobertura",
            "contorno",
            "cota",
            "escala",
            "forro",
            "nivel",
            "parede",
            "patamar",
            "pe_direito",
            "peitoril",
            "piso",
            "ponto",
            "aguas[2].caimento",
        ] {
            let rotulo = rotulo_do_campo(campo);
            assert!(
                !rotulo.contains('_') && !rotulo.contains('[') && !rotulo.contains('.'),
                "{campo} saiu como {rotulo}"
            );
        }
    }

    #[test]
    fn resumo_diz_se_o_pdf_final_libera() {
        assert!(resumo(0).contains("liberado"));
        assert!(resumo(1).contains("1 pendência"));
        assert!(resumo(3).contains("3 pendências") && resumo(3).contains("recusado"));
    }
}
