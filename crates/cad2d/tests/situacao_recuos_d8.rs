//! Planta de situação: recuos medidos da face externa das paredes até a divisa real (D7, item 8).
//!
//! Terreno com divisa inclinada: P1 (0,0), P2 (14000,0), P3 (14000,12000), P4 (0,4000). A divisa
//! P4-P3 segue a reta 4x - 7y + 28000 = 0. Edificação retangular, paredes de 150 mm com eixos em
//! x 2000..8000 e y 1000..4000: as faces externas ficam em x 1925..8075 e y 925..4075.
//!
//! O recuo à divisa inclinada sai do canto (1925, 4075), perpendicularmente à reta:
//! |4·1925 - 7·4075 + 28000| / √65 = 7175 / √65 ≈ 889,9 mm, com o pé em (1483,5; 4847,7), dentro
//! do trecho P4-P3. Medir na vertical daria 1025 mm (até y = 5100), o que este teste recusa.

use cad2d::vistas::{CAMADA_REF_TERRENO, ParametrosVista, Vista, gerar_situacao};
use modelo::{
    Ambiente, COR_POR_CAMADA, Camada, Desenho2D, Documento2D, DonoDesenho, ESPESSURA_POR_CAMADA,
    Entidade2D, Fase, Forma2D, LadoReferencia, Nivel, Parede, Polilinha, PontoPlanta, Projeto,
    Propriedades, TipoCota,
};

type P = (f64, f64);

fn casa_com_terreno_inclinado() -> Projeto {
    let mut projeto = Projeto::novo("Casa em lote inclinado");
    projeto
        .transacao("casa e terreno", |tx| {
            let nivel = tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 3000.0,
                ordem: 0,
                etiquetas: vec![],
            });
            let amb = tx.inserir(Ambiente {
                nome: "Térreo".into(),
                pe_direito: 3000.0,
                ordem: 0,
                nivel: Some(nivel),
                etiquetas: vec![],
                codigo: 1,
            });
            let parede = |a: (f64, f64), b: (f64, f64)| Parede {
                ambiente: amb,
                nivel: None,
                inicio: PontoPlanta::novo(a.0, a.1),
                fim: PontoPlanta::novo(b.0, b.1),
                espessura: 150.0,
                altura: 3000.0,
                lado_referencia: LadoReferencia::Centro,
                material_face_esquerda: None,
                material_face_direita: None,
                fase: Fase::Existente,
                etiquetas: vec![],
            };
            tx.inserir(parede((2000.0, 1000.0), (8000.0, 1000.0)));
            tx.inserir(parede((8000.0, 1000.0), (8000.0, 4000.0)));
            tx.inserir(parede((8000.0, 4000.0), (2000.0, 4000.0)));
            tx.inserir(parede((2000.0, 4000.0), (2000.0, 1000.0)));

            let mut doc = Documento2D::novo();
            doc.unidade = 4;
            doc.camadas.push(Camada::nova(CAMADA_REF_TERRENO));
            let mut pl = Polilinha {
                fechada: true,
                ..Polilinha::default()
            };
            pl.acrescentar(0.0, 0.0, 0.0);
            pl.acrescentar(14000.0, 0.0, 0.0);
            pl.acrescentar(14000.0, 12000.0, 0.0);
            pl.acrescentar(0.0, 4000.0, 0.0);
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
            tx.inserir(Desenho2D {
                nome: "Terreno".into(),
                dono: DonoDesenho::Projeto,
                documento: doc,
                origem: modelo::OrigemDesenho::Livre,
            });
            Ok(())
        })
        .expect("casa e terreno válidos");
    projeto
}

/// Cotas da situação: (ponto de uma ponta, ponto da outra ponta, tipo).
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

fn comprimento(a: P, b: P) -> f64 {
    ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt()
}

fn tem_medida(cotas: &[(P, P, TipoCota)], medida: f64) -> bool {
    cotas
        .iter()
        .any(|(a, b, _)| (comprimento(*a, *b) - medida).abs() < 0.5)
}

fn perto(p: P, q: P) -> bool {
    comprimento(p, q) < 1.0
}

#[test]
fn recuo_a_divisa_inclinada_sai_da_face_externa_perpendicular() {
    let projeto = casa_com_terreno_inclinado();
    let vista = gerar_situacao(
        &projeto,
        &ParametrosVista {
            cotas: true,
            ..ParametrosVista::default()
        },
    );
    let cs = cotas(&vista);
    let canto = (1925.0, 4075.0);
    let pe = (1483.46, 4847.69);
    assert!(
        cs.iter().any(|(a, b, t)| *t == TipoCota::Alinhada
            && perto(*a, canto)
            && perto(*b, pe)
            && (comprimento(*a, *b) - 889.9).abs() < 0.5),
        "recuo à divisa inclinada (889,9 mm do canto (1925, 4075) ao pé na divisa) não cotado: {cs:?}"
    );
}

#[test]
fn recuos_as_divisas_retas_saem_das_faces_externas() {
    let projeto = casa_com_terreno_inclinado();
    let vista = gerar_situacao(
        &projeto,
        &ParametrosVista {
            cotas: true,
            ..ParametrosVista::default()
        },
    );
    let cs = cotas(&vista);
    // Frente (y = 0): face sul em y = 925. Esquerda (x = 0): face oeste em x = 1925.
    // Direita (x = 14000): face leste em x = 8075, recuo de 5925 mm.
    for medida in [925.0, 1925.0, 5925.0] {
        assert!(
            tem_medida(&cs, medida),
            "recuo de {medida} mm não cotado: {cs:?}"
        );
    }
}

#[test]
fn terreno_e_predio_sao_cotados() {
    let projeto = casa_com_terreno_inclinado();
    let vista = gerar_situacao(
        &projeto,
        &ParametrosVista {
            cotas: true,
            ..ParametrosVista::default()
        },
    );
    let cs = cotas(&vista);
    // Lados do terreno: 14000 (frente), 12000 (direita), 16124,5 (divisa inclinada) e 4000 (esquerda).
    for medida in [14000.0, 12000.0, 16124.52, 4000.0] {
        assert!(
            tem_medida(&cs, medida),
            "lado do terreno de {medida} mm não cotado: {cs:?}"
        );
    }
    // Prédio pelas faces externas: 8075 - 1925 = 6150 e 4075 - 925 = 3150.
    for medida in [6150.0, 3150.0] {
        assert!(
            tem_medida(&cs, medida),
            "medida do prédio de {medida} mm não cotada: {cs:?}"
        );
    }
}

#[test]
fn a_edificacao_fica_do_lado_de_dentro_da_divisa_inclinada() {
    // Sanidade do próprio cenário: os cantos das faces externas estão do lado de dentro da
    // reta 4x - 7y + 28000 = 0 (o lado em que fica a origem).
    for (x, y) in [
        (1925.0, 925.0),
        (8075.0, 925.0),
        (8075.0, 4075.0),
        (1925.0, 4075.0),
    ] {
        let valor: f64 = 4.0 * x - 7.0 * y + 28000.0;
        assert!(valor > 0.0, "canto ({x}, {y}) fora do terreno");
    }
}
