//! Os tipos da lavanderia e da sala (PR 6): valores típicos, grupos da tela, acabamento e o que cada
//! desenho tem de reconhecível (a frente em −Y, a porta redonda, a coluna, os pés e a frente curva).

use importador::cena::{Cena, Opcoes};
use modelo::{AberturaDaLavadora, AcabamentoDoObjeto, ObjetoParametrico, TipoParametrico};

type P3 = [f64; 3];

/// Os triângulos de cada peça da cena, pelo nome dela (em mm).
fn pecas(cena: &Cena) -> Vec<(String, Vec<P3>)> {
    let escala = cena.mm_por_unidade;
    cena.malhas
        .iter()
        .map(|m| {
            let nome = m.nome.clone().unwrap_or_default();
            let pts = m
                .triangulos
                .iter()
                .flat_map(|t| t.posicoes)
                .map(|p| [p[0] * escala, p[1] * escala, p[2] * escala])
                .collect();
            (nome, pts)
        })
        .collect()
}

/// A caixa (mínimo e máximo por eixo) dos pontos.
fn caixa(pts: &[P3]) -> (P3, P3) {
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for p in pts {
        for k in 0..3 {
            min[k] = min[k].min(p[k]);
            max[k] = max[k].max(p[k]);
        }
    }
    (min, max)
}

fn gerar(r: &ObjetoParametrico) -> Vec<(String, Vec<P3>)> {
    pecas(&objetos::gerar(r).unwrap())
}

fn de_nome<'a>(pecas: &'a [(String, Vec<P3>)], nome: &str) -> Vec<&'a Vec<P3>> {
    pecas
        .iter()
        .filter(|(n, _)| n == nome)
        .map(|(_, p)| p)
        .collect()
}

#[test]
fn padrao_dos_tipos_novos_segue_a_tabela() {
    let lavadora = objetos::padrao(&TipoParametrico::Lavadora {
        abertura: AberturaDaLavadora::Frontal,
    });
    assert_eq!(lavadora.medida_mm, [600.0, 600.0, 850.0]);
    assert_eq!(lavadora.folga_mm, [50.0, 50.0, 20.0]);
    assert_eq!(lavadora.acabamento, AcabamentoDoObjeto::Branco);
    let superior = objetos::padrao(&TipoParametrico::Lavadora {
        abertura: AberturaDaLavadora::Superior,
    });
    assert_eq!(superior.medida_mm, [600.0, 650.0, 1050.0]);
    // Nicho: L = 600 + 50 e P = 650 + 50; a altura não tem folga (a tampa abre por cima).
    assert_eq!(
        objetos::nicho_mm(&superior),
        [Some(650.0), Some(700.0), None],
        "a lavadora de tampa não tem folga na altura"
    );
    let tanque_sem = objetos::padrao(&TipoParametrico::Tanque { com_coluna: false });
    assert_eq!(tanque_sem.medida_mm, [600.0, 500.0, 350.0]);
    assert_eq!(objetos::base_inicial_mm(&tanque_sem), 500.0);
    assert_eq!(
        objetos::base_inicial_mm(&objetos::padrao(&TipoParametrico::Tanque {
            com_coluna: true
        })),
        0.0
    );
    assert_eq!(objetos::rotulo_do_nicho(&tanque_sem.tipo), "Espaço mínimo");
    let tv_pe = objetos::padrao(&TipoParametrico::Televisor { com_pe: true });
    assert_eq!(tv_pe.medida_mm, [1230.0, 260.0, 780.0]);
    assert_eq!(tv_pe.acabamento, AcabamentoDoObjeto::Preto);
    assert_eq!(objetos::base_inicial_mm(&tv_pe), 500.0);
    let tv_parede = objetos::padrao(&TipoParametrico::Televisor { com_pe: false });
    assert_eq!(tv_parede.medida_mm, [1230.0, 60.0, 710.0]);
    assert_eq!(objetos::base_inicial_mm(&tv_parede), 1000.0);
    let ar = objetos::padrao(&TipoParametrico::ArCondicionado);
    assert_eq!(ar.medida_mm, [900.0, 230.0, 300.0]);
    assert_eq!(ar.folga_mm, [300.0, 0.0, 150.0]);
    assert_eq!(objetos::base_inicial_mm(&ar), 2100.0);
    assert_eq!(ar.acabamento, AcabamentoDoObjeto::Branco);
    assert_eq!(objetos::rotulo_do_nicho(&ar.tipo), "Espaço mínimo");
}

#[test]
fn familias_seguem_a_ordem_cozinha_lavanderia_sala() {
    let grupos: Vec<objetos::Grupo> = objetos::familias().iter().map(objetos::grupo).collect();
    let mut ordenados = grupos.clone();
    // Cada grupo forma um bloco contínuo, na ordem cozinha, lavanderia, sala.
    let ordem = |g: &objetos::Grupo| match g {
        objetos::Grupo::Cozinha => 0,
        objetos::Grupo::Lavanderia => 1,
        objetos::Grupo::Sala => 2,
        objetos::Grupo::Loucas => 3,
    };
    ordenados.sort_by_key(ordem);
    assert_eq!(grupos, ordenados);
    // O tanque é louça (PR 7): não está mais na lista dos eletrodomésticos.
    assert!(
        !objetos::familias()
            .iter()
            .any(|t| matches!(t, TipoParametrico::Tanque { .. })),
        "o tanque sai dos eletrodomésticos"
    );
    assert_eq!(
        objetos::grupo(&TipoParametrico::Tanque { com_coluna: true }),
        objetos::Grupo::Loucas
    );
    assert!(
        objetos::familias_de_loucas()
            .iter()
            .all(|t| objetos::grupo(t) == objetos::Grupo::Loucas),
        "a lista de louças é só do grupo de louças"
    );
    assert_eq!(
        objetos::grupo(&TipoParametrico::Secadora),
        objetos::Grupo::Lavanderia
    );
    assert_eq!(
        objetos::grupo(&TipoParametrico::ArCondicionado),
        objetos::Grupo::Sala
    );
    assert_eq!(
        objetos::grupo(&TipoParametrico::Forno),
        objetos::Grupo::Cozinha
    );
    assert_eq!(objetos::Grupo::Lavanderia.nome(), "Lavanderia");
}

#[test]
fn as_variantes_novas_estao_na_familia_certa() {
    let lavadoras = objetos::variantes(&TipoParametrico::Lavadora {
        abertura: AberturaDaLavadora::Frontal,
    });
    assert_eq!(lavadoras.len(), 2);
    let tanques = objetos::variantes(&TipoParametrico::Tanque { com_coluna: true });
    assert_eq!(
        tanques,
        vec![
            TipoParametrico::Tanque { com_coluna: true },
            TipoParametrico::Tanque { com_coluna: false },
        ]
    );
    assert_eq!(
        objetos::variantes(&TipoParametrico::Televisor { com_pe: false }),
        vec![
            TipoParametrico::Televisor { com_pe: true },
            TipoParametrico::Televisor { com_pe: false },
        ]
    );
    assert_eq!(objetos::variantes(&TipoParametrico::Secadora).len(), 1);
    assert_eq!(
        objetos::variantes(&TipoParametrico::ArCondicionado).len(),
        1
    );
}

#[test]
fn ar_condicionado_tem_a_frente_levemente_curva() {
    let r = objetos::padrao(&TipoParametrico::ArCondicionado);
    let [_, p, a] = r.medida_mm;
    let pecas = gerar(&r);
    let corpo = de_nome(&pecas, "Corpo");
    assert_eq!(corpo.len(), 1);
    let frente_em = |z: f64| {
        corpo[0]
            .iter()
            .filter(|q| (q[2] - z).abs() < 1e-6)
            .map(|q| q[1])
            .fold(f64::INFINITY, f64::min)
    };
    let hp = p / 2.0;
    // A frente está recuada nas pontas (25 mm) e avança até a face do meio da altura.
    assert!(
        (frente_em(0.0) - (-hp + 25.0)).abs() < 0.01,
        "{}",
        frente_em(0.0)
    );
    assert!(
        (frente_em(a / 2.0) - (-hp)).abs() < 0.01,
        "{}",
        frente_em(a / 2.0)
    );
}

#[test]
fn tanque_com_coluna_vai_ao_piso_e_sem_coluna_nao_tem_coluna() {
    let com = gerar(&objetos::padrao(&TipoParametrico::Tanque {
        com_coluna: true,
    }));
    let coluna = de_nome(&com, "Coluna");
    assert_eq!(coluna.len(), 1);
    let (min, max) = caixa(coluna[0]);
    assert_eq!(min[2], 0.0, "a coluna chega ao piso");
    let cuba = de_nome(&com, "Fundo da cuba");
    let (min_cuba, _) = caixa(cuba[0]);
    assert!(
        (max[2] - min_cuba[2]).abs() < 0.01,
        "a coluna termina onde a cuba começa"
    );
    let sem = gerar(&objetos::padrao(&TipoParametrico::Tanque {
        com_coluna: false,
    }));
    assert!(de_nome(&sem, "Coluna").is_empty());
    // A cuba é funda: as paredes sobem até o topo e o fundo fica 40 mm acima da base.
    let (min_fundo, max_fundo) = caixa(de_nome(&sem, "Fundo da cuba")[0]);
    assert_eq!(min_fundo[2], 0.0);
    assert!((max_fundo[2] - 40.0).abs() < 0.01);
}

#[test]
fn rampa_do_tanque_sobe_na_frente_e_desce_ate_o_piso_no_meio_da_cuba() {
    // A rampa desce da frente para o fundo (para o ralo): o ponto mais alto fica na frente, o mais
    // atrás fica no piso da cuba, e nenhum ponto está no plano da parede da frente (40 mm).
    let r = objetos::padrao(&TipoParametrico::Tanque { com_coluna: false });
    let [_, p, _] = r.medida_mm;
    let hp = p / 2.0;
    let g = gerar(&r);
    let pontos: Vec<P3> = de_nome(&g, "Rampa de esfregar")
        .into_iter()
        .flatten()
        .copied()
        .collect();
    assert!(!pontos.is_empty(), "a rampa existe");
    let mais_alto = pontos
        .iter()
        .max_by(|a, b| a[2].total_cmp(&b[2]))
        .expect("um ponto");
    let mais_atras = pontos
        .iter()
        .max_by(|a, b| a[1].total_cmp(&b[1]))
        .expect("um ponto");
    assert!(
        mais_alto[1] < -hp + 60.0,
        "o ponto mais alto fica na frente da cuba: y = {}",
        mais_alto[1]
    );
    assert!(
        (mais_atras[2] - 40.0).abs() < 0.01,
        "a rampa acaba no piso da cuba (40 mm): z = {}",
        mais_atras[2]
    );
    assert!(
        pontos.iter().all(|q| q[1] > -hp + 40.0),
        "nenhum ponto da rampa fica no plano da parede da frente"
    );
}

#[test]
fn televisor_com_pe_tem_dois_pes_no_piso_e_separados() {
    let r = objetos::padrao(&TipoParametrico::Televisor { com_pe: true });
    let pecas = gerar(&r);
    let pes = de_nome(&pecas, "Pé");
    assert_eq!(pes.len(), 2);
    let (a, b) = (caixa(pes[0]), caixa(pes[1]));
    assert_eq!(a.0[2], 0.0);
    assert_eq!(b.0[2], 0.0);
    // As placas dos pés não se cruzam: uma fica inteira de um lado do eixo e a outra do outro.
    assert!(a.1[0] < b.0[0] || b.1[0] < a.0[0], "os pés se sobrepõem");
    // A tela fica na frente do painel (em −Y) e é escura.
    let tela = caixa(de_nome(&pecas, "Tela")[0]);
    let painel = caixa(de_nome(&pecas, "Painel")[0]);
    assert!(tela.0[1] < painel.0[1] + 0.01 && tela.1[1] <= painel.0[1] + 3.01);
    assert!(tela.0[2] > 0.0 && tela.1[2] < painel.1[2]);
}

#[test]
fn lavadora_frontal_tem_porta_redonda_e_gaveta_na_frente() {
    let r = objetos::padrao(&TipoParametrico::Lavadora {
        abertura: AberturaDaLavadora::Frontal,
    });
    let pecas = gerar(&r);
    let gaveta = caixa(de_nome(&pecas, "Gaveta de sabão")[0]);
    let porta = caixa(de_nome(&pecas, "Porta")[0]);
    let vidro = caixa(de_nome(&pecas, "Vidro da porta")[0]);
    let hp = r.medida_mm[1] / 2.0;
    // A gaveta é a parte mais à frente do conjunto, e a porta fica atrás do painel.
    assert!((gaveta.0[1] + hp).abs() < 0.01);
    assert!(porta.0[1] > gaveta.0[1]);
    // O vidro fica na frente do anel da porta e é redondo (mesma altura e largura).
    assert!(vidro.0[1] < porta.0[1]);
    let largura = vidro.1[0] - vidro.0[0];
    let altura = vidro.1[2] - vidro.0[2];
    assert!((largura - altura).abs() < 1.0, "o vidro é redondo");
}

#[test]
fn secadora_tem_porta_cega_e_nao_tem_gaveta_nem_vidro() {
    let pecas = gerar(&objetos::padrao(&TipoParametrico::Secadora));
    assert!(de_nome(&pecas, "Gaveta de sabão").is_empty());
    assert!(de_nome(&pecas, "Vidro da porta").is_empty());
    assert_eq!(de_nome(&pecas, "Tampa da porta").len(), 1);
    // Painel no alto, na frente do conjunto (a frente é o painel).
    let r = objetos::padrao(&TipoParametrico::Secadora);
    let painel = caixa(de_nome(&pecas, "Painel de comando")[0]);
    assert!((painel.0[1] + r.medida_mm[1] / 2.0).abs() < 0.01);
}

#[test]
fn lavadora_superior_tem_tampa_no_alto_e_painel_atras() {
    let r = objetos::padrao(&TipoParametrico::Lavadora {
        abertura: AberturaDaLavadora::Superior,
    });
    let pecas = gerar(&r);
    let tampa = caixa(de_nome(&pecas, "Tampa")[0]);
    let painel = caixa(de_nome(&pecas, "Painel de comando")[0]);
    let [_, p, a] = r.medida_mm;
    assert!((tampa.1[2] - (a - 20.0)).abs() < 0.01);
    assert!(painel.1[2] > tampa.1[2], "o painel sobe até o topo");
    assert!(painel.0[1] > 0.0, "o painel fica atrás da tampa (em +Y)");
    assert!(painel.1[1] <= p / 2.0 + 0.01);
    assert_eq!(de_nome(&pecas, "Vidro da tampa").len(), 1);
}

/// O GLB do tipo novo volta com a mesma caixa e a frente em −Y, como os outros.
#[test]
fn glb_dos_tipos_novos_volta_com_a_frente_em_menos_y() {
    let r = objetos::padrao(&TipoParametrico::Televisor { com_pe: false });
    let bytes = objetos::gerar_glb(&r).unwrap();
    let lida = importador::gltf::ler_glb(&bytes, &Opcoes::default()).unwrap();
    let pecas = pecas(&lida);
    let tela = caixa(de_nome(&pecas, "Tela")[0]);
    let painel = caixa(de_nome(&pecas, "Painel")[0]);
    assert!(tela.0[1] < painel.0[1], "a tela fica na frente, em −Y");
}
