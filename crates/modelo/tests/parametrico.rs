//! Receita de eletrodoméstico gerado por código (`ObjetoMalha::parametrico`): ida e volta, leitura
//! tolerante, validação e os limites de cada tipo.

mod comum;

use comum::*;
use modelo::*;

fn receita(tipo: TipoParametrico, medida: [f64; 3], folga: [f64; 3]) -> ObjetoParametrico {
    ObjetoParametrico {
        tipo,
        medida_mm: medida,
        folga_mm: folga,
        acabamento: AcabamentoDoObjeto::Inox,
    }
}

fn geladeira() -> ObjetoParametrico {
    receita(
        TipoParametrico::Geladeira {
            portas: PortasDaGeladeira::Duplex,
        },
        [700.0, 700.0, 1850.0],
        [100.0, 50.0, 100.0],
    )
}

fn objeto_com(receita: Option<ObjetoParametrico>) -> ObjetoMalha {
    let mut m = objeto_malha();
    m.parametrico = receita;
    m
}

/// O objeto como texto JSON (o mesmo que o arquivo grava), com a receita trocada por `trocar`.
fn json_com(m: &ObjetoMalha, trocar: impl FnOnce(&mut serde_json::Value)) -> String {
    let mut v = serde_json::to_value(m).unwrap();
    trocar(&mut v);
    v.to_string()
}

#[test]
fn receita_vai_e_volta_no_json_igual() {
    let m = objeto_com(Some(geladeira()));
    let texto = serde_json::to_string(&m).unwrap();
    assert!(texto.contains("\"parametrico\""), "{texto}");
    assert!(texto.contains("\"tipo\":\"geladeira\""), "{texto}");
    let lido: ObjetoMalha = serde_json::from_str(&texto).unwrap();
    assert_eq!(lido, m);
    assert_eq!(serde_json::to_string(&lido).unwrap(), texto);
}

#[test]
fn sem_receita_o_campo_nao_e_gravado() {
    let m = objeto_com(None);
    let texto = serde_json::to_string(&m).unwrap();
    assert!(!texto.contains("parametrico"), "{texto}");
    let lido: ObjetoMalha = serde_json::from_str(&texto).unwrap();
    assert_eq!(lido.parametrico, None);
}

#[test]
fn todos_os_tipos_vao_e_voltam() {
    let tipos = [
        TipoParametrico::Geladeira {
            portas: PortasDaGeladeira::LadoALado,
        },
        TipoParametrico::Geladeira {
            portas: PortasDaGeladeira::Inversa,
        },
        TipoParametrico::Geladeira {
            portas: PortasDaGeladeira::Uma,
        },
        TipoParametrico::Fogao { bocas: 5 },
        TipoParametrico::Cooktop {
            bocas: 4,
            inducao: true,
        },
        TipoParametrico::Forno,
        TipoParametrico::MicroOndas,
        TipoParametrico::Coifa { ilha: true },
        TipoParametrico::LavaLoucas,
    ];
    for tipo in tipos {
        let medida = match tipo {
            TipoParametrico::Geladeira { .. } => [910.0, 750.0, 1790.0],
            TipoParametrico::Fogao { .. } => [760.0, 610.0, 880.0],
            TipoParametrico::Cooktop { .. } => [590.0, 510.0, 100.0],
            TipoParametrico::Forno => [595.0, 550.0, 595.0],
            TipoParametrico::MicroOndas => [500.0, 390.0, 300.0],
            TipoParametrico::Coifa { .. } => [900.0, 500.0, 900.0],
            TipoParametrico::LavaLoucas => [598.0, 600.0, 845.0],
        };
        let r = receita(tipo, medida, [0.0, 0.0, 0.0]);
        assert!(r.e_valida(), "{tipo:?} deveria valer");
        let m = objeto_com(Some(r));
        let texto = serde_json::to_string(&m).unwrap();
        let lido: ObjetoMalha = serde_json::from_str(&texto).unwrap();
        assert_eq!(lido.parametrico, Some(r), "{tipo:?}");
    }
}

#[test]
fn tipo_de_outra_versao_vira_decoracao_sem_erro() {
    let m = objeto_com(Some(geladeira()));
    let texto = json_com(&m, |v| {
        v["parametrico"]["tipo"]["tipo"] = "churrasqueira_futura".into();
    });
    let lido: ObjetoMalha = serde_json::from_str(&texto).unwrap();
    assert_eq!(lido.parametrico, None);
    assert_eq!(lido.nome, m.nome);
    assert_eq!(lido.recurso, m.recurso);
}

#[test]
fn valores_que_nao_se_entendem_viram_none() {
    let m = objeto_com(Some(geladeira()));
    type Troca = Box<dyn Fn(&mut serde_json::Value)>;
    let casos: Vec<(&str, Troca)> = vec![
        (
            "acabamento desconhecido",
            Box::new(|v| v["parametrico"]["acabamento"] = "dourado".into()),
        ),
        (
            "medida com texto",
            Box::new(|v| v["parametrico"]["medida_mm"] = serde_json::json!(["a", 1, 2])),
        ),
        (
            "medida nula",
            Box::new(|v| v["parametrico"]["medida_mm"] = serde_json::Value::Null),
        ),
        (
            "medida fora da faixa do tipo",
            Box::new(|v| v["parametrico"]["medida_mm"][0] = 5000.0.into()),
        ),
        (
            "folga fora da faixa",
            Box::new(|v| v["parametrico"]["folga_mm"][1] = 900.0.into()),
        ),
        (
            "parametrico com outra forma",
            Box::new(|v| v["parametrico"] = serde_json::json!("geladeira")),
        ),
        (
            "porta desconhecida",
            Box::new(|v| v["parametrico"]["tipo"]["portas"] = "quatro".into()),
        ),
    ];
    for (nome, trocar) in casos {
        let texto = json_com(&m, |v| trocar(v));
        let lido: ObjetoMalha = serde_json::from_str(&texto)
            .unwrap_or_else(|e| panic!("{nome}: o projeto não pode deixar de abrir ({e})"));
        assert_eq!(lido.parametrico, None, "{nome}");
        assert_eq!(lido.nome, m.nome, "{nome}");
    }
}

#[test]
fn bocas_que_o_tipo_nao_tem_viram_none() {
    let fogao = objeto_com(Some(receita(
        TipoParametrico::Fogao { bocas: 4 },
        [510.0, 610.0, 880.0],
        [20.0, 20.0, 0.0],
    )));
    for bocas in [3.0, 7.0, 4.5] {
        let texto = json_com(&fogao, |v| v["parametrico"]["tipo"]["bocas"] = bocas.into());
        let lido: ObjetoMalha = serde_json::from_str(&texto).unwrap();
        assert_eq!(lido.parametrico, None, "fogão com {bocas} bocas");
    }
    let cooktop = receita(
        TipoParametrico::Cooktop {
            bocas: 5,
            inducao: false,
        },
        [750.0, 510.0, 100.0],
        [-30.0, -20.0, 0.0],
    );
    assert!(cooktop.e_valida());
    let c = objeto_com(Some(cooktop));
    let texto = json_com(&c, |v| v["parametrico"]["tipo"]["bocas"] = 6.into());
    let lido: ObjetoMalha = serde_json::from_str(&texto).unwrap();
    assert_eq!(lido.parametrico, None, "cooktop com 6 bocas");
}

#[test]
fn defeitos_da_receita() {
    use DefeitoParametrico::*;
    assert_eq!(geladeira().defeito(), None);
    let mut r = geladeira();
    r.medida_mm[2] = f64::NAN;
    assert_eq!(r.defeito(), Some(NaoFinito { campo: "medida_mm" }));
    let mut r = geladeira();
    r.folga_mm[0] = f64::INFINITY;
    assert_eq!(r.defeito(), Some(NaoFinito { campo: "folga_mm" }));
    let mut r = geladeira();
    r.folga_mm[0] = -200.0;
    assert_eq!(r.defeito(), None, "a folga mínima vale");
    r.folga_mm[0] = -200.5;
    assert!(matches!(
        r.defeito(),
        Some(ForaDaFaixa {
            campo: "folga_mm",
            ..
        })
    ));
    let mut r = geladeira();
    r.medida_mm[0] = 1300.0;
    assert_eq!(r.defeito(), None, "o limite máximo vale");
    r.medida_mm[0] = 1300.1;
    assert!(matches!(
        r.defeito(),
        Some(ForaDaFaixa {
            campo: "medida_mm",
            ..
        })
    ));
    let fogao = receita(
        TipoParametrico::Fogao { bocas: 6 },
        [760.0, 610.0, 880.0],
        [0.0; 3],
    );
    assert_eq!(fogao.defeito(), None);
    let fogao7 = receita(
        TipoParametrico::Fogao { bocas: 7 },
        [760.0, 610.0, 880.0],
        [0.0; 3],
    );
    assert_eq!(
        fogao7.defeito(),
        Some(BocasNaoAceitas {
            aceitas: &[4, 5, 6]
        })
    );
}

#[test]
fn folga_que_nao_se_aplica_ao_eixo() {
    let fogao = TipoParametrico::Fogao { bocas: 4 };
    assert_eq!(folga_aplicavel(&fogao), [true, true, false]);
    assert_eq!(folga_aplicavel(&TipoParametrico::Forno), [true, true, true]);
    assert_eq!(
        folga_aplicavel(&TipoParametrico::Coifa { ilha: false }),
        [true, true, false]
    );
}

#[test]
fn projeto_recusa_receita_invalida_na_transacao() {
    let mut p = exemplo();
    let id = p
        .transacao("inserir", |tx| Ok(tx.inserir(objeto_com(None))))
        .unwrap()
        .0;
    let mut ruim = geladeira();
    ruim.medida_mm[0] = 9000.0;
    let antes = p.clone();
    let resultado = p.transacao("alterar", |tx| {
        tx.alterar(id, |m| m.parametrico = Some(ruim))
    });
    assert!(
        resultado.is_err(),
        "a receita fora da faixa não pode entrar"
    );
    assert_eq!(p, antes, "a transação recusada deixa o projeto como estava");
}
