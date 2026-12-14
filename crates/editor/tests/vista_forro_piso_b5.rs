//! B5 do Modo Arquitetura: as opções de planta de forro e paginação de piso no seletor da planta e
//! a ligação com a vista nomeada da prancha.

use cad2d::vistas::Escopo;
use editor::planta::seletor::resolver;
use editor::planta::{OpcaoDeVista, QueMostrar};
use editor::prancha::operacoes::tipo_da_vista_do_seletor;
use modelo::{EscopoDaVista, Projeto, TipoDaVista};

#[test]
fn o_seletor_tem_as_duas_vistas_novas_com_rotulo() {
    assert!(OpcaoDeVista::TODAS.contains(&OpcaoDeVista::PlantaDeForro));
    assert!(OpcaoDeVista::TODAS.contains(&OpcaoDeVista::PaginacaoDePiso));
    assert_eq!(OpcaoDeVista::PlantaDeForro.rotulo(), "Planta de forro");
    assert_eq!(OpcaoDeVista::PaginacaoDePiso.rotulo(), "Paginação de piso");
    // O índice de cada opção volta para ela (a tela usa o índice no combo).
    for o in OpcaoDeVista::TODAS {
        assert_eq!(OpcaoDeVista::do_indice(o.indice() as i32), Some(o));
    }
}

#[test]
fn resolver_a_paginacao_pede_modulo_padrao_de_600_mm() {
    let projeto = Projeto::novo("Seletor B5");
    let que = resolver(OpcaoDeVista::PaginacaoDePiso, &projeto, None).expect("a opção vale");
    assert!(matches!(
        que,
        QueMostrar::PaginacaoDePiso { largura, altura, .. } if largura == 600.0 && altura == 600.0
    ));
    assert_eq!(OpcaoDeVista::de(&que), OpcaoDeVista::PaginacaoDePiso);
}

#[test]
fn a_vista_do_seletor_vira_a_vista_nomeada_da_prancha() {
    let forro = QueMostrar::PlantaDeForro(Escopo::Nivel(None));
    assert_eq!(
        tipo_da_vista_do_seletor(&forro),
        Some(TipoDaVista::PlantaDeForro {
            escopo: EscopoDaVista::Nivel { nivel: None }
        })
    );
    let paginacao = QueMostrar::PaginacaoDePiso {
        escopo: Escopo::Nivel(None),
        largura: 600.0,
        altura: 600.0,
    };
    assert_eq!(
        tipo_da_vista_do_seletor(&paginacao),
        Some(TipoDaVista::PaginacaoDePiso {
            escopo: EscopoDaVista::Nivel { nivel: None },
            largura_mm: 600.0,
            altura_mm: 600.0,
        })
    );
}
