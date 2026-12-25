//! Vistas nomeadas e pranchas (CAD 2D, etapa 6A): validação, hostis, desfazer e refazer de cada
//! operação, apagar em cascata, janela com vista solta e valores automáticos do carimbo.

mod comum;

use comum::completo::exemplo_completo;
use comum::v5::*;
use comum::*;
use modelo::*;
use proptest::prelude::*;

// ---- Auxiliares ----------------------------------------------------------------------------

fn vista_planta() -> DefinicaoDeVista {
    DefinicaoDeVista::nova(
        "Planta",
        EscalaDaVista::PADRAO,
        TipoDaVista::Planta {
            escopo: EscopoDaVista::Nivel { nivel: None },
        },
    )
}

fn prancha(numero: u32) -> Prancha {
    Prancha::nova(
        format!("Prancha {numero}"),
        numero,
        FormatoDaPrancha::A3_PAISAGEM,
    )
}

/// Roda a transação e confere que, se ela falhou, o projeto ficou idêntico.
fn recusa(p: &mut Projeto, f: impl FnOnce(&mut Tx<'_>) -> Result<(), Erro>) -> Erro {
    let antes = p.clone();
    let erro = p.transacao("recusada", f).expect_err("devia ser recusada");
    assert_eq!(*p, antes, "a transação recusada não pode deixar rastro");
    erro
}

fn motivo_do_texto(erro: &Erro) -> &'static str {
    match erro {
        Erro::TextoInvalido { motivo, .. } => motivo,
        outro => panic!("não é TextoInvalido: {outro:?}"),
    }
}

// ---- Criar e consultar ---------------------------------------------------------------------

#[test]
fn criar_vista_prancha_e_desenhos() {
    let mut p = exemplo_completo();
    let ((vista, prancha_id, desenho_vista, desenho_prancha), _) = p
        .transacao("criar", |tx| {
            let v = tx.inserir(vista_planta());
            let dv = tx.garantir_desenho_da_vista(v)?;
            let pr = tx.criar_prancha(prancha(1))?;
            let dp = tx.garantir_desenho_da_prancha(pr)?;
            // Idempotente: pedir de novo devolve o mesmo.
            assert_eq!(tx.garantir_desenho_da_vista(v)?, dv);
            assert_eq!(tx.garantir_desenho_da_prancha(pr)?, dp);
            Ok((v, pr, dv, dp))
        })
        .unwrap();
    p.validar().unwrap();
    assert_eq!(p.vista().desenho_da_vista(vista).unwrap().0, desenho_vista);
    assert_eq!(
        p.vista().desenho_da_prancha(prancha_id).unwrap().0,
        desenho_prancha
    );
    let d = p.obter(desenho_prancha).unwrap();
    assert_eq!(d.documento.folhas.len(), 1);
    assert_eq!(d.documento.folhas[0].nome, "Prancha 1");
    assert_eq!(d.documento.folha_ativa, Some(0));
    assert!(d.documento.folhas[0].entidades.is_empty());
    assert_eq!(p.vista().proximo_numero_de_prancha(), 2);
}

#[test]
fn garantir_desenho_de_vista_ou_prancha_inexistente_falha() {
    let mut p = exemplo_completo();
    let e = recusa(&mut p, |tx| {
        tx.garantir_desenho_da_vista(id(1))?;
        Ok(())
    });
    assert!(matches!(e, Erro::ObjetoInexistente { .. }), "{e}");
    let e = recusa(&mut p, |tx| {
        tx.garantir_desenho_da_prancha(id(1))?;
        Ok(())
    });
    assert!(matches!(e, Erro::ObjetoInexistente { .. }), "{e}");
}

#[test]
fn pranchas_em_ordem_de_numero() {
    let mut p = exemplo_completo();
    p.transacao("criar", |tx| {
        tx.inserir_com_id(id(1), prancha(30))?;
        tx.inserir_com_id(id(2), prancha(5))?;
        tx.inserir_com_id(id(3), prancha(12))?;
        Ok(())
    })
    .unwrap();
    let numeros: Vec<u32> = p
        .vista()
        .pranchas_em_ordem()
        .iter()
        .map(|(_, pr)| pr.numero)
        .collect();
    assert_eq!(numeros, vec![5, 12, 30]);
    assert_eq!(p.vista().proximo_numero_de_prancha(), 31);
}

// ---- Validação ------------------------------------------------------------------------------

#[test]
fn nome_de_vista_e_de_prancha_vazio_ou_sujo_e_recusado() {
    let mut p = exemplo_completo();
    for (nome, motivo) in [
        ("", "está vazio"),
        ("   \t ", "está vazio"),
        ("com\nquebra", "tem caractere de controle"),
        ("com\0nulo", "tem caractere de controle"),
        ("com\u{7f}del", "tem caractere de controle"),
    ] {
        let mut v = vista_planta();
        v.nome = nome.into();
        let e = recusa(&mut p, |tx| {
            tx.inserir(v);
            Ok(())
        });
        assert_eq!(motivo_do_texto(&e), motivo, "{nome:?}");
        let mut pr = prancha(1);
        pr.nome = nome.into();
        let e = recusa(&mut p, |tx| {
            tx.inserir(pr);
            Ok(())
        });
        assert_eq!(motivo_do_texto(&e), motivo, "{nome:?}");
    }
    // O limite é de caracteres, não de bytes: 200 letras com acento passam, 201 não.
    let mut v = vista_planta();
    v.nome = "ç".repeat(MAX_CARACTERES_DO_NOME);
    p.transacao("ok", |tx| {
        tx.inserir(v);
        Ok(())
    })
    .unwrap();
    let mut v = vista_planta();
    v.nome = "a".repeat(MAX_CARACTERES_DO_NOME + 1);
    let e = recusa(&mut p, |tx| {
        tx.inserir(v);
        Ok(())
    });
    assert_eq!(motivo_do_texto(&e), "passa do máximo de caracteres");
}

#[test]
fn numero_de_prancha_zero_ou_repetido_e_recusado() {
    let mut p = exemplo_completo();
    let e = recusa(&mut p, |tx| {
        tx.inserir(prancha(0));
        Ok(())
    });
    assert!(
        matches!(e, Erro::ForaDaFaixa { ref campo, .. } if campo == "numero"),
        "{e}"
    );
    p.transacao("uma", |tx| {
        tx.inserir(prancha(7));
        Ok(())
    })
    .unwrap();
    let e = recusa(&mut p, |tx| {
        tx.inserir(prancha(7));
        Ok(())
    });
    assert!(
        matches!(e, Erro::ElementoRepetido { ref campo, .. } if campo == "numero"),
        "{e}"
    );
    // Trocar os números de duas pranchas na mesma transação é permitido (só o fim é validado).
    p.transacao("outra", |tx| {
        tx.inserir_com_id(id(9), prancha(8))?;
        Ok(())
    })
    .unwrap();
    let todas: Vec<Id<Prancha>> = p.pranchas().ids().collect();
    p.transacao("trocar", |tx| {
        tx.alterar(todas[0], |a| a.numero = 8)?;
        tx.alterar(todas[1], |a| a.numero = 7)?;
        Ok(())
    })
    .unwrap();
}

#[test]
fn id_repetido_ao_inserir_e_recusado() {
    let mut p = exemplo_completo();
    p.transacao("uma", |tx| {
        tx.inserir_com_id(id(1), vista_planta())?;
        tx.inserir_com_id(id(1), prancha(1))?; // outra tabela: pode o mesmo UUID
        Ok(())
    })
    .unwrap();
    let e = recusa(&mut p, |tx| tx.inserir_com_id(id(1), vista_planta()));
    assert!(matches!(e, Erro::IdRepetido { .. }), "{e}");
    let e = recusa(&mut p, |tx| tx.inserir_com_id(id(1), prancha(2)));
    assert!(matches!(e, Erro::IdRepetido { .. }), "{e}");
}

#[test]
fn folha_gigante_ou_minuscula_e_recusada_com_o_limite_documentado() {
    assert_eq!(PAPEL_LADO_MAXIMO, 5_000.0);
    assert_eq!(PAPEL_LADO_MINIMO, 50.0);
    let mut p = exemplo_completo();
    // No limite passa.
    for (l, a) in [(5_000.0, 5_000.0), (50.0, 50.0), (297.0, 4999.5)] {
        let mut pr = prancha(1);
        pr.formato = FormatoDaPrancha::Personalizado {
            largura: l,
            altura: a,
        };
        pr.margens = MargensDaPrancha {
            esquerda: 5.0,
            direita: 5.0,
            superior: 5.0,
            inferior: 5.0,
        };
        let (id_pr, _) = p
            .transacao("limite", |tx| Ok(tx.inserir(pr)))
            .unwrap_or_else(|e| panic!("{l} x {a}: {e}"));
        p.transacao("apaga", |tx| tx.remover(id_pr).map(|_| ()))
            .unwrap();
    }
    for (l, a) in [
        (5_000.1, 300.0),
        (300.0, 5_000.1),
        (1e9, 1e9),
        (f64::MAX, 100.0),
        (49.9, 100.0),
        (100.0, 0.0),
        (-100.0, 100.0),
        (f64::NAN, 100.0),
        (100.0, f64::INFINITY),
    ] {
        let mut pr = prancha(1);
        pr.formato = FormatoDaPrancha::Personalizado {
            largura: l,
            altura: a,
        };
        let e = recusa(&mut p, |tx| {
            tx.inserir(pr);
            Ok(())
        });
        assert!(
            matches!(e, Erro::ForaDaFaixa { .. } | Erro::NumeroInvalido { .. }),
            "{l} x {a}: {e}"
        );
    }
}

#[test]
fn folha_gigante_no_json_e_recusada_ao_abrir() {
    let mut v = serde_json::to_value(exemplo_v5()).unwrap();
    let chave = format!("{}", id::<Prancha>(PRANCHA_PERSONALIZADA));
    v["pranchas"][&chave]["formato"]["largura"] = serde_json::json!(1e12);
    let erro = serde_json::from_value::<Projeto>(v)
        .unwrap_err()
        .to_string();
    assert!(
        erro.contains("formato.largura") && erro.contains("5000"),
        "{erro}"
    );
}

#[test]
fn margens_invalidas_sao_recusadas() {
    let mut p = exemplo_completo();
    let casos = [
        (-1.0, 7.0, 7.0, 7.0),
        (25.0, f64::NAN, 7.0, 7.0),
        (25.0, 7.0, f64::INFINITY, 7.0),
        // A3 paisagem é 420 x 297: as margens comem a folha toda.
        (200.0, 211.0, 7.0, 7.0),
        (25.0, 7.0, 150.0, 140.0),
        (1e9, 0.0, 0.0, 0.0),
    ];
    for (esquerda, direita, superior, inferior) in casos {
        let mut pr = prancha(1);
        pr.margens = MargensDaPrancha {
            esquerda,
            direita,
            superior,
            inferior,
        };
        let e = recusa(&mut p, |tx| {
            tx.inserir(pr);
            Ok(())
        });
        assert!(
            matches!(
                e,
                Erro::NumeroNegativo { .. }
                    | Erro::NumeroInvalido { .. }
                    | Erro::ForaDaFaixa { .. }
            ),
            "{esquerda} {direita} {superior} {inferior}: {e}"
        );
    }
    // Deixando exatamente a área útil mínima, passa.
    let mut pr = prancha(1);
    pr.margens = MargensDaPrancha {
        esquerda: 200.0,
        direita: 210.0,
        superior: 140.0,
        inferior: 147.0,
    };
    p.transacao("justo", |tx| {
        tx.inserir(pr);
        Ok(())
    })
    .unwrap();
}

#[test]
fn carimbo_invalido_e_recusado() {
    let mut p = exemplo_completo();
    let mut tenta = |mexer: &dyn Fn(&mut Carimbo)| -> Erro {
        let mut pr = prancha(1);
        mexer(&mut pr.carimbo);
        recusa(&mut p, |tx| {
            tx.inserir(pr);
            Ok(())
        })
    };
    assert_eq!(
        motivo_do_texto(&tenta(&|c| c.revisao.clear())),
        "está vazio"
    );
    assert_eq!(
        motivo_do_texto(&tenta(
            &|c| c.revisao = "R".repeat(MAX_CARACTERES_DA_REVISAO + 1)
        )),
        "passa do máximo de caracteres"
    );
    for data in [
        "2026-02-30",
        "07/12/2026",
        "",
        "2026-12-07T10:00",
        "hoje",
        "2026-1-7",
    ] {
        let e = tenta(&|c| c.data = Some(data.into()));
        assert_eq!(motivo_do_texto(&e), "não é uma data AAAA-MM-DD", "{data:?}");
    }
    let e = tenta(&|c| c.modelo = ModeloDoCarimbo::Bloco { nome: " ".into() });
    assert_eq!(motivo_do_texto(&e), "está vazio");
    // Etiqueta de campo automático não vai nos campos livres (o automático valeria, o livre
    // ficaria enterrado no arquivo).
    for etiqueta in ["PROJETO", "ESCALA", "FOLHA", "REVISAO", "TITULO"] {
        let e = tenta(&|c| {
            c.campos.insert(etiqueta.into(), "x".into());
        });
        assert_eq!(
            motivo_do_texto(&e),
            "é a etiqueta de um campo automático",
            "{etiqueta}"
        );
    }
    let e = tenta(&|c| {
        c.campos.insert("".into(), "x".into());
    });
    assert_eq!(motivo_do_texto(&e), "está vazio");
    let e = tenta(&|c| {
        c.campos.insert("DESENHISTA".into(), "a\u{0}b".into());
    });
    assert_eq!(motivo_do_texto(&e), "tem caractere de controle");
    let e = tenta(&|c| {
        c.campos.insert(
            "OBSERVACOES".into(),
            "x".repeat(MAX_CARACTERES_DO_CAMPO + 1),
        );
    });
    assert_eq!(motivo_do_texto(&e), "passa do máximo de caracteres");
    let e = tenta(&|c| {
        for i in 0..=MAX_CAMPOS_LIVRES {
            c.campos.insert(format!("C{i}"), "x".into());
        }
    });
    assert!(matches!(e, Erro::ListaGrandeDemais { .. }), "{e}");
    // Quebra de linha no valor de um campo livre é permitida (observações).
    let mut pr = prancha(1);
    pr.carimbo
        .campos
        .insert("OBSERVACOES".into(), "a\nb".into());
    pr.tabela_de_penas = Some("  ".into());
    let e = recusa(&mut p, |tx| {
        tx.inserir(pr.clone());
        Ok(())
    });
    assert_eq!(motivo_do_texto(&e), "está vazio");
    pr.tabela_de_penas = None;
    p.transacao("ok", |tx| {
        tx.inserir(pr);
        Ok(())
    })
    .unwrap();
}

#[test]
fn corte_com_ponto_nao_finito_ou_fora_do_limite_e_recusado() {
    let mut p = exemplo_completo();
    for (de, ate) in [
        (
            PontoPlanta::novo(f64::NAN, 0.0),
            PontoPlanta::novo(1.0, 0.0),
        ),
        (
            PontoPlanta::novo(0.0, 0.0),
            PontoPlanta::novo(f64::INFINITY, 0.0),
        ),
        (
            PontoPlanta::novo(0.0, 0.0),
            PontoPlanta::novo(COORDENADA_MAXIMA * 2.0, 0.0),
        ),
    ] {
        let v = DefinicaoDeVista::nova(
            "Corte",
            EscalaDaVista::PADRAO,
            TipoDaVista::Corte {
                escopo: EscopoDaVista::Nivel { nivel: None },
                de,
                ate,
                olhar: LadoDoOlhar::ParaEsquerda,
            },
        );
        let e = recusa(&mut p, |tx| {
            tx.inserir(v);
            Ok(())
        });
        assert!(
            matches!(
                e,
                Erro::NumeroInvalido { .. } | Erro::CoordenadaForaDoLimite { .. }
            ),
            "{e}"
        );
    }
}

#[test]
fn passar_do_teto_de_vistas_ou_pranchas_e_recusado() {
    let mut p = exemplo_completo();
    let e = recusa(&mut p, |tx| {
        for _ in 0..=MAX_VISTAS {
            tx.inserir(vista_planta());
        }
        Ok(())
    });
    assert!(
        matches!(e, Erro::ListaGrandeDemais { maximo, .. } if maximo == MAX_VISTAS),
        "{e}"
    );
    let e = recusa(&mut p, |tx| {
        for n in 1..=u32::try_from(MAX_PRANCHAS).unwrap() + 1 {
            tx.inserir(prancha(n));
        }
        Ok(())
    });
    assert!(
        matches!(e, Erro::ListaGrandeDemais { maximo, .. } if maximo == MAX_PRANCHAS),
        "{e}"
    );
}

// ---- Donos de desenho -----------------------------------------------------------------------

fn desenho_de(dono: DonoDesenho) -> Desenho2D {
    Desenho2D {
        dono,
        nome: "d".into(),
        documento: Documento2D::novo(),
        origem: modelo::OrigemDesenho::Livre,
    }
}

#[test]
fn desenho_de_vista_ou_prancha_que_nao_existe_e_recusado() {
    let mut p = exemplo_completo();
    let e = recusa(&mut p, |tx| {
        tx.inserir(desenho_de(DonoDesenho::Vista { vista: id(1) }));
        Ok(())
    });
    assert!(
        matches!(e, Erro::ReferenciaInexistente { ref campo, .. } if campo == "dono.vista"),
        "{e}"
    );
    let e = recusa(&mut p, |tx| {
        tx.inserir(desenho_de(DonoDesenho::Prancha { prancha: id(1) }));
        Ok(())
    });
    assert!(
        matches!(e, Erro::ReferenciaInexistente { ref campo, .. } if campo == "dono.prancha"),
        "{e}"
    );
}

#[test]
fn dois_desenhos_para_a_mesma_vista_ou_prancha_sao_recusados() {
    let mut p = exemplo_completo();
    p.transacao("criar", |tx| {
        tx.inserir_com_id(id(1), vista_planta())?;
        tx.inserir_com_id(id(2), prancha(1))?;
        Ok(())
    })
    .unwrap();
    for dono in [
        DonoDesenho::Vista { vista: id(1) },
        DonoDesenho::Prancha { prancha: id(2) },
    ] {
        let e = recusa(&mut p, |tx| {
            tx.inserir(desenho_de(dono));
            tx.inserir(desenho_de(dono));
            Ok(())
        });
        assert!(matches!(e, Erro::DonoComDesenhoRepetido { .. }), "{e}");
    }
    // Um por dono, sim; e vários do projeto ou do mesmo ambiente continuam permitidos como antes.
    p.transacao("um de cada", |tx| {
        tx.inserir(desenho_de(DonoDesenho::Vista { vista: id(1) }));
        tx.inserir(desenho_de(DonoDesenho::Prancha { prancha: id(2) }));
        tx.inserir(desenho_de(DonoDesenho::Projeto));
        tx.inserir(desenho_de(DonoDesenho::Projeto));
        Ok(())
    })
    .unwrap();
}

#[test]
fn apagar_so_a_vista_deixaria_o_desenho_sem_dono_e_e_recusado() {
    let mut p = exemplo_v5();
    let e = recusa(&mut p, |tx| {
        tx.remover(id::<DefinicaoDeVista>(VISTA_ELEVACAO))
            .map(|_| ())
    });
    assert!(e.to_string().contains("ainda é usado"), "{e}");
    let e = recusa(&mut p, |tx| {
        tx.remover(id::<Prancha>(PRANCHA_A3)).map(|_| ())
    });
    assert!(e.to_string().contains("ainda é usado"), "{e}");
    // A vista sem desenho livre pode ser apagada de qualquer jeito.
    p.transacao("apaga", |tx| {
        tx.remover(id::<DefinicaoDeVista>(VISTA_DETALHE))
            .map(|_| ())
    })
    .unwrap();
}

#[test]
fn apagar_vista_em_cascata_leva_o_desenho_e_deixa_a_janela_solta() {
    let mut p = exemplo_v5();
    p.transacao("apagar vista", |tx| {
        tx.remover_vista_em_cascata(id(VISTA_ELEVACAO))
    })
    .unwrap();
    p.validar().unwrap();
    assert!(p.obter(id::<DefinicaoDeVista>(VISTA_ELEVACAO)).is_none());
    assert!(p.obter(id::<Desenho2D>(DESENHO_DA_VISTA)).is_none());
    // A janela da prancha continua apontando para a vista apagada: o dado permite, e a exibição
    // mostra a borda com aviso.
    let d = p.obter(id::<Desenho2D>(DESENHO_DA_PRANCHA)).unwrap();
    let janela = d.documento.folhas[0]
        .entidades
        .iter()
        .find(|e| e.id == id(JANELA_ELEVACAO))
        .unwrap();
    assert!(matches!(&janela.forma, Forma2D::Janela(j) if j.vista == Some(id(VISTA_ELEVACAO))));
    // Sai e volta pelo JSON do mesmo jeito.
    let de_novo: Projeto = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
    assert_eq!(de_novo, p);
    // Apagar uma que não existe falha sem rastro.
    let e = recusa(&mut p, |tx| tx.remover_vista_em_cascata(id(VISTA_ELEVACAO)));
    assert!(matches!(e, Erro::ObjetoInexistente { .. }), "{e}");
}

#[test]
fn apagar_prancha_em_cascata_leva_o_desenho_e_nao_mexe_nas_vistas() {
    let mut p = exemplo_v5();
    let vistas_antes: Vec<_> = p.vistas().iter().map(|(i, v)| (i, v.clone())).collect();
    p.transacao("apagar prancha", |tx| {
        tx.remover_prancha_em_cascata(id(PRANCHA_A3))
    })
    .unwrap();
    p.validar().unwrap();
    assert!(p.obter(id::<Prancha>(PRANCHA_A3)).is_none());
    assert!(p.obter(id::<Desenho2D>(DESENHO_DA_PRANCHA)).is_none());
    let vistas_depois: Vec<_> = p.vistas().iter().map(|(i, v)| (i, v.clone())).collect();
    assert_eq!(vistas_antes, vistas_depois);
}

#[test]
fn apagar_ambiente_ou_parede_nao_apaga_a_vista_que_os_cita() {
    let mut p = exemplo_v5();
    p.transacao("apagar ambiente", |tx| {
        tx.remover_ambiente_em_cascata(id(COZINHA))
    })
    .unwrap();
    p.validar().unwrap();
    // As vistas da cozinha continuam, com a referência solta (saem vazias, com aviso).
    assert!(p.obter(id::<DefinicaoDeVista>(VISTA_CORTE)).is_some());
    assert!(p.obter(id::<DefinicaoDeVista>(VISTA_ELEVACAO)).is_some());
    assert!(p.obter(id::<Desenho2D>(DESENHO_DA_VISTA)).is_some());
}

// ---- Janela sem vista, com vista solta, travada ---------------------------------------------

#[test]
fn janela_sem_vista_ou_com_vista_inexistente_e_aceita_no_dado() {
    let mut p = exemplo_completo();
    p.transacao("prancha", |tx| {
        let pr = tx.criar_prancha(prancha(1))?;
        let d = tx.garantir_desenho_da_prancha(pr)?;
        tx.alterar(d, |d| {
            for (n, vista) in [(1, None), (2, Some(id(0xdead)))] {
                let mut e = Entidade2D::nova(Forma2D::Janela(Janela {
                    numero: n + 1,
                    largura: 100.0,
                    altura: 100.0,
                    vista,
                    ..Janela::default()
                }));
                e.id = id(0x900 + u128::try_from(n).unwrap());
                d.documento.folhas[0].entidades.push(e);
            }
        })?;
        Ok(())
    })
    .unwrap();
    p.validar().unwrap();
    // Nenhuma vista mostrada: o carimbo não tem escala.
    let pr = p.pranchas().ids().next().unwrap();
    assert!(vistas_da_prancha(p.vista(), pr).is_empty());
}

// ---- Desfazer e refazer de cada operação ----------------------------------------------------

/// Faz a operação, registra no histórico e confere que desfazer e refazer levam exatamente aos
/// estados de antes e de depois.
fn passo_desfaz_e_refaz(
    p: &mut Projeto,
    h: &mut Historico,
    nome: &str,
    f: impl FnOnce(&mut Tx<'_>) -> Result<(), Erro>,
) {
    let antes = p.clone();
    let ((), registro) = p
        .transacao(nome, f)
        .unwrap_or_else(|e| panic!("{nome}: {e}"));
    assert!(!registro.e_vazio(), "{nome}: a operação não mudou nada");
    p.validar().unwrap();
    let depois = p.clone();
    h.registrar(registro);
    // Desfaz.
    h.desfazer(p).unwrap().expect("há o que desfazer");
    assert_eq!(*p, antes, "{nome}: desfazer não voltou ao estado anterior");
    // Refaz.
    h.refazer(p).unwrap().expect("há o que refazer");
    assert_eq!(*p, depois, "{nome}: refazer não voltou ao estado posterior");
    // O JSON de depois de desfazer e refazer é o mesmo.
    assert_eq!(
        serde_json::to_string(&*p).unwrap(),
        serde_json::to_string(&depois).unwrap()
    );
}

#[test]
fn cada_operacao_de_vista_prancha_janela_e_desenho_desfaz_e_refaz() {
    let mut p = exemplo_completo();
    let mut h = Historico::default();
    let v = |n| id::<DefinicaoDeVista>(n);

    passo_desfaz_e_refaz(&mut p, &mut h, "criar vista", |tx| {
        tx.inserir_com_id(v(1), vista_planta())
    });
    passo_desfaz_e_refaz(&mut p, &mut h, "renomear vista", |tx| {
        tx.alterar(v(1), |x| x.nome = "Planta do térreo".into())
    });
    passo_desfaz_e_refaz(&mut p, &mut h, "mudar escala", |tx| {
        tx.alterar(v(1), |x| x.escala = EscalaDaVista::nova(100).unwrap())
    });
    passo_desfaz_e_refaz(&mut p, &mut h, "mudar tipo", |tx| {
        tx.alterar(v(1), |x| {
            x.tipo = TipoDaVista::Detalhe { movel: id(BALCAO) }
        })
    });
    passo_desfaz_e_refaz(&mut p, &mut h, "desenhar na vista", |tx| {
        let d = tx.garantir_desenho_da_vista(v(1))?;
        tx.alterar(d, |d| {
            d.documento
                .modelo
                .push(Entidade2D::nova(Forma2D::Texto(Texto {
                    valor: "nota".into(),
                    ..Texto::default()
                })));
        })
    });
    passo_desfaz_e_refaz(&mut p, &mut h, "criar prancha", |tx| {
        tx.inserir_com_id(id(2), prancha(1))?;
        tx.garantir_desenho_da_prancha(id(2))?;
        Ok(())
    });
    passo_desfaz_e_refaz(&mut p, &mut h, "mudar formato", |tx| {
        tx.alterar(id::<Prancha>(2), |x| {
            x.formato = FormatoDaPrancha::Normalizado {
                serie: SerieDePapel::A0,
                orientacao: Orientacao::Retrato,
            };
            x.margens = MargensDaPrancha::nbr_10068(&x.formato);
        })
    });
    passo_desfaz_e_refaz(&mut p, &mut h, "mudar carimbo", |tx| {
        tx.alterar(id::<Prancha>(2), |x| {
            x.carimbo.revisao = "R05".into();
            x.carimbo.campos.insert("FASE".into(), "Executivo".into());
        })
    });
    passo_desfaz_e_refaz(&mut p, &mut h, "dados do carimbo no projeto", |tx| {
        tx.alterar_meta(|m| m.endereco = Some("Rua A, 1".into()));
        Ok(())
    });
    passo_desfaz_e_refaz(&mut p, &mut h, "criar janela", |tx| {
        let d = tx.garantir_desenho_da_prancha(id(2))?;
        tx.alterar(d, |d| {
            let mut e = Entidade2D::nova(Forma2D::Janela(Janela {
                largura: 200.0,
                altura: 100.0,
                vista: Some(v(1)),
                altura_vista: 5000.0,
                ..Janela::default()
            }));
            e.id = id(0x70);
            d.documento.folhas[0].entidades.push(e);
        })
    });
    let mexer_na_janela = |f: fn(&mut Janela)| {
        move |tx: &mut Tx<'_>| -> Result<(), Erro> {
            let (d, _) = tx.projeto().desenho_da_prancha(id(2)).unwrap();
            tx.alterar(d, |d| {
                for e in &mut d.documento.folhas[0].entidades {
                    if let Forma2D::Janela(j) = &mut e.forma {
                        f(j);
                    }
                }
            })
        }
    };
    passo_desfaz_e_refaz(
        &mut p,
        &mut h,
        "mover janela",
        mexer_na_janela(|j| j.centro.x += 50.0),
    );
    passo_desfaz_e_refaz(
        &mut p,
        &mut h,
        "travar janela",
        mexer_na_janela(|j| j.travada = true),
    );
    passo_desfaz_e_refaz(
        &mut p,
        &mut h,
        "trocar a vista da janela",
        mexer_na_janela(|j| j.vista = Some(id(0xabc))),
    );
    passo_desfaz_e_refaz(&mut p, &mut h, "apagar vista", |tx| {
        tx.remover_vista_em_cascata(v(1))
    });
    passo_desfaz_e_refaz(&mut p, &mut h, "apagar prancha", |tx| {
        tx.remover_prancha_em_cascata(id(2))
    });
}

/// Os passos de um arrasto de janela, em grupo, viram um passo só de desfazer.
#[test]
fn arrastar_janela_em_grupo_e_um_passo_so() {
    let mut p = exemplo_v5();
    let original = p.clone();
    let mut h = Historico::default();
    h.iniciar_grupo("Mover janela");
    for i in 1..=20 {
        let (_, r) = p
            .transacao("mover", |tx| {
                tx.alterar(id::<Desenho2D>(DESENHO_DA_PRANCHA), |d| {
                    for e in &mut d.documento.folhas[0].entidades {
                        if e.id == id(JANELA_PLANTA)
                            && let Forma2D::Janela(j) = &mut e.forma
                        {
                            j.centro.x = 130.0 + f64::from(i);
                        }
                    }
                })
            })
            .unwrap();
        h.registrar_no_grupo(r).unwrap();
    }
    h.encerrar_grupo();
    assert_eq!(h.passos_desfazer(), 1);
    h.desfazer(&mut p).unwrap().unwrap();
    assert_eq!(p, original);
    h.refazer(&mut p).unwrap().unwrap();
    assert_ne!(p, original);
}

/// Desfazer a remoção de uma parede traz de volta a elevação que a citava sem mais nada: a vista
/// nunca saiu do projeto.
#[test]
fn desfazer_remocao_de_parede_nao_mexe_na_vista() {
    let mut p = exemplo_v5();
    let mut h = Historico::default();
    let vistas = p.vistas().clone();
    let ((), r) = p
        .transacao("apagar ambiente", |tx| {
            tx.remover_ambiente_em_cascata(id(COZINHA))
        })
        .unwrap();
    h.registrar(r);
    assert_eq!(*p.vistas(), vistas);
    h.desfazer(&mut p).unwrap().unwrap();
    assert_eq!(*p.vistas(), vistas);
    assert!(p.obter(id::<Parede>(PAREDE)).is_some());
}

// ---- Sequências aleatórias ------------------------------------------------------------------

#[derive(Clone, Debug)]
enum Op {
    CriarVista(u8),
    RenomearVista(usize, String),
    EscalaDaVista(usize, usize),
    ApagarVista(usize),
    CriarPrancha,
    MudarCarimbo(usize, String),
    ApagarPrancha(usize),
    NovaJanela(usize, usize),
    MoverJanela(usize, i16),
    DesenharNaVista(usize),
}

fn op() -> impl Strategy<Value = Op> {
    let nome = "[a-z]{1,6}";
    prop_oneof![
        any::<u8>().prop_map(Op::CriarVista),
        (any::<usize>(), nome).prop_map(|(i, n)| Op::RenomearVista(i, n)),
        (any::<usize>(), any::<usize>()).prop_map(|(i, e)| Op::EscalaDaVista(i, e)),
        any::<usize>().prop_map(Op::ApagarVista),
        Just(Op::CriarPrancha),
        (any::<usize>(), nome).prop_map(|(i, n)| Op::MudarCarimbo(i, n)),
        any::<usize>().prop_map(Op::ApagarPrancha),
        (any::<usize>(), any::<usize>()).prop_map(|(i, v)| Op::NovaJanela(i, v)),
        (any::<usize>(), any::<i16>()).prop_map(|(i, d)| Op::MoverJanela(i, d)),
        any::<usize>().prop_map(Op::DesenharNaVista),
    ]
}

fn escolhe<T>(n: usize, v: &[T]) -> Option<usize> {
    (!v.is_empty()).then(|| n % v.len())
}

fn aplicar_op(p: &mut Projeto, op: &Op) -> Option<Registro> {
    let vistas: Vec<Id<DefinicaoDeVista>> = p.vistas().ids().collect();
    let pranchas: Vec<Id<Prancha>> = p.pranchas().ids().collect();
    let resultado = p.transacao("op", |tx| {
        match op {
            Op::CriarVista(n) => {
                let mut v = vista_planta();
                v.nome = format!("Vista {n}");
                tx.inserir(v);
            }
            Op::RenomearVista(i, nome) => {
                if let Some(i) = escolhe(*i, &vistas) {
                    tx.alterar(vistas[i], |v| v.nome = nome.clone())?;
                }
            }
            Op::EscalaDaVista(i, e) => {
                if let Some(i) = escolhe(*i, &vistas) {
                    let d = ESCALAS_NORMALIZADAS[e % ESCALAS_NORMALIZADAS.len()];
                    tx.alterar(vistas[i], |v| v.escala = EscalaDaVista::nova(d).unwrap())?;
                }
            }
            Op::ApagarVista(i) => {
                if let Some(i) = escolhe(*i, &vistas) {
                    tx.remover_vista_em_cascata(vistas[i])?;
                }
            }
            Op::CriarPrancha => {
                let n = tx.projeto().proximo_numero_de_prancha();
                tx.criar_prancha(prancha(n))?;
            }
            Op::MudarCarimbo(i, texto) => {
                if let Some(i) = escolhe(*i, &pranchas) {
                    tx.alterar(pranchas[i], |p| {
                        p.carimbo.campos.insert("FASE".into(), texto.clone());
                    })?;
                }
            }
            Op::ApagarPrancha(i) => {
                if let Some(i) = escolhe(*i, &pranchas) {
                    tx.remover_prancha_em_cascata(pranchas[i])?;
                }
            }
            Op::NovaJanela(i, v) => {
                if let Some(i) = escolhe(*i, &pranchas) {
                    let vista = escolhe(*v, &vistas).map(|v| vistas[v]);
                    let d = tx.garantir_desenho_da_prancha(pranchas[i])?;
                    tx.alterar(d, |d| {
                        d.documento.folhas[0]
                            .entidades
                            .push(Entidade2D::nova(Forma2D::Janela(Janela {
                                largura: 100.0,
                                altura: 100.0,
                                vista,
                                altura_vista: 1000.0,
                                ..Janela::default()
                            })));
                    })?;
                }
            }
            Op::MoverJanela(i, delta) => {
                if let Some(i) = escolhe(*i, &pranchas)
                    && let Some((d, _)) = tx.projeto().desenho_da_prancha(pranchas[i])
                {
                    tx.alterar(d, |d| {
                        for e in &mut d.documento.folhas[0].entidades {
                            if let Forma2D::Janela(j) = &mut e.forma {
                                j.centro.x += f64::from(*delta);
                            }
                        }
                    })?;
                }
            }
            Op::DesenharNaVista(i) => {
                if let Some(i) = escolhe(*i, &vistas) {
                    let d = tx.garantir_desenho_da_vista(vistas[i])?;
                    tx.alterar(d, |d| {
                        d.documento
                            .modelo
                            .push(Entidade2D::nova(Forma2D::Texto(Texto {
                                valor: "x".into(),
                                ..Texto::default()
                            })));
                    })?;
                }
            }
        }
        Ok(())
    });
    let (_, r) = resultado.expect("a operação é sempre válida");
    (!r.e_vazio()).then_some(r)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    /// Qualquer sequência de operações: o projeto continua válido, desfazer tudo volta ao
    /// começo, refazer tudo volta ao fim, e o JSON do fim faz ida e volta.
    #[test]
    fn sequencias_desfazem_refazem_e_fazem_ida_e_volta(ops in prop::collection::vec(op(), 1..25)) {
        let mut p = exemplo_completo();
        let inicio = p.clone();
        let mut h = Historico::default();
        let mut estados = vec![p.clone()];
        for o in &ops {
            if let Some(r) = aplicar_op(&mut p, o) {
                p.validar().unwrap();
                h.registrar(r);
                estados.push(p.clone());
            }
        }
        let fim = p.clone();
        for esperado in estados.iter().rev().skip(1) {
            h.desfazer(&mut p).unwrap().unwrap();
            prop_assert_eq!(&p, esperado);
        }
        prop_assert_eq!(&p, &inicio);
        for esperado in estados.iter().skip(1) {
            h.refazer(&mut p).unwrap().unwrap();
            prop_assert_eq!(&p, esperado);
        }
        prop_assert_eq!(&p, &fim);
        let texto = serde_json::to_string(&fim).unwrap();
        let de_novo: Projeto = serde_json::from_str(&texto).unwrap();
        prop_assert_eq!(de_novo, fim);
    }
}

// ---- JSON hostil ----------------------------------------------------------------------------

fn base_json() -> serde_json::Value {
    serde_json::to_value(exemplo_v5()).unwrap()
}

fn abrir(v: serde_json::Value) -> Result<Projeto, String> {
    serde_json::from_value::<Projeto>(v).map_err(|e| e.to_string())
}

#[test]
fn json_hostil_e_recusado_sem_panico() {
    let vista = format!("{}", id::<DefinicaoDeVista>(VISTA_PLANTA));
    let pr = format!("{}", id::<Prancha>(PRANCHA_A3));
    let corte = format!("{}", id::<DefinicaoDeVista>(VISTA_CORTE));
    abrir(base_json()).expect("a base abre");

    type Muda = Box<dyn Fn(&mut serde_json::Value)>;
    let mutacoes: Vec<(&str, Muda)> = vec![
        (
            "escala zero",
            Box::new({
                let vista = vista.clone();
                move |v| v["vistas"][&vista]["escala"] = serde_json::json!(0)
            }),
        ),
        (
            "escala 3",
            Box::new({
                let vista = vista.clone();
                move |v| v["vistas"][&vista]["escala"] = serde_json::json!(3)
            }),
        ),
        (
            "escala gigante",
            Box::new({
                let vista = vista.clone();
                move |v| v["vistas"][&vista]["escala"] = serde_json::json!(4_000_000_000_u64)
            }),
        ),
        (
            "escala maior que u32",
            Box::new({
                let vista = vista.clone();
                move |v| v["vistas"][&vista]["escala"] = serde_json::json!(1u64 << 40)
            }),
        ),
        (
            "escala negativa",
            Box::new({
                let vista = vista.clone();
                move |v| v["vistas"][&vista]["escala"] = serde_json::json!(-50)
            }),
        ),
        (
            "escala em texto",
            Box::new({
                let vista = vista.clone();
                move |v| v["vistas"][&vista]["escala"] = serde_json::json!("1:50")
            }),
        ),
        (
            "escala decimal",
            Box::new({
                let vista = vista.clone();
                move |v| v["vistas"][&vista]["escala"] = serde_json::json!(50.5)
            }),
        ),
        (
            "escala nula",
            Box::new({
                let vista = vista.clone();
                move |v| v["vistas"][&vista]["escala"] = serde_json::Value::Null
            }),
        ),
        (
            "sem escala",
            Box::new({
                let vista = vista.clone();
                move |v| {
                    v["vistas"][&vista]
                        .as_object_mut()
                        .unwrap()
                        .remove("escala");
                }
            }),
        ),
        (
            "nome vazio",
            Box::new({
                let vista = vista.clone();
                move |v| v["vistas"][&vista]["nome"] = serde_json::json!("")
            }),
        ),
        (
            "nome com controle",
            Box::new({
                let vista = vista.clone();
                move |v| v["vistas"][&vista]["nome"] = serde_json::json!("a\u{1}b")
            }),
        ),
        (
            "nome gigante",
            Box::new({
                let vista = vista.clone();
                move |v| v["vistas"][&vista]["nome"] = serde_json::json!("x".repeat(100_000))
            }),
        ),
        (
            "nome não é texto",
            Box::new({
                let vista = vista.clone();
                move |v| v["vistas"][&vista]["nome"] = serde_json::json!(7)
            }),
        ),
        (
            "tipo desconhecido",
            Box::new({
                let vista = vista.clone();
                move |v| v["vistas"][&vista]["tipo"]["tipo"] = serde_json::json!("perspectiva")
            }),
        ),
        (
            "tipo sem etiqueta",
            Box::new({
                let vista = vista.clone();
                move |v| v["vistas"][&vista]["tipo"] = serde_json::json!({})
            }),
        ),
        (
            "tabela de vistas é lista",
            Box::new(|v| v["vistas"] = serde_json::json!([])),
        ),
        (
            "tabela de pranchas é texto",
            Box::new(|v| v["pranchas"] = serde_json::json!("x")),
        ),
        (
            "sem a tabela de vistas",
            Box::new(|v| {
                v.as_object_mut().unwrap().remove("vistas");
            }),
        ),
        (
            "id de vista que não é UUID",
            Box::new({
                let vista = vista.clone();
                move |v| {
                    let x = v["vistas"].as_object_mut().unwrap().remove(&vista).unwrap();
                    v["vistas"]["nao-e-uuid"] = x;
                }
            }),
        ),
        (
            "corte com ponto gigante",
            Box::new({
                let corte = corte.clone();
                move |v| v["vistas"][&corte]["tipo"]["ate"]["x"] = serde_json::json!(1e300)
            }),
        ),
        (
            "corte com ponto em texto",
            Box::new({
                let corte = corte.clone();
                move |v| v["vistas"][&corte]["tipo"]["ate"]["x"] = serde_json::json!("1")
            }),
        ),
        (
            "prancha com número zero",
            Box::new({
                let pr = pr.clone();
                move |v| v["pranchas"][&pr]["numero"] = serde_json::json!(0)
            }),
        ),
        (
            "prancha com número negativo",
            Box::new({
                let pr = pr.clone();
                move |v| v["pranchas"][&pr]["numero"] = serde_json::json!(-1)
            }),
        ),
        (
            "prancha com número repetido",
            Box::new({
                let pr = pr.clone();
                move |v| v["pranchas"][&pr]["numero"] = serde_json::json!(2)
            }),
        ),
        (
            "formato desconhecido",
            Box::new({
                let pr = pr.clone();
                move |v| v["pranchas"][&pr]["formato"]["serie"] = serde_json::json!("a5")
            }),
        ),
        (
            "folha gigante",
            Box::new({
                let pr = pr.clone();
                move |v| {
                    v["pranchas"][&pr]["formato"] = serde_json::json!(
                        {"tipo": "personalizado", "largura": 1e7, "altura": 1e7}
                    )
                }
            }),
        ),
        (
            "folha de tamanho zero",
            Box::new({
                let pr = pr.clone();
                move |v| {
                    v["pranchas"][&pr]["formato"] = serde_json::json!(
                        {"tipo": "personalizado", "largura": 0, "altura": 0}
                    )
                }
            }),
        ),
        (
            "margem negativa",
            Box::new({
                let pr = pr.clone();
                move |v| v["pranchas"][&pr]["margens"]["esquerda"] = serde_json::json!(-25)
            }),
        ),
        (
            "margem maior que a folha",
            Box::new({
                let pr = pr.clone();
                move |v| v["pranchas"][&pr]["margens"]["esquerda"] = serde_json::json!(5000)
            }),
        ),
        (
            "carimbo sem revisão",
            Box::new({
                let pr = pr.clone();
                move |v| {
                    v["pranchas"][&pr]["carimbo"]
                        .as_object_mut()
                        .unwrap()
                        .remove("revisao");
                }
            }),
        ),
        (
            "data de carimbo impossível",
            Box::new({
                let pr = pr.clone();
                move |v| v["pranchas"][&pr]["carimbo"]["data"] = serde_json::json!("2026-02-31")
            }),
        ),
        (
            "campo livre com etiqueta automática",
            Box::new({
                let pr = pr.clone();
                move |v| v["pranchas"][&pr]["carimbo"]["campos"]["PROJETO"] = serde_json::json!("x")
            }),
        ),
        (
            "campo livre que não é texto",
            Box::new({
                let pr = pr.clone();
                move |v| v["pranchas"][&pr]["carimbo"]["campos"]["FASE"] = serde_json::json!(1)
            }),
        ),
        (
            "desenho de vista que não existe",
            Box::new(|v| {
                let d = format!("{}", id::<Desenho2D>(DESENHO_DA_VISTA));
                v["desenhos"][&d]["dono"]["vista"] =
                    serde_json::json!("00000000-0000-0000-0000-0000000000ee");
            }),
        ),
        (
            "dono sem o campo",
            Box::new(|v| {
                let d = format!("{}", id::<Desenho2D>(DESENHO_DA_PRANCHA));
                v["desenhos"][&d]["dono"] = serde_json::json!({"tipo": "prancha"});
            }),
        ),
        (
            "janela com vista que não é UUID",
            Box::new(|v| {
                let d = format!("{}", id::<Desenho2D>(DESENHO_DA_PRANCHA));
                v["desenhos"][&d]["documento"]["folhas"][0]["entidades"][0]["vista"] =
                    serde_json::json!("x");
            }),
        ),
        (
            "janela travada que não é booleano",
            Box::new(|v| {
                let d = format!("{}", id::<Desenho2D>(DESENHO_DA_PRANCHA));
                v["desenhos"][&d]["documento"]["folhas"][0]["entidades"][0]["travada"] =
                    serde_json::json!("sim");
            }),
        ),
        (
            "versão do formato antiga",
            Box::new(|v| {
                v["meta"]["versao_formato"] = serde_json::json!(3);
            }),
        ),
    ];
    for (nome, muda) in mutacoes {
        let mut v = base_json();
        muda(&mut v);
        match abrir(v) {
            Ok(_) => panic!("devia recusar: {nome}"),
            Err(e) => assert!(!e.is_empty(), "{nome}"),
        }
    }
}

/// Dois desenhos com o mesmo dono de prancha vindos do arquivo são recusados.
#[test]
fn json_com_dois_desenhos_da_mesma_prancha_e_recusado() {
    let mut v = base_json();
    let d = format!("{}", id::<Desenho2D>(DESENHO_DA_PRANCHA));
    let copia = v["desenhos"][&d].clone();
    v["desenhos"][format!("{}", id::<Desenho2D>(DESENHO_DA_PRANCHA_2))] = copia;
    let erro = abrir(v).unwrap_err();
    assert!(erro.contains("já tem o desenho"), "{erro}");
}

/// Uma chave repetida no objeto de uma tabela: o `serde_json` fica com a última e não avisa
/// (vale para toda tabela do projeto, não só para as novas). Isto fixa o comportamento: o
/// resultado é um projeto válido, nunca um pânico, e não duplica o objeto.
#[test]
fn id_repetido_no_json_de_uma_tabela_fica_com_a_ultima() {
    let a = format!("{}", id::<DefinicaoDeVista>(1));
    let texto = format!(
        r#"{{"{a}": {{"nome": "Primeira", "escala": 50, "tipo": {{"tipo": "detalhe", "movel": "{m}"}}}},
             "{a}": {{"nome": "Segunda", "escala": 25, "tipo": {{"tipo": "detalhe", "movel": "{m}"}}}}}}"#,
        m = id::<Movel>(BALCAO)
    );
    // O texto cru do projeto inteiro, com a tabela de vistas trocada pela de chave repetida.
    let vazio = serde_json::to_string(&Projeto::novo("x")).unwrap();
    assert!(vazio.contains("\"vistas\":{}"));
    let cru = vazio.replace("\"vistas\":{}", &format!("\"vistas\":{texto}"));
    let p: Projeto = serde_json::from_str(&cru).expect("abre, com a última");
    assert_eq!(p.vistas().len(), 1);
    assert_eq!(p.vistas().iter().next().unwrap().1.nome, "Segunda");
    assert_eq!(p.vistas().iter().next().unwrap().1.escala.denominador(), 25);
}

// ---- Campos automáticos do carimbo ----------------------------------------------------------

fn valor(valores: &[(CampoAutomatico, String)], campo: CampoAutomatico) -> &str {
    &valores.iter().find(|(c, _)| *c == campo).unwrap().1
}

#[test]
fn valores_automaticos_saem_do_projeto() {
    let p = exemplo_v5();
    let v = valores_automaticos(p.vista(), id(PRANCHA_A3), "2030-01-01").unwrap();
    assert_eq!(v.len(), CampoAutomatico::TODOS.len());
    assert_eq!(valor(&v, CampoAutomatico::Projeto), "Apartamento 101");
    assert_eq!(valor(&v, CampoAutomatico::Cliente), "Cliente de exemplo");
    assert_eq!(
        valor(&v, CampoAutomatico::Endereco),
        "Rua das Flores, 100, ap. 101"
    );
    assert_eq!(
        valor(&v, CampoAutomatico::Responsavel),
        "Eng. Fulana de Tal, CREA 12345"
    );
    // A data da prancha vale mais que a de hoje.
    assert_eq!(valor(&v, CampoAutomatico::Data), "2026-12-07");
    // Planta 1:50 e elevação 1:25; a janela da vista inexistente não conta.
    assert_eq!(valor(&v, CampoAutomatico::EscalaDasVistas), "Indicadas");
    assert_eq!(valor(&v, CampoAutomatico::Folha), "1 de 2");
    assert_eq!(valor(&v, CampoAutomatico::Revisao), "R01");
    assert_eq!(valor(&v, CampoAutomatico::Titulo), "Cozinha");

    // A segunda prancha: sem desenho (sem vistas), sem data própria.
    let v2 = valores_automaticos(p.vista(), id(PRANCHA_PERSONALIZADA), "2030-01-01").unwrap();
    assert_eq!(valor(&v2, CampoAutomatico::Data), "2030-01-01");
    assert_eq!(valor(&v2, CampoAutomatico::EscalaDasVistas), "");
    assert_eq!(valor(&v2, CampoAutomatico::Folha), "2 de 2");
    assert_eq!(valor(&v2, CampoAutomatico::Revisao), "R00");

    assert!(valores_automaticos(p.vista(), id(1), "2030-01-01").is_none());
}

#[test]
fn escala_do_carimbo_com_uma_escala_so_e_a_dela() {
    let mut p = exemplo_v5();
    p.transacao("tira a elevação da prancha", |tx| {
        tx.alterar(id::<Desenho2D>(DESENHO_DA_PRANCHA), |d| {
            d.documento.folhas[0]
                .entidades
                .retain(|e| e.id != id::<Entidade2D>(JANELA_ELEVACAO));
        })
    })
    .unwrap();
    let v = valores_automaticos(p.vista(), id(PRANCHA_A3), "2030-01-01").unwrap();
    assert_eq!(valor(&v, CampoAutomatico::EscalaDasVistas), "1:50");
    // Mudar a escala da vista muda o carimbo: o valor nunca é gravado.
    p.transacao("muda escala", |tx| {
        tx.alterar(id::<DefinicaoDeVista>(VISTA_PLANTA), |x| {
            x.escala = EscalaDaVista::nova(200).unwrap()
        })
    })
    .unwrap();
    let v = valores_automaticos(p.vista(), id(PRANCHA_A3), "2030-01-01").unwrap();
    assert_eq!(valor(&v, CampoAutomatico::EscalaDasVistas), "1:200");
}

#[test]
fn folha_n_de_n_acompanha_a_ordem_dos_numeros() {
    let mut p = exemplo_completo();
    p.transacao("três pranchas", |tx| {
        tx.inserir_com_id(id(1), prancha(20))?;
        tx.inserir_com_id(id(2), prancha(3))?;
        tx.inserir_com_id(id(3), prancha(11))?;
        Ok(())
    })
    .unwrap();
    for (pr, esperado) in [(2, "1 de 3"), (3, "2 de 3"), (1, "3 de 3")] {
        let v = valores_automaticos(p.vista(), id(pr), "2030-01-01").unwrap();
        assert_eq!(valor(&v, CampoAutomatico::Folha), esperado);
    }
}

#[test]
fn carimbo_padrao_axiordos_tem_os_campos_pedidos_pelo_plano() {
    let automaticos: Vec<&str> = CAMPOS_DO_CARIMBO_PADRAO
        .iter()
        .filter(|c| matches!(c.origem, OrigemDoCampo::Automatico(_)))
        .map(|c| c.etiqueta)
        .collect();
    for esperado in [
        "PROJETO",
        "CLIENTE",
        "ENDERECO",
        "RESPONSAVEL",
        "DATA",
        "ESCALA",
        "FOLHA",
        "REVISAO",
    ] {
        assert!(automaticos.contains(&esperado), "falta {esperado}");
    }
    assert!(
        CAMPOS_DO_CARIMBO_PADRAO
            .iter()
            .any(|c| c.origem == OrigemDoCampo::Livre)
    );
}

// ---- Folha de cada grupo (D8, M5b) ----------------------------------------------------------

/// A prancha com a origem do caderno dos móveis (qualquer valor vale) ou sem ela.
fn prancha_do_grupo(numero: u32, origem: Option<&str>) -> Prancha {
    let mut p = prancha(numero);
    if let Some(valor) = origem {
        p.carimbo
            .campos
            .insert(CAMPO_ORIGEM_CADERNO_MOVEIS.to_owned(), valor.to_owned());
    }
    p
}

#[test]
fn folha_das_pranchas_dos_moveis_conta_so_o_proprio_grupo() {
    let mut p = Projeto::novo("Casa");
    // Três da arquitetura (1, 2, 3), duas dos móveis (4 e 5, com valores diferentes) e uma à mão (6).
    let ids = p
        .transacao("pranchas", |tx| {
            let mut ids = Vec::new();
            for (numero, origem) in [
                (1, None),
                (2, None),
                (3, None),
                (4, Some("GERADO")),
                (5, Some("EDITADO")),
                (6, None),
            ] {
                ids.push(tx.criar_prancha(prancha_do_grupo(numero, origem))?);
            }
            Ok(ids)
        })
        .unwrap()
        .0;
    let folhas: Vec<String> = ids
        .iter()
        .map(|id| {
            let v = valores_automaticos(p.vista(), *id, "2030-01-01").unwrap();
            valor(&v, CampoAutomatico::Folha).to_owned()
        })
        .collect();
    assert_eq!(
        folhas,
        [
            "1 de 4",
            "2 de 4",
            "3 de 4",
            "M-01 de 2",
            "M-02 de 2",
            "4 de 4"
        ]
    );
}

#[test]
fn so_pranchas_dos_moveis_contam_em_m_zero_um() {
    let mut p = Projeto::novo("Casa");
    let ids = p
        .transacao("pranchas dos móveis", |tx| {
            Ok(vec![
                tx.criar_prancha(prancha_do_grupo(1, Some("GERADO")))?,
                tx.criar_prancha(prancha_do_grupo(2, Some("GERADO")))?,
            ])
        })
        .unwrap()
        .0;
    let folhas: Vec<String> = ids
        .iter()
        .map(|id| {
            let v = valores_automaticos(p.vista(), *id, "2030-01-01").unwrap();
            valor(&v, CampoAutomatico::Folha).to_owned()
        })
        .collect();
    assert_eq!(folhas, ["M-01 de 2", "M-02 de 2"]);
}
