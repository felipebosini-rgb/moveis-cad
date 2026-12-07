//! A prancha com entrada ruim: janela sem vista, vista apagada, alvo da vista sumido, escala
//! gravada na janela diferente da da vista, números absurdos, prancha sem desenho.

mod comum_prancha;
mod comum_vistas;

use std::time::Instant;

use cad2d::exibicao::{Exibicao, FormaPrimitiva};
use cad2d::prancha::*;
use comum_prancha::*;
use comum_vistas::*;
use modelo::{
    Desenho2D, DirecaoCardeal, EscopoDaVista, Forma2D, Id, LadoReferencia, Linha, Parede, Prancha,
    Projeto, TipoDaVista, Vetor3D,
};

struct Base {
    p: Projeto,
    parede: Id<Parede>,
    planta: Id<modelo::DefinicaoDeVista>,
    elevacao: Id<modelo::DefinicaoDeVista>,
    prancha: Id<Prancha>,
    desenho: Id<Desenho2D>,
}

fn base() -> Base {
    let mut p = Projeto::novo("Hostil");
    let amb = ambiente(&mut p, "Sala", None);
    let parede = parede(
        &mut p,
        amb,
        (0.0, 0.0),
        (5000.0, 0.0),
        150.0,
        LadoReferencia::Centro,
    );
    let planta = vista_nova(
        &mut p,
        "Planta",
        50,
        TipoDaVista::Planta {
            escopo: EscopoDaVista::Nivel { nivel: None },
        },
    );
    let elevacao = vista_nova(
        &mut p,
        "Elevação",
        25,
        TipoDaVista::Elevacao {
            parede,
            olhando_para: DirecaoCardeal::Norte,
        },
    );
    let (prancha, desenho) = criar_prancha(&mut p, "P1", 1);
    pr_na_folha(
        &mut p,
        desenho,
        janela_de_vista(
            2,
            Some(planta),
            (95.0, 160.0),
            (130.0, 120.0),
            (2500.0, 1500.0),
        ),
    );
    pr_na_folha(
        &mut p,
        desenho,
        janela_de_vista(
            3,
            Some(elevacao),
            (290.0, 175.0),
            (240.0, 130.0),
            (2500.0, 1350.0),
        ),
    );
    Base {
        p,
        parede,
        planta,
        elevacao,
        prancha,
        desenho,
    }
}

fn montar(b: &Base, n: u64) -> ExibicaoDaPrancha {
    montar_prancha(
        &b.p,
        b.prancha,
        versao(n),
        &mut CacheDeVistas::novo(),
        &OpcoesDaPrancha::default(),
    )
    .expect("montar")
}

fn codigos(r: &ExibicaoDaPrancha) -> Vec<CodigoDoAvisoDaPrancha> {
    r.avisos.iter().map(|a| a.codigo).collect()
}

/// Quantas primitivas têm recorte começando em `min` (o conteúdo da janela).
fn conteudo(x: &Exibicao, min: (f64, f64)) -> usize {
    x.primitivas
        .iter()
        .filter(|p| {
            p.recorte
                .as_ref()
                .is_some_and(|r| (r.min.x - min.0).abs() < 1e-6 && (r.min.y - min.1).abs() < 1e-6)
        })
        .count()
}

const PLANTA: (f64, f64) = (30.0, 100.0);
const ELEVACAO: (f64, f64) = (170.0, 110.0);

#[test]
fn janela_sem_vista_mostra_o_desenho_da_prancha_como_antes_da_6a() {
    let mut b = base();
    // O desenho da prancha tem uma linha de 1000 mm no modelo; a janela sem vista a mostra na
    // escala gravada nela (altura da janela / altura da vista = 1/20).
    b.p.transacao("linha", |tx| {
        tx.alterar(b.desenho, |d: &mut Desenho2D| {
            d.documento.modelo.push(modelo::Entidade2D {
                id: Id::novo(),
                comuns: modelo::Propriedades::default(),
                forma: Forma2D::Linha(Linha {
                    inicio: Vetor3D::novo(0.0, 0.0, 0.0),
                    fim: Vetor3D::novo(1000.0, 0.0, 0.0),
                }),
            });
            let mut j = janela_de_vista(4, None, (60.0, 60.0), (80.0, 40.0), (500.0, 0.0));
            if let Forma2D::Janela(w) = &mut j.forma {
                w.altura_vista = 800.0; // 40 mm de janela / 800 mm = 1:20
            }
            d.documento.folhas[0].entidades.push(j);
        })
    })
    .unwrap();
    let opcoes = OpcoesDaPrancha {
        moldura_e_carimbo: false,
        ..OpcoesDaPrancha::default()
    };
    let r = montar_prancha(
        &b.p,
        b.prancha,
        versao(1),
        &mut CacheDeVistas::novo(),
        &opcoes,
    )
    .unwrap();
    let (_, d) = b.p.vista().desenho_da_prancha(b.prancha).unwrap();
    // O que a exibição de folha de sempre dá para a janela sem vista.
    let antigo = Exibicao::montar_folha(&d.documento, &d.documento.folhas[0], &Default::default());
    let da_janela = |x: &Exibicao| -> Vec<_> {
        x.primitivas
            .iter()
            .filter(|p| {
                p.recorte
                    .as_ref()
                    .is_some_and(|r| (r.min.x - 20.0).abs() < 1e-6)
                    && matches!(p.forma, FormaPrimitiva::Segmento { .. })
            })
            .map(|p| p.forma.clone())
            .collect()
    };
    let (novo, velho) = (da_janela(&r.exibicao), da_janela(&antigo));
    assert!(!velho.is_empty(), "a linha aparece na janela sem vista");
    assert_eq!(novo, velho);
    // 1000 mm a 1:20 são 50 mm.
    let FormaPrimitiva::Segmento { a, b: fim } = &novo[0] else {
        unreachable!()
    };
    assert!(((fim.x - a.x).abs() - 50.0).abs() < 1e-6);
    let sit = r.janelas.iter().find(|j| j.numero == 4).unwrap().situacao;
    assert_eq!(sit, SituacaoDaJanela::DoModelo);
}

#[test]
fn vista_apagada_vira_borda_com_aviso_e_desfazer_traz_tudo_de_volta() {
    let mut b = base();
    let inteira = montar(&b, 1);
    assert!(inteira.avisos.is_empty(), "{:?}", inteira.avisos);
    let ((), registro) =
        b.p.transacao("apagar vista", |tx| tx.remover_vista_em_cascata(b.elevacao))
            .unwrap();
    let r = montar(&b, 2);
    assert_eq!(conteudo(&r.exibicao, ELEVACAO), 0, "só a borda");
    assert!(conteudo(&r.exibicao, PLANTA) > 0, "a outra janela segue");
    assert_eq!(
        codigos(&r)
            .iter()
            .filter(|c| **c == CodigoDoAvisoDaPrancha::VistaInexistente)
            .count(),
        1,
        "{:?}",
        r.avisos
    );
    let aviso = r
        .avisos
        .iter()
        .find(|a| a.codigo == CodigoDoAvisoDaPrancha::VistaInexistente)
        .unwrap();
    assert_eq!(aviso.vista, Some(b.elevacao));
    assert!(aviso.janela.is_some());
    assert!(aviso.mensagem.contains("Janela 3"), "{}", aviso.mensagem);
    let sit = r.janelas.iter().find(|j| j.numero == 3).unwrap().situacao;
    assert_eq!(sit, SituacaoDaJanela::Indisponivel);
    // Desfazer: a janela volta a mostrar a vista (a referência da janela nunca mudou).
    let mut h = modelo::Historico::novo(10);
    h.registrar(registro);
    h.desfazer(&mut b.p).unwrap();
    let volta = montar(&b, 3);
    assert_eq!(volta.exibicao.primitivas, inteira.exibicao.primitivas);
}

#[test]
fn alvo_da_vista_que_sumiu_vira_aviso_sem_travar() {
    let mut b = base();
    let inteira = montar(&b, 1);
    // A parede da elevação some. A elevação fica vazia e avisa; a planta segue (com a outra
    // vista nada acontece).
    let ((), registro) =
        b.p.transacao("apagar parede", |tx| tx.remover(b.parede).map(|_| ()))
            .unwrap();
    let r = montar(&b, 2);
    assert_eq!(conteudo(&r.exibicao, ELEVACAO), 0);
    let a = r
        .avisos
        .iter()
        .find(|a| a.codigo == CodigoDoAvisoDaPrancha::VistaIndisponivel)
        .unwrap_or_else(|| panic!("{:?}", r.avisos));
    assert_eq!(a.vista, Some(b.elevacao));
    assert!(a.mensagem.contains("parede"), "{}", a.mensagem);
    // O ambiente da planta sumiu junto? Não: só a parede. A planta sem paredes não tem o que
    // desenhar, mas existe.
    assert_eq!(
        r.janelas.iter().find(|j| j.numero == 2).unwrap().situacao,
        SituacaoDaJanela::Desenhada
    );
    let mut h = modelo::Historico::novo(10);
    h.registrar(registro);
    h.desfazer(&mut b.p).unwrap();
    assert_eq!(
        montar(&b, 3).exibicao.primitivas,
        inteira.exibicao.primitivas
    );
}

#[test]
fn elevacao_de_parede_paralela_a_direcao_pedida_avisa() {
    let mut b = base();
    // A parede vai de (0,0) a (5000,0): olhar para o Leste é olhar ao longo dela.
    let leste = vista_nova(
        &mut b.p,
        "Elevação leste",
        25,
        TipoDaVista::Elevacao {
            parede: b.parede,
            olhando_para: DirecaoCardeal::Leste,
        },
    );
    pr_na_folha(
        &mut b.p,
        b.desenho,
        janela_de_vista(4, Some(leste), (60.0, 60.0), (40.0, 40.0), (0.0, 0.0)),
    );
    let r = montar(&b, 2);
    let a = r
        .avisos
        .iter()
        .find(|a| a.vista == Some(leste))
        .unwrap_or_else(|| panic!("{:?}", r.avisos));
    assert_eq!(a.codigo, CodigoDoAvisoDaPrancha::VistaIndisponivel);
    assert!(a.mensagem.contains("paralela"), "{}", a.mensagem);
}

#[test]
fn escala_gravada_na_janela_diferente_da_vista_vale_a_da_vista_e_avisa() {
    let mut b = base();
    // Uma janela que veio de um DXF com a escala 1:100 gravada (altura 130, vista de 13000 mm),
    // mas aponta para a planta 1:50.
    b.p.transacao("escala velha", |tx| {
        tx.alterar(b.desenho, |d: &mut Desenho2D| {
            for e in &mut d.documento.folhas[0].entidades {
                if let Forma2D::Janela(j) = &mut e.forma
                    && j.numero == 2
                {
                    j.altura_vista = j.altura * 100.0;
                }
            }
        })
    })
    .unwrap();
    let r = montar(&b, 1);
    let a = r
        .avisos
        .iter()
        .find(|a| a.codigo == CodigoDoAvisoDaPrancha::EscalaDaJanelaDiferente)
        .unwrap_or_else(|| panic!("{:?}", r.avisos));
    assert!(
        a.mensagem.contains("1:100") && a.mensagem.contains("1:50"),
        "{}",
        a.mensagem
    );
    // Vale a da vista: 5000 mm são 100 mm.
    let largura = {
        let (x0, _, x1, _) = caixa_da_camada(&r.exibicao, "AX-PAREDE", PLANTA).unwrap();
        x1 - x0
    };
    assert!((largura - 100.0).abs() < 0.05, "{largura}");
    // Escala gravada igual à da vista (1:50, altura_vista = altura * 50): sem aviso.
    b.p.transacao("escala certa", |tx| {
        tx.alterar(b.desenho, |d: &mut Desenho2D| {
            for e in &mut d.documento.folhas[0].entidades {
                if let Forma2D::Janela(j) = &mut e.forma {
                    j.altura_vista = j.altura * if j.numero == 2 { 50.0 } else { 25.0 };
                }
            }
        })
    })
    .unwrap();
    assert!(montar(&b, 2).avisos.is_empty());
}

#[test]
fn numeros_absurdos_na_janela_nao_travam_nem_dao_numero_nao_finito() {
    let mut b = base();
    // O projeto recusa NaN e infinito (validação); os extremos finitos entram. NaN e infinito
    // vão direto na exibição no teste seguinte.
    let valores = [
        1e300,
        -1e300,
        1e-300,
        0.0,
        -5.0,
        f64::MAX,
        f64::MIN_POSITIVE,
    ];
    let t0 = Instant::now();
    for (i, &v) in valores.iter().enumerate() {
        for campo in 0..7 {
            let mut j = janela_de_vista(
                10 + i as i32,
                Some(b.planta),
                (95.0, 160.0),
                (130.0, 120.0),
                (2500.0, 1500.0),
            );
            if let Forma2D::Janela(w) = &mut j.forma {
                match campo {
                    0 => w.centro.x = v,
                    1 => w.largura = v,
                    2 => w.altura = v,
                    3 => w.centro_vista.x = v,
                    4 => w.giro = v,
                    5 => w.alvo.y = v,
                    _ => w.altura_vista = v,
                }
            }
            pr_na_folha(&mut b.p, b.desenho, j);
        }
    }
    let r = montar(&b, 1);
    assert!(t0.elapsed().as_secs() < 60, "{:?}", t0.elapsed());
    // Nada de número que não é finito nas primitivas.
    for p in &r.exibicao.primitivas {
        for (x, y) in pontos(p) {
            assert!(x.is_finite() && y.is_finite(), "{p:?}");
        }
    }
    // As janelas boas continuam certas.
    let (x0, _, x1, _) = caixa_da_camada(&r.exibicao, "AX-PAREDE", ELEVACAO).unwrap();
    assert!((x1 - x0 - 200.0).abs() < 0.05);
}

#[test]
fn nan_e_infinito_na_janela_direto_na_exibicao_nao_viram_primitiva() {
    use cad2d::exibicao::{ConteudoDaVista, OpcoesExibicao, VistasDasJanelas};
    let b = base();
    let vista = gerar_vista(&b.p, b.planta, Default::default(), &Default::default());
    let mut mapa: VistasDasJanelas<'_> = std::collections::HashMap::new();
    mapa.insert(
        b.planta,
        ConteudoDaVista::Pronto {
            exibicoes: vec![&vista.exibicao],
            denominador: 50,
        },
    );
    for v in [f64::NAN, f64::INFINITY, -f64::INFINITY] {
        for campo in 0..7 {
            let mut doc = modelo::Documento2D::novo();
            let mut folha = modelo::Folha::nova("F");
            let mut j = janela_de_vista(
                2,
                Some(b.planta),
                (95.0, 160.0),
                (130.0, 120.0),
                (2500.0, 1500.0),
            );
            if let Forma2D::Janela(w) = &mut j.forma {
                match campo {
                    0 => w.centro.x = v,
                    1 => w.largura = v,
                    2 => w.altura = v,
                    3 => w.centro_vista.x = v,
                    4 => w.giro = v,
                    5 => w.alvo.y = v,
                    _ => w.altura_vista = v,
                }
            }
            folha.entidades.push(j);
            doc.folhas.push(folha);
            let opcoes = OpcoesExibicao::default();
            let x = Exibicao::montar_folha_com_vistas(&doc, &doc.folhas[0], &mapa, &opcoes);
            for p in &x.primitivas {
                for (px, py) in pontos(p) {
                    assert!(px.is_finite() && py.is_finite(), "campo {campo}, valor {v}");
                }
            }
        }
    }
}

#[test]
fn folha_gigante_ou_janela_enorme_nao_gera_o_mundo() {
    let mut b = base();
    // Uma janela de 1e6 mm de lado mostrando a planta: o conteúdo é o da planta, e não cresce
    // com o tamanho da janela.
    let antes = montar(&b, 1).exibicao.primitivas.len();
    pr_na_folha(
        &mut b.p,
        b.desenho,
        janela_de_vista(4, Some(b.planta), (0.0, 0.0), (1e6, 1e6), (2500.0, 1500.0)),
    );
    let t0 = Instant::now();
    let r = montar(&b, 2);
    assert!(t0.elapsed().as_secs() < 30);
    assert!(r.exibicao.primitivas.len() < antes * 3 + 100);
}

#[test]
fn prancha_inexistente_e_prancha_sem_desenho() {
    let mut b = base();
    let mut cache = CacheDeVistas::novo();
    let opcoes = OpcoesDaPrancha::default();
    let estranha = Id::<Prancha>::novo();
    assert_eq!(
        montar_prancha(&b.p, estranha, versao(1), &mut cache, &opcoes).unwrap_err(),
        ErroDaPrancha::PranchaInexistente
    );
    // Uma prancha inserida sem o desenho (só o dado, como um arquivo hostil poderia ter).
    let (sem_desenho, _) =
        b.p.transacao("só a prancha", |tx| {
            Ok(tx.inserir(Prancha::nova(
                "Sem desenho",
                9,
                modelo::FormatoDaPrancha::A3_PAISAGEM,
            )))
        })
        .unwrap();
    let r = montar_prancha(&b.p, sem_desenho, versao(1), &mut cache, &opcoes).unwrap();
    assert_eq!(codigos(&r)[0], CodigoDoAvisoDaPrancha::SemDesenho);
    // Mesmo assim a moldura e o carimbo (valores do projeto) saem.
    assert!(textos(&r.exibicao).contains(&"Sem desenho".to_owned()));
}

#[test]
fn janela_desligada_e_janela_1_mostram_so_a_borda() {
    let mut b = base();
    b.p.transacao("desligar", |tx| {
        tx.alterar(b.desenho, |d: &mut Desenho2D| {
            for e in &mut d.documento.folhas[0].entidades {
                if let Forma2D::Janela(j) = &mut e.forma
                    && j.numero == 3
                {
                    j.estado = 0;
                }
            }
            d.documento.folhas[0].entidades.push(janela_de_vista(
                1,
                Some(b.planta),
                (210.0, 148.0),
                (420.0, 297.0),
                (0.0, 0.0),
            ));
        })
    })
    .unwrap();
    let mut cache = CacheDeVistas::novo();
    let r = montar_prancha(
        &b.p,
        b.prancha,
        versao(1),
        &mut cache,
        &OpcoesDaPrancha::default(),
    )
    .unwrap();
    assert_eq!(conteudo(&r.exibicao, ELEVACAO), 0);
    // A elevação desligada nem foi gerada; a janela 1 não pede vista.
    assert_eq!(r.vistas_geradas, 1);
    assert!(!cache.vale(
        &b.p,
        b.elevacao,
        versao(1),
        Default::default(),
        &Default::default()
    ));
}

#[test]
fn camada_congelada_so_na_janela_some_so_nela() {
    let mut b = base();
    let por_camada = |r: &ExibicaoDaPrancha, min: (f64, f64), camada: &str| -> usize {
        r.exibicao
            .primitivas
            .iter()
            .filter(|p| {
                &*p.camada == camada
                    && p.recorte
                        .as_ref()
                        .is_some_and(|c| (c.min.x - min.0).abs() < 1e-6)
            })
            .count()
    };
    let inicio = montar(&b, 1);
    assert!(por_camada(&inicio, PLANTA, "AX-COTA") > 0);
    assert!(por_camada(&inicio, ELEVACAO, "AX-COTA") > 0);
    b.p.transacao("congelar", |tx| {
        tx.alterar(b.desenho, |d: &mut Desenho2D| {
            for e in &mut d.documento.folhas[0].entidades {
                if let Forma2D::Janela(j) = &mut e.forma
                    && j.numero == 2
                {
                    j.camadas_congeladas.push("AX-COTA".to_owned());
                }
            }
        })
    })
    .unwrap();
    let r = montar(&b, 2);
    assert_eq!(por_camada(&r, PLANTA, "AX-COTA"), 0);
    assert!(por_camada(&r, ELEVACAO, "AX-COTA") > 0);
    assert!(por_camada(&r, PLANTA, "AX-PAREDE") > 0);
}

#[test]
fn giro_da_janela_troca_largura_e_altura() {
    let mut b = base();
    b.p.transacao("girar", |tx| {
        tx.alterar(b.desenho, |d: &mut Desenho2D| {
            for e in &mut d.documento.folhas[0].entidades {
                if let Forma2D::Janela(j) = &mut e.forma
                    && j.numero == 2
                {
                    j.giro = 90.0;
                }
            }
        })
    })
    .unwrap();
    let r = montar(&b, 1);
    let c = caixa_da_camada(&r.exibicao, "AX-PAREDE", PLANTA).unwrap();
    // A parede tem 5000 x 150 mm: girada 90 graus, 3 mm de largura e 100 de altura.
    assert!((c.2 - c.0 - 3.0).abs() < 0.05, "{c:?}");
    assert!((c.3 - c.1 - 100.0).abs() < 0.05, "{c:?}");
}

#[test]
fn arco_e_texto_giram_com_a_janela_e_mudam_de_tamanho_com_a_escala() {
    use modelo::{LadoPorta, TipoAbertura};
    let mut b = base();
    // Uma porta na parede dá o arco da folha (camada AX-ABERTURA; o giro tracejado é de segmentos).
    abertura(
        &mut b.p,
        b.parede,
        TipoAbertura::Porta,
        1500.0,
        900.0,
        sentido(LadoPorta::Esquerda, true),
    );
    let arcos = |r: &ExibicaoDaPrancha| -> Vec<(f64, f64, f64, f64, f64)> {
        r.exibicao
            .primitivas
            .iter()
            .filter(|p| &*p.camada == "AX-ABERTURA")
            .filter(|p| p.recorte.as_ref().is_some_and(|c| c.min.x == 30.0))
            .filter_map(|p| match &p.forma {
                FormaPrimitiva::Arco {
                    centro,
                    raio,
                    angulo_inicio,
                    angulo_fim,
                    ..
                } => Some((centro.x, centro.y, *raio, *angulo_inicio, *angulo_fim)),
                _ => None,
            })
            .collect()
    };
    let sem_giro = arcos(&montar(&b, 1));
    assert_eq!(sem_giro.len(), 1, "{sem_giro:?}");
    // O raio do arco da porta de 900 mm a 1:50: 18 mm.
    assert!((sem_giro[0].2 - 18.0).abs() < 0.05, "{sem_giro:?}");
    b.p.transacao("girar", |tx| {
        tx.alterar(b.desenho, |d: &mut Desenho2D| {
            for e in &mut d.documento.folhas[0].entidades {
                if let Forma2D::Janela(j) = &mut e.forma
                    && j.numero == 2
                {
                    j.giro = 90.0;
                }
            }
        })
    })
    .unwrap();
    let com_giro = arcos(&montar(&b, 2));
    assert_eq!(com_giro.len(), 1);
    let (a, g) = (sem_giro[0], com_giro[0]);
    assert!((a.2 - g.2).abs() < 1e-9, "o raio não muda com o giro");
    let soma = |x: f64| ((x % 360.0) + 360.0) % 360.0;
    assert!((soma(a.3 + 90.0) - soma(g.3)).abs() < 1e-6, "{a:?} {g:?}");
    assert!((soma(a.4 + 90.0) - soma(g.4)).abs() < 1e-6, "{a:?} {g:?}");
    // O giro é em torno do alvo (a origem do modelo); `centro_vista` é o ponto do modelo já
    // girado que fica no meio da janela: papel = centro + (R(p) - centro_vista) / 50.
    let (px, py) = (2500.0 + (a.0 - 95.0) * 50.0, 1500.0 + (a.1 - 160.0) * 50.0);
    let (rx, ry) = (-py, px);
    let esperado = (95.0 + (rx - 2500.0) / 50.0, 160.0 + (ry - 1500.0) / 50.0);
    assert!(
        (g.0 - esperado.0).abs() < 1e-6 && (g.1 - esperado.1).abs() < 1e-6,
        "{g:?} {esperado:?}"
    );
}
