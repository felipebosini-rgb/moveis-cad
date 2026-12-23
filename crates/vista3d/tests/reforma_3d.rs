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

/// Item 5 da revisão do PR 3 (corrigido no BLOQ-1): com a nova geometria no mesmo lugar, cada triângulo
/// "A demolir" fica 2 mm à frente da face nova, na direção da própria normal, **nos vértices montados para a
/// GPU**. A malha continua exata (a medida, a vista 2D do corte e a fita leem a malha e dão 150 na espessura).
/// As duas paredes têm a mesma geometria, então a triangulação é a mesma e os triângulos se pareiam.
#[test]
fn face_a_demolir_fica_a_frente_da_nova_com_a_mesma_geometria() {
    use vista3d::matematica::{dot, normalizar, subtrair};
    use vista3d::montagem::{Vertice, montar_vertices};

    let mut projeto = Projeto::novo("Reforma");
    let ((demolir, nova), _) = projeto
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
            let parede = |fase: Fase| Parede {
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
            };
            let demolir = tx.inserir(parede(Fase::Demolir));
            let nova = tx.inserir(parede(Fase::Construir));
            Ok((demolir, nova))
        })
        .expect("montar");
    let mut cena = CenaVista::montar(&projeto, &CenasImportadas::new());
    aplicar_fase_da_reforma(&mut cena, &projeto, true);

    let achar = |parede| {
        cena.objetos
            .iter()
            .find(|o| o.referencia == ReferenciaObjeto::Parede { parede })
            .expect("a parede está na cena")
    };
    let vermelha = achar(demolir);
    let nova_obj = achar(nova);
    assert_eq!(
        vermelha.malha.triangulos, nova_obj.malha.triangulos,
        "a mesma geometria tem a mesma triangulação"
    );
    // A malha é a exata: a medida, a vista 2D do corte e a fita leem só ela (BLOQ-1).
    assert_eq!(
        vermelha.malha.posicoes, nova_obj.malha.posicoes,
        "a malha da parede a demolir é a da existente"
    );
    assert_eq!(vermelha.afastamento_do_desenho_mm, 2.0);
    assert_eq!(nova_obj.afastamento_do_desenho_mm, 0.0);

    // Os vértices montados (a GPU e o Realista) saem 2 mm à frente, na direção da normal do triângulo.
    let vertices = montar_vertices(&cena, [0.0; 3]);
    let de =
        |id: u32| -> Vec<Vertice> { vertices.iter().filter(|v| v.id == id).copied().collect() };
    let (vs_vermelha, vs_nova) = (de(vermelha.id), de(nova_obj.id));
    assert_eq!(vs_vermelha.len(), 3 * vermelha.malha.triangulos.len());
    assert_eq!(vs_nova.len(), vs_vermelha.len());
    let mut conferidos = 0;
    for (pv, pn) in vs_vermelha.chunks(3).zip(vs_nova.chunks(3)) {
        let normal = normalizar([
            pn[0].normal[0] as f64,
            pn[0].normal[1] as f64,
            pn[0].normal[2] as f64,
        ]);
        if dot(normal, normal) < 0.5 {
            continue;
        }
        conferidos += 1;
        for k in 0..3 {
            let a = pv[k].posicao.map(f64::from);
            let b = pn[k].posicao.map(f64::from);
            let folga = dot(subtrair(a, b), normal);
            assert!(
                (folga - 2.0).abs() < 1e-3,
                "o canto {k} do triângulo vermelho está {folga} mm à frente da face nova (esperado 2)"
            );
            // E sai só na direção da normal (não de lado).
            let lado = subtrair(
                subtrair(a, b),
                [normal[0] * 2.0, normal[1] * 2.0, normal[2] * 2.0],
            );
            assert!(
                dot(lado, lado).sqrt() < 1e-3,
                "o afastamento não é na normal: sobra {lado:?}"
            );
        }
    }
    assert!(conferidos > 0, "nenhum triângulo foi conferido");
}

/// Sem afastamento, os vértices montados saem bit a bit iguais à posição da malha, relativa à origem (a
/// mudança do afastamento não mexe no que já era).
#[test]
fn sem_afastamento_os_vertices_montados_sao_a_posicao_da_malha_bit_a_bit() {
    use vista3d::matematica::relativo_f32;
    use vista3d::montagem::montar_vertices;

    let o = obra(false);
    let cena = CenaVista::montar(&o.projeto, &CenasImportadas::new());
    let origem = [1234.5, -678.25, 9.0];
    let vertices = montar_vertices(&cena, origem);
    let mut k = 0;
    for obj in &cena.objetos {
        assert_eq!(obj.afastamento_do_desenho_mm, 0.0);
        for t in &obj.malha.triangulos {
            for canto in t {
                let esperado = relativo_f32(obj.malha.posicoes[*canto as usize], origem);
                let v = vertices[k];
                assert_eq!(v.id, obj.id);
                assert_eq!(
                    v.posicao.map(f32::to_bits),
                    esperado.map(f32::to_bits),
                    "vértice {k} de {}",
                    obj.nome
                );
                k += 1;
            }
        }
    }
    assert_eq!(k, vertices.len());
}

/// A cópia da cena para a BVH da luz indireta (ver `cena_do_desenho`) tem, para a parede a demolir, os mesmos
/// cantos que a rasterização monta: a luz indireta e o desenho veem a mesma superfície. Quem não tem
/// afastamento fica como está (a cópia nem existe).
#[test]
fn a_copia_para_a_bvh_tem_a_mesma_superficie_que_o_desenho() {
    use vista3d::montagem::{cena_do_desenho, montar_vertices};

    let o = obra(true);
    let mut cena = CenaVista::montar(&o.projeto, &CenasImportadas::new());
    aplicar_fase_da_reforma(&mut cena, &o.projeto, true);
    let copia = cena_do_desenho(&cena).expect("há uma parede com afastamento");
    assert_eq!(copia.objetos.len(), cena.objetos.len());

    let vertices = montar_vertices(&cena, [0.0; 3]);
    for (obj, copiado) in cena.objetos.iter().zip(&copia.objetos) {
        assert_eq!(obj.id, copiado.id);
        assert_eq!(obj.malha.triangulos.len(), copiado.malha.triangulos.len());
        let da_malha: Vec<[f32; 3]> = vertices
            .iter()
            .filter(|v| v.id == obj.id)
            .map(|v| v.posicao)
            .collect();
        let da_copia: Vec<[f32; 3]> = copiado
            .malha
            .triangulos
            .iter()
            .flat_map(|t| t.map(|i| copiado.malha.posicoes[i as usize].map(|x| x as f32)))
            .collect();
        assert_eq!(da_malha.len(), da_copia.len());
        for (a, b) in da_malha.iter().zip(&da_copia) {
            for c in 0..3 {
                assert!((a[c] - b[c]).abs() < 1e-3, "{a:?} != {b:?}");
            }
        }
    }

    let sem = CenaVista::montar(&o.projeto, &CenasImportadas::new());
    assert!(
        cena_do_desenho(&sem).is_none(),
        "sem afastamento, não há cópia"
    );
}

/// Uma sala com uma parede de 3000 mm e uma porta nela, cada uma com a fase dada (I2 da revisão do PR 8).
fn parede_com_porta(fase_parede: Fase, fase_porta: Fase) -> (Projeto, Id<Parede>) {
    let mut projeto = Projeto::novo("Porta na reforma");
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
                fase: fase_parede,
                etiquetas: vec![],
                material_face_esquerda: None,
                material_face_direita: None,
            });
            tx.inserir(modelo::Abertura {
                parede,
                tipo: modelo::TipoAbertura::Porta,
                posicao: 1000.0,
                largura: 800.0,
                altura: 2100.0,
                peitoril: 0.0,
                sentido: None,
                detalhe: None,
                fase: fase_porta,
                etiquetas: vec![],
            });
            Ok(parede)
        })
        .expect("montar");
    (projeto, parede)
}

/// I2 (revisão do PR 8): a porta de uma parede a demolir vai junto com a parede. Antes, com a porta
/// "Existente", a parede sumia e a porta ficava flutuando na cena.
#[test]
fn porta_de_parede_a_demolir_vai_junto_mesmo_com_a_porta_existente() {
    let (projeto, parede) = parede_com_porta(Fase::Demolir, Fase::Existente);
    let (id_porta, _) = projeto.aberturas().iter().next().expect("a porta");
    let porta = ReferenciaObjeto::Abertura { abertura: id_porta };
    assert_eq!(fase_do_objeto(&projeto, &porta), Some(Fase::Demolir));

    let mut escondida = CenaVista::montar(&projeto, &CenasImportadas::new());
    aplicar_fase_da_reforma(&mut escondida, &projeto, false);
    assert!(!tem(&escondida, ReferenciaObjeto::Parede { parede }));
    assert!(
        !tem(&escondida, porta),
        "com o item desligado, a porta não fica sem a parede"
    );

    let mut mostrada = CenaVista::montar(&projeto, &CenasImportadas::new());
    aplicar_fase_da_reforma(&mut mostrada, &projeto, true);
    for referencia in [ReferenciaObjeto::Parede { parede }, porta] {
        let obj = mostrada
            .objetos
            .iter()
            .find(|o| o.referencia == referencia)
            .expect("a parede e a porta aparecem");
        let id = obj.malha.aparencias.first().copied().expect("aparência");
        assert_eq!(mostrada.aparencias[id as usize - 1].nome, "A demolir");
    }
}

/// Só a porta a demolir (a parede fica): o item "Mostrar o que será demolido" tem de ficar habilitado.
/// Sem as aberturas na conta, `projeto_tem_a_demolir` devolvia falso e a porta não podia ser mostrada
/// (defeito 3 da revisão 2 do PR 8).
#[test]
fn so_a_porta_a_demolir_habilita_mostrar_o_que_sera_demolido() {
    let (so_porta, _) = parede_com_porta(Fase::Existente, Fase::Demolir);
    assert!(
        projeto_tem_a_demolir(&so_porta),
        "a porta a demolir conta como algo a demolir"
    );
    let (nada, _) = parede_com_porta(Fase::Existente, Fase::Existente);
    assert!(
        !projeto_tem_a_demolir(&nada),
        "sem nada a demolir, não conta"
    );
}

/// A porta de parede que fica, mas com a porta a demolir, sai da cena (a fase da própria abertura).
#[test]
fn porta_a_demolir_em_parede_que_fica_sai_sozinha() {
    let (projeto, parede) = parede_com_porta(Fase::Existente, Fase::Demolir);
    let (id_porta, _) = projeto.aberturas().iter().next().expect("a porta");
    let porta = ReferenciaObjeto::Abertura { abertura: id_porta };
    let mut cena = CenaVista::montar(&projeto, &CenasImportadas::new());
    aplicar_fase_da_reforma(&mut cena, &projeto, false);
    assert!(tem(&cena, ReferenciaObjeto::Parede { parede }));
    assert!(!tem(&cena, porta));
}
