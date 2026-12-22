//! Modo de edição do modelo livre na tela (PR 2A, itens 5 e 6): a faixa "Editando: <nome>" com o botão Concluir, a
//! marca do tipo de captura junto do cursor (desenhada em Slint, sem capturar o mouse) e as teclas que o modo usa
//! com a vista em foco. Fora do modo, nada daqui muda o comportamento: a tecla segue o roteamento de sempre.

use editor::fita::EixoMundo;
use editor::inferencia::{AlvoDaCaptura, TipoCaptura};
use editor::{Ferramenta, Sessao};
use slint::platform::Key;
use slint::{Color, ComponentHandle, Model, ModelRc, SharedString, VecModel};

use crate::teclado::tecla_do_slint;
use crate::{DecoracaoUi, Janela};

fn cor(c: [u8; 4]) -> Color {
    Color::from_rgb_u8(c[0], c[1], c[2])
}

/// A forma (0 círculo, 1 quadrado, 2 losango), a cor e o rótulo curto de cada captura. Uma peça (instância) leva o
/// losango da face, com o rótulo "peça".
fn marca_do_tipo(tipo: TipoCaptura, alvo: AlvoDaCaptura) -> (i32, Color, String) {
    if alvo.e_peca() {
        return (2, cor([40, 90, 220, 255]), "peça".into());
    }
    match tipo {
        TipoCaptura::Ponta => (0, cor([20, 170, 60, 255]), "ponta".into()),
        TipoCaptura::Meio => (0, cor([0, 170, 190, 255]), "meio".into()),
        TipoCaptura::Aresta => (1, cor([220, 40, 40, 255]), "aresta".into()),
        TipoCaptura::Face => (2, cor([40, 90, 220, 255]), "face".into()),
        TipoCaptura::Origem => (0, cor([240, 200, 0, 255]), "origem".into()),
        TipoCaptura::Eixo(eixo) => {
            let rotulo = match eixo {
                EixoMundo::X => "eixo X",
                EixoMundo::Y => "eixo Y",
                EixoMundo::Z => "eixo Z",
            };
            (0, cor(eixo.cor()), rotulo.into())
        }
        TipoCaptura::Alinhado => (0, cor([200, 80, 200, 255]), "alinhado".into()),
        TipoCaptura::Piso => (1, cor([130, 130, 130, 255]), "piso".into()),
    }
}

/// Põe a faixa "Editando: <nome>" e a marca do cursor em dia com o modo. Chamada a cada quadro: a marca acompanha o
/// ponto capturado quando a câmera muda, e some quando ele sai da vista.
pub fn sincronizar(app: &Janela, sessao: &mut Sessao) {
    let objeto = sessao.editando_livre();
    let nome = objeto
        .and_then(|id| sessao.projeto().modelos_livres().obter(id))
        .map(|o| o.nome.clone())
        .unwrap_or_default();
    app.set_livre_editando(objeto.is_some());
    app.set_livre_nome(nome.into());
    espelhar_painel(app, sessao);
    marcar(app, sessao);
}

/// O painel da bandeja no modo (decoracao.slint): o que está escolhido, as medidas e a dica. Só troca o que mudou, para
/// não refazer o layout a cada quadro. Fora do modo, o painel volta aos campos de posição.
fn espelhar_painel(app: &Janela, sessao: &Sessao) {
    let ui = app.global::<DecoracaoUi>();
    let Some(painel) = sessao.painel_da_escolha() else {
        ui.set_em_edicao_livre(false);
        return;
    };
    ui.set_em_edicao_livre(true);
    if ui.get_escolha_titulo().as_str() != painel.titulo {
        ui.set_escolha_titulo(painel.titulo.into());
    }
    if ui.get_escolha_dica().as_str() != painel.dica {
        ui.set_escolha_dica(painel.dica.into());
    }
    let linhas: Vec<SharedString> = painel
        .linhas
        .iter()
        .map(|(rotulo, valor)| format!("{rotulo}: {valor}").into())
        .collect();
    let atuais: Vec<SharedString> = ui.get_escolha_linhas().iter().collect();
    if atuais != linhas {
        ui.set_escolha_linhas(ModelRc::new(VecModel::from(linhas)));
    }
}

/// A marca fica **em cima do ponto capturado**, projetado na tela (pixels físicos convertidos para lógicos). O rótulo
/// fica ao lado, e troca de lado perto da borda direita da vista. Sem captura, ou com o ponto fora da vista, some.
fn marcar(app: &Janela, sessao: &mut Sessao) {
    let Some((captura, (x, y))) = sessao.marca_da_edicao_livre() else {
        app.set_livre_marca_visivel(false);
        return;
    };
    let k = f64::from(app.window().scale_factor());
    let largura_logica = sessao.viewport().0 / k;
    let (forma, cor, rotulo) = marca_do_tipo(captura.tipo, captura.alvo);
    app.set_livre_marca_forma(forma);
    app.set_livre_marca_cor(cor);
    app.set_livre_marca_rotulo(rotulo.into());
    app.set_livre_marca_x((x / k) as f32);
    app.set_livre_marca_y((y / k) as f32);
    app.set_livre_marca_rotulo_a_esquerda(x / k > largura_logica - 130.0);
    app.set_livre_marca_visivel(true);
}

/// Qual modelo livre o Enter abre. Só com a ferramenta Selecionar, sem medida em andamento e sem texto digitado na
/// fita, e com um modelo livre como único item da seleção. Com a fita ativa, o Enter é da medida (ver `ao_digitar`).
/// Função pura da decisão: `None` quando o Enter não é deste modo.
pub fn modelo_que_o_enter_abre(sessao: &Sessao) -> Option<modelo::Id<modelo::ObjetoLivre>> {
    if sessao.ferramenta() != Ferramenta::Selecionar
        || sessao.fita().ponto_inicial().is_some()
        || !sessao.fita().texto_digitado().is_empty()
    {
        return None;
    }
    let mut itens = sessao.selecao().itens();
    match (itens.next(), itens.next()) {
        (Some(editor::Item::ModeloLivre(id)), None) => Some(id),
        _ => None,
    }
}

/// Enter com o modelo livre selecionado abre o modo (ver `modelo_que_o_enter_abre`). `true` se foi tratado aqui:
/// abriu, ou não abriu e a mensagem diz por quê.
pub fn entrar_pelo_enter(sessao: &mut Sessao) -> bool {
    match modelo_que_o_enter_abre(sessao) {
        Some(id) => match sessao.entrar_na_edicao_livre(id) {
            Ok(()) => true,
            Err(erro) => {
                sessao.definir_mensagem(erro.to_string());
                true
            }
        },
        None => false,
    }
}

/// O botão Editar do painel: entra no modelo livre selecionado, com qualquer ferramenta (a de câmera e a fita voltam a
/// Selecionar, como no duplo clique).
pub fn entrar_pelo_botao(sessao: &mut Sessao) -> bool {
    sessao.definir_ferramenta(Ferramenta::Selecionar);
    entrar_pelo_enter(sessao)
}

/// Uma tecla com a vista em foco, no modo de edição. Com a fita ativa, setas travam eixos (direita X, esquerda Y,
/// cima Z; a mesma seta de novo ou baixo solta), dígitos e m, cm, mm vão para a caixa do rodapé, e Enter aplica a
/// medida. Com Selecionar, as setas e os dígitos não são do modo: seguem o roteamento de sempre, e nada fica
/// travado nem digitado sem servir para nada. Delete apaga o dígito, ou avisa que apagar faces ainda não existe.
/// `true` se a tecla é do modo.
pub fn tecla(sessao: &mut Sessao, texto: &str) -> bool {
    if sessao.editando_livre().is_none() {
        return false;
    }
    let fita = sessao.ferramenta() == Ferramenta::FitaMetrica;
    let seta = |k: Key| tecla_do_slint(k).to_string();
    let caixa_tem_texto = sessao
        .caixa_de_medidas_livre()
        .is_some_and(|t| !t.is_empty());
    let eixo_da_seta = [
        (seta(Key::RightArrow), Some(EixoMundo::X)),
        (seta(Key::LeftArrow), Some(EixoMundo::Y)),
        (seta(Key::UpArrow), Some(EixoMundo::Z)),
        (seta(Key::DownArrow), None),
    ]
    .into_iter()
    .find(|(k, _)| texto == k);
    if let Some((_, eixo)) = eixo_da_seta {
        if !fita {
            return false;
        }
        match eixo {
            Some(eixo) => sessao.alternar_trava_na_edicao(eixo),
            None => sessao.soltar_trava_na_edicao(),
        }
    } else if texto == "\n" || texto == "\r" {
        if caixa_tem_texto {
            let _ = sessao.fita_enter();
        }
    } else if texto == "\u{8}" || texto == "\u{7f}" {
        if caixa_tem_texto {
            sessao.fita_apagar();
        } else {
            sessao.definir_mensagem("Apagar faces e arestas chega na próxima etapa.");
        }
    } else {
        let mut chars = texto.chars();
        let Some(c) = chars.next().filter(|_| chars.next().is_none()) else {
            return false;
        };
        let numero = c.is_ascii_digit() || matches!(c, ',' | '.' | '-' | '+');
        let unidade = caixa_tem_texto && matches!(c, 'm' | 'M' | 'c' | 'C' | ' ');
        if !fita || (!numero && !unidade) {
            return false;
        }
        sessao.fita_digitar(c);
    }
    true
}

#[cfg(test)]
mod testes {
    use super::*;

    fn seta(k: Key) -> String {
        tecla_do_slint(k).to_string()
    }

    fn sessao_com_caixa() -> (Sessao, editor::Item) {
        let mut s = Sessao::nova();
        let id = s.inserir_modelo_livre().expect("inserir");
        (s, editor::Item::ModeloLivre(id))
    }

    #[test]
    fn fora_do_modo_nenhuma_tecla_e_do_modo() {
        let (mut s, _) = sessao_com_caixa();
        assert!(!tecla(&mut s, &seta(Key::RightArrow)));
        assert!(!tecla(&mut s, "1"));
        assert!(s.trava_livre().is_none());
    }

    #[test]
    fn setas_travam_o_eixo_e_a_mesma_seta_ou_baixo_solta() {
        let (mut s, item) = sessao_com_caixa();
        let editor::Item::ModeloLivre(id) = item else {
            unreachable!()
        };
        // Entra pelo modo (o Enter com a fita não abre mais o modo: ver `enter_com_a_fita_ativa...`).
        s.entrar_na_edicao_livre(id).expect("entrar");
        s.definir_ferramenta(Ferramenta::FitaMetrica);
        assert!(tecla(&mut s, &seta(Key::RightArrow)));
        assert_eq!(s.trava_livre(), Some(EixoMundo::X));
        assert!(tecla(&mut s, &seta(Key::RightArrow)));
        assert_eq!(s.trava_livre(), None, "a mesma seta solta");
        assert!(tecla(&mut s, &seta(Key::UpArrow)));
        assert_eq!(s.trava_livre(), Some(EixoMundo::Z));
        assert!(tecla(&mut s, &seta(Key::DownArrow)));
        assert_eq!(s.trava_livre(), None, "baixo solta");
    }

    #[test]
    fn delete_sem_digitos_avisa_e_nao_apaga_o_objeto() {
        let (mut s, item) = sessao_com_caixa();
        s.entrar_na_edicao_livre(match item {
            editor::Item::ModeloLivre(id) => id,
            _ => unreachable!(),
        })
        .expect("entrar");
        assert!(tecla(&mut s, "\u{7f}"));
        assert!(
            s.status().contains("chega na próxima etapa"),
            "{}",
            s.status()
        );
        assert!(s.editando_livre().is_some(), "o Delete não sai do modo");
    }

    #[test]
    fn digitos_vao_para_a_caixa_e_letra_de_atalho_nao() {
        let (mut s, item) = sessao_com_caixa();
        let editor::Item::ModeloLivre(id) = item else {
            unreachable!()
        };
        s.entrar_na_edicao_livre(id).expect("entrar");
        s.definir_ferramenta(Ferramenta::FitaMetrica);
        assert!(tecla(&mut s, "1"));
        assert!(tecla(&mut s, ","));
        assert_eq!(s.caixa_de_medidas_livre(), Some("1,"));
        assert!(
            !tecla(&mut s, "r"),
            "R é atalho de girar, e segue o roteamento de sempre"
        );
        assert!(tecla(&mut s, "m"), "m depois de um número é unidade");
        assert_eq!(s.caixa_de_medidas_livre(), Some("1,m"));
    }

    #[test]
    fn com_selecionar_setas_e_digitos_nao_sao_do_modo() {
        let (mut s, _) = sessao_com_caixa();
        assert!(entrar_pelo_enter(&mut s));
        assert_eq!(s.ferramenta(), Ferramenta::Selecionar);
        assert!(
            !tecla(&mut s, &seta(Key::RightArrow)),
            "a seta não trava sem a fita"
        );
        assert_eq!(s.trava_livre(), None);
        assert!(
            !tecla(&mut s, "1"),
            "o dígito não entra na caixa sem a fita"
        );
        assert!(!tecla(&mut s, "m"));
        assert_eq!(s.caixa_de_medidas_livre(), Some(""), "a caixa segue vazia");
        assert!(
            s.editando_livre().is_some(),
            "e nenhuma camada de Esc foi criada"
        );
        s.esc_na_edicao_livre();
        assert_eq!(
            s.editando_livre(),
            None,
            "um Esc sai do modo, sem camada invisível"
        );
    }

    #[test]
    fn enter_com_a_fita_ativa_e_modelo_selecionado_nao_abre_o_modo() {
        // B1: com a fita, o Enter confirma a medida (ou avisa), e não abre o modo.
        let (mut s, _) = sessao_com_caixa();
        s.definir_ferramenta(Ferramenta::FitaMetrica);
        assert!(modelo_que_o_enter_abre(&s).is_none());
        assert!(!entrar_pelo_enter(&mut s));
        assert!(s.editando_livre().is_none());
    }

    #[test]
    fn enter_com_medida_em_andamento_ou_texto_digitado_nao_abre_o_modo() {
        let (mut s, _) = sessao_com_caixa();
        assert!(
            modelo_que_o_enter_abre(&s).is_some(),
            "Selecionar + um modelo abre"
        );
        s.definir_ferramenta(Ferramenta::FitaMetrica);
        s.definir_ferramenta(Ferramenta::Selecionar);
        s.fita_definir_texto("5");
        assert!(modelo_que_o_enter_abre(&s).is_none(), "texto digitado");
    }

    #[test]
    fn espaco_no_meio_da_medida_e_do_numero_e_o_botao_editar_entra_com_a_fita() {
        let (mut s, _) = sessao_com_caixa();
        s.definir_ferramenta(Ferramenta::FitaMetrica);
        assert!(entrar_pelo_botao(&mut s));
        assert!(s.editando_livre().is_some());
        s.definir_ferramenta(Ferramenta::FitaMetrica);
        assert!(
            !tecla(&mut s, " "),
            "sem número, o Espaço é o atalho de Selecionar"
        );
        for c in ["1", ",", "5", " ", "m"] {
            assert!(tecla(&mut s, c), "{c:?}");
        }
        assert_eq!(s.caixa_de_medidas_livre(), Some("1,5 m"));
    }

    #[test]
    fn enter_sem_modelo_selecionado_nao_abre() {
        let mut s = Sessao::nova();
        assert!(!entrar_pelo_enter(&mut s));
        assert!(s.editando_livre().is_none());
    }
}
