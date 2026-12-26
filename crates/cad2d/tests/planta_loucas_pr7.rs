//! Telas do PR 7: a planta de um banheiro e a de uma cozinha com as peças geradas por código (louças,
//! metais e eletrodomésticos). Cada peça sai como símbolo na camada `AX-ELETRO` do PDF da prancha.
//! O teste confere o símbolo de cada peça e grava os PDFs em `target/telas-pr7/`; a conversão para
//! PNG é feita fora do teste (pdftoppm).

mod comum_pdf;
mod comum_prancha;
mod comum_vistas;

use std::path::{Path, PathBuf};

use cad2d::penas::{NOME_ABNT, resolver_tabela};
use cad2d::prancha::*;
use cad2d::saida::pdf::*;
use comum_pdf::*;
use comum_prancha::*;
use comum_vistas::*;
use modelo::{
    Ambiente, EscopoDaVista, Id, ObjetoMalha, Prancha, Projeto, Recurso, TipoDaVista,
    TipoParametrico, Transformacao,
};

/// O recurso (o GLB gerado) que as peças paramétricas do projeto usam: um só por projeto.
fn recurso_no_projeto(p: &mut Projeto) -> Id<Recurso> {
    p.transacao("recurso", |tx| {
        Ok(tx.inserir(Recurso {
            hash: "dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd".into(),
            extensao: "glb".into(),
            nome_original: "peca.glb".into(),
        }))
    })
    .unwrap()
    .0
}

/// Uma peça paramétrica no ambiente, no ponto (x, y) da planta, com a base típica no eixo Z.
fn peca(
    p: &mut Projeto,
    amb: Id<Ambiente>,
    rec: Id<Recurso>,
    tipo: TipoParametrico,
    x: f64,
    y: f64,
) {
    let receita = objetos::padrao(&tipo);
    let base = objetos::base_inicial_mm(&receita);
    let nome = objetos::nome(&receita);
    p.transacao("peca", |tx| {
        Ok(tx.inserir(ObjetoMalha {
            parametrico: Some(receita),
            ambiente: amb,
            recurso: rec,
            nome,
            posicao: Transformacao::translacao(x, y, base),
            dicas: None,
            etiquetas: vec![],
            partes_ocultas: vec![],
            mm_por_unidade: None,
            impressoes_das_partes: vec![],
            quarentena: None,
            partes_em_quarentena: vec![],
            impressoes_das_partes_em_quarentena: vec![],
            liberado_pela_pessoa: false,
            recurso_original: None,
            arquivo_original: None,
            laudo: None,
            credito: None,
        }))
    })
    .unwrap();
}

/// Uma prancha A3 com a planta baixa na escala dada, centrada no ponto `centro_vista` da planta.
fn prancha_com_planta(p: &mut Projeto, escala: u32, centro_vista: (f64, f64)) -> ExibicaoDaPrancha {
    let planta = vista_nova(
        p,
        "Planta baixa",
        escala,
        TipoDaVista::Planta {
            escopo: EscopoDaVista::Nivel { nivel: None },
        },
    );
    let (prancha, desenho): (Id<Prancha>, _) = criar_prancha(p, "Planta", 1);
    pr_na_folha(
        p,
        desenho,
        janela_de_vista(
            2,
            Some(planta),
            (150.0, 150.0),
            (240.0, 150.0),
            centro_vista,
        ),
    );
    let mut cache = CacheDeVistas::novo();
    montar_prancha(
        p,
        prancha,
        versao(1),
        &mut cache,
        &OpcoesDaPrancha::default(),
    )
    .expect("montar a prancha")
}

/// Grava o PDF da planta em `target/telas-pr7/<nome>.pdf` e devolve o documento lido.
fn planta_em_pdf(nome: &str, p: &mut Projeto, escala: u32, centro_vista: (f64, f64)) -> Documento {
    let r = prancha_com_planta(p, escala, centro_vista);
    let tabela = resolver_tabela(Some(NOME_ABNT), &[]).tabela;
    let s = gerar_pdf(
        &[PaginaDoPdf {
            prancha: &r,
            tabela: &tabela,
        }],
        &OpcoesDoPdf::default(),
    )
    .expect("gerar o PDF");
    let pasta: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/telas-pr7");
    std::fs::create_dir_all(&pasta).unwrap();
    std::fs::write(pasta.join(format!("{nome}.pdf")), &s.bytes).unwrap();
    Documento::ler(&s.bytes)
}

/// Quantos desenhos a camada do eletro tem na primeira página.
fn desenhos_do_eletro(d: &Documento) -> usize {
    d.paginas[0]
        .desenhos
        .iter()
        .filter(|x| {
            x.camada
                .as_deref()
                .is_some_and(|c| c.starts_with("AX-ELETRO"))
        })
        .count()
}

/// O banheiro de exemplo (seis peças): o projeto, a planta em PDF e o número de peças.
fn planta_do_banheiro() -> (Documento, usize) {
    let mut p = Projeto::novo("banheiro");
    let banheiro = ambiente(&mut p, "Banheiro", None);
    let rec = recurso_no_projeto(&mut p);
    let pecas_do_banheiro = [
        (TipoParametrico::Bacia { com_caixa: true }, -300.0, 0.0),
        (TipoParametrico::Banheira { de_embutir: true }, 1000.0, 0.0),
        (
            TipoParametrico::Lavatorio { com_coluna: true },
            500.0,
            1100.0,
        ),
        (
            TipoParametrico::Torneira {
                montagem: modelo::MontagemDaTorneira::BancadaBaixa,
            },
            500.0,
            1250.0,
        ),
        (
            TipoParametrico::BoxDeVidro { de_canto: false },
            2300.0,
            1000.0,
        ),
        (
            TipoParametrico::Chuveiro { de_parede: true },
            2300.0,
            1200.0,
        ),
    ];
    let n = pecas_do_banheiro.len();
    for (tipo, x, y) in pecas_do_banheiro {
        peca(&mut p, banheiro, rec, tipo, x, y);
    }
    (
        planta_em_pdf("planta-banheiro", &mut p, 25, (900.0, 700.0)),
        n,
    )
}

#[test]
fn planta_do_banheiro_tem_o_simbolo_de_cada_louca() {
    // Cada peça sai com duas camadas de desenho do eletro (contorno e detalhe) (M8).
    let (d, n) = planta_do_banheiro();
    // Pelo menos duas camadas por peça (contorno e detalhe). Não é igualdade: a contagem é a mesma em
    // todas as gerações (ver `contagem_da_planta_nao_muda_entre_geracoes`).
    assert!(
        desenhos_do_eletro(&d) >= 2 * n,
        "cada peça sai com uma camada de contorno e uma de detalhe: {}",
        desenhos_do_eletro(&d)
    );
}

#[test]
fn contagem_da_planta_nao_muda_entre_geracoes() {
    // Os identificadores são sorteados a cada projeto, e a ordem das peças vinha deles: o PDF junta
    // traços seguidos do mesmo estilo, e a contagem saía 12 ou 13 entre execuções. Desenho que muda a cada
    // geração é defeito: oito gerações do mesmo banheiro têm de dar a mesma contagem.
    let contagens: Vec<usize> = (0..8)
        .map(|_| desenhos_do_eletro(&planta_do_banheiro().0))
        .collect();
    assert!(
        contagens.windows(2).all(|w| w[0] == w[1]),
        "a contagem muda entre gerações: {contagens:?}"
    );
}

/// Uma peça paramétrica no ponto (x, y), com o giro `graus` em torno de Z (menor 4, terceira rodada).
fn peca_girada(
    p: &mut Projeto,
    amb: Id<Ambiente>,
    rec: Id<Recurso>,
    tipo: TipoParametrico,
    x: f64,
    y: f64,
    graus: f64,
) {
    let receita = objetos::padrao(&tipo);
    let base = objetos::base_inicial_mm(&receita);
    let nome = objetos::nome(&receita);
    p.transacao("peca", |tx| {
        Ok(tx.inserir(ObjetoMalha {
            parametrico: Some(receita),
            ambiente: amb,
            recurso: rec,
            nome,
            posicao: Transformacao::translacao(x, y, base).compor(&Transformacao::rotacao_z(graus)),
            dicas: None,
            etiquetas: vec![],
            partes_ocultas: vec![],
            mm_por_unidade: None,
            impressoes_das_partes: vec![],
            quarentena: None,
            partes_em_quarentena: vec![],
            impressoes_das_partes_em_quarentena: vec![],
            liberado_pela_pessoa: false,
            recurso_original: None,
            arquivo_original: None,
            laudo: None,
            credito: None,
        }))
    })
    .unwrap();
}

#[test]
fn bacias_no_mesmo_lugar_com_giro_diferente_saem_na_mesma_ordem() {
    // Menor 4 (terceira rodada): duas peças com o mesmo nome, o mesmo lugar e a mesma receita, mas giros
    // diferentes, desempatam pelo giro. Antes, a ordem seguia o identificador, sorteado a cada projeto:
    // a sequência de desenhos mudava entre gerações. Oito projetos iguais têm de dar a mesma sequência.
    let sequencias: Vec<Vec<String>> = (0..8)
        .map(|_| {
            let mut p = Projeto::novo("giro");
            let amb = ambiente(&mut p, "Banheiro", None);
            let rec = recurso_no_projeto(&mut p);
            for graus in [0.0, 90.0] {
                peca_girada(
                    &mut p,
                    amb,
                    rec,
                    TipoParametrico::Bacia { com_caixa: false },
                    0.0,
                    0.0,
                    graus,
                );
            }
            let d = planta_em_pdf("planta-giro", &mut p, 25, (0.0, 0.0));
            d.paginas[0]
                .desenhos
                .iter()
                .filter(|x| {
                    x.camada
                        .as_deref()
                        .is_some_and(|c| c.starts_with("AX-ELETRO"))
                })
                .map(|x| format!("{:?}", x.caminho))
                .collect()
        })
        .collect();
    assert!(!sequencias[0].is_empty(), "a planta tem os símbolos");
    assert!(
        sequencias.windows(2).all(|w| w[0] == w[1]),
        "a ordem muda entre projetos iguais"
    );
}

#[test]
fn planta_da_cozinha_tem_o_simbolo_de_cada_peca() {
    let mut p = Projeto::novo("cozinha");
    let cozinha = ambiente(&mut p, "Cozinha", None);
    let rec = recurso_no_projeto(&mut p);
    peca(
        &mut p,
        cozinha,
        rec,
        TipoParametrico::Geladeira {
            portas: modelo::PortasDaGeladeira::Duplex,
        },
        0.0,
        0.0,
    );
    peca(
        &mut p,
        cozinha,
        rec,
        TipoParametrico::Fogao { bocas: 4 },
        800.0,
        0.0,
    );
    peca(
        &mut p,
        cozinha,
        rec,
        TipoParametrico::PiaDeCozinha { duas_cubas: true },
        1500.0,
        0.0,
    );
    peca(
        &mut p,
        cozinha,
        rec,
        TipoParametrico::LavaLoucas,
        2400.0,
        0.0,
    );
    let d = planta_em_pdf("planta-cozinha", &mut p, 25, (1500.0, 400.0));
    assert!(
        desenhos_do_eletro(&d) >= 2 * 4,
        "cada peça sai com uma camada de contorno e uma de detalhe: {}",
        desenhos_do_eletro(&d)
    );
}
