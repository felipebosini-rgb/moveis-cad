//! Armário correto, aviso aceito, ordenação, determinismo e informações.

mod verificacao;

use chapas::verificacao::{
    Achado, ChavesPrevistas, Codigo, Contexto, Nivel, aviso_aceito_de, pendentes_de_ciencia,
    pode_exportar, verificar_com, verificar_moveis_com,
};
use modelo::*;
use verificacao::*;

#[test]
fn armario_correto_nao_gera_nenhum_achado() {
    let c = Cenario::armario();
    let projeto = c.construir();
    let achados = verificar_com(&projeto, &contexto_cenario());
    assert!(
        achados.is_empty(),
        "esperava lista vazia, veio: {:#?}",
        achados
            .iter()
            .map(|a| (a.codigo.as_str(), &a.mensagem))
            .collect::<Vec<_>>()
    );
    assert!(pode_exportar(&achados));
    assert!(pendentes_de_ciencia(&achados).is_empty());
}

#[test]
fn armario_correto_como_movel_livre_nao_gera_erro() {
    let mut c = Cenario::armario();
    c.tornar_livre();
    let achados = c.verificar();
    assert!(pode_exportar(&achados), "{achados:#?}");
    assert!(do_codigo(&achados, Codigo::BordaAVistaSemFita).is_empty());
}

#[test]
fn codigos_sao_unicos_e_em_ordem_da_tabela() {
    let textos: Vec<&str> = Codigo::TODOS.iter().map(|c| c.as_str()).collect();
    let esperados: Vec<String> = (1..=33).map(|n| format!("CH{n:03}")).collect();
    assert_eq!(
        textos,
        esperados.iter().map(String::as_str).collect::<Vec<_>>()
    );
    for c in Codigo::TODOS {
        assert_eq!(Codigo::de_texto(c.as_str()), Some(c));
    }
    let erros = Codigo::TODOS
        .iter()
        .filter(|c| c.nivel() == Nivel::Erro)
        .count();
    let avisos = Codigo::TODOS
        .iter()
        .filter(|c| c.nivel() == Nivel::Aviso)
        .count();
    let infos = Codigo::TODOS
        .iter()
        .filter(|c| c.nivel() == Nivel::Informacao)
        .count();
    assert_eq!((erros, avisos, infos), (17, 14, 2));
}

// ---------- aviso aceito ----------

/// Armário com o aviso CH015 (lateral esquerda sem fita na frente).
fn com_aviso_de_fita() -> Cenario {
    let mut c = Cenario::armario();
    c.chapa(LATERAL_ESQ).fitas.c1 = None;
    c
}

fn aceitar(projeto: &mut Projeto, achado: &Achado) {
    let aviso = aviso_aceito_de(achado).expect("aviso pode ser aceito");
    projeto
        .transacao("ciente", |tx| {
            tx.inserir(aviso);
            Ok(())
        })
        .expect("aceita");
}

#[test]
fn aceitar_o_aviso_marca_aceito_e_mudar_a_peca_traz_o_aviso_de_volta() {
    let mut projeto = com_aviso_de_fita().construir();
    let ctx = contexto_cenario();

    let achados = verificar_com(&projeto, &ctx);
    let a = dispara(&achados, Codigo::BordaAVistaSemFita, &[chapa(LATERAL_ESQ)]);
    assert_eq!(a.nivel, Nivel::Aviso);
    assert!(!a.aceito);
    assert_eq!(pendentes_de_ciencia(&achados).len(), 1);
    let a = a.clone();

    aceitar(&mut projeto, &a);
    let achados = verificar_com(&projeto, &ctx);
    let b = dispara(&achados, Codigo::BordaAVistaSemFita, &[chapa(LATERAL_ESQ)]);
    assert!(b.aceito);
    assert_eq!(b.impressao, a.impressao);
    assert!(pendentes_de_ciencia(&achados).is_empty());
    assert!(pode_exportar(&achados));

    // Mudar a peça (qualquer campo dela) muda a impressão: o aviso volta.
    projeto
        .transacao("mudar", |tx| {
            tx.alterar(id::<Chapa>(LATERAL_ESQ), |c| {
                c.largura = mm(559.0);
            })?;
            Ok(())
        })
        .expect("altera");
    let achados = verificar_com(&projeto, &ctx);
    let c = dispara(&achados, Codigo::BordaAVistaSemFita, &[chapa(LATERAL_ESQ)]);
    assert!(!c.aceito);
    assert_ne!(c.impressao, a.impressao);
    assert_eq!(pendentes_de_ciencia(&achados).len(), 1);
}

#[test]
fn mudar_outra_peca_nao_traz_o_aviso_de_volta() {
    let mut projeto = com_aviso_de_fita().construir();
    let ctx = contexto_cenario();
    let a = dispara(
        &verificar_com(&projeto, &ctx),
        Codigo::BordaAVistaSemFita,
        &[chapa(LATERAL_ESQ)],
    )
    .clone();
    aceitar(&mut projeto, &a);
    projeto
        .transacao("mudar outra", |tx| {
            tx.alterar(id::<Chapa>(LATERAL_DIR), |c| c.nome = Some("Outra".into()))?;
            Ok(())
        })
        .expect("altera");
    let achados = verificar_com(&projeto, &ctx);
    assert!(dispara(&achados, Codigo::BordaAVistaSemFita, &[chapa(LATERAL_ESQ)]).aceito);
}

#[test]
fn erro_nunca_e_aceitavel() {
    let mut c = Cenario::armario();
    c.chapa(PORTA).comprimento = Medida::ZERO;
    let mut projeto = c.construir();
    let achados = verificar_com(&projeto, &contexto_cenario());
    let erro = dispara(&achados, Codigo::MedidaDaPeca, &[chapa(PORTA)]);
    assert_eq!(erro.nivel, Nivel::Erro);
    assert!(aviso_aceito_de(erro).is_none());
    assert!(!pode_exportar(&achados));

    // Mesmo que alguém grave um aviso aceito com o código e a impressão do erro, ele não vale.
    let falso = AvisoAceito {
        codigo: erro.codigo.as_str().to_owned(),
        objetos: erro.objetos.clone(),
        impressao: erro.impressao,
    };
    projeto
        .transacao("ciente indevido", |tx| {
            tx.inserir(falso);
            Ok(())
        })
        .expect("grava");
    let achados = verificar_com(&projeto, &contexto_cenario());
    let erro = dispara(&achados, Codigo::MedidaDaPeca, &[chapa(PORTA)]);
    assert!(!erro.aceito);
    assert!(!pode_exportar(&achados));
}

#[test]
fn informacao_nao_pede_ciencia() {
    let mut c = Cenario::armario();
    c.receita().motor = 0;
    let achados = c.verificar();
    let a = dispara(&achados, Codigo::MovelDeMotorAntigo, &[movel()]);
    assert_eq!(a.nivel, Nivel::Informacao);
    assert!(aviso_aceito_de(a).is_none());
    assert!(pendentes_de_ciencia(&achados).is_empty());
    // A informação não bloqueia. O cenário, montado à mão, não tem ferragem nas junções da
    // caixa, e no móvel de outra versão o CH020 confere as junções gravadas: esses são os
    // únicos erros.
    let sem_ch020: Vec<Achado> = achados
        .iter()
        .filter(|a| a.codigo != Codigo::JuncaoSemFerragem)
        .cloned()
        .collect();
    assert!(pode_exportar(&sem_ch020), "{achados:#?}");
}

#[test]
fn aviso_do_movel_nao_volta_quando_o_movel_so_muda_de_lugar() {
    let mut c = Cenario::armario();
    c.movel().ajustes.push(Ajuste {
        alvo: Alvo::Chapa(Chave::nova(9, Papel::Base, 0)),
        mudanca: Mudanca::Nota("peça que não existe mais".into()),
    });
    let mut projeto = c.construir();
    let previsao = PrevisaoFalsa(Some(ChavesPrevistas::default()));
    let ctx = contexto_cenario().com_previsao(&previsao);
    let a = dispara(
        &verificar_com(&projeto, &ctx),
        Codigo::AjusteOrfao,
        &[movel()],
    )
    .clone();
    aceitar(&mut projeto, &a);

    // Arrastar o armário pela planta não traz o aviso de volta.
    projeto
        .transacao("arrastar", |tx| {
            tx.alterar(id::<Movel>(MOVEL), |m| {
                m.posicao = Transformacao::translacao(500.0, 300.0, 0.0);
                m.nome = "Armário da esquerda".into();
            })?;
            Ok(())
        })
        .expect("move");
    let achados = verificar_com(&projeto, &ctx);
    assert!(dispara(&achados, Codigo::AjusteOrfao, &[movel()]).aceito);

    // Acrescentar outro ajuste muda o conteúdo que o usuário viu: o aviso volta.
    projeto
        .transacao("outro ajuste", |tx| {
            tx.alterar(id::<Movel>(MOVEL), |m| {
                m.ajustes.push(Ajuste {
                    alvo: Alvo::Chapa(Chave::nova(8, Papel::Tampo, 0)),
                    mudanca: Mudanca::Suprimir,
                });
            })?;
            Ok(())
        })
        .expect("ajusta");
    let achados = verificar_com(&projeto, &ctx);
    assert!(!dispara(&achados, Codigo::AjusteOrfao, &[movel()]).aceito);
}

// ---------- ordenação e determinismo ----------

/// Dois móveis com defeitos, para ver a ordenação.
fn dois_moveis() -> (Projeto, Id<Movel>, Id<Movel>) {
    let mut c = Cenario::armario();
    c.chapa(PORTA).comprimento = Medida::ZERO;
    c.chapa(LATERAL_ESQ).fitas.c1 = None;
    let mut projeto = c.construir();
    let outro: Id<Movel> = id(MOVEL + 1);
    projeto
        .transacao("segundo móvel", |tx| {
            tx.inserir_com_id(
                outro,
                Movel {
                    proximo_numero_peca: 1,
                    ambiente: id(AMBIENTE),
                    nome: "Livre".into(),
                    posicao: Transformacao::identidade(),
                    receita: None,
                    ajustes: vec![],
                    encostado_em: None,
                    etiquetas: vec![],
                    numero: 0,
                    bancada: None,
                },
            )?;
            let mut p = chapa_alinhada(
                Papel::Outro("Nicho".into()),
                0,
                [100.0, 0.0, 15.0],
                [(0, true), (1, true), (2, true)],
                [0.0, 0.0, 0.0],
                MDF15,
            );
            p.movel = outro;
            p.origem = Origem::Manual;
            tx.inserir_com_id(id::<Chapa>(900), p)?;
            Ok(())
        })
        .expect("insere");
    (projeto, id(MOVEL), outro)
}

#[test]
fn saida_e_ordenada_e_deterministica() {
    let (projeto, a, b) = dois_moveis();
    let ctx = contexto_cenario();
    let primeira = verificar_com(&projeto, &ctx);
    let segunda = verificar_com(&projeto.clone(), &ctx);
    assert_eq!(primeira, segunda);

    let chaves: Vec<_> = primeira
        .iter()
        .map(|x| (x.movel, x.codigo, x.objetos.clone()))
        .collect();
    let mut ordenadas = chaves.clone();
    ordenadas.sort();
    assert_eq!(chaves, ordenadas);
    assert!(primeira.iter().any(|x| x.movel == Some(a)));
    assert!(primeira.iter().any(|x| x.movel == Some(b)));
}

#[test]
fn verificar_moveis_da_so_os_moveis_pedidos() {
    let (projeto, a, b) = dois_moveis();
    let ctx = contexto_cenario();
    let todos = verificar_com(&projeto, &ctx);
    let so_a = verificar_moveis_com(&projeto, &[a], &ctx);
    let so_b = verificar_moveis_com(&projeto, &[b], &ctx);
    assert!(so_a.iter().all(|x| x.movel == Some(a)));
    assert!(so_b.iter().all(|x| x.movel == Some(b)));
    assert!(!so_a.is_empty() && !so_b.is_empty());
    let filtrado: Vec<&Achado> = todos.iter().filter(|x| x.movel == Some(a)).collect();
    assert_eq!(so_a.iter().collect::<Vec<_>>(), filtrado);
    // Repetido e fora de ordem não muda nada; móvel que não existe é ignorado.
    let inexistente: Id<Movel> = id(999_999);
    let misto = verificar_moveis_com(&projeto, &[b, a, a, inexistente], &ctx);
    assert_eq!(misto.len(), so_a.len() + so_b.len());
    assert!(verificar_moveis_com(&projeto, &[], &ctx).is_empty());
}

// ---------- informações ----------

fn catalogo(material: u32, ferragem: u32) -> CatalogoFalso {
    let mut c = CatalogoFalso::default();
    c.materiais.insert("MDF-BR-15".into(), material);
    c.ferragens.insert("DOB35".into(), ferragem);
    c
}

#[test]
fn revisao_antiga_de_material_e_informacao() {
    let projeto = Cenario::armario().construir();
    // Material com revisão 3 no projeto.
    let igual = catalogo(3, 2);
    let achados = verificar_com(&projeto, &contexto_cenario().com_catalogo(&igual));
    nao_dispara(&achados, Codigo::RevisaoAntigaNoCatalogo);

    let nova = catalogo(4, 2);
    let achados = verificar_com(&projeto, &contexto_cenario().com_catalogo(&nova));
    let a = dispara(&achados, Codigo::RevisaoAntigaNoCatalogo, &[movel()]);
    assert_eq!(a.nivel, Nivel::Informacao);
    assert!(a.mensagem.contains("MDF-BR-15"), "{}", a.mensagem);
    assert!(a.mensagem.contains("revisão 3"), "{}", a.mensagem);
    assert!(a.mensagem.contains("a 4"), "{}", a.mensagem);
    assert!(pode_exportar(&achados));
}

#[test]
fn revisao_antiga_de_ferragem_e_informacao() {
    let projeto = Cenario::armario().construir();
    // Ferragem com revisão 2 no projeto.
    let igual = catalogo(3, 2);
    nao_dispara(
        &verificar_com(&projeto, &contexto_cenario().com_catalogo(&igual)),
        Codigo::RevisaoAntigaNoCatalogo,
    );
    let nova = catalogo(3, 3);
    let achados = verificar_com(&projeto, &contexto_cenario().com_catalogo(&nova));
    let a = dispara(&achados, Codigo::RevisaoAntigaNoCatalogo, &[movel()]);
    assert!(a.mensagem.contains("DOB35"), "{}", a.mensagem);
}

#[test]
fn sem_catalogo_nao_avalia_revisao() {
    let projeto = Cenario::armario().construir();
    nao_dispara(
        &verificar_com(&projeto, &contexto_cenario()),
        Codigo::RevisaoAntigaNoCatalogo,
    );
}

#[test]
fn item_que_nenhum_movel_usa_sai_no_achado_do_projeto() {
    let mut c = Cenario::armario();
    // Um material do projeto que nenhum móvel usa.
    c.materiais
        .insert(77, material_chapa("MDF Cinza 15", "MDF-CZ-15", 15.0, false));
    let projeto = c.construir();
    let mut cat = catalogo(3, 2);
    cat.materiais.insert("MDF-CZ-15".into(), 9);
    let ctx = contexto_cenario().com_catalogo(&cat);

    let achados = verificar_com(&projeto, &ctx);
    let a = do_codigo(&achados, Codigo::RevisaoAntigaNoCatalogo);
    assert_eq!(a.len(), 1);
    assert_eq!(a[0].movel, None);
    assert!(a[0].objetos.is_empty());
    assert!(a[0].mensagem.contains("MDF-CZ-15"));

    // A verificação por móvel não traz o achado do projeto.
    let so_movel = verificar_moveis_com(&projeto, &[id(MOVEL)], &ctx);
    nao_dispara(&so_movel, Codigo::RevisaoAntigaNoCatalogo);
}

#[test]
fn movel_de_motor_antigo_e_informacao() {
    let mut c = Cenario::armario();
    c.receita().motor = 1;
    let projeto = c.construir();
    // Mesma versão: nada.
    nao_dispara(
        &verificar_com(&projeto, &contexto_cenario().com_versao_motor(1)),
        Codigo::MovelDeMotorAntigo,
    );
    // Versão atual maior: informação.
    let achados = verificar_com(&projeto, &contexto_cenario().com_versao_motor(2));
    let a = dispara(&achados, Codigo::MovelDeMotorAntigo, &[movel()]);
    assert_eq!(a.nivel, Nivel::Informacao);
    assert!(a.mensagem.contains("versão 1"), "{}", a.mensagem);
    assert!(a.mensagem.contains("é a 2"), "{}", a.mensagem);
    // Versão atual menor que a do móvel (arquivo de programa mais novo): informação própria.
    let achados = verificar_com(&projeto, &contexto_cenario().com_versao_motor(0));
    let a = dispara(&achados, Codigo::MovelDeMotorAntigo, &[movel()]);
    assert!(a.mensagem.contains("programa mais novo"), "{}", a.mensagem);
}

#[test]
fn contexto_padrao_usa_a_versao_do_motor() {
    assert_eq!(Contexto::default().versao_motor, chapas::VERSAO_MOTOR);
    assert_eq!(Contexto::novo().versao_motor, chapas::VERSAO_MOTOR);
}

// ---------- lateral à vista com tamponamento (CH031) ----------

/// Armário com a lateral à vista (`lateral_a_vista`) e o tamponamento marcado no lado `lado`.
fn com_tamponamento(lateral_a_vista: [bool; 2], lado: LadoDoTamponamento) -> Cenario {
    let mut c = Cenario::armario();
    c.receita().trechos[0].caixa.lateral_a_vista = lateral_a_vista;
    c.receita().trechos[0].acabamentos.tamponamento[lado.indice()] = Some(Tamponamento {
        material: None,
        avanco_frontal: None,
    });
    c
}

#[test]
fn lateral_a_vista_coberta_por_tamponamento_da_aviso() {
    let achados = com_tamponamento([true, false], LadoDoTamponamento::Esquerdo).verificar();
    let ch031 = do_codigo(&achados, Codigo::LateralAVistaComTamponamento);
    assert_eq!(ch031.len(), 1, "{achados:#?}");
    assert_eq!(ch031[0].nivel, Nivel::Aviso);
    assert!(
        ch031[0].mensagem.starts_with(
            "a lateral esquerda do trecho A está marcada à vista, mas está coberta por \
             tamponamento: a fita dela fica escondida"
        ),
        "{}",
        ch031[0].mensagem
    );
    assert!(
        ch031[0]
            .mensagem
            .ends_with("Desmarque a lateral à vista ou aceite o aviso.")
    );
}

#[test]
fn lado_direito_a_vista_e_tamponado_do_mesmo_lado_da_aviso() {
    let achados = com_tamponamento([false, true], LadoDoTamponamento::Direito).verificar();
    let ch031 = do_codigo(&achados, Codigo::LateralAVistaComTamponamento);
    assert_eq!(ch031.len(), 1, "{achados:#?}");
    assert!(ch031[0].mensagem.contains("a lateral direita do trecho A"));
}

#[test]
fn so_tamponamento_sem_lateral_a_vista_nao_da_aviso() {
    let achados = com_tamponamento([false, false], LadoDoTamponamento::Esquerdo).verificar();
    assert!(do_codigo(&achados, Codigo::LateralAVistaComTamponamento).is_empty());
}

#[test]
fn lateral_a_vista_sem_tamponamento_do_mesmo_lado_nao_da_aviso() {
    let achados = com_tamponamento([true, false], LadoDoTamponamento::Direito).verificar();
    assert!(do_codigo(&achados, Codigo::LateralAVistaComTamponamento).is_empty());
}
