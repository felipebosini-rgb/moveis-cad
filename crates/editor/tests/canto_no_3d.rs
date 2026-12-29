//! Canto no 3D (B2b, parte 2): as quinas da parede na cena 3D batem com o contorno da planta gerada pelo
//! `cad2d`, nos casos L, T, nó de três, cruz de quatro e ponta solta. A vista de corte e a tampa de um L cortado a
//! 1200 mm também saem da mesma malha. Paredes de 150 mm, `Centro`, altura 2700 mm. Tolerância: 0,01 mm.

use cad2d::vistas::camadas::PAREDE;
use cad2d::vistas::{Escopo, ParametrosVista, gerar_planta};
use editor::pedido_de_corte::malhas_da_cena;
use modelo::{Ambiente, Fase, Forma2D, LadoReferencia, Parede, PontoPlanta, Projeto};
use vista_corte::{CAMADA_TAMPA, OpcoesCorte, Plano, gerar_vista_corte};
use vista3d::{CenaVista, CenasImportadas, ReferenciaObjeto};

const TOLERANCIA: f64 = 0.01;

/// Um trecho de parede: (início, fim), em mm.
type Trecho = ((f64, f64), (f64, f64));

/// Um segmento do contorno da planta: (ponta, ponta).
type Segmento = [[f64; 2]; 2];

/// Um projeto com uma parede por trecho: (início, fim) em mm, Centro, 150 de espessura, 2700 de altura.
fn projeto_de(trechos: &[Trecho]) -> Projeto {
    let mut projeto = Projeto::novo("canto no 3D");
    projeto
        .transacao("paredes", |tx| {
            let ambiente = tx.inserir(Ambiente {
                codigo: 1,
                nome: "Sala".into(),
                pe_direito: 2700.0,
                ordem: 1,
                nivel: None,
                etiquetas: vec![],
            });
            for &(de, ate) in trechos {
                tx.inserir(Parede {
                    ambiente,
                    nivel: None,
                    inicio: PontoPlanta::novo(de.0, de.1),
                    fim: PontoPlanta::novo(ate.0, ate.1),
                    espessura: 150.0,
                    altura: 2700.0,
                    lado_referencia: LadoReferencia::Centro,
                    material_face_esquerda: None,
                    material_face_direita: None,
                    fase: Fase::Existente,
                    etiquetas: vec![],
                });
            }
            Ok(())
        })
        .expect("transacao");
    projeto
}

/// A distância de `p` ao segmento `a`-`b`.
fn distancia_ao_segmento(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = dx * dx + dy * dy;
    let t = if l2 == 0.0 {
        0.0
    } else {
        (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0)
    };
    let (x, y) = (a[0] + t * dx, a[1] + t * dy);
    ((p[0] - x).powi(2) + (p[1] - y).powi(2)).sqrt()
}

fn distancia(p: [f64; 2], q: [f64; 2]) -> f64 {
    ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2)).sqrt()
}

/// Os segmentos do contorno das paredes na planta (a camada de parede).
fn contorno_da_planta(projeto: &Projeto) -> Vec<Segmento> {
    let planta = gerar_planta(projeto, Escopo::Nivel(None), &ParametrosVista::default());
    planta
        .documento
        .modelo
        .iter()
        .filter(|e| e.comuns.camada == PAREDE)
        .filter_map(|e| match &e.forma {
            Forma2D::Linha(l) => Some([[l.inicio.x, l.inicio.y], [l.fim.x, l.fim.y]]),
            _ => None,
        })
        .collect()
}

/// As posições em z = 0 das paredes da cena 3D (as quinas: a base da caixa e das pontas).
fn quinas_da_cena(cena: &CenaVista) -> Vec<[f64; 2]> {
    cena.objetos
        .iter()
        .filter(|o| matches!(o.referencia, ReferenciaObjeto::Parede { .. }))
        .flat_map(|o| o.malha.posicoes.iter())
        .filter(|p| p[2].abs() < 1e-6)
        .map(|p| [p[0], p[1]])
        .collect()
}

/// Se `p` está dentro da união das paredes: pela regra par-ímpar sobre os segmentos do contorno.
fn dentro_do_contorno(p: [f64; 2], segmentos: &[Segmento]) -> bool {
    let mut cruzamentos = 0;
    for s in segmentos {
        let (a, b) = (s[0], s[1]);
        if (a[1] > p[1]) != (b[1] > p[1]) {
            let x = a[0] + (p[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1]);
            if p[0] < x {
                cruzamentos += 1;
            }
        }
    }
    cruzamentos % 2 == 1
}

/// Confere nos dois sentidos: cada quina 3D está no contorno da planta (ou dentro da união, no miolo de um nó:
/// o vértice interno da triangulação não é quina), e cada ponta da planta está no 3D.
fn confere_canto(nome: &str, trechos: &[Trecho]) {
    let projeto = projeto_de(trechos);
    let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
    let segmentos = contorno_da_planta(&projeto);
    let quinas = quinas_da_cena(&cena);
    assert!(
        !segmentos.is_empty(),
        "{nome}: planta sem contorno de parede"
    );
    assert!(!quinas.is_empty(), "{nome}: cena 3D sem quina na base");
    for q in &quinas {
        let d = segmentos
            .iter()
            .map(|s| distancia_ao_segmento(*q, s[0], s[1]))
            .fold(f64::INFINITY, f64::min);
        assert!(
            d <= TOLERANCIA || dentro_do_contorno(*q, &segmentos),
            "{nome}: quina 3D {q:?} fora da planta, a {d} mm do contorno"
        );
    }
    for s in &segmentos {
        for p in [s[0], s[1]] {
            let d = quinas
                .iter()
                .map(|q| distancia(p, *q))
                .fold(f64::INFINITY, f64::min);
            assert!(
                d <= TOLERANCIA,
                "{nome}: ponta da planta {p:?} a {d} mm de qualquer quina 3D"
            );
        }
    }
}

#[test]
fn l_tem_as_quinas_da_planta_no_3d() {
    confere_canto(
        "L",
        &[((0.0, 0.0), (4000.0, 0.0)), ((0.0, 0.0), (0.0, 3000.0))],
    );
}

#[test]
fn t_tem_as_quinas_da_planta_no_3d() {
    confere_canto(
        "T",
        &[
            ((0.0, 0.0), (4000.0, 0.0)),
            ((2000.0, 0.0), (2000.0, 3000.0)),
        ],
    );
}

#[test]
fn no_de_tres_tem_as_quinas_da_planta_no_3d() {
    confere_canto(
        "nó de três",
        &[
            ((0.0, 0.0), (4000.0, 0.0)),
            ((4000.0, 0.0), (8000.0, 0.0)),
            ((4000.0, 0.0), (4000.0, -3000.0)),
        ],
    );
}

#[test]
fn cruz_de_quatro_tem_as_quinas_da_planta_no_3d() {
    confere_canto(
        "cruz de quatro",
        &[
            ((-2000.0, 0.0), (0.0, 0.0)),
            ((0.0, 0.0), (2000.0, 0.0)),
            ((0.0, 0.0), (0.0, 2000.0)),
            ((0.0, -2000.0), (0.0, 0.0)),
        ],
    );
}

#[test]
fn ponta_solta_tem_as_quinas_da_planta_no_3d() {
    confere_canto("ponta solta", &[((0.0, 0.0), (2000.0, 0.0))]);
}

/// Os pontos (x, y) de uma vista de corte: as pontas das linhas, os vértices das polilinhas e os contornos das
/// hachuras.
fn pontos_da_vista(v: &vista_corte::VistaDeCorte) -> Vec<[f64; 2]> {
    let mut pontos = Vec::new();
    for e in &v.vista.documento.modelo {
        match &e.forma {
            Forma2D::Linha(l) => {
                pontos.push([l.inicio.x, l.inicio.y]);
                pontos.push([l.fim.x, l.fim.y]);
            }
            Forma2D::Polilinha(p) => pontos.extend(p.vertices.iter().map(|q| [q.x, q.y])),
            Forma2D::Hachura(h) => {
                for c in &h.contornos {
                    pontos.extend(c.vertices.iter().map(|q| [q.x, q.y]));
                }
            }
            _ => {}
        }
    }
    pontos
}

#[test]
fn vista_de_corte_do_l_a_1200_tem_o_ponto_de_fora() {
    let projeto = projeto_de(&[((0.0, 0.0), (4000.0, 0.0)), ((0.0, 0.0), (0.0, 3000.0))]);
    let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
    let malhas = malhas_da_cena(&cena).malhas;
    let plano = Plano::horizontal(1200.0).expect("plano horizontal");
    let vista =
        gerar_vista_corte(&malhas, &plano, &OpcoesCorte::default()).expect("vista do corte");
    let pontos = pontos_da_vista(&vista);
    assert!(
        pontos
            .iter()
            .any(|p| distancia(*p, [-75.0, -75.0]) <= TOLERANCIA),
        "a vista do corte não tem o ponto (-75, -75)"
    );
}

#[test]
fn tampa_do_l_em_esquadria_fecha_e_soma_a_area_da_planta() {
    // L cortado a 1200: a tampa é a união das duas paredes, 4000 x 150 + 3000 x 150 = 1.050.000 mm². A soma das
    // áreas das hachuras da tampa tem de dar isso.
    let projeto = projeto_de(&[((0.0, 0.0), (4000.0, 0.0)), ((0.0, 0.0), (0.0, 3000.0))]);
    let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
    let malhas = malhas_da_cena(&cena).malhas;
    let plano = Plano::horizontal(1200.0).expect("plano horizontal");
    let vista =
        gerar_vista_corte(&malhas, &plano, &OpcoesCorte::default()).expect("vista do corte");
    let mut soma = 0.0;
    let mut hachuras = 0;
    for e in &vista.vista.documento.modelo {
        if let (Forma2D::Hachura(h), true) = (&e.forma, e.comuns.camada == CAMADA_TAMPA) {
            hachuras += 1;
            for c in &h.contornos {
                let v = &c.vertices;
                let o = v[0];
                let mut dupla = 0.0;
                for k in 0..v.len() {
                    let (a, b) = (v[k], v[(k + 1) % v.len()]);
                    dupla += (a.x - o.x) * (b.y - o.y) - (b.x - o.x) * (a.y - o.y);
                }
                soma += (dupla / 2.0).abs();
            }
        }
    }
    assert!(hachuras > 0, "sem hachura na tampa");
    assert!(
        (soma - 1_050_000.0).abs() <= 1e-3 * 1_050_000.0,
        "área da tampa {soma} mm², devia ser 1.050.000"
    );
}
