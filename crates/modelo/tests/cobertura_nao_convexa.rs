//! S1 (revisão 2 do PR 130): cobertura com 2 ou mais águas sobre contorno não convexo. O esqueleto
//! reto só vale em polígono convexo, então a transação recusa criar ou mudar a cobertura para esse
//! caso, e um arquivo antigo com ela abre com aviso (nunca recusa).

use modelo::{
    Agua, Cobertura, Fase, Historico, Id, Nivel, PontoPlanta, Projeto, area_poligono,
    poligono_convexo, ponto_no_poligono,
};

const MENSAGEM: &str = "telhado com várias águas em contorno não convexo ainda não é suportado; divida em coberturas convexas";

const L: [(f64, f64); 6] = [
    (0.0, 0.0),
    (10_000.0, 0.0),
    (10_000.0, 4_000.0),
    (4_000.0, 4_000.0),
    (4_000.0, 10_000.0),
    (0.0, 10_000.0),
];

fn pts(v: &[(f64, f64)]) -> Vec<PontoPlanta> {
    v.iter().map(|&(x, y)| PontoPlanta::novo(x, y)).collect()
}

fn cobertura(nivel: Id<Nivel>, contorno: Vec<PontoPlanta>, caimentos: &[Option<f64>]) -> Cobertura {
    let n = contorno.len();
    Cobertura {
        nivel,
        contorno,
        aguas: caimentos
            .iter()
            .enumerate()
            .map(|(i, &c)| Agua {
                aresta_baixa: (i, (i + 1) % n),
                caimento: c,
            })
            .collect(),
        beiral: 0.0,
        platibanda: None,
        material: None,
        acabamento: String::new(),
        fase: Fase::Construir,
        etiquetas: vec![],
    }
}

fn projeto_com_nivel() -> (Projeto, Id<Nivel>) {
    let mut p = Projeto::novo("S1");
    let (nivel, _) = p
        .transacao("nível", |tx| {
            Ok(tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 2800.0,
                ordem: 0,
                etiquetas: vec![],
            }))
        })
        .expect("nível");
    (p, nivel)
}

/// Arquivo antigo: uma cobertura convexa gravada e, depois, o contorno e as águas trocados no
/// JSON, como uma versão anterior que aceitava o caso teria gravado. A desserialização não recusa.
fn projeto_antigo(contorno: &[(f64, f64)], caimentos: &[Option<f64>]) -> (Projeto, Id<Cobertura>) {
    let (mut p, nivel) = projeto_com_nivel();
    let (id, _) = p
        .transacao("cobertura convexa", |tx| {
            Ok(tx.inserir(cobertura(
                nivel,
                pts(&[
                    (0.0, 0.0),
                    (4_000.0, 0.0),
                    (4_000.0, 4_000.0),
                    (0.0, 4_000.0),
                ]),
                &[Some(30.0); 4],
            )))
        })
        .expect("retângulo convexo com 4 águas");
    let nova = cobertura(nivel, pts(contorno), caimentos);
    let mut json = serde_json::to_value(&p).expect("json");
    let chave = id.uuid().to_string();
    let entrada = json["coberturas"][&chave]
        .as_object_mut()
        .expect("cobertura no json");
    entrada.insert(
        "contorno".into(),
        serde_json::to_value(&nova.contorno).unwrap(),
    );
    entrada.insert("aguas".into(), serde_json::to_value(&nova.aguas).unwrap());
    let p: Projeto = serde_json::from_value(json).expect("arquivo antigo abre");
    (p, id)
}

#[test]
fn s1_transacao_recusa_criar_cobertura_em_l_com_varias_aguas() {
    let (mut p, nivel) = projeto_com_nivel();
    let resultado = p.transacao("cobertura", |tx| {
        Ok(tx.inserir(cobertura(nivel, pts(&L), &[Some(30.0); 6])))
    });
    let Err(erro) = resultado else {
        panic!("cobertura em L com 6 águas devia ser recusada");
    };
    assert!(erro.to_string().contains(MENSAGEM), "{erro}");
}

#[test]
fn s1_transacao_recusa_duas_aguas_em_contorno_nao_convexo() {
    let (mut p, nivel) = projeto_com_nivel();
    let resultado = p.transacao("cobertura", |tx| {
        Ok(tx.inserir(cobertura(nivel, pts(&L), &[Some(30.0), Some(30.0)])))
    });
    let Err(erro) = resultado else {
        panic!("cobertura em L com 2 águas devia ser recusada");
    };
    assert!(erro.to_string().contains(MENSAGEM), "{erro}");
}

#[test]
fn s1_aceita_uma_agua_em_contorno_nao_convexo_e_varias_em_convexo() {
    let (mut p, nivel) = projeto_com_nivel();
    p.transacao("uma água em L", |tx| {
        Ok(tx.inserir(cobertura(nivel, pts(&L), &[Some(30.0)])))
    })
    .expect("uma água só não é o caso recusado");
    p.transacao("quatro águas em retângulo", |tx| {
        Ok(tx.inserir(cobertura(
            nivel,
            pts(&[
                (0.0, 0.0),
                (10_000.0, 0.0),
                (10_000.0, 6_000.0),
                (0.0, 6_000.0),
            ]),
            &[Some(30.0); 4],
        )))
    })
    .expect("contorno convexo com várias águas");
}

#[test]
fn s1_arquivo_antigo_com_l_abre_e_aponta_a_cobertura_para_o_aviso() {
    let (p, id) = projeto_antigo(&L, &[Some(30.0); 6]);
    assert_eq!(p.coberturas_nao_convexas_com_varias_aguas(), vec![id]);
}

#[test]
fn s1_arquivo_antigo_editar_o_beiral_nao_recusa() {
    let (mut p, id) = projeto_antigo(&L, &[Some(30.0); 6]);
    p.transacao("beiral", |tx| tx.alterar(id, |c| c.beiral = 300.0))
        .expect("trocar só o beiral não é recusado");
    assert_eq!(p.coberturas_nao_convexas_com_varias_aguas(), vec![id]);
}

#[test]
fn s1_mudar_convexo_para_l_com_varias_aguas_e_recusado() {
    let (mut p, nivel) = projeto_com_nivel();
    let (id, _) = p
        .transacao("retângulo", |tx| {
            Ok(tx.inserir(cobertura(
                nivel,
                pts(&[
                    (0.0, 0.0),
                    (4_000.0, 0.0),
                    (4_000.0, 4_000.0),
                    (0.0, 4_000.0),
                ]),
                &[Some(30.0); 4],
            )))
        })
        .expect("retângulo convexo");
    let resultado = p.transacao("contorno", |tx| {
        tx.alterar(id, |c| {
            c.contorno = pts(&L);
            c.aguas = (0..6)
                .map(|i| Agua {
                    aresta_baixa: (i, (i + 1) % 6),
                    caimento: Some(30.0),
                })
                .collect();
        })
    });
    let Err(erro) = resultado else {
        panic!("mudar o contorno para o L devia ser recusado");
    };
    assert!(erro.to_string().contains(MENSAGEM), "{erro}");
}

#[test]
fn s1_convexo_com_varias_aguas_cada_agua_leva_os_seus_pontos() {
    // Pentágono convexo, 5 águas a 30%: cada ponto da planta cai na região da aresta mais perto e a
    // altura dele é o caimento vezes essa distância. Conferido por força bruta, água por água.
    let contorno = [
        (0.0, 0.0),
        (12_000.0, 0.0),
        (9_000.0, 5_000.0),
        (2_000.0, 7_000.0),
        (-1_000.0, 4_000.0),
    ];
    assert!(poligono_convexo(&pts(&contorno)));
    let (mut p, nivel) = projeto_com_nivel();
    let (id, _) = p
        .transacao("pentágono", |tx| {
            Ok(tx.inserir(cobertura(nivel, pts(&contorno), &[Some(30.0); 5])))
        })
        .expect("convexo aceito");
    let cob = p
        .coberturas()
        .iter()
        .find(|(i, _)| *i == id)
        .map(|(_, c)| c)
        .unwrap();
    let n = contorno.len();
    let total: f64 = (0..n)
        .map(|i| area_poligono(&cob.regiao_da_agua(i).expect("região")))
        .sum();
    assert!(
        (total - area_poligono(&cob.contorno)).abs() < 1.0,
        "soma {total}"
    );
    let mut conferidos = 0;
    for ix in -20..=20 {
        for iy in -20..=20 {
            let q = PontoPlanta::novo(f64::from(ix) * 500.0, f64::from(iy) * 400.0);
            if !ponto_no_poligono(q, &cob.contorno) {
                continue;
            }
            // Distância à reta de cada aresta de beiral, pela fórmula da reta (independente do modelo).
            let dist: Vec<f64> = (0..n)
                .map(|k| {
                    let a = cob.contorno[k];
                    let b = cob.contorno[(k + 1) % n];
                    let (dx, dy) = (b.x - a.x, b.y - a.y);
                    let comp = dx.hypot(dy);
                    // Contorno anti-horário: a normal para dentro é à esquerda da aresta.
                    (-dy * (q.x - a.x) + dx * (q.y - a.y)) / comp
                })
                .collect();
            let i_min = (0..n).min_by(|&i, &j| dist[i].total_cmp(&dist[j])).unwrap();
            let esperado = dist[i_min] * 0.30;
            assert!(
                ponto_no_poligono(q, &cob.regiao_da_agua(i_min).unwrap()),
                "{q:?} devia estar na região da água {i_min}"
            );
            let altura = cob.altura_da_agua_em(i_min, q).expect("altura");
            assert!(
                (altura - esperado).abs() < 1e-6,
                "{q:?}: {altura} x {esperado}"
            );
            conferidos += 1;
        }
    }
    assert!(conferidos > 100, "amostra pequena demais: {conferidos}");
}

#[test]
fn s1_geometria_convexa_distingue_convexo_de_l() {
    assert!(poligono_convexo(&pts(&[
        (0.0, 0.0),
        (4.0, 0.0),
        (4.0, 3.0),
        (0.0, 3.0)
    ])));
    // Horário também vale.
    assert!(poligono_convexo(&pts(&[
        (0.0, 0.0),
        (0.0, 3.0),
        (4.0, 3.0),
        (4.0, 0.0)
    ])));
    // Ponto colinear no meio de uma aresta continua convexo.
    assert!(poligono_convexo(&pts(&[
        (0.0, 0.0),
        (2.0, 0.0),
        (4.0, 0.0),
        (4.0, 3.0),
        (0.0, 3.0)
    ])));
    assert!(!poligono_convexo(&pts(&L)));
    assert!(!poligono_convexo(&pts(&[(0.0, 0.0), (4.0, 0.0)])));
}

// ---- T2 (revisão do PR 133): desfazer, refazer e recuperação não recusam o passo antigo -------

/// T2: um arquivo antigo com a cobertura em L. Remover a cobertura é aceito; desfazer a remoção
/// volta a criá-la, e a regra de criação não pode valer aí (é o "antes" de um passo já aceito).
#[test]
fn t2_desfazer_a_remocao_de_cobertura_antiga_em_l_volta_a_cobertura() {
    let (mut p, id) = projeto_antigo(&L, &[Some(30.0); 6]);
    let mut historico = Historico::novo(100);
    let (_, registro) = p
        .transacao("remover cobertura", |tx| tx.remover(id).map(|_| ()))
        .expect("remover a cobertura antiga é aceito");
    historico.registrar(registro);
    assert!(!p.coberturas().contem(id));

    historico
        .desfazer(&mut p)
        .expect("desfazer a remoção não é recusado")
        .expect("havia um passo para desfazer");
    let volta = p.coberturas().obter(id).expect("a cobertura voltou");
    assert_eq!(volta.contorno.len(), 6);
    assert_eq!(volta.aguas.len(), 6);

    historico
        .refazer(&mut p)
        .expect("refazer a remoção não é recusado")
        .expect("havia um passo para refazer");
    assert!(!p.coberturas().contem(id));
}

/// T2: a redução a 1 água é aceita (é a saída que a mensagem sugere). Desfazer essa redução
/// restaura as 6 águas da cobertura antiga, sem recusa; refazer também passa.
#[test]
fn t2_desfazer_a_reducao_para_uma_agua_restaura_as_seis() {
    let (mut p, id) = projeto_antigo(&L, &[Some(30.0); 6]);
    let mut historico = Historico::novo(100);
    let (_, registro) = p
        .transacao("uma água", |tx| tx.alterar(id, |c| c.aguas.truncate(1)))
        .expect("reduzir a 1 água é aceito");
    historico.registrar(registro);

    historico
        .desfazer(&mut p)
        .expect("desfazer a redução não é recusado")
        .expect("havia um passo para desfazer");
    assert_eq!(p.coberturas().obter(id).expect("cobertura").aguas.len(), 6);

    historico
        .refazer(&mut p)
        .expect("refazer a redução não é recusado")
        .expect("havia um passo para refazer");
    assert_eq!(p.coberturas().obter(id).expect("cobertura").aguas.len(), 1);
}

/// T2: a recusa continua valendo para a edição do usuário: criar a cobertura em L com 6 águas é
/// recusado pela transação (o caminho `Projeto::transacao`, não o de reaplicar um registro).
#[test]
fn t2_criacao_pelo_usuario_continua_recusada() {
    let (mut p, nivel) = projeto_com_nivel();
    let resultado = p.transacao("cobertura", |tx| {
        Ok(tx.inserir(cobertura(nivel, pts(&L), &[Some(30.0); 6])))
    });
    assert!(resultado.is_err());
}
