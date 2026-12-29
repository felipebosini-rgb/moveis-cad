//! Regras do eletroduto e do ponto de luz e força (E1b): validação de potência, letras de comando e
//! eletroduto; remoção em cascata; troca de tipo; posição do ponto na face da parede; cômodo do
//! ponto. Cada alteração que muda o projeto tem o registro inverso conferido no texto do projeto.

use modelo::{
    Ambiente, ApoioDoPonto, Comodo, Eletroduto, Erro, EstadoDoEletroduto, Fase, Id, LadoReferencia,
    Nivel, Parede, PercursoDoEletroduto, Ponto, PontoPlanta, Projeto, Registro, TipoDePonto,
    comodo_do_ponto, posicao_do_ponto_em_planta,
};

const MSG_LETRA: &str = "a letra do comando é de uma ou duas letras minúsculas, de a a z";
const MSG_MAXIMO: &str = "o ponto aceita até 3 letras de comando";
const MSG_REPETIDA: &str = "a letra do comando está repetida";
const MSG_PAR: &str = "já existe um eletroduto entre esses dois pontos";
const MSG_MESMO: &str = "o eletroduto liga um ponto a ele mesmo";

type Res<R> = Result<(R, Registro), Erro>;

fn erro_de<R>(r: Res<R>) -> Erro {
    match r {
        Err(e) => e,
        Ok(_) => panic!("a transação devia ser recusada"),
    }
}

fn json(p: &Projeto) -> String {
    serde_json::to_string(p).unwrap()
}

/// Desfaz o registro e confere que o projeto voltou exatamente ao texto de antes.
fn desfazer_e_conferir(p: &mut Projeto, antes: &str, reg: &Registro) {
    p.aplicar(&reg.inverso()).unwrap();
    assert_eq!(json(p), antes);
}

fn nivel_e_ambiente(tx: &mut modelo::Tx<'_>) -> (Id<Nivel>, Id<Ambiente>) {
    let nivel = tx.inserir(Nivel {
        nome: "Térreo".to_owned(),
        elevacao: 0.0,
        pe_direito: 2700.0,
        ordem: 0,
        etiquetas: vec![],
    });
    let amb = tx.inserir(Ambiente {
        nome: "Sala".to_owned(),
        pe_direito: 2700.0,
        ordem: 0,
        nivel: Some(nivel),
        etiquetas: vec![],
        codigo: 1,
    });
    (nivel, amb)
}

fn parede_nova(
    ambiente: Id<Ambiente>,
    inicio: PontoPlanta,
    fim: PontoPlanta,
    lado: LadoReferencia,
) -> Parede {
    Parede {
        ambiente,
        nivel: None,
        inicio,
        fim,
        espessura: 150.0,
        altura: 2700.0,
        lado_referencia: lado,
        material_face_esquerda: None,
        material_face_direita: None,
        fase: Fase::Construir,
        etiquetas: vec![],
    }
}

/// Projeto com uma parede de (0,0) a (4000,0), de 150 mm, no lado de referência dado.
fn parede_com_lado(lado: LadoReferencia) -> (Projeto, Id<Parede>) {
    let mut p = Projeto::novo("Eletroduto regras");
    let parede = p
        .transacao("base", |tx| {
            let (_, amb) = nivel_e_ambiente(tx);
            Ok::<_, Erro>(tx.inserir(parede_nova(
                amb,
                PontoPlanta::novo(0.0, 0.0),
                PontoPlanta::novo(4000.0, 0.0),
                lado,
            )))
        })
        .unwrap()
        .0;
    (p, parede)
}

fn parede_base() -> (Projeto, Id<Parede>) {
    parede_com_lado(LadoReferencia::Centro)
}

fn ponto_na_parede(tipo: TipoDePonto, parede: Id<Parede>, posicao: f64, lado: bool) -> Ponto {
    Ponto {
        tipo,
        apoio: ApoioDoPonto::Parede {
            parede,
            posicao,
            lado_referencia: lado,
        },
        altura: Some(300.0),
        cano: Vec::new(),
        potencia_w: None,
        comandos: Vec::new(),
        circuito: None,
        observacao: String::new(),
        fase: Fase::Construir,
        etiquetas: vec![],
    }
}

fn eletroduto(a: Id<Ponto>, b: Id<Ponto>, flecha: f64) -> Eletroduto {
    Eletroduto {
        a,
        b,
        percurso: PercursoDoEletroduto::Teto,
        flecha,
        estado: EstadoDoEletroduto::Sugerido,
    }
}

/// Insere os pontos e os eletrodutos (`ligacoes`, pares de índices de `pontos`) numa transação.
fn com_pontos(p: &mut Projeto, pontos: Vec<Ponto>, ligacoes: &[(usize, usize)]) -> Vec<Id<Ponto>> {
    p.transacao("pontos", |tx| {
        let ids: Vec<Id<Ponto>> = pontos.into_iter().map(|ponto| tx.inserir(ponto)).collect();
        for &(a, b) in ligacoes {
            tx.inserir(eletroduto(ids[a], ids[b], 0.0));
        }
        Ok::<_, Erro>(ids)
    })
    .unwrap()
    .0
}

/// Um ponto de luz na parede, com potência e letras dadas, numa transação de inserção.
fn ponto_com(potencia_w: Option<u32>, comandos: &[&str]) -> Res<Id<Ponto>> {
    let (mut p, parede) = parede_base();
    let mut ponto = ponto_na_parede(TipoDePonto::LuzDeTeto, parede, 1000.0, true);
    ponto.potencia_w = potencia_w;
    ponto.comandos = comandos.iter().map(|c| (*c).to_owned()).collect();
    p.transacao("ponto", |tx| Ok::<_, Erro>(tx.inserir(ponto)))
}

fn campo_e_motivo(e: Erro) -> (String, &'static str) {
    match e {
        Erro::TextoInvalido { campo, motivo, .. } => (campo, motivo),
        outro => panic!("erro inesperado: {outro}"),
    }
}

// ---- Validação: potência e letras de comando ----

#[test]
fn potencia_zero_e_100001_sao_recusadas_com_a_faixa() {
    for w in [0, 100_001] {
        match erro_de(ponto_com(Some(w), &[])) {
            Erro::ForaDaFaixa {
                campo,
                minimo,
                maximo,
                ..
            } => {
                assert_eq!(campo, "potencia_w");
                assert_eq!(minimo, 1.0);
                assert_eq!(maximo, 100_000.0);
            }
            outro => panic!("erro inesperado para {w} W: {outro}"),
        }
    }
}

#[test]
fn potencia_nos_limites_1_e_100000_e_aceita() {
    assert!(ponto_com(Some(1), &[]).is_ok());
    assert!(ponto_com(Some(100_000), &[]).is_ok());
}

#[test]
fn comandos_invalidos_sao_recusados_com_a_mensagem_exata() {
    let casos: [(&[&str], &str); 6] = [
        (&["A"], MSG_LETRA),
        (&["abc"], MSG_LETRA),
        (&[""], MSG_LETRA),
        (&["á"], MSG_LETRA),
        (&["a", "a"], MSG_REPETIDA),
        (&["a", "b", "c", "d"], MSG_MAXIMO),
    ];
    for (comandos, motivo) in casos {
        let (campo, msg) = campo_e_motivo(erro_de(ponto_com(None, comandos)));
        assert_eq!(campo, "comandos", "{comandos:?}");
        assert_eq!(msg, motivo, "{comandos:?}");
    }
}

#[test]
fn comandos_nos_limites_zz_e_tres_letras_sao_aceitos() {
    assert!(ponto_com(None, &["zz"]).is_ok());
    assert!(ponto_com(None, &["a", "b", "c"]).is_ok());
    assert!(ponto_com(None, &["a", "zz", "m"]).is_ok());
}

// ---- Validação: eletroduto ----

/// Dois pontos na mesma parede e o eletroduto dado entre eles; devolve o erro da transação.
fn eletroduto_recusado(flecha: f64) -> Erro {
    let (mut p, parede) = parede_base();
    let a = ponto_na_parede(TipoDePonto::LuzDeTeto, parede, 500.0, true);
    let b = ponto_na_parede(TipoDePonto::Interruptor, parede, 1500.0, true);
    let ids = com_pontos(&mut p, vec![a, b], &[]);
    erro_de(p.transacao("ligar", |tx| {
        tx.inserir(eletroduto(ids[0], ids[1], flecha));
        Ok::<_, Erro>(())
    }))
}

#[test]
fn eletroduto_flecha_nan_infinita_e_fora_da_faixa_sao_recusadas() {
    match eletroduto_recusado(f64::NAN) {
        Erro::NumeroInvalido { campo, .. } => assert_eq!(campo, "flecha"),
        outro => panic!("NaN: {outro}"),
    }
    match eletroduto_recusado(f64::INFINITY) {
        Erro::NumeroInvalido { campo, .. } => assert_eq!(campo, "flecha"),
        outro => panic!("infinito: {outro}"),
    }
    match eletroduto_recusado(100_000.1) {
        Erro::ForaDaFaixa {
            campo,
            minimo,
            maximo,
            ..
        } => {
            assert_eq!(campo, "flecha");
            assert_eq!(minimo, -100_000.0);
            assert_eq!(maximo, 100_000.0);
        }
        outro => panic!("100000,1: {outro}"),
    }
}

#[test]
fn eletroduto_flecha_nos_limites_100000_e_menos_100000_e_aceita() {
    let (mut p, parede) = parede_base();
    let a = ponto_na_parede(TipoDePonto::LuzDeTeto, parede, 500.0, true);
    let b = ponto_na_parede(TipoDePonto::Interruptor, parede, 1500.0, true);
    let c = ponto_na_parede(TipoDePonto::Interruptor, parede, 2500.0, true);
    let ids = com_pontos(&mut p, vec![a, b, c], &[]);
    p.transacao("ligar", |tx| {
        tx.inserir(eletroduto(ids[0], ids[1], 100_000.0));
        tx.inserir(eletroduto(ids[0], ids[2], -100_000.0));
        Ok::<_, Erro>(())
    })
    .unwrap();
    assert_eq!(p.eletrodutos().len(), 2);
}

#[test]
fn eletroduto_que_liga_um_ponto_a_ele_mesmo_e_recusado() {
    let (mut p, parede) = parede_base();
    let ids = com_pontos(
        &mut p,
        vec![ponto_na_parede(TipoDePonto::LuzDeTeto, parede, 500.0, true)],
        &[],
    );
    let (campo, motivo) = campo_e_motivo(erro_de(p.transacao("ligar", |tx| {
        tx.inserir(eletroduto(ids[0], ids[0], 0.0));
        Ok::<_, Erro>(())
    })));
    assert_eq!(campo, "b");
    assert_eq!(motivo, MSG_MESMO);
}

#[test]
fn eletroduto_com_ponto_inexistente_e_recusado_pela_referencia() {
    let (mut p, parede) = parede_base();
    let ids = com_pontos(
        &mut p,
        vec![ponto_na_parede(TipoDePonto::LuzDeTeto, parede, 500.0, true)],
        &[],
    );
    let inexistente = Id::<Ponto>::novo();
    match erro_de(p.transacao("ligar", |tx| {
        tx.inserir(eletroduto(inexistente, ids[0], 0.0));
        Ok::<_, Erro>(())
    })) {
        Erro::ReferenciaInexistente { campo, .. } => assert_eq!(campo, "a"),
        outro => panic!("erro inesperado: {outro}"),
    }
}

#[test]
fn par_repetido_nas_duas_ordens_e_recusado() {
    let (mut p, parede) = parede_base();
    let a = ponto_na_parede(TipoDePonto::LuzDeTeto, parede, 500.0, true);
    let b = ponto_na_parede(TipoDePonto::Interruptor, parede, 1500.0, true);
    let ids = com_pontos(&mut p, vec![a, b], &[(0, 1)]);
    let (campo, motivo) = campo_e_motivo(erro_de(p.transacao("de novo", |tx| {
        tx.inserir(eletroduto(ids[1], ids[0], 0.0));
        Ok::<_, Erro>(())
    })));
    assert_eq!(campo, "b");
    assert_eq!(motivo, MSG_PAR);
}

#[test]
fn flecha_maior_que_metade_da_distancia_e_aceita() {
    let (mut p, parede) = parede_base();
    let a = ponto_na_parede(TipoDePonto::LuzDeTeto, parede, 500.0, true);
    let b = ponto_na_parede(TipoDePonto::Interruptor, parede, 1500.0, true);
    let ids = com_pontos(&mut p, vec![a, b], &[]);
    p.transacao("ligar", |tx| {
        tx.inserir(eletroduto(ids[0], ids[1], 800.0));
        Ok::<_, Erro>(())
    })
    .unwrap();
}

#[test]
fn pontos_de_niveis_diferentes_podem_ser_ligados() {
    let (mut p, parede) = parede_base();
    let a = ponto_na_parede(TipoDePonto::LuzDeTeto, parede, 500.0, true);
    let ids = com_pontos(&mut p, vec![a], &[]);
    let piso = p
        .transacao("segundo nível", |tx| {
            let nivel2 = tx.inserir(Nivel {
                nome: "Superior".to_owned(),
                elevacao: 2800.0,
                pe_direito: 2700.0,
                ordem: 1,
                etiquetas: vec![],
            });
            let comodo = tx.inserir(Comodo {
                nome: "Quarto".to_owned(),
                nivel: nivel2,
                ambiente: None,
                contorno: vec![
                    PontoPlanta::novo(0.0, 100.0),
                    PontoPlanta::novo(3000.0, 100.0),
                    PontoPlanta::novo(3000.0, 3000.0),
                    PontoPlanta::novo(0.0, 3000.0),
                ],
                pe_direito: None,
                etiquetas: vec![],
                medidas_travadas: Vec::new(),
            });
            let piso = tx.inserir(Ponto {
                tipo: TipoDePonto::Interruptor,
                apoio: ApoioDoPonto::Piso {
                    comodo,
                    ponto: PontoPlanta::novo(1000.0, 1000.0),
                },
                altura: None,
                cano: Vec::new(),
                potencia_w: None,
                comandos: Vec::new(),
                circuito: None,
                observacao: String::new(),
                fase: Fase::Construir,
                etiquetas: vec![],
            });
            Ok::<_, Erro>(piso)
        })
        .unwrap()
        .0;
    p.transacao("ligar", |tx| {
        tx.inserir(eletroduto(ids[0], piso, 0.0));
        Ok::<_, Erro>(())
    })
    .unwrap();
}

#[test]
fn encurtar_a_parede_aproximando_dois_pontos_ligados_e_aceito() {
    let (mut p, parede) = parede_base();
    let a = ponto_na_parede(TipoDePonto::LuzDeTeto, parede, 500.0, true);
    let b = ponto_na_parede(TipoDePonto::Interruptor, parede, 1500.0, true);
    let ids = com_pontos(&mut p, vec![a, b], &[(0, 1)]);
    p.transacao("encurtar", |tx| {
        tx.alterar(parede, |w| w.fim = PontoPlanta::novo(2000.0, 0.0))
    })
    .unwrap();
    assert!(p.pontos().contem(ids[0]));
}

#[test]
fn trocar_o_nivel_do_ambiente_com_eletroduto_e_aceito() {
    let (mut p, parede) = parede_base();
    let a = ponto_na_parede(TipoDePonto::LuzDeTeto, parede, 500.0, true);
    let b = ponto_na_parede(TipoDePonto::Interruptor, parede, 1500.0, true);
    com_pontos(&mut p, vec![a, b], &[(0, 1)]);
    let amb = p.ambientes().iter().next().map(|(id, _)| id).unwrap();
    p.transacao("trocar nível", |tx| {
        let nivel2 = tx.inserir(Nivel {
            nome: "Superior".to_owned(),
            elevacao: 2800.0,
            pe_direito: 2700.0,
            ordem: 1,
            etiquetas: vec![],
        });
        tx.alterar(amb, |a| a.nivel = Some(nivel2))
    })
    .unwrap();
}

// ---- Remoção em cascata ----

#[test]
fn remover_ponto_ligado_tira_so_os_eletrodutos_dele_e_o_inverso_devolve_igual() {
    let (mut p, parede) = parede_base();
    let ids = com_pontos(
        &mut p,
        vec![
            ponto_na_parede(TipoDePonto::LuzDeTeto, parede, 500.0, true),
            ponto_na_parede(TipoDePonto::Interruptor, parede, 1500.0, true),
            ponto_na_parede(TipoDePonto::TomadaBaixa, parede, 2500.0, true),
            ponto_na_parede(TipoDePonto::TomadaMedia, parede, 3000.0, true),
        ],
        &[(0, 1), (2, 3)],
    );
    let antes = json(&p);
    let (_, reg) = p
        .transacao("apagar", |tx| tx.remover_ponto_em_cascata(ids[0]))
        .unwrap();
    assert!(!p.pontos().contem(ids[0]));
    assert_eq!(p.eletrodutos().len(), 1, "o eletroduto 2-3 fica");
    desfazer_e_conferir(&mut p, &antes, &reg);
}

#[test]
fn tx_remover_do_ponto_ligado_continua_recusando() {
    let (mut p, parede) = parede_base();
    let ids = com_pontos(
        &mut p,
        vec![
            ponto_na_parede(TipoDePonto::LuzDeTeto, parede, 500.0, true),
            ponto_na_parede(TipoDePonto::Interruptor, parede, 1500.0, true),
        ],
        &[(0, 1)],
    );
    assert!(
        p.transacao("apagar", |tx| tx.remover(ids[0]).map(|_| ()))
            .is_err()
    );
    assert!(p.pontos().contem(ids[0]));
}

#[test]
fn apagar_parede_com_pontos_ligados_entre_si_e_com_um_de_fora() {
    let (mut p, parede) = parede_base();
    let parede2 = p
        .transacao("parede de fora", |tx| {
            let amb = tx.inserir(Ambiente {
                nome: "Outro".to_owned(),
                pe_direito: 2700.0,
                ordem: 1,
                nivel: None,
                etiquetas: vec![],
                codigo: 2,
            });
            Ok::<_, Erro>(tx.inserir(parede_nova(
                amb,
                PontoPlanta::novo(0.0, 1000.0),
                PontoPlanta::novo(4000.0, 1000.0),
                LadoReferencia::Centro,
            )))
        })
        .unwrap()
        .0;
    let ids = com_pontos(
        &mut p,
        vec![
            ponto_na_parede(TipoDePonto::LuzDeTeto, parede, 500.0, true),
            ponto_na_parede(TipoDePonto::Interruptor, parede, 1500.0, true),
            ponto_na_parede(TipoDePonto::Arandela, parede2, 500.0, true),
        ],
        &[(0, 1), (0, 2)],
    );
    let antes = json(&p);
    let (_, reg) = p
        .transacao("apagar parede", |tx| tx.remover_parede_em_cascata(parede))
        .unwrap();
    assert!(!p.pontos().contem(ids[0]));
    assert!(!p.pontos().contem(ids[1]));
    assert!(p.pontos().contem(ids[2]), "o ponto de fora fica");
    assert!(p.eletrodutos().is_empty());
    desfazer_e_conferir(&mut p, &antes, &reg);
}

#[test]
fn apagar_comodo_com_ponto_de_piso_ligado_e_o_inverso_devolve_tudo() {
    let (mut p, parede) = parede_base();
    let comodo = p
        .transacao("comodo", |tx| {
            let nivel = tx.inserir(Nivel {
                nome: "Térreo".to_owned(),
                elevacao: 0.0,
                pe_direito: 2700.0,
                ordem: 0,
                etiquetas: vec![],
            });
            Ok::<_, Erro>(tx.inserir(Comodo {
                nome: "Sala".to_owned(),
                nivel,
                ambiente: None,
                contorno: vec![
                    PontoPlanta::novo(0.0, 95.0),
                    PontoPlanta::novo(4000.0, 95.0),
                    PontoPlanta::novo(4000.0, 3000.0),
                    PontoPlanta::novo(0.0, 3000.0),
                ],
                pe_direito: None,
                etiquetas: vec![],
                medidas_travadas: Vec::new(),
            }))
        })
        .unwrap()
        .0;
    let piso = Ponto {
        tipo: TipoDePonto::TomadaBaixa,
        apoio: ApoioDoPonto::Piso {
            comodo,
            ponto: PontoPlanta::novo(1000.0, 1000.0),
        },
        ..ponto_na_parede(TipoDePonto::TomadaBaixa, parede, 1000.0, true)
    };
    let ids = com_pontos(
        &mut p,
        vec![
            piso,
            ponto_na_parede(TipoDePonto::LuzDeTeto, parede, 1000.0, true),
        ],
        &[(0, 1)],
    );
    let antes = json(&p);
    let (_, reg) = p
        .transacao("apagar cômodo", |tx| tx.remover_comodo_em_cascata(comodo))
        .unwrap();
    assert!(!p.pontos().contem(ids[0]));
    assert!(p.pontos().contem(ids[1]));
    assert!(p.eletrodutos().is_empty());
    desfazer_e_conferir(&mut p, &antes, &reg);
}

// ---- Troca de tipo ----

#[test]
fn lt_com_a_e_100_w_vira_tb_perde_letras_e_eletroduto_e_fica_com_a_potencia() {
    let (mut p, parede) = parede_base();
    let mut lt = ponto_na_parede(TipoDePonto::LuzDeTeto, parede, 500.0, true);
    lt.comandos = vec!["a".to_owned()];
    lt.potencia_w = Some(100);
    let s = ponto_na_parede(TipoDePonto::Interruptor, parede, 1500.0, true);
    let ids = com_pontos(&mut p, vec![lt, s], &[(0, 1)]);
    let antes = json(&p);
    let (_, reg) = p
        .transacao("trocar", |tx| {
            tx.trocar_tipo_do_ponto(ids[0], TipoDePonto::TomadaBaixa)
        })
        .unwrap();
    let mudado = p.pontos().obter(ids[0]).unwrap();
    assert_eq!(mudado.tipo, TipoDePonto::TomadaBaixa);
    assert!(mudado.comandos.is_empty());
    assert_eq!(mudado.potencia_w, Some(100));
    assert!(p.eletrodutos().is_empty());
    desfazer_e_conferir(&mut p, &antes, &reg);
}

#[test]
fn s_com_a_e_b_vira_lp_fica_com_a_e_o_eletroduto() {
    let (mut p, parede) = parede_base();
    let mut s = ponto_na_parede(TipoDePonto::Interruptor, parede, 500.0, true);
    s.comandos = vec!["a".to_owned(), "b".to_owned()];
    let lt = ponto_na_parede(TipoDePonto::LuzDeTeto, parede, 1500.0, true);
    let ids = com_pontos(&mut p, vec![s, lt], &[(0, 1)]);
    let antes = json(&p);
    let (_, reg) = p
        .transacao("trocar", |tx| {
            tx.trocar_tipo_do_ponto(ids[0], TipoDePonto::LuzDeParede)
        })
        .unwrap();
    assert_eq!(
        p.pontos().obter(ids[0]).unwrap().comandos,
        vec!["a".to_owned()]
    );
    assert_eq!(p.eletrodutos().len(), 1);
    desfazer_e_conferir(&mut p, &antes, &reg);
}

#[test]
fn tb_com_potencia_e_eletroduto_vira_af_e_perde_os_dois() {
    let (mut p, parede) = parede_base();
    let mut tb = ponto_na_parede(TipoDePonto::TomadaBaixa, parede, 500.0, true);
    tb.potencia_w = Some(600);
    let tb2 = ponto_na_parede(TipoDePonto::TomadaBaixa, parede, 1500.0, true);
    let ids = com_pontos(&mut p, vec![tb, tb2], &[(0, 1)]);
    let antes = json(&p);
    let (_, reg) = p
        .transacao("trocar", |tx| {
            tx.trocar_tipo_do_ponto(ids[0], TipoDePonto::AguaFria)
        })
        .unwrap();
    assert_eq!(p.pontos().obter(ids[0]).unwrap().potencia_w, None);
    assert!(p.eletrodutos().is_empty());
    desfazer_e_conferir(&mut p, &antes, &reg);
}

#[test]
fn quadro_ligado_a_luz_e_a_tomada_vira_tb_e_some_so_o_da_luz() {
    let (mut p, parede) = parede_base();
    let qd = ponto_na_parede(TipoDePonto::Quadro, parede, 500.0, true);
    let lt = ponto_na_parede(TipoDePonto::LuzDeTeto, parede, 1000.0, true);
    let tb = ponto_na_parede(TipoDePonto::TomadaBaixa, parede, 1500.0, true);
    let ids = com_pontos(&mut p, vec![qd, lt, tb], &[(0, 1), (0, 2)]);
    let antes = json(&p);
    let (_, reg) = p
        .transacao("trocar", |tx| {
            tx.trocar_tipo_do_ponto(ids[0], TipoDePonto::TomadaBaixa)
        })
        .unwrap();
    assert_eq!(p.eletrodutos().len(), 1);
    let restante = p.eletrodutos().iter().next().unwrap().1;
    assert!(restante.a == ids[0] || restante.b == ids[0]);
    assert!(restante.a == ids[2] || restante.b == ids[2]);
    desfazer_e_conferir(&mut p, &antes, &reg);
}

#[test]
fn lt_ligada_ao_quadro_vira_tb_e_o_eletroduto_fica() {
    let (mut p, parede) = parede_base();
    let qd = ponto_na_parede(TipoDePonto::Quadro, parede, 500.0, true);
    let lt = ponto_na_parede(TipoDePonto::LuzDeTeto, parede, 1000.0, true);
    let ids = com_pontos(&mut p, vec![qd, lt], &[(0, 1)]);
    let antes = json(&p);
    let (_, reg) = p
        .transacao("trocar", |tx| {
            tx.trocar_tipo_do_ponto(ids[1], TipoDePonto::TomadaBaixa)
        })
        .unwrap();
    assert_eq!(p.eletrodutos().len(), 1);
    desfazer_e_conferir(&mut p, &antes, &reg);
}

#[test]
fn mesmo_tipo_nao_muda_nada_e_o_registro_e_vazio() {
    let (mut p, parede) = parede_base();
    let mut lt = ponto_na_parede(TipoDePonto::LuzDeTeto, parede, 500.0, true);
    lt.comandos = vec!["a".to_owned()];
    lt.potencia_w = Some(100);
    let ids = com_pontos(&mut p, vec![lt], &[]);
    let (_, reg) = p
        .transacao("mesmo", |tx| {
            tx.trocar_tipo_do_ponto(ids[0], TipoDePonto::LuzDeTeto)
        })
        .unwrap();
    assert!(reg.e_vazio());
    assert_eq!(p.pontos().obter(ids[0]).unwrap().potencia_w, Some(100));
}

// ---- Posição do ponto na face da parede ----

fn posicao_da_parede(lado_parede: LadoReferencia, lado_ponto: bool) -> (f64, f64) {
    let (p, parede) = parede_com_lado(lado_parede);
    let ponto = ponto_na_parede(TipoDePonto::Interruptor, parede, 1500.0, lado_ponto);
    let xy = posicao_do_ponto_em_planta(&p, &ponto).expect("a parede existe");
    (xy.x, xy.y)
}

fn perto(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn centro_da_y_mais_e_menos_75() {
    let (x, y) = posicao_da_parede(LadoReferencia::Centro, true);
    assert!(perto(x, 1500.0) && perto(y, 75.0), "lado +n: {x} {y}");
    let (x, y) = posicao_da_parede(LadoReferencia::Centro, false);
    assert!(perto(x, 1500.0) && perto(y, -75.0), "lado -n: {x} {y}");
}

#[test]
fn esquerdo_da_0_e_menos_150() {
    // Lado de referência "+n" do ponto usa a face de cima (f[1] = 0); o outro, a de baixo (f[0] = -150).
    let (_, y) = posicao_da_parede(LadoReferencia::Esquerdo, true);
    assert!(perto(y, 0.0), "{y}");
    let (_, y) = posicao_da_parede(LadoReferencia::Esquerdo, false);
    assert!(perto(y, -150.0), "{y}");
}

#[test]
fn direito_da_0_e_150() {
    // Com o lado de referência da parede Direito (a referência é -n), o ponto com lado `true`
    // cai na face de baixo (f[0] = 0) e o ponto com lado `false` cai na de cima (f[1] = 150).
    let (_, y) = posicao_da_parede(LadoReferencia::Direito, true);
    assert!(perto(y, 0.0), "{y}");
    let (_, y) = posicao_da_parede(LadoReferencia::Direito, false);
    assert!(perto(y, 150.0), "{y}");
}

#[test]
fn parede_inclinada_confere_a_mao() {
    // De (0,0) a (3000,4000): comprimento 5000, u = (0,6; 0,8), n = (-0,8; 0,6). Centro, lado +n:
    // f = 75. Ponto = (0,6*2500 - 0,8*75; 0,8*2500 + 0,6*75) = (1440; 2045).
    let mut p = Projeto::novo("Inclinada");
    let parede = p
        .transacao("base", |tx| {
            let (_, amb) = nivel_e_ambiente(tx);
            Ok::<_, Erro>(tx.inserir(parede_nova(
                amb,
                PontoPlanta::novo(0.0, 0.0),
                PontoPlanta::novo(3000.0, 4000.0),
                LadoReferencia::Centro,
            )))
        })
        .unwrap()
        .0;
    let ponto = ponto_na_parede(TipoDePonto::Interruptor, parede, 2500.0, true);
    let xy = posicao_do_ponto_em_planta(&p, &ponto).unwrap();
    assert!(perto(xy.x, 1440.0), "x = {}", xy.x);
    assert!(perto(xy.y, 2045.0), "y = {}", xy.y);
}

// ---- Cômodo do ponto ----

/// Parede de (0,0) a (4000,0), Centro, e os contornos dados (um cômodo por contorno).
fn comodos_ao_redor(contornos: &[Vec<PontoPlanta>]) -> (Projeto, Id<Parede>, Vec<Id<Comodo>>) {
    let (mut p, parede) = parede_base();
    let nivel = p.niveis().iter().next().map(|(id, _)| id).unwrap();
    let ids = p
        .transacao("cômodos", |tx| {
            let mut ids = Vec::new();
            for (i, contorno) in contornos.iter().enumerate() {
                ids.push(tx.inserir(Comodo {
                    nome: format!("C{i}"),
                    nivel,
                    ambiente: None,
                    contorno: contorno.clone(),
                    pe_direito: None,
                    etiquetas: vec![],
                    medidas_travadas: Vec::new(),
                }));
            }
            Ok::<_, Erro>(ids)
        })
        .unwrap()
        .0;
    (p, parede, ids)
}

fn retangulo(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<PontoPlanta> {
    vec![
        PontoPlanta::novo(x0, y0),
        PontoPlanta::novo(x1, y0),
        PontoPlanta::novo(x1, y1),
        PontoPlanta::novo(x0, y1),
    ]
}

fn comodo_do(p: &Projeto, parede: Id<Parede>, posicao: f64, lado: bool) -> Option<Id<Comodo>> {
    let ponto = ponto_na_parede(TipoDePonto::Interruptor, parede, posicao, lado);
    comodo_do_ponto(p, &ponto)
}

#[test]
fn dois_comodos_com_a_parede_entre_eles_cada_lado_da_o_seu() {
    // Face de cima em y = 75; o cômodo de cima começa em 95 (20 mm da face). Face de baixo em -75.
    let (p, parede, ids) = comodos_ao_redor(&[
        retangulo(0.0, 95.0, 4000.0, 3000.0),
        retangulo(0.0, -3000.0, 4000.0, -95.0),
    ]);
    assert_eq!(comodo_do(&p, parede, 1500.0, true), Some(ids[0]));
    assert_eq!(comodo_do(&p, parede, 1500.0, false), Some(ids[1]));
}

#[test]
fn parede_externa_do_lado_de_fora_da_none() {
    let (p, parede, ids) = comodos_ao_redor(&[retangulo(0.0, 95.0, 4000.0, 3000.0)]);
    assert_eq!(comodo_do(&p, parede, 1500.0, true), Some(ids[0]));
    assert_eq!(comodo_do(&p, parede, 1500.0, false), None);
}

#[test]
fn contorno_a_20_mm_da_face_serve_e_a_30_mm_nao() {
    let (p, parede, ids) = comodos_ao_redor(&[retangulo(0.0, 95.0, 4000.0, 3000.0)]);
    assert_eq!(comodo_do(&p, parede, 1500.0, true), Some(ids[0]));
    let (p, parede, _) = comodos_ao_redor(&[retangulo(0.0, 105.0, 4000.0, 3000.0)]);
    assert_eq!(comodo_do(&p, parede, 1500.0, true), None);
}

#[test]
fn parede_que_passa_por_dois_comodos_vale_o_trecho() {
    let (mut p, parede) = parede_com_lado(LadoReferencia::Centro);
    // Segunda metade da parede: estende a parede até (8000,0) e cria um cômodo em cada metade.
    p.transacao("estender", |tx| {
        tx.alterar(parede, |w| w.fim = PontoPlanta::novo(8000.0, 0.0))
    })
    .unwrap();
    let nivel = p.niveis().iter().next().map(|(id, _)| id).unwrap();
    let ids = p
        .transacao("cômodos", |tx| {
            let mut ids = Vec::new();
            for contorno in [
                retangulo(0.0, 95.0, 4000.0, 3000.0),
                retangulo(4000.0, 95.0, 8000.0, 3000.0),
            ] {
                ids.push(tx.inserir(Comodo {
                    nome: "C".to_owned(),
                    nivel,
                    ambiente: None,
                    contorno,
                    pe_direito: None,
                    etiquetas: vec![],
                    medidas_travadas: Vec::new(),
                }));
            }
            Ok::<_, Erro>(ids)
        })
        .unwrap()
        .0;
    assert_eq!(comodo_do(&p, parede, 1000.0, true), Some(ids[0]));
    assert_eq!(comodo_do(&p, parede, 6000.0, true), Some(ids[1]));
}

#[test]
fn dois_comodos_servindo_dao_o_de_menor_id() {
    let (p, parede, ids) = comodos_ao_redor(&[
        retangulo(0.0, 95.0, 4000.0, 3000.0),
        retangulo(0.0, 95.0, 4000.0, 3000.0),
    ]);
    let menor = ids[0].min(ids[1]);
    assert_eq!(comodo_do(&p, parede, 1500.0, true), Some(menor));
}

#[test]
fn piso_e_forro_dao_o_comodo_do_apoio() {
    let (p, _parede, ids) = comodos_ao_redor(&[retangulo(0.0, 95.0, 4000.0, 3000.0)]);
    let piso = Ponto {
        apoio: ApoioDoPonto::Piso {
            comodo: ids[0],
            ponto: PontoPlanta::novo(100.0, 100.0),
        },
        ..ponto_na_parede(TipoDePonto::Interruptor, Id::<Parede>::novo(), 0.0, true)
    };
    assert_eq!(comodo_do_ponto(&p, &piso), Some(ids[0]));
}

// ---- Correção 1: ambiente, eixo, pares, forro e piso, nível mais baixo, recusado ----

#[test]
fn apagar_ambiente_com_pontos_ligados_entre_si_e_com_um_de_outro_ambiente() {
    let (mut p, parede_a) = parede_base();
    let amb_a = p.ambientes().iter().next().map(|(id, _)| id).unwrap();
    let nivel = p.niveis().iter().next().map(|(id, _)| id).unwrap();
    let (parede_a2, parede_b) = p
        .transacao("outro ambiente", |tx| {
            let a2 = tx.inserir(parede_nova(
                amb_a,
                PontoPlanta::novo(0.0, 500.0),
                PontoPlanta::novo(4000.0, 500.0),
                LadoReferencia::Centro,
            ));
            let amb_b = tx.inserir(Ambiente {
                nome: "Outra".to_owned(),
                pe_direito: 2700.0,
                ordem: 1,
                nivel: Some(nivel),
                etiquetas: vec![],
                codigo: 2,
            });
            let b = tx.inserir(parede_nova(
                amb_b,
                PontoPlanta::novo(0.0, 1000.0),
                PontoPlanta::novo(4000.0, 1000.0),
                LadoReferencia::Centro,
            ));
            Ok::<_, Erro>((a2, b))
        })
        .unwrap()
        .0;
    let ids = com_pontos(
        &mut p,
        vec![
            ponto_na_parede(TipoDePonto::LuzDeParede, parede_a, 1000.0, true),
            ponto_na_parede(TipoDePonto::Interruptor, parede_a2, 1000.0, true),
            ponto_na_parede(TipoDePonto::Interruptor, parede_b, 1000.0, true),
        ],
        &[(0, 1), (1, 2)],
    );
    let antes = json(&p);
    let (_, reg) = p
        .transacao("apagar ambiente", |tx| {
            tx.remover_ambiente_em_cascata(amb_a)
        })
        .unwrap();
    assert!(!p.pontos().contem(ids[0]));
    assert!(!p.pontos().contem(ids[1]));
    assert!(p.pontos().contem(ids[2]), "o ponto do outro ambiente fica");
    assert!(p.eletrodutos().is_empty(), "os dois eletrodutos saem");
    desfazer_e_conferir(&mut p, &antes, &reg);
}

#[test]
fn comodo_com_contorno_no_eixo_da_o_lado_da_face_para_cada_lado_de_referencia() {
    for lado in [
        LadoReferencia::Centro,
        LadoReferencia::Esquerdo,
        LadoReferencia::Direito,
    ] {
        let (mut p, parede) = parede_com_lado(lado);
        let nivel = p.niveis().iter().next().map(|(id, _)| id).unwrap();
        let (cima, baixo) = p
            .transacao("cômodos no eixo", |tx| {
                let cima = tx.inserir(Comodo {
                    nome: "Cima".to_owned(),
                    nivel,
                    ambiente: None,
                    contorno: retangulo(0.0, 0.0, 4000.0, 3000.0),
                    pe_direito: None,
                    etiquetas: vec![],
                    medidas_travadas: Vec::new(),
                });
                let baixo = tx.inserir(Comodo {
                    nome: "Baixo".to_owned(),
                    nivel,
                    ambiente: None,
                    contorno: retangulo(0.0, -3000.0, 4000.0, 0.0),
                    pe_direito: None,
                    etiquetas: vec![],
                    medidas_travadas: Vec::new(),
                });
                Ok::<_, Erro>((cima, baixo))
            })
            .unwrap()
            .0;
        for lado_ponto in [true, false] {
            // O ponto sai para o lado +n quando o lado do ponto é o de referência da parede.
            let para_mais_n = lado_ponto == !matches!(lado, LadoReferencia::Direito);
            let esperado = if para_mais_n { cima } else { baixo };
            assert_eq!(
                comodo_do(&p, parede, 1500.0, lado_ponto),
                Some(esperado),
                "{lado:?}, lado do ponto {lado_ponto}"
            );
        }
    }
}

#[test]
fn par_repetido_na_mesma_ordem_e_recusado() {
    let (mut p, parede) = parede_base();
    let a = ponto_na_parede(TipoDePonto::LuzDeTeto, parede, 500.0, true);
    let b = ponto_na_parede(TipoDePonto::Interruptor, parede, 1500.0, true);
    let ids = com_pontos(&mut p, vec![a, b], &[(0, 1)]);
    let (campo, motivo) = campo_e_motivo(erro_de(p.transacao("de novo", |tx| {
        tx.inserir(eletroduto(ids[0], ids[1], 0.0));
        Ok::<_, Erro>(())
    })));
    assert_eq!(campo, "b");
    assert_eq!(motivo, MSG_PAR);
}

#[test]
fn ponto_inexistente_no_campo_b_e_recusado_pela_referencia() {
    let (mut p, parede) = parede_base();
    let ids = com_pontos(
        &mut p,
        vec![ponto_na_parede(TipoDePonto::LuzDeTeto, parede, 500.0, true)],
        &[],
    );
    let inexistente = Id::<Ponto>::novo();
    match erro_de(p.transacao("ligar", |tx| {
        tx.inserir(eletroduto(ids[0], inexistente, 0.0));
        Ok::<_, Erro>(())
    })) {
        Erro::ReferenciaInexistente { campo, .. } => assert_eq!(campo, "b"),
        outro => panic!("erro inesperado: {outro}"),
    }
}

#[test]
fn ponto_de_forro_e_de_piso_dao_o_proprio_comodo_e_o_proprio_ponto() {
    let (p, _parede, ids) = comodos_ao_redor(&[retangulo(0.0, 95.0, 4000.0, 3000.0)]);
    let comodo = ids[0];
    let forro = Ponto {
        apoio: ApoioDoPonto::Forro {
            comodo,
            ponto: PontoPlanta::novo(123.0, 456.0),
        },
        ..ponto_na_parede(TipoDePonto::LuzDeTeto, Id::<Parede>::novo(), 0.0, true)
    };
    assert_eq!(comodo_do_ponto(&p, &forro), Some(comodo));
    assert_eq!(
        posicao_do_ponto_em_planta(&p, &forro),
        Some(PontoPlanta::novo(123.0, 456.0))
    );
    let piso = Ponto {
        apoio: ApoioDoPonto::Piso {
            comodo,
            ponto: PontoPlanta::novo(77.0, 88.0),
        },
        ..ponto_na_parede(TipoDePonto::TomadaBaixa, Id::<Parede>::novo(), 0.0, true)
    };
    assert_eq!(comodo_do_ponto(&p, &piso), Some(comodo));
    assert_eq!(
        posicao_do_ponto_em_planta(&p, &piso),
        Some(PontoPlanta::novo(77.0, 88.0))
    );
}

#[test]
fn parede_sem_nivel_proprio_nem_no_ambiente_usa_o_nivel_mais_baixo() {
    let mut p = Projeto::novo("sem nível");
    let ((comodo_baixo, comodo_alto, parede), _) = p
        .transacao("cena", |tx| {
            let baixo = tx.inserir(Nivel {
                nome: "Térreo".to_owned(),
                elevacao: 0.0,
                pe_direito: 2700.0,
                ordem: 0,
                etiquetas: vec![],
            });
            let alto = tx.inserir(Nivel {
                nome: "Superior".to_owned(),
                elevacao: 2800.0,
                pe_direito: 2700.0,
                ordem: 1,
                etiquetas: vec![],
            });
            let amb = tx.inserir(Ambiente {
                nome: "Sala".to_owned(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: None,
                etiquetas: vec![],
                codigo: 1,
            });
            let parede = tx.inserir(parede_nova(
                amb,
                PontoPlanta::novo(0.0, 0.0),
                PontoPlanta::novo(4000.0, 0.0),
                LadoReferencia::Centro,
            ));
            let contorno = retangulo(0.0, 95.0, 4000.0, 3000.0);
            let comodo_baixo = tx.inserir(Comodo {
                nome: "Baixo".to_owned(),
                nivel: baixo,
                ambiente: None,
                contorno: contorno.clone(),
                pe_direito: None,
                etiquetas: vec![],
                medidas_travadas: Vec::new(),
            });
            let comodo_alto = tx.inserir(Comodo {
                nome: "Alto".to_owned(),
                nivel: alto,
                ambiente: None,
                contorno,
                pe_direito: None,
                etiquetas: vec![],
                medidas_travadas: Vec::new(),
            });
            Ok::<_, Erro>((comodo_baixo, comodo_alto, parede))
        })
        .unwrap();
    assert_ne!(comodo_baixo, comodo_alto);
    assert_eq!(comodo_do(&p, parede, 1500.0, true), Some(comodo_baixo));
}

#[test]
fn eletroduto_recusado_sai_quando_a_luz_vira_tomada() {
    let (mut p, parede) = parede_base();
    let lt = ponto_na_parede(TipoDePonto::LuzDeTeto, parede, 500.0, true);
    let outra = ponto_na_parede(TipoDePonto::LuzDeParede, parede, 1500.0, true);
    let ids = com_pontos(&mut p, vec![lt, outra], &[]);
    p.transacao("recusar", |tx| {
        tx.inserir(Eletroduto {
            a: ids[0],
            b: ids[1],
            percurso: PercursoDoEletroduto::Teto,
            flecha: 0.0,
            estado: EstadoDoEletroduto::Recusado,
        });
        Ok::<_, Erro>(())
    })
    .unwrap();
    assert_eq!(p.eletrodutos().len(), 1);
    p.transacao("trocar", |tx| {
        tx.trocar_tipo_do_ponto(ids[0], TipoDePonto::TomadaBaixa)
    })
    .unwrap();
    assert!(
        p.eletrodutos().is_empty(),
        "o recusado também sai com o tipo novo"
    );
}
