//! Porta de correr (formato v8): `TipoFrente::Correr`, `FolhasDeCorrer`, `RegraTrilho`,
//! `RegraFuracao::SemUsinagem` e `PadraoCorrer`: serde, "o que não existe não é gravado" e
//! validação.

mod comum;

use comum::*;
use modelo::*;

const TRILHO: u128 = 0x7101;
const ROLDANAS: u128 = 0x7102;
const FALTA: u128 = 999;

fn folhas(trilho: Option<u128>, roldanas: Option<u128>, n: usize) -> FolhasDeCorrer {
    FolhasDeCorrer {
        montagem: MontagemCorrer::Interna,
        larguras: vec![Tamanho::Proporcao(1); n],
        trilho: trilho.map(id),
        roldanas: roldanas.map(id),
    }
}

/// O exemplo com o trilho e as roldanas no catálogo e a frente da porta do balcão trocada por
/// `mexe`.
fn com_frente(mexe: impl FnOnce(&mut Frente)) -> Result<Projeto, Erro> {
    let mut p = exemplo();
    p.transacao("catálogo de correr", |tx| {
        tx.inserir_com_id(
            id(TRILHO),
            item("Trilho de correr", "TRI-2P", RegraFuracao::trilho()),
        )?;
        tx.inserir_com_id(
            id(ROLDANAS),
            item("Roldanas", "ROL", RegraFuracao::sem_usinagem()),
        )
        .map(drop)
    })
    .expect("itens");
    p.transacao("frente de correr", |tx| {
        tx.alterar(id::<Movel>(BALCAO), |m| {
            let f = &mut m.receita.as_mut().unwrap().trechos[0].frentes[0];
            f.tipo = TipoFrente::Correr;
            f.dobradica = None;
            f.pistao = None;
            f.correr = Some(folhas(Some(TRILHO), Some(ROLDANAS), 2));
            mexe(f);
        })
    })
    .map(|_| p)
}

#[test]
fn frente_de_correr_faz_ida_e_volta_no_json() {
    let p = com_frente(|_| {}).expect("válida");
    let texto = serde_json::to_string_pretty(&p).unwrap();
    assert!(texto.contains("\"correr\""), "{texto}");
    assert!(texto.contains("\"interna\""), "{texto}");
    let relido: Projeto = serde_json::from_str(&texto).unwrap();
    assert_eq!(relido, p);
    assert_eq!(serde_json::to_string_pretty(&relido).unwrap(), texto);
    // O tipo da frente é uma etiqueta sem dados.
    let f = serde_json::to_value(TipoFrente::Correr).unwrap();
    assert_eq!(f, serde_json::json!({"tipo": "correr"}));
}

#[test]
fn folhas_de_correr_com_largura_fixa_fazem_ida_e_volta() {
    let f = FolhasDeCorrer {
        montagem: MontagemCorrer::Externa,
        larguras: vec![Tamanho::Fixo(mm(720.0)), Tamanho::Proporcao(1)],
        trilho: Some(id(TRILHO)),
        roldanas: None,
    };
    let v = serde_json::to_value(&f).unwrap();
    assert_eq!(v["montagem"], "externa");
    assert_eq!(v["larguras"][0]["tipo"], "fixo");
    assert_eq!(serde_json::from_value::<FolhasDeCorrer>(v).unwrap(), f);
}

#[test]
fn frente_sem_correr_nao_grava_o_campo() {
    let texto = json(&exemplo());
    assert!(!texto.contains("\"correr\""), "{texto}");
    // Uma frente de antes do campo lê com `None` e grava de volta igual.
    let f = serde_json::json!({
        "no": 3, "cobre": [2], "tipo": {"tipo": "fixa"},
        "sobreposicao": "total", "dobradica": null, "puxador": null
    });
    let lida: Frente = serde_json::from_value(f.clone()).unwrap();
    assert_eq!(lida.correr, None);
    let volta = serde_json::to_value(&lida).unwrap();
    assert!(volta.get("correr").is_none());
}

#[test]
fn regra_do_trilho_faz_ida_e_volta_com_as_duas_fixacoes() {
    for fixacao in [FixacaoTrilho::default(), FixacaoTrilho::canal_inicial()] {
        let r = RegraTrilho {
            fixacao,
            ..RegraTrilho::default()
        };
        let regra = RegraFuracao::Trilho(r);
        let v = serde_json::to_value(&regra).unwrap();
        assert_eq!(v["modelo"], "trilho");
        assert!(v["fixacao"]["tipo"].is_string());
        assert_eq!(serde_json::from_value::<RegraFuracao>(v).unwrap(), regra);
    }
    let sem = serde_json::to_value(RegraFuracao::sem_usinagem()).unwrap();
    assert_eq!(sem, serde_json::json!({"modelo": "sem_usinagem"}));
    assert_eq!(
        serde_json::from_value::<RegraFuracao>(sem).unwrap(),
        RegraFuracao::SemUsinagem
    );
}

#[test]
fn valores_iniciais_do_trilho_e_eixos_dos_planos() {
    let r = RegraTrilho::default();
    assert_eq!(r.planos, 2);
    assert_eq!(r.distancia_entre_planos, mm(22.0));
    assert_eq!(r.largura, mm(45.0));
    assert_eq!(r.desconto_altura, mm(40.0));
    // Planos centrados na largura (22,5 do recuo), 11 mm para cada lado: o 0 é o de trás.
    assert_eq!(r.eixos_dos_planos(), vec![mm(33.5), mm(11.5)]);
    assert_eq!(r.plano_da_folha(0), 0);
    assert_eq!(r.plano_da_folha(3), 1);
    let tres = RegraTrilho {
        planos: 3,
        distancia_entre_planos: mm(20.0),
        largura: mm(60.0),
        recuo_frontal: mm(5.0),
        ..r
    };
    assert_eq!(tres.eixos_dos_planos(), vec![mm(55.0), mm(35.0), mm(15.0)]);
    assert_eq!(tres.plano_da_folha(5), 2);
}

#[test]
fn montagem_padrao_por_fora_e_gravada_e_por_dentro_nao() {
    // Arquivo anterior ao campo: o `correr` do padrão sem `montagem_padrao` abre por dentro.
    let mut p = PadraoConstrutivo::default();
    p.correr.sobreposicao_folhas = mm(25.0);
    let texto = serde_json::to_string(&p).unwrap();
    assert!(!texto.contains("montagem_padrao"), "{texto}");
    assert_eq!(
        serde_json::from_str::<PadraoConstrutivo>(&texto)
            .unwrap()
            .correr
            .montagem_padrao,
        MontagemCorrer::Interna
    );
    // Por fora, mesmo com o resto inicial, é diferente do inicial: é gravada e volta.
    let mut f = PadraoConstrutivo::default();
    f.correr.montagem_padrao = MontagemCorrer::Externa;
    assert!(!f.correr.e_inicial());
    let texto = serde_json::to_string(&f).unwrap();
    assert!(texto.contains("\"montagem_padrao\":\"externa\""), "{texto}");
    assert_eq!(
        serde_json::from_str::<PadraoConstrutivo>(&texto).unwrap(),
        f
    );
}

#[test]
fn padrao_de_correr_ausente_do_json_vale_o_inicial_e_o_inicial_nao_e_gravado() {
    let texto = serde_json::to_string(&PadraoConstrutivo::default()).unwrap();
    assert!(!texto.contains("correr"), "{texto}");
    let lido: PadraoConstrutivo = serde_json::from_str(&texto).unwrap();
    assert_eq!(lido.correr, PadraoCorrer::default());
    let c = PadraoCorrer::default();
    assert_eq!(c.sobreposicao_folhas, mm(20.0));
    assert_eq!(c.folga_lateral, mm(2.0));
    assert_eq!(c.folga_interior, mm(5.0));
    assert_eq!(c.folhas_padrao, 2);
    assert_eq!(c.montagem_padrao, MontagemCorrer::Interna);
    // Mudado, é gravado e volta.
    let mut p = PadraoConstrutivo::default();
    p.correr.sobreposicao_folhas = mm(25.0);
    let texto = serde_json::to_string(&p).unwrap();
    assert!(texto.contains("\"correr\""), "{texto}");
    assert_eq!(
        serde_json::from_str::<PadraoConstrutivo>(&texto).unwrap(),
        p
    );
}

#[test]
fn papel_e_tipos_de_ferragem_novos_tem_nome_e_json() {
    assert_eq!(Papel::PortaCorrer.descricao(), "Porta de correr");
    assert_eq!(
        serde_json::to_value(Papel::PortaCorrer).unwrap(),
        serde_json::json!({"tipo": "porta_correr"})
    );
    assert_eq!(TipoFerragem::Trilho.nome(), "trilho");
    assert_eq!(TipoFerragem::Roldana.nome(), "roldana");
    // A porta de correr fica depois dos papéis que já existiam: a ordem das chaves não muda.
    assert!(Papel::Fechamento < Papel::PortaCorrer);
    assert!(Papel::PortaCorrer < Papel::Outro(String::new()));
}

#[test]
fn validacao_aceita_a_frente_de_correr() {
    let p = com_frente(|_| {}).expect("válida");
    // De 2 a 6 folhas, com largura fixa.
    for n in [2, 6] {
        com_frente(|f| f.correr = Some(folhas(Some(TRILHO), None, n))).expect("limite");
    }
    // Sem trilho (o motor relata a pendência) também é válida.
    com_frente(|f| f.correr = Some(folhas(None, None, 2))).expect("sem trilho");
    drop(p);
}

#[test]
fn validacao_recusa_folhas_fora_do_limite() {
    for n in [1, 7] {
        let e = com_frente(|f| f.correr = Some(folhas(Some(TRILHO), None, n))).unwrap_err();
        assert!(
            matches!(e, Erro::FolhasForaDoLimite { quantidade, minimo: 2, maximo: 6, .. } if quantidade == n),
            "{e}"
        );
        assert!(e.to_string().contains("de 2 a 6"), "{e}");
    }
}

#[test]
fn validacao_recusa_correr_sem_dados_e_dados_em_outro_tipo() {
    let e = com_frente(|f| f.correr = None).unwrap_err();
    assert!(matches!(e, Erro::CorrerSemFolhas { .. }), "{e}");
    let e = com_frente(|f| f.tipo = TipoFrente::Fixa).unwrap_err();
    assert!(matches!(e, Erro::FolhasEmFrenteQueNaoCorre { .. }), "{e}");
}

#[test]
fn validacao_recusa_dobradica_e_pistao_em_correr() {
    let e = com_frente(|f| f.dobradica = Some(id(DOBRADICA))).unwrap_err();
    assert!(
        matches!(&e, Erro::FerragemDeAbrirEmCorrer { campo, .. } if campo == "dobradica"),
        "{e}"
    );
    let e = com_frente(|f| f.pistao = Some(id(PISTAO))).unwrap_err();
    assert!(
        matches!(&e, Erro::FerragemDeAbrirEmCorrer { campo, .. } if campo == "pistao"),
        "{e}"
    );
}

#[test]
fn validacao_recusa_trilho_e_roldanas_inexistentes() {
    let e = com_frente(|f| f.correr = Some(folhas(Some(FALTA), None, 2))).unwrap_err();
    assert!(
        matches!(&e, Erro::ReferenciaInexistente { campo, .. } if campo.ends_with("correr.trilho")),
        "{e}"
    );
    let e = com_frente(|f| f.correr = Some(folhas(Some(TRILHO), Some(FALTA), 2))).unwrap_err();
    assert!(
        matches!(&e, Erro::ReferenciaInexistente { campo, .. } if campo.ends_with("correr.roldanas")),
        "{e}"
    );
}

/// N6 da revisão: trilho ou roldanas com regra de furação de outro modelo são recusados pela
/// validação (e não só pelo motor), inclusive quando a regra do item muda depois de em uso.
#[test]
fn validacao_recusa_trilho_e_roldanas_de_regra_errada() {
    // Trilho que é uma dobradiça, trilho que é um kit de roldanas, roldanas que são um trilho.
    for (trilho, roldanas, campo) in [
        (DOBRADICA, None, "trilho"),
        (ROLDANAS, None, "trilho"),
        (TRILHO, Some(TRILHO), "roldanas"),
        (TRILHO, Some(DOBRADICA), "roldanas"),
    ] {
        let e = com_frente(|f| f.correr = Some(folhas(Some(trilho), roldanas, 2))).unwrap_err();
        assert!(
            matches!(&e, Erro::ItemDeCorrerDeOutraRegra { campo: c, .. } if c == campo),
            "{e}"
        );
        assert!(e.to_string().contains("não tem regra de"), "{e}");
    }
    // O item em uso como trilho não pode virar outro modelo.
    let mut p = com_frente(|_| {}).expect("válida");
    let e = p
        .transacao("trilho vira dobradiça", |tx| {
            tx.alterar(id::<ItemFerragem>(TRILHO), |i| {
                i.regra = RegraFuracao::dobradica_caneco();
            })
            .map(drop)
        })
        .unwrap_err();
    assert!(matches!(e, Erro::ItemDeCorrerDeOutraRegra { .. }), "{e}");
}

#[test]
fn trilho_em_uso_nao_pode_ser_removido() {
    let mut p = com_frente(|_| {}).unwrap();
    let antes = json(&p);
    let e = p
        .transacao("remover", |tx| {
            tx.remover(id::<ItemFerragem>(TRILHO)).map(drop)
        })
        .expect_err("a frente usa o trilho");
    assert!(
        matches!(&e, Erro::ObjetoReferenciado { campo, .. } if campo.ends_with("correr.trilho")),
        "{e}"
    );
    assert_eq!(json(&p), antes);
}

fn com_regra(regra: RegraFuracao) -> Result<Projeto, Erro> {
    let mut p = exemplo();
    p.transacao("trilho", |tx| {
        tx.inserir_com_id(id(TRILHO), item("Trilho", "TRI", regra))
            .map(drop)
    })
    .map(|_| p)
}

fn trilho(muda: impl FnOnce(&mut RegraTrilho)) -> RegraFuracao {
    let mut r = RegraTrilho::default();
    muda(&mut r);
    RegraFuracao::Trilho(r)
}

#[test]
fn validacao_da_regra_do_trilho() {
    com_regra(RegraFuracao::trilho()).expect("inicial");
    com_regra(trilho(|r| r.fixacao = FixacaoTrilho::canal_inicial())).expect("canal");
    com_regra(RegraFuracao::sem_usinagem()).expect("sem usinagem");
    for planos in [1, 5] {
        let e = com_regra(trilho(|r| r.planos = planos)).unwrap_err();
        assert!(
            matches!(&e, Erro::ForaDaFaixa { campo, minimo, maximo, .. }
                if campo.ends_with("regra.planos") && *minimo == 2.0 && *maximo == 4.0),
            "{e}"
        );
    }
    // Largura menor que (planos − 1) · distância.
    let e = com_regra(trilho(|r| r.largura = mm(21.0))).unwrap_err();
    assert!(matches!(e, Erro::LarguraDoTrilhoPequena { .. }), "{e}");
    com_regra(trilho(|r| r.largura = mm(22.0))).expect("na medida");
    // Medidas negativas e não positivas.
    for muda in [
        (|r: &mut RegraTrilho| r.recuo_frontal = mm(-1.0)) as fn(&mut RegraTrilho),
        |r| r.desconto_altura = mm(-1.0),
        |r| r.comprimento_desconto = mm(-1.0),
        |r| r.distancia_entre_planos = mm(-1.0),
    ] {
        let e = com_regra(trilho(muda)).unwrap_err();
        assert!(matches!(e, Erro::MedidaNegativa { .. }), "{e}");
    }
    let e = com_regra(trilho(|r| {
        r.fixacao = FixacaoTrilho::Parafusos {
            diametro: mm(3.0),
            profundidade: mm(10.0),
            distancia_pontas: mm(50.0),
            espacamento_maximo: Medida::ZERO,
        }
    }))
    .unwrap_err();
    assert!(
        matches!(&e, Erro::MedidaNaoPositiva { campo, .. } if campo.ends_with("fixacao.espacamento_maximo")),
        "{e}"
    );
    let e = com_regra(trilho(|r| {
        r.fixacao = FixacaoTrilho::Canal {
            largura: Medida::ZERO,
            profundidade: mm(8.0),
        }
    }))
    .unwrap_err();
    assert!(
        matches!(&e, Erro::MedidaNaoPositiva { campo, .. } if campo.ends_with("fixacao.largura")),
        "{e}"
    );
}

#[test]
fn validacao_do_padrao_de_correr() {
    let com = |muda: fn(&mut PadraoCorrer)| {
        let mut p = exemplo();
        p.transacao("padrão", |tx| {
            tx.alterar(id::<Movel>(BALCAO), |m| {
                muda(&mut m.receita.as_mut().unwrap().padrao.correr);
            })
        })
        .map(|_| p)
    };
    com(|c| c.sobreposicao_folhas = mm(30.0)).expect("válido");
    for muda in [
        (|c: &mut PadraoCorrer| c.sobreposicao_folhas = mm(-1.0)) as fn(&mut PadraoCorrer),
        |c| c.folga_lateral = mm(-1.0),
        |c| c.folga_interior = mm(-1.0),
    ] {
        let e = com(muda).unwrap_err();
        assert!(matches!(e, Erro::MedidaNegativa { .. }), "{e}");
    }
    for n in [1, 7] {
        let e = match n {
            1 => com(|c| c.folhas_padrao = 1),
            _ => com(|c| c.folhas_padrao = 7),
        }
        .unwrap_err();
        assert!(
            matches!(&e, Erro::ForaDaFaixa { campo, .. } if campo.ends_with("correr.folhas_padrao")),
            "{e}"
        );
    }
}
