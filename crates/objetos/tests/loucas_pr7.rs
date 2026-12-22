//! Louças e metais (PR 7): a tabela de medidas, base e nicho; os acabamentos de cada tipo; as cubas e
//! a banheira são ocas (um raio que desce do alto acha o fundo, não o topo de um bloco); o vidro do
//! box usa o vidro que o programa já tem; e os metais saem cromados.

use importador::cena::Cena;
use modelo::{
    AcabamentoDoObjeto, FormaDaCuba, MontagemDaTorneira, ObjetoParametrico, TipoParametrico,
};

type P3 = [f64; 3];

fn receita(tipo: TipoParametrico) -> ObjetoParametrico {
    objetos::padrao(&tipo)
}

/// Os triângulos de todas as malhas da cena, em mm (a cena lida de um GLB vem em metros).
fn triangulos(cena: &Cena, _nome: Option<&str>) -> Vec<[P3; 3]> {
    let e = cena.mm_por_unidade;
    cena.malhas
        .iter()
        .flat_map(|m| m.triangulos.iter())
        .map(|t| t.posicoes.map(|p| [p[0] * e, p[1] * e, p[2] * e]))
        .collect()
}

/// Interseção de um raio com um triângulo (Möller–Trumbore): a distância `t` ao longo do raio, se houver.
fn bate(origem: P3, dir: P3, tri: &[P3; 3]) -> Option<f64> {
    let sub = |a: P3, b: P3| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let cruz = |a: P3, b: P3| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let dot = |a: P3, b: P3| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let e1 = sub(tri[1], tri[0]);
    let e2 = sub(tri[2], tri[0]);
    let p = cruz(dir, e2);
    let det = dot(e1, p);
    if det.abs() < 1e-12 {
        return None;
    }
    let inv = 1.0 / det;
    let s = sub(origem, tri[0]);
    let u = dot(s, p) * inv;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = cruz(s, e1);
    let v = dot(dir, q) * inv;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = dot(e2, q) * inv;
    (t > 1e-9).then_some(t)
}

/// A altura (z) da primeira superfície que um raio vertical, de cima para baixo, acha em (x, y).
fn primeira_superficie_de_cima(cena: &Cena, x: f64, y: f64, alto: f64) -> Option<f64> {
    let origem = [x, y, alto];
    let dir = [0.0, 0.0, -1.0];
    let mut melhor: Option<f64> = None;
    for tri in triangulos(cena, None) {
        if let Some(t) = bate(origem, dir, &tri) {
            melhor = Some(melhor.map_or(t, |m: f64| m.min(t)));
        }
    }
    melhor.map(|t| alto - t)
}

#[test]
fn padrao_das_loucas_segue_a_tabela() {
    use TipoParametrico::*;
    let casos: Vec<(TipoParametrico, [f64; 3], [f64; 3])> = vec![
        (
            Bacia { com_caixa: true },
            [370.0, 650.0, 770.0],
            [400.0, 600.0, 0.0],
        ),
        (
            Bacia { com_caixa: false },
            [370.0, 530.0, 400.0],
            [400.0, 600.0, 0.0],
        ),
        (
            CubaDeBanheiro {
                forma: FormaDaCuba::ApoioRedonda,
            },
            [400.0, 400.0, 140.0],
            [0.0; 3],
        ),
        (
            CubaDeBanheiro {
                forma: FormaDaCuba::ApoioRetangular,
            },
            [500.0, 380.0, 130.0],
            [0.0; 3],
        ),
        (
            CubaDeBanheiro {
                forma: FormaDaCuba::Embutir,
            },
            [490.0, 360.0, 160.0],
            [0.0; 3],
        ),
        (
            Lavatorio { com_coluna: true },
            [550.0, 450.0, 830.0],
            [0.0; 3],
        ),
        (
            Lavatorio { com_coluna: false },
            [450.0, 350.0, 150.0],
            [0.0; 3],
        ),
        (
            PiaDeCozinha { duas_cubas: false },
            [560.0, 430.0, 180.0],
            [0.0; 3],
        ),
        (
            PiaDeCozinha { duas_cubas: true },
            [860.0, 430.0, 180.0],
            [0.0; 3],
        ),
        (
            Torneira {
                montagem: MontagemDaTorneira::BancadaBaixa,
            },
            [50.0, 150.0, 160.0],
            [0.0; 3],
        ),
        (
            Torneira {
                montagem: MontagemDaTorneira::BancadaAlta,
            },
            [50.0, 220.0, 320.0],
            [0.0; 3],
        ),
        (
            Torneira {
                montagem: MontagemDaTorneira::Parede,
            },
            [60.0, 220.0, 80.0],
            [0.0; 3],
        ),
        (
            Chuveiro { de_parede: true },
            [250.0, 400.0, 120.0],
            [0.0; 3],
        ),
        (
            Chuveiro { de_parede: false },
            [250.0, 250.0, 120.0],
            [0.0; 3],
        ),
        (
            BoxDeVidro { de_canto: false },
            [1200.0, 40.0, 1900.0],
            [0.0; 3],
        ),
        (
            BoxDeVidro { de_canto: true },
            [900.0, 900.0, 1900.0],
            [0.0; 3],
        ),
        (
            Banheira { de_embutir: true },
            [1500.0, 700.0, 450.0],
            [0.0; 3],
        ),
        (
            Banheira { de_embutir: false },
            [1700.0, 800.0, 580.0],
            [0.0; 3],
        ),
    ];
    for (tipo, medida, folga) in casos {
        let r = receita(tipo);
        assert_eq!(r.medida_mm, medida, "{tipo:?}");
        assert_eq!(r.folga_mm, folga, "{tipo:?}");
        assert!(r.e_valida(), "{tipo:?} deveria valer");
    }
}

#[test]
fn base_das_loucas_segue_a_tabela() {
    use TipoParametrico::*;
    assert_eq!(
        objetos::base_inicial_mm(&receita(Bacia { com_caixa: true })),
        0.0
    );
    assert_eq!(
        objetos::base_inicial_mm(&receita(CubaDeBanheiro {
            forma: FormaDaCuba::ApoioRetangular
        })),
        850.0
    );
    // Cuba de embutir: a borda (10 mm, no alto de 160) assenta no tampo a 850 mm: a base é 850 − 150.
    assert_eq!(
        objetos::base_inicial_mm(&receita(CubaDeBanheiro {
            forma: FormaDaCuba::Embutir
        })),
        700.0
    );
    assert_eq!(
        objetos::base_inicial_mm(&receita(Lavatorio { com_coluna: false })),
        700.0
    );
    assert_eq!(
        objetos::base_inicial_mm(&receita(Lavatorio { com_coluna: true })),
        0.0
    );
    // Pia: a borda (10 mm, no alto de 180) assenta no tampo a 900 mm: a base é 900 − 170.
    assert_eq!(
        objetos::base_inicial_mm(&receita(PiaDeCozinha { duas_cubas: true })),
        730.0
    );
    let bancada = |montagem| objetos::base_inicial_mm(&receita(Torneira { montagem }));
    assert_eq!(bancada(MontagemDaTorneira::BancadaBaixa), 850.0);
    assert_eq!(bancada(MontagemDaTorneira::BancadaAlta), 900.0);
    assert_eq!(bancada(MontagemDaTorneira::Parede), 1100.0);
    assert_eq!(
        objetos::base_inicial_mm(&receita(Chuveiro { de_parede: true })),
        2100.0
    );
    assert_eq!(
        objetos::base_inicial_mm(&receita(Banheira { de_embutir: true })),
        0.0
    );
}

#[test]
fn a_borda_da_pia_e_da_cuba_embutida_fica_no_tampo_ao_mudar_a_altura() {
    // O recuo é a altura menos a espessura da borda (10 mm): a borda assenta no tampo, a 900 mm.
    let pia = receita(TipoParametrico::PiaDeCozinha { duas_cubas: false });
    assert_eq!(objetos::recuo_do_tampo_mm(&pia), 170.0);
    let mais_alta = ObjetoParametrico {
        medida_mm: [560.0, 430.0, 220.0],
        ..pia
    };
    // A base inicial acompanha a altura: a borda continua a 900 mm (900 − 210 = 690).
    assert_eq!(objetos::base_inicial_mm(&mais_alta), 690.0);
    assert_eq!(objetos::recuo_do_tampo_mm(&mais_alta), 210.0);
    // A borda fica no tampo: o topo da peça passa 10 mm acima dele (base + altura = 900 + 10).
    assert_eq!(
        objetos::base_inicial_mm(&mais_alta) + mais_alta.medida_mm[2] - 900.0,
        10.0
    );
}

#[test]
fn rotulo_e_folga_das_loucas() {
    use TipoParametrico::*;
    for tipo in objetos::familias_de_loucas() {
        assert_eq!(objetos::rotulo_do_nicho(&tipo), "Espaço mínimo", "{tipo:?}");
    }
    // A bacia tem folga total de 400 mm na largura (200 de cada lado) e 600 mm à frente; a altura não
    // tem folga. O nicho é 370 + 400 = 770 de largura por 650 + 600 = 1.250 de profundidade (I1).
    let bacia = receita(Bacia { com_caixa: true });
    assert_eq!(objetos::nicho_mm(&bacia), [Some(770.0), Some(1250.0), None]);
}

#[test]
fn acabamentos_de_cada_tipo() {
    use AcabamentoDoObjeto::*;
    assert_eq!(
        objetos::acabamentos_do_tipo(&TipoParametrico::Bacia { com_caixa: true }),
        &[Branco, Preto]
    );
    assert_eq!(
        objetos::acabamentos_do_tipo(&TipoParametrico::Torneira {
            montagem: MontagemDaTorneira::Parede
        }),
        &[Cromado, Preto]
    );
    assert_eq!(
        objetos::acabamentos_do_tipo(&TipoParametrico::PiaDeCozinha { duas_cubas: true }),
        &[Inox]
    );
    // I6: o tanque é de inox, branco ou preto (o inox que o PR 6 oferecia volta à lista).
    assert_eq!(
        objetos::acabamentos_do_tipo(&TipoParametrico::Tanque { com_coluna: true }),
        &[Inox, Branco, Preto]
    );
    // Eletrodomésticos mantêm a lista de sempre.
    assert_eq!(
        objetos::acabamentos_do_tipo(&TipoParametrico::Forno),
        &[Inox, Branco, Preto]
    );
    assert_eq!(
        objetos::acabamento_padrao(&TipoParametrico::Chuveiro { de_parede: true }),
        Cromado
    );
    assert_eq!(
        objetos::acabamento_padrao(&TipoParametrico::Bacia { com_caixa: false }),
        Branco
    );
}

#[test]
fn cuba_redonda_e_banheira_sao_ocas_o_raio_de_cima_acha_o_fundo() {
    use importador::cena::Opcoes;
    // Uma cuba redonda de apoio: no centro, sem o ralo (que fica no fundo), um raio vertical de cima acha
    // a superfície do fundo (z = 20), não o topo do corpo.
    let cuba = receita(TipoParametrico::CubaDeBanheiro {
        forma: FormaDaCuba::ApoioRedonda,
    });
    let cena = objetos::gerar(&cuba).unwrap();
    let z = primeira_superficie_de_cima(&cena, 120.0, 0.0, 300.0).unwrap();
    assert!((z - 20.0).abs() < 0.01, "a cuba é oca: achou z = {z}");

    // A banheira de embutir: fora do ralo, o raio acha o fundo a 40 mm (a borda fica acima, sem tampar).
    let banheira = receita(TipoParametrico::Banheira { de_embutir: true });
    let cena = objetos::gerar(&banheira).unwrap();
    let z = primeira_superficie_de_cima(&cena, 0.0, -150.0, 600.0).unwrap();
    assert!((z - 40.0).abs() < 0.01, "a banheira é oca: achou z = {z}");

    // A malha lida de volta (o GLB) tem o mesmo resultado.
    let lida =
        importador::gltf::ler_glb(&objetos::gerar_glb(&cuba).unwrap(), &Opcoes::default()).unwrap();
    let z = primeira_superficie_de_cima(&lida, 120.0, 0.0, 300.0).unwrap();
    assert!((z - 20.0).abs() < 0.01, "o GLB lido também é oco: z = {z}");
}

#[test]
fn lavatorio_com_coluna_e_pia_sao_ocas() {
    // Lavatório com coluna: fora do ralo, o raio acha o fundo da bacia, 20 mm acima dos 680 mm do corte.
    let lavatorio = receita(TipoParametrico::Lavatorio { com_coluna: true });
    let cena = objetos::gerar(&lavatorio).unwrap();
    let z = primeira_superficie_de_cima(&cena, 150.0, 0.0, 1000.0).unwrap();
    assert!(
        (z - 700.0).abs() < 0.01,
        "lavatório: fundo em 700, achou {z}"
    );
    // Pia de uma cuba: fundo a 20 mm, no meio da cuba.
    let pia = receita(TipoParametrico::PiaDeCozinha { duas_cubas: false });
    let cena = objetos::gerar(&pia).unwrap();
    let z = primeira_superficie_de_cima(&cena, 150.0, 0.0, 400.0).unwrap();
    assert!((z - 20.0).abs() < 0.01, "pia: fundo em 20, achou {z}");
}

/// A cena lida de volta do GLB da receita (o que o app e a planta enxergam).
fn cena_lida(tipo: TipoParametrico) -> Cena {
    use importador::cena::Opcoes;
    importador::gltf::ler_glb(
        &objetos::gerar_glb(&receita(tipo)).unwrap(),
        &Opcoes::default(),
    )
    .unwrap()
}

/// O material da primeira malha chamada `nome` (todas as peças têm um só material).
fn material_da_peca<'a>(cena: &'a Cena, nome: &str) -> &'a importador::cena::Material {
    let malha = cena
        .malhas
        .iter()
        .find(|m| m.nome.as_deref() == Some(nome))
        .unwrap_or_else(|| panic!("falta a peça {nome}"));
    let indice = malha.triangulos[0].material.expect("a peça tem material");
    &cena.materiais[indice]
}

/// Luminância média da cor de um material (0 preto, 1 branco).
fn luz(m: &importador::cena::Material) -> f64 {
    (m.cor_base[0] + m.cor_base[1] + m.cor_base[2]) / 3.0
}

#[test]
fn vidro_do_box_deixa_passar_a_luz_e_o_do_forno_segue_escuro() {
    // B1: o vidro do box é claro (a cor decide, não o nome); o vidro escuro do forno não muda.
    let box_reto = cena_lida(TipoParametrico::BoxDeVidro { de_canto: false });
    let painel = material_da_peca(&box_reto, "Vidro da frente");
    assert!(painel.vidro, "o painel é vidro");
    assert!(
        luz(painel) > 0.5,
        "o vidro do box tem de ser claro, cor {:?}",
        painel.cor_base
    );
    let trilho = material_da_peca(&box_reto, "Trilho superior");
    assert!(!trilho.vidro, "o trilho é metal, não vidro");
    let forno = cena_lida(TipoParametrico::Forno);
    let vidro_forno = material_da_peca(&forno, "Vidro");
    assert!(vidro_forno.vidro);
    assert!(luz(vidro_forno) < 0.2, "o vidro do forno segue escuro");
}

#[test]
fn metais_saem_cromados_e_louca_fica_na_cor_da_louca() {
    use importador::cena::Opcoes;
    let torneira = ObjetoParametrico {
        acabamento: AcabamentoDoObjeto::Cromado,
        ..receita(TipoParametrico::Torneira {
            montagem: MontagemDaTorneira::BancadaAlta,
        })
    };
    let lido =
        importador::gltf::ler_glb(&objetos::gerar_glb(&torneira).unwrap(), &Opcoes::default())
            .unwrap();
    assert!(
        lido.materiais
            .iter()
            .any(|m| m.nome.as_deref() == Some("Acabamento cromado")),
        "a torneira cromada leva o acabamento cromado"
    );
    let bacia = objetos::padrao(&TipoParametrico::Bacia { com_caixa: true });
    let lida = importador::gltf::ler_glb(&objetos::gerar_glb(&bacia).unwrap(), &Opcoes::default())
        .unwrap();
    assert!(
        lida.materiais
            .iter()
            .any(|m| m.nome.as_deref() == Some("Acabamento branco")),
        "a bacia branca leva o acabamento branco"
    );
}

#[test]
fn todas_as_loucas_tem_nome_e_grupo() {
    for tipo in objetos::familias_de_loucas() {
        let r = objetos::padrao(&tipo);
        assert!(!objetos::nome(&r).is_empty(), "{tipo:?}");
        assert_eq!(objetos::grupo(&tipo), objetos::Grupo::Loucas, "{tipo:?}");
    }
    let total = objetos::familias_de_loucas().len();
    assert_eq!(total, 9, "tanque e oito louças e metais");
}

/// Os triângulos de todas as malhas chamadas `nome`, em mm.
fn pecas(cena: &Cena, nome: &str) -> Vec<[P3; 3]> {
    let e = cena.mm_por_unidade;
    cena.malhas
        .iter()
        .filter(|m| m.nome.as_deref() == Some(nome))
        .flat_map(|m| m.triangulos.iter())
        .map(|t| t.posicoes.map(|p| [p[0] * e, p[1] * e, p[2] * e]))
        .collect()
}

/// Os triângulos de todas as peças de vidro (material com `vidro`), em mm.
fn triangulos_de_vidro(cena: &Cena) -> Vec<[P3; 3]> {
    let e = cena.mm_por_unidade;
    cena.malhas
        .iter()
        .flat_map(|m| m.triangulos.iter())
        .filter(|t| t.material.is_some_and(|i| cena.materiais[i].vidro))
        .map(|t| t.posicoes.map(|p| [p[0] * e, p[1] * e, p[2] * e]))
        .collect()
}

/// O intervalo (mín, máx) de X, Y e Z de um conjunto de triângulos.
fn caixa_de(tris: &[[P3; 3]]) -> [(f64, f64); 3] {
    let mut c = [(f64::INFINITY, f64::NEG_INFINITY); 3];
    for t in tris {
        for p in t {
            for k in 0..3 {
                c[k].0 = c[k].0.min(p[k]);
                c[k].1 = c[k].1.max(p[k]);
            }
        }
    }
    c
}

/// O maior |X| dos vértices com Z entre `z0` e `z1`.
fn maior_x_entre(tris: &[[P3; 3]], z0: f64, z1: f64) -> f64 {
    tris.iter()
        .flat_map(|t| t.iter())
        .filter(|p| p[2] >= z0 && p[2] <= z1)
        .map(|p| p[0].abs())
        .fold(0.0, f64::max)
}

#[test]
fn bacia_com_caixa_tem_corpo_traseiro_do_piso_a_caixa() {
    // I2: a caixa acoplada apoia num corpo que desce até o piso e encosta na parede. O corpo tem a largura
    // do vaso (no alto, quase a da caixa), e a caixa encosta nele por uma face (contato real, não caixa
    // envolvente).
    let cena = cena_lida(TipoParametrico::Bacia { com_caixa: true });
    let hp = 325.0; // profundidade 650 / 2
    let corpo = caixa_de(&pecas(&cena, "Corpo traseiro da bacia"));
    let caixa = caixa_de(&pecas(&cena, "Caixa acoplada"));
    assert!(
        corpo[2].0.abs() < 0.01,
        "o corpo chega ao piso: {:?}",
        corpo[2]
    );
    assert!(
        (corpo[1].1 - hp).abs() < 0.01,
        "o corpo encosta na parede: {:?}",
        corpo[1]
    );
    assert!(
        corpo[0].1 <= caixa[0].1 + 0.01,
        "o corpo não passa da largura da caixa: corpo {:?}, caixa {:?}",
        corpo[0],
        caixa[0]
    );
    assert!(
        (caixa[2].0 - corpo[2].1).abs() < 0.01,
        "a caixa assenta no topo do corpo: caixa {:?}, corpo {:?}",
        caixa[2],
        corpo[2]
    );
}

#[test]
fn bacia_convencional_tambem_tem_o_corpo_traseiro_no_piso() {
    let cena = cena_lida(TipoParametrico::Bacia { com_caixa: false });
    let corpo = caixa_de(&pecas(&cena, "Corpo traseiro da bacia"));
    assert!(corpo[2].0.abs() < 0.01, "o corpo chega ao piso");
    assert!((corpo[1].1 - 265.0).abs() < 0.01, "encosta na parede (265)");
}

#[test]
fn bacia_afina_para_o_pe() {
    // A parede da bacia é mais estreita perto do piso do que na altura do assento.
    for com_caixa in [true, false] {
        let cena = cena_lida(TipoParametrico::Bacia { com_caixa });
        let parede = pecas(&cena, "Parede da bacia");
        let altura_do_assento = caixa_de(&pecas(&cena, "Assento"))[2].0;
        let no_pe = maior_x_entre(&parede, 0.0, 100.0);
        let no_alto = maior_x_entre(&parede, altura_do_assento - 40.0, altura_do_assento);
        assert!(
            no_pe + 20.0 < no_alto,
            "com_caixa={com_caixa}: no pé {no_pe}, no alto {no_alto}"
        );
    }
}

#[test]
fn tampa_nao_entra_na_caixa_acoplada() {
    // A tampa e a caixa não se cruzam: a caixa começa atrás da borda de trás da tampa.
    let cena = cena_lida(TipoParametrico::Bacia { com_caixa: true });
    let tampa = caixa_de(&pecas(&cena, "Tampa"));
    let caixa = caixa_de(&pecas(&cena, "Caixa acoplada"));
    assert!(
        caixa[1].0 >= tampa[1].1 - 0.01,
        "a caixa começa em {} e a tampa vai até {}",
        caixa[1].0,
        tampa[1].1
    );
}

/// Todos os triângulos da cena, em mm (de qualquer peça).
fn todos_os_triangulos_mm(cena: &Cena) -> Vec<[P3; 3]> {
    triangulos(cena, None)
}

#[test]
fn box_de_canto_e_um_l_de_vidro_com_o_fundo_e_a_direita_abertos() {
    // I3 (segunda rodada): vidro na frente inteira (fixo e porta) e à esquerda. Não há parede opaca:
    // o fundo e a direita ficam abertos, e só os perfis de encosto chegam às paredes da casa.
    let r = receita(TipoParametrico::BoxDeVidro { de_canto: true });
    let [l, p, a] = r.medida_mm;
    let (hl, hp) = (l / 2.0, p / 2.0);
    let cena = cena_lida(TipoParametrico::BoxDeVidro { de_canto: true });
    assert!(
        cena.malhas
            .iter()
            .all(|m| m.nome.as_deref() != Some("Parede do box")),
        "o box de canto não tem painel opaco"
    );
    // A caixa envolvente é exata: o encosto na parede do fundo e da direita chega aos limites.
    let envelope = caixa_de(&todos_os_triangulos_mm(&cena));
    assert!(
        (envelope[0].0 + hl).abs() < 0.01
            && (envelope[0].1 - hl).abs() < 0.01
            && (envelope[1].0 + hp).abs() < 0.01
            && (envelope[1].1 - hp).abs() < 0.01
            && envelope[2].0.abs() < 0.01
            && (envelope[2].1 - a).abs() < 0.01,
        "a caixa do box tem de ser a medida: {envelope:?}"
    );
    // Nenhum triângulo no plano do fundo (y = hp) nem no da direita (x = hl) além dos perfis (8 mm).
    for t in todos_os_triangulos_mm(&cena) {
        let no_fundo = t.iter().all(|q| (q[1] - hp).abs() < 0.01);
        let na_direita = t.iter().all(|q| (q[0] - hl).abs() < 0.01);
        if no_fundo {
            let larg = caixa_de(&[t]);
            assert!(larg[0].1 - larg[0].0 <= 8.01, "painel no fundo: {larg:?}");
        }
        if na_direita {
            let larg = caixa_de(&[t]);
            assert!(larg[1].1 - larg[1].0 <= 8.01, "painel na direita: {larg:?}");
        }
    }
    let vidro = triangulos_de_vidro(&cena);
    let frente: Vec<[P3; 3]> = vidro
        .iter()
        .filter(|t| t.iter().all(|q| q[1] <= -hp + 8.01))
        .copied()
        .collect();
    let frente = caixa_de(&frente);
    assert!(
        frente[0].0 <= -hl + 8.01 && frente[0].1 >= hl - 8.01 - 0.01,
        "a frente vai de um lado a outro: {frente:?}"
    );
    let esquerda: Vec<[P3; 3]> = vidro
        .iter()
        .filter(|t| t.iter().all(|q| q[0] <= -hl + 8.01))
        .copied()
        .collect();
    let esquerda = caixa_de(&esquerda);
    assert!(
        esquerda[1].0 <= -hp + 8.01 && esquerda[1].1 >= hp - 8.01 - 0.01,
        "o vidro da esquerda vai de frente a fundo: {esquerda:?}"
    );
    // Símbolo: duas linhas em L (o vidro e o trilho), nenhum retângulo.
    let tr = simbolo(TipoParametrico::BoxDeVidro { de_canto: true });
    let em_l = tr.iter().filter(|t| matches!(t, objetos::Traco::Polilinha { pontos, fechada: false, .. } if pontos.len() == 3)).count();
    assert_eq!(em_l, 2, "o símbolo do box de canto são duas linhas em L");
}

/// Os traços da planta da receita.
fn simbolo(tipo: TipoParametrico) -> Vec<objetos::Traco> {
    objetos::simbolo_planta(&receita(tipo))
}

#[test]
fn contorno_das_loucas_e_a_forma_real_nao_o_retangulo_do_envelope() {
    // I7: o símbolo de bacia, cuba redonda, torneira, chuveiro de teto e box de canto não desenha o
    // retângulo L × P (um traço de quatro pontos); a forma é a da peça.
    use objetos::Traco;
    let tipos = [
        TipoParametrico::Bacia { com_caixa: true },
        TipoParametrico::Bacia { com_caixa: false },
        TipoParametrico::CubaDeBanheiro {
            forma: FormaDaCuba::ApoioRedonda,
        },
        TipoParametrico::Torneira {
            montagem: MontagemDaTorneira::BancadaBaixa,
        },
        TipoParametrico::Chuveiro { de_parede: false },
        TipoParametrico::BoxDeVidro { de_canto: true },
    ];
    for tipo in tipos {
        let [l, p, _] = receita(tipo).medida_mm;
        let quadrado = simbolo(tipo).iter().any(|t| match t {
            Traco::Polilinha {
                pontos,
                fechada: true,
                ..
            } => pontos.len() == 4 && caixa_2d(pontos) == [-l / 2.0, l / 2.0, -p / 2.0, p / 2.0],
            _ => false,
        });
        assert!(!quadrado, "{tipo:?} desenha o retângulo L × P");
    }
}

/// O retângulo envolvente de pontos 2D: [x mín, x máx, y mín, y máx].
fn caixa_2d(pontos: &[[f64; 2]]) -> [f64; 4] {
    let mut c = [
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
    ];
    for p in pontos {
        c[0] = c[0].min(p[0]);
        c[1] = c[1].max(p[0]);
        c[2] = c[2].min(p[1]);
        c[3] = c[3].max(p[1]);
    }
    c.map(|v| (v * 1000.0).round() / 1000.0)
}

#[test]
fn banheira_no_simbolo_tem_o_contorno_interno_e_o_raio_do_3d() {
    // M4: o contorno interno fica na parede do 3D (borda de 15 mm mais 40 de parede, no embutido) e o
    // raio interno é 150 − folga − 40 (95 no embutido, 110 na solta). O ralo tem 18 de raio, como no 3D.
    use objetos::{ClasseDoTraco, Traco};
    for (de_embutir, recuo, raio) in [(true, 55.0, 95.0), (false, 40.0, 110.0)] {
        let tr = simbolo(TipoParametrico::Banheira { de_embutir });
        let hl = receita(TipoParametrico::Banheira { de_embutir }).medida_mm[0] / 2.0;
        // O contorno externo (Contorno) é o de 3D; o que o recuo mede é o contorno interno (Detalhe).
        let max_x = tr
            .iter()
            .filter_map(|t| match t {
                Traco::Polilinha {
                    pontos,
                    classe: ClasseDoTraco::Detalhe,
                    ..
                } => pontos.iter().map(|p| p[0]).reduce(f64::max),
                _ => None,
            })
            .fold(f64::NEG_INFINITY, f64::max);
        assert!(
            (max_x - (hl - recuo)).abs() < 0.01,
            "embutido={de_embutir}: contorno em {max_x}"
        );
        let arco_certo = tr
            .iter()
            .any(|t| matches!(t, Traco::Arco { raio: r, .. } if (r - raio).abs() < 0.01));
        assert!(
            arco_certo,
            "embutido={de_embutir}: falta o arco de raio {raio}"
        );
        let ralo = tr
            .iter()
            .any(|t| matches!(t, Traco::Circulo { raio: r, .. } if (r - 18.0).abs() < 0.01));
        assert!(ralo, "o ralo do símbolo tem 18 de raio, como no 3D");
    }
}

#[test]
fn lavatorio_com_coluna_nao_desenha_a_coluna_na_planta() {
    // M5: a coluna fica embaixo da cuba e não aparece de cima: sem círculo de coluna no símbolo.
    use objetos::Traco;
    let tr = simbolo(TipoParametrico::Lavatorio { com_coluna: true });
    assert!(
        !tr.iter()
            .any(|t| matches!(t, Traco::Circulo { raio, .. } if (raio - 60.0).abs() < 0.01)),
        "a coluna de 60 parece um segundo ralo"
    );
}

#[test]
fn lavatorio_e_cuba_retangular_tem_cantos_arredondados() {
    // M1: o canto de 3 mm, por dentro da caixa, não tem peça: o canto é arredondado.
    for tipo in [
        TipoParametrico::Lavatorio { com_coluna: false },
        TipoParametrico::CubaDeBanheiro {
            forma: FormaDaCuba::ApoioRetangular,
        },
    ] {
        let r = receita(tipo);
        let [l, p, a] = r.medida_mm;
        let cena = objetos::gerar(&r).unwrap();
        let z = primeira_superficie_de_cima(&cena, l / 2.0 - 3.0, p / 2.0 - 3.0, a + 100.0);
        assert!(z.is_none(), "{tipo:?}: o canto é reto (achou {z:?})");
    }
}

#[test]
fn ralo_da_cuba_fica_rente_e_as_curvas_tem_96_lados() {
    // M3: o ralo sai no máximo 1 mm do fundo (fundo a 20 mm). M2: a borda redonda tem 96 lados (192 vértices
    // contando as duas faces de cada ponto da borda, interna e externa).
    let cena = cena_lida(TipoParametrico::CubaDeBanheiro {
        forma: FormaDaCuba::ApoioRedonda,
    });
    let topo_do_ralo = caixa_de(&pecas(&cena, "Ralo"))[2].1;
    assert!(
        topo_do_ralo <= 21.01,
        "o ralo sai {topo_do_ralo} do piso da cuba"
    );
    let mut pontos: Vec<(i64, i64)> = pecas(&cena, "Parede da cuba")
        .iter()
        .flat_map(|t| t.iter())
        .filter(|p| (p[2] - 140.0).abs() < 0.01)
        .map(|p| {
            (
                (p[0] * 1000.0).round() as i64,
                (p[1] * 1000.0).round() as i64,
            )
        })
        .collect();
    pontos.sort();
    pontos.dedup();
    assert!(
        pontos.len() >= 180,
        "a borda da cuba tem {} pontos no alto",
        pontos.len()
    );
}

#[test]
fn bacia_e_uma_superficie_continua_de_seis_aneis_ou_mais() {
    // I2 (segunda rodada): a parede da bacia é um corpo só, com pelo menos 6 alturas de anel e 48 lados
    // ou mais por anel (o topo tem 96 pontos por borda), e não três degraus.
    for com_caixa in [true, false] {
        let cena = cena_lida(TipoParametrico::Bacia { com_caixa });
        let parede = pecas(&cena, "Parede da bacia");
        let mut alturas: Vec<i64> = parede
            .iter()
            .flat_map(|t| t.iter())
            .map(|p| (p[2] * 1000.0).round() as i64)
            .collect();
        alturas.sort();
        alturas.dedup();
        assert!(
            alturas.len() >= 6,
            "com_caixa={com_caixa}: {} alturas de anel",
            alturas.len()
        );
        let topo = *alturas.last().unwrap();
        let mut no_topo: Vec<(i64, i64)> = parede
            .iter()
            .flat_map(|t| t.iter())
            .filter(|p| (p[2] * 1000.0).round() as i64 == topo)
            .map(|p| {
                (
                    (p[0] * 1000.0).round() as i64,
                    (p[1] * 1000.0).round() as i64,
                )
            })
            .collect();
        no_topo.sort();
        no_topo.dedup();
        assert!(
            no_topo.len() >= 96,
            "com_caixa={com_caixa}: {} pontos no alto (96 de cada borda)",
            no_topo.len()
        );
    }
}

/// A distância (mm) de um ponto ao triângulo mais próximo dele (o ponto do triângulo mais perto de `p`,
/// por regiões: vértice, aresta ou face).
fn distancia_ao_triangulo(p: P3, t: &[P3; 3]) -> f64 {
    let sub = |u: P3, v: P3| [u[0] - v[0], u[1] - v[1], u[2] - v[2]];
    let dot = |u: P3, v: P3| u[0] * v[0] + u[1] * v[1] + u[2] * v[2];
    let mais = |u: P3, v: P3, k: f64| [u[0] + k * v[0], u[1] + k * v[1], u[2] + k * v[2]];
    let (a, b, c) = (t[0], t[1], t[2]);
    let ab = sub(b, a);
    let ac = sub(c, a);
    let ap = sub(p, a);
    let d1 = dot(ab, ap);
    let d2 = dot(ac, ap);
    let perto = if d1 <= 0.0 && d2 <= 0.0 {
        a
    } else {
        let bp = sub(p, b);
        let d3 = dot(ab, bp);
        let d4 = dot(ac, bp);
        let cp = sub(p, c);
        let d5 = dot(ab, cp);
        let d6 = dot(ac, cp);
        let vc = d1 * d4 - d3 * d2;
        let vb = d5 * d2 - d1 * d6;
        let va = d3 * d6 - d5 * d4;
        if d3 >= 0.0 && d4 <= d3 {
            b
        } else if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
            mais(a, ab, d1 / (d1 - d3))
        } else if d6 >= 0.0 && d5 <= d6 {
            c
        } else if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
            mais(a, ac, d2 / (d2 - d6))
        } else if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
            mais(b, sub(c, b), (d4 - d3) / ((d4 - d3) + (d5 - d6)))
        } else {
            let denom = 1.0 / (va + vb + vc);
            mais(mais(a, ab, vb * denom), ac, vc * denom)
        }
    };
    dot(sub(p, perto), sub(p, perto)).sqrt()
}

/// Uma cena de uma receita (sem passar pelo tipo, para medidas diferentes das padrão).
fn cena_da_receita(r: &ObjetoParametrico) -> Cena {
    use importador::cena::Opcoes;
    importador::gltf::ler_glb(&objetos::gerar_glb(r).unwrap(), &Opcoes::default()).unwrap()
}

#[test]
fn corpo_traseiro_encosta_no_vaso_fora_do_eixo_em_todas_as_medidas() {
    // III (terceira rodada): o corpo traseiro é uma planta em D, e o vaso se encosta nele por toda a frente,
    // não só na linha do meio. Mede-se a distância real entre superfícies (ao triângulo mais próximo do
    // corpo), não a caixa envolvente: nos pontos do contorno do vaso a 30%, 50% e 70% da meia largura, em
    // cada anel da parede até o topo do corpo, nas medidas mínima, típica e máxima de cada eixo.
    // Limite: 0,5 mm (a folga real é de 0,2 mm, que é a da face recuada do corpo).
    const TOLERANCIA_MM: f64 = 0.5;
    for com_caixa in [true, false] {
        let tipo = TipoParametrico::Bacia { com_caixa };
        let limites = objetos::limites(&tipo);
        let tipica = receita(tipo).medida_mm;
        let nivel = |k: usize, i: usize| match i {
            0 => limites[k][0],
            1 => tipica[k],
            _ => limites[k][1],
        };
        for i in 0..27usize {
            let medida = [
                nivel(0, i % 3),
                nivel(1, (i / 3) % 3),
                nivel(2, (i / 9) % 3),
            ];
            let mut r = receita(tipo);
            r.medida_mm = medida;
            let cena = cena_da_receita(&r);
            let corpo = pecas(&cena, "Corpo traseiro da bacia");
            let parede = pecas(&cena, "Parede da bacia");
            let topo_do_corpo = corpo
                .iter()
                .flat_map(|t| t.iter())
                .map(|p| p[2])
                .fold(f64::NEG_INFINITY, f64::max);
            let mut alturas: Vec<i64> = parede
                .iter()
                .flat_map(|t| t.iter())
                .map(|p| (p[2] * 100.0).round() as i64)
                .filter(|z| (*z as f64) / 100.0 <= topo_do_corpo + 0.01)
                .collect();
            alturas.sort();
            alturas.dedup();
            // Até o topo do corpo há pelo menos 4 anéis da parede (o 1,0 da parede fica acima dele).
            assert!(
                alturas.len() >= 4,
                "{tipo:?} {medida:?}: {} anéis",
                alturas.len()
            );
            for z100 in alturas {
                let z = z100 as f64 / 100.0;
                let anel: Vec<P3> = parede
                    .iter()
                    .flat_map(|t| t.iter())
                    .filter(|p| (p[2] - z).abs() < 0.01)
                    .copied()
                    .collect();
                let x_max = anel.iter().map(|p| p[0].abs()).fold(0.0, f64::max);
                let y0 = anel.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min);
                let y1 = anel.iter().map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max);
                let (cy, ry) = ((y0 + y1) / 2.0, (y1 - y0) / 2.0);
                for f in [0.3, 0.5, 0.7] {
                    for sinal in [-1.0, 1.0] {
                        // O ponto do contorno do vaso, na frente (−y), a `f` da meia largura.
                        let p = [sinal * f * x_max, cy - ry * (1.0 - f * f).sqrt(), z];
                        let d = corpo
                            .iter()
                            .map(|t| distancia_ao_triangulo(p, t))
                            .fold(f64::INFINITY, f64::min);
                        assert!(
                            d <= TOLERANCIA_MM,
                            "{tipo:?} {medida:?}: ponto {p:?} do vaso a {d:.2} mm do corpo"
                        );
                    }
                }
            }
            // A convencional sobe até a borda, na altura dela; a acoplada, até a caixa.
            let topo = corpo
                .iter()
                .flat_map(|t| t.iter())
                .map(|p| p[2])
                .fold(f64::NEG_INFINITY, f64::max);
            // Acoplada: a caixa cobre 48% da altura, e o corpo sobe até 20 mm abaixo dela; convencional: até a borda.
            let esperado = if com_caixa {
                0.52 * medida[2] - 20.0
            } else {
                medida[2] - 30.0
            };
            assert!(
                (topo - esperado).abs() <= 1.01,
                "{tipo:?} {medida:?}: topo do corpo {topo}, esperado {esperado}"
            );
        }
    }
}

#[test]
fn cuba_de_embutir_e_pia_tem_cantos_internos_arredondados() {
    // Como a banheira: no canto de dentro da cuba não há fundo nem parede quadrados. Um ponto
    // 2 mm fora do arco interno (raio 30 mm) acha a parede, não o fundo (z = 20).
    for tipo in [
        TipoParametrico::CubaDeBanheiro {
            forma: FormaDaCuba::Embutir,
        },
        TipoParametrico::PiaDeCozinha { duas_cubas: false },
    ] {
        let r = receita(tipo);
        let [l, p, a] = r.medida_mm;
        let cena = objetos::gerar(&r).unwrap();
        let z = primeira_superficie_de_cima(&cena, l / 2.0 - 32.0, p / 2.0 - 32.0, a + 100.0)
            .expect("o canto da cuba tem superfície");
        assert!(
            (z - (a - 8.0)).abs() < 0.01,
            "{tipo:?}: o canto interno é arredondado, a parede aparece em {} e não o fundo",
            a - z
        );
    }
}

#[test]
fn tanque_com_coluna_afina_para_o_piso_e_tem_cantos_arredondados() {
    // Coluna: mais estreita no piso (80 mm de meia largura) do que no topo (110). Cuba: o canto de dentro
    // é arredondado, como nas outras cubas, e a parede some de 40 mm.
    let r = receita(TipoParametrico::Tanque { com_coluna: true });
    let [l, p, a] = r.medida_mm;
    let base = a - (0.36 * a).min(300.0);
    let cena = cena_lida(TipoParametrico::Tanque { com_coluna: true });
    let coluna = pecas(&cena, "Coluna");
    let no_piso = maior_x_entre(&coluna, 0.0, 1.0);
    let no_alto = maior_x_entre(&coluna, base - 1.0, base + 0.5);
    assert!(
        no_piso + 20.0 <= no_alto,
        "a coluna afina para baixo: no piso {no_piso}, no alto {no_alto}"
    );
    let cena_do_tanque = objetos::gerar(&r).unwrap();
    let z = primeira_superficie_de_cima(&cena_do_tanque, l / 2.0 - 42.0, p / 2.0 - 42.0, a + 100.0)
        .expect("o canto da cuba tem superfície");
    assert!(
        (z - a).abs() < 0.01,
        "o canto interno do tanque é arredondado: a parede aparece em {z}, não o fundo"
    );
}
