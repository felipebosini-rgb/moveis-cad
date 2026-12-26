//! Eletrodoméstico gerado por código (PR 6) na planta: o símbolo é do próprio objeto, então clicar
//! no contorno seleciona o objeto (`Item::Decoracao`), e clicar longe não seleciona nada.

mod planta_comum;

use editor::planta::{Mundo, QueMostrar, TeclaDeComando};
use editor::{Item, Modificadores, ModoSelecao, Selecao};
use modelo::{
    AcabamentoDoObjeto, Ambiente, Fase, Id, LadoReferencia, ObjetoMalha, ObjetoParametrico, Parede,
    PontoPlanta, Quarentena, Recurso, TipoParametrico, Transformacao,
};
use planta_comum::{Banca, p};

/// Clica no ponto (mm) e devolve a seleção de objetos do modelo que a planta montou.
fn clicar_e_selecionar(b: &mut Banca, ponto: modelo::Ponto2D) -> Selecao {
    // Só a planta gerada (o seletor em "Planta") gera os objetos do modelo para selecionar.
    b.planta
        .mostrar(QueMostrar::Planta(cad2d::vistas::Escopo::Nivel(None)));
    let mut selecao = Selecao::default();
    {
        let mut mundo =
            Mundo::novo(&mut b.projeto, &mut b.historico).com_selecao_do_modelo(&mut selecao);
        b.planta.clicar_em(&mut mundo, ponto, Modificadores::NENHUM);
    }
    selecao
}

/// Um eletrodoméstico ou uma louça (a receita `tipo`, com a medida e o acabamento dados) no projeto, na
/// posição (x, y), no ambiente "Cozinha".
fn eletro_no_projeto(
    b: &mut Banca,
    nome: &str,
    tipo: TipoParametrico,
    medida_mm: [f64; 3],
    acabamento: AcabamentoDoObjeto,
    x: f64,
    y: f64,
) -> Id<ObjetoMalha> {
    b.projeto
        .transacao(nome, |tx| {
            let amb = tx.inserir(Ambiente {
                nome: "Cozinha".into(),
                pe_direito: 2800.0,
                nivel: None,
                ordem: 0,
                etiquetas: vec![],
                codigo: 1,
            });
            let rec = tx.inserir(Recurso {
                hash: "dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd".into(),
                extensao: "glb".into(),
                nome_original: format!("{nome}.glb"),
            });
            Ok(tx.inserir(ObjetoMalha {
                credito: None,
                parametrico: Some(ObjetoParametrico {
                    tipo,
                    medida_mm,
                    folga_mm: [0.0; 3],
                    acabamento,
                }),
                ambiente: amb,
                recurso: rec,
                nome: nome.into(),
                posicao: Transformacao::translacao(x, y, 0.0),
                dicas: None,
                etiquetas: vec![],
                partes_ocultas: vec![],
                mm_por_unidade: None,
                impressoes_das_partes: vec![],
                quarentena: None,
                partes_em_quarentena: vec![],
                impressoes_das_partes_em_quarentena: vec![],
                liberado_pela_pessoa: false,
                recurso_original: None,
                arquivo_original: None,
                laudo: None,
            }))
        })
        .unwrap()
        .0
}

/// A geladeira duplex de 600 mm de largura, na posição (x, y).
fn geladeira_no_projeto(b: &mut Banca, x: f64, y: f64) -> Id<ObjetoMalha> {
    eletro_no_projeto(
        b,
        "geladeira",
        TipoParametrico::Geladeira {
            portas: modelo::PortasDaGeladeira::Duplex,
        },
        [600.0, 650.0, 1850.0],
        AcabamentoDoObjeto::Inox,
        x,
        y,
    )
}

/// A bacia com caixa acoplada (louça), na posição (x, y).
fn bacia_no_projeto(b: &mut Banca, x: f64, y: f64) -> Id<ObjetoMalha> {
    eletro_no_projeto(
        b,
        "bacia",
        TipoParametrico::Bacia { com_caixa: true },
        [370.0, 650.0, 770.0],
        AcabamentoDoObjeto::Branco,
        x,
        y,
    )
}

#[test]
fn clicar_no_contorno_do_eletro_seleciona_o_objeto() {
    let mut b = Banca::nova();
    let g = geladeira_no_projeto(&mut b, 1000.0, 500.0);
    // A borda esquerda do contorno fica em x = 700 mm.
    let sel = clicar_e_selecionar(&mut b, p(700.0, 500.0));
    assert!(sel.contem(Item::Decoracao(g)));
}

#[test]
fn clicar_longe_do_eletro_nao_seleciona_nada() {
    let mut b = Banca::nova();
    let g = geladeira_no_projeto(&mut b, 1000.0, 500.0);
    let sel = clicar_e_selecionar(&mut b, p(5000.0, 5000.0));
    assert!(!sel.contem(Item::Decoracao(g)));
}

/// Digita um comando na linha da planta, com a seleção de objetos do modelo `sel`. Devolve as
/// últimas linhas da linha de comando (a mensagem e o pedido seguinte), separadas por ` | `.
fn digitar_com(b: &mut Banca, sel: &mut Selecao, texto: &str) -> String {
    {
        let mut mundo = Mundo::novo(&mut b.projeto, &mut b.historico).com_selecao_do_modelo(sel);
        b.planta.linha_enter(&mut mundo, texto);
    }
    b.planta.linha_de_comando().ultimas(3).join(" | ")
}

/// Quantas entidades da planta estão destacadas como objeto do modelo selecionado.
fn destacadas(b: &mut Banca, sel: &mut Selecao) -> usize {
    let mundo = Mundo::novo(&mut b.projeto, &mut b.historico).com_selecao_do_modelo(sel);
    b.planta.quadro(&mundo).destacadas_do_modelo.len()
}

/// Uma seleção de um eletrodoméstico clicado na planta (a geladeira está na borda esquerda, x = 700).
fn selecionar_eletro(b: &mut Banca) -> Selecao {
    clicar_e_selecionar(b, p(700.0, 500.0))
}

#[test]
fn eletro_selecionado_sai_destacado_na_planta() {
    // I1: o clique seleciona e a planta destaca o símbolo (antes o destaque era zero).
    let mut b = Banca::nova();
    let _g = geladeira_no_projeto(&mut b, 1000.0, 500.0);
    let mut sel = selecionar_eletro(&mut b);
    assert!(destacadas(&mut b, &mut sel) > 0, "o símbolo sai destacado");
}

#[test]
fn delete_apaga_o_eletro_e_o_recurso_num_passo_so() {
    let mut b = Banca::nova();
    let g = geladeira_no_projeto(&mut b, 1000.0, 500.0);
    let mut sel = selecionar_eletro(&mut b);
    {
        let mut mundo =
            Mundo::novo(&mut b.projeto, &mut b.historico).com_selecao_do_modelo(&mut sel);
        b.planta.tecla(&mut mundo, TeclaDeComando::Delete);
    }
    assert!(
        b.projeto.malhas().obter(g).is_none(),
        "o eletro saiu do projeto"
    );
    assert_eq!(b.projeto.recursos().len(), 0, "o GLB dele saiu junto");
    assert!(
        !sel.contem(Item::Decoracao(g)),
        "a seleção não guarda o apagado"
    );
    // Um desfazer põe o eletro e o GLB de volta: foi um passo só.
    b.historico
        .desfazer(&mut b.projeto)
        .expect("há um passo")
        .expect("o passo de apagar");
    assert!(
        b.projeto.malhas().obter(g).is_some(),
        "volta com o desfazer"
    );
    assert_eq!(b.projeto.recursos().len(), 1);
}

#[test]
fn e_apaga_o_eletro_selecionado() {
    let mut b = Banca::nova();
    let g = geladeira_no_projeto(&mut b, 1000.0, 500.0);
    let mut sel = selecionar_eletro(&mut b);
    let msg = digitar_com(&mut b, &mut sel, "E");
    assert!(
        b.projeto.malhas().obter(g).is_none(),
        "o E apaga o eletro: {msg}"
    );
    assert!(msg.contains("apagado"), "{msg}");
}

#[test]
fn m_recusa_o_eletro_com_mensagem_e_nao_pede_selecao() {
    let mut b = Banca::nova();
    let g = geladeira_no_projeto(&mut b, 1000.0, 500.0);
    let mut sel = selecionar_eletro(&mut b);
    let msg = digitar_com(&mut b, &mut sel, "M");
    assert!(!msg.contains("Selecione objetos"), "{msg}");
    assert!(
        msg.contains("eletrodoméstico") && msg.contains("não se faz pela planta"),
        "{msg}"
    );
    assert!(
        b.projeto.malhas().obter(g).is_some(),
        "mover recusa, o eletro fica"
    );
}

#[test]
fn s_recusa_o_eletro_com_mensagem_e_nao_pede_selecao() {
    let mut b = Banca::nova();
    let g = geladeira_no_projeto(&mut b, 1000.0, 500.0);
    let mut sel = selecionar_eletro(&mut b);
    let msg = digitar_com(&mut b, &mut sel, "S");
    assert!(!msg.contains("Selecione objetos"), "{msg}");
    assert!(
        msg.contains("eletrodoméstico") && msg.contains("não se faz pela planta"),
        "{msg}"
    );
    assert!(b.projeto.malhas().obter(g).is_some());
}

#[test]
fn co_recusa_o_eletro_sem_tratar_as_linhas_como_desenho() {
    let mut b = Banca::nova();
    let g = geladeira_no_projeto(&mut b, 1000.0, 500.0);
    let mut sel = selecionar_eletro(&mut b);
    let msg = digitar_com(&mut b, &mut sel, "CO");
    assert!(!msg.contains("Selecione objetos"), "{msg}");
    assert!(msg.contains("Copiar eletrodoméstico"), "{msg}");
    assert!(b.projeto.malhas().obter(g).is_some());
    assert_eq!(
        b.projeto.desenhos().iter().count(),
        0,
        "nada virou desenho livre"
    );
}

#[test]
fn louca_recusada_na_planta_tem_o_nome_de_louca_e_nao_de_eletrodomestico() {
    // M7: a bacia não é eletrodoméstico na mensagem da planta (girar, mover e copiar).
    let mut b = Banca::nova();
    // A posição é o canto de trás-esquerda do objeto: a bacia (370 × 650) ocupa 1.000 a 1.370 em X.
    let _bacia = bacia_no_projeto(&mut b, 1000.0, 500.0);
    let mut sel = clicar_e_selecionar(&mut b, p(1185.0, 800.0));
    let msg = digitar_com(&mut b, &mut sel, "RO");
    assert!(msg.contains("Girar louça ou metal"), "{msg}");
    let msg = digitar_com(&mut b, &mut sel, "M");
    assert!(msg.contains("Mover louça ou metal"), "{msg}");
    assert!(!msg.contains("eletrodoméstico"), "{msg}");
}

#[test]
fn ro_recusa_o_eletro_com_mensagem_e_nao_pede_selecao() {
    let mut b = Banca::nova();
    let g = geladeira_no_projeto(&mut b, 1000.0, 500.0);
    let mut sel = selecionar_eletro(&mut b);
    let msg = digitar_com(&mut b, &mut sel, "RO");
    assert!(!msg.contains("Selecione objetos"), "{msg}");
    assert!(msg.contains("Girar eletrodoméstico"), "{msg}");
    assert!(b.projeto.malhas().obter(g).is_some());
}

/// Põe a planta gerada na tela (o nível todo), para os comandos verem os objetos do modelo.
fn planta_gerada(b: &mut Banca) {
    b.planta
        .mostrar(QueMostrar::Planta(cad2d::vistas::Escopo::Nivel(None)));
}

/// Digita linhas de comando, uma por Enter, com a seleção de objetos do modelo `sel`.
fn digitar_linhas_com(b: &mut Banca, sel: &mut Selecao, linhas: &[&str]) {
    for texto in linhas {
        let mut mundo = Mundo::novo(&mut b.projeto, &mut b.historico).com_selecao_do_modelo(sel);
        b.planta.linha_enter(&mut mundo, texto);
    }
}

/// Um importado comum (sem receita) em quarentena, no ponto (x, y): tem contorno na planta, mas não
/// é eletrodoméstico (N5). Ele entra na seleção como o 3D o põe, sem passar pelo clique da planta.
fn importado_em_quarentena(
    b: &mut Banca,
    ambiente: Id<Ambiente>,
    x: f64,
    y: f64,
) -> Id<ObjetoMalha> {
    b.projeto
        .transacao("importado em quarentena", |tx| {
            let rec = tx.inserir(Recurso {
                hash: "eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee".into(),
                extensao: "glb".into(),
                nome_original: "importado.glb".into(),
            });
            Ok(tx.inserir(ObjetoMalha {
                credito: None,
                parametrico: None,
                ambiente,
                recurso: rec,
                nome: "Importado".into(),
                posicao: Transformacao::translacao(x, y, 0.0),
                dicas: None,
                etiquetas: vec![],
                partes_ocultas: vec![],
                mm_por_unidade: None,
                impressoes_das_partes: vec![],
                quarentena: Some(Quarentena {
                    codigos: vec!["B01".into()],
                }),
                partes_em_quarentena: vec![],
                impressoes_das_partes_em_quarentena: vec![],
                liberado_pela_pessoa: false,
                recurso_original: None,
                arquivo_original: None,
                laudo: None,
            }))
        })
        .unwrap()
        .0
}

/// Uma parede do ambiente `ambiente`, de `a` a `c` (longe da geladeira).
fn parede(b: &mut Banca, ambiente: Id<Ambiente>, a: (f64, f64), c: (f64, f64)) -> Id<Parede> {
    b.projeto
        .transacao("parede", |tx| {
            Ok(tx.inserir(Parede {
                ambiente,
                nivel: None,
                inicio: PontoPlanta::novo(a.0, a.1),
                fim: PontoPlanta::novo(c.0, c.1),
                espessura: 150.0,
                altura: 2700.0,
                lado_referencia: LadoReferencia::Centro,
                fase: Fase::Existente,
                etiquetas: vec![],
                material_face_esquerda: None,
                material_face_direita: None,
            }))
        })
        .unwrap()
        .0
}

/// A seleção mista de uma parede e de um eletrodoméstico (a parede é o item de antes).
fn selecao_mista(b: &mut Banca, parede_id: Id<Parede>, eletro: Id<ObjetoMalha>) -> Selecao {
    planta_gerada(b);
    let mut sel = Selecao::default();
    sel.selecionar_so(Item::Parede(parede_id));
    sel.combinar([Item::Decoracao(eletro)], ModoSelecao::Somar);
    sel
}

#[test]
fn n6_delete_mistura_parede_e_eletro_num_passo_so() {
    let mut b = Banca::nova();
    let g = geladeira_no_projeto(&mut b, 1000.0, 500.0);
    let amb = b.projeto.malhas().obter(g).unwrap().ambiente;
    let w = parede(&mut b, amb, (3000.0, 0.0), (4000.0, 0.0));
    let mut sel = selecao_mista(&mut b, w, g);
    {
        let mut mundo =
            Mundo::novo(&mut b.projeto, &mut b.historico).com_selecao_do_modelo(&mut sel);
        b.planta.tecla(&mut mundo, TeclaDeComando::Delete);
    }
    assert!(b.projeto.paredes().obter(w).is_none(), "a parede saiu");
    assert!(b.projeto.malhas().obter(g).is_none(), "o eletro saiu");
    b.historico
        .desfazer(&mut b.projeto)
        .expect("há um passo")
        .expect("o passo de apagar");
    assert!(
        b.projeto.paredes().obter(w).is_some(),
        "um desfazer traz a parede"
    );
    assert!(b.projeto.malhas().obter(g).is_some(), "e o eletro");
}

#[test]
fn n6_e_mistura_parede_e_eletro_num_passo_so() {
    let mut b = Banca::nova();
    let g = geladeira_no_projeto(&mut b, 1000.0, 500.0);
    let amb = b.projeto.malhas().obter(g).unwrap().ambiente;
    let w = parede(&mut b, amb, (3000.0, 0.0), (4000.0, 0.0));
    let mut sel = selecao_mista(&mut b, w, g);
    let msg = digitar_com(&mut b, &mut sel, "E");
    assert!(
        b.projeto.paredes().obter(w).is_none(),
        "o E apaga a parede: {msg}"
    );
    assert!(b.projeto.malhas().obter(g).is_none(), "e o eletro: {msg}");
    b.historico
        .desfazer(&mut b.projeto)
        .expect("há um passo")
        .expect("o passo de apagar");
    assert!(b.projeto.paredes().obter(w).is_some());
    assert!(b.projeto.malhas().obter(g).is_some());
}

#[test]
fn n6_m_mistura_anda_a_parede_e_diz_que_o_eletro_ficou_de_fora() {
    let mut b = Banca::nova();
    let g = geladeira_no_projeto(&mut b, 1000.0, 500.0);
    let amb = b.projeto.malhas().obter(g).unwrap().ambiente;
    let w = parede(&mut b, amb, (3000.0, 0.0), (4000.0, 0.0));
    let posicao_antes = b.projeto.malhas().obter(g).unwrap().posicao;
    let mut sel = selecao_mista(&mut b, w, g);
    digitar_linhas_com(&mut b, &mut sel, &["M", "3000,0", "3000,200"]);
    let msg = b.planta.linha_de_comando().ultimas(3).join(" | ");
    let parede_movida = b.projeto.paredes().obter(w).expect("a parede segue");
    assert!(
        (parede_movida.inicio.y - 200.0).abs() < 1e-6,
        "a parede anda: {:?}",
        parede_movida.inicio
    );
    assert_eq!(
        b.projeto.malhas().obter(g).unwrap().posicao,
        posicao_antes,
        "o eletro não anda"
    );
    assert!(
        msg.contains("eletrodoméstico"),
        "o aviso cita o eletro: {msg}"
    );
}

#[test]
fn n6_s_mistura_pede_a_janela_sem_recusar_e_deixa_os_dois() {
    // O S pede uma janela mesmo com seleção prévia, e na mistura não recusa com a mensagem do eletro.
    // (Com janela, a parede esticar não se prova aqui: a janela da planta não achou parede nesta
    // montagem de teste, em nenhum dos caminhos tentados.)
    let mut b = Banca::nova();
    let g = geladeira_no_projeto(&mut b, 1000.0, 500.0);
    let amb = b.projeto.malhas().obter(g).unwrap().ambiente;
    let w = parede(&mut b, amb, (3000.0, 0.0), (4000.0, 0.0));
    let posicao_antes = b.projeto.malhas().obter(g).unwrap().posicao;
    let mut sel = selecao_mista(&mut b, w, g);
    let msg = digitar_com(&mut b, &mut sel, "S");
    assert!(
        b.planta.prompt().contains("janela"),
        "o S pede uma janela: {}",
        b.planta.prompt()
    );
    assert!(!msg.contains("não se faz pela planta"), "{msg}");
    {
        let mut mundo =
            Mundo::novo(&mut b.projeto, &mut b.historico).com_selecao_do_modelo(&mut sel);
        b.planta.tecla(&mut mundo, TeclaDeComando::Esc);
    }
    assert!(b.projeto.paredes().obter(w).is_some(), "a parede segue");
    assert_eq!(b.projeto.malhas().obter(g).unwrap().posicao, posicao_antes);
}

#[test]
fn n6_co_e_ro_recusam_a_mistura_toda_e_nada_vira_desenho() {
    let mut b = Banca::nova();
    let g = geladeira_no_projeto(&mut b, 1000.0, 500.0);
    let amb = b.projeto.malhas().obter(g).unwrap().ambiente;
    let w = parede(&mut b, amb, (3000.0, 0.0), (4000.0, 0.0));
    let mut sel = selecao_mista(&mut b, w, g);
    let msg = digitar_com(&mut b, &mut sel, "CO");
    assert!(
        msg.contains("eletrodoméstico"),
        "CO recusa com mensagem: {msg}"
    );
    let msg = digitar_com(&mut b, &mut sel, "RO");
    assert!(
        msg.contains("eletrodoméstico"),
        "RO recusa com mensagem: {msg}"
    );
    assert!(b.projeto.paredes().obter(w).is_some());
    assert!(b.projeto.malhas().obter(g).is_some());
    assert_eq!(
        b.projeto.desenhos().iter().count(),
        0,
        "nada virou desenho livre"
    );
}

#[test]
fn n5_delete_nao_apaga_importado_comum_em_quarentena() {
    let mut b = Banca::nova();
    let g = geladeira_no_projeto(&mut b, 1000.0, 500.0);
    let amb = b.projeto.malhas().obter(g).unwrap().ambiente;
    let q = importado_em_quarentena(&mut b, amb, 1000.0, 1500.0);
    planta_gerada(&mut b);
    let mut sel = Selecao::default();
    sel.selecionar_so(Item::Decoracao(q));
    {
        let mut mundo =
            Mundo::novo(&mut b.projeto, &mut b.historico).com_selecao_do_modelo(&mut sel);
        b.planta.tecla(&mut mundo, TeclaDeComando::Delete);
    }
    assert!(
        b.projeto.malhas().obter(q).is_some(),
        "importado comum em quarentena não é eletrodoméstico: o Delete não o apaga"
    );
}

#[test]
fn n5_e_nao_apaga_importado_comum_em_quarentena() {
    let mut b = Banca::nova();
    let g = geladeira_no_projeto(&mut b, 1000.0, 500.0);
    let amb = b.projeto.malhas().obter(g).unwrap().ambiente;
    let q = importado_em_quarentena(&mut b, amb, 1000.0, 1500.0);
    planta_gerada(&mut b);
    let mut sel = Selecao::default();
    sel.selecionar_so(Item::Decoracao(q));
    digitar_com(&mut b, &mut sel, "E");
    assert!(
        b.projeto.malhas().obter(q).is_some(),
        "o E não apaga o importado"
    );
}

#[test]
fn n5_m_com_parede_move_a_parede_sem_recusar_por_causa_do_importado() {
    // Antes da correção, o importado na seleção fazia o M recusar tudo ("não está no modelo").
    let mut b = Banca::nova();
    let g = geladeira_no_projeto(&mut b, 1000.0, 500.0);
    let amb = b.projeto.malhas().obter(g).unwrap().ambiente;
    let w = parede(&mut b, amb, (3000.0, 0.0), (4000.0, 0.0));
    let q = importado_em_quarentena(&mut b, amb, 1000.0, 1500.0);
    planta_gerada(&mut b);
    let mut sel = Selecao::default();
    sel.selecionar_so(Item::Parede(w));
    sel.combinar([Item::Decoracao(q)], ModoSelecao::Somar);
    digitar_linhas_com(&mut b, &mut sel, &["M", "3000,0", "3000,200"]);
    let msg = b.planta.linha_de_comando().ultimas(3).join(" | ");
    assert!(!msg.contains("não está no modelo"), "{msg}");
    let movida = b.projeto.paredes().obter(w).expect("a parede segue");
    assert!(
        (movida.inicio.y - 200.0).abs() < 1e-6,
        "a parede anda: {msg}"
    );
    assert!(b.projeto.malhas().obter(q).is_some());
}

#[test]
fn n6_recurso_compartilhado_por_copias_so_sai_com_a_ultima_e_desfaz_e_refaz() {
    // Duas cópias do mesmo eletro (o mesmo GLB): apagar uma mantém o GLB; apagar a última o tira.
    // Um desfazer devolve cada passo; o refazer tira de novo.
    let mut b = Banca::nova();
    let g1 = geladeira_no_projeto(&mut b, 1000.0, 500.0);
    let mut copia = b.projeto.malhas().obter(g1).cloned().expect("a geladeira");
    copia.posicao = Transformacao::translacao(1000.0, 1500.0, 0.0);
    copia.nome = "Cópia".into();
    let g2 = b
        .projeto
        .transacao("cópia", |tx| Ok(tx.inserir(copia)))
        .unwrap()
        .0;
    let recurso = b.projeto.malhas().obter(g1).unwrap().recurso;
    assert_eq!(b.projeto.malhas().obter(g2).unwrap().recurso, recurso);
    planta_gerada(&mut b);

    let mut sel = Selecao::default();
    sel.selecionar_so(Item::Decoracao(g1));
    {
        let mut mundo =
            Mundo::novo(&mut b.projeto, &mut b.historico).com_selecao_do_modelo(&mut sel);
        b.planta.tecla(&mut mundo, TeclaDeComando::Delete);
    }
    assert!(b.projeto.malhas().obter(g1).is_none());
    assert!(
        b.projeto.recursos().contem(recurso),
        "a outra cópia segue com o GLB"
    );

    let mut sel = Selecao::default();
    sel.selecionar_so(Item::Decoracao(g2));
    {
        let mut mundo =
            Mundo::novo(&mut b.projeto, &mut b.historico).com_selecao_do_modelo(&mut sel);
        b.planta.tecla(&mut mundo, TeclaDeComando::Delete);
    }
    assert!(
        !b.projeto.recursos().contem(recurso),
        "apagar a última tira o GLB"
    );

    b.historico
        .desfazer(&mut b.projeto)
        .unwrap()
        .expect("passo 2");
    assert!(b.projeto.recursos().contem(recurso), "desfazer traz o GLB");
    assert!(b.projeto.malhas().obter(g2).is_some());
    b.historico
        .desfazer(&mut b.projeto)
        .unwrap()
        .expect("passo 1");
    assert!(
        b.projeto.malhas().obter(g1).is_some(),
        "desfazer traz a primeira"
    );

    b.historico
        .refazer(&mut b.projeto)
        .unwrap()
        .expect("refazer 1");
    b.historico
        .refazer(&mut b.projeto)
        .unwrap()
        .expect("refazer 2");
    assert!(b.projeto.malhas().obter(g1).is_none());
    assert!(b.projeto.malhas().obter(g2).is_none());
    assert!(
        !b.projeto.recursos().contem(recurso),
        "refazer tira de novo"
    );
    b.projeto.validar().unwrap();
}
