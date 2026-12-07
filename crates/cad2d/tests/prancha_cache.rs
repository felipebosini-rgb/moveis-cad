//! O cache das vistas: a chave (identidade do projeto, vista, versão, definição, limites,
//! opções), o teto de entradas e de bytes estimados, a prancha com mais vistas que a capacidade
//! e que `vale()` diz o mesmo que `obter()` (achados I2, I3, M4 e M6 da revisão do PR 6A, com as
//! sondas S03 portadas).

mod comum_prancha;
mod comum_vistas;

use std::sync::Arc;

use cad2d::exibicao::OpcoesExibicao;
use cad2d::prancha::*;
use cad2d::vistas::LimitesDaVista;
use comum_prancha::*;
use comum_vistas::*;
use modelo::{
    DefinicaoDeVista, DirecaoCardeal, EscalaDaVista, EscopoDaVista, Id, LadoReferencia, Parede,
    Projeto, TipoDaVista,
};

fn projeto() -> (Projeto, modelo::Id<DefinicaoDeVista>) {
    let mut p = Projeto::novo("c");
    let amb = ambiente(&mut p, "A", None);
    parede(
        &mut p,
        amb,
        (0.0, 0.0),
        (4000.0, 0.0),
        150.0,
        LadoReferencia::Centro,
    );
    let v = vista_nova(
        &mut p,
        "Planta",
        50,
        TipoDaVista::Planta {
            escopo: EscopoDaVista::Nivel { nivel: None },
        },
    );
    (p, v)
}

#[test]
fn mesma_versao_devolve_o_mesmo_objeto_e_versao_nova_gera_de_novo() {
    let (p, v) = projeto();
    let mut c = CacheDeVistas::novo();
    let l = LimitesDaVista::default();
    let o = OpcoesExibicao::default();
    let a = c.obter(&p, v, versao(1), l, &o);
    let b = c.obter(&p, v, versao(1), l, &o);
    assert!(Arc::ptr_eq(&a, &b), "o mesmo objeto, sem gerar");
    assert_eq!((c.geradas(), c.acertos()), (1, 1));
    assert!(c.vale(&p, v, versao(1), l, &o));
    assert!(!c.vale(&p, v, versao(2), l, &o));
    let d = c.obter(&p, v, versao(2), l, &o);
    assert!(!Arc::ptr_eq(&a, &d));
    assert_eq!(c.geradas(), 2);
    // O mesmo conteúdo (o modelo não mudou): geração determinística.
    assert_eq!(a.exibicao.primitivas, d.exibicao.primitivas);
}

#[test]
fn mudar_a_definicao_invalida_mesmo_sem_subir_a_versao() {
    let (mut p, v) = projeto();
    let mut c = CacheDeVistas::novo();
    let l = LimitesDaVista::default();
    let o = OpcoesExibicao::default();
    let a = c.obter(&p, v, versao(1), l, &o);
    p.transacao("escala", |tx| {
        tx.alterar(v, |x: &mut DefinicaoDeVista| {
            x.escala = EscalaDaVista::nova(100).unwrap();
        })
    })
    .unwrap();
    assert!(!c.vale(&p, v, versao(1), l, &o));
    let b = c.obter(&p, v, versao(1), l, &o);
    assert!(!Arc::ptr_eq(&a, &b));
    assert_eq!(b.definicao.as_ref().unwrap().escala.denominador(), 100);
    // Outros limites também invalidam.
    let menor = LimitesDaVista {
        max_paredes: 1,
        ..l
    };
    c.obter(&p, v, versao(1), menor, &o);
    assert_eq!(c.geradas(), 3);
}

#[test]
fn o_cache_tem_teto_e_sai_a_menos_usada() {
    let (mut p, v1) = projeto();
    let outras: Vec<_> = (0..4)
        .map(|i| {
            vista_nova(
                &mut p,
                &format!("V{i}"),
                50,
                TipoDaVista::Planta {
                    escopo: EscopoDaVista::Nivel { nivel: None },
                },
            )
        })
        .collect();
    let mut c = CacheDeVistas::com_capacidade(3);
    assert_eq!(c.max_entradas(), 3);
    let l = LimitesDaVista::default();
    let o = OpcoesExibicao::default();
    c.obter(&p, v1, versao(1), l, &o);
    c.obter(&p, outras[0], versao(1), l, &o);
    c.obter(&p, outras[1], versao(1), l, &o);
    c.obter(&p, v1, versao(1), l, &o); // v1 foi usada de novo: a menos usada agora é outras[0]
    c.obter(&p, outras[2], versao(1), l, &o);
    assert_eq!(c.len(), 3);
    assert!(c.vale(&p, v1, versao(1), l, &o));
    assert!(!c.vale(&p, outras[0], versao(1), l, &o));
    assert!(c.vale(&p, outras[1], versao(1), l, &o) && c.vale(&p, outras[2], versao(1), l, &o));
    c.esquecer(v1);
    assert!(!c.vale(&p, v1, versao(1), l, &o));
    c.limpar();
    assert_eq!(c.bytes(), 0);
    assert!(c.is_empty());
    // Capacidade zero vale um.
    assert_eq!(CacheDeVistas::com_capacidade(0).max_entradas(), 1);
}

#[test]
fn vista_que_nao_existe_e_indisponivel_e_nao_entra_em_panico() {
    let (p, _) = projeto();
    let mut c = CacheDeVistas::novo();
    let fantasma = modelo::Id::<DefinicaoDeVista>::novo();
    let r = c.obter(
        &p,
        fantasma,
        versao(1),
        LimitesDaVista::default(),
        &OpcoesExibicao::default(),
    );
    assert!(matches!(r.estado, EstadoDaVista::Indisponivel(_)));
    assert!(r.exibicao.primitivas.is_empty());
    let docs = gerar_documentos_da_vista(&p, fantasma, LimitesDaVista::default());
    assert!(docs.gerada.modelo.is_empty() && docs.livre.is_none());
}

// ---------------------------------------------------------------------------------------------
// I3: a chave identifica o projeto (sonda S03a)
// ---------------------------------------------------------------------------------------------

fn com_parede(fim: f64) -> (Projeto, Id<Parede>) {
    let mut p = Projeto::novo("Cache");
    let amb = ambiente(&mut p, "Sala", None);
    let a = parede(
        &mut p,
        amb,
        (0.0, 0.0),
        (fim, 0.0),
        150.0,
        LadoReferencia::Centro,
    );
    (p, a)
}

/// A largura, em mm de papel, da parede desenhada na prancha.
fn largura_da_parede(r: &ExibicaoDaPrancha) -> f64 {
    let (mut x0, mut x1) = (f64::INFINITY, f64::NEG_INFINITY);
    for p in &r.exibicao.primitivas {
        if &*p.camada == "AX-PAREDE" {
            for (x, _) in pontos(p) {
                x0 = x0.min(x);
                x1 = x1.max(x);
            }
        }
    }
    x1 - x0
}

#[test]
fn cache_compartilhado_nao_serve_a_vista_de_outro_projeto() {
    // Projeto A: parede de 5000 mm, planta 1:50, prancha com uma janela.
    let (mut a, _) = com_parede(5000.0);
    let v = vista_nova(
        &mut a,
        "Planta",
        50,
        TipoDaVista::Planta {
            escopo: EscopoDaVista::Nivel { nivel: None },
        },
    );
    let (pr, d) = criar_prancha(&mut a, "P", 1);
    pr_na_folha(
        &mut a,
        d,
        janela_de_vista(2, Some(v), (210.0, 150.0), (380.0, 250.0), (2500.0, 0.0)),
    );
    // Projeto B: a MESMA obra (mesmos ids) com a parede de 8000 mm: a cópia de "Salvar como"
    // editada, ou o arquivo reaberto depois de descartar as mudanças. A sessão de B também
    // começa na versão 0.
    let mut b = a.clone();
    let parede_id = b.paredes().iter().next().unwrap().0;
    alterar_parede(&mut b, parede_id, |x| x.fim.x = 8000.0);

    let (ident_a, ident_b) = (IdentidadeDoProjeto::nova(), IdentidadeDoProjeto::nova());
    assert_ne!(ident_a, ident_b);
    let opcoes = OpcoesDaPrancha::default();
    let mut cache = CacheDeVistas::novo();
    let ra = montar_prancha(
        &a,
        pr,
        VersaoDoModelo::nova(ident_a, 0),
        &mut cache,
        &opcoes,
    )
    .unwrap();
    let rb = montar_prancha(
        &b,
        pr,
        VersaoDoModelo::nova(ident_b, 0),
        &mut cache,
        &opcoes,
    )
    .unwrap();
    let rb_certo = montar_prancha(
        &b,
        pr,
        VersaoDoModelo::nova(ident_b, 0),
        &mut CacheDeVistas::novo(),
        &opcoes,
    )
    .unwrap();
    assert!((largura_da_parede(&ra) - 100.0).abs() < 0.01);
    assert_eq!(rb.vistas_do_cache, 0, "a vista de A não serve a B");
    assert!(
        (largura_da_parede(&rb) - 160.0).abs() < 0.01,
        "B mostra a parede de B: {}",
        largura_da_parede(&rb)
    );
    assert_eq!(rb.exibicao.primitivas, rb_certo.exibicao.primitivas);
    // O cache serve ao projeto de volta se a identidade é a mesma (A de novo: gera, pois B
    // tomou o lugar; a seguinte acerta).
    let a2 = montar_prancha(
        &a,
        pr,
        VersaoDoModelo::nova(ident_a, 0),
        &mut cache,
        &opcoes,
    )
    .unwrap();
    assert!((largura_da_parede(&a2) - 100.0).abs() < 0.01);
    let a3 = montar_prancha(
        &a,
        pr,
        VersaoDoModelo::nova(ident_a, 0),
        &mut cache,
        &opcoes,
    )
    .unwrap();
    assert_eq!(a3.vistas_do_cache, 1);
}

#[test]
fn identidades_novas_sao_todas_diferentes() {
    let todas: std::collections::HashSet<_> =
        (0..100).map(|_| IdentidadeDoProjeto::nova()).collect();
    assert_eq!(todas.len(), 100);
    assert_eq!(
        IdentidadeDoProjeto::de_numero(5),
        IdentidadeDoProjeto::de_numero(5)
    );
}

// ---------------------------------------------------------------------------------------------
// M4: prancha com mais vistas que a capacidade (sonda S03b)
// ---------------------------------------------------------------------------------------------

/// Uma prancha A0 com `n` janelas de vista, cada uma de uma vista diferente.
fn prancha_com_vistas(n: usize) -> (Projeto, modelo::Id<modelo::Prancha>) {
    let (mut p, parede_id) = com_parede(5000.0);
    let mut vistas: Vec<Id<DefinicaoDeVista>> = Vec::new();
    for i in 0..n {
        let tipo = if i % 2 == 0 {
            TipoDaVista::Planta {
                escopo: EscopoDaVista::Nivel { nivel: None },
            }
        } else {
            TipoDaVista::Elevacao {
                parede: parede_id,
                olhando_para: DirecaoCardeal::Norte,
            }
        };
        vistas.push(vista_nova(&mut p, &format!("Vista {i}"), 50, tipo));
    }
    let (pr, d) = p
        .transacao("prancha A0", |tx| {
            let id = tx.criar_prancha(modelo::Prancha::nova(
                "Muitas vistas",
                1,
                modelo::FormatoDaPrancha::Normalizado {
                    serie: modelo::SerieDePapel::A0,
                    orientacao: modelo::Orientacao::Paisagem,
                },
            ))?;
            let d = tx.garantir_desenho_da_prancha(id)?;
            Ok((id, d))
        })
        .unwrap()
        .0;
    for (i, v) in vistas.iter().enumerate() {
        let (cx, cy) = (
            100.0 + 180.0 * (i % 6) as f64,
            100.0 + 200.0 * (i / 6) as f64,
        );
        pr_na_folha(
            &mut p,
            d,
            janela_de_vista(
                i32::try_from(i).unwrap() + 2,
                Some(*v),
                (cx, cy),
                (170.0, 150.0),
                (2500.0, 0.0),
            ),
        );
    }
    (p, pr)
}

#[test]
fn prancha_com_mais_vistas_que_a_capacidade_acerta_na_segunda_montagem() {
    let n = MAX_VISTAS_NO_CACHE + 1;
    let (p, pr) = prancha_com_vistas(n);
    let mut cache = CacheDeVistas::novo();
    let opcoes = OpcoesDaPrancha::default();
    let mut linhas = Vec::new();
    for _ in 0..3 {
        let r = montar_prancha(&p, pr, versao(7), &mut cache, &opcoes).unwrap();
        linhas.push((r.vistas_geradas, r.vistas_do_cache));
    }
    assert_eq!(linhas[0], (n, 0));
    assert_eq!(
        linhas[1],
        (0, n),
        "{linhas:?}: antes da correção era ({n}, 0)"
    );
    assert_eq!(linhas[2], (0, n));
    assert_eq!(
        cache.len(),
        n,
        "a capacidade subiu para as vistas da prancha"
    );
}

#[test]
fn o_orcamento_de_bytes_manda_mesmo_com_a_prancha_grande() {
    let n = MAX_VISTAS_NO_CACHE + 1;
    let (p, pr) = prancha_com_vistas(n);
    // Mede quanto pesa cada vista e dá orçamento para cerca de metade delas.
    let mut medida = CacheDeVistas::novo();
    let opcoes = OpcoesDaPrancha::default();
    montar_prancha(&p, pr, versao(1), &mut medida, &opcoes).unwrap();
    let total = medida.bytes();
    assert!(total > 0);
    let orcamento = total / 2;
    let mut cache = CacheDeVistas::com_limites(MAX_VISTAS_NO_CACHE, orcamento);
    let r1 = montar_prancha(&p, pr, versao(1), &mut cache, &opcoes).unwrap();
    // Dentro da montagem todas as vistas foram usadas; ao terminar, o que passa do orçamento sai.
    assert_eq!(r1.vistas_geradas, n);
    assert!(
        cache.bytes() <= orcamento,
        "{} > {orcamento}",
        cache.bytes()
    );
    assert!(cache.len() < n && !cache.is_empty());
    // A segunda montagem acerta as que couberam (não fica em zero).
    let r2 = montar_prancha(&p, pr, versao(1), &mut cache, &opcoes).unwrap();
    assert!(
        r2.vistas_do_cache > 0 && r2.vistas_do_cache < n,
        "{}",
        r2.vistas_do_cache
    );
    assert!(cache.bytes() <= orcamento);
}

// ---------------------------------------------------------------------------------------------
// I2: limite por bytes estimados
// ---------------------------------------------------------------------------------------------

#[test]
fn o_cache_tem_teto_de_bytes_e_guarda_so_as_primitivas() {
    let (mut p, v1) = projeto();
    let outras: Vec<_> = (0..4)
        .map(|i| {
            vista_nova(
                &mut p,
                &format!("V{i}"),
                50,
                TipoDaVista::Planta {
                    escopo: EscopoDaVista::Nivel { nivel: None },
                },
            )
        })
        .collect();
    let (l, o) = (LimitesDaVista::default(), OpcoesExibicao::default());
    let mut sozinho = CacheDeVistas::novo();
    let vista = sozinho.obter(&p, v1, versao(1), l, &o);
    let uma = vista.bytes_estimados();
    assert_eq!(sozinho.bytes(), uma);
    // A estimativa cobre pelo menos as primitivas guardadas.
    assert!(
        uma >= vista.exibicao.primitivas.len() * std::mem::size_of::<cad2d::exibicao::Primitiva>()
    );
    assert_eq!(CacheDeVistas::novo().max_bytes(), MAX_BYTES_DO_CACHE);

    // Orçamento para duas vistas e meia: a quarta insere e a menos usada sai, pela contagem de
    // bytes, não pela de entradas (que é de 16).
    let mut c = CacheDeVistas::com_limites(MAX_VISTAS_NO_CACHE, uma * 5 / 2);
    c.obter(&p, v1, versao(1), l, &o);
    c.obter(&p, outras[0], versao(1), l, &o);
    c.obter(&p, v1, versao(1), l, &o);
    c.obter(&p, outras[1], versao(1), l, &o);
    assert_eq!(c.len(), 2);
    assert!(c.bytes() <= uma * 5 / 2);
    assert!(c.vale(&p, v1, versao(1), l, &o));
    assert!(c.vale(&p, outras[1], versao(1), l, &o));
    assert!(!c.vale(&p, outras[0], versao(1), l, &o));
    // Uma vista maior que o orçamento todo fica guardada sozinha (a prancha precisa dela).
    let mut minimo = CacheDeVistas::com_limites(MAX_VISTAS_NO_CACHE, 1);
    minimo.obter(&p, v1, versao(1), l, &o);
    minimo.obter(&p, outras[0], versao(1), l, &o);
    assert_eq!(minimo.len(), 1);
    assert!(minimo.vale(&p, outras[0], versao(1), l, &o));
}

#[test]
fn os_documentos_da_vista_saem_sob_demanda_e_batem_com_as_primitivas() {
    let (p, v) = projeto();
    let (l, o) = (LimitesDaVista::default(), OpcoesExibicao::default());
    let docs = gerar_documentos_da_vista(&p, v, l);
    assert!(!docs.gerada.modelo.is_empty());
    assert!(docs.livre.is_none(), "a vista não tem desenho livre");
    let vista = gerar_vista(&p, v, l, &o);
    assert!(!vista.exibicao.primitivas.is_empty());
    assert!(matches!(vista.estado, EstadoDaVista::Pronta));
}

// ---------------------------------------------------------------------------------------------
// M6: `vale()` diz o mesmo que `obter()` (sonda S03c)
// ---------------------------------------------------------------------------------------------

#[test]
fn vale_confere_limites_e_opcoes_como_obter() {
    let (p, v) = projeto();
    let mut c = CacheDeVistas::novo();
    let (l, o) = (LimitesDaVista::default(), OpcoesExibicao::default());
    c.obter(&p, v, versao(1), l, &o);
    let outras = OpcoesExibicao {
        tolerancia_mm: 0.5,
        ..OpcoesExibicao::default()
    };
    let menor = LimitesDaVista {
        max_paredes: 1,
        ..l
    };
    let outro_projeto = VersaoDoModelo::nova(IdentidadeDoProjeto::de_numero(99), 1);
    assert!(c.vale(&p, v, versao(1), l, &o));
    assert!(!c.vale(&p, v, versao(1), l, &outras));
    assert!(!c.vale(&p, v, versao(1), menor, &o));
    assert!(!c.vale(&p, v, outro_projeto, l, &o));
    // E cada "não vale" é uma geração de verdade em `obter()`; o "vale" é um acerto.
    let antes = (c.geradas(), c.acertos());
    c.obter(&p, v, versao(1), l, &o);
    assert_eq!((c.geradas(), c.acertos()), (antes.0, antes.1 + 1));
    c.obter(&p, v, versao(1), l, &outras);
    assert_eq!(c.geradas(), antes.0 + 1);
}
