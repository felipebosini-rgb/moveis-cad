//! Cotas de altura no corte (D7, item 2 do formato 22): peitoril e verga das aberturas cortadas, ligadas
//! à abertura pelo avaliador, e o símbolo de cada nível com a cota absoluta do piso.
//!
//! A casa-teste tem o Térreo (0 mm) e o Superior (3000 mm). No corte do prédio, o símbolo mostra
//! `Térreo (±0,00)` e `Superior (+3,00)`. No corte por nível, só o símbolo do próprio nível.

#[path = "comum/casa_d7.rs"]
mod casa_d7;

use cad2d::vistas::{Escopo, Olhar, ParametrosVista, Vista, gerar_corte};
use modelo::{Forma2D, PontoPlanta, Projeto};

/// Uma linha de corte que atravessa a casa inteira, no meio da caixa das paredes.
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

fn textos(vista: &Vista) -> Vec<String> {
    vista
        .documento
        .modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Texto(t) => Some(t.valor.clone()),
            _ => None,
        })
        .collect()
}

/// Cotas de peitoril e verga ligadas a uma abertura: medidas.
fn medidas_da_abertura(vista: &Vista, id: modelo::Uuid) -> Vec<f64> {
    let mut out = Vec::new();
    for e in &vista.documento.modelo {
        if let Forma2D::Cota(c) = &e.forma {
            for l in &c.ligacoes {
                if let Some(o) = &l.objeto
                    && o.objeto.id == id
                {
                    out.push(c.medida);
                    break;
                }
            }
        }
    }
    out
}

/// R2 (revisão do PR 143): o corte em x = 2400 atravessa a janela norte do Superior (peitoril 1100,
/// altura 1000 numa parede de 2800, verga 700). As cotas dela saem com essas medidas exatas.
#[test]
fn corte_do_predio_cota_o_peitoril_e_a_verga_da_janela_cortada() {
    let casa = casa_d7::montar_casa_d7();
    let p = &casa.projeto;
    let (id_jan, _) = p
        .aberturas()
        .iter()
        .find(|(_, a)| a.peitoril == 1100.0)
        .expect("janela do Superior");
    let vista = gerar_corte(
        p,
        Escopo::Predio,
        PontoPlanta::novo(2400.0, -1000.0),
        PontoPlanta::novo(2400.0, 7000.0),
        Olhar::ParaEsquerda,
        &ParametrosVista::default(),
    );
    let medidas = medidas_da_abertura(&vista, id_jan.uuid());
    assert_eq!(medidas.len(), 2, "peitoril e verga da janela: {medidas:?}");
    assert!(
        medidas.iter().any(|m| (m - 1100.0).abs() < 0.5),
        "peitoril 1100: {medidas:?}"
    );
    assert!(
        medidas.iter().any(|m| (m - 700.0).abs() < 0.5),
        "verga 700: {medidas:?}"
    );
}

/// R2: o corte em y = 3000 não atravessa nenhuma das 8 aberturas da casa-teste. Não pode sair cota
/// de peitoril nem de verga ligada a abertura (o teste antigo afirmava o contrário).
#[test]
fn corte_que_nao_atravessa_abertura_nao_cota_peitoril_nem_verga() {
    let casa = casa_d7::montar_casa_d7();
    let vista = corte(&casa.projeto, Escopo::Predio);
    // Só as cotas ligadas a ABERTURA (as de forro, laje e nível não contam aqui).
    let ligadas_a_abertura = vista
        .documento
        .modelo
        .iter()
        .filter(|e| match &e.forma {
            Forma2D::Cota(c) => c.ligacoes.iter().any(|l| {
                l.objeto
                    .as_ref()
                    .is_some_and(|o| o.objeto.tabela == modelo::NomeTabela::Aberturas)
            }),
            _ => false,
        })
        .count();
    assert_eq!(
        ligadas_a_abertura, 0,
        "o corte do meio não corta abertura: {ligadas_a_abertura} cotas de abertura"
    );
}

#[test]
fn corte_do_predio_escreve_o_simbolo_de_cada_nivel_com_a_cota_absoluta() {
    let casa = casa_d7::montar_casa_d7();
    let vista = corte(&casa.projeto, Escopo::Predio);
    let t = textos(&vista);
    assert!(t.iter().any(|s| s == "Térreo (±0,00)"), "{t:?}");
    assert!(t.iter().any(|s| s == "Superior (+3,00)"), "{t:?}");
}

#[test]
fn corte_por_nivel_escreve_so_o_simbolo_do_proprio_nivel() {
    let casa = casa_d7::montar_casa_d7();
    let vista = corte(&casa.projeto, Escopo::Nivel(Some(casa.nivel_superior)));
    let t = textos(&vista);
    assert!(t.iter().any(|s| s == "Superior (+3,00)"), "{t:?}");
    assert!(!t.iter().any(|s| s.starts_with("Térreo")), "{t:?}");
}
