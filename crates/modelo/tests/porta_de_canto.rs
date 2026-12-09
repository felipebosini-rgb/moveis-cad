//! Porta de canto e ferragem de canto (formato v12): `TipoFrente::PortaDeCanto`, o campo
//! `Frente::ligacao` (dobradiça de ligação das duas folhas), `Item::FerragemDeCanto`, as regras
//! `RegraDobradicaDeLigacao` e `RegraFerragemDeCanto` com os valores iniciais da tabela, e a
//! validação: serde, "o que não existe não é gravado" e as referências.

mod comum;

use comum::*;
use modelo::*;

const DOBRADICA: u128 = 0x7201;
const CARROSSEL: u128 = 0x7202;
const FALTA: u128 = 999;

/// O exemplo com a dobradiça de ligação e a ferragem de canto no catálogo, e a frente da porta do
/// balcão trocada por `mexe` (que recebe a frente já como porta de canto).
fn com_porta_de_canto(mexe: impl FnOnce(&mut Frente)) -> Result<Projeto, Erro> {
    let mut p = exemplo();
    p.transacao("catálogo de canto", |tx| {
        tx.inserir_com_id(
            id(DOBRADICA),
            item(
                "Dobradiça de ligação",
                "DLI",
                RegraFuracao::dobradica_de_ligacao(),
            ),
        )?;
        tx.inserir_com_id(
            id(CARROSSEL),
            item("Carrossel", "CAR", RegraFuracao::carrossel()),
        )
        .map(drop)
    })
    .expect("itens");
    p.transacao("porta de canto", |tx| {
        tx.alterar(id::<Movel>(BALCAO), |m| {
            let f = &mut m.receita.as_mut().unwrap().trechos[0].frentes[0];
            f.tipo = TipoFrente::PortaDeCanto;
            f.dobradica = None;
            f.ligacao = Some(id(DOBRADICA));
            mexe(f);
        })
    })
    .map(|_| p)
}

#[test]
fn porta_de_canto_faz_ida_e_volta_no_json() {
    let p = com_porta_de_canto(|_| {}).expect("válida");
    let texto = json(&p);
    assert!(texto.contains("\"porta_de_canto\""), "{texto}");
    assert!(texto.contains("\"ligacao\""), "{texto}");
    let relido: Projeto = serde_json::from_str(&texto).unwrap();
    assert_eq!(relido, p);
    // O tipo da frente é uma etiqueta sem dados.
    let t = serde_json::to_value(TipoFrente::PortaDeCanto).unwrap();
    assert_eq!(t, serde_json::json!({"tipo": "porta_de_canto"}));
    assert_eq!(
        serde_json::from_value::<TipoFrente>(t).unwrap(),
        TipoFrente::PortaDeCanto
    );
}

#[test]
fn frente_sem_ligacao_le_none_e_nao_grava_o_campo() {
    let f = serde_json::json!({
        "no": 3, "cobre": [2], "tipo": {"tipo": "porta", "lado": "direita"},
        "sobreposicao": "total", "dobradica": null, "puxador": null
    });
    let lida: Frente = serde_json::from_value(f).unwrap();
    assert_eq!(lida.ligacao, None);
    let volta = serde_json::to_value(&lida).unwrap();
    assert!(volta.get("ligacao").is_none());
    // E o exemplo sem porta de canto não grava o campo em lugar nenhum.
    assert!(!json(&exemplo()).contains("\"ligacao\""));
}

#[test]
fn ligacao_so_vale_na_porta_de_canto() {
    // Uma porta comum com dobradiça de ligação é recusada.
    let mut p = exemplo();
    p.transacao("catálogo", |tx| {
        tx.inserir_com_id(
            id(DOBRADICA),
            item(
                "Dobradiça de ligação",
                "DLI",
                RegraFuracao::dobradica_de_ligacao(),
            ),
        )
        .map(drop)
    })
    .expect("item");
    let erro = p
        .transacao("ligação na porta comum", |tx| {
            tx.alterar(id::<Movel>(BALCAO), |m| {
                let f = &mut m.receita.as_mut().unwrap().trechos[0].frentes[0];
                f.ligacao = Some(id(DOBRADICA));
            })
        })
        .unwrap_err();
    assert!(
        matches!(erro, Erro::LigacaoForaDaPortaDeCanto { .. }),
        "{erro:?}"
    );
}

#[test]
fn ligacao_que_nao_esta_no_catalogo_e_recusada() {
    let erro = com_porta_de_canto(|f| f.ligacao = Some(id(FALTA))).unwrap_err();
    assert!(!erro.to_string().is_empty());
}

#[test]
fn item_ferragem_de_canto_faz_ida_e_volta_e_tem_no() {
    let item_de_canto = Item::FerragemDeCanto {
        no: 7,
        item: id(CARROSSEL),
    };
    assert_eq!(item_de_canto.no(), 7);
    let v = serde_json::to_value(&item_de_canto).unwrap();
    assert_eq!(v["tipo"], "ferragem_de_canto");
    assert_eq!(v["no"], 7);
    assert_eq!(serde_json::from_value::<Item>(v).unwrap(), item_de_canto);
}

#[test]
fn item_ferragem_de_canto_no_vao_valida_e_item_ausente_e_recusado() {
    fn com_item(item_id: u128) -> Result<Projeto, Erro> {
        let mut p = com_porta_de_canto(|_| {})?;
        p.transacao("ferragem de canto", |tx| {
            tx.alterar(id::<Movel>(BALCAO), |m| {
                let r = m.receita.as_mut().unwrap();
                let no = r.proximo_no;
                r.proximo_no += 1;
                // O balcão divide o vão em partes: o primeiro vão livre é o da primeira parte.
                let Conteudo::Dividido { partes, .. } = &mut r.trechos[0].interior.conteudo else {
                    panic!("o interior do balcão é dividido");
                };
                let Conteudo::Livre(itens) = &mut partes[0].vao.conteudo else {
                    panic!("a primeira parte do balcão é livre");
                };
                itens.push(Item::FerragemDeCanto {
                    no,
                    item: id(item_id),
                });
            })
        })
        .map(|_| p)
    }
    assert!(
        com_item(CARROSSEL).is_ok(),
        "{:?}",
        com_item(CARROSSEL).err()
    );
    assert!(com_item(FALTA).is_err());
}

#[test]
fn regras_de_canto_fazem_ida_e_volta_com_os_nomes_do_json() {
    let dobradica = RegraFuracao::dobradica_de_ligacao();
    let v = serde_json::to_value(&dobradica).unwrap();
    assert_eq!(v["modelo"], "dobradica_de_ligacao");
    assert_eq!(v["distancia_extremas"], serde_json::json!(100.0));
    assert_eq!(
        serde_json::from_value::<RegraFuracao>(v).unwrap(),
        dobradica
    );

    for (regra, tipo) in [
        (RegraFuracao::carrossel(), "carrossel"),
        (RegraFuracao::meia_lua(), "meia_lua"),
        (RegraFuracao::canto_magico(), "canto_magico"),
    ] {
        let v = serde_json::to_value(&regra).unwrap();
        assert_eq!(v["modelo"], "ferragem_de_canto");
        assert_eq!(v["tipo"], tipo);
        assert_eq!(serde_json::from_value::<RegraFuracao>(v).unwrap(), regra);
    }
    let v = serde_json::to_value(RegraFuracao::canto_magico()).unwrap();
    assert_eq!(v["fixacao"], "lateral_da_abertura");
    assert_eq!(v["lado"], "abertura");
    assert_eq!(v["profundidade"], "frente");
}

#[test]
fn valores_iniciais_da_ferragem_de_canto_sao_os_da_tabela() {
    let c = RegraFerragemDeCanto::do_tipo(TipoFerragemDeCanto::Carrossel);
    assert_eq!(c.largura_minima, mm(800.0));
    assert_eq!(c.profundidade_minima, mm(500.0));
    assert_eq!(c.altura_minima, mm(600.0));
    assert_eq!(c.fixacao, FixacaoDeCanto::BaseETampo);
    assert_eq!(
        (c.furos, c.diametro_furo, c.profundidade_furo),
        (3, mm(4.0), mm(10.0))
    );
    assert_eq!(c.distancia_lado, mm(450.0));
    assert_eq!(c.lado, LadoDeReferencia::Canto);
    assert_eq!(c.distancia_profundidade, mm(450.0));
    assert_eq!(c.profundidade, ReferenciaDeProfundidade::Fundo);
    assert_eq!(c.distancia_entre_furos, mm(32.0));
    assert_eq!(c.altura_primeiro_furo, mm(0.0));

    let m = RegraFerragemDeCanto::do_tipo(TipoFerragemDeCanto::MeiaLua);
    assert_eq!(m.largura_minima, mm(800.0));
    assert_eq!(m.profundidade_minima, mm(480.0));
    assert_eq!(m.altura_minima, mm(500.0));
    assert_eq!(m.distancia_lado, mm(225.0));
    assert_eq!(m.lado, LadoDeReferencia::Abertura);
    assert_eq!(m.distancia_profundidade, mm(250.0));
    assert_eq!(m.profundidade, ReferenciaDeProfundidade::Frente);

    let k = RegraFerragemDeCanto::do_tipo(TipoFerragemDeCanto::CantoMagico);
    assert_eq!(k.largura_minima, mm(900.0));
    assert_eq!(k.altura_minima, mm(550.0));
    assert_eq!(k.fixacao, FixacaoDeCanto::LateralDaAbertura);
    assert_eq!(k.furos, 4);
    assert_eq!(k.distancia_lado, mm(0.0));
    assert_eq!(k.distancia_profundidade, mm(37.0));
    assert_eq!(k.altura_primeiro_furo, mm(100.0));

    // O padrão da regra é o carrossel.
    assert_eq!(RegraFerragemDeCanto::default(), c);
}

#[test]
fn dobradica_de_ligacao_tem_os_valores_iniciais_da_tabela() {
    let RegraFuracao::DobradicaDeLigacao(r) = RegraFuracao::dobradica_de_ligacao() else {
        panic!("regra errada");
    };
    assert_eq!(r.diametro_caneco, mm(35.0));
    assert_eq!(r.profundidade_caneco, mm(12.5));
    assert_eq!(r.distancia_caneco_borda, mm(22.5));
    assert_eq!(r.diametro_furo_base, mm(5.0));
    assert_eq!(r.profundidade_furo_base, mm(12.0));
    assert_eq!(r.distancia_base_borda, mm(37.0));
    assert_eq!(r.distancia_entre_furos_base, mm(32.0));
    assert_eq!(r.distancia_extremas, mm(100.0));
    // A mesma tabela de quantidade da dobradiça de caneco.
    assert_eq!(r.quantidade.quantidade_para(mm(900.0)), Some(2));
    assert_eq!(r.quantidade.quantidade_para(mm(1600.0)), Some(3));
    assert_eq!(r.quantidade.quantidade_para(mm(2000.0)), Some(4));
    assert_eq!(r.quantidade.quantidade_para(mm(2100.0)), Some(5));
}

#[test]
fn tipos_de_ferragem_novos_tem_nome_e_grava_com_o_nome() {
    assert_eq!(
        TipoFerragem::DobradicaDeLigacao.nome(),
        "dobradica_de_ligacao"
    );
    assert_eq!(TipoFerragem::FerragemDeCanto.nome(), "ferragem_de_canto");
    assert_eq!(
        serde_json::to_value(TipoFerragem::FerragemDeCanto).unwrap(),
        serde_json::json!("ferragem_de_canto")
    );
    assert_eq!(
        serde_json::from_value::<TipoFerragem>(serde_json::json!("dobradica_de_ligacao")).unwrap(),
        TipoFerragem::DobradicaDeLigacao
    );
}

#[test]
fn regra_de_canto_de_valor_errado_e_recusada_pela_validacao() {
    let mut regra = RegraFerragemDeCanto::do_tipo(TipoFerragemDeCanto::MeiaLua);
    regra.furos = 0;
    let mut p = exemplo();
    let erro = p
        .transacao("catálogo", |tx| {
            tx.inserir_com_id(
                id(CARROSSEL),
                item("Meia-lua", "MLU", RegraFuracao::FerragemDeCanto(regra)),
            )
            .map(drop)
        })
        .unwrap_err();
    assert!(erro.to_string().contains("furos"), "{erro}");
}
