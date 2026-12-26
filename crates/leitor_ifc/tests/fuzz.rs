//! Arquivos estragados a partir de modelos válidos (o nosso exportador e o corpus pequeno):
//! cortes, bytes trocados, inseridos e apagados, campos de 32 bits absurdos, ID repetido,
//! referências cíclicas, string sem fim, número gigante, entidade com milhares de atributos,
//! aninhamento de listas profundo (dentro de um produto que a geometria decodifica). Propriedade:
//! `ler_bytes` devolve `Ok` ou `Err` no prazo, sem derrubar o processo. Panic pego pela proteção
//! e `TempoEsgotado` reprovam: são defeitos a investigar. As bases são o nosso exportador (completo
//! e leve), os 14 arquivos do corpus pequeno e três sintéticos com paredes como a `rvt` as grava (com a
//! espessura no X, com pontas em degrau e com furos em malha).
//!
//! Semente fixa por padrão (`LEITOR_IFC_SEMENTE`, número ou `aleatoria`); casos em
//! `LEITOR_IFC_CASOS` (padrão 3000 no teste normal). `fuzz_100_mil` (ignorado) roda 100 mil.

mod comum;

use std::sync::Once;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use comum::eixo::{Folha, MalhaTeste, ParedeTeste, Uso, VaoTeste, ifc_de_paredes};
use comum::{arquivos_publicos, exportar_exemplo, opcoes};
use leitor_ifc::{Erro, Opcoes, OpcoesConversao, OpcoesDoRevit, ler_bytes};
use proptest::prelude::*;
use proptest::test_runner::RngSeed;

const CASOS_PADRAO: u32 = 3000;
const SEMENTE_PADRAO: u64 = 0x1F5C_0FFE_2026;
const TEMPO_POR_CASO: Duration = Duration::from_secs(15);

#[derive(Default)]
struct Contagem {
    total: AtomicU64,
    ok: AtomicU64,
    erro: AtomicU64,
    panic_pego: AtomicU64,
    tempo_esgotado: AtomicU64,
    maior_tempo_us: AtomicU64,
}

impl Contagem {
    fn registrar(&self, r: &Result<leitor_ifc::Leitura, Erro>, tempo: Duration) {
        self.total.fetch_add(1, Ordering::Relaxed);
        self.maior_tempo_us
            .fetch_max(tempo.as_micros() as u64, Ordering::Relaxed);
        match r {
            Ok(_) => {
                self.ok.fetch_add(1, Ordering::Relaxed);
            }
            Err(e) => {
                self.erro.fetch_add(1, Ordering::Relaxed);
                match e {
                    Erro::Danificado { detalhe } if detalhe.starts_with("panic na leitura") => {
                        self.panic_pego.fetch_add(1, Ordering::Relaxed);
                    }
                    Erro::TempoEsgotado { .. } => {
                        self.tempo_esgotado.fetch_add(1, Ordering::Relaxed);
                    }
                    _ => {}
                }
            }
        }
    }
}

/// Os panics das threads de leitura são esperados aqui (e contados): o hook não os imprime.
fn silenciar_panics_da_leitura() {
    static UMA_VEZ: Once = Once::new();
    UMA_VEZ.call_once(|| {
        let anterior = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            if std::thread::current().name() != Some("leitor_ifc") {
                anterior(info);
            }
        }));
    });
}

#[derive(Debug, Clone)]
enum Mutacao {
    Trocar(Vec<(usize, u8)>),
    Cortar(usize),
    Inserir(usize, Vec<u8>),
    Apagar(usize, usize),
    CamposU32(Vec<(usize, u32)>),
    /// Copia um registro inteiro (mesmo `#n`) para outra posição.
    IdRepetido(usize, usize, usize),
}

fn aplicar(base: &[u8], m: &Mutacao) -> Vec<u8> {
    let mut b = base.to_vec();
    match m {
        Mutacao::Trocar(trocas) => {
            for &(pos, valor) in trocas {
                if let Some(x) = b.get_mut(pos) {
                    *x = valor;
                }
            }
        }
        Mutacao::Cortar(tam) => b.truncate(*tam),
        Mutacao::Inserir(pos, bytes) => {
            let pos = (*pos).min(b.len());
            b.splice(pos..pos, bytes.iter().copied());
        }
        Mutacao::Apagar(pos, tam) => {
            let inicio = (*pos).min(b.len());
            let fim = inicio.saturating_add(*tam).min(b.len());
            b.drain(inicio..fim);
        }
        Mutacao::CamposU32(campos) => {
            for &(pos, valor) in campos {
                if pos + 4 <= b.len() {
                    b[pos..pos + 4].copy_from_slice(&valor.to_le_bytes());
                }
            }
        }
        Mutacao::IdRepetido(origem, tam, destino) => {
            let fim = (origem + tam).min(b.len());
            let copia = b[*origem..fim].to_vec();
            let destino = (*destino).min(b.len());
            b.splice(destino..destino, copia);
        }
    }
    b
}

/// Registros do texto (início, fim) para o `IdRepetido` e as posições.
fn registros_do(base: &[u8]) -> Vec<(usize, usize)> {
    let mut saida = Vec::new();
    let mut i = 0;
    while let Some(p) = base[i..].windows(2).position(|w| w == b"\n#") {
        let inicio = i + p + 1;
        let fim = base[inicio..]
            .iter()
            .position(|&b| b == b';')
            .map_or(base.len(), |q| inicio + q + 1);
        saida.push((inicio, fim));
        i = fim.max(inicio + 1);
        if i >= base.len() {
            break;
        }
    }
    saida
}

fn posicao(tam: usize) -> impl Strategy<Value = usize> {
    prop_oneof![0..tam.min(0x600), 0..tam.max(1)]
}

/// Trechos de texto que o fuzz insere (fixos, com a posição sorteada).
fn trecho_fixo() -> impl Strategy<Value = Vec<u8>> {
    prop_oneof![
        // Ciclo: dois placements apontando um para o outro, um ponto que aponta para si, e um
        // produto com representação cíclica.
        Just(
            b"#9000001=IFCLOCALPLACEMENT(#9000002,$);\n#9000002=IFCLOCALPLACEMENT(#9000001,$);\n\
#9000003=IFCCARTESIANPOINT((#9000003,1.,2.));\n\
#9000010=IFCWALL('0YvctVUKr0kugbFTf53O9L',$,$,$,$,#9000001,#9000011,$,$);\n\
#9000011=IFCPRODUCTDEFINITIONSHAPE($,$,(#9000012));\n\
#9000012=IFCSHAPEREPRESENTATION(#9000013,'Body','SweptSolid',(#9000012));\n\
#9000013=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-5,#9000013,$);\n"
                .to_vec()
        ),
        // String sem fim.
        Just(b"\n#9000030=IFCLABEL('sem fim;\n".to_vec()),
        // Número gigante: expoente absurdo e 10 mil dígitos.
        Just(b"\n#9000031=IFCREAL(1E999999);\n".to_vec()),
        Just(format!("\n#9000032=IFCREAL({});\n", "9".repeat(10_000)).into_bytes()),
        // Entidade com milhares de atributos.
        Just(format!("\n#9000033=IFCX({});\n", "$,".repeat(3000) + "$").into_bytes()),
        // Aninhamento profundo de listas, dentro de um produto com representação (assim a
        // geometria decodifica a lista, e a pilha é exercitada de verdade).
        Just(
            format!(
                "\n#9000040=IFCBUILDINGELEMENTPROXY('0YvctVUKr0kugbFTf53O9L',$,'x',$,$,$,#9000041,$,$);\n#9000041=IFCPRODUCTDEFINITIONSHAPE($,$,{}{});\n",
                "(".repeat(5000),
                ")".repeat(5000)
            )
            .into_bytes()
        ),
    ]
}

fn mutacao(tam: usize, registros: Vec<(usize, usize)>) -> impl Strategy<Value = Mutacao> {
    let registros = if registros.is_empty() {
        vec![(0, 1)]
    } else {
        registros
    };
    let tam_reg = prop::sample::select(registros);
    prop_oneof![
        prop::collection::vec((posicao(tam), any::<u8>()), 1..=24).prop_map(Mutacao::Trocar),
        (0..=tam).prop_map(Mutacao::Cortar),
        (posicao(tam), prop::collection::vec(any::<u8>(), 1..=64))
            .prop_map(|(p, b)| Mutacao::Inserir(p, b)),
        (posicao(tam), 1usize..=256).prop_map(|(p, t)| Mutacao::Apagar(p, t)),
        prop::collection::vec(
            (
                posicao(tam),
                prop_oneof![
                    Just(0xFFFF_FFFFu32),
                    Just(0x7FFF_FFFFu32),
                    Just(0x8000_0000u32),
                    Just(0u32)
                ]
            ),
            1..=6
        )
        .prop_map(Mutacao::CamposU32),
        (tam_reg, posicao(tam))
            .prop_map(|((a, b), p)| { Mutacao::IdRepetido(a, b.saturating_sub(a).max(1), p) }),
        (posicao(tam), trecho_fixo()).prop_map(|(p, t)| Mutacao::Inserir(p, t)),
        (posicao(tam), Just(b"'".to_vec())).prop_map(|(p, t)| Mutacao::Inserir(p, t)),
    ]
}

fn opcoes_do_fuzz() -> Opcoes {
    Opcoes {
        tempo_maximo: TEMPO_POR_CASO,
        gerar_geometria: true,
        ..opcoes(true)
    }
}

fn casos() -> u32 {
    std::env::var("LEITOR_IFC_CASOS")
        .ok()
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(CASOS_PADRAO)
}

fn semente() -> u64 {
    match std::env::var("LEITOR_IFC_SEMENTE") {
        Ok(v) if v.trim().eq_ignore_ascii_case("aleatoria") => std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(SEMENTE_PADRAO, |d| d.as_nanos() as u64),
        Ok(v) => v.trim().parse().unwrap_or(SEMENTE_PADRAO),
        Err(_) => SEMENTE_PADRAO,
    }
}

/// Bases válidas: o exportador (completo e leve) e os 14 arquivos do corpus pequeno. (A revisão
/// do PR 85 apontou que a versão anterior usava só um dos arquivos do corpus.)
fn bases() -> Vec<(String, Vec<u8>)> {
    let mut lista = vec![
        ("exportador-completo".to_string(), exportar_exemplo(0).0),
        ("exportador-leve".to_string(), exportar_exemplo(1).0),
    ];
    for caminho in arquivos_publicos() {
        let nome = caminho
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        lista.push((
            format!("corpus-{nome}"),
            std::fs::read(&caminho).expect("ler corpus"),
        ));
    }
    // Paredes com a espessura no X e um vão: o que as opções do Revit leem.
    let parede = |uso| {
        ParedeTeste::caixa(-80.0, 80.0, 0.0, 2370.0)
            .com_uso(uso)
            .com_vao(VaoTeste {
                centro: (0.0, 700.0),
                medidas: (400.0, 800.0),
                z: 0.0,
                altura: 2100.0,
                folha: Folha::Porta("SINGLE_SWING_LEFT", 90.0),
            })
    };
    lista.push((
        "paredes-do-revit".to_string(),
        ifc_de_paredes(&[
            parede(Uso::NaParede("AXIS1")),
            parede(Uso::NoTipo("AXIS1")).em(5000.0, 0.0, 30.0),
            parede(Uso::Nenhum).em(9000.0, 0.0, 0.0),
        ]),
    ));
    // Pontas em degrau: a camada do meio mais comprida de um lado e recuada do outro.
    let mut degrau = ParedeTeste::caixa(0.0, 3000.0, -100.0, 100.0)
        .com_uso(Uso::NaParede("AXIS2"))
        .com_vao(VaoTeste {
            centro: (1500.0, 0.0),
            medidas: (800.0, 400.0),
            z: 0.0,
            altura: 2100.0,
            folha: Folha::Porta("SINGLE_SWING_LEFT", 90.0),
        });
    degrau.contorno = vec![
        (0.0, -100.0),
        (3000.0, -100.0),
        (3000.0, -80.0),
        (2850.0, -80.0),
        (2850.0, 80.0),
        (3000.0, 80.0),
        (3000.0, 100.0),
        (60.0, 100.0),
        (60.0, 80.0),
        (0.0, 80.0),
    ];
    lista.push((
        "paredes-em-degrau".to_string(),
        ifc_de_paredes(&[degrau.clone(), degrau.em(3100.0, 0.0, 90.0)]),
    ));
    // Furos em malha: o da janela, de fundo inclinado, nas duas escritas, e um que só encosta na parede.
    let furo = || {
        let (n0, n1) = (-150.0, 150.0);
        let perfil = [
            (n0, 900.0),
            (20.0, 900.0),
            (n1, 850.0),
            (n1, 2100.0),
            (n0, 2100.0),
        ];
        MalhaTeste::prisma(&perfil, 1000.0, 2000.0, Folha::Janela)
    };
    let parede = ParedeTeste::caixa(0.0, 3000.0, -100.0, 100.0)
        .com_uso(Uso::NaParede("AXIS2"))
        .com_malha(MalhaTeste::prisma(
            &[(100.0, 0.0), (300.0, 0.0), (300.0, 500.0), (100.0, 500.0)],
            100.0,
            700.0,
            Folha::Nenhuma,
        ));
    lista.push((
        "furos-do-revit".to_string(),
        ifc_de_paredes(&[
            parede.clone().com_malha(furo()),
            parede
                .com_malha(furo().em_triangulos())
                .em(0.0, 4000.0, 30.0),
        ]),
    ));
    lista
}

/// Roda `casos` mutações. Com `converter`, cada arquivo que a leitura aceita também passa pela
/// conversão, metade dos casos com as opções do Revit: panic ou tempo esgotado na conversão reprovam o
/// caso.
fn roda(casos: u32, nome: &str, converter: bool) {
    silenciar_panics_da_leitura();
    let bases = bases();
    let semente = semente();
    let contagem = Contagem::default();
    let estrategia = {
        let bases_info: Vec<(usize, Vec<(usize, usize)>)> = bases
            .iter()
            .map(|(_, b)| (b.len(), registros_do(b)))
            .collect();
        (0..bases.len()).prop_flat_map(move |i| {
            let (tam, regs) = bases_info[i].clone();
            (Just(i), mutacao(tam, regs))
        })
    };
    let config = proptest::test_runner::Config {
        cases: casos,
        failure_persistence: None,
        rng_seed: RngSeed::Fixed(semente),
        max_shrink_iters: 30,
        ..proptest::test_runner::Config::default()
    };
    let mut executor = proptest::test_runner::TestRunner::new(config);
    let resultado = executor.run(&estrategia, |(i, m)| {
        let bytes = aplicar(&bases[i].1, &m);
        // Pelo conteúdo, e não ao acaso, para o caso que falhar se repetir igual.
        let do_revit = bytes.iter().fold(0u8, |a, b| a ^ b).count_ones() % 2 == 1;
        let inicio = Instant::now();
        let r = ler_bytes(bytes, &opcoes_do_fuzz());
        let tempo = inicio.elapsed();
        contagem.registrar(&r, tempo);
        prop_assert!(
            tempo < TEMPO_POR_CASO + Duration::from_secs(5),
            "demorou {tempo:?}"
        );
        if converter && let Ok(leitura) = &r {
            let opcoes_conversao = OpcoesConversao {
                tempo_maximo: TEMPO_POR_CASO,
                leituras_simultaneas_maximas: usize::MAX,
                revit: if do_revit {
                    OpcoesDoRevit::ligadas()
                } else {
                    OpcoesDoRevit::default()
                },
                ..OpcoesConversao::default()
            };
            let inicio_conversao = Instant::now();
            let resultado = leitor_ifc::converter(leitura, &opcoes_conversao);
            let tempo_conversao = inicio_conversao.elapsed();
            match resultado {
                Err(Erro::Danificado { detalhe }) if detalhe.contains("panic na conversão") => {
                    prop_assert!(false, "panic na conversão: {detalhe}");
                }
                Err(Erro::TempoEsgotado { .. }) => {
                    prop_assert!(
                        false,
                        "conversão passou do tempo máximo ({tempo_conversao:?})"
                    );
                }
                _ => {}
            }
        }
        Ok(())
    });
    let g = |c: &AtomicU64| c.load(Ordering::Relaxed);
    eprintln!(
        "fuzz {nome} (semente {semente}): casos {} | Ok {} | Err {} (panic pego {}, tempo esgotado {}) | maior tempo {:.2} s",
        g(&contagem.total),
        g(&contagem.ok),
        g(&contagem.erro),
        g(&contagem.panic_pego),
        g(&contagem.tempo_esgotado),
        g(&contagem.maior_tempo_us) as f64 / 1e6,
    );
    if let Err(e) = resultado {
        panic!("{nome} (semente {semente}; repita com LEITOR_IFC_SEMENTE={semente}): {e}");
    }
    assert_eq!(
        g(&contagem.panic_pego),
        0,
        "panic pego pela proteção: é defeito a investigar (ver docs/leitor-ifc-etapa0.md)"
    );
    assert_eq!(
        g(&contagem.tempo_esgotado),
        0,
        "caso que passou do tempo máximo: é defeito a investigar (ver docs/leitor-ifc-etapa0.md)"
    );
}

#[test]
fn fuzz_modelos_estragados() {
    roda(casos(), "normal", false);
}

#[test]
fn fuzz_conversao_2000() {
    roda(2000, "conversão 2000", true);
}

#[test]
#[ignore = "100 mil casos: rodar localmente com --ignored --nocapture (ver docs)"]
fn fuzz_100_mil() {
    roda(100_000, "100 mil", false);
}
