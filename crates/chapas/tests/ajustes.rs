//! Cada mudança de ajuste, órfãos e divisão inserida.

mod comum;

use chapas::geometria::caixa_envolvente;
use chapas::{CodigoPendencia, Geracao};
use comum::*;
use modelo::*;

fn balcao() -> Receita {
    chapas::pontos_de_partida::balcao(&materiais_partida(), &ferragens_partida())
}

fn aj(alvo: Alvo, mudanca: Mudanca) -> Ajuste {
    Ajuste { alvo, mudanca }
}

fn ch(no: u32, papel: Papel, indice: u16) -> Alvo {
    Alvo::Chapa(Chave::nova(no, papel, indice))
}

/// Ferragem da junção: `recebe` e `chega` são as chapas, `indice` a posição na junção.
fn fe(tipo: TipoFerragem, recebe: Chave, chega: Chave, indice: u16) -> Alvo {
    Alvo::Ferragem(ChaveFerragem::juncao(tipo, recebe, chega, indice))
}

/// O primeiro minifix da base com a lateral esquerda.
fn minifix_base_esq() -> Alvo {
    fe(
        TipoFerragem::Minifix,
        Chave::nova(0, Papel::LateralEsquerda, 0),
        Chave::nova(0, Papel::Base, 0),
        0,
    )
}

fn ferragem<'a>(g: &'a Geracao, alvo: &Alvo) -> Option<&'a FerragemAplicada> {
    g.ferragens
        .iter()
        .find(|f| matches!(alvo, Alvo::Ferragem(k) if f.ferragem.chave() == Some(k)))
        .map(|f| &f.ferragem)
}

#[test]
fn material_troca_espessura_e_veio() {
    let base = gerar_simples(&balcao(), &[]);
    assert_eq!(
        chapa(&base, Papel::PrateleiraRegulavel, 0).espessura,
        mm(15.0)
    );
    assert_eq!(
        chapa(&base, Papel::PrateleiraRegulavel, 0).veio,
        Veio::Indiferente
    );
    // Frente em material com veio: o veio padrão da porta não é indiferente.
    assert_ne!(chapa(&base, Papel::Porta, 0).veio, Veio::Indiferente);
    let g = gerar_simples(
        &balcao(),
        &[aj(
            ch(1, Papel::PrateleiraRegulavel, 0),
            Mudanca::Material(id(MDF18)),
        )],
    );
    let p = chapa(&g, Papel::PrateleiraRegulavel, 0);
    assert_eq!(p.material, id(MDF18));
    assert_eq!(p.espessura, mm(18.0));
    assert_eq!(p.veio, Veio::Comprimento);
    assert!(g.pendencias.is_empty(), "{:?}", g.pendencias);
}

/// A espessura nova cresce a partir da origem local; na lateral esquerda isso avança para
/// dentro da caixa e as junções com ela passam a se atravessar. O motor não move as
/// vizinhas: relata a pendência e não gera as ferragens dessas junções.
#[test]
fn material_mais_grosso_na_lateral_vira_pendencia() {
    let g = gerar_simples(
        &balcao(),
        &[aj(
            ch(0, Papel::LateralEsquerda, 0),
            Mudanca::Material(id(MDF18)),
        )],
    );
    let l = chapa(&g, Papel::LateralEsquerda, 0);
    assert_eq!((l.material, l.espessura), (id(MDF18), mm(18.0)));
    assert_eq!(g.pendencias.len(), 3);
    assert!(
        g.pendencias
            .iter()
            .all(|p| p.codigo == CodigoPendencia::SemContato)
    );
}

#[test]
fn material_que_nao_e_chapa_e_ignorado() {
    let g = gerar_simples(
        &balcao(),
        &[aj(
            ch(0, Papel::LateralEsquerda, 0),
            Mudanca::Material(id(FITA)),
        )],
    );
    assert_eq!(chapa(&g, Papel::LateralEsquerda, 0).material, id(MDF15));
    assert!(
        g.pendencias
            .iter()
            .any(|p| p.codigo == CodigoPendencia::AjusteIgnorado)
    );
}

#[test]
fn veio_e_fita() {
    let base = gerar_simples(&balcao(), &[]);
    assert_eq!(
        chapa(&base, Papel::LateralEsquerda, 0).fitas.c1,
        Some(id(FITA))
    );
    let g = gerar_simples(
        &balcao(),
        &[
            aj(
                ch(0, Papel::LateralEsquerda, 0),
                Mudanca::Veio(Veio::Largura),
            ),
            aj(
                ch(0, Papel::LateralEsquerda, 0),
                Mudanca::Fita {
                    borda: Borda::C1,
                    fita: None,
                },
            ),
        ],
    );
    let l = chapa(&g, Papel::LateralEsquerda, 0);
    assert_eq!(l.veio, Veio::Largura);
    assert_eq!(l.fitas.c1, None);
}

#[test]
fn medida_somar_e_fixar() {
    let g = gerar_simples(
        &balcao(),
        &[
            aj(
                ch(0, Papel::Base, 0),
                Mudanca::Medida {
                    campo: Campo::Comprimento,
                    valor: Valor::Somar(mm(-10.0)),
                },
            ),
            aj(
                ch(0, Papel::Base, 0),
                Mudanca::Medida {
                    campo: Campo::Largura,
                    valor: Valor::Fixar(mm(500.0)),
                },
            ),
        ],
    );
    let b = chapa(&g, Papel::Base, 0);
    assert_eq!((b.comprimento, b.largura), (mm(760.0), mm(500.0)));
    // Somar continua valendo quando o móvel muda; fixar trava.
    let mut r = balcao();
    r.trechos[0].caixa.largura = mm(1000.0);
    let g = gerar_simples(
        &r,
        &[
            aj(
                ch(0, Papel::Base, 0),
                Mudanca::Medida {
                    campo: Campo::Comprimento,
                    valor: Valor::Somar(mm(-10.0)),
                },
            ),
            aj(
                ch(0, Papel::Base, 0),
                Mudanca::Medida {
                    campo: Campo::Largura,
                    valor: Valor::Fixar(mm(500.0)),
                },
            ),
        ],
    );
    let b = chapa(&g, Papel::Base, 0);
    assert_eq!((b.comprimento, b.largura), (mm(960.0), mm(500.0)));
}

#[test]
fn medida_que_zera_e_ignorada() {
    let g = gerar_simples(
        &balcao(),
        &[aj(
            ch(0, Papel::Base, 0),
            Mudanca::Medida {
                campo: Campo::Comprimento,
                valor: Valor::Somar(mm(-770.0)),
            },
        )],
    );
    assert_eq!(chapa(&g, Papel::Base, 0).comprimento, mm(770.0));
    assert!(
        g.pendencias
            .iter()
            .any(|p| p.codigo == CodigoPendencia::AjusteIgnorado)
    );
}

#[test]
fn deslocar_chapa() {
    let base = gerar_simples(&balcao(), &[]);
    let antes = caixa_envolvente(chapa(&base, Papel::Rodape, 0)).unwrap();
    let g = gerar_simples(
        &balcao(),
        &[aj(
            ch(0, Papel::Rodape, 0),
            Mudanca::Deslocar {
                dx: Medida::ZERO,
                dy: mm(-10.0),
                dz: mm(5.0),
            },
        )],
    );
    let depois = caixa_envolvente(chapa(&g, Papel::Rodape, 0)).unwrap();
    assert_eq!(depois.min[0], antes.min[0]);
    assert_eq!(depois.min[1], antes.min[1] - mm(10.0));
    assert_eq!(depois.min[2], antes.min[2] + mm(5.0));
}

#[test]
fn suprimir_chapa_tira_as_ferragens_dela() {
    let g = gerar_simples(
        &balcao(),
        &[aj(ch(0, Papel::TravessaFrontal, 0), Mudanca::Suprimir)],
    );
    assert!(
        g.chapas
            .iter()
            .all(|c| c.chapa.papel != Papel::TravessaFrontal)
    );
    assert!(g.ferragens.iter().all(|f| {
        let k = f.ferragem.chave().unwrap();
        k.chapas.primeira.papel != Papel::TravessaFrontal
            && k.chapas.segunda.as_ref().map(|c| &c.papel) != Some(&Papel::TravessaFrontal)
    }));
    // As laterais não ficam com furos da travessa: 28 ferragens − 4 da travessa frontal
    // (minifix e cavilha em cada lateral).
    assert_eq!(g.ferragens.len(), 24);
    let l = chapa(&g, Papel::LateralEsquerda, 0);
    let base = gerar_simples(&balcao(), &[]);
    assert_eq!(
        l.usinagens.len() + 2,
        chapa(&base, Papel::LateralEsquerda, 0).usinagens.len()
    );
}

#[test]
fn usinagem_extra_fica_manual() {
    let furo = Usinagem::Furo {
        face: Face::Principal,
        x: mm(100.0),
        y: mm(100.0),
        diametro: mm(35.0),
        profundidade: mm(5.0),
        passante: false,
        escareado: false,
        origem: OrigemUsinagem::Receita,
    };
    let g = gerar_simples(
        &balcao(),
        &[aj(ch(0, Papel::Base, 0), Mudanca::UsinagemExtra(furo))],
    );
    let b = chapa(&g, Papel::Base, 0);
    let ultima = b.usinagens.last().unwrap();
    assert!(matches!(
        ultima,
        Usinagem::Furo { x, diametro, origem: OrigemUsinagem::Manual, .. }
            if *x == mm(100.0) && *diametro == mm(35.0)
    ));
}

#[test]
fn ferragem_suprimir_trocar_reposicionar_deslocar() {
    let alvo = minifix_base_esq();
    let pux = Alvo::Ferragem(ChaveFerragem::de_uma_chapa(
        TipoFerragem::Puxador,
        Chave::nova(2, Papel::Porta, 0),
        0,
    ));
    let base = gerar_simples(&balcao(), &[]);
    assert_eq!(ferragem(&base, &alvo).unwrap().posicao, mm(50.0));

    let g = gerar_simples(&balcao(), &[aj(pux.clone(), Mudanca::Suprimir)]);
    assert!(ferragem(&g, &pux).is_none());
    let porta = chapa(&g, Papel::Porta, 0);
    assert_eq!(
        porta.usinagens.len() + 2,
        chapa(&base, Papel::Porta, 0).usinagens.len()
    );

    let g = gerar_simples(
        &balcao(),
        &[aj(alvo.clone(), Mudanca::TrocarItem(id(PARAFUSO)))],
    );
    // Achado 12 da revisão: minifix e parafuso de montagem são modelos de regra diferentes
    // (outra furação, outra posição); a troca é recusada e a ferragem fica como estava.
    assert_eq!(ferragem(&g, &alvo).unwrap().item, id(MINIFIX));
    assert!(
        g.pendencias
            .iter()
            .any(|p| p.codigo == CodigoPendencia::AjusteIgnorado)
    );

    let g = gerar_simples(
        &balcao(),
        &[aj(alvo.clone(), Mudanca::Reposicionar(mm(60.0)))],
    );
    assert_eq!(ferragem(&g, &alvo).unwrap().posicao, mm(60.0));

    // A junção base × lateral corre na profundidade (Y): só dy conta.
    let g = gerar_simples(
        &balcao(),
        &[aj(
            alvo.clone(),
            Mudanca::Deslocar {
                dx: mm(100.0),
                dy: mm(12.0),
                dz: mm(100.0),
            },
        )],
    );
    assert_eq!(ferragem(&g, &alvo).unwrap().posicao, mm(62.0));
}

#[test]
fn trocar_item_que_nao_existe_e_ignorado() {
    let alvo = minifix_base_esq();
    let g = gerar_simples(&balcao(), &[aj(alvo.clone(), Mudanca::TrocarItem(id(999)))]);
    assert_eq!(ferragem(&g, &alvo).unwrap().item, id(MINIFIX));
    assert!(
        g.pendencias
            .iter()
            .any(|p| p.codigo == CodigoPendencia::AjusteIgnorado)
    );
}

#[test]
fn nota_nao_muda_nada() {
    let base = gerar_simples(&balcao(), &[]);
    let g = gerar_simples(
        &balcao(),
        &[
            aj(ch(0, Papel::Base, 0), Mudanca::Nota("conferir".into())),
            aj(minifix_base_esq(), Mudanca::Nota("idem".into())),
        ],
    );
    assert_eq!(g, base);
}

#[test]
fn orfao_volta_a_valer() {
    let ajustes = [
        aj(ch(0, Papel::Base, 0), Mudanca::Nota("ok".into())),
        aj(
            ch(1, Papel::PrateleiraRegulavel, 1),
            Mudanca::Medida {
                campo: Campo::Comprimento,
                valor: Valor::Somar(mm(-8.0)),
            },
        ),
        aj(
            fe(
                TipoFerragem::Suporte,
                Chave::nova(0, Papel::LateralEsquerda, 0),
                Chave::nova(1, Papel::PrateleiraRegulavel, 1),
                0,
            ),
            Mudanca::Suprimir,
        ),
    ];
    // Uma prateleira só: o ajuste da segunda e o do suporte dela ficam órfãos.
    let g = gerar_simples(&balcao(), &ajustes);
    assert_eq!(g.ajustes_orfaos, vec![1, 2]);
    assert_eq!(
        chapa(&g, Papel::PrateleiraRegulavel, 0).comprimento,
        mm(768.0)
    );
    // Com duas prateleiras a segunda reaparece e os ajustes voltam a valer.
    let mut r = balcao();
    if let Conteudo::Livre(itens) = &mut r.trechos[0].interior.conteudo
        && let Some(Item::PrateleirasRegulaveis { quantidade, .. }) = itens.first_mut()
    {
        *quantidade = 2;
    }
    let g = gerar_simples(&r, &ajustes);
    assert!(g.ajustes_orfaos.is_empty());
    assert_eq!(
        chapa(&g, Papel::PrateleiraRegulavel, 0).comprimento,
        mm(768.0)
    );
    assert_eq!(
        chapa(&g, Papel::PrateleiraRegulavel, 1).comprimento,
        mm(760.0)
    );
    assert!(ferragem(&g, &ajustes[2].alvo).is_none());
    assert!(
        ferragem(
            &g,
            &fe(
                TipoFerragem::Suporte,
                Chave::nova(0, Papel::LateralDireita, 0),
                Chave::nova(1, Papel::PrateleiraRegulavel, 1),
                0,
            )
        )
        .is_some()
    );
}

#[test]
fn divisao_inserida_preserva_chaves_e_ajustes() {
    let ajustes = [
        aj(
            ch(0, Papel::LateralEsquerda, 0),
            Mudanca::Fita {
                borda: Borda::C1,
                fita: None,
            },
        ),
        aj(
            ch(1, Papel::PrateleiraRegulavel, 0),
            Mudanca::Medida {
                campo: Campo::Comprimento,
                valor: Valor::Somar(mm(-2.0)),
            },
        ),
    ];
    let antes = gerar_simples(&balcao(), &ajustes);
    let mut r = balcao();
    let prateleiras =
        std::mem::replace(&mut r.trechos[0].interior.conteudo, Conteudo::Livre(vec![]));
    r.trechos[0].interior.conteudo = Conteudo::Dividido {
        sentido: Sentido::Vertical,
        partes: vec![
            Parte::nova(
                Tamanho::Proporcao(1),
                Vao {
                    no: 3,
                    conteudo: prateleiras,
                },
            ),
            Parte::nova(
                Tamanho::Proporcao(1),
                Vao {
                    no: 4,
                    conteudo: Conteudo::Livre(vec![]),
                },
            ),
        ],
    };
    r.proximo_no = 5;
    let g = gerar_simples(&r, &ajustes);
    assert!(g.ajustes_orfaos.is_empty());
    // A junção curta da divisória com a travessa traseira leva só o que cabe (ver
    // `motor::arranjo`): nenhuma pendência.
    assert!(g.pendencias.is_empty(), "{:?}", g.pendencias);
    // Toda chapa de antes continua com a mesma chave.
    let chaves = |g: &Geracao| -> Vec<Chave> {
        g.chapas
            .iter()
            .filter_map(|c| c.chapa.chave().cloned())
            .collect()
    };
    let depois = chaves(&g);
    for k in chaves(&antes) {
        assert!(depois.contains(&k), "sumiu {k}");
    }
    assert!(depois.contains(&Chave::nova(3, Papel::Divisoria, 0)));
    assert_eq!(chapa(&g, Papel::LateralEsquerda, 0).fitas.c1, None);
    // Prateleira no vão esquerdo: (770 − 15) / 2 = 377,5; − 2 de folga; − 2 do ajuste.
    assert_eq!(
        chapa(&g, Papel::PrateleiraRegulavel, 0).comprimento,
        mm(373.5)
    );
}
