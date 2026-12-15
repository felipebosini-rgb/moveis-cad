//! A planta e o **objeto do modelo**: o que se seleciona e se edita na vista gerada (paredes,
//! aberturas, móveis, estrutura) é o próprio objeto do `Projeto`, o mesmo que a vista 3D mostra.
//!
//! A seleção é a da sessão ([`Sessao::selecao`]): quem seleciona na planta aparece destacado no
//! 3D, e vice-versa. Os testes aqui cobrem a seleção (clique, janela e destaque); a edição do
//! objeto selecionado (apagar, mover, esticar) vem em seguida.

#[cfg(test)]
mod testes {
    use cad2d::vistas::Escopo;
    use modelo::{
        Abertura, Ambiente, Fase, Id, LadoReferencia, Nivel, Parede, PontoPlanta, Projeto,
        SentidoAbertura, TipoAbertura,
    };

    use crate::mouse::Modificadores;
    use crate::planta::QueMostrar;
    use crate::selecao::Item;
    use crate::sessao::Sessao;

    fn pt(x: f64, y: f64) -> PontoPlanta {
        PontoPlanta::novo(x, y)
    }

    /// Ponto do desenho (o da planta, em mm).
    fn q(x: f64, y: f64) -> modelo::Ponto2D {
        modelo::Ponto2D { x, y }
    }

    fn parede(amb: Id<Ambiente>, a: PontoPlanta, b: PontoPlanta) -> Parede {
        Parede {
            ambiente: amb,
            nivel: None,
            inicio: a,
            fim: b,
            espessura: 150.0,
            altura: 2700.0,
            lado_referencia: LadoReferencia::Centro,
            material_face_esquerda: None,
            material_face_direita: None,
            fase: Fase::Existente,
            etiquetas: Vec::new(),
        }
    }

    /// Uma sala de 6 m x 3 m com uma janela de 900 mm na parede de baixo (x de 2000 a 2900).
    /// Devolve a sessão, o nível, as paredes (de baixo, de cima) e a janela.
    fn sessao_com_sala_e_janela() -> (Sessao, Id<Nivel>, Id<Parede>, Id<Parede>, Id<Abertura>) {
        let mut projeto = Projeto::novo("Teste");
        let ((nivel, baixo, cima, janela), _) = projeto
            .transacao("sala", |tx| {
                let nivel = tx.inserir(Nivel {
                    nome: "Térreo".into(),
                    elevacao: 0.0,
                    pe_direito: 2700.0,
                    ordem: 0,
                    etiquetas: Vec::new(),
                });
                let amb = tx.inserir(Ambiente {
                    nome: "Sala".into(),
                    pe_direito: 2700.0,
                    ordem: 0,
                    nivel: Some(nivel),
                    etiquetas: Vec::new(),
                    codigo: 0,
                });
                let baixo = tx.inserir(parede(amb, pt(0.0, 0.0), pt(6000.0, 0.0)));
                let cima = tx.inserir(parede(amb, pt(6000.0, 3000.0), pt(0.0, 3000.0)));
                tx.inserir(parede(amb, pt(0.0, 3000.0), pt(0.0, 0.0)));
                tx.inserir(parede(amb, pt(6000.0, 0.0), pt(6000.0, 3000.0)));
                let janela = tx.inserir(Abertura {
                    parede: baixo,
                    tipo: TipoAbertura::Janela,
                    posicao: 2000.0,
                    largura: 900.0,
                    altura: 1100.0,
                    peitoril: 900.0,
                    sentido: None::<SentidoAbertura>,
                    detalhe: None,
                    fase: Fase::Existente,
                    etiquetas: Vec::new(),
                });
                Ok((nivel, baixo, cima, janela))
            })
            .unwrap();
        let mut s = Sessao::com_projeto(projeto);
        s.planta_com(|p, _| p.mostrar(QueMostrar::Planta(Escopo::Nivel(Some(nivel)))));
        (s, nivel, baixo, cima, janela)
    }

    #[test]
    fn clicar_na_parede_gerada_seleciona_a_parede_do_modelo() {
        let (mut s, _, baixo, _, _) = sessao_com_sala_e_janela();
        // A linha de face da parede de baixo, longe da janela.
        s.planta_com(|p, m| p.clicar_em(m, q(1000.0, 75.0), Modificadores::NENHUM));
        assert!(
            s.selecao().contem(Item::Parede(baixo)),
            "a parede clicada devia entrar na seleção da sessão"
        );
    }

    #[test]
    fn clicar_na_janela_gerada_seleciona_a_abertura_do_modelo() {
        let (mut s, _, baixo, _, janela) = sessao_com_sala_e_janela();
        // A linha do meio da janela (três linhas de janela, a do meio em y = 0).
        s.planta_com(|p, m| p.clicar_em(m, q(2450.0, 0.0), Modificadores::NENHUM));
        assert!(s.selecao().contem(Item::Abertura(janela)));
        assert!(!s.selecao().contem(Item::Parede(baixo)));
    }

    #[test]
    fn clicar_no_vazio_limpa_a_selecao_do_modelo() {
        let (mut s, _, baixo, _, _) = sessao_com_sala_e_janela();
        s.planta_com(|p, m| p.clicar_em(m, q(1000.0, 75.0), Modificadores::NENHUM));
        assert!(s.selecao().contem(Item::Parede(baixo)));
        s.planta_com(|p, m| p.clicar_em(m, q(-5000.0, -5000.0), Modificadores::NENHUM));
        assert!(s.selecao().e_vazia());
    }

    #[test]
    fn janela_de_selecao_pega_a_parede_inteira_e_o_cruzamento_pega_o_que_toca() {
        let (mut s, _, baixo, cima, _) = sessao_com_sala_e_janela();
        // Janela (da esquerda para a direita) que cobre a parede de baixo inteira e não a de cima.
        s.planta_com(|p, m| {
            p.arrastar_de_a(
                m,
                q(-200.0, -200.0),
                q(6200.0, 200.0),
                Modificadores::NENHUM,
            )
        });
        assert!(s.selecao().contem(Item::Parede(baixo)));
        assert!(!s.selecao().contem(Item::Parede(cima)));
        // Cruzamento (da direita para a esquerda) que só toca a de cima pega a de cima.
        s.planta_com(|p, m| {
            p.arrastar_de_a(
                m,
                q(6200.0, 2900.0),
                q(5900.0, 3100.0),
                Modificadores::NENHUM,
            )
        });
        assert!(s.selecao().contem(Item::Parede(cima)));
    }

    #[test]
    fn o_objeto_selecionado_no_3d_fica_destacado_na_planta() {
        let (mut s, _, baixo, _, _) = sessao_com_sala_e_janela();
        s.selecao.selecionar_so(Item::Parede(baixo));
        let destacadas = s.planta_com(|p, m| p.quadro(m).destacadas_do_modelo.len());
        assert!(
            destacadas > 0,
            "a parede selecionada no 3D devia aparecer destacada na planta"
        );
        s.selecao.limpar();
        let depois = s.planta_com(|p, m| p.quadro(m).destacadas_do_modelo.len());
        assert_eq!(depois, 0);
    }

    /// Quantos passos de desfazer a sessão tem (o que um comando da planta acrescenta).
    fn passos(s: &Sessao) -> usize {
        s.historico().passos_desfazer()
    }

    #[test]
    fn delete_apaga_a_parede_e_as_aberturas_em_um_passo_so_e_o_desfazer_devolve_tudo() {
        let (mut s, _, baixo, _, janela) = sessao_com_sala_e_janela();
        s.planta_com(|p, m| p.clicar_em(m, q(1000.0, 75.0), Modificadores::NENHUM));
        assert!(s.selecao().contem(Item::Parede(baixo)));
        let antes = passos(&s);
        s.planta_com(|p, m| p.tecla(m, crate::planta::TeclaDeComando::Delete));
        assert!(
            !s.projeto().paredes().contem(baixo),
            "a parede selecionada devia sumir"
        );
        assert!(
            !s.projeto().aberturas().contem(janela),
            "a janela da parede devia ir junto, em cascata"
        );
        assert_eq!(passos(&s), antes + 1, "apagar é um passo só de desfazer");
        assert!(!s.selecao().contem(Item::Parede(baixo)));
        s.desfazer();
        assert!(s.projeto().paredes().contem(baixo));
        assert!(s.projeto().aberturas().contem(janela));
    }

    #[test]
    fn delete_apaga_so_a_abertura_selecionada() {
        let (mut s, _, baixo, _, janela) = sessao_com_sala_e_janela();
        s.planta_com(|p, m| p.clicar_em(m, q(2450.0, 0.0), Modificadores::NENHUM));
        assert!(s.selecao().contem(Item::Abertura(janela)));
        s.planta_com(|p, m| p.tecla(m, crate::planta::TeclaDeComando::Delete));
        assert!(!s.projeto().aberturas().contem(janela));
        assert!(s.projeto().paredes().contem(baixo), "a parede fica");
    }

    #[test]
    fn o_comando_e_apaga_o_objeto_do_modelo_selecionado() {
        let (mut s, _, baixo, _, _) = sessao_com_sala_e_janela();
        s.planta_com(|p, m| p.clicar_em(m, q(1000.0, 75.0), Modificadores::NENHUM));
        s.planta_com(|p, m| p.linha_enter(m, "E"));
        assert!(!s.projeto().paredes().contem(baixo));
    }

    /// Põe uma luminária na pilha de desfazer da sessão, como o "Pôr luminária" do 3D faz (sem o
    /// bloco com laudo, que o teste não precisa).
    fn por_luminaria(s: &mut Sessao) {
        let lum = super::super::quarentena::LuminariaDaCena {
            id: modelo::Uuid::new_v4(),
            nome: "Luminária de teste".to_owned(),
            luz: vista3d::realista::Luz::pontual([0.0, 0.0, 2500.0], 800.0, 3000.0),
            bloco_origem: None,
        };
        s.luminarias.push(lum.clone());
        s.passos_desfazer
            .push(super::super::quarentena::PassoSessao::CriarLuminaria(lum));
        s.passos_refazer.clear();
    }

    #[test]
    fn ctrl_z_na_planta_desfaz_a_luminaria_que_e_o_passo_mais_recente_e_nao_a_parede() {
        let (mut s, _, baixo, _, _) = sessao_com_sala_e_janela();
        // Passo 1 (planta): apaga a parede.
        s.planta_com(|p, m| p.clicar_em(m, q(1000.0, 75.0), Modificadores::NENHUM));
        s.planta_com(|p, m| p.tecla(m, crate::planta::TeclaDeComando::Delete));
        assert!(!s.projeto().paredes().contem(baixo));
        // Passo 2 (3D): a luminária, o passo mais recente.
        por_luminaria(&mut s);
        // Ctrl+Z com foco na planta tira a luminária; a parede continua apagada.
        s.planta_com(|p, m| p.tecla(m, crate::planta::TeclaDeComando::CtrlZ));
        assert!(
            s.luminarias.is_empty(),
            "a luminária é o passo mais recente"
        );
        assert!(!s.projeto().paredes().contem(baixo));
        // Ctrl+Z de novo tira o apagar da parede, que é o passo do projeto.
        s.planta_com(|p, m| p.tecla(m, crate::planta::TeclaDeComando::CtrlZ));
        assert!(s.projeto().paredes().contem(baixo));
    }

    #[test]
    fn desfazer_do_3d_depois_de_passo_da_planta_tira_o_passo_da_planta_primeiro() {
        let (mut s, _, baixo, _, _) = sessao_com_sala_e_janela();
        // Luminária (3D) primeiro, depois apagar a parede (planta): o mais recente é a parede.
        por_luminaria(&mut s);
        s.planta_com(|p, m| p.clicar_em(m, q(1000.0, 75.0), Modificadores::NENHUM));
        s.planta_com(|p, m| p.tecla(m, crate::planta::TeclaDeComando::Delete));
        assert!(!s.projeto().paredes().contem(baixo));
        s.desfazer();
        assert!(
            s.projeto().paredes().contem(baixo),
            "o Ctrl+Z do 3D devia desfazer o apagar da parede (o passo mais recente)"
        );
        assert_eq!(
            s.luminarias.len(),
            1,
            "a luminária fica até o próximo Ctrl+Z"
        );
    }
}
