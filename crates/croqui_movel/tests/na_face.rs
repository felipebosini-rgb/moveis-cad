//! Os móveis da parede (`moveis_da_face`): medidas como quem olha, o que cumpre a regra, a
//! parede que andou e o `simples`. Números escritos à mão; nada calculado com a fórmula do código.

mod comum;

use chapas::IdsAleatorios;
use comum::{
    Cena, Planta, Sentido, balcao_em_l, cena, chapa, face_de, item, movel_livre, mover_linha_y,
    perto, planta, pt, ret, sala_girada,
};
use croqui::elevacao::{Face, face, face_no_toque};
use croqui_movel::{MovelDaFace, Retangulo, TipoDeMovel, criar_movel, moveis_da_face};
use editor::Sessao;
use modelo::{
    Ajuste, Alvo, Canto, Chave, Conteudo, FolhasDeCorrer, Frente, Id, Item, Lado,
    LadoDoTamponamento, LadoPorta, LadoReferencia, MontagemCorrer, Movel, Mudanca, Papel, Parte,
    Passa, PontoPlanta, Receita, RegraFuracao, Sobreposicao, Tamanho, Tamponamento, TipoDeCanto,
    TipoFrente, Trecho, Vao,
};
use modelo::{LadoDoArremate, Medida};

const SEIS_CASOS: [(Sentido, LadoReferencia); 6] = [
    (Sentido::OesteLeste, LadoReferencia::Centro),
    (Sentido::OesteLeste, LadoReferencia::Esquerdo),
    (Sentido::OesteLeste, LadoReferencia::Direito),
    (Sentido::LesteOeste, LadoReferencia::Centro),
    (Sentido::LesteOeste, LadoReferencia::Esquerdo),
    (Sentido::LesteOeste, LadoReferencia::Direito),
];

/// A face de frente da parede `parede` da planta, vista pelo toque em `(x, y)`.
fn face_em(p: &Planta, parede: Id<modelo::Parede>, x: f64, y: f64) -> Face {
    let alvo = face_no_toque(&p.projeto, p.nivel, parede, PontoPlanta::novo(x, y))
        .expect("o toque acha uma face");
    face(&p.projeto, p.nivel, &alvo).expect("a face existe")
}

/// Cria o móvel na face da parede de baixo da `cena` (toque em x 2000, y −75).
fn criar_no_baixo(c: &mut Cena, tipo: TipoDeMovel, r: Retangulo) -> Id<Movel> {
    let f = face_de(c, c.baixo, 2000.0, -75.0);
    let (criado, _) =
        criar_movel(&mut c.projeto, &f, tipo, &r, &mut IdsAleatorios).expect("o móvel é criado");
    criado.movel
}

/// O móvel `id` na face de baixo, como a lista a dá (com a face refeita).
fn visto(c: &Cena, id: Id<Movel>) -> MovelDaFace {
    let f = face_de(c, c.baixo, 2000.0, -75.0);
    moveis_da_face(&c.projeto, &f)
        .expect("a face")
        .into_iter()
        .find(|m| m.movel == id)
        .expect("o móvel está na face")
}

/// Troca a receita do móvel numa transação, sem recalcular as chapas. O contador de nós sobe
/// para 9100, para os números de teste (9000 e em diante) entrarem.
fn trocar_receita(c: &mut Cena, id: Id<Movel>, mudanca: impl Fn(&mut Receita)) {
    c.projeto
        .transacao("trocar a receita", |tx| {
            tx.alterar(id, |m: &mut Movel| {
                let r = m.receita.as_mut().expect("o móvel tem receita");
                r.proximo_no = 9100;
                mudanca(r);
            })?;
            Ok(())
        })
        .expect("troca de receita");
}

fn frente(no: u32, tipo: TipoFrente, cobre: Vec<u32>) -> Frente {
    Frente {
        no,
        cobre,
        tipo,
        sobreposicao: Sobreposicao::Total,
        dobradica: None,
        puxador: None,
        pistao: None,
        ligacao: None,
        correr: None,
    }
}

fn prateleira_regulavel(no: u32) -> Item {
    Item::PrateleirasRegulaveis {
        no,
        quantidade: 3,
        recuo: modelo::Medida::de_decimos(0),
    }
}

fn prateleira_fixa(no: u32) -> Item {
    Item::PrateleiraFixa {
        no,
        altura: Tamanho::Proporcao(1),
    }
}

#[test]
fn balcao_aparece_com_as_medidas_de_quem_olha() {
    let mut c = cena(0.0);
    let id = criar_no_baixo(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0));
    let f = face_de(&c, c.baixo, 2000.0, -75.0);
    let lista = moveis_da_face(&c.projeto, &f).expect("a face");
    assert_eq!(lista.len(), 1);
    let m = &lista[0];
    assert_eq!(m.movel, id);
    assert!(perto(m.distancia, 500.0), "distancia {}", m.distancia);
    assert!(perto(m.largura, 800.0), "largura {}", m.largura);
    assert!(perto(m.base, 0.0), "base {}", m.base);
    assert!(perto(m.altura, 870.0), "altura {}", m.altura);
    assert!(
        perto(m.profundidade, 560.0),
        "profundidade {}",
        m.profundidade
    );
    assert!(perto(m.afastamento, 0.0), "afastamento {}", m.afastamento);
    assert!(m.no_piso);
    assert!(m.muda_de_lugar);
    assert!(m.muda_de_medida);
}

#[test]
fn aereo_fica_suspenso_com_a_base_de_quem_olha() {
    let mut c = cena(0.0);
    let id = criar_no_baixo(
        &mut c,
        TipoDeMovel::Aereo,
        ret(1500.0, 2300.0, 1400.0, 2100.0),
    );
    let m = visto(&c, id);
    assert!(perto(m.base, 1400.0), "base {}", m.base);
    assert!(perto(m.altura, 700.0), "altura {}", m.altura);
    assert!(
        perto(m.profundidade, 350.0),
        "profundidade {}",
        m.profundidade
    );
    assert!(!m.no_piso);
}

#[test]
fn aereo_com_o_nivel_na_cota_3000_tem_a_mesma_base() {
    let mut c = cena(3000.0);
    let id = criar_no_baixo(
        &mut c,
        TipoDeMovel::Aereo,
        ret(1500.0, 2300.0, 1400.0, 2100.0),
    );
    let m = visto(&c, id);
    assert!(perto(m.base, 1400.0), "base {}", m.base);
    assert!(!m.no_piso);
}

#[test]
fn balcao_nos_seis_casos_de_sentido_e_lado_com_a_sala_girada() {
    let mut falhas = Vec::new();
    for (sentido, lado) in SEIS_CASOS {
        let mut p = sala_girada(sentido, lado, 30.0, false);
        let parede = p.paredes[3];
        let alvo = face_no_toque(&p.projeto, p.nivel, parede, pt(2000.0, 50.0, 30.0))
            .expect("o toque acha uma face");
        let f = face(&p.projeto, p.nivel, &alvo).expect("a face existe");
        let (criado, _) = criar_movel(
            &mut p.projeto,
            &f,
            TipoDeMovel::Base,
            &ret(500.0, 1300.0, 40.0, 870.0),
            &mut IdsAleatorios,
        )
        .expect("o móvel é criado");
        let lista = moveis_da_face(&p.projeto, &f).expect("a face");
        let onde = format!("{sentido:?} {lado:?}");
        if lista.len() != 1 {
            falhas.push(format!("{onde}: {} móveis em vez de 1", lista.len()));
            continue;
        }
        let m = &lista[0];
        if m.movel != criado.movel
            || !perto(m.distancia, 500.0)
            || !perto(m.largura, 800.0)
            || !perto(m.base, 0.0)
            || !perto(m.altura, 870.0)
            || !perto(m.profundidade, 560.0)
            || !perto(m.afastamento, 0.0)
            || !m.no_piso
            || !m.muda_de_lugar
            || !m.muda_de_medida
        {
            falhas.push(format!("{onde}: {m:?}"));
        }
    }
    assert!(
        falhas.is_empty(),
        "casos que não batem:\n{}",
        falhas.join("\n")
    );
}

#[test]
fn o_movel_nao_aparece_vendo_a_parede_do_outro_lado() {
    let mut p = sala_girada(Sentido::OesteLeste, LadoReferencia::Centro, 0.0, true);
    let parede = p.paredes[4];
    let do_comodo = face_em(&p, parede, 2000.0, 50.0);
    criar_movel(
        &mut p.projeto,
        &do_comodo,
        TipoDeMovel::Base,
        &ret(500.0, 1300.0, 40.0, 870.0),
        &mut IdsAleatorios,
    )
    .expect("o móvel é criado");
    let do_comodo_de_novo = face_em(&p, parede, 2000.0, 50.0);
    assert_eq!(
        moveis_da_face(&p.projeto, &do_comodo_de_novo)
            .expect("a face")
            .len(),
        1
    );
    let do_corredor = face_em(&p, parede, 2000.0, -100.0);
    assert!(
        moveis_da_face(&p.projeto, &do_corredor)
            .expect("a face")
            .is_empty()
    );
}

#[test]
fn parede_solta_do_lado_centro_tem_afastamento_zero() {
    let mut p = planta(&[(
        PontoPlanta::novo(0.0, 0.0),
        PontoPlanta::novo(3000.0, 0.0),
        LadoReferencia::Centro,
        150.0,
    )]);
    let parede = p.paredes[0];
    let f = face_em(&p, parede, 1500.0, 50.0);
    let (criado, _) = criar_movel(
        &mut p.projeto,
        &f,
        TipoDeMovel::Base,
        &ret(500.0, 1300.0, 40.0, 870.0),
        &mut IdsAleatorios,
    )
    .expect("o móvel é criado");
    let lista = moveis_da_face(&p.projeto, &f).expect("a face");
    assert_eq!(lista.len(), 1);
    assert_eq!(lista[0].movel, criado.movel);
    assert!(
        perto(lista[0].afastamento, 0.0),
        "afastamento {}",
        lista[0].afastamento
    );
}

#[test]
fn parede_que_andou_para_fora_deixa_o_movel_afastado_120() {
    let mut c = cena(0.0);
    let id = criar_no_baixo(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0));
    // A parede de baixo anda 120 mm para baixo: a face fica 120 mm mais longe.
    mover_linha_y(&mut c.projeto, -75.0, -195.0);
    let f = face_de(&c, c.baixo, 2000.0, -195.0);
    let m = moveis_da_face(&c.projeto, &f)
        .expect("a face")
        .into_iter()
        .find(|m| m.movel == id)
        .expect("o móvel está na face");
    assert!(perto(m.afastamento, 120.0), "afastamento {}", m.afastamento);
}

#[test]
fn parede_que_andou_para_dentro_deixa_o_movel_menos_120() {
    let mut c = cena(0.0);
    let id = criar_no_baixo(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0));
    // A parede de baixo anda 120 mm para cima: o móvel fica 120 mm dentro da parede.
    mover_linha_y(&mut c.projeto, -75.0, 45.0);
    let f = face_de(&c, c.baixo, 2000.0, 45.0);
    let m = moveis_da_face(&c.projeto, &f)
        .expect("a face")
        .into_iter()
        .find(|m| m.movel == id)
        .expect("o móvel está na face");
    assert!(
        perto(m.afastamento, -120.0),
        "afastamento {}",
        m.afastamento
    );
}

#[test]
fn simples_aceita_o_que_se_muda_pela_medida_e_recusa_o_resto() {
    let base_de = || {
        let mut c = cena(0.0);
        let id = criar_no_baixo(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0));
        (c, id)
    };
    let cobre_do_vao = |r: &Receita| r.trechos[0].interior.no;

    // Aceitos: porta, par de portas, prateleiras regulável e fixa, vão dividido com prateleiras.
    let (mut c, id) = base_de();
    trocar_receita(&mut c, id, |r| {
        let cobre = vec![cobre_do_vao(r)];
        r.trechos[0].frentes = vec![frente(
            9010,
            TipoFrente::Porta {
                lado: LadoPorta::Esquerda,
            },
            cobre,
        )];
    });
    assert!(visto(&c, id).muda_de_medida, "porta");

    let (mut c, id) = base_de();
    trocar_receita(&mut c, id, |r| {
        let cobre = vec![cobre_do_vao(r)];
        r.trechos[0].frentes = vec![frente(9010, TipoFrente::ParDePortas, cobre)];
    });
    assert!(visto(&c, id).muda_de_medida, "par de portas");

    let (mut c, id) = base_de();
    trocar_receita(&mut c, id, |r| {
        r.trechos[0].interior.conteudo = Conteudo::Livre(vec![prateleira_regulavel(9001)]);
    });
    assert!(visto(&c, id).muda_de_medida, "prateleira regulável");

    let (mut c, id) = base_de();
    trocar_receita(&mut c, id, |r| {
        r.trechos[0].interior.conteudo = Conteudo::Livre(vec![prateleira_fixa(9001)]);
    });
    assert!(visto(&c, id).muda_de_medida, "prateleira fixa");

    let (mut c, id) = base_de();
    trocar_receita(&mut c, id, |r| {
        r.trechos[0].interior = Vao {
            no: 9000,
            conteudo: Conteudo::Dividido {
                sentido: modelo::Sentido::Vertical,
                partes: vec![
                    Parte::nova(
                        Tamanho::Proporcao(1),
                        Vao {
                            no: 9002,
                            conteudo: Conteudo::Livre(vec![prateleira_regulavel(9003)]),
                        },
                    ),
                    Parte::nova(
                        Tamanho::Proporcao(1),
                        Vao {
                            no: 9004,
                            conteudo: Conteudo::Livre(vec![prateleira_fixa(9005)]),
                        },
                    ),
                ],
            },
        };
    });
    assert!(visto(&c, id).muda_de_medida, "vão dividido com prateleiras");

    // Recusados: gaveteiro, cabideiro, basculante, de correr, ajuste manual, tamponamento e dois
    // trechos.
    // As ferragens da receita têm de existir no projeto (a transação confere a referência).
    let (mut c, id) = base_de();
    let corredica = c
        .projeto
        .transacao("ferragem de teste", |tx| {
            Ok(tx.inserir(item("COR-45", RegraFuracao::corredica_telescopica())))
        })
        .expect("ferragem de teste")
        .0;
    trocar_receita(&mut c, id, |r| {
        r.trechos[0].interior.conteudo = Conteudo::Livre(vec![Item::Gaveteiro {
            no: 9001,
            frentes: vec![Tamanho::Proporcao(1)],
            corredica,
            puxador: None,
            construcao: Default::default(),
        }]);
    });
    assert!(!visto(&c, id).muda_de_medida, "gaveteiro");

    let (mut c, id) = base_de();
    let tubo = c
        .projeto
        .transacao("ferragem de teste", |tx| {
            Ok(tx.inserir(item("TUBO-OVAL", RegraFuracao::tubo_cabideiro())))
        })
        .expect("ferragem de teste")
        .0;
    trocar_receita(&mut c, id, |r| {
        r.trechos[0].interior.conteudo = Conteudo::Livre(vec![Item::Cabideiro {
            no: 9001,
            tubo,
            suporte: None,
            distancia_topo: None,
        }]);
    });
    assert!(!visto(&c, id).muda_de_medida, "cabideiro");

    let (mut c, id) = base_de();
    trocar_receita(&mut c, id, |r| {
        let cobre = vec![cobre_do_vao(r)];
        r.trechos[0].frentes = vec![frente(9010, TipoFrente::Basculante, cobre)];
    });
    assert!(!visto(&c, id).muda_de_medida, "basculante");

    let (mut c, id) = base_de();
    trocar_receita(&mut c, id, |r| {
        let cobre = vec![cobre_do_vao(r)];
        let mut de_correr = frente(9010, TipoFrente::Correr, cobre);
        de_correr.correr = Some(FolhasDeCorrer {
            montagem: MontagemCorrer::Interna,
            larguras: vec![Tamanho::Proporcao(1), Tamanho::Proporcao(1)],
            trilho: None,
            roldanas: None,
        });
        r.trechos[0].frentes = vec![de_correr];
    });
    assert!(!visto(&c, id).muda_de_medida, "porta de correr");

    let (mut c, id) = base_de();
    c.projeto
        .transacao("ajuste manual", |tx| {
            let material = tx.inserir(chapa("MDF-B18", "MDF Branco 18", 18, false));
            tx.alterar(id, |m: &mut Movel| {
                m.ajustes = vec![Ajuste {
                    alvo: Alvo::Chapa(Chave::no_trecho(0, 1, Papel::PrateleiraFixa, 0)),
                    mudanca: Mudanca::Material(material),
                }];
            })?;
            Ok(())
        })
        .expect("ajuste");
    assert!(!visto(&c, id).muda_de_medida, "ajuste manual");

    let (mut c, id) = base_de();
    trocar_receita(&mut c, id, |r| {
        r.trechos[0].acabamentos.tamponamento[LadoDoTamponamento::Esquerdo as usize] =
            Some(Tamponamento {
                material: None,
                avanco_frontal: None,
            });
    });
    let tampo = visto(&c, id);
    assert!(!tampo.muda_de_medida, "tamponamento");
    assert!(
        tampo.muda_de_lugar,
        "tamponamento continua mudando de lugar"
    );

    let (mut c, id) = base_de();
    trocar_receita(&mut c, id, |r| {
        let caixa = r.trechos[0].caixa.clone();
        r.trechos.push(Trecho {
            caixa,
            interior: Vao {
                no: 9050,
                conteudo: Conteudo::Livre(vec![]),
            },
            frentes: vec![],
            acabamentos: Default::default(),
        });
        // Dois trechos pedem um canto entre eles (cego, encostado, sem régua).
        r.cantos = vec![Canto {
            virada: Lado::Esquerda,
            passa: Passa::Primeiro,
            tipo: TipoDeCanto::Cego,
            regua: modelo::Medida::ZERO,
        }];
    });
    let dois = visto(&c, id);
    assert!(!dois.muda_de_medida, "dois trechos");
    assert!(!dois.muda_de_lugar, "dois trechos não mudam de lugar");
}

#[test]
fn face_velha_depois_de_a_parede_andar_recusa() {
    let mut c = cena(0.0);
    criar_no_baixo(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0));
    let velha = face_de(&c, c.baixo, 2000.0, -75.0);
    mover_linha_y(&mut c.projeto, -75.0, -195.0);
    let erro = moveis_da_face(&c.projeto, &velha).expect_err("a face velha é recusada");
    assert_eq!(erro, "Essa parede mudou. Toque nela de novo.");
}

/// Uma medida em mm, para o editor.
fn medida(v: f64) -> Medida {
    Medida::de_mm(v).expect("medida")
}

/// Passa o projeto da cena pelo editor (a parede e o cômodo não mudam).
fn com_o_editor(c: &mut Cena, mudar: impl FnOnce(&mut Sessao)) {
    let mut s = Sessao::com_projeto(c.projeto.clone());
    mudar(&mut s);
    c.projeto = s.projeto().clone();
}

#[test]
fn arremate_esquerdo_nao_entra_na_medida_do_balcao() {
    // Balcão de 30 a 830 e arremate à esquerda com folga 30: a régua fica de fora da medida.
    let mut c = cena(0.0);
    let id = criar_no_baixo(&mut c, TipoDeMovel::Base, ret(30.0, 830.0, 40.0, 870.0));
    com_o_editor(&mut c, |s| {
        s.alternar_arremate(id, 0, LadoDoArremate::Esquerdo, Some(medida(30.0)))
            .expect("o arremate entra");
    });
    let v = visto(&c, id);
    assert!(perto(v.distancia, 30.0), "distancia {}", v.distancia);
    assert!(perto(v.largura, 800.0), "largura {}", v.largura);
}

#[test]
fn tamponamento_dos_dois_lados_entra_na_medida_do_balcao() {
    // Caixa de 500 a 1300 com 18 mm de tamponamento de cada lado: a medida é a da união.
    let mut c = cena(0.0);
    let id = criar_no_baixo(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0));
    com_o_editor(&mut c, |s| {
        s.alternar_tamponamento(id, 0, LadoDoTamponamento::Esquerdo)
            .expect("tamponamento esquerdo");
        s.alternar_tamponamento(id, 0, LadoDoTamponamento::Direito)
            .expect("tamponamento direito");
    });
    let v = visto(&c, id);
    assert!(perto(v.distancia, 482.0), "distancia {}", v.distancia);
    assert!(perto(v.largura, 836.0), "largura {}", v.largura);
}

#[test]
fn chao_a_900_do_piso_nao_esta_no_piso() {
    // Móvel pousado direto no chão, a 900 do piso: a base não é zero, então `no_piso` é falso.
    let mut c = cena(0.0);
    let id = criar_no_baixo(&mut c, TipoDeMovel::Base, ret(500.0, 1300.0, 40.0, 870.0));
    trocar_receita(&mut c, id, |r| {
        for t in r.trechos.iter_mut() {
            t.caixa.base = modelo::Base::Chao;
        }
    });
    chapas::recalcular_movel(&mut c.projeto, id, &mut IdsAleatorios).expect("recalcula");
    c.projeto
        .transacao("pousar a 900", |tx| {
            tx.alterar(id, |m: &mut Movel| m.posicao.translacao[2] = 900.0)?;
            Ok(())
        })
        .expect("pousa");
    let v = visto(&c, id);
    assert!(perto(v.base, 900.0), "base {}", v.base);
    assert!(!v.no_piso, "um móvel a 900 do piso não está no piso");
}

#[test]
fn balcao_da_sala_nao_aparece_na_face_da_cozinha_do_outro_lado_do_t() {
    // Parede de baixo de x 0 a 6000 (y 0), com a divisória em T em x = 2500 até o eixo dela.
    // Sala: face de dentro de x 75 a 2425 (largura 2350, canto esquerdo de quem olha em x 2425).
    // Cozinha: face de x 2575 a 5925 (largura 3350, canto esquerdo em x 5925). Ambas em y 75.
    // Balcão `ret(500, 1300, 40, 870)` na sala: distância 500, do x 1125 ao x 1925 do mundo.
    let c = LadoReferencia::Centro;
    let mut p = planta(&[
        (
            PontoPlanta::novo(0.0, 0.0),
            PontoPlanta::novo(6000.0, 0.0),
            c,
            150.0,
        ),
        (
            PontoPlanta::novo(6000.0, 0.0),
            PontoPlanta::novo(6000.0, 3000.0),
            c,
            150.0,
        ),
        (
            PontoPlanta::novo(6000.0, 3000.0),
            PontoPlanta::novo(0.0, 3000.0),
            c,
            150.0,
        ),
        (
            PontoPlanta::novo(0.0, 3000.0),
            PontoPlanta::novo(0.0, 0.0),
            c,
            150.0,
        ),
        (
            PontoPlanta::novo(2500.0, 0.0),
            PontoPlanta::novo(2500.0, 3000.0),
            c,
            150.0,
        ),
    ]);
    let parede = p.paredes[0];
    let da_sala = face_em(&p, parede, 1000.0, 50.0);
    assert!(
        perto(da_sala.largura, 2350.0),
        "largura da sala {}",
        da_sala.largura
    );
    let (criado, _) = criar_movel(
        &mut p.projeto,
        &da_sala,
        TipoDeMovel::Base,
        &ret(500.0, 1300.0, 40.0, 870.0),
        &mut IdsAleatorios,
    )
    .expect("o balcão é criado");
    let lista = moveis_da_face(&p.projeto, &da_sala).expect("a face da sala");
    assert_eq!(lista.len(), 1, "a sala vê o balcão");
    assert_eq!(lista[0].movel, criado.movel);
    assert!(
        perto(lista[0].distancia, 500.0),
        "distancia {}",
        lista[0].distancia
    );

    // A cozinha é a outra metade da mesma parede: o balcão não cruza a face dela.
    let da_cozinha = face_em(&p, parede, 4000.0, 50.0);
    assert!(
        perto(da_cozinha.largura, 3350.0),
        "largura da cozinha {}",
        da_cozinha.largura
    );
    assert!(
        moveis_da_face(&p.projeto, &da_cozinha)
            .expect("a face da cozinha")
            .is_empty(),
        "o balcão da sala não aparece na face da cozinha"
    );
}

#[test]
fn movel_livre_aparece_com_as_medidas_das_chapas() {
    // Dois tampos de 800 x 560 x 18 (um no piso, um a 852): 800 de largura, 560 de profundidade e
    // 870 de altura, a distância 500 do canto esquerdo, como o balcão de 500.
    let mut c = cena(0.0);
    let id = movel_livre(&mut c);
    let m = visto(&c, id);
    assert!(perto(m.distancia, 500.0), "distancia {}", m.distancia);
    assert!(perto(m.largura, 800.0), "largura {}", m.largura);
    assert!(perto(m.base, 0.0), "base {}", m.base);
    assert!(perto(m.altura, 870.0), "altura {}", m.altura);
    assert!(
        perto(m.profundidade, 560.0),
        "profundidade {}",
        m.profundidade
    );
    assert!(perto(m.afastamento, 0.0), "afastamento {}", m.afastamento);
    assert!(m.no_piso, "a base está no piso");
    assert!(!m.muda_de_lugar, "sem receita não muda de lugar");
    assert!(!m.muda_de_medida, "sem receita não muda de medida");
}

#[test]
fn balcao_em_l_aparece_com_o_canto_e_as_pernas_da_receita() {
    // Origem em x 3500 e y 560: distância 500. Largura 1500 (o trecho A; o B cabe dentro dela).
    // Profundidade 560 + 1050 = 1610 (B sai 1050 à frente de A). Altura 820, base 0, afastamento 0.
    // Dois trechos: não muda de lugar nem de medida pela tela.
    let mut c = cena(0.0);
    let id = balcao_em_l(&mut c);
    let m = visto(&c, id);
    assert!(perto(m.distancia, 500.0), "distancia {}", m.distancia);
    assert!(perto(m.largura, 1500.0), "largura {}", m.largura);
    assert!(
        perto(m.profundidade, 1610.0),
        "profundidade {}",
        m.profundidade
    );
    assert!(perto(m.base, 0.0), "base {}", m.base);
    assert!(perto(m.altura, 820.0), "altura {}", m.altura);
    assert!(perto(m.afastamento, 0.0), "afastamento {}", m.afastamento);
    assert!(m.no_piso, "o L tem pés no piso");
    assert!(!m.muda_de_lugar, "dois trechos não mudam de lugar");
    assert!(!m.muda_de_medida, "dois trechos não mudam de medida");
}
