//! PR 8: a vista 2D do corte 3D (linhas ocultas) usa a cena, e por isso a esquadria aparece nela. Esta prova
//! gera a vista de uma casa com portas e janelas, com e sem as esquadrias da cena (o "antes" é a mesma cena
//! sem os objetos `ReferenciaObjeto::Abertura`, que é o que a `main` monta), e grava as duas em PNG.
//! As vistas saem em `target/vista-corte-pr8/`.

use std::collections::BTreeSet;

use editor::pedido_de_corte::{PedidoDeVistaDeCorte, malhas_da_cena, plano_do_corte};
use modelo::{
    Abertura, Ambiente, DetalheDaEsquadria, Fase, Forma2D, LadoPorta, LadoReferencia, Parede,
    PontoPlanta, Projeto, SentidoAbertura, TipoAbertura, TipoDeFolha,
};
use vista_corte::{OpcoesCorte, VistaDeCorte};
use vista3d::{CenaVista, PlanoDeCorte, ReferenciaObjeto};

/// A casa de prova: 6 m x 4 m, com porta e janela em cada lado (folhas variadas).
fn casa() -> Projeto {
    let mut projeto = Projeto::novo("casa do corte (PR 8)");
    projeto
        .transacao("casa", |tx| {
            let ambiente = tx.inserir(Ambiente {
                codigo: 1,
                nome: "Sala".into(),
                pe_direito: 2700.0,
                ordem: 1,
                nivel: None,
                etiquetas: vec![],
            });
            let paredes = [
                ((0.0, 0.0), (6000.0, 0.0)),
                ((6000.0, 0.0), (6000.0, 4000.0)),
                ((6000.0, 4000.0), (0.0, 4000.0)),
                ((0.0, 4000.0), (0.0, 0.0)),
            ]
            .map(|((x0, y0), (x1, y1))| {
                tx.inserir(Parede {
                    ambiente,
                    nivel: None,
                    inicio: PontoPlanta { x: x0, y: y0 },
                    fim: PontoPlanta { x: x1, y: y1 },
                    espessura: 150.0,
                    altura: 2700.0,
                    lado_referencia: LadoReferencia::Centro,
                    fase: Fase::Existente,
                    etiquetas: vec![],
                    material_face_esquerda: None,
                    material_face_direita: None,
                })
            });
            let sentido = Some(SentidoAbertura {
                dobradica: LadoPorta::Esquerda,
                abre_para_referencia: true,
            });
            let folha = |f: TipoDeFolha, n: u8| {
                Some(DetalheDaEsquadria {
                    folha: f,
                    folhas: n,
                    material: None,
                    acabamento: String::new(),
                    codigo: None,
                })
            };
            // (parede, tipo, posição, largura, altura, peitoril, folha)
            let aberturas = [
                (
                    paredes[0],
                    TipoAbertura::Porta,
                    800.0,
                    900.0,
                    2100.0,
                    0.0,
                    folha(TipoDeFolha::Giro, 1),
                ),
                (
                    paredes[0],
                    TipoAbertura::Janela,
                    2600.0,
                    1800.0,
                    1200.0,
                    900.0,
                    folha(TipoDeFolha::Correr, 2),
                ),
                (
                    paredes[1],
                    TipoAbertura::Janela,
                    1500.0,
                    1200.0,
                    1000.0,
                    1000.0,
                    folha(TipoDeFolha::Basculante, 1),
                ),
                (
                    paredes[2],
                    TipoAbertura::Janela,
                    1500.0,
                    1200.0,
                    1000.0,
                    900.0,
                    folha(TipoDeFolha::MaximAr, 1),
                ),
                (
                    paredes[3],
                    TipoAbertura::Janela,
                    1000.0,
                    900.0,
                    1200.0,
                    900.0,
                    folha(TipoDeFolha::Pivotante, 1),
                ),
            ];
            for (parede, tipo, posicao, largura, altura, peitoril, detalhe) in aberturas {
                tx.inserir(Abertura {
                    parede,
                    tipo,
                    posicao,
                    largura,
                    altura,
                    peitoril,
                    sentido,
                    detalhe,
                    fase: Fase::Existente,
                    etiquetas: vec![],
                });
            }
            Ok(())
        })
        .expect("transacao");
    projeto
}

/// A vista 2D do corte horizontal a 1200 mm, da cena dada.
fn vista_do_corte(cena: &CenaVista) -> VistaDeCorte {
    let malhas = malhas_da_cena(cena, &Default::default());
    let pedido = PedidoDeVistaDeCorte {
        malhas: malhas.malhas,
        plano: plano_do_corte(&PlanoDeCorte::horizontal(1200.0)).expect("plano do corte"),
        opcoes: OpcoesCorte {
            beyond: true,
            data_hora: "prova".into(),
            ..Default::default()
        },
        ignoradas: malhas.ignoradas,
    };
    pedido.calcular().expect("vista do corte")
}

/// Os segmentos da vista, em mm (planta), com o nome da camada.
fn segmentos(vista: &VistaDeCorte) -> Vec<(String, [f64; 2], [f64; 2])> {
    let mut saida = Vec::new();
    for e in &vista.vista.documento.modelo {
        let camada = e.comuns.camada.clone();
        match &e.forma {
            Forma2D::Linha(l) => saida.push((camada, [l.inicio.x, l.inicio.y], [l.fim.x, l.fim.y])),
            Forma2D::Polilinha(pl) => {
                for par in pl.vertices.windows(2) {
                    saida.push((camada.clone(), [par[0].x, par[0].y], [par[1].x, par[1].y]));
                }
            }
            _ => {}
        }
    }
    saida
}

/// Desenha os segmentos em PNG (RGB), no enquadramento dado (mm), com linha de 1 px.
fn desenhar(
    segs: &[(String, [f64; 2], [f64; 2])],
    caixa: ([f64; 2], [f64; 2]),
    w: u32,
    h: u32,
) -> Vec<u8> {
    let (min, max) = caixa;
    let escala =
        ((f64::from(w) - 40.0) / (max[0] - min[0])).min((f64::from(h) - 40.0) / (max[1] - min[1]));
    let mut px = vec![250u8; (w * h * 3) as usize];
    let ponto = |p: [f64; 2]| -> (i64, i64) {
        let x = 20.0 + (p[0] - min[0]) * escala;
        let y = f64::from(h) - 20.0 - (p[1] - min[1]) * escala;
        (x.round() as i64, y.round() as i64)
    };
    for (camada, a, b) in segs {
        let cor = if camada.contains("OCULTA") {
            [150u8, 170, 200]
        } else {
            [20u8, 20, 20]
        };
        let (x0, y0) = ponto(*a);
        let (x1, y1) = ponto(*b);
        let passos = (x1 - x0).abs().max((y1 - y0).abs()).max(1);
        for k in 0..=passos {
            let x = x0 + (x1 - x0) * k / passos;
            let y = y0 + (y1 - y0) * k / passos;
            if x >= 0 && y >= 0 && x < i64::from(w) && y < i64::from(h) {
                let i = ((y as u32 * w + x as u32) * 3) as usize;
                px[i..i + 3].copy_from_slice(&cor);
            }
        }
    }
    px
}

fn caixa_do_corte(segs: &[(String, [f64; 2], [f64; 2])]) -> ([f64; 2], [f64; 2]) {
    let mut min = [f64::MAX; 2];
    let mut max = [f64::MIN; 2];
    for (_, a, b) in segs {
        for p in [a, b] {
            for k in 0..2 {
                min[k] = min[k].min(p[k]);
                max[k] = max[k].max(p[k]);
            }
        }
    }
    (min, max)
}

/// Um projeto com uma parede e uma porta de giro de uma folha (a porta tem dobradiças, maçaneta e metal).
fn com_uma_porta() -> Projeto {
    let mut projeto = Projeto::novo("uma porta (PR 8, corte)");
    projeto
        .transacao("porta", |tx| {
            let ambiente = tx.inserir(Ambiente {
                codigo: 1,
                nome: "Sala".into(),
                pe_direito: 2700.0,
                ordem: 1,
                nivel: None,
                etiquetas: vec![],
            });
            let parede = tx.inserir(Parede {
                ambiente,
                nivel: None,
                inicio: PontoPlanta { x: 0.0, y: 0.0 },
                fim: PontoPlanta { x: 3000.0, y: 0.0 },
                espessura: 150.0,
                altura: 2700.0,
                lado_referencia: LadoReferencia::Centro,
                fase: Fase::Existente,
                etiquetas: vec![],
                material_face_esquerda: None,
                material_face_direita: None,
            });
            tx.inserir(Abertura {
                parede,
                tipo: TipoAbertura::Porta,
                posicao: 800.0,
                largura: 900.0,
                altura: 2100.0,
                peitoril: 0.0,
                sentido: Some(SentidoAbertura {
                    dobradica: LadoPorta::Esquerda,
                    abre_para_referencia: true,
                }),
                detalhe: Some(DetalheDaEsquadria {
                    folha: TipoDeFolha::Giro,
                    folhas: 1,
                    material: None,
                    acabamento: String::new(),
                    codigo: None,
                }),
                fase: Fase::Existente,
                etiquetas: vec![],
            });
            Ok(())
        })
        .expect("transacao");
    projeto
}

#[test]
fn pedido_de_corte_tira_o_metal_da_porta_e_nao_usa_a_malha_crua() {
    // M3 (revisão 2): o pedido de corte pega a malha de corte (sem dobradiça, maçaneta e pino), não a
    // malha 3D crua. Com uma porta, o corte tem de sair com menos triângulos que a malha 3D.
    let projeto = com_uma_porta();
    let cena = CenaVista::montar(&projeto, &Default::default());
    let no_corte: usize = malhas_da_cena(&cena, &Default::default())
        .malhas
        .iter()
        .map(|m| m.triangulos.len())
        .sum();
    let na_malha_3d: usize = cena
        .objetos
        .iter()
        .filter(|o| !matches!(o.referencia, ReferenciaObjeto::Ponto { .. }))
        .map(|o| o.malha.triangulos.len())
        .sum();
    assert!(
        no_corte < na_malha_3d,
        "o corte tem {no_corte} triângulos, a malha 3D tem {na_malha_3d}: o metal da porta não saiu"
    );
}

#[test]
fn vista_do_corte_3d_mostra_as_esquadrias_e_o_antes_nao() {
    let projeto = casa();
    let cena_depois = CenaVista::montar(&projeto, &Default::default());
    let mut cena_antes = CenaVista::montar(&projeto, &Default::default());
    cena_antes
        .objetos
        .retain(|o| !matches!(o.referencia, ReferenciaObjeto::Abertura { .. }));
    let antes = segmentos(&vista_do_corte(&cena_antes));
    let depois = segmentos(&vista_do_corte(&cena_depois));
    assert!(
        depois.len() > antes.len(),
        "a vista de depois tem mais linhas: {} x {}",
        depois.len(),
        antes.len()
    );
    // As camadas são as mesmas (a esquadria só acrescenta linhas da mesma família de corte).
    let camadas_antes: BTreeSet<&str> = antes.iter().map(|s| s.0.as_str()).collect();
    let camadas_depois: BTreeSet<&str> = depois.iter().map(|s| s.0.as_str()).collect();
    assert!(
        camadas_antes.is_subset(&camadas_depois),
        "{camadas_antes:?} x {camadas_depois:?}"
    );
    // Mesmo enquadramento nas duas, para as imagens se comparar.
    let caixa = caixa_do_corte(&depois);
    let (w, h) = (1000, 700);
    let raiz = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let pasta = raiz.join("target/vista-corte-pr8");
    std::fs::create_dir_all(&pasta).expect("pasta");
    for (nome, segs) in [("antes.png", &antes), ("depois.png", &depois)] {
        let rgb = desenhar(segs, caixa, w, h);
        let png = vista3d::exportacao::png::codificar_png(
            w,
            h,
            &rgb,
            vista3d::exportacao::png::FormatoPng::Rgb8Srgb,
            &[],
        )
        .expect("codificar PNG");
        std::fs::write(pasta.join(nome), png).expect("gravar PNG");
    }
    eprintln!(
        "vista do corte: antes {} segmentos, depois {} segmentos",
        antes.len(),
        depois.len()
    );
}
