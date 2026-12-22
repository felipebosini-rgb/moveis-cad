//! I7: o que será demolido (`Fase::Demolir`) não aparece no 3D por padrão, e aparece com a aparência
//! "A demolir" quando pedido. A cena fica como se o objeto não existisse, com os ids renumerados.

use modelo::{
    Ambiente, Fase, Id, LadoReferencia, Nivel, Parede, PerfilPilar, Pilar, PontoPlanta, Projeto,
};
use vista3d::reforma::{aplicar_fase_da_reforma, fase_do_objeto, projeto_tem_a_demolir};
use vista3d::{CenaVista, CenasImportadas, ReferenciaObjeto};

/// Térreo com uma sala, uma parede que fica, uma parede a demolir e um pilar a demolir.
/// `com_demolir = false` deixa tudo `Existente` (projeto sem nada a demolir).
struct Obra {
    projeto: Projeto,
    fica: Id<Parede>,
    demolir: Id<Parede>,
    pilar: Id<Pilar>,
}

fn obra(com_demolir: bool) -> Obra {
    let fase_demolir = if com_demolir {
        Fase::Demolir
    } else {
        Fase::Existente
    };
    let mut projeto = Projeto::novo("Reforma");
    let ((fica, demolir, pilar), _) = projeto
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
            let parede = |inicio: [f64; 2], fim: [f64; 2], fase: Fase| Parede {
                ambiente: sala,
                nivel: None,
                inicio: PontoPlanta::novo(inicio[0], inicio[1]),
                fim: PontoPlanta::novo(fim[0], fim[1]),
                espessura: 150.0,
                altura: 2600.0,
                lado_referencia: LadoReferencia::Centro,
                fase,
                etiquetas: vec![],
                material_face_esquerda: None,
                material_face_direita: None,
            };
            let fica = tx.inserir(parede([0.0, 0.0], [3000.0, 0.0], Fase::Existente));
            let demolir = tx.inserir(parede([0.0, 1500.0], [3000.0, 1500.0], fase_demolir));
            let pilar = tx.inserir(Pilar {
                nome: "Pilar".into(),
                nivel: terreo,
                ambiente: Some(sala),
                material: None,
                perfil: PerfilPilar::Retangular {
                    centro: PontoPlanta::novo(1500.0, 3000.0),
                    largura: 300.0,
                    profundidade: 300.0,
                    angulo_graus: 0.0,
                },
                elevacao_base: 0.0,
                altura: 2600.0,
                fase: fase_demolir,
                etiquetas: vec![],
            });
            Ok((fica, demolir, pilar))
        })
        .expect("montar");
    Obra {
        projeto,
        fica,
        demolir,
        pilar,
    }
}

fn tem(cena: &CenaVista, referencia: ReferenciaObjeto) -> bool {
    cena.objetos.iter().any(|o| o.referencia == referencia)
}

/// Por padrão a parede e o pilar a demolir somem; o que fica segue, com ids de 1 até a quantidade.
#[test]
fn a_demolir_some_da_cena_por_padrao_e_os_ids_ficam_seguidos() {
    let o = obra(true);
    let mut cena = CenaVista::montar(&o.projeto, &CenasImportadas::new());
    let antes = cena.objetos.len();
    assert!(tem(&cena, ReferenciaObjeto::Parede { parede: o.demolir }));
    assert!(tem(&cena, ReferenciaObjeto::Pilar { pilar: o.pilar }));

    aplicar_fase_da_reforma(&mut cena, &o.projeto, false);

    assert_eq!(cena.objetos.len(), antes - 2);
    assert!(!tem(&cena, ReferenciaObjeto::Parede { parede: o.demolir }));
    assert!(!tem(&cena, ReferenciaObjeto::Pilar { pilar: o.pilar }));
    assert!(tem(&cena, ReferenciaObjeto::Parede { parede: o.fica }));
    for (i, obj) in cena.objetos.iter().enumerate() {
        assert_eq!(obj.id as usize, i + 1, "o id é a posição mais 1");
    }
    // A seleção pelo que sumiu não acha nada e não quebra.
    assert_eq!(
        cena.id_de(ReferenciaObjeto::Parede { parede: o.demolir }),
        None
    );
}

/// Com a opção ligada, o que sai a demolir fica, com a aparência "A demolir" em todos os triângulos.
#[test]
fn mostrar_a_demolir_deixa_o_objeto_com_a_aparencia_propria() {
    let o = obra(true);
    let mut cena = CenaVista::montar(&o.projeto, &CenasImportadas::new());
    let antes = cena.objetos.len();

    aplicar_fase_da_reforma(&mut cena, &o.projeto, true);

    assert_eq!(cena.objetos.len(), antes, "nada sai com a opção ligada");
    let parede = cena
        .objetos
        .iter()
        .find(|x| x.referencia == ReferenciaObjeto::Parede { parede: o.demolir })
        .expect("a parede a demolir");
    let id_a_demolir = parede.malha.aparencias.first().copied().expect("aparência");
    assert!(!parede.malha.triangulos.is_empty());
    assert!(parede.malha.aparencias.iter().all(|a| *a == id_a_demolir));
    let nome = &cena.aparencias[id_a_demolir as usize - 1].nome;
    assert_eq!(nome, "A demolir");
    // O que fica não ganha essa aparência.
    let fica = cena
        .objetos
        .iter()
        .find(|x| x.referencia == ReferenciaObjeto::Parede { parede: o.fica })
        .expect("a parede que fica");
    assert!(fica.malha.aparencias.iter().all(|a| *a != id_a_demolir));
}

/// Sem nada a demolir, a cena fica igual (nem objeto sai, nem aparência nova entra).
#[test]
fn projeto_sem_demolir_nao_muda_a_cena() {
    let o = obra(false);
    let mut cena = CenaVista::montar(&o.projeto, &CenasImportadas::new());
    let objetos = cena.objetos.len();
    let aparencias = cena.aparencias.len();

    aplicar_fase_da_reforma(&mut cena, &o.projeto, false);
    aplicar_fase_da_reforma(&mut cena, &o.projeto, true);

    assert_eq!(cena.objetos.len(), objetos);
    assert_eq!(cena.aparencias.len(), aparencias);
    assert!(!projeto_tem_a_demolir(&o.projeto));
}

#[test]
fn a_fase_vem_do_projeto_e_so_os_objetos_de_obra_tem() {
    let o = obra(true);
    assert_eq!(
        fase_do_objeto(&o.projeto, &ReferenciaObjeto::Parede { parede: o.demolir }),
        Some(Fase::Demolir)
    );
    assert_eq!(
        fase_do_objeto(&o.projeto, &ReferenciaObjeto::Parede { parede: o.fica }),
        Some(Fase::Existente)
    );
    assert_eq!(
        fase_do_objeto(&o.projeto, &ReferenciaObjeto::Pilar { pilar: o.pilar }),
        Some(Fase::Demolir)
    );
    assert!(projeto_tem_a_demolir(&o.projeto));
}
