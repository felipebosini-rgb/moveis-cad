//! O Juntar nos dois caminhos (contrato 5b). `juntar` e `juntar_ate_com_a_nova` rodam a conta de hoje (`SoHoje`) num clone
//! do modelo e depois o Juntar de verdade (o caminho do programa, `HojeDepoisNova`) no modelo do teste, e conferem:
//! - hoje `Ok`: a de verdade dá o mesmo `Juntado`, o mesmo modelo e nenhuma chamada da conta nova;
//! - hoje `Err` e a de verdade `Ok`: `juntar` dá pânico ("a conta de hoje deixou de juntar"); `juntar_ate_com_a_nova` aceita;
//! - hoje `Ok` e a de verdade `Err`: pânico (a de verdade recusou o que a de hoje une);
//! - as duas `Err`: o mesmo erro, ou `PrazoEstourado` na de verdade.
//!
//! Com a variável `AXIORDOS_JUNTAR_CAMINHO` posta, chama só a de verdade.
#![allow(dead_code)]

use std::time::Duration;

use modelo_livre::juntar::{
    Caminho, ErroJuntar, Juntado, chamadas_da_nova, com_caminho, juntar as juntar_de_verdade,
    zerar_chamadas_da_nova,
};
use modelo_livre::{AlvoRef, ErroLivre, ModeloLivre};

/// Variável que põe um caminho à mão (`hoje`, `nova`, `hoje-e-nova`): com ela posta, só a de verdade roda.
const VARIAVEL: &str = "AXIORDOS_JUNTAR_CAMINHO";

/// O modelo inteiro em JSON: para provar que as duas contas deram o mesmo modelo.
fn fotografia(m: &ModeloLivre) -> String {
    serde_json::to_string(m.modelo()).expect("json do modelo")
}

/// Une como o programa (a de hoje e, se ela recusa por não conseguir unir, a nova) e confere a conta de hoje contra ela.
/// Pânico se a de hoje deixa de juntar o que a de verdade junta.
pub fn juntar(
    m: &mut ModeloLivre,
    alvos: &[AlvoRef],
    prazo: Option<Duration>,
) -> Result<Juntado, ErroJuntar> {
    dois_caminhos(m, alvos, prazo, false)
}

/// Igual a `juntar`, mas aceita que a de hoje recuse e a de verdade (com a nova) una. Para os casos que só a nova une.
pub fn juntar_ate_com_a_nova(
    m: &mut ModeloLivre,
    alvos: &[AlvoRef],
    prazo: Option<Duration>,
) -> Result<Juntado, ErroJuntar> {
    dois_caminhos(m, alvos, prazo, true)
}

fn dois_caminhos(
    m: &mut ModeloLivre,
    alvos: &[AlvoRef],
    prazo: Option<Duration>,
    aceita_nova: bool,
) -> Result<Juntado, ErroJuntar> {
    if std::env::var_os(VARIAVEL).is_some() {
        return juntar_de_verdade(m, alvos, prazo);
    }
    let mut hoje_m = m.clone();
    let hoje = com_caminho(Caminho::SoHoje, || {
        juntar_de_verdade(&mut hoje_m, alvos, prazo)
    });
    zerar_chamadas_da_nova();
    let de_verdade = juntar_de_verdade(m, alvos, prazo);
    match (&hoje, &de_verdade) {
        (Ok(h), Ok(d)) => {
            assert_eq!(d, h, "a conta de verdade deu outro Juntado");
            assert_eq!(
                fotografia(m),
                fotografia(&hoje_m),
                "a conta de verdade deu outro modelo"
            );
            assert_eq!(
                chamadas_da_nova(),
                0,
                "a conta nova não tinha de ser chamada quando a de hoje une"
            );
        }
        (Err(_), Ok(_)) if aceita_nova => {}
        (Err(h), Ok(_)) => panic!("a conta de hoje deixou de juntar: {h}"),
        (Ok(_), Err(d)) => panic!("a conta de verdade recusou o que a de hoje une: {d}"),
        (Err(h), Err(d)) => assert!(
            d == h || *d == ErroJuntar::Livre(ErroLivre::PrazoEstourado),
            "as duas recusas: a de hoje {h:?}, a de verdade {d:?}"
        ),
    }
    de_verdade
}
