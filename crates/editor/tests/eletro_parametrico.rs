//! Eletrodoméstico gerado por código na sessão (PR 5): inserir pela receita em um passo de desfazer,
//! alterar a receita trocando o GLB com as costas no lugar, sem mudança não faz passo, a vista acha a
//! cena depois de desfazer, e a troca de arquivo tira a receita.

use editor::{ErroImportar, Item, Sessao};
use importador::recursos::SemRecursos;
use modelo::{
    AcabamentoDoObjeto, Id, ObjetoMalha, ObjetoParametrico, PontoPlanta, PortasDaGeladeira,
    TipoParametrico,
};
use vista3d::ReferenciaObjeto;

fn geladeira() -> ObjetoParametrico {
    objetos::padrao(&TipoParametrico::Geladeira {
        portas: PortasDaGeladeira::Duplex,
    })
}

/// Caixa do objeto na cena (mm, no mundo), pelo id da malha.
fn caixa_na_cena(s: &mut Sessao, malha: Id<ObjetoMalha>) -> ([f64; 3], [f64; 3]) {
    let cena = s.cena();
    let o = cena
        .objetos
        .iter()
        .find(|o| o.referencia == ReferenciaObjeto::Decoracao { malha })
        .expect("decoração na cena");
    (o.caixa.min, o.caixa.max)
}

#[test]
fn inserir_cria_o_objeto_com_receita_nome_e_base_num_passo_so() {
    let mut s = Sessao::nova();
    let id = s
        .inserir_objeto_parametrico(geladeira(), None)
        .expect("insere a geladeira");
    assert_eq!(s.objeto_parametrico(id), Some(geladeira()));
    let objeto = s.projeto().obter(id).unwrap();
    assert_eq!(objeto.nome, "Geladeira duplex");
    assert_eq!(objeto.posicao.translacao[2], 0.0, "geladeira tem base 0");
    assert_eq!(s.projeto().recursos().len(), 1);
    assert!(s.mensagem().contains("Geladeira duplex"));
    s.projeto().validar().unwrap();

    // Um desfazer tira o objeto e o recurso: foi um passo só.
    let nome = s.desfazer().expect("há um passo");
    assert_eq!(nome, "Inserir Geladeira duplex");
    assert_eq!(s.projeto().malhas().len(), 0);
    assert_eq!(s.projeto().recursos().len(), 0);
}

#[test]
fn forno_entra_na_base_do_tipo() {
    let mut s = Sessao::nova();
    let forno = objetos::padrao(&TipoParametrico::Forno);
    let id = s.inserir_objeto_parametrico(forno, None).unwrap();
    assert_eq!(s.projeto().obter(id).unwrap().posicao.translacao[2], 800.0);
}

#[test]
fn inserir_com_posicao_poe_o_centro_na_planta() {
    let mut s = Sessao::nova();
    let id = s
        .inserir_objeto_parametrico(
            geladeira(),
            Some(PontoPlanta {
                x: 1500.0,
                y: -900.0,
            }),
        )
        .unwrap();
    let (min, max) = caixa_na_cena(&mut s, id);
    assert!(((min[0] + max[0]) / 2.0 - 1500.0).abs() < 0.01);
    assert!(((min[1] + max[1]) / 2.0 + 900.0).abs() < 0.01);
    assert!((max[0] - min[0] - 700.0).abs() < 0.01, "a caixa é a medida");
}

#[test]
fn alterar_troca_a_medida_e_as_costas_ficam_no_lugar() {
    let mut s = Sessao::nova();
    let id = s
        .inserir_objeto_parametrico(geladeira(), Some(PontoPlanta { x: 0.0, y: 0.0 }))
        .unwrap();
    // A parte de trás (+Y) fica onde está; a geladeira fica mais funda (P 700 → 900).
    let (antes_min, antes_max) = caixa_na_cena(&mut s, id);
    let mais_funda = ObjetoParametrico {
        medida_mm: [700.0, 900.0, 1850.0],
        ..geladeira()
    };
    s.alterar_objeto_parametrico(id, mais_funda)
        .expect("altera");
    assert_eq!(s.objeto_parametrico(id), Some(mais_funda));
    let (depois_min, depois_max) = caixa_na_cena(&mut s, id);
    assert!(
        (depois_max[1] - antes_max[1]).abs() < 0.01,
        "as costas não se movem"
    );
    assert!(
        (depois_min[1] - (antes_min[1] - 200.0)).abs() < 0.01,
        "a frente vai 200 mm para a frente"
    );
    assert!(
        (depois_max[0] - depois_min[0] - 700.0).abs() < 0.01,
        "a largura não muda"
    );
    assert_eq!(
        s.projeto().obter(id).unwrap().nome,
        "Geladeira duplex",
        "o nome automático segue"
    );
    s.projeto().validar().unwrap();
}

#[test]
fn alterar_com_o_objeto_girado_mantem_o_ponto_das_costas() {
    let mut s = Sessao::nova();
    let id = s
        .inserir_objeto_parametrico(geladeira(), Some(PontoPlanta { x: 300.0, y: 200.0 }))
        .unwrap();
    s.girar_decoracao_ativa(37.0)
        .expect("gira o objeto selecionado");
    let antes = s.projeto().obter(id).unwrap().posicao;
    let costas = |t: &modelo::Transformacao, p: f64| t.aplicar([0.0, p / 2.0, 0.0]);
    let ponto_antes = costas(&antes, 700.0);
    let mais_funda = ObjetoParametrico {
        medida_mm: [700.0, 900.0, 1850.0],
        ..geladeira()
    };
    s.alterar_objeto_parametrico(id, mais_funda).unwrap();
    let depois = s.projeto().obter(id).unwrap().posicao;
    let ponto_depois = costas(&depois, 900.0);
    for k in 0..3 {
        assert!((ponto_antes[k] - ponto_depois[k]).abs() < 1e-6, "eixo {k}");
    }
}

#[test]
fn receita_igual_nao_faz_passo() {
    let mut s = Sessao::nova();
    let id = s.inserir_objeto_parametrico(geladeira(), None).unwrap();
    s.alterar_objeto_parametrico(id, geladeira())
        .expect("sem mudança é Ok");
    // O único passo é a inserção.
    assert_eq!(s.desfazer().as_deref(), Some("Inserir Geladeira duplex"));
    assert_eq!(s.projeto().malhas().len(), 0);
}

#[test]
fn alterar_acabamento_troca_o_recurso_e_desfazer_volta_com_a_cena() {
    let mut s = Sessao::nova();
    let id = s.inserir_objeto_parametrico(geladeira(), None).unwrap();
    let recurso_antigo = s.projeto().obter(id).unwrap().recurso;
    let (antes_min, antes_max) = caixa_na_cena(&mut s, id);
    let branca = ObjetoParametrico {
        acabamento: AcabamentoDoObjeto::Branco,
        ..geladeira()
    };
    s.alterar_objeto_parametrico(id, branca).unwrap();
    assert_ne!(
        s.projeto().obter(id).unwrap().recurso,
        recurso_antigo,
        "o GLB mudou"
    );
    assert_eq!(s.projeto().recursos().len(), 1, "o recurso antigo saiu");
    assert_eq!(s.desfazer().as_deref(), Some("Alterar Geladeira duplex"));
    assert_eq!(s.objeto_parametrico(id), Some(geladeira()));
    assert_eq!(s.projeto().obter(id).unwrap().recurso, recurso_antigo);
    // A vista acha a cena do recurso antigo depois de desfazer.
    let (depois_min, depois_max) = caixa_na_cena(&mut s, id);
    for k in 0..3 {
        assert!((antes_min[k] - depois_min[k]).abs() < 0.01);
        assert!((antes_max[k] - depois_max[k]).abs() < 0.01);
    }
    s.refazer().expect("refaz a alteração");
    assert_eq!(
        s.objeto_parametrico(id).unwrap().acabamento,
        AcabamentoDoObjeto::Branco
    );
}

#[test]
fn alterar_recusa_decoracao_comum_e_receita_invalida_sem_mudar_nada() {
    let mut s = Sessao::nova();
    let glb = objetos::gerar_glb(&geladeira()).unwrap();
    let comum = s
        .importar_decoracao(&glb, "comum.glb", &SemRecursos)
        .unwrap();
    assert_eq!(s.objeto_parametrico(comum), None);
    let antes = s.projeto().clone();
    let erro = s
        .alterar_objeto_parametrico(comum, geladeira())
        .unwrap_err();
    assert!(matches!(erro, ErroImportar::Eletrodomestico(_)), "{erro}");
    assert_eq!(*s.projeto(), antes);

    let id = s.inserir_objeto_parametrico(geladeira(), None).unwrap();
    let antes = s.projeto().clone();
    let mut ruim = geladeira();
    ruim.medida_mm[0] = f64::NAN;
    assert!(s.alterar_objeto_parametrico(id, ruim).is_err());
    assert_eq!(*s.projeto(), antes, "valor inválido: nada muda");
}

#[test]
fn projeto_so_para_leitura_recusa_inserir_e_alterar() {
    let mut s = Sessao::nova();
    let id = s.inserir_objeto_parametrico(geladeira(), None).unwrap();
    s.definir_somente_leitura(true);
    assert!(matches!(
        s.inserir_objeto_parametrico(geladeira(), None),
        Err(ErroImportar::SomenteLeitura)
    ));
    let outra = ObjetoParametrico {
        medida_mm: [800.0, 700.0, 1850.0],
        ..geladeira()
    };
    assert!(matches!(
        s.alterar_objeto_parametrico(id, outra),
        Err(ErroImportar::SomenteLeitura)
    ));
    assert_eq!(
        s.objeto_parametrico(id),
        Some(geladeira()),
        "a leitura segue"
    );
}

#[test]
fn trocar_o_recurso_tira_a_receita() {
    let mut s = Sessao::nova();
    let a = s.inserir_objeto_parametrico(geladeira(), None).unwrap();
    let outra = objetos::padrao(&TipoParametrico::Forno);
    let b = s.inserir_objeto_parametrico(outra, None).unwrap();
    let recurso_b = s.projeto().obter(b).unwrap().recurso;
    s.trocar_recurso(a, recurso_b, None)
        .expect("troca o recurso");
    assert_eq!(
        s.objeto_parametrico(a),
        None,
        "a malha deixou de ser a gerada"
    );
    assert_eq!(s.objeto_parametrico(b), Some(outra), "o outro segue");
}

#[test]
fn trocar_por_arquivo_importado_tira_a_receita() {
    use editor::importacao::ComoEntra;
    let mut s = Sessao::nova();
    let id = s.inserir_objeto_parametrico(geladeira(), None).unwrap();
    let outro = objetos::gerar_glb(&objetos::padrao(&TipoParametrico::LavaLoucas)).unwrap();
    let importacao = s
        .preparar_importacao(&outro, "lava.glb", &SemRecursos)
        .expect("lê o arquivo");
    s.trocar_por_arquivo_importado(id, &importacao, ComoEntra::Decoracao)
        .expect("troca o arquivo do bloco");
    assert_eq!(
        s.objeto_parametrico(id),
        None,
        "o arquivo trocado não é o gerado"
    );
    s.projeto().validar().unwrap();
}

fn fogao() -> ObjetoParametrico {
    objetos::padrao(&TipoParametrico::Fogao { bocas: 4 })
}

#[test]
fn alterar_devolve_a_selecao_ao_mesmo_objeto_em_cada_alteracao() {
    // A bandeja só aparece com o objeto selecionado: depois de cada alteração ele segue sendo a
    // seleção (a malha provisória da importação não pode ficar no lugar dele).
    let mut s = Sessao::nova();
    let id = s.inserir_objeto_parametrico(fogao(), None).unwrap();
    let so_o_objeto = vec![Item::Decoracao(id)];
    assert_eq!(s.selecao().itens().collect::<Vec<_>>(), so_o_objeto);

    let mais_larga = ObjetoParametrico {
        medida_mm: [560.0, 610.0, 880.0],
        ..fogao()
    };
    s.alterar_objeto_parametrico(id, mais_larga).unwrap();
    assert_eq!(s.selecao().itens().collect::<Vec<_>>(), so_o_objeto);

    let mais_alto = ObjetoParametrico {
        medida_mm: [560.0, 610.0, 900.0],
        ..mais_larga
    };
    s.alterar_objeto_parametrico(id, mais_alto).unwrap();
    assert_eq!(s.selecao().itens().collect::<Vec<_>>(), so_o_objeto);
    assert_eq!(s.objeto_parametrico(id), Some(mais_alto));
}

#[test]
fn mudar_a_altura_do_cooktop_deixa_o_vidro_no_lugar() {
    // Indução de 100 mm, base 808 (vidro de 92 a 98 acima dela, assentado em 900). Com 120 mm, o
    // vidro continua em 900 e o topo continua em 908: o que muda é o corpo embaixo.
    let mut s = Sessao::nova();
    let induc = objetos::padrao(&TipoParametrico::Cooktop {
        bocas: 4,
        inducao: true,
    });
    let id = s.inserir_objeto_parametrico(induc, None).unwrap();
    assert_eq!(s.projeto().obter(id).unwrap().posicao.translacao[2], 808.0);
    assert!(
        s.mensagem().contains("base a 808 mm do piso"),
        "{}",
        s.mensagem()
    );

    let mais_alto = ObjetoParametrico {
        medida_mm: [590.0, 510.0, 120.0],
        ..induc
    };
    s.alterar_objeto_parametrico(id, mais_alto).unwrap();
    let base = s.projeto().obter(id).unwrap().posicao.translacao[2];
    assert_eq!(base, 788.0);
    assert_eq!(
        base + objetos::recuo_do_tampo_mm(&mais_alto),
        900.0,
        "o vidro no lugar"
    );
    assert_eq!(base + mais_alto.medida_mm[2], 908.0, "o topo no lugar");
    assert_eq!(
        s.selecao().itens().collect::<Vec<_>>(),
        vec![Item::Decoracao(id)]
    );
}

#[test]
fn cooktop_a_gas_entra_com_a_base_do_vidro_em_900() {
    let mut s = Sessao::nova();
    let gas = objetos::padrao(&TipoParametrico::Cooktop {
        bocas: 4,
        inducao: false,
    });
    let id = s.inserir_objeto_parametrico(gas, None).unwrap();
    assert_eq!(s.projeto().obter(id).unwrap().posicao.translacao[2], 850.0);
    assert!(
        s.mensagem().contains("base a 850 mm do piso"),
        "{}",
        s.mensagem()
    );
}

#[test]
fn receita_sobrevive_a_salvar_fechar_abrir_e_desfazer() {
    // Salvar: o projeto vai a JSON e os recursos, como no arquivo. Fechar e abrir: a sessão nova
    // acha a cena do GLB, a receita segue, e alterar, desfazer e refazer funcionam nela.
    let mut s = Sessao::nova();
    let id = s
        .inserir_objeto_parametrico(geladeira(), Some(PontoPlanta { x: 0.0, y: 0.0 }))
        .unwrap();
    let alta = ObjetoParametrico {
        medida_mm: [700.0, 700.0, 1700.0],
        ..geladeira()
    };
    s.alterar_objeto_parametrico(id, alta).unwrap();

    let json = serde_json::to_string(s.projeto()).unwrap();
    let projeto: modelo::Projeto = serde_json::from_str(&json).unwrap();
    let recursos: std::collections::BTreeMap<String, Vec<u8>> = s
        .arquivos_dos_recursos()
        .iter()
        .map(|(hash, a)| {
            (
                format!("{hash}.{}", a.extensao_no_arquivo()),
                a.conteudo_no_arquivo().into_owned(),
            )
        })
        .collect();
    let (mut aberta, avisos) = Sessao::de_arquivo(projeto, &recursos);
    assert!(avisos.is_empty(), "{avisos:?}");
    assert_eq!(aberta.objeto_parametrico(id), Some(alta));
    let (min, max) = caixa_na_cena(&mut aberta, id);
    assert!(
        (max[2] - min[2] - 1700.0).abs() < 0.01,
        "a cena do GLB está lá"
    );

    let mais_baixa = ObjetoParametrico {
        medida_mm: [700.0, 700.0, 1600.0],
        ..geladeira()
    };
    aberta.alterar_objeto_parametrico(id, mais_baixa).unwrap();
    assert_eq!(
        aberta.desfazer().as_deref(),
        Some("Alterar Geladeira duplex")
    );
    assert_eq!(aberta.objeto_parametrico(id), Some(alta));
    let (min, max) = caixa_na_cena(&mut aberta, id);
    assert!(
        (max[2] - min[2] - 1700.0).abs() < 0.01,
        "depois de desfazer a cena é a de 1.700"
    );
    assert!(aberta.refazer().is_some());
    assert_eq!(aberta.objeto_parametrico(id), Some(mais_baixa));
    aberta.projeto().validar().unwrap();
}

#[test]
fn mensagem_da_base_usa_virgula_e_sem_casas_inuteis() {
    // Cooktop a gás de 70,1 mm: a base é 900 - (70,1 - 45) = 874,9 mm, escrita com vírgula.
    let mut s = Sessao::nova();
    let mut cooktop = objetos::padrao(&TipoParametrico::Cooktop {
        bocas: 4,
        inducao: false,
    });
    cooktop.medida_mm[2] = 70.1;
    s.inserir_objeto_parametrico(cooktop, None)
        .expect("insere o cooktop");
    assert!(
        s.mensagem().contains("base a 874,9 mm do piso"),
        "mensagem: {}",
        s.mensagem()
    );
}

/// A base do objeto (mm do piso), que é a altura da translação dele no eixo Z.
fn base_de(s: &Sessao, id: Id<ObjetoMalha>) -> f64 {
    s.projeto().obter(id).unwrap().posicao.translacao[2]
}

#[test]
fn trocar_a_variante_do_tanque_leva_a_cuba_a_base_do_novo_tipo() {
    // Com coluna a cuba está no piso (base 0); sem coluna, o tipo pede 500 mm. Trocar nos dois
    // sentidos põe a cuba na base do tipo novo.
    let mut s = Sessao::nova();
    let com = objetos::padrao(&TipoParametrico::Tanque { com_coluna: true });
    let sem = objetos::padrao(&TipoParametrico::Tanque { com_coluna: false });
    let id = s.inserir_objeto_parametrico(com, None).unwrap();
    assert_eq!(base_de(&s, id), 0.0);
    s.alterar_objeto_parametrico(id, sem).unwrap();
    assert_eq!(base_de(&s, id), 500.0, "sem coluna: a cuba vai a 500 mm");
    s.alterar_objeto_parametrico(id, com).unwrap();
    assert_eq!(base_de(&s, id), 0.0, "com coluna: a cuba volta ao piso");
    s.projeto().validar().unwrap();
}

#[test]
fn trocar_a_variante_da_tv_leva_a_tela_a_base_do_novo_tipo() {
    // TV com pé: base 500. Na parede: base 1000. E de volta.
    let mut s = Sessao::nova();
    let com_pe = objetos::padrao(&TipoParametrico::Televisor { com_pe: true });
    let na_parede = objetos::padrao(&TipoParametrico::Televisor { com_pe: false });
    let id = s.inserir_objeto_parametrico(com_pe, None).unwrap();
    assert_eq!(base_de(&s, id), 500.0);
    s.alterar_objeto_parametrico(id, na_parede).unwrap();
    assert_eq!(base_de(&s, id), 1000.0, "na parede: a base vai a 1000 mm");
    s.alterar_objeto_parametrico(id, com_pe).unwrap();
    assert_eq!(base_de(&s, id), 500.0, "com pé: a base volta a 500 mm");
}

#[test]
fn base_mexida_a_mao_fica_na_troca_de_variante() {
    // Quem mexeu na altura do objeto mantém a altura ao trocar a variante.
    let mut s = Sessao::nova();
    let com = objetos::padrao(&TipoParametrico::Tanque { com_coluna: true });
    let sem = objetos::padrao(&TipoParametrico::Tanque { com_coluna: false });
    let id = s.inserir_objeto_parametrico(com, None).unwrap();
    s.posicionar_decoracao(id, 0.0, 0.0, 300.0, 0.0).unwrap();
    assert_eq!(base_de(&s, id), 300.0);
    s.alterar_objeto_parametrico(id, sem).unwrap();
    assert_eq!(base_de(&s, id), 300.0, "a altura que a pessoa pôs fica");
}

#[test]
fn pia_entra_com_a_borda_no_tampo_e_ao_mudar_a_altura_ela_segue() {
    // M8: na sessão (não só na função) a borda da pia assenta no tampo, a 900 mm: a base é 900 − recuo,
    // e a borda (10 mm no alto) fica de 900 a 910. Mudar a altura move a base, e a borda continua em 900.
    let mut s = Sessao::nova();
    let pia = objetos::padrao(&TipoParametrico::PiaDeCozinha { duas_cubas: false });
    let id = s.inserir_objeto_parametrico(pia, None).unwrap();
    let base = s.projeto().obter(id).unwrap().posicao.translacao[2];
    assert_eq!(base, 730.0, "a base da pia de 180 mm: 900 − 170");
    assert_eq!(
        base + pia.medida_mm[2] - 10.0,
        900.0,
        "a borda assenta no tampo"
    );
    let mais_alta = ObjetoParametrico {
        medida_mm: [560.0, 430.0, 220.0],
        ..pia
    };
    s.alterar_objeto_parametrico(id, mais_alta).unwrap();
    let base = s.projeto().obter(id).unwrap().posicao.translacao[2];
    assert_eq!(base, 690.0, "a base desce com a altura: 900 − 210");
    assert_eq!(base + mais_alta.medida_mm[2] - 10.0, 900.0);
}

#[test]
fn alterar_a_medida_tira_o_credito_do_acervo_porque_a_malha_passa_a_ser_a_gerada() {
    let mut s = Sessao::nova();
    let id = s
        .inserir_objeto_parametrico(geladeira(), Some(PontoPlanta { x: 0.0, y: 0.0 }))
        .unwrap();
    // Objeto com crédito (o caso de um arquivo que traz receita e crédito juntos).
    let mut projeto = s.projeto().clone();
    projeto
        .transacao("Crédito de teste", |tx| {
            tx.alterar(id, |m| {
                m.credito = Some(modelo::CreditoDoObjeto {
                    titulo: "Geladeira original".into(),
                    autor: "Maria de Teste".into(),
                    url: "https://exemplo.org/geladeira".into(),
                    licenca: "CC-BY-4.0".into(),
                    alterado: "malha sem mudança".into(),
                    fonte: "Exemplo".into(),
                    aviso: None,
                });
            })?;
            Ok(())
        })
        .expect("crédito de teste");
    let mut s = Sessao::com_projeto(projeto);
    let mais_funda = ObjetoParametrico {
        medida_mm: [700.0, 900.0, 1850.0],
        ..geladeira()
    };
    s.alterar_objeto_parametrico(id, mais_funda)
        .expect("altera a medida");
    assert_eq!(
        s.projeto().obter(id).and_then(|o| o.credito.clone()),
        None,
        "a malha agora é a gerada: o crédito do acervo sai"
    );
    s.projeto().validar().unwrap();
}
