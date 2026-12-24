//! O nome do Marcenaria App nos códigos em outros sistemas é o mesmo no `catalogo` (a planilha e o
//! catálogo) e no `fabricacao` (o perfil e a lista). Os dois pacotes não dependem um do outro, então
//! cada um tem a sua constante, e este teste garante que elas não se separam.

#[test]
fn o_marcenaria_app_tem_o_mesmo_nome_no_catalogo_e_na_fabricacao() {
    assert_eq!(
        fabricacao::perfil::SISTEMA_MARCENARIA_APP,
        catalogo::SISTEMA_MARCENARIA_APP
    );
    assert_eq!(catalogo::SISTEMA_MARCENARIA_APP, "marcenaria_app");
}
