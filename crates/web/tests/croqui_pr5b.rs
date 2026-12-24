//! Teste de aceitação do croqui (T1, PR 5b): uma sala em L feita pela API do `croqui`, gravada e aberta de
//! novo pelo `arquivo`. A planta cotada sai do `cad2d` sem avisos, e a medida corrigida fica no arquivo.
//! (O teste usa só as APIs de `croqui`, `arquivo` e `cad2d`, que o `web` já traz como dependências.)

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use arquivo::{Abertura, Configuracao, Documento};
use cad2d::vistas::{Escopo, ParametrosVista, gerar_planta, para_svg};
use croqui::criar::{Onde, Pincel, criar_paredes, projeto_novo};
use croqui::medidas::{self, Alvo};
use modelo::{Ambiente, Id, MedidaTravada, Nivel, PontoPlanta, Projeto};

/// O contorno da sala em L, em mm: quatro ângulos de 4 x 2 m e 2 x 1 m, fechado no primeiro ponto.
const SALA_EM_L: [(f64, f64); 7] = [
    (0.0, 0.0),
    (4000.0, 0.0),
    (4000.0, 2000.0),
    (2000.0, 2000.0),
    (2000.0, 3000.0),
    (0.0, 3000.0),
    (0.0, 0.0),
];

/// Pasta temporária deste teste, apagada no fim.
struct Pasta(PathBuf);

impl Pasta {
    fn nova() -> Pasta {
        let agora = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let caminho =
            std::env::temp_dir().join(format!("axiordos-pr5b-{}-{agora}", std::process::id()));
        std::fs::create_dir_all(&caminho).expect("pasta temporária do teste");
        Pasta(caminho)
    }
}

impl Drop for Pasta {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn configuracao(pasta: &Path) -> Configuracao {
    let mut cfg = Configuracao::padrao();
    cfg.pasta_recuperacao = Some(pasta.to_path_buf());
    cfg.tempo_de_novas_tentativas = Duration::ZERO;
    cfg
}

/// Os valores (mm) de todas as cotas do nível.
fn valores(projeto: &Projeto, nivel: Id<Nivel>) -> Vec<f64> {
    medidas::medidas_da_planta(projeto, nivel)
        .iter()
        .map(|c| c.valor)
        .collect()
}

#[test]
fn sala_em_l_gravada_reaberta_e_cotada_sem_avisos() {
    let pontos: Vec<PontoPlanta> = SALA_EM_L
        .iter()
        .map(|&(x, y)| PontoPlanta::novo(x, y))
        .collect();
    let (mut projeto, _ambiente, nivel) = projeto_novo("Sala em L");
    let onde = Onde {
        ambiente: None,
        nivel: Some(nivel),
    };
    let (feito, _) = criar_paredes(
        &mut projeto,
        &pontos,
        1.0,
        50.0,
        onde,
        &Pincel::default(),
        &BTreeSet::new(),
    )
    .expect("o traço em L vira paredes");
    assert_eq!(feito.paredes.len(), 6, "a sala em L tem seis paredes");
    assert_eq!(feito.comodos.len(), 1, "e um cômodo");

    // Corrige a cota mais comprida em 200 mm (a planta recalcula as outras pelo contorno).
    let maior = medidas::medidas_da_planta(&projeto, nivel)
        .into_iter()
        .max_by(|a, b| a.valor.total_cmp(&b.valor))
        .expect("a sala tem cotas");
    let alvo: Alvo = maior.alvo.clone();
    let novo = maior.valor - 200.0;
    medidas::definir(&mut projeto, nivel, &alvo, novo, false, &BTreeSet::new())
        .expect("corrigir a cota em 200 mm");
    assert!(
        valores(&projeto, nivel)
            .iter()
            .any(|v| (v - novo).abs() < 0.5),
        "a medida corrigida aparece antes de gravar"
    );

    // Grava e abre de novo: o arquivo tem de trazer a medida corrigida.
    let pasta = Pasta::nova();
    let cfg = configuracao(&pasta.0);
    let caminho = pasta.0.join("sala-em-l.axarq");
    let mut documento = Documento::novo(&projeto, cfg.clone()).expect("documento novo");
    documento
        .salvar_como(&caminho, &projeto)
        .expect("gravar a sala em L");
    drop(documento);

    let reaberto = match Documento::abrir(&caminho, cfg).expect("abrir o arquivo gravado") {
        Abertura::Aberto(aberto) => aberto.projeto,
        outra => panic!("o arquivo recém-gravado devia abrir direto: {outra:?}"),
    };
    assert_eq!(
        reaberto.vista().paredes().iter().count(),
        6,
        "as seis paredes voltam do arquivo"
    );
    assert!(
        valores(&reaberto, nivel)
            .iter()
            .any(|v| (v - novo).abs() < 0.5),
        "a medida corrigida está gravada no arquivo"
    );

    // A planta cotada sai sem avisos e com as paredes e as cotas da sala.
    let parametros = ParametrosVista {
        cotas: true,
        ..ParametrosVista::default()
    };
    let mut vista = gerar_planta(&reaberto, Escopo::Nivel(Some(nivel)), &parametros);
    assert!(
        vista.avisos.is_empty(),
        "a planta cotada sai sem avisos: {:?}",
        vista.avisos
    );
    assert_eq!(vista.paredes, 6);
    assert!(vista.cotas > 0, "a planta traz as cotas");
    let svg = para_svg(&mut vista.documento, 50.0);
    assert!(svg.contains("<svg"), "a planta vira SVG");
}

/// Uma sala de 4 x 3 m com uma trava que não casa com nenhuma aresta: a cota aparece como "conferir". É o
/// arquivo que o teste do navegador abre (`testes/dados/trava-vencida.axarq`). Gerado por este teste, uma vez:
/// `cargo test -p web --test croqui_pr5b -- --ignored gerar_trava_vencida_para_o_navegador`.
/// Gera `testes/dados/dois-niveis.axarq`: o Térreo (4 x 3 m) e um nível "Superior" (3 x 2 m, elevação 2700), cada um
/// com o seu ambiente e o seu cômodo. Para a captura do seletor de nível no navegador.
#[test]
#[ignore = "gera testes/dados/dois-niveis.axarq (rodar uma vez, quando o arquivo precisar mudar)"]
fn gerar_dois_niveis_para_o_navegador() {
    let (mut projeto, _ambiente, terreo) = projeto_novo("Dois niveis");
    let retangulo = |x0: f64, y0: f64, w: f64, h: f64| -> Vec<PontoPlanta> {
        [
            (x0, y0),
            (x0 + w, y0),
            (x0 + w, y0 + h),
            (x0, y0 + h),
            (x0, y0),
        ]
        .iter()
        .map(|&(x, y)| PontoPlanta::novo(x, y))
        .collect()
    };
    criar_paredes(
        &mut projeto,
        &retangulo(0.0, 0.0, 4000.0, 3000.0),
        1.0,
        50.0,
        Onde {
            ambiente: None,
            nivel: Some(terreo),
        },
        &Pincel::default(),
        &BTreeSet::new(),
    )
    .expect("o térreo vira paredes");
    let superior = Id::<Nivel>::novo();
    let ambiente_superior = Id::<Ambiente>::novo();
    projeto
        .transacao("Nível superior", |tx| {
            tx.inserir_com_id(
                superior,
                Nivel {
                    nome: "Superior".into(),
                    elevacao: 2700.0,
                    pe_direito: 2700.0,
                    ordem: 1,
                    etiquetas: Vec::new(),
                },
            )?;
            tx.inserir_com_id(
                ambiente_superior,
                Ambiente {
                    nome: "Ambiente 2".into(),
                    pe_direito: 2700.0,
                    ordem: 1,
                    nivel: Some(superior),
                    etiquetas: Vec::new(),
                    codigo: 2,
                },
            )
        })
        .expect("o nível superior entra");
    criar_paredes(
        &mut projeto,
        &retangulo(10000.0, 0.0, 3000.0, 2000.0),
        1.0,
        50.0,
        Onde {
            ambiente: None,
            nivel: Some(superior),
        },
        &Pincel::default(),
        &BTreeSet::new(),
    )
    .expect("o superior vira paredes");
    let caminho = Path::new(env!("CARGO_MANIFEST_DIR")).join("testes/dados/dois-niveis.axarq");
    let pasta = Pasta::nova();
    let cfg = configuracao(&pasta.0);
    let mut documento = Documento::novo(&projeto, cfg).expect("documento novo");
    documento
        .salvar_como(&caminho, &projeto)
        .expect("gravar o arquivo de dois níveis");
}

#[test]
#[ignore = "gera testes/dados/trava-vencida.axarq (rodar uma vez, quando o arquivo precisar mudar)"]
fn gerar_trava_vencida_para_o_navegador() {
    let (mut projeto, _ambiente, _nivel) = projeto_novo("Trava vencida");
    let pontos: Vec<PontoPlanta> = [
        (0.0, 0.0),
        (4000.0, 0.0),
        (4000.0, 3000.0),
        (0.0, 3000.0),
        (0.0, 0.0),
    ]
    .iter()
    .map(|&(x, y)| PontoPlanta::novo(x, y))
    .collect();
    let (feito, _) = criar_paredes(
        &mut projeto,
        &pontos,
        1.0,
        50.0,
        Onde {
            ambiente: None,
            nivel: Some(_nivel),
        },
        &Pincel::default(),
        &BTreeSet::new(),
    )
    .expect("o retângulo vira paredes");
    assert_eq!(feito.paredes.len(), 4);
    let comodo = projeto
        .vista()
        .comodos()
        .iter()
        .next()
        .map(|(id, _)| id)
        .expect("o retângulo tem um cômodo");
    projeto
        .transacao("Trava que não casa", |tx| {
            tx.alterar(comodo, |c| {
                c.medidas_travadas.push(MedidaTravada {
                    de: PontoPlanta::novo(0.0, 0.0),
                    ate: PontoPlanta::novo(3900.0, 0.0),
                });
            })
        })
        .expect("a trava entra no cômodo");
    let caminho = Path::new(env!("CARGO_MANIFEST_DIR")).join("testes/dados/trava-vencida.axarq");
    let pasta = Pasta::nova();
    let cfg = configuracao(&pasta.0);
    let mut documento = Documento::novo(&projeto, cfg).expect("documento novo");
    documento
        .salvar_como(&caminho, &projeto)
        .expect("gravar o arquivo de trava vencida");
}

/// O arquivo de trava vencida (o do navegador) abre e traz a trava como "conferir": a cota não se corrige.
#[test]
fn trava_vencida_do_arquivo_abre_como_conferir() {
    let caminho = Path::new(env!("CARGO_MANIFEST_DIR")).join("testes/dados/trava-vencida.axarq");
    let pasta = Pasta::nova();
    let cfg = configuracao(&pasta.0);
    let projeto = match Documento::abrir(&caminho, cfg).expect("abrir o arquivo de trava vencida") {
        Abertura::Aberto(aberto) => aberto.projeto,
        outra => panic!("o arquivo devia abrir direto: {outra:?}"),
    };
    let nivel = projeto.vista().nivel_mais_baixo();
    let cotas = match nivel {
        Some(n) => medidas::medidas_da_planta(&projeto, n),
        None => Vec::new(),
    };
    let conferir: Vec<_> = cotas
        .iter()
        .filter(|c| c.trava == medidas::Trava::Conferir)
        .collect();
    assert_eq!(conferir.len(), 1, "uma cota com trava que não casa");
    assert!(
        !conferir[0].editavel,
        "a cota de conferir não se corrige aqui"
    );
}
