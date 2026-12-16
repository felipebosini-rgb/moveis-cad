//! Cotas de nível, laje, forro e cumeeira no corte, ligadas aos objetos (D7, item 2 do formato 22),
//! e a altura certa, no corte do prédio, do que cada nível desenha (peitoril e laje do superior).
//!
//! A casa-teste tem o Térreo (0 mm, pé-direito 3000) e o Superior (3000 mm, pé-direito 2800). O corte
//! passa pelo meio da casa, em y = 3000.

#[path = "comum/casa_d7.rs"]
mod casa_d7;

use cad2d::vistas::{Escopo, Olhar, ParametrosVista, Vista, gerar_corte};
use modelo::{Abertura, Cota, Forma2D, Id, NomeTabela, PontoPlanta, Projeto, ReferenciaObjeto};

/// O corte que atravessa a casa inteira, no meio da caixa das paredes (como em `corte_cotas_altura_d2`).
fn corte(projeto: &Projeto, escopo: Escopo) -> Vista {
    let xs: Vec<f64> = projeto
        .paredes()
        .iter()
        .flat_map(|(_, p)| [p.inicio.x, p.fim.x])
        .collect();
    let ys: Vec<f64> = projeto
        .paredes()
        .iter()
        .flat_map(|(_, p)| [p.inicio.y, p.fim.y])
        .collect();
    let x0 = xs.iter().copied().fold(f64::INFINITY, f64::min);
    let x1 = xs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let y0 = ys.iter().copied().fold(f64::INFINITY, f64::min);
    let y1 = ys.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let y = (y0 + y1) / 2.0;
    gerar_corte(
        projeto,
        escopo,
        PontoPlanta::novo(x0 - 1000.0, y),
        PontoPlanta::novo(x1 + 1000.0, y),
        Olhar::ParaEsquerda,
        &ParametrosVista::default(),
    )
}

fn cotas(vista: &Vista) -> Vec<&Cota> {
    vista
        .documento
        .modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Cota(c) => Some(c),
            _ => None,
        })
        .collect()
}

/// A cota tem uma ponta ligada a um objeto da tabela dada.
fn ligada_a(c: &Cota, tabela: NomeTabela) -> bool {
    c.ligacoes
        .iter()
        .filter_map(|l| l.objeto)
        .any(|l| l.objeto.tabela == tabela)
}

/// Distância vertical entre as duas pontas (a medida de uma cota vertical).
fn altura(c: &Cota) -> f64 {
    (c.ponto14.y - c.ponto13.y).abs()
}

fn perto(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

#[test]
fn corte_do_predio_mede_cada_peitoril_pela_janela_dela() {
    // R2 (revisão do PR 143): o corte tem de atravessar as janelas que mede. O corte vertical em
    // x = 2000 atravessa a janela do Térreo na parede sul (peitoril 1000, em y = 0) e a janela norte do
    // Superior (peitoril 1100, em y = 6000). O corte do meio (y = 3000) não corta janela nenhuma.
    let casa = casa_d7::montar_casa_d7();
    let vista = gerar_corte(
        &casa.projeto,
        Escopo::Predio,
        PontoPlanta::novo(2000.0, -1000.0),
        PontoPlanta::novo(2000.0, 7000.0),
        Olhar::ParaEsquerda,
        &ParametrosVista::default(),
    );
    let mut conferidas = 0;
    for c in cotas(&vista) {
        for l in c.ligacoes.iter().filter_map(|l| l.objeto) {
            let ReferenciaObjeto::Abertura { topo: false, .. } = l.referencia else {
                continue;
            };
            let ab: &Abertura = casa
                .projeto
                .obter(Id::de_uuid(l.objeto.id))
                .expect("a janela da cota existe");
            if ab.peitoril <= 0.0 {
                continue;
            }
            // A janela do superior parte de 3000 mm: o peitoril de 1000 mm mede 1000, não 2000.
            assert!(
                perto(altura(c), ab.peitoril),
                "peitoril de {} mm medido como {}",
                ab.peitoril,
                altura(c)
            );
            conferidas += 1;
        }
    }
    assert!(conferidas >= 2, "poucos peitoris conferidos: {conferidas}");
}

#[test]
fn corte_do_predio_desenha_a_laje_do_superior_na_cota_do_superior() {
    // A laje do superior tem a face de cima no piso dele (3000 mm) e 150 mm de espessura para baixo:
    // um retângulo de y 2850 a 3000. Sem a cota do nível, ela sai em -150 a 0 (no térreo).
    let casa = casa_d7::montar_casa_d7();
    let vista = corte(&casa.projeto, Escopo::Predio);
    let achou = vista.documento.modelo.iter().any(|e| match &e.forma {
        Forma2D::Polilinha(pl) => {
            let ys: Vec<f64> = pl.vertices.iter().map(|v| v.y).collect();
            let min = ys.iter().copied().fold(f64::INFINITY, f64::min);
            let max = ys.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            perto(min, 2850.0) && perto(max, 3000.0)
        }
        _ => false,
    });
    assert!(achou, "a laje do superior não saiu entre 2850 e 3000 mm");
}

#[test]
fn corte_do_predio_liga_forro_e_cumeeira_aos_objetos() {
    let casa = casa_d7::montar_casa_d7();
    let vista = corte(&casa.projeto, Escopo::Predio);
    let forros: Vec<&Cota> = cotas(&vista)
        .into_iter()
        .filter(|c| ligada_a(c, NomeTabela::Forros))
        .collect();
    // Sala e Dormitório 1 são cortados pelo plano; o forro tem 2600 mm sobre o piso do nível dele.
    assert!(
        forros.iter().any(|c| perto(altura(c), 2600.0)),
        "nenhuma cota de forro de 2600 mm: {}",
        forros.len()
    );

    // A cumeeira: do piso do Superior (3000) até o topo da maior água mais a espessura do telhado.
    let cob = casa
        .projeto
        .coberturas()
        .iter()
        .next()
        .map(|(_, c)| c)
        .expect("a casa tem uma cobertura");
    let cumeeiras: Vec<&Cota> = cotas(&vista)
        .into_iter()
        .filter(|c| ligada_a(c, NomeTabela::Coberturas))
        .collect();
    assert_eq!(cumeeiras.len(), 1, "uma cota de cumeeira");
    // 120 mm: ESPESSURA_TELHADO_MM do corte (cad2d/src/vistas/obra.rs).
    let esperada = 2800.0 + cob.altura_cumeeira() + 120.0;
    assert!(
        perto(altura(cumeeiras[0]), esperada),
        "cumeeira medida {} em vez de {esperada}",
        altura(cumeeiras[0])
    );
}

#[test]
fn mudar_a_cota_do_nivel_muda_a_cota_do_corte_ao_regenerar() {
    let mut casa = casa_d7::montar_casa_d7();
    let pe_superior = |vista: &Vista| -> f64 {
        cotas(vista)
            .into_iter()
            .find(|c| ligada_a(c, NomeTabela::Niveis) && perto(altura(c), 2800.0))
            .expect("cota do pé-direito do superior")
            .ponto13
            .y
    };
    let antes = pe_superior(&corte(&casa.projeto, Escopo::Predio));
    assert!(perto(antes, 3000.0), "piso do superior antes: {antes}");

    let sobe = casa.nivel_superior;
    casa.projeto
        .transacao("subir o piso do superior", |tx| {
            tx.alterar(sobe, |n: &mut modelo::Nivel| n.elevacao = 3300.0)?;
            Ok(())
        })
        .expect("o nível aceita a nova cota");

    // Regenerado, o piso da cota (e do símbolo) acompanha o nível.
    let depois = pe_superior(&corte(&casa.projeto, Escopo::Predio));
    assert!(perto(depois, 3300.0), "piso do superior depois: {depois}");
}
