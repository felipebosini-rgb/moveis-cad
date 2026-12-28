//! Modo de edição do modelo livre na tela (PR 2A, itens 5 e 6): a faixa "Editando: <nome>" com o botão Concluir, a
//! marca do tipo de captura junto do cursor (desenhada em Slint, sem capturar o mouse) e as teclas que o modo usa
//! com a vista em foco. Fora do modo, nada daqui muda o comportamento: a tecla segue o roteamento de sempre.

use editor::fita::EixoMundo;
use editor::inferencia::{AlvoDaCaptura, TipoCaptura};
use editor::{Balde, Ferramenta, Sessao};
use slint::platform::Key;
use slint::{Color, ComponentHandle, Model, ModelRc, SharedString, VecModel};

use crate::teclado::tecla_do_slint;
use crate::{DecoracaoUi, Janela, MaterialDoBaldeUi};

/// Uma linha da lista do Pintar no painel: "Sem material" (`sem`, sem cor) ou um material do projeto. `ativo` marca
/// o que está no balde.
#[derive(Debug, PartialEq)]
pub struct LinhaDoBalde {
    pub nome: String,
    pub cor: [u8; 3],
    pub sem: bool,
    pub ativo: bool,
}

/// O painel do Pintar: a lista (primeiro "Sem material", depois os materiais na ordem de `materiais_para_pintar`) e o
/// texto do balde. Função pura, sem Slint, para o teste. Com o projeto sem materiais, a lista só tem "Sem material" e o
/// texto diz que não há materiais.
pub fn painel_do_balde(sessao: &Sessao) -> (Vec<LinhaDoBalde>, String) {
    let materiais = sessao.materiais_para_pintar();
    let balde = sessao.balde();
    let mut linhas = vec![LinhaDoBalde {
        nome: "Sem material".into(),
        cor: [0, 0, 0],
        sem: true,
        ativo: balde == Balde::SemMaterial,
    }];
    for m in &materiais {
        linhas.push(LinhaDoBalde {
            nome: m.nome.clone(),
            cor: m.cor,
            sem: false,
            ativo: balde == Balde::Material(m.id),
        });
    }
    let texto = if materiais.is_empty() {
        "O projeto ainda não tem materiais.".into()
    } else {
        match balde {
            Balde::Vazio => "Nenhum: escolha um na lista.".into(),
            Balde::SemMaterial => "Sem material: tira a pintura.".into(),
            Balde::Material(id) => materiais
                .iter()
                .find(|m| m.id == id)
                .map(|m| m.nome.clone())
                .unwrap_or_else(|| "Nenhum: escolha um na lista.".into()),
        }
    };
    (linhas, texto)
}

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
        TipoCaptura::PontoGuia => (0, cor([230, 120, 0, 255]), "ponto-guia".into()),
        TipoCaptura::Guia => (1, cor([230, 120, 0, 255]), "guia".into()),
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
    app.set_livre_tem_guias(sessao.tem_guias_livres());
    app.set_livre_pode_juntar(sessao.pode_juntar_livres());
    app.set_livre_nome(nome.into());
    espelhar_painel(app, sessao);
    marcar(app, sessao);
}

/// O painel da bandeja no modo (decoracao.slint): o que está escolhido, as medidas e a dica. Só troca o que mudou, para
/// não refazer o layout a cada quadro. Fora do modo, o painel volta aos campos de posição.
fn espelhar_painel(app: &Janela, sessao: &Sessao) {
    let ui = app.global::<DecoracaoUi>();
    let pode = juntar_no_painel(sessao.pode_juntar_livres(), sessao.escolhidos_para_juntar());
    if ui.get_pode_juntar() != pode {
        ui.set_pode_juntar(pode);
    }
    // O balde do Pintar (P9b): só com a ferramenta Pintar a lista e o texto do balde existem; fora dela, nada.
    let pintando = sessao.ferramenta() == Ferramenta::Pintar;
    if ui.get_pintando() != pintando {
        ui.set_pintando(pintando);
    }
    let (linhas_do_balde, texto_do_balde) = if pintando {
        painel_do_balde(sessao)
    } else {
        (Vec::new(), String::new())
    };
    let lista_do_balde: Vec<MaterialDoBaldeUi> = linhas_do_balde
        .into_iter()
        .map(|l| MaterialDoBaldeUi {
            nome: l.nome.into(),
            cor: Color::from_rgb_u8(l.cor[0], l.cor[1], l.cor[2]),
            sem: l.sem,
            ativo: l.ativo,
        })
        .collect();
    let atuais_do_balde: Vec<MaterialDoBaldeUi> = ui.get_materiais_do_balde().iter().collect();
    if atuais_do_balde != lista_do_balde {
        ui.set_materiais_do_balde(ModelRc::new(VecModel::from(lista_do_balde)));
    }
    if ui.get_balde_texto().as_str() != texto_do_balde {
        ui.set_balde_texto(texto_do_balde.into());
    }
    let Some(painel) = sessao.painel_da_escolha() else {
        ui.set_em_edicao_livre(false);
        ui.set_grupo_texto("".into());
        ui.set_pode_agrupar(false);
        ui.set_grupo_aberto_texto("".into());
        ui.set_pode_abrir_grupo(false);
        return;
    };
    ui.set_em_edicao_livre(true);
    let grupo_texto = painel
        .grupo
        .as_ref()
        .map(|g| g.texto.clone())
        .unwrap_or_default();
    if ui.get_grupo_texto().as_str() != grupo_texto {
        ui.set_grupo_texto(grupo_texto.into());
    }
    if ui.get_pode_agrupar() != painel.pode_agrupar {
        ui.set_pode_agrupar(painel.pode_agrupar);
    }
    // O grupo aberto e o botão Abrir (G4b): com um grupo aberto, o texto dele; com a escolha de um grupo, o Abrir.
    let aberto = painel.aberto.clone().unwrap_or_default();
    if ui.get_grupo_aberto_texto().as_str() != aberto.as_str() {
        ui.set_grupo_aberto_texto(aberto.into());
    }
    if ui.get_pode_abrir_grupo() != painel.pode_abrir_grupo {
        ui.set_pode_abrir_grupo(painel.pode_abrir_grupo);
    }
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

/// O botão Juntar do painel: só com o Juntar possível e 2 escolhidos ou mais (faces e peças de grupo escolhidas).
/// Um só não junta.
fn juntar_no_painel(pode: bool, escolhidos: usize) -> bool {
    pode && escolhidos >= 2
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

/// A letra de atalho de uma ferramenta do modo, com a caixa do rodapé vazia: L (linha), R (retângulo), C (círculo), E
/// (borracha), P (puxar), F (contorno), M (mover), Q (girar), S (escala) e B (pintar). `None` fora disso: com texto na caixa a letra é da caixa, e fora do modo ela segue como antes.
pub fn ferramenta_da_letra(sessao: &Sessao, texto: &str) -> Option<Ferramenta> {
    if sessao.editando_livre().is_none()
        || sessao
            .caixa_de_medidas_livre()
            .is_some_and(|t| !t.is_empty())
    {
        return None;
    }
    Some(match texto {
        "l" | "L" => Ferramenta::Linha,
        "r" | "R" => Ferramenta::Retangulo,
        "c" | "C" => Ferramenta::Circulo,
        "e" | "E" => Ferramenta::Borracha,
        "p" | "P" => Ferramenta::Puxar,
        "f" | "F" => Ferramenta::Offset,
        // M (Mover): com a caixa vazia e sem Ctrl, como as outras letras de ferramenta. Com texto, a letra é unidade.
        "m" | "M" => Ferramenta::Mover,
        // Q (Girar) e S (Escala): com a caixa vazia e sem Ctrl. O Ctrl+S é o de salvar, e não chega aqui (ver `ao_digitar`).
        "q" | "Q" => Ferramenta::Girar,
        "s" | "S" => Ferramenta::Escala,
        // B (Pintar): com a caixa vazia e sem Ctrl. Pinta a face com o material do balde.
        "b" | "B" => Ferramenta::Pintar,
        _ => return None,
    })
}

/// O comando de grupo de uma letra: G agrupa, e Shift + G desagrupa. Quem decide é o Shift, não a caixa da letra: com
/// Caps Lock, "G" sem Shift ainda agrupa. Vale só no modo, com a caixa de medidas vazia (como `ferramenta_da_letra`).
#[derive(Debug, PartialEq, Eq)]
pub enum ComandoDeGrupo {
    Agrupar,
    Desagrupar,
}

pub fn comando_de_grupo(sessao: &Sessao, texto: &str, shift: bool) -> Option<ComandoDeGrupo> {
    if sessao.editando_livre().is_none()
        || sessao
            .caixa_de_medidas_livre()
            .is_some_and(|t| !t.is_empty())
    {
        return None;
    }
    match texto {
        "g" | "G" if shift => Some(ComandoDeGrupo::Desagrupar),
        "g" | "G" => Some(ComandoDeGrupo::Agrupar),
        _ => None,
    }
}

/// Executa o comando de grupo na sessão: o Agrupar ou o Desagrupar da escolha, com a frase que a sessão deixa.
pub fn executar_comando_de_grupo(sessao: &mut Sessao, c: ComandoDeGrupo) {
    match c {
        ComandoDeGrupo::Agrupar => sessao.agrupar_escolhidos_livres(),
        ComandoDeGrupo::Desagrupar => sessao.desagrupar_escolhidos_livres(),
    }
}

/// Uma tecla com a vista em foco, no modo de edição. Com a fita ativa, setas travam eixos (direita X, esquerda Y,
/// cima Z; a mesma seta de novo ou baixo solta), dígitos e m, cm, mm vão para a caixa do rodapé, e Enter aplica a
/// medida. Com Selecionar, as setas e os dígitos não são do modo: seguem o roteamento de sempre, e nada fica
/// travado nem digitado sem servir para nada. Delete apaga o dígito da medida; sem medida, com Selecionar, apaga o que
/// está escolhido (num passo só, B5). Backspace e Delete com outra ferramenta, sem medida, não fazem nada: a tecla é
/// do modo e nunca apaga o objeto atrás dela. `true` se a tecla é do modo.
pub fn tecla(sessao: &mut Sessao, texto: &str) -> bool {
    if sessao.editando_livre().is_none() {
        return false;
    }
    let fita = sessao.ferramenta() == Ferramenta::FitaMetrica;
    // Linha, retângulo, círculo e puxar: a caixa do rodapé é do passo da ferramenta (B1). Com texto, a tecla é da caixa.
    let forma = matches!(
        sessao.ferramenta(),
        Ferramenta::Linha
            | Ferramenta::Retangulo
            | Ferramenta::Circulo
            | Ferramenta::Puxar
            | Ferramenta::Offset
            | Ferramenta::Mover
            | Ferramenta::Girar
            | Ferramenta::Escala
    );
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
        if !fita && !forma {
            return false;
        }
        match eixo {
            Some(eixo) => sessao.alternar_trava_na_edicao(eixo),
            None => sessao.soltar_trava_na_edicao(),
        }
    } else if texto == "\n" || texto == "\r" {
        if forma {
            sessao.enter_de_desenho();
        } else if caixa_tem_texto {
            let _ = sessao.fita_enter();
        }
    } else if texto == "\u{8}" || texto == "\u{7f}" {
        if caixa_tem_texto {
            sessao.fita_apagar();
        } else if texto == "\u{7f}" && sessao.ferramenta() == Ferramenta::Selecionar {
            sessao.apagar_escolhidos_livres();
        }
    } else {
        let mut chars = texto.chars();
        let Some(c) = chars.next().filter(|_| chars.next().is_none()) else {
            return false;
        };
        if forma {
            // Tecla de controle (Esc) não é da caixa: vai para o Esc, que limpa a caixa antes de soltar a face (B3).
            if c.is_control() {
                return false;
            }
            // Com texto na caixa, toda letra, `;` e espaço são dela (o que não cabe, a caixa ignora). Sem texto,
            // só o começo de um número é: a letra é atalho de ferramenta (L, R, C, E) e o espaço é o de Selecionar.
            let numero = c.is_ascii_digit() || matches!(c, ',' | '.' | '-' | '+');
            if !caixa_tem_texto && !numero {
                return false;
            }
            sessao.fita_digitar(c);
            return true;
        }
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
pub(crate) mod testes {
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
    fn juntar_no_painel_pede_duas_faces_e_o_modo_aberto() {
        assert!(!juntar_no_painel(true, 1), "uma face só não junta");
        assert!(!juntar_no_painel(true, 0), "sem escolha, não");
        assert!(juntar_no_painel(true, 2));
        assert!(!juntar_no_painel(false, 2), "com operação no meio, não");
    }

    #[test]
    fn comando_de_grupo_decide_pelo_shift_e_so_no_modo() {
        let (mut s, _) = sessao_com_caixa();
        assert_eq!(comando_de_grupo(&s, "g", false), None, "fora do modo");
        assert!(entrar_pelo_botao(&mut s), "entra no modo");
        assert_eq!(
            comando_de_grupo(&s, "g", false),
            Some(ComandoDeGrupo::Agrupar)
        );
        assert_eq!(
            comando_de_grupo(&s, "G", false),
            Some(ComandoDeGrupo::Agrupar),
            "com Caps Lock, G sem Shift agrupa"
        );
        assert_eq!(
            comando_de_grupo(&s, "G", true),
            Some(ComandoDeGrupo::Desagrupar)
        );
        assert_eq!(
            comando_de_grupo(&s, "g", true),
            Some(ComandoDeGrupo::Desagrupar)
        );
        assert_eq!(
            comando_de_grupo(&s, "l", false),
            None,
            "outra letra não é comando"
        );
        s.fita_definir_texto("250");
        assert_eq!(
            comando_de_grupo(&s, "g", false),
            None,
            "com texto na caixa, não"
        );
    }

    #[test]
    fn g_com_uma_face_escolhida_agrupa_e_shift_g_desfaz() {
        // G agrupa a face escolhida; Shift + G desfaz o grupo. A caixa é a de `sessao_com_caixa`, sem medida na caixa.
        let (mut s, item) = sessao_com_caixa();
        let editor::Item::ModeloLivre(id) = item else {
            unreachable!()
        };
        s.definir_viewport(1000.0, 800.0);
        s.entrar_na_edicao_livre(id).expect("entrar");
        s.enquadrar_selecao();
        s.definir_ferramenta(Ferramenta::Selecionar);
        // Depois de enquadrar, o centro da vista é uma face da caixa.
        s.clicar_na_edicao_livre((500.0, 400.0), editor::Modificadores::default(), 1);
        assert_eq!(s.escolhidos_livres().len(), 1, "uma face escolhida");
        assert_eq!(
            comando_de_grupo(&s, "g", false),
            Some(ComandoDeGrupo::Agrupar)
        );
        let c = comando_de_grupo(&s, "g", false).expect("G agrupa");
        executar_comando_de_grupo(&mut s, c);
        assert_eq!(s.mensagem(), "Grupo criado com 1 peça inteira.");
        let c = comando_de_grupo(&s, "G", true).expect("Shift + G desagrupa");
        executar_comando_de_grupo(&mut s, c);
        assert_eq!(s.mensagem(), "Grupo desfeito.");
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
    fn delete_sem_escolha_avisa_e_nao_apaga_o_objeto() {
        let (mut s, item) = sessao_com_caixa();
        let id = match item {
            editor::Item::ModeloLivre(id) => id,
            _ => unreachable!(),
        };
        s.entrar_na_edicao_livre(id).expect("entrar");
        assert!(tecla(&mut s, "\u{7f}"));
        assert!(
            s.status().contains("Nada escolhido para apagar"),
            "{}",
            s.status()
        );
        assert!(s.editando_livre().is_some(), "o Delete não sai do modo");
        assert!(
            s.projeto().modelos_livres().obter(id).is_some(),
            "nada escolhido: o objeto continua no projeto"
        );
    }

    #[test]
    fn backspace_e_delete_com_ferramenta_de_desenho_nao_fazem_nada() {
        let (mut s, item) = sessao_com_caixa();
        let editor::Item::ModeloLivre(id) = item else {
            unreachable!()
        };
        s.entrar_na_edicao_livre(id).expect("entrar");
        s.definir_ferramenta(Ferramenta::Linha);
        let status = s.status().to_owned();
        assert!(tecla(&mut s, "\u{8}"), "é do modo, e não sai dele");
        assert!(tecla(&mut s, "\u{7f}"));
        assert_eq!(s.status(), status, "sem mensagem nova");
        assert!(s.editando_livre().is_some());
        assert_eq!(s.ferramenta(), Ferramenta::Linha);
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

    #[test]
    fn letras_de_ferramenta_so_no_modo_e_com_a_caixa_vazia() {
        let (mut s, item) = sessao_com_caixa();
        let editor::Item::ModeloLivre(id) = item else {
            unreachable!()
        };
        assert_eq!(ferramenta_da_letra(&s, "l"), None, "fora do modo");
        assert_eq!(ferramenta_da_letra(&s, "m"), None, "fora do modo");
        assert_eq!(ferramenta_da_letra(&s, "q"), None, "fora do modo");
        assert_eq!(ferramenta_da_letra(&s, "S"), None, "fora do modo");
        assert_eq!(ferramenta_da_letra(&s, "b"), None, "fora do modo");
        assert_eq!(ferramenta_da_letra(&s, "B"), None, "fora do modo");
        s.entrar_na_edicao_livre(id).expect("entrar");
        assert_eq!(ferramenta_da_letra(&s, "L"), Some(Ferramenta::Linha));
        assert_eq!(ferramenta_da_letra(&s, "r"), Some(Ferramenta::Retangulo));
        assert_eq!(ferramenta_da_letra(&s, "C"), Some(Ferramenta::Circulo));
        assert_eq!(ferramenta_da_letra(&s, "e"), Some(Ferramenta::Borracha));
        assert_eq!(ferramenta_da_letra(&s, "P"), Some(Ferramenta::Puxar));
        assert_eq!(ferramenta_da_letra(&s, "F"), Some(Ferramenta::Offset));
        assert_eq!(ferramenta_da_letra(&s, "M"), Some(Ferramenta::Mover));
        assert_eq!(ferramenta_da_letra(&s, "m"), Some(Ferramenta::Mover));
        assert_eq!(ferramenta_da_letra(&s, "q"), Some(Ferramenta::Girar));
        assert_eq!(ferramenta_da_letra(&s, "Q"), Some(Ferramenta::Girar));
        assert_eq!(ferramenta_da_letra(&s, "s"), Some(Ferramenta::Escala));
        assert_eq!(ferramenta_da_letra(&s, "S"), Some(Ferramenta::Escala));
        assert_eq!(ferramenta_da_letra(&s, "b"), Some(Ferramenta::Pintar));
        assert_eq!(ferramenta_da_letra(&s, "B"), Some(Ferramenta::Pintar));
        assert_eq!(ferramenta_da_letra(&s, "x"), None);
        assert_eq!(
            ferramenta_da_letra(&s, "\u{13}"),
            None,
            "o Ctrl+S não é letra de ferramenta"
        );
        s.definir_ferramenta(Ferramenta::Retangulo);
        s.fita_definir_texto("600");
        assert_eq!(
            ferramenta_da_letra(&s, "c"),
            None,
            "com texto na caixa a letra é da caixa"
        );
        assert_eq!(
            ferramenta_da_letra(&s, "m"),
            None,
            "com texto na caixa, o m é unidade"
        );
        assert_eq!(
            ferramenta_da_letra(&s, "s"),
            None,
            "com texto na caixa, o s é da caixa"
        );
    }

    #[test]
    fn com_desenho_o_texto_da_caixa_consome_letras_e_ponto_e_virgula() {
        let (mut s, item) = sessao_com_caixa();
        let editor::Item::ModeloLivre(id) = item else {
            unreachable!()
        };
        s.entrar_na_edicao_livre(id).expect("entrar");
        s.definir_ferramenta(Ferramenta::Retangulo);
        assert!(tecla(&mut s, "6"), "o começo de um número é da caixa");
        assert!(tecla(&mut s, "0"));
        assert!(tecla(&mut s, ";"), "o ponto e vírgula separa as medidas");
        assert!(tecla(&mut s, "4"));
        assert!(tecla(&mut s, "m"), "com texto, a letra é consumida");
        assert!(tecla(&mut s, " "), "com texto, o espaço é da caixa");
        assert_eq!(s.caixa_de_medidas_livre(), Some("60;4m "));
        assert!(tecla(&mut s, "r"), "com texto na caixa, a letra é da caixa");
        s.fita_definir_texto("");
        assert!(!tecla(&mut s, "r"), "com caixa vazia, a letra é atalho");
    }

    #[test]
    fn com_puxar_o_numero_vai_para_a_caixa_e_a_letra_p_escolhe_a_ferramenta() {
        // C4: os dígitos e o sinal chegam à caixa do rodapé com o Puxar; a letra P é o atalho dele com a caixa vazia.
        let (mut s, item) = sessao_com_caixa();
        let editor::Item::ModeloLivre(id) = item else {
            unreachable!()
        };
        s.entrar_na_edicao_livre(id).expect("entrar");
        assert_eq!(ferramenta_da_letra(&s, "p"), Some(Ferramenta::Puxar));
        s.definir_ferramenta(Ferramenta::Puxar);
        assert_eq!(s.ferramenta(), Ferramenta::Puxar);
        assert!(tecla(&mut s, "1"), "o começo de um número é da caixa");
        assert!(tecla(&mut s, "0"));
        assert!(tecla(&mut s, "0"));
        assert!(tecla(&mut s, "-"), "o sinal entra na caixa");
        assert_eq!(s.caixa_de_medidas_livre(), Some("100-"));
        assert!(tecla(&mut s, "\n"), "o Enter é do modo");
        assert!(
            s.status()
                .contains("Clique na face antes de digitar a distância"),
            "{}",
            s.status()
        );
        assert_eq!(
            s.caixa_de_medidas_livre(),
            Some("100-"),
            "sem face pega, o número segue na caixa"
        );
        assert_eq!(
            ferramenta_da_letra(&s, "r"),
            None,
            "com a caixa com texto, a letra é da caixa"
        );
    }

    #[test]
    fn com_mover_o_numero_vai_para_a_caixa_e_a_letra_m_escolhe_a_ferramenta() {
        // Molde do Puxar (C9): dígitos e unidade chegam à caixa; com a caixa com texto, o m é unidade ("500 mm").
        let (mut s, item) = sessao_com_caixa();
        let editor::Item::ModeloLivre(id) = item else {
            unreachable!()
        };
        s.entrar_na_edicao_livre(id).expect("entrar");
        s.definir_ferramenta(Ferramenta::Mover);
        assert!(tecla(&mut s, "5"), "o começo de um número é da caixa");
        assert!(tecla(&mut s, "0"));
        assert!(tecla(&mut s, "0"));
        assert!(tecla(&mut s, " "), "com texto, o espaço é da caixa");
        assert!(tecla(&mut s, "m"), "com texto, o m é unidade");
        assert!(tecla(&mut s, "m"));
        assert_eq!(s.caixa_de_medidas_livre(), Some("500 mm"));
        assert_eq!(
            s.ferramenta(),
            Ferramenta::Mover,
            "a ferramenta segue Mover"
        );
    }

    #[test]
    fn com_mover_seta_trava_x_delete_sem_texto_nao_apaga_e_enter_sem_partida_avisa() {
        let (mut s, item) = sessao_com_caixa();
        let editor::Item::ModeloLivre(id) = item else {
            unreachable!()
        };
        s.entrar_na_edicao_livre(id).expect("entrar");
        s.definir_ferramenta(Ferramenta::Mover);
        assert!(tecla(&mut s, &seta(Key::RightArrow)));
        assert_eq!(
            s.trava_livre(),
            Some(EixoMundo::X),
            "a seta direita trava X"
        );
        assert!(tecla(&mut s, "\u{7f}"), "o Delete é do modo");
        assert!(
            s.editando_livre().is_some(),
            "o Delete com o Mover não pode sair do modo"
        );
        assert_eq!(
            s.caixa_de_medidas_livre().filter(|t| !t.is_empty()),
            None,
            "com a caixa vazia, o Delete não escreve nada"
        );
        assert!(tecla(&mut s, "\n"), "o Enter é do modo");
        assert!(
            s.status()
                .contains("Clique no ponto de partida antes de digitar a distância."),
            "{}",
            s.status()
        );
    }

    #[test]
    fn com_mover_delete_nao_apaga_o_que_esta_escolhido() {
        // C9: o Delete com o Mover ativo não apaga nada, nem com a escolha feita antes no Selecionar.
        let (mut s, item) = sessao_com_caixa();
        let editor::Item::ModeloLivre(id) = item else {
            unreachable!()
        };
        s.definir_viewport(1000.0, 800.0);
        s.entrar_na_edicao_livre(id).expect("entrar");
        s.enquadrar_selecao();
        s.selecionar_caixa_na_edicao(
            (0.0, 0.0),
            (1000.0, 800.0),
            editor::Modificadores::default(),
        );
        let escolhidos = s.escolhidos_livres();
        assert!(!escolhidos.is_empty(), "nada ficou escolhido");
        let versao = s.versao_do_projeto();
        s.definir_ferramenta(Ferramenta::Mover);
        assert!(tecla(&mut s, "\u{7f}"), "o Delete é do modo");
        assert!(tecla(&mut s, "\u{8}"), "o Backspace é do modo");
        assert_eq!(s.versao_do_projeto(), versao, "o Delete apagou");
        assert_eq!(s.escolhidos_livres(), escolhidos, "a escolha mudou");
        assert_eq!(s.ferramenta(), Ferramenta::Mover);
    }

    #[test]
    fn com_girar_e_escala_o_numero_vai_para_a_caixa_e_as_setas_travam_z() {
        // Molde do Mover (C9): o sinal e os dígitos chegam à caixa; com texto, a letra s é da caixa e não troca a
        // ferramenta; a seta para cima trava Z nas duas.
        let (mut s, item) = sessao_com_caixa();
        let editor::Item::ModeloLivre(id) = item else {
            unreachable!()
        };
        s.entrar_na_edicao_livre(id).expect("entrar");
        s.definir_ferramenta(Ferramenta::Girar);
        assert!(tecla(&mut s, "-"), "o sinal começa o número");
        assert!(tecla(&mut s, "3"));
        assert!(tecla(&mut s, "0"));
        assert_eq!(s.caixa_de_medidas_livre(), Some("-30"));
        assert_eq!(s.ferramenta(), Ferramenta::Girar);
        s.esc_na_edicao_livre();
        s.definir_ferramenta(Ferramenta::Escala);
        for texto in ["3", "0", "0", "m", "m"] {
            assert!(tecla(&mut s, texto), "{texto}");
        }
        assert_eq!(s.caixa_de_medidas_livre(), Some("300mm"));
        assert_eq!(
            ferramenta_da_letra(&s, "s"),
            None,
            "com texto, o s é da caixa"
        );
        assert_eq!(s.ferramenta(), Ferramenta::Escala);
        for ferramenta in [Ferramenta::Girar, Ferramenta::Escala] {
            let (mut s, item) = sessao_com_caixa();
            let editor::Item::ModeloLivre(id) = item else {
                unreachable!()
            };
            s.entrar_na_edicao_livre(id).expect("entrar");
            s.definir_ferramenta(ferramenta);
            assert!(tecla(&mut s, &seta(Key::UpArrow)));
            assert_eq!(s.trava_livre(), Some(EixoMundo::Z), "{ferramenta:?}");
        }
    }

    #[test]
    fn com_girar_e_escala_delete_nao_apaga_o_que_esta_escolhido() {
        // Molde do Mover (C9): o Delete com o Girar ou a Escala ativa não apaga nada, nem com a escolha feita antes.
        for ferramenta in [Ferramenta::Girar, Ferramenta::Escala] {
            let (mut s, item) = sessao_com_caixa();
            let editor::Item::ModeloLivre(id) = item else {
                unreachable!()
            };
            s.definir_viewport(1000.0, 800.0);
            s.entrar_na_edicao_livre(id).expect("entrar");
            s.enquadrar_selecao();
            s.selecionar_caixa_na_edicao(
                (0.0, 0.0),
                (1000.0, 800.0),
                editor::Modificadores::default(),
            );
            let escolhidos = s.escolhidos_livres();
            assert!(!escolhidos.is_empty(), "nada ficou escolhido");
            let versao = s.versao_do_projeto();
            s.definir_ferramenta(ferramenta);
            assert!(tecla(&mut s, "\u{7f}"), "o Delete é do modo");
            assert!(tecla(&mut s, "\u{8}"), "o Backspace é do modo");
            assert_eq!(
                s.versao_do_projeto(),
                versao,
                "{ferramenta:?}: o Delete apagou"
            );
            assert_eq!(s.escolhidos_livres(), escolhidos, "a escolha mudou");
            assert_eq!(s.ferramenta(), ferramenta);
        }
    }

    #[test]
    fn esc_com_numero_na_caixa_nao_vai_para_a_caixa_e_so_limpa_a_caixa() {
        // B3 (C7): o Esc não é texto da caixa (a tecla volta para quem trata o Esc), e a primeira camada só limpa a caixa,
        // nas quatro ferramentas de forma. A ferramenta segue a mesma.
        let (mut s, item) = sessao_com_caixa();
        let editor::Item::ModeloLivre(id) = item else {
            unreachable!()
        };
        s.entrar_na_edicao_livre(id).expect("entrar");
        for ferramenta in [
            Ferramenta::Linha,
            Ferramenta::Retangulo,
            Ferramenta::Circulo,
            Ferramenta::Puxar,
            Ferramenta::Offset,
            Ferramenta::Mover,
            Ferramenta::Girar,
            Ferramenta::Escala,
        ] {
            s.definir_ferramenta(ferramenta);
            assert!(tecla(&mut s, "1"));
            assert!(tecla(&mut s, "0"));
            assert!(
                !tecla(&mut s, "\u{1b}"),
                "{ferramenta:?}: o Esc é do modo, não da caixa"
            );
            assert_eq!(s.caixa_de_medidas_livre(), Some("10"), "{ferramenta:?}");
            s.esc_na_edicao_livre();
            assert!(
                s.caixa_de_medidas_livre().is_none_or(|t| t.is_empty()),
                "{ferramenta:?}: a caixa ficou"
            );
            assert_eq!(
                s.ferramenta(),
                ferramenta,
                "{ferramenta:?}: trocou de ferramenta"
            );
        }
    }

    #[test]
    fn setas_travam_o_eixo_tambem_com_as_ferramentas_de_desenho() {
        let (mut s, item) = sessao_com_caixa();
        let editor::Item::ModeloLivre(id) = item else {
            unreachable!()
        };
        s.entrar_na_edicao_livre(id).expect("entrar");
        s.definir_ferramenta(Ferramenta::Linha);
        assert!(tecla(&mut s, &seta(Key::UpArrow)));
        assert_eq!(s.trava_livre(), Some(EixoMundo::Z));
    }

    /// Projeto com "Tinta B" e "Tinta A", inseridos nessa ordem. A lista do Pintar sai por nome: "Tinta A" primeiro.
    pub(crate) fn sessao_com_dois_materiais() -> Sessao {
        use modelo::{Material, Medida, Projeto, TipoMaterial};
        fn material(nome: &str, cor: [u8; 3]) -> Material {
            Material {
                nome: nome.into(),
                codigo: nome.into(),
                revisao: 1,
                codigos_externos: Default::default(),
                tipo: TipoMaterial::Chapa {
                    espessura: Medida::de_decimos(180),
                    comprimento: Medida::de_decimos(27500),
                    largura: Medida::de_decimos(18500),
                    tem_veio: false,
                    refilo: Medida::ZERO,
                },
                cor: Some(cor),
                textura: None,
                aparencia: None,
            }
        }
        let mut p = Projeto::novo("Teste");
        p.transacao("materiais", |tx| {
            tx.inserir(material("Tinta B", [200, 100, 50]));
            tx.inserir(material("Tinta A", [10, 20, 30]));
            Ok(())
        })
        .expect("materiais");
        Sessao::com_projeto(p)
    }

    /// O painel do Pintar nos casos vazio, sem material, material ativo e projeto sem materiais (P9b).
    #[test]
    fn painel_do_balde_cobre_vazio_sem_material_material_ativo_e_projeto_sem_materiais() {
        let vazio = Sessao::nova();
        let (linhas, texto) = painel_do_balde(&vazio);
        assert_eq!(linhas.len(), 1, "só Sem material");
        assert_eq!(linhas[0].nome, "Sem material");
        assert_eq!(texto, "O projeto ainda não tem materiais.");

        let mut s = sessao_com_dois_materiais();
        let (linhas, texto) = painel_do_balde(&s);
        assert_eq!(
            linhas.iter().map(|l| l.nome.as_str()).collect::<Vec<_>>(),
            ["Sem material", "Tinta A", "Tinta B"],
            "por nome"
        );
        assert!(linhas[0].sem && !linhas[1].sem);
        assert!(linhas.iter().all(|l| !l.ativo), "balde vazio");
        assert_eq!(texto, "Nenhum: escolha um na lista.");

        s.escolher_no_balde(Balde::SemMaterial);
        let (linhas, texto) = painel_do_balde(&s);
        assert!(linhas[0].ativo && !linhas[1].ativo);
        assert_eq!(texto, "Sem material: tira a pintura.");

        let id_b = s.materiais_para_pintar()[1].id;
        s.escolher_no_balde(Balde::Material(id_b));
        let (linhas, texto) = painel_do_balde(&s);
        assert!(!linhas[0].ativo && !linhas[1].ativo && linhas[2].ativo);
        assert_eq!(texto, "Tinta B");
        assert_eq!(linhas[2].cor, [200, 100, 50]);
    }

    /// Prova de fonte (G4b): o painel preenche e limpa o grupo aberto e o botão Abrir; fora do modo, nada fica.
    #[test]
    fn painel_preenche_e_limpa_o_grupo_aberto() {
        let codigo = include_str!("edicao_livre_ui.rs");
        let inicio = codigo
            .find("fn espelhar_painel(")
            .expect("espelhar_painel existe");
        let resto = &codigo[inicio..];
        let corpo = &resto[..resto.find("\n}\n").expect("fim de espelhar_painel")];
        for trecho in [
            "ui.set_grupo_aberto_texto(aberto.into());",
            "ui.set_pode_abrir_grupo(painel.pode_abrir_grupo);",
            "ui.set_grupo_aberto_texto(\"\".into());",
            "ui.set_pode_abrir_grupo(false);",
        ] {
            assert!(corpo.contains(trecho), "espelhar_painel não tem `{trecho}`");
        }
    }
}
