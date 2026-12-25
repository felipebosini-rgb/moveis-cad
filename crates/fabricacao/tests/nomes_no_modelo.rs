//! Número e nome de peça e de ferragem moraram no `fabricacao` e desceram para o `modelo` (D8, M4a).
//! Os caminhos públicos antigos continuam e dão o mesmo que o `modelo`.

use fabricacao::peca::{letra_do_ambiente, numero_da_peca};

#[test]
fn letra_do_ambiente_reexportada_da_o_que_o_modelo_da() {
    for codigo in [0u32, 1, 2, 26, 27, 28, 52, 53, 702, 703] {
        assert_eq!(
            letra_do_ambiente(codigo),
            modelo::letra_do_ambiente(codigo),
            "código {codigo}"
        );
        assert_eq!(
            fabricacao::letra_do_ambiente(codigo),
            modelo::letra_do_ambiente(codigo)
        );
    }
}

#[test]
fn numero_da_peca_reexportado_da_o_que_o_modelo_da() {
    for (c, m, p) in [
        (0u32, 0u32, 0u32),
        (1, 1, 1),
        (3, 3, 12),
        (1, 123, 1),
        (27, 7, 99),
    ] {
        assert_eq!(
            numero_da_peca(c, m, p),
            modelo::numero_da_peca(c, m, p),
            "{c}-{m}-{p}"
        );
        assert_eq!(
            fabricacao::numero_da_peca(c, m, p),
            modelo::numero_da_peca(c, m, p)
        );
    }
    assert_eq!(numero_da_peca(3, 3, 12), "C-03-12");
    assert_eq!(numero_da_peca(0, 0, 0), "?-00-00");
}
