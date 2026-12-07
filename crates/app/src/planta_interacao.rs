//! Testes da aba Planta com teclado e mouse (etapa 5D-2): a linha de comando na tela, o roteamento
//! das teclas, o clique ligado ao comando ativo, os modos, os botões e o desfazer. Tudo sem janela,
//! pelos mesmos eventos que a janela emite ([`crate::planta_teste::Mesa`]).

use editor::Modificadores;
use editor::planta::{Ferramenta2D, ModoAlternavel};
use modelo::{Forma2D, Projeto};
use slint::platform::Key;

use crate::planta_botoes;
use crate::planta_teste::{Mesa, perto, ponto};
use crate::teclado::{AtalhoDeArquivo, Destino};

fn mesa() -> Mesa {
    Mesa::com_projeto(Projeto::novo("Planta"))
}

fn tecla_de(k: Key) -> String {
    char::from(k).to_string()
}

fn modo(m: &mut Mesa, i: usize) -> bool {
    m.quadro().rotulos.modos[i]
}

#[test]
fn letras_e_numeros_vao_para_o_campo_e_enter_executa_o_comando() {
    let mut m = mesa();
    assert_eq!(m.prompt(), "Comando:");
    m.escrever("L");
    assert_eq!(m.campo, "L", "a letra vai para a linha de comando");
    assert_eq!(m.sessao.planta().linha_de_comando().historico().len(), 0);
    m.enter();
    assert_eq!(m.campo, "", "Enter manda e limpa o campo");
    let r = m.quadro().rotulos;
    assert!(r.prompt.contains("Primeiro ponto"), "{:?}", r.prompt);
    assert!(!r.comando.is_empty(), "o comando em andamento tem nome");
    // O eco do que foi digitado e o pedido estão nas mensagens.
    let linhas: Vec<&str> = r.linhas.iter().map(|l| l.texto.as_str()).collect();
    assert!(
        linhas.iter().any(|l| l.contains("Comando: L")),
        "{linhas:?}"
    );
    assert!(
        r.linhas
            .iter()
            .any(|l| l.tipo == 1 && l.texto.contains("Primeiro ponto")),
        "o pedido sai como tipo 1"
    );
    // Esc cancela e volta a "Comando:".
    m.esc();
    assert_eq!(m.prompt(), "Comando:");
    assert_eq!(m.quadro().rotulos.comando, "");
}

#[test]
fn clique_esquerdo_marca_pontos_e_enter_grava_a_linha() {
    let mut m = mesa();
    m.digitar("L");
    m.clicar(ponto(0.0, 0.0));
    assert!(m.prompt().contains("Próximo ponto"), "{}", m.prompt());
    m.clicar(ponto(1000.0, 0.0));
    m.clicar(ponto(1000.0, 800.0));
    // Nada gravado ainda (Enter fecha o comando).
    assert_eq!(m.linhas().len(), 0);
    m.enter();
    let ls = m.linhas();
    assert_eq!(ls.len(), 2, "{}", m.mensagens());
    assert!(perto(ls[0].0, ponto(0.0, 0.0)));
    assert!(perto(ls[0].1, ponto(1000.0, 0.0)));
    assert!(perto(ls[1].1, ponto(1000.0, 800.0)));
    assert_eq!(m.passos_de_desfazer(), 1, "um comando, um passo");
}

#[test]
fn o_clique_manda_o_ponto_capturado_e_o_marcador_aparece() {
    let mut m = mesa();
    m.digitar_tudo(&["L", "0,0", "2000,0", ""]);
    assert_eq!(m.linhas().len(), 1);
    // Nova linha: o mouse chega perto da ponta (a 2 pixels) e o marcador da captura aparece.
    m.digitar("L");
    let (x, y) = m.px(ponto(2000.0, 0.0));
    m.planta.ponteiro(
        &mut m.sessao,
        3,
        2,
        x + 2.0,
        y - 2.0,
        Modificadores::NENHUM,
        std::time::Instant::now(),
    );
    let q = m.sessao.planta_com(|p, mundo| p.quadro(mundo));
    let marcador = q.marcador.expect("a captura acha a ponta da linha");
    assert!(perto(marcador.ponto, ponto(2000.0, 0.0)), "{marcador:?}");
    // O clique ao lado marca o ponto **capturado**, não o do pixel.
    m.planta.ponteiro(
        &mut m.sessao,
        0,
        0,
        x + 2.0,
        y - 2.0,
        Modificadores::NENHUM,
        std::time::Instant::now(),
    );
    m.planta.ponteiro(
        &mut m.sessao,
        0,
        1,
        x + 2.0,
        y - 2.0,
        Modificadores::NENHUM,
        std::time::Instant::now(),
    );
    m.digitar_tudo(&["@0,500", ""]);
    let ls = m.linhas();
    assert_eq!(ls.len(), 2, "{}", m.mensagens());
    assert!(perto(ls[1].0, ponto(2000.0, 0.0)), "{:?}", ls[1]);
}

#[test]
fn o_botao_direito_e_enter_com_comando_ativo() {
    let mut m = mesa();
    m.digitar("L");
    m.clicar(ponto(0.0, 0.0));
    m.clicar(ponto(1500.0, 0.0));
    assert_eq!(m.linhas().len(), 0);
    m.clicar_direito(ponto(1500.0, 300.0));
    assert_eq!(m.linhas().len(), 1, "{}", m.mensagens());
    assert_eq!(m.prompt(), "Comando:");
    // Sem comando, o direito não faz nada no desenho.
    m.clicar_direito(ponto(100.0, 100.0));
    assert_eq!(m.linhas().len(), 1);
}

#[test]
fn espaco_e_enter_vazios_repetem_o_ultimo_comando() {
    let mut m = mesa();
    m.digitar_tudo(&["L", "0,0", "1000,0", ""]);
    assert_eq!(m.prompt(), "Comando:");
    // Espaço com a linha vazia: repete o LINE.
    let d = m.tecla(" ", false, false);
    assert_eq!(d, Destino::Planta(editor::planta::TeclaDeComando::Espaco));
    assert!(m.prompt().contains("Primeiro ponto"), "{}", m.prompt());
    assert!(m.mensagens().contains("Repetindo"), "{}", m.mensagens());
    m.esc();
    // Enter com a linha vazia também.
    m.enter();
    assert!(m.prompt().contains("Primeiro ponto"));
    m.esc();
    // Espaço depois de digitar manda a linha (como o Enter).
    m.escrever("C");
    m.tecla(" ", false, false);
    assert!(
        m.prompt().to_lowercase().contains("centro"),
        "{}",
        m.prompt()
    );
}

#[test]
fn circulo_retangulo_mover_e_apagar_funcionam_na_tela() {
    let mut m = mesa();
    // C: o centro por clique e o raio digitado.
    m.digitar("C");
    m.clicar(ponto(0.0, 0.0));
    m.digitar("400");
    let circulos = || {
        m.entidades()
            .iter()
            .filter(|e| matches!(e.forma, Forma2D::Circulo(_)))
            .count()
    };
    assert_eq!(circulos(), 1, "{}", m.mensagens());
    // REC: os dois cantos por clique.
    m.digitar("REC");
    m.clicar(ponto(1000.0, 500.0));
    m.clicar(ponto(1800.0, 900.0));
    let rects = m
        .entidades()
        .iter()
        .filter(|e| matches!(e.forma, Forma2D::Polilinha(_)))
        .count();
    assert_eq!(rects, 1, "{}", m.mensagens());
    assert_eq!(m.entidades().len(), 2);
    // M: clica no retângulo (selecionando), o comando, o ponto base e o destino.
    m.clicar(ponto(1400.0, 500.0));
    assert!(m.sessao.planta().tem_selecao());
    m.digitar("M");
    m.enter();
    assert!(m.prompt().contains("base"), "{}", m.prompt());
    m.clicar(ponto(1000.0, 500.0));
    m.clicar(ponto(1000.0, 1500.0));
    let todas = m.entidades();
    let Forma2D::Polilinha(p) = &todas
        .iter()
        .find(|e| matches!(e.forma, Forma2D::Polilinha(_)))
        .unwrap()
        .forma
    else {
        unreachable!()
    };
    let ys: Vec<f64> = p.vertices.iter().map(|v| v.y).collect();
    assert!(
        (ys.iter().cloned().fold(f64::INFINITY, f64::min) - 1500.0).abs() < 1e-6,
        "o retângulo subiu 1000 (base 500, destino 1500): {ys:?}"
    );
    // E: seleciona o círculo e apaga (Enter termina a seleção).
    m.clicar(ponto(400.0, 0.0));
    m.digitar("E");
    assert_eq!(
        m.entidades()
            .iter()
            .filter(|e| matches!(e.forma, Forma2D::Circulo(_)))
            .count(),
        0,
        "{}",
        m.mensagens()
    );
    assert_eq!(m.entidades().len(), 1);
}

#[test]
fn delete_apaga_a_selecao_com_a_linha_vazia_e_edita_o_texto_com_a_linha_cheia() {
    let mut m = mesa();
    m.digitar_tudo(&["L", "0,0", "1000,0", ""]);
    m.clicar(ponto(500.0, 0.0));
    assert!(m.sessao.planta().tem_selecao());
    // Com texto no campo, o Delete é do campo (não apaga o desenho).
    m.escrever("xy");
    let d = m.tecla(&tecla_de(Key::Delete), false, false);
    assert_eq!(d, Destino::CampoDeTexto);
    assert_eq!(m.linhas().len(), 1);
    m.esc();
    assert_eq!(m.campo, "");
    // Esc também limpou a seleção; seleciona de novo e apaga com o campo vazio.
    m.clicar(ponto(500.0, 0.0));
    m.tecla(&tecla_de(Key::Delete), false, false);
    assert_eq!(m.linhas().len(), 0, "{}", m.mensagens());
}

#[test]
fn setas_percorrem_o_historico_digitado() {
    let mut m = mesa();
    m.digitar("L");
    m.esc();
    m.digitar("C");
    m.esc();
    assert_eq!(m.campo, "");
    m.tecla(&tecla_de(Key::UpArrow), false, false);
    assert_eq!(m.campo, "C");
    m.tecla(&tecla_de(Key::UpArrow), false, false);
    assert_eq!(m.campo, "L");
    m.tecla(&tecla_de(Key::DownArrow), false, false);
    assert_eq!(m.campo, "C");
    m.tecla(&tecla_de(Key::DownArrow), false, false);
    assert_eq!(m.campo, "", "passou do último: campo vazio");
    // Enter no texto do histórico executa.
    m.tecla(&tecla_de(Key::UpArrow), false, false);
    m.enter();
    assert!(
        m.prompt().to_lowercase().contains("centro"),
        "{}",
        m.prompt()
    );
}

#[test]
fn esc_limpa_o_campo_cancela_o_comando_e_descarta_o_que_nao_foi_gravado() {
    let mut m = mesa();
    m.digitar("L");
    m.clicar(ponto(0.0, 0.0));
    m.clicar(ponto(500.0, 0.0));
    m.escrever("12");
    m.esc();
    assert_eq!(m.campo, "");
    assert_eq!(m.prompt(), "Comando:");
    assert_eq!(m.linhas().len(), 0, "a linha não foi gravada");
}

#[test]
fn ctrl_z_e_ctrl_y_um_passo_por_comando_mesmo_com_texto_no_campo() {
    let mut m = mesa();
    m.digitar_tudo(&["L", "0,0", "1000,0", ""]);
    m.digitar_tudo(&["C", "0,0", "300"]);
    assert_eq!(m.entidades().len(), 2);
    m.escrever("abc");
    m.ctrl("z");
    assert_eq!(m.entidades().len(), 1, "o círculo saiu: {}", m.mensagens());
    assert_eq!(m.campo, "abc", "o campo não é tocado");
    m.ctrl("z");
    assert_eq!(m.entidades().len(), 0);
    assert!(m.mensagens().contains("Desfeito"));
    m.ctrl("y");
    assert_eq!(m.entidades().len(), 1);
    m.tecla("Z", true, true); // Ctrl+Shift+Z também refaz
    assert_eq!(m.entidades().len(), 2);
    // Sem mais o que refazer: o aviso.
    m.ctrl("y");
    assert!(m.mensagens().contains("Não há o que refazer"));
}

#[test]
fn as_teclas_de_funcao_alternam_os_modos_e_ortogonal_e_polar_se_excluem() {
    let mut m = mesa();
    // Ordem dos modos na barra: ORTO, POLAR, CAPTURA, GRADE, SALTO, DIN.
    let antes = m.quadro().rotulos.modos;
    m.tecla(&tecla_de(Key::F8), false, false);
    assert_ne!(modo(&mut m, 0), antes[0], "F8: ORTO");
    // Ligar o polar desliga o ortogonal.
    let orto = modo(&mut m, 0);
    m.tecla(&tecla_de(Key::F10), false, false);
    let r = m.quadro().rotulos.modos;
    assert!(r[1], "F10: POLAR ligou");
    assert!(!r[0] || !orto, "ortogonal e polar não ficam juntos: {r:?}");
    m.tecla(&tecla_de(Key::F3), false, false);
    assert_ne!(modo(&mut m, 2), antes[2], "F3: CAPTURA");
    m.tecla(&tecla_de(Key::F7), false, false);
    assert_ne!(modo(&mut m, 3), antes[3], "F7: GRADE");
    m.tecla(&tecla_de(Key::F9), false, false);
    assert_ne!(modo(&mut m, 4), antes[4], "F9: SALTO");
    m.tecla(&tecla_de(Key::F12), false, false);
    assert_ne!(modo(&mut m, 5), antes[5], "F12: DIN");
    assert!(m.mensagens().contains("Grade"), "{}", m.mensagens());
}

#[test]
fn os_botoes_de_modo_alternam_como_as_teclas() {
    let mut m = mesa();
    for (i, (modo_alt, _, _)) in planta_botoes::MODOS.iter().enumerate() {
        let antes = m.sessao.planta().modo_ligado(*modo_alt);
        assert!(m.planta.alternar_modo(&mut m.sessao, i));
        assert_ne!(
            m.sessao.planta().modo_ligado(*modo_alt),
            antes,
            "{modo_alt:?}"
        );
        assert_eq!(m.quadro().rotulos.modos[i], !antes);
    }
    assert!(!m.planta.alternar_modo(&mut m.sessao, 6), "fora da lista");
    let _ = ModoAlternavel::Rastreamento;
}

#[test]
fn a_entrada_dinamica_mostra_comprimento_e_angulo_junto_do_cursor() {
    let mut m = mesa();
    // Sem comando: nenhum campo.
    m.mover(ponto(500.0, 500.0));
    assert!(m.quadro().rotulos.campos.is_empty());
    assert!(m.quadro().rotulos.cursor_px.is_some());
    m.digitar("L");
    m.clicar(ponto(0.0, 0.0));
    m.mover(ponto(3000.0, 0.0));
    let r = m.quadro().rotulos;
    assert_eq!(r.campos.len(), 2, "{:?}", r.campos);
    assert_eq!(r.campos[0].rotulo, "Comprimento");
    assert_eq!(r.campos[0].valor, "3.000 mm");
    assert_eq!(r.campos[1].rotulo, "Ângulo");
    assert_eq!(r.campos[1].valor, "0°");
    // F12 desliga: só a linha de comando.
    m.tecla(&tecla_de(Key::F12), false, false);
    assert!(m.quadro().rotulos.campos.is_empty());
}

#[test]
fn as_opcoes_do_pedido_viram_botoes_e_clicar_numa_e_digitar_a_letra() {
    let mut m = mesa();
    m.digitar("L");
    assert!(
        m.quadro().rotulos.opcoes.is_empty(),
        "primeiro ponto: sem opções"
    );
    m.clicar(ponto(0.0, 0.0));
    m.clicar(ponto(1000.0, 0.0));
    let opcoes = m.quadro().rotulos.opcoes;
    let desfazer = opcoes
        .iter()
        .find(|o| o.rotulo == "Desfazer")
        .expect("o LINE oferece Desfazer");
    assert_eq!(desfazer.letra, "D");
    // Clicar na opção é o mesmo que digitar a letra: o último ponto sai (o eco mostra a letra).
    m.planta.escolher_opcao(&mut m.sessao, &desfazer.letra);
    assert!(
        m.mensagens().contains("Próximo ponto ou [Desfazer]: D"),
        "{}",
        m.mensagens()
    );
    assert!(m.prompt().contains("Próximo ponto"), "{}", m.prompt());
}

#[test]
fn os_botoes_passam_pelo_mesmo_caminho_da_linha_de_comando() {
    let mut m = mesa();
    // Linha da paleta (índice 4).
    assert!(m.planta.acionar_desenhado(&mut m.sessao, 4));
    let r = m.quadro().rotulos;
    assert!(r.prompt.contains("Primeiro ponto"));
    assert!(r.desenhados[4].ativo, "o botão acende");
    assert!(!r.desenhados[0].ativo, "selecionar apaga");
    // Eco na linha de comando, como se digitado.
    assert!(m.mensagens().contains("Comando: L"), "{}", m.mensagens());
    // Outro botão cancela o comando e começa o dele.
    assert!(m.planta.acionar_desenhado(&mut m.sessao, 7));
    assert!(m.quadro().rotulos.desenhados[7].ativo);
    assert!(!m.quadro().rotulos.desenhados[4].ativo);
    // Selecionar (índice 0) cancela.
    assert!(m.planta.acionar_desenhado(&mut m.sessao, 0));
    let r = m.quadro().rotulos;
    assert_eq!(r.comando, "");
    assert!(r.desenhados[0].ativo);
    // Ferramentas só do 3D e fora da lista: nada.
    assert!(!m.planta.acionar_desenhado(&mut m.sessao, 14));
    assert!(!m.planta.acionar_extra(&mut m.sessao, 99));
}

#[test]
fn os_botoes_acendem_e_apagam_conforme_a_selecao() {
    let mut m = mesa();
    m.digitar_tudo(&["L", "0,0", "1000,0", ""]);
    let r = m.quadro().rotulos;
    assert!(!r.desenhados[8].habilitado, "mover precisa de seleção");
    assert!(!r.desenhados[1].habilitado, "apagar precisa de seleção");
    assert!(r.desenhados[4].habilitado && r.desenhados[2].habilitado);
    let extras = planta_botoes::extras();
    let i_unir = extras
        .iter()
        .position(|f| *f == Ferramenta2D::Unir)
        .unwrap();
    let i_aparar = extras
        .iter()
        .position(|f| *f == Ferramenta2D::Aparar)
        .unwrap();
    assert!(!r.extras[i_unir].habilitado);
    assert!(
        r.extras[i_aparar].habilitado,
        "aparar não precisa de seleção prévia"
    );
    m.clicar(ponto(500.0, 0.0));
    let r = m.quadro().rotulos;
    assert!(r.desenhados[8].habilitado && r.desenhados[1].habilitado);
    assert!(r.extras[i_unir].habilitado);
    // O botão "apagar" da paleta apaga a seleção (mesmo caminho do E).
    assert!(m.planta.acionar_desenhado(&mut m.sessao, 1));
    assert_eq!(m.linhas().len(), 0, "{}", m.mensagens());
}

#[test]
fn desfazer_e_refazer_da_barra_passam_pela_planta() {
    let mut m = mesa();
    m.digitar_tudo(&["L", "0,0", "1000,0", ""]);
    m.digitar_tudo(&["L", "0,500", "1000,500", ""]);
    assert_eq!(m.linhas().len(), 2);
    // Seleciona uma linha e desfaz pela barra: a seleção é posta em dia.
    m.clicar(ponto(500.0, 500.0));
    assert!(m.sessao.planta().tem_selecao());
    m.planta.desfazer(&mut m.sessao);
    assert_eq!(m.linhas().len(), 1);
    assert!(
        !m.sessao.planta().tem_selecao(),
        "a linha selecionada sumiu"
    );
    assert!(m.sessao.pode_refazer());
    m.planta.refazer(&mut m.sessao);
    assert_eq!(m.linhas().len(), 2);
    assert_eq!(m.passos_de_desfazer(), 2);
}

#[test]
fn os_atalhos_do_arquivo_passam_pela_planta_e_ctrl_w_e_o_ciclo_de_selecao() {
    let mut m = mesa();
    m.ctrl("s");
    m.ctrl("n");
    m.ctrl("o");
    m.tecla("S", true, true);
    assert_eq!(
        m.atalhos,
        vec![
            AtalhoDeArquivo::Salvar,
            AtalhoDeArquivo::Novo,
            AtalhoDeArquivo::Abrir,
            AtalhoDeArquivo::SalvarComo
        ]
    );
    m.ctrl("w");
    assert!(
        m.mensagens().contains("Ciclo de seleção"),
        "{}",
        m.mensagens()
    );
    assert_eq!(m.atalhos.len(), 4, "Ctrl+W não fecha o projeto na planta");
    // Ctrl+A seleciona tudo.
    m.digitar_tudo(&["L", "0,0", "1000,0", ""]);
    m.ctrl("a");
    assert!(m.sessao.planta().tem_selecao());
}

#[test]
fn o_texto_livre_leva_o_espaco_como_parte_do_texto() {
    let mut m = mesa();
    m.digitar("T");
    m.clicar(ponto(0.0, 0.0));
    // Altura e ângulo (Enter aceita os valores lembrados) até o pedido do texto.
    for _ in 0..3 {
        if m.sessao.planta().pedindo_texto() {
            break;
        }
        m.enter();
    }
    assert!(m.sessao.planta().pedindo_texto(), "{}", m.prompt());
    m.escrever("Sala de estar");
    assert_eq!(m.campo, "Sala de estar", "o Espaço ficou no texto");
}

#[test]
fn a_alca_arrasta_com_o_mouse_e_um_arrasto_e_um_passo() {
    let mut m = mesa();
    m.digitar_tudo(&["L", "0,0", "2000,0", ""]);
    // Clicar na linha a seleciona e mostra as alças (uma em cada ponta e no meio).
    m.clicar(ponto(1000.0, 0.0));
    let q = m.sessao.planta_com(|p, mundo| p.quadro(mundo));
    assert!(q.alcas.len() >= 2, "{:?}", q.alcas);
    // Arrasta a alça da ponta direita para cima: só a ponta se mexe.
    m.arrastar(ponto(2000.0, 0.0), ponto(2000.0, 800.0));
    let ls = m.linhas();
    assert_eq!(ls.len(), 1);
    assert!(perto(ls[0].0, ponto(0.0, 0.0)), "{ls:?}");
    assert!(perto(ls[0].1, ponto(2000.0, 800.0)), "{ls:?}");
    assert_eq!(m.passos_de_desfazer(), 2, "linha e arrasto: um passo cada");
    m.ctrl("z");
    assert!(perto(m.linhas()[0].1, ponto(2000.0, 0.0)));
}

#[test]
fn arrastar_no_vazio_seleciona_por_janela_e_por_cruzamento() {
    let mut m = mesa();
    m.digitar_tudo(&["L", "0,0", "1000,0", ""]);
    m.digitar_tudo(&["L", "3000,0", "4000,0", ""]);
    // Para a direita: janela (só pega o que está inteiro dentro).
    m.arrastar(ponto(-500.0, -500.0), ponto(2000.0, 500.0));
    assert_eq!(m.sessao.planta().selecao().quantidade(), 1);
    m.esc();
    // Para a esquerda: cruzamento (pega o que toca).
    m.arrastar(ponto(3500.0, 500.0), ponto(500.0, -500.0));
    assert_eq!(m.sessao.planta().selecao().quantidade(), 2);
}
