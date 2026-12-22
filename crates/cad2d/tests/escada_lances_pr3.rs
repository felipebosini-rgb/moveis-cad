//! Escada na planta e no corte pela conta de lances (PR 3, bloco B): o corte de uma reta de 16
//! espelhos, o U com começo e fim alinhados (que tem de ter desenho), a planta de um L com a
//! linha de degraus por lance e a linha de corte a 1500 mm na passagem por essa altura.

use cad2d::vistas::{Escopo, Olhar, ParametrosVista, gerar_corte, gerar_planta};
use modelo::{
    CaminhoDaEscada, Escada, Fase, Forma2D, Id, Nivel, PontoPlanta, Projeto, TipoDeEscada,
};

fn projeto_com_escada(
    caminho: CaminhoDaEscada,
    degraus: u32,
    cota_superior: f64,
) -> (Projeto, Id<Nivel>) {
    let mut projeto = Projeto::novo("Escada de lances");
    let (terreo, _) = projeto
        .transacao("Montar", |tx| {
            let terreo = tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 2800.0,
                ordem: 0,
                etiquetas: vec![],
            });
            let superior = tx.inserir(Nivel {
                nome: "Superior".into(),
                elevacao: cota_superior,
                pe_direito: 2600.0,
                ordem: 1,
                etiquetas: vec![],
            });
            tx.inserir(Escada {
                nivel_saida: terreo,
                nivel_chegada: superior,
                caminho,
                largura: 1000.0,
                degraus,
                tipo: TipoDeEscada::Escada,
                fase: Fase::Existente,
                etiquetas: vec![],
            });
            Ok(terreo)
        })
        .expect("montar");
    (projeto, terreo)
}

fn p(x: f64, y: f64) -> PontoPlanta {
    PontoPlanta::novo(x, y)
}

fn perto(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

/// Os vértices de cada polilinha da camada de escada, com a flag de fechada.
fn polilinhas_da_escada(doc: &modelo::Documento2D) -> Vec<(Vec<(f64, f64)>, bool)> {
    doc.modelo
        .iter()
        .filter(|e| e.comuns.camada == "AX-ESCADA")
        .filter_map(|e| match &e.forma {
            Forma2D::Polilinha(pl) => {
                Some((pl.vertices.iter().map(|v| (v.x, v.y)).collect(), pl.fechada))
            }
            _ => None,
        })
        .collect()
}

/// Reta de 4200 mm com 16 espelhos e 2800 de desnível: 15 pisos de 280 mm. O último espelho chega
/// em 2800, e não há piso depois dele. Corte sobre o eixo da escada, então ela corre ao longo do corte.
#[test]
fn corte_da_reta_de_16_espelhos_tem_pisos_de_280_e_ultimo_espelho_sem_piso_depois() {
    let (projeto, terreo) = projeto_com_escada(
        CaminhoDaEscada::Reta {
            inicio: p(0.0, 0.0),
            fim: p(4200.0, 0.0),
        },
        16,
        2800.0,
    );
    let corte = gerar_corte(
        &projeto,
        Escopo::Nivel(Some(terreo)),
        p(-200.0, 0.0),
        p(4400.0, 0.0),
        Olhar::ParaEsquerda,
        &ParametrosVista::default(),
    );
    let perfis = polilinhas_da_escada(&corte.documento);
    let (pts, aberta) = perfis
        .iter()
        .find(|(pts, _)| pts.len() == 32)
        .expect("o perfil em degraus da escada (32 vértices)");
    assert!(!aberta);
    // Primeiro piso: do espelho 1 (z 175) até o piso do espelho 1, com 280 de comprimento.
    assert!(perto(pts[1].1, 175.0));
    assert!(
        perto((pts[2].0 - pts[1].0).abs(), 280.0),
        "piso: {:?}",
        pts[2].0 - pts[1].0
    );
    // Último piso em 2625 e último espelho chegando em 2800 sem piso depois.
    let n = pts.len();
    assert!(perto(pts[n - 2].1, 2625.0));
    assert!(perto(pts[n - 1].1, 2800.0));
    assert!(
        perto(pts[n - 2].0, pts[n - 1].0),
        "o último espelho sobe no mesmo x"
    );
}

/// U de 1000 mm de vão com começo e fim alinhados, 18 espelhos e patamar de 1000: o corte em y 1500
/// (no meio dos lances) tem de desenhar os lances e o patamar, com a espessura de 150 mm.
#[test]
fn corte_de_u_com_comeco_e_fim_alinhados_tem_desenho_e_patamar() {
    let (projeto, terreo) = projeto_com_escada(
        CaminhoDaEscada::EmU {
            inicio: p(0.0, 0.0),
            canto1: p(0.0, 3000.0),
            canto2: p(1000.0, 3000.0),
            fim: p(1000.0, 0.0),
            patamar: 1000.0,
        },
        18,
        2880.0,
    );
    let corte = gerar_corte(
        &projeto,
        Escopo::Nivel(Some(terreo)),
        p(-500.0, 1500.0),
        p(1500.0, 1500.0),
        Olhar::ParaEsquerda,
        &ParametrosVista::default(),
    );
    let perfis = polilinhas_da_escada(&corte.documento);
    assert!(perfis.len() >= 3, "lances e patamar: {}", perfis.len());
    // O patamar: retângulo de 1290 a 1440 (o patamar fica no 9.º espelho, 1440 mm).
    let patamar = perfis.iter().find(|(pts, fechada)| {
        *fechada && pts.iter().any(|v| perto(v.1, 1440.0)) && pts.iter().any(|v| perto(v.1, 1290.0))
    });
    assert!(
        patamar.is_some(),
        "falta o retângulo do patamar no corte: {perfis:?}"
    );
}

/// L de 3000 + 3000 com patamar de 1000 e 18 espelhos. A planta tem o contorno de cada lance útil e
/// o do patamar, uma linha por piso (8 em cada lance), e nenhuma linha extra no limite do patamar.
#[test]
fn planta_do_l_tem_contorno_do_patamar_e_uma_linha_por_piso() {
    let (projeto, terreo) = projeto_com_escada(
        CaminhoDaEscada::EmL {
            inicio: p(0.0, 0.0),
            canto: p(3000.0, 0.0),
            fim: p(3000.0, 3000.0),
            patamar: 1000.0,
        },
        18,
        2880.0,
    );
    let planta = gerar_planta(
        &projeto,
        Escopo::Nivel(Some(terreo)),
        &ParametrosVista::default(),
    );
    let linhas = planta
        .documento
        .modelo
        .iter()
        .filter(|e| e.comuns.camada == "AX-ESCADA" && matches!(e.forma, Forma2D::Linha(_)))
        .count();
    // 16 degraus (8 + 8) e 2 linhas da seta de subida.
    assert_eq!(linhas, 18);
    let poligonos = polilinhas_da_escada(&planta.documento);
    // Dois lances úteis e o patamar (fechado).
    assert_eq!(
        poligonos.iter().filter(|(_, f)| *f).count(),
        3,
        "{poligonos:?}"
    );
}

/// A linha de corte a 1500 mm sai onde a escada passa dessa altura: no L de 18 espelhos (1440 no
/// patamar), a altura 1500 cai no segundo lance, 60 de 1440 mm dele, 104,2 mm depois do início.
#[test]
fn linha_de_corte_a_1500_sai_onde_o_lance_passa_dessa_altura() {
    let (projeto, terreo) = projeto_com_escada(
        CaminhoDaEscada::EmL {
            inicio: p(0.0, 0.0),
            canto: p(3000.0, 0.0),
            fim: p(3000.0, 3000.0),
            patamar: 1000.0,
        },
        18,
        2880.0,
    );
    let planta = gerar_planta(
        &projeto,
        Escopo::Nivel(Some(terreo)),
        &ParametrosVista::default(),
    );
    let esperado = (3000.0, 500.0 + 60.0 / 1440.0 * 2500.0);
    let achou = planta.documento.modelo.iter().any(|e| {
        e.comuns.camada == "AX-EIXO"
            && match &e.forma {
                Forma2D::Linha(l) => {
                    let mx = (l.inicio.x + l.fim.x) / 2.0;
                    let my = (l.inicio.y + l.fim.y) / 2.0;
                    (mx - esperado.0).abs() < 1e-3 && (my - esperado.1).abs() < 1e-3
                }
                _ => false,
            }
    });
    assert!(achou, "falta a linha de corte em {esperado:?}");
}
