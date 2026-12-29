//! I7 na sessão: o que será demolido sai do 3D por padrão, e volta com o item "Mostrar o que será
//! demolido" do menu Exibir. Não é desfeito nem gravado.

use editor::Sessao;
use modelo::Fase;
use vista3d::ReferenciaObjeto;

#[test]
fn sessao_esconde_o_que_sera_demolido_ate_o_item_de_exibir_ser_ligado() {
    let mut projeto = editor::exemplo::projeto_de_exemplo_com_obra();
    let parede = projeto
        .paredes()
        .iter()
        .map(|(id, _)| id)
        .next()
        .expect("o exemplo tem parede");
    projeto
        .transacao("Marcar a parede para demolir", |tx| {
            tx.alterar(parede, |p| p.fase = Fase::Demolir)
        })
        .expect("marcar a parede");
    let referencia = ReferenciaObjeto::Parede { parede };

    let mut sessao = Sessao::com_projeto(projeto);
    assert!(sessao.tem_a_demolir(), "o projeto tem o que demolir");
    assert!(!sessao.mostrar_a_demolir(), "por padrão, não mostra");
    assert!(
        !sessao
            .cena_da_obra()
            .objetos
            .iter()
            .any(|o| o.referencia == referencia),
        "a parede a demolir não aparece por padrão"
    );

    sessao.alternar_mostrar_a_demolir();
    assert!(sessao.mostrar_a_demolir());
    assert!(
        sessao
            .cena()
            .objetos
            .iter()
            .any(|o| o.referencia == referencia),
        "com a opção ligada, aparece na vista 3D"
    );

    sessao.alternar_mostrar_a_demolir();
    assert!(
        !sessao
            .cena_da_obra()
            .objetos
            .iter()
            .any(|o| o.referencia == referencia),
        "desligada de novo, some"
    );
    assert!(!sessao.pode_desfazer(), "não entra no desfazer por si");
}

/// MEN-2: alternar o que será demolido troca os ids da cena, então as caches que leem a cena (as caixas
/// P99 da planta) têm de ser refeitas. Antes, `alternar_mostrar_a_demolir` só zerava a cena, e a cache
/// seguia com a geração antiga.
#[test]
fn alternar_o_que_sera_demolido_refaz_as_caixas_da_planta() {
    let mut projeto = editor::exemplo::projeto_de_exemplo_com_obra();
    let parede = projeto
        .paredes()
        .iter()
        .map(|(id, _)| id)
        .next()
        .expect("o exemplo tem parede");
    projeto
        .transacao("Marcar a parede para demolir", |tx| {
            tx.alterar(parede, |p| p.fase = Fase::Demolir)
        })
        .expect("marcar a parede");

    let mut sessao = Sessao::com_projeto(projeto);
    sessao.planta_com(|_, _| ());
    let antes = sessao.caixas_p99_calculos();
    sessao.alternar_mostrar_a_demolir();
    sessao.planta_com(|_, _| ());
    assert_eq!(
        sessao.caixas_p99_calculos(),
        antes + 1,
        "alternar deve refazer as caixas P99 da planta"
    );
}

/// MEN-3: o lugar de inserir móvel e de importar sai da obra inteira, com o que será demolido dentro.
/// A parede a demolir é a mais à direita do exemplo, então sem ela a caixa da obra encolhe: o mesmo
/// comando não pode dar outra posição só pelo item "Mostrar o que será demolido".
#[test]
fn lugar_de_posicionar_nao_depende_do_item_mostrar_a_demolir() {
    let mut projeto = editor::exemplo::projeto_de_exemplo_com_obra();
    let mais_a_direita = projeto
        .paredes()
        .iter()
        .max_by(|a, b| a.1.fim.x.total_cmp(&b.1.fim.x))
        .map(|(id, _)| id)
        .expect("o exemplo tem parede");
    projeto
        .transacao("Marcar a parede para demolir", |tx| {
            tx.alterar(mais_a_direita, |p| p.fase = Fase::Demolir)
        })
        .expect("marcar a parede");

    let mut sessao = Sessao::com_projeto(projeto);
    let desligado = sessao.cena_para_posicionar().caixa();
    sessao.alternar_mostrar_a_demolir();
    let ligado = sessao.cena_para_posicionar().caixa();
    assert_eq!(
        desligado.max, ligado.max,
        "a obra para posicionar não pode mudar com o item do menu"
    );
    assert_eq!(desligado.min, ligado.min);
}

/// MEN-C: sem nada a demolir, inserir e importar não remontam a cena: o lugar de posicionar é a própria
/// cena da obra, já montada (a cache). Antes, cada inserção montava a cena inteira de novo, mesmo sem o
/// que demolir (481 ms contra 17 ms com a cena pronta, num projeto de 804 paredes).
#[test]
fn sem_nada_a_demolir_o_lugar_de_posicionar_reaproveita_a_cena_da_obra() {
    let projeto = editor::exemplo::projeto_de_exemplo_com_obra();
    let mut sessao = Sessao::com_projeto(projeto);
    assert!(!sessao.tem_a_demolir(), "o exemplo não tem o que demolir");
    let da_obra = sessao.cena_da_obra();
    let para_posicionar = sessao.cena_para_posicionar();
    assert!(
        std::sync::Arc::ptr_eq(&da_obra, &para_posicionar),
        "sem nada a demolir, a cena para posicionar é a da obra, sem remontar"
    );
}

/// BLOQ-1 (PR 3): com "Mostrar o que será demolido" ligado, a parede a demolir (3000 x 150, com porta de 900)
/// tem a mesma malha que a mesma parede existente. A vista 2D do corte e a fita leem essa malha: a vista sai
/// igual à da parede existente (a espessura é 150, o vão da porta é 900), e não se grava nada diferente.
#[test]
fn parede_a_demolir_com_o_item_ligado_desenha_e_mede_igual_a_existente() {
    use modelo::{
        Abertura, Ambiente, Id, LadoReferencia, Nivel, Parede, PontoPlanta, Projeto, TipoAbertura,
    };

    fn projeto_com_parede(fase: Fase) -> (Projeto, Id<Parede>) {
        let mut projeto = Projeto::novo("Reforma");
        let (parede, _) = projeto
            .transacao("Montar", |tx| {
                let terreo = tx.inserir(Nivel {
                    nome: "Térreo".into(),
                    elevacao: 0.0,
                    pe_direito: 2800.0,
                    ordem: 0,
                    etiquetas: vec![],
                });
                let sala = tx.inserir(Ambiente {
                    codigo: 0,
                    nome: "Sala".into(),
                    pe_direito: 2800.0,
                    ordem: 0,
                    nivel: Some(terreo),
                    etiquetas: vec![],
                });
                let parede = tx.inserir(Parede {
                    ambiente: sala,
                    nivel: None,
                    inicio: PontoPlanta::novo(0.0, 0.0),
                    fim: PontoPlanta::novo(3000.0, 0.0),
                    espessura: 150.0,
                    altura: 2600.0,
                    lado_referencia: LadoReferencia::Centro,
                    fase,
                    etiquetas: vec![],
                    material_face_esquerda: None,
                    material_face_direita: None,
                });
                tx.inserir(Abertura {
                    parede,
                    tipo: TipoAbertura::Porta,
                    posicao: 1000.0,
                    largura: 900.0,
                    altura: 2100.0,
                    peitoril: 0.0,
                    sentido: None,
                    detalhe: None,
                    fase,
                    etiquetas: vec![],
                });
                Ok(parede)
            })
            .expect("montar");
        (projeto, parede)
    }

    let (com_demolir, a_demolir) = projeto_com_parede(Fase::Demolir);
    let (existente, parede) = projeto_com_parede(Fase::Existente);
    let mut sessao_a = Sessao::com_projeto(com_demolir);
    sessao_a.alternar_mostrar_a_demolir();
    let mut sessao_e = Sessao::com_projeto(existente);

    // A malha da parede (a vista 2D e a fita leem só ela): a mesma, ponto a ponto.
    let achar = |cena: &vista3d::CenaVista, p: Id<Parede>| {
        cena.objetos
            .iter()
            .find(|o| o.referencia == ReferenciaObjeto::Parede { parede: p })
            .expect("a parede está na cena")
            .clone()
    };
    let objeto_a = achar(&sessao_a.cena(), a_demolir);
    let objeto_e = achar(&sessao_e.cena(), parede);
    assert_eq!(objeto_a.malha.posicoes, objeto_e.malha.posicoes);
    assert_eq!(objeto_a.malha.triangulos, objeto_e.malha.triangulos);
    // A espessura de 150 mm (a fita de canto a canto dá 150 sobre essa malha).
    let espessura = objeto_a.caixa.max[1] - objeto_a.caixa.min[1];
    assert!((espessura - 150.0).abs() < 1e-9, "espessura {espessura}");

    // A vista 2D do corte, com o plano a 1 m de altura, sai igual nos dois casos.
    let mut vistas = Vec::new();
    for sessao in [&mut sessao_a, &mut sessao_e] {
        assert!(sessao.definir_altura_corte_3d(1000.0));
        sessao.alternar_corte_3d();
        let pedido = sessao
            .preparar_vista_de_corte(100, false, "teste")
            .expect("pedido da vista");
        vistas.push(pedido.calcular().expect("vista do corte"));
    }
    // Cada entidade ganha um identificador novo a cada geração: compara-se a forma e as propriedades.
    let sem_ids = |v: &vista_corte::VistaDeCorte| {
        v.vista
            .documento
            .modelo
            .iter()
            .map(|e| (e.comuns.clone(), e.forma.clone()))
            .collect::<Vec<_>>()
    };
    assert!(
        !sem_ids(&vistas[1]).is_empty(),
        "a vista da parede existente tem linhas"
    );
    assert_eq!(vistas[0].nome, vistas[1].nome);
    assert_eq!(
        sem_ids(&vistas[0]),
        sem_ids(&vistas[1]),
        "a vista 2D do corte sai igual"
    );
}

/// L com a parede A fica e a B é a que será demolida. Só a A, pelos vértices da base (z = 0).
#[test]
fn l_com_a_vizinha_a_demolir_so_mostra_a_quina_com_o_item_ligado() {
    use modelo::{Ambiente, LadoReferencia, Parede, PontoPlanta, Projeto};

    let mut projeto = Projeto::novo("L com vizinha a demolir");
    let (ids, _) = projeto
        .transacao("L", |tx| {
            let ambiente = tx.inserir(Ambiente {
                codigo: 1,
                nome: "Sala".into(),
                pe_direito: 2700.0,
                ordem: 1,
                nivel: None,
                etiquetas: vec![],
            });
            let mut ids = Vec::new();
            for (de, ate, fase) in [
                ((0.0, 0.0), (4000.0, 0.0), Fase::Existente),
                ((0.0, 0.0), (0.0, 3000.0), Fase::Demolir),
            ] {
                ids.push(tx.inserir(Parede {
                    ambiente,
                    nivel: None,
                    inicio: PontoPlanta::novo(de.0, de.1),
                    fim: PontoPlanta::novo(ate.0, ate.1),
                    espessura: 150.0,
                    altura: 2700.0,
                    lado_referencia: LadoReferencia::Centro,
                    material_face_esquerda: None,
                    material_face_direita: None,
                    fase,
                    etiquetas: vec![],
                }));
            }
            Ok(ids)
        })
        .expect("transacao");
    let a = ids[0];
    let tem = |cena: &vista3d::CenaVista, ponto: [f64; 3]| {
        cena.objetos
            .iter()
            .find(|o| o.referencia == ReferenciaObjeto::Parede { parede: a })
            .expect("parede A na cena")
            .malha
            .posicoes
            .iter()
            .any(|q| (0..3).all(|k| (q[k] - ponto[k]).abs() < 1e-6))
    };

    let mut sessao = Sessao::com_projeto(projeto);
    // Item desligado: a B fica escondida, e a A fica reta, sem a quina de fora.
    let escondida = sessao.cena_da_obra();
    assert!(tem(&escondida, [0.0, -75.0, 0.0]), "A reta sem (0, -75)");
    assert!(
        !tem(&escondida, [-75.0, -75.0, 0.0]),
        "A com esquadria com a B escondida"
    );
    assert!(
        tem(&sessao.cena_para_posicionar(), [-75.0, -75.0, 0.0]),
        "o lugar de posicionar, desligado, sem a quina"
    );

    // Item ligado: a B entra na junção, e a A tem a quina de fora.
    sessao.alternar_mostrar_a_demolir();
    let mostrada = sessao.cena_da_obra();
    assert!(
        tem(&mostrada, [-75.0, -75.0, 0.0]),
        "ligado, sem a quina de fora"
    );
    assert!(
        tem(&sessao.cena_para_posicionar(), [-75.0, -75.0, 0.0]),
        "o lugar de posicionar, ligado, sem a quina"
    );
}
