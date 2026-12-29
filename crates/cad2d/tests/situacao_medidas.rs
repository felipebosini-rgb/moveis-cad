//! Planta de situação: medidas do prédio pelas faces externas das paredes (contrato A3).
//!
//! Cada face de parede externa vai até o canto que a junção define, e esse canto depende da
//! espessura da parede vizinha. A face não se estica pela meia espessura da própria parede: com a
//! parede sul de 250 e as outras de 150, a largura sai 4150 (de -75 a 4075), e não 4250.
//!
//! Os eixos dos retângulos são (0,0)-(4000,0)-(4000,3000)-(0,3000), com o lado de referência
//! `Centro` salvo onde o teste disser outro. Cada conta feita à mão está no comentário do teste.

use cad2d::vistas::{CAMADA_REF_TERRENO, CodigoDeAviso, ParametrosVista, Vista, gerar_situacao};
use modelo::{
    Ambiente, COR_POR_CAMADA, Camada, Desenho2D, Documento2D, DonoDesenho, ESPESSURA_POR_CAMADA,
    Entidade2D, Fase, Forma2D, Id, LadoReferencia, Nivel, Parede, Polilinha, PontoPlanta, Projeto,
    Propriedades, TipoCota,
};

type P = (f64, f64);

/// Tolerância de comparação, em mm.
fn perto_de(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.5
}

/// Uma parede de `a` a `b`, com a espessura e o lado de referência pedidos, sem nível próprio.
fn parede(ambiente: Id<Ambiente>, a: P, b: P, espessura: f64, lado: LadoReferencia) -> Parede {
    Parede {
        ambiente,
        nivel: None,
        inicio: PontoPlanta::novo(a.0, a.1),
        fim: PontoPlanta::novo(b.0, b.1),
        espessura,
        altura: 3000.0,
        lado_referencia: lado,
        material_face_esquerda: None,
        material_face_direita: None,
        fase: Fase::Existente,
        etiquetas: vec![],
    }
}

/// As quatro paredes de um retângulo de `largura` por `profundidade`, com um canto em (0,0).
/// `espessuras` vai na ordem sul, leste, norte, oeste.
fn caixa(
    ambiente: Id<Ambiente>,
    largura: f64,
    profundidade: f64,
    espessuras: [f64; 4],
    lado: LadoReferencia,
) -> Vec<Parede> {
    let cantos = [
        (0.0, 0.0),
        (largura, 0.0),
        (largura, profundidade),
        (0.0, profundidade),
    ];
    (0..4)
        .map(|i| {
            parede(
                ambiente,
                cantos[i],
                cantos[(i + 1) % 4],
                espessuras[i],
                lado,
            )
        })
        .collect()
}

/// O terreno: um polígono fechado na camada `AX-REF-TERRENO`.
fn desenho_do_terreno(pontos: &[P]) -> Desenho2D {
    let mut pl = Polilinha {
        fechada: true,
        ..Polilinha::default()
    };
    for &(x, y) in pontos {
        pl.acrescentar(x, y, 0.0);
    }
    let mut doc = Documento2D::novo();
    doc.unidade = 4;
    doc.camadas.push(Camada::nova(CAMADA_REF_TERRENO));
    doc.modelo.push(Entidade2D {
        id: modelo::Id::novo(),
        comuns: Propriedades {
            camada: CAMADA_REF_TERRENO.into(),
            cor: COR_POR_CAMADA,
            espessura: ESPESSURA_POR_CAMADA,
            ..Propriedades::default()
        },
        forma: Forma2D::Polilinha(pl),
    });
    Desenho2D {
        nome: "Terreno".into(),
        dono: DonoDesenho::Projeto,
        documento: doc,
        origem: modelo::OrigemDesenho::Livre,
    }
}

/// Um projeto com um ambiente por entrada de `ambientes` (o índice do nível dele em `niveis`, ou
/// `None` para ambiente sem nível), as paredes que `montar` devolve e, se houver, o terreno.
fn projeto_com(
    niveis: &[f64],
    ambientes: &[Option<usize>],
    terreno: Option<&[P]>,
    montar: impl FnOnce(&[Id<Ambiente>]) -> Vec<Parede>,
) -> Projeto {
    let mut projeto = Projeto::novo("Situação A3");
    projeto
        .transacao("prédio e terreno", |tx| {
            let ids_niveis: Vec<Id<Nivel>> = niveis
                .iter()
                .enumerate()
                .map(|(i, &elevacao)| {
                    tx.inserir(Nivel {
                        nome: format!("Nível {}", i + 1),
                        elevacao,
                        pe_direito: 3000.0,
                        ordem: i as u32,
                        etiquetas: vec![],
                    })
                })
                .collect();
            let ids_ambientes: Vec<Id<Ambiente>> = ambientes
                .iter()
                .enumerate()
                .map(|(i, nivel)| {
                    tx.inserir(Ambiente {
                        nome: format!("Ambiente {}", i + 1),
                        pe_direito: 3000.0,
                        ordem: i as u32,
                        nivel: nivel.map(|k| ids_niveis[k]),
                        etiquetas: vec![],
                        codigo: i as u32 + 1,
                    })
                })
                .collect();
            for p in montar(&ids_ambientes) {
                tx.inserir(p);
            }
            if let Some(pontos) = terreno {
                tx.inserir(desenho_do_terreno(pontos));
            }
            Ok(())
        })
        .expect("projeto de teste válido");
    projeto
}

/// A planta de situação com as cotas ligadas (são elas que dão as medidas do prédio).
fn situacao(projeto: &Projeto) -> Vista {
    gerar_situacao(
        projeto,
        &ParametrosVista {
            cotas: true,
            ..ParametrosVista::default()
        },
    )
}

/// As cotas da vista: (ponta, ponta, tipo).
fn cotas(vista: &Vista) -> Vec<(P, P, TipoCota)> {
    vista
        .documento
        .modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Cota(c) => Some((
                (c.ponto13.x, c.ponto13.y),
                (c.ponto14.x, c.ponto14.y),
                c.tipo,
            )),
            _ => None,
        })
        .collect()
}

/// Os limites (x mínimo, x máximo, y mínimo, y máximo) do prédio, pelas pontas das cotas lineares
/// (as da largura e da profundidade; as dos recuos e dos lados do terreno são alinhadas).
fn limites_do_predio(vista: &Vista) -> (f64, f64, f64, f64) {
    let (mut x0, mut x1) = (f64::INFINITY, f64::NEG_INFINITY);
    let (mut y0, mut y1) = (f64::INFINITY, f64::NEG_INFINITY);
    for (a, b, tipo) in cotas(vista) {
        if tipo != TipoCota::Linear {
            continue;
        }
        x0 = x0.min(a.0).min(b.0);
        x1 = x1.max(a.0).max(b.0);
        y0 = y0.min(a.1).min(b.1);
        y1 = y1.max(a.1).max(b.1);
    }
    (x0, x1, y0, y1)
}

/// Confere os limites do prédio: x de `ex0` a `ex1` e y de `ey0` a `ey1`, em mm.
fn afirma_limites(vista: &Vista, esperado: (f64, f64, f64, f64)) {
    let (x0, x1, y0, y1) = limites_do_predio(vista);
    let (ex0, ex1, ey0, ey1) = esperado;
    assert!(
        perto_de(x0, ex0) && perto_de(x1, ex1) && perto_de(y0, ey0) && perto_de(y1, ey1),
        "limites do prédio: x de {x0} a {x1} (largura {}), y de {y0} a {y1} (profundidade {}); \
         esperado x de {ex0} a {ex1} (largura {}), y de {ey0} a {ey1} (profundidade {})",
        x1 - x0,
        y1 - y0,
        ex1 - ex0,
        ey1 - ey0,
    );
}

/// Há uma cota alinhada de recuo com as pontas em `de` e `ate` (na coordenada `eixo`: 0 = x,
/// 1 = y), em qualquer ordem.
fn recuo_cotado(cs: &[(P, P, TipoCota)], eixo: usize, de: f64, ate: f64) -> bool {
    let coord = |p: P| if eixo == 0 { p.0 } else { p.1 };
    cs.iter().any(|(a, b, tipo)| {
        let (ca, cb) = (coord(*a), coord(*b));
        *tipo == TipoCota::Alinhada
            && ((perto_de(ca, de) && perto_de(cb, ate)) || (perto_de(ca, ate) && perto_de(cb, de)))
    })
}

#[test]
fn sul_de_250_as_outras_de_150_saem_4150_por_3200() {
    // Largura: a face oeste (x = -75) até a leste (x = 4000 + 75) = 4150, de -75 a 4075.
    // Profundidade: a face sul (y = -125) até a norte (y = 3000 + 75) = 3200, de -125 a 3075.
    let projeto = projeto_com(&[], &[None], None, |a| {
        caixa(
            a[0],
            4000.0,
            3000.0,
            [250.0, 150.0, 150.0, 150.0],
            LadoReferencia::Centro,
        )
    });
    let vista = situacao(&projeto);
    afirma_limites(&vista, (-75.0, 4075.0, -125.0, 3075.0));
    assert_eq!(
        vista.paredes, 4,
        "a vista conta todas as paredes do projeto"
    );
}

#[test]
fn todas_de_150_saem_4150_por_3150_como_antes() {
    // Largura: -75 a 4075 = 4150. Profundidade: -75 a 3075 = 3150.
    let projeto = projeto_com(&[], &[None], None, |a| {
        caixa(a[0], 4000.0, 3000.0, [150.0; 4], LadoReferencia::Centro)
    });
    afirma_limites(&situacao(&projeto), (-75.0, 4075.0, -75.0, 3075.0));
}

#[test]
fn parede_sozinha_de_2000_sai_com_2000() {
    // Ponta solta não se estica: a parede vai de x = 0 a x = 2000. Espessura 150 em y: -75 a 75.
    let projeto = projeto_com(&[], &[None], None, |a| {
        vec![parede(
            a[0],
            (0.0, 0.0),
            (2000.0, 0.0),
            150.0,
            LadoReferencia::Centro,
        )]
    });
    afirma_limites(&situacao(&projeto), (0.0, 2000.0, -75.0, 75.0));
}

#[test]
fn lado_esquerdo_nas_quatro_paredes() {
    // Esquerdo: f vai de -e a 0 ao longo da normal à esquerda. Com a espessura 150 e os eixos do
    // retângulo (sentido anti-horário), cada parede fica para fora do eixo: a sul vai de y = -150
    // a 0, a leste de x = 4000 a 4150, a norte de y = 3000 a 3150, a oeste de x = -150 a 0.
    // Largura: -150 a 4150 = 4300. Profundidade: -150 a 3150 = 3300.
    let projeto = projeto_com(&[], &[None], None, |a| {
        caixa(a[0], 4000.0, 3000.0, [150.0; 4], LadoReferencia::Esquerdo)
    });
    afirma_limites(&situacao(&projeto), (-150.0, 4150.0, -150.0, 3150.0));
}

#[test]
fn lado_direito_nas_quatro_paredes() {
    // Direito: f vai de 0 a +e. Agora cada parede fica para dentro do eixo: a sul vai de y = 0 a
    // 150, a leste de x = 3850 a 4000, a norte de y = 2850 a 3000, a oeste de x = 0 a 150.
    // Largura: 0 a 4000 = 4000. Profundidade: 0 a 3000 = 3000.
    let projeto = projeto_com(&[], &[None], None, |a| {
        caixa(a[0], 4000.0, 3000.0, [150.0; 4], LadoReferencia::Direito)
    });
    afirma_limites(&situacao(&projeto), (0.0, 4000.0, 0.0, 3000.0));
}

#[test]
fn recuos_do_terreno_retangular_com_a_sul_de_250() {
    // Terreno de (-3000,-4000) a (7000,8000). Cada recuo vai da face externa até a divisa:
    // frente (y = -4000) até a face sul (y = -125): 3875. Esquerda (x = -3000) até a face oeste
    // (x = -75): 2925. Direita (x = 7000) até a face leste (x = 4075): 2925.
    // Fundo (y = 8000) até a face norte (y = 3075): 4925.
    let terreno = [
        (-3000.0, -4000.0),
        (7000.0, -4000.0),
        (7000.0, 8000.0),
        (-3000.0, 8000.0),
    ];
    let projeto = projeto_com(&[], &[None], Some(&terreno), |a| {
        caixa(
            a[0],
            4000.0,
            3000.0,
            [250.0, 150.0, 150.0, 150.0],
            LadoReferencia::Centro,
        )
    });
    let cs = cotas(&situacao(&projeto));
    assert!(
        recuo_cotado(&cs, 1, -125.0, -4000.0),
        "recuo da frente de 3875 mm não cotado: {cs:?}"
    );
    assert!(
        recuo_cotado(&cs, 0, -75.0, -3000.0),
        "recuo da esquerda de 2925 mm não cotado: {cs:?}"
    );
    assert!(
        recuo_cotado(&cs, 0, 4075.0, 7000.0),
        "recuo da direita de 2925 mm não cotado: {cs:?}"
    );
    assert!(
        recuo_cotado(&cs, 1, 3075.0, 8000.0),
        "recuo do fundo de 4925 mm não cotado: {cs:?}"
    );
}

#[test]
fn dois_niveis_com_o_de_cima_maior_saem_pela_maior_planta() {
    // Térreo de 4000 por 3000 (x de -75 a 4075, y de -75 a 3075). Superior de 5000 por 3000
    // (x de -75 a 5075, y de -75 a 3075), que cobre o térreo. A planta é a do superior:
    // largura 5150 (de -75 a 5075), profundidade 3150 (de -75 a 3075).
    let projeto = projeto_com(&[0.0, 3000.0], &[Some(0), Some(1)], None, |a| {
        let mut v = caixa(a[0], 4000.0, 3000.0, [150.0; 4], LadoReferencia::Centro);
        v.extend(caixa(
            a[1],
            5000.0,
            3000.0,
            [150.0; 4],
            LadoReferencia::Centro,
        ));
        v
    });
    afirma_limites(&situacao(&projeto), (-75.0, 5075.0, -75.0, 3075.0));
}

#[test]
fn no_de_tres_paredes_no_canto_externo_nao_muda_a_planta() {
    // Retângulo de 4000 por 3000 com paredes de 150, mais uma divisória de 150 que sai do canto
    // (4000,0) para dentro, até (2000,1500). Suas faces no canto ficam dentro da planta (por
    // exemplo, em (3955,-60) e (4045,60), com x menor que 4075 e y maior que -75): a planta não
    // muda. Largura: -75 a 4075 = 4150. Profundidade: -75 a 3075 = 3150.
    let projeto = projeto_com(&[], &[None], None, |a| {
        let mut v = caixa(a[0], 4000.0, 3000.0, [150.0; 4], LadoReferencia::Centro);
        v.push(parede(
            a[0],
            (4000.0, 0.0),
            (2000.0, 1500.0),
            150.0,
            LadoReferencia::Centro,
        ));
        v
    });
    afirma_limites(&situacao(&projeto), (-75.0, 4075.0, -75.0, 3075.0));
}

#[test]
fn parede_de_ambiente_sem_nivel_em_projeto_com_niveis_entra_na_situacao() {
    // O ambiente não tem nível, e o projeto tem um: a parede conta como do nível mais baixo, e
    // continua na situação. Parede de (0,0) a (2000,0), 150: largura 2000 (de 0 a 2000).
    let projeto = projeto_com(&[0.0], &[None], None, |a| {
        vec![parede(
            a[0],
            (0.0, 0.0),
            (2000.0, 0.0),
            150.0,
            LadoReferencia::Centro,
        )]
    });
    afirma_limites(&situacao(&projeto), (0.0, 2000.0, -75.0, 75.0));
}

#[test]
fn teto_de_paredes_na_situacao_corta_com_aviso() {
    // Quatro paredes (o retângulo 4000 x 3000 de 150) com o teto de 3 paredes: a geometria
    // corta uma parede e o aviso `LimiteDeObjetos` chega à vista. `vista.paredes` continua
    // contando as 4 do projeto (como em `vistas_planta.rs`, `teto_de_paredes_corta_com_aviso`).
    let projeto = projeto_com(&[], &[None], None, |a| {
        caixa(a[0], 4000.0, 3000.0, [150.0; 4], LadoReferencia::Centro)
    });
    let mut parametros = ParametrosVista {
        cotas: true,
        ..ParametrosVista::default()
    };
    parametros.limites.max_paredes = 3;
    let vista = gerar_situacao(&projeto, &parametros);
    assert_eq!(
        vista.paredes, 4,
        "a vista conta todas as paredes do projeto"
    );
    assert!(
        vista
            .avisos
            .iter()
            .any(|a| a.codigo == CodigoDeAviso::LimiteDeObjetos),
        "aviso LimiteDeObjetos não chegou à situação: {:?}",
        vista.avisos
    );
}

#[test]
fn parede_sem_corpo_na_situacao_chega_com_aviso_e_nao_muda_a_largura() {
    // Retângulo 4000 x 3000 de 150, mais uma parede de espessura 0 em x = 6000, de (6000,0) a
    // (6000,3000). Ela não tem corpo: não entra nas faces, e a largura continua de -75 a 4075
    // (4150). O aviso `ParedeSemCorpo` chega à vista.
    let projeto = projeto_com(&[], &[None], None, |a| {
        let mut v = caixa(a[0], 4000.0, 3000.0, [150.0; 4], LadoReferencia::Centro);
        v.push(parede(
            a[0],
            (6000.0, 0.0),
            (6000.0, 3000.0),
            0.0,
            LadoReferencia::Centro,
        ));
        v
    });
    let vista = situacao(&projeto);
    afirma_limites(&vista, (-75.0, 4075.0, -75.0, 3075.0));
    assert!(
        vista
            .avisos
            .iter()
            .any(|a| a.codigo == CodigoDeAviso::ParedeSemCorpo),
        "aviso ParedeSemCorpo não chegou à situação: {:?}",
        vista.avisos
    );
}
