//! Etapa 5C, grupo 4: `PAREDE` e `ABERTURA` criam objetos do **modelo**; a vista gerada os mostra;
//! cada comando é um passo de desfazer; a captura enxerga as paredes geradas.

mod planta_comum;

use cad2d::vistas::Escopo;
use editor::planta::{BotaoDoMouse, Ferramenta2D, QueMostrar, TeclaDeComando};
use modelo::{Ambiente, Id, TipoAbertura};
use planta_comum::*;

fn banca_com_ambiente() -> (Banca, Id<Ambiente>) {
    let mut b = Banca::nova();
    let (a, _) = b
        .projeto
        .transacao("ambiente", |tx| {
            Ok(tx.inserir(Ambiente {
                nome: "Sala".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: None,
                etiquetas: Vec::new(),
                codigo: 0,
            }))
        })
        .unwrap();
    (b, a)
}

fn primitivas_do_fundo(b: &mut Banca) -> usize {
    b.com(|pl, m| pl.quadro(m))
        .fundo
        .map_or(0, |f| f.primitivas.len())
}

#[test]
fn parede_cria_objetos_do_modelo_em_um_passo_e_a_vista_gerada_mostra() {
    let (mut b, a) = banca_com_ambiente();
    b.planta.mostrar(QueMostrar::Planta(Escopo::Ambiente(a)));
    assert_eq!(primitivas_do_fundo(&mut b), 0);
    b.digitar_tudo(&["PAR", "0,0", "4000,0", "4000,3000", ""]);
    assert_eq!(b.projeto.paredes().len(), 2, "{}", b.mensagens());
    assert_eq!(b.passos_de_desfazer(), 1, "um comando, um passo");
    let w = b.projeto.paredes().iter().next().unwrap().1.clone();
    assert_eq!(w.ambiente, a);
    assert_eq!(w.espessura, 150.0);
    assert_eq!(w.altura, 2700.0);
    // A vista gerada, recalculada, agora tem as paredes.
    assert!(primitivas_do_fundo(&mut b) > 0);
    // Nenhuma entidade do desenho livre foi criada.
    assert_eq!(b.quantas(), 0);
    // Desfazer remove as duas paredes e a vista volta a ficar vazia.
    b.tecla(TeclaDeComando::CtrlZ);
    assert_eq!(b.projeto.paredes().len(), 0);
    assert_eq!(primitivas_do_fundo(&mut b), 0);
    b.tecla(TeclaDeComando::CtrlY);
    assert_eq!(b.projeto.paredes().len(), 2);
}

#[test]
fn parede_fecha_e_muda_a_espessura() {
    let (mut b, _) = banca_com_ambiente();
    b.digitar_tudo(&["PAR", "E", "200", "0,0", "3000,0", "3000,2000", "C"]);
    assert_eq!(b.projeto.paredes().len(), 3, "{}", b.mensagens());
    assert!(
        b.projeto
            .paredes()
            .iter()
            .all(|(_, w)| w.espessura == 200.0)
    );
    assert_eq!(
        b.planta.construcao().espessura,
        200.0,
        "o valor fica lembrado"
    );
}

#[test]
fn sem_ambiente_a_parede_cria_o_ambiente() {
    let mut b = Banca::nova();
    b.digitar_tudo(&["PAR", "0,0", "1000,0", ""]);
    assert_eq!(b.projeto.paredes().len(), 1, "{}", b.mensagens());
    assert_eq!(b.projeto.ambientes().len(), 1, "{}", b.mensagens());
    let (id, a) = b.projeto.ambientes().iter().next().unwrap();
    assert_eq!(a.nome, "Ambiente 1");
    let (_, w) = b.projeto.paredes().iter().next().unwrap();
    assert_eq!(w.ambiente, id);
    assert!(
        b.mensagens().contains("Criado o Ambiente 1"),
        "{}",
        b.mensagens()
    );
    assert_eq!(b.passos_de_desfazer(), 1, "parede e ambiente, um passo");
}

#[test]
fn porta_e_janela_nas_paredes_pelo_clique() {
    let (mut b, a) = banca_com_ambiente();
    b.planta.mostrar(QueMostrar::Planta(Escopo::Ambiente(a)));
    b.digitar_tudo(&["PAR", "0,0", "4000,0", ""]);
    b.com(|pl, m| pl.enquadrar_tudo(m));
    let antes = primitivas_do_fundo(&mut b);
    // Porta: o clique na parede e o clique do lado.
    b.digitar("ABR");
    b.clicar(p(2000.0, 0.0));
    b.clicar(p(2000.0, 600.0));
    assert_eq!(b.projeto.aberturas().len(), 1, "{}", b.mensagens());
    let (_, o) = b.projeto.aberturas().iter().next().unwrap();
    assert_eq!(o.tipo, TipoAbertura::Porta);
    assert!(
        (o.posicao - 1600.0).abs() < 1e-6,
        "centrada no clique: {}",
        o.posicao
    );
    assert_eq!(o.largura, 800.0);
    assert!(o.sentido.is_some());
    assert_eq!(b.passos_de_desfazer(), 2, "parede e porta");
    // A vista gerada mostra a abertura (o desenho muda).
    assert_ne!(primitivas_do_fundo(&mut b), antes);
    // Janela: um clique só.
    b.digitar_tudo(&["ABR", "T", "Janela"]);
    b.clicar(p(500.0, 0.0));
    assert_eq!(b.projeto.aberturas().len(), 2, "{}", b.mensagens());
    assert!(
        b.projeto
            .aberturas()
            .iter()
            .any(|(_, o)| o.tipo == TipoAbertura::Janela
                && o.peitoril == 1000.0
                && o.sentido.is_none())
    );
    // Sobre outra abertura: recusa. Enter repete o `ABR`, com a janela lembrada.
    b.digitar("");
    assert!(b.prompt().contains("janela"), "{}", b.prompt());
    b.clicar(p(500.0, 0.0));
    assert_eq!(b.projeto.aberturas().len(), 2);
    assert!(
        b.mensagens().contains("Já existe uma abertura"),
        "{}",
        b.mensagens()
    );
    // Fora de qualquer parede (a recusa encerra o comando; Enter o repete).
    b.digitar("");
    b.clicar(p(2000.0, 2500.0));
    assert!(
        b.mensagens().contains("Clique sobre uma parede"),
        "{}",
        b.mensagens()
    );
    b.tecla(TeclaDeComando::Esc);
}

#[test]
fn abertura_maior_que_a_parede_e_recusada() {
    let (mut b, _) = banca_com_ambiente();
    b.digitar_tudo(&["PAR", "0,0", "500,0", ""]);
    b.com(|pl, m| pl.enquadrar_tudo(m));
    b.digitar("ABR");
    b.clicar(p(250.0, 0.0));
    b.clicar(p(250.0, 300.0));
    assert_eq!(b.projeto.aberturas().len(), 0);
    assert!(
        b.mensagens().contains("maior que a parede"),
        "{}",
        b.mensagens()
    );
}

#[test]
fn captura_enxerga_as_paredes_da_vista_gerada() {
    let (mut b, a) = banca_com_ambiente();
    b.planta.mostrar(QueMostrar::Planta(Escopo::Ambiente(a)));
    b.digitar_tudo(&["PAR", "0,0", "4000,0", ""]);
    b.com(|pl, m| pl.enquadrar_tudo(m));
    // Com o LINE ativo, o cursor perto da quina da parede captura um ponto da vista gerada.
    b.digitar("L");
    let alvo = b.planta.visao().para_tela(p(4000.0, 75.0));
    b.com(|pl, m| pl.mover_mouse(m, alvo, editor::mouse::Modificadores::NENHUM));
    let q = b.com(|pl, m| pl.quadro(m));
    assert!(q.fundo.is_some());
    let marcador = q.marcador.expect("a captura acha a quina da parede gerada");
    assert!((marcador.ponto.x - 4000.0).abs() < 1.0, "{marcador:?}");
    // O clique marca o ponto capturado e a linha nasce no desenho livre, por cima da vista gerada.
    b.clicar(p(4000.0, 75.0));
    b.digitar_tudo(&["@0,500", ""]);
    assert_eq!(b.linhas().len(), 1);
    assert!((b.linhas()[0].0.x - 4000.0).abs() < 1.0);
}

#[test]
fn vista_gerada_e_de_leitura_nao_se_seleciona_nem_se_apaga() {
    let (mut b, a) = banca_com_ambiente();
    b.planta.mostrar(QueMostrar::Planta(Escopo::Ambiente(a)));
    b.digitar_tudo(&["PAR", "0,0", "4000,0", ""]);
    b.com(|pl, m| pl.enquadrar_tudo(m));
    b.clicar(p(2000.0, 0.0));
    assert_eq!(b.planta.selecao().quantidade(), 0);
    b.digitar("SELECT ALL");
    assert_eq!(b.planta.selecao().quantidade(), 0);
    assert_eq!(b.projeto.paredes().len(), 1);
}

#[test]
fn botao_e_linha_de_comando_fazem_o_mesmo_caminho() {
    let (mut b, _) = banca_com_ambiente();
    b.com(|pl, m| pl.acionar(m, Ferramenta2D::Parede));
    assert!(
        b.prompt().starts_with("Ponto inicial da parede"),
        "{}",
        b.prompt()
    );
    assert!(
        b.mensagens().contains("PAR"),
        "o botão escreve o atalho na linha de comando"
    );
    b.tecla(TeclaDeComando::Esc);
    // Botão com comando ativo cancela o anterior e começa o seu.
    b.com(|pl, m| pl.acionar(m, Ferramenta2D::Linha));
    b.com(|pl, m| pl.acionar(m, Ferramenta2D::Circulo));
    assert!(
        b.prompt().starts_with("Centro do círculo"),
        "{}",
        b.prompt()
    );
    b.tecla(TeclaDeComando::Esc);
    let _ = BotaoDoMouse::Esquerdo;
}

#[test]
fn botoes_tem_rotulo_icone_atalho_e_habilitacao_pela_selecao() {
    let mut b = Banca::nova();
    assert!(!Ferramenta2D::TODAS.is_empty());
    for f in Ferramenta2D::TODAS {
        assert!(!f.rotulo().is_empty());
        assert!(!f.icone().is_empty());
        assert!(!f.atalho().is_empty());
        assert_eq!(Ferramenta2D::do_atalho(f.atalho()), Some(*f), "{f:?}");
    }
    // Sem seleção, "Mover" está apagado; "Linha" não.
    assert!(!b.planta.habilitada(Ferramenta2D::Mover, false));
    assert!(b.planta.habilitada(Ferramenta2D::Linha, false));
    b.digitar_tudo(&["L", "0,0", "1000,0", ""]);
    b.com(|pl, m| pl.enquadrar_tudo(m));
    b.clicar(p(500.0, 0.0));
    assert!(b.planta.habilitada(Ferramenta2D::Mover, false));
    // Projeto somente leitura: o que modifica fica apagado.
    assert!(!b.planta.habilitada(Ferramenta2D::Mover, true));
    assert!(b.planta.habilitada(Ferramenta2D::Zoom, true));
}

use editor::planta::{Cardinal, olhar_da_elevacao};

#[test]
fn elevacao_pela_bussola_escolhe_o_lado_da_parede() {
    use cad2d::vistas::Olhar;
    let ini = modelo::PontoPlanta { x: 0.0, y: 0.0 };
    let fim = modelo::PontoPlanta { x: 4000.0, y: 0.0 };
    // A parede vai para o leste; a normal à esquerda aponta para o norte.
    assert_eq!(
        olhar_da_elevacao(ini, fim, Cardinal::Norte),
        Some(Olhar::ParaEsquerda)
    );
    assert_eq!(
        olhar_da_elevacao(ini, fim, Cardinal::Sul),
        Some(Olhar::ParaDireita)
    );
    assert_eq!(
        olhar_da_elevacao(ini, fim, Cardinal::Leste),
        None,
        "paralela"
    );
    assert_eq!(olhar_da_elevacao(ini, fim, Cardinal::Oeste), None);
    // Parede indo para o norte: a normal à esquerda aponta para o oeste.
    let fim = modelo::PontoPlanta { x: 0.0, y: 3000.0 };
    assert_eq!(
        olhar_da_elevacao(ini, fim, Cardinal::Oeste),
        Some(Olhar::ParaEsquerda)
    );
    assert_eq!(
        olhar_da_elevacao(ini, fim, Cardinal::Leste),
        Some(Olhar::ParaDireita)
    );
}

#[test]
fn seletor_gera_elevacao_corte_e_detalhe_e_recalcula_com_o_modelo() {
    let (mut b, a) = banca_com_ambiente();
    b.digitar_tudo(&["PAR", "0,0", "4000,0", ""]);
    let parede = b.projeto.paredes().iter().next().unwrap().0;
    // Elevação Norte da parede: tem desenho.
    b.planta.mostrar(QueMostrar::Elevacao {
        parede,
        olhando_para: Cardinal::Norte,
    });
    assert!(primitivas_do_fundo(&mut b) > 0);
    assert!(b.planta.erro_da_vista().is_none());
    // Olhando para o leste a elevação não existe: o erro aparece e o fundo some.
    b.planta.mostrar(QueMostrar::Elevacao {
        parede,
        olhando_para: Cardinal::Leste,
    });
    assert_eq!(primitivas_do_fundo(&mut b), 0);
    assert!(b.planta.erro_da_vista().is_some());
    let q = b.com(|pl, m| pl.quadro(m));
    assert!(
        q.avisos.iter().any(|a| a.contains("paralela")),
        "{:?}",
        q.avisos
    );
    // Corte pela parede.
    b.planta.mostrar(QueMostrar::Corte {
        escopo: Escopo::Ambiente(a),
        de: p(2000.0, -1000.0),
        ate: p(2000.0, 1000.0),
        olhar: cad2d::vistas::Olhar::ParaEsquerda,
    });
    assert!(primitivas_do_fundo(&mut b) > 0);
    // Planta; a vista é recalculada quando o modelo muda (nova parede).
    b.planta.mostrar(QueMostrar::Planta(Escopo::Ambiente(a)));
    let antes = primitivas_do_fundo(&mut b);
    b.digitar_tudo(&["PAR", "0,0", "0,3000", ""]);
    assert!(primitivas_do_fundo(&mut b) > antes);
    // Detalhe de um móvel que não existe: erro, não pânico.
    b.planta.mostrar(QueMostrar::Detalhe(Id::novo()));
    assert_eq!(primitivas_do_fundo(&mut b), 0);
    assert_eq!(b.planta.que_mostrar().rotulo(), "Detalhe do móvel");
}
