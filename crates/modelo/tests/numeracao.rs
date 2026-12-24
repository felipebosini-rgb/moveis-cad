//! Número e nome de peça e de ferragem, no `modelo` (D8, M4a): as funções puras que a prancha, a lista
//! de corte e a etiqueta compartilham.

use modelo::{
    Chapa, Chave, Fitas, Id, ItemFerragem, Material, Medida, Origem, Papel, RegraFuracao,
    Transformacao, Veio, letra_do_ambiente, medida_exata, nome_da_ferragem, nome_da_peca_no_movel,
    numero_da_peca, numero_do_movel, peca_numerada,
};

fn mm(v: f64) -> Medida {
    Medida::de_mm(v).expect("medida")
}

/// Uma chapa da receita (com chave, no trecho dado) ou manual (sem chave), com o nome dado.
fn chapa(nome: Option<&str>, trecho: Option<u8>) -> Chapa {
    let origem = match trecho {
        Some(trecho) => Origem::Gerada {
            chave: Chave {
                trecho,
                no: 7,
                papel: Papel::Base,
                indice: 0,
            },
        },
        None => Origem::Manual,
    };
    Chapa {
        movel: Id::novo(),
        nome: nome.map(str::to_owned),
        origem,
        papel: Papel::Base,
        comprimento: mm(600.0),
        largura: mm(400.0),
        espessura: mm(18.0),
        material: Id::<Material>::novo(),
        veio: Veio::Indiferente,
        fitas: Fitas::default(),
        usinagens: Vec::new(),
        posicao: Transformacao::translacao(0.0, 0.0, 0.0),
        etiquetas: Vec::new(),
        numero: 3,
    }
}

fn corredica(nome: &str) -> ItemFerragem {
    ItemFerragem {
        forma: Default::default(),
        nome: nome.into(),
        codigo: "COR-350".into(),
        revisao: 1,
        tipo: "corrediça".into(),
        unidade: "un".into(),
        pecas_por_unidade: 1,
        codigos_externos: Default::default(),
        regra: RegraFuracao::corredica_telescopica(),
        conferido_em: None,
    }
}

#[test]
fn letras_do_ambiente() {
    assert_eq!(letra_do_ambiente(0), "?");
    assert_eq!(letra_do_ambiente(1), "A");
    assert_eq!(letra_do_ambiente(26), "Z");
    assert_eq!(letra_do_ambiente(27), "AA");
    assert_eq!(letra_do_ambiente(52), "AZ");
    assert_eq!(letra_do_ambiente(53), "BA");
}

#[test]
fn numero_do_movel_tem_letra_e_dois_digitos() {
    assert_eq!(numero_do_movel(3, 3), "C-03");
    assert_eq!(numero_do_movel(1, 123), "A-123");
    assert_eq!(numero_do_movel(0, 0), "?-00");
}

#[test]
fn numero_da_peca_junta_ambiente_movel_e_peca() {
    assert_eq!(numero_da_peca(3, 3, 12), "C-03-12");
    assert_eq!(numero_da_peca(1, 7, 1), "A-07-01");
    assert_eq!(numero_da_peca(1, 123, 1), "A-123-01");
    assert_eq!(numero_da_peca(0, 0, 0), "?-00-00");
}

#[test]
fn peca_so_e_numerada_com_os_tres_numeros() {
    assert!(peca_numerada(1, 1, 1));
    assert!(!peca_numerada(0, 1, 1), "ambiente sem código");
    assert!(!peca_numerada(1, 0, 1), "móvel sem número");
    assert!(!peca_numerada(1, 1, 0), "peça sem número");
}

#[test]
fn nome_sem_trecho_e_o_do_papel() {
    let c = chapa(None, Some(1));
    assert_eq!(nome_da_peca_no_movel(&c, false), c.nome_exibido());
}

#[test]
fn nome_com_varios_trechos_leva_a_letra_do_trecho() {
    let c = chapa(None, Some(1));
    assert_eq!(
        nome_da_peca_no_movel(&c, true),
        format!("{} B", c.nome_exibido())
    );
}

#[test]
fn chapa_manual_nao_leva_letra_mesmo_com_varios_trechos() {
    let c = chapa(None, None);
    assert_eq!(nome_da_peca_no_movel(&c, true), c.nome_exibido());
}

#[test]
fn nome_dado_pelo_usuario_fica_mesmo_com_varios_trechos() {
    let c = chapa(Some("Lateral direita"), Some(2));
    assert_eq!(nome_da_peca_no_movel(&c, true), "Lateral direita");
}

#[test]
fn ferragem_com_comprimento_leva_o_comprimento_no_fim() {
    let item = corredica("Corrediça telescópica");
    assert_eq!(
        nome_da_ferragem(&item, Some(mm(350.0))),
        "Corrediça telescópica 350"
    );
    assert_eq!(
        nome_da_ferragem(&item, Some(mm(716.5))),
        "Corrediça telescópica 716,5"
    );
    assert_eq!(nome_da_ferragem(&item, None), "Corrediça telescópica");
}

#[test]
fn medida_exata_sem_zeros_a_direita() {
    assert_eq!(medida_exata(mm(350.0)), "350");
    assert_eq!(medida_exata(mm(716.5)), "716,5");
    assert_eq!(medida_exata(mm(15.5)), "15,5");
    assert_eq!(medida_exata(mm(0.001)), "0,001");
    assert_eq!(medida_exata(mm(-2.25)), "-2,25");
    assert_eq!(medida_exata(Medida::ZERO), "0");
}
