//! A malha do tubo de cabideiro na cena 3D não muda a lista de corte: o tubo segue só como
//! ferragem (crate `fabricacao`), nunca como chapa nem como peça.

use editor::{PontoDePartida, Sessao};
use modelo::{ItemFerragem, RegraFuracao};
use vista3d::ReferenciaObjeto;

use crate::movel_ui::testes::{catalogo, pedido_do_ponto};

fn item(codigo: &str, regra: RegraFuracao) -> ItemFerragem {
    ItemFerragem {
        forma: Default::default(),
        nome: codigo.into(),
        codigo: codigo.into(),
        revisao: 1,
        tipo: "ferragem".into(),
        unidade: "un".into(),
        pecas_por_unidade: 1,
        codigos_externos: Default::default(),
        regra,
        conferido_em: None,
    }
}

#[test]
fn lista_de_corte_identica_com_e_sem_o_tubo_na_cena() {
    let mut c = catalogo();
    c.itens.push(item("TUBO", RegraFuracao::tubo_cabideiro()));
    c.itens
        .push(item("SUP-CAB", RegraFuracao::suporte_cabideiro()));
    let perfil = fabricacao::perfis_de_fabrica().remove(0);

    let mut s = Sessao::nova();
    let m = s
        .inserir_movel_de_partida(&pedido_do_ponto(PontoDePartida::ClosetEmL), &c)
        .unwrap();

    // Antes da cena: a lista de corte como o projeto a dá.
    let pecas_antes = fabricacao::pecas_do_projeto(s.projeto(), &perfil);
    let ferragens_antes = fabricacao::ferragens_do_projeto(s.projeto(), &perfil);
    let lista_antes =
        fabricacao::escrever_lista(s.projeto(), &perfil, &pecas_antes, &ferragens_antes);
    assert!(!ferragens_antes.is_empty(), "o tubo entra como ferragem");

    // A cena acrescenta a malha do tubo (e só ela).
    let cena = s.cena_da_obra();
    assert!(
        cena.objetos.iter().any(
            |o| matches!(o.referencia, ReferenciaObjeto::Ferragem { movel, .. } if movel == m)
        ),
        "a cena tem a malha do tubo"
    );

    // Depois: a mesma lista, byte a byte.
    let pecas_depois = fabricacao::pecas_do_projeto(s.projeto(), &perfil);
    let ferragens_depois = fabricacao::ferragens_do_projeto(s.projeto(), &perfil);
    let lista_depois =
        fabricacao::escrever_lista(s.projeto(), &perfil, &pecas_depois, &ferragens_depois);
    assert_eq!(pecas_antes, pecas_depois, "as peças não mudam com a malha");
    assert_eq!(
        ferragens_antes, ferragens_depois,
        "as ferragens não mudam com a malha"
    );
    assert_eq!(lista_antes, lista_depois, "a lista de corte é a mesma");
}
