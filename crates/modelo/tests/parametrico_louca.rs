//! Receita dos tipos de louça e metal (PR 7): ida e volta no JSON, leitura tolerante das variantes
//! novas, o acabamento cromado e a folga de 600 mm que a bacia pede à frente.

mod comum;

use comum::*;
use modelo::*;

fn receita(tipo: TipoParametrico, medida: [f64; 3], folga: [f64; 3]) -> ObjetoParametrico {
    ObjetoParametrico {
        tipo,
        medida_mm: medida,
        folga_mm: folga,
        acabamento: AcabamentoDoObjeto::Branco,
    }
}

fn objeto_com(receita: Option<ObjetoParametrico>) -> ObjetoMalha {
    let mut m = objeto_malha();
    m.parametrico = receita;
    m
}

/// O objeto como texto JSON, com a receita trocada por `trocar`.
fn json_com(m: &ObjetoMalha, trocar: impl FnOnce(&mut serde_json::Value)) -> String {
    let mut v = serde_json::to_value(m).unwrap();
    trocar(&mut v);
    v.to_string()
}

/// Os tipos novos, com uma medida dentro dos limites deles, e a etiqueta que o JSON deve usar.
fn tipos_novos() -> Vec<(TipoParametrico, [f64; 3], &'static str)> {
    use FormaDaCuba::*;
    use MontagemDaTorneira::*;
    vec![
        (
            TipoParametrico::Bacia { com_caixa: true },
            [370.0, 650.0, 770.0],
            "bacia",
        ),
        (
            TipoParametrico::CubaDeBanheiro {
                forma: ApoioRedonda,
            },
            [400.0, 400.0, 140.0],
            "cuba_de_banheiro",
        ),
        (
            TipoParametrico::CubaDeBanheiro { forma: Embutir },
            [490.0, 360.0, 160.0],
            "cuba_de_banheiro",
        ),
        (
            TipoParametrico::Lavatorio { com_coluna: false },
            [450.0, 350.0, 150.0],
            "lavatorio",
        ),
        (
            TipoParametrico::PiaDeCozinha { duas_cubas: true },
            [860.0, 430.0, 180.0],
            "pia_de_cozinha",
        ),
        (
            TipoParametrico::Torneira {
                montagem: BancadaAlta,
            },
            [50.0, 220.0, 320.0],
            "torneira",
        ),
        (
            TipoParametrico::Chuveiro { de_parede: false },
            [250.0, 250.0, 120.0],
            "chuveiro",
        ),
        (
            TipoParametrico::BoxDeVidro { de_canto: true },
            [900.0, 900.0, 1900.0],
            "box_de_vidro",
        ),
        (
            TipoParametrico::Banheira { de_embutir: true },
            [1500.0, 700.0, 450.0],
            "banheira",
        ),
    ]
}

#[test]
fn tipos_de_louca_e_metal_vao_e_voltam_com_a_etiqueta_certa() {
    for (tipo, medida, etiqueta) in tipos_novos() {
        let r = receita(tipo, medida, [0.0; 3]);
        assert!(r.e_valida(), "{tipo:?} deveria valer");
        let m = objeto_com(Some(r));
        let texto = serde_json::to_string(&m).unwrap();
        assert!(
            texto.contains(&format!("\"tipo\":\"{etiqueta}\"")),
            "{tipo:?}: {texto}"
        );
        let lido: ObjetoMalha = serde_json::from_str(&texto).unwrap();
        assert_eq!(lido.parametrico, Some(r), "{tipo:?}");
    }
}

#[test]
fn acabamento_cromado_vai_e_volta() {
    let mut r = receita(
        TipoParametrico::Chuveiro { de_parede: true },
        [250.0, 400.0, 120.0],
        [0.0; 3],
    );
    r.acabamento = AcabamentoDoObjeto::Cromado;
    let texto = serde_json::to_string(&objeto_com(Some(r))).unwrap();
    assert!(texto.contains("\"acabamento\":\"cromado\""), "{texto}");
    let lido: ObjetoMalha = serde_json::from_str(&texto).unwrap();
    assert_eq!(lido.parametrico, Some(r));
}

#[test]
fn forma_ou_montagem_desconhecida_vira_decoracao_sem_erro() {
    let cuba = receita(
        TipoParametrico::CubaDeBanheiro {
            forma: FormaDaCuba::Embutir,
        },
        [490.0, 360.0, 160.0],
        [0.0; 3],
    );
    let m = objeto_com(Some(cuba));
    type Troca = Box<dyn Fn(&mut serde_json::Value)>;
    let trocas: Vec<Troca> = vec![
        Box::new(|v| v["parametrico"]["tipo"]["forma"] = "oval".into()),
        Box::new(|v| v["parametrico"]["tipo"]["forma"] = 3.into()),
    ];
    for troca in trocas {
        let texto = json_com(&m, |v| troca(v));
        let lido: ObjetoMalha = serde_json::from_str(&texto).unwrap();
        assert_eq!(lido.parametrico, None, "{texto}");
        assert_eq!(lido.nome, m.nome, "o objeto continua como decoração");
    }
    let torneira = receita(
        TipoParametrico::Torneira {
            montagem: MontagemDaTorneira::Parede,
        },
        [60.0, 220.0, 80.0],
        [0.0; 3],
    );
    let m = objeto_com(Some(torneira));
    let texto = json_com(&m, |v| v["parametrico"]["tipo"]["montagem"] = "teto".into());
    let lido: ObjetoMalha = serde_json::from_str(&texto).unwrap();
    assert_eq!(lido.parametrico, None);
}

#[test]
fn folga_de_600_vale_para_a_bacia_e_701_nao() {
    let mut r = receita(
        TipoParametrico::Bacia { com_caixa: false },
        [370.0, 530.0, 400.0],
        [400.0, 600.0, 0.0],
    );
    assert_eq!(r.defeito(), None, "a bacia pede 600 mm à frente");
    r.folga_mm[1] = 600.5;
    assert!(r.defeito().is_some());
}

#[test]
fn bacia_nao_tem_folga_na_altura() {
    assert_eq!(
        folga_aplicavel(&TipoParametrico::Bacia { com_caixa: true }),
        [true, true, false]
    );
    assert_eq!(
        folga_aplicavel(&TipoParametrico::Chuveiro { de_parede: true }),
        [true, true, true]
    );
}

#[test]
fn limites_da_banheira_e_do_box_cobrem_as_medidas_tipicas() {
    let [l, p, a] = limites_do_tipo(&TipoParametrico::Banheira { de_embutir: false });
    assert!(l[0] <= 1500.0 && 1700.0 <= l[1], "{l:?}");
    assert!(p[0] <= 700.0 && 800.0 <= p[1], "{p:?}");
    assert!(a[0] <= 450.0 && 580.0 <= a[1], "{a:?}");
    let [_, pb_reta, _] = limites_do_tipo(&TipoParametrico::BoxDeVidro { de_canto: false });
    assert!(
        pb_reta[0] <= 40.0 && 40.0 <= pb_reta[1],
        "o box reto tem 40 mm: {pb_reta:?}"
    );
    let [_, pb_canto, _] = limites_do_tipo(&TipoParametrico::BoxDeVidro { de_canto: true });
    assert!(
        pb_canto[0] <= 900.0 && 900.0 <= pb_canto[1],
        "o de canto tem 900: {pb_canto:?}"
    );
}
