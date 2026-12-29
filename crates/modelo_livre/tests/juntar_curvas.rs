//! Juntar com curvas: a tabela do plano (entrega 3b) como testes fixos. Cada tipo de sólido (geradores em
//! `comum/solidos.rs`) roda pelos caminhos pedidos, com a semente `0x5eed + k`. Em release a quantidade é a da tabela; em
//! debug, a menor da tabela. Cada união Ok tem o volume conferido contra a referência, a peça fechada conferida, a caixa
//! envolvente conferida contra a das peças e, onde a tabela dá o número, as faces e os laços internos. Medidas inventadas.

#[path = "comum/solidos.rs"]
mod solidos;

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use glam::DVec3;
use modelo_livre::juntar::Caminho::{HojeDepoisNova, SoNova};
use modelo_livre::juntar::{
    Caminho, ErroJuntar, Juntado, chamadas_da_nova, com_caminho, juntar, zerar_chamadas_da_nova,
};
use modelo_livre::peca_fechada::{area_pelo_contorno, conferir};
use modelo_livre::{AlvoRef, ModeloLivre};
use sketchcraft::csg::Poly;
use sketchcraft::model::Id;
use solidos::{
    Caso, Sorteio, alvos_dos_grupos, area_dos_furos, caso_10, caso_12, caso_13, caso_14,
    caso_de_dois, duas_chapas_com_furos, faces_do, gera_tipo, levar, monta,
};

/// Prazo de cada união (segundos).
const PRAZO: Duration = Duration::from_secs(5);
/// Tolerância de posição (m) em cada eixo da caixa envolvente: a solda e a junção somadas.
const FOLGA_POSICAO_M: f64 = 3.5e-5;
/// Em debug, os casos com cilindro de mais lados que este são sorteados e descartados (tipos 4, 5, 10 e 12).
const LADOS_MAX_DEBUG: usize = 48;

/// A semente do tipo `k`: `0x5eed + k`.
fn semente(k: u8) -> u64 {
    0x5eed + k as u64
}

/// Quantidade de casos: a da tabela em release; em debug, a menor da tabela.
fn quantos(release: usize, debug: usize) -> usize {
    if cfg!(debug_assertions) {
        debug
    } else {
        release
    }
}

/// Prazo de uma união pelo `caminho`: a conta nova roda sem prazo (o tempo não é o assunto deste arquivo); a de hoje e a
/// dupla, com `PRAZO`.
fn prazo_de(caminho: Caminho) -> Option<Duration> {
    match caminho {
        SoNova => None,
        _ => Some(PRAZO),
    }
}

/// Une as peças pelo `caminho`, com `prazo`. Devolve o modelo (já com a união, se deu certo) e o resultado.
fn une(
    caminho: Caminho,
    pecas: &[Vec<Poly>],
    prazo: Option<Duration>,
) -> (ModeloLivre, Result<Juntado, ErroJuntar>) {
    let (mut m, alvos): (ModeloLivre, Vec<AlvoRef>) = monta(pecas);
    let r = com_caminho(caminho, || juntar(&mut m, &alvos, prazo));
    (m, r)
}

/// Caixa envolvente (mínimo e máximo, m) de um conjunto de pontos.
fn caixa_de(pontos: impl Iterator<Item = DVec3>) -> (DVec3, DVec3) {
    pontos.fold(
        (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
        |(lo, hi), p| (lo.min(p), hi.max(p)),
    )
}

/// Caixa envolvente das peças de entrada.
fn caixa_das_pecas(pecas: &[Vec<Poly>]) -> (DVec3, DVec3) {
    caixa_de(pecas.iter().flatten().flat_map(|p| p.pts.iter().copied()))
}

/// Caixa envolvente da união: os vértices das faces do resultado.
fn caixa_da_uniao(m: &ModeloLivre, j: &Juntado) -> (DVec3, DVec3) {
    let modelo = m.modelo();
    caixa_de(
        j.faces
            .iter()
            .filter_map(|f| modelo.faces.get(f))
            .flat_map(|face| face.outer.iter().chain(face.holes.iter().flatten()))
            .filter_map(|v| modelo.vertices.get(v))
            .map(|v| v.p),
    )
}

/// Confere uma união Ok: o volume (m³) contra `esperado`, com a `folga` (m³); a peça fechada; e a caixa envolvente da
/// união contra a das peças (`caixa_pecas`), a menos de `FOLGA_POSICAO_M` em cada eixo. Assim um deslocamento do conjunto
/// não passa.
fn confere_volume_e_peca(
    m: &ModeloLivre,
    j: &Juntado,
    caixa_pecas: (DVec3, DVec3),
    esperado: f64,
    folga: f64,
) {
    let diferenca = (j.volume_m3 - esperado).abs();
    assert!(
        diferenca <= folga,
        "volume {} m³ contra {} m³: diferença {} m³ acima da folga {} m³",
        j.volume_m3,
        esperado,
        diferenca,
        folga
    );
    let faces: BTreeSet<Id> = j.faces.iter().copied().collect();
    conferir(m.modelo(), &faces).expect("a união tem de ser peça fechada");
    let (lo_pecas, hi_pecas) = caixa_pecas;
    let (lo_uniao, hi_uniao) = caixa_da_uniao(m, j);
    let desvio = (lo_uniao - lo_pecas)
        .abs()
        .max_element()
        .max((hi_uniao - hi_pecas).abs().max_element());
    assert!(
        desvio <= FOLGA_POSICAO_M,
        "caixa da união {lo_uniao:?}..{hi_uniao:?} contra a das peças {lo_pecas:?}..{hi_pecas:?}: desvio {desvio} m acima de {FOLGA_POSICAO_M} m"
    );
}

/// Laços internos (furos) somados nas faces da união.
fn lacos_internos(m: &ModeloLivre, j: &Juntado) -> usize {
    j.faces
        .iter()
        .filter_map(|f| m.modelo().faces.get(f))
        .map(|face| face.holes.len())
        .sum()
}

/// Nenhuma conferência de forma além do volume, da peça fechada e da posição.
fn sem_forma(_: &Caso, _: &ModeloLivre, _: &Juntado) {}

/// Próximo caso da tabela. Em debug, sorteia e descarta os casos em que algum cilindro, a partir da peça `desde`, tem mais
/// de `LADOS_MAX_DEBUG` lados: a conta de hoje em curva com muitos lados não cabe no prazo de debug. Em release, nada é
/// pulado. Os casos que ficam são os mesmos, na mesma ordem de sorteio.
fn sem_cilindro_grande_em_debug(
    s: &mut Sorteio,
    gerar: impl Fn(&mut Sorteio) -> Caso,
    desde: usize,
) -> Caso {
    loop {
        let caso = gerar(s);
        // Um prisma tem n laterais e 2 tampas: os lados são os polígonos menos 2.
        let grande = caso.pecas[desde..]
            .iter()
            .any(|p| p.len() - 2 > LADOS_MAX_DEBUG);
        if !cfg!(debug_assertions) || !grande {
            return caso;
        }
    }
}

/// Roda `n` casos de `gerar` pelo `caminho`. Cada um tem de dar Ok, com o volume dentro da `folga` (m³), a peça fechada e
/// a posição. `conferir_forma` confere mais (faces e laços), quando a tabela dá o número.
fn todos_ok(
    semente: u64,
    n: usize,
    caminho: Caminho,
    prazo: Option<Duration>,
    folga: f64,
    gerar: impl Fn(&mut Sorteio) -> Caso,
    conferir_forma: impl Fn(&Caso, &ModeloLivre, &Juntado),
) {
    let mut s = Sorteio::com_semente(semente);
    for i in 0..n {
        let caso = gerar(&mut s);
        let (m, r) = une(caminho, &caso.pecas, prazo);
        match r {
            Ok(j) => {
                confere_volume_e_peca(&m, &j, caixa_das_pecas(&caso.pecas), caso.esperado, folga);
                conferir_forma(&caso, &m, &j);
            }
            Err(erro) => panic!("caso {i} de {caminho:?}: a união recusou com `{erro}`"),
        }
    }
}

/// Tipo 2: a chapa de 6 faces com o cilindro de `n` lados apoiado tem `6 + n + 1` faces e 1 laço interno (o topo da
/// chapa em volta do cilindro). `n` é o das laterais do cilindro: o prisma tem `n` laterais e 2 tampas.
fn forma_cilindro_na_chapa(caso: &Caso, m: &ModeloLivre, j: &Juntado) {
    let n = caso.pecas[1].len() - 2;
    assert_eq!(j.faces.len(), 6 + n + 1, "faces com cilindro de {n} lados");
    assert_eq!(
        lacos_internos(m, j),
        1,
        "laços internos com cilindro de {n} lados"
    );
}

/// Caixas encostadas, em caixas de até 8 × 8 × 8 cubinhos de 5 cm.
#[test]
fn caixas_encostadas() {
    for caminho in [HojeDepoisNova, SoNova] {
        zerar_chamadas_da_nova();
        todos_ok(
            semente(0),
            quantos(1000, 200),
            caminho,
            prazo_de(caminho),
            1e-9,
            |s| caso_de_dois(gera_tipo(0, s)),
            sem_forma,
        );
        if caminho == HojeDepoisNova {
            assert_eq!(
                chamadas_da_nova(),
                0,
                "a conta nova não tinha de ser chamada: a de hoje une as caixas"
            );
        }
    }
}

/// As caixas do tipo 0, giradas pelo mesmo giro.
#[test]
fn caixas_giradas_encostadas() {
    for caminho in [HojeDepoisNova, SoNova] {
        zerar_chamadas_da_nova();
        todos_ok(
            semente(1),
            quantos(1000, 200),
            caminho,
            prazo_de(caminho),
            1e-9,
            |s| caso_de_dois(gera_tipo(1, s)),
            sem_forma,
        );
        if caminho == HojeDepoisNova {
            assert_eq!(
                chamadas_da_nova(),
                0,
                "a conta nova não tinha de ser chamada: a de hoje une as caixas"
            );
        }
    }
}

/// Cilindro apoiado numa chapa. Folga 1e-9 m³ na conta nova sozinha e 2e-8 m³ em `HojeDepoisNova`, porque ali quem une
/// é a conta de hoje, cuja solda de 0,025 mm chegou a 0,0127 cm³.
#[test]
fn cilindro_em_chapa() {
    let n = quantos(60, 15);
    todos_ok(
        semente(2),
        n,
        SoNova,
        None,
        1e-9,
        |s| caso_de_dois(gera_tipo(2, s)),
        forma_cilindro_na_chapa,
    );
    todos_ok(
        semente(2),
        n,
        HojeDepoisNova,
        Some(PRAZO),
        2e-8,
        |s| caso_de_dois(gera_tipo(2, s)),
        forma_cilindro_na_chapa,
    );
}

/// O mesmo cilindro apoiado, com a peça girada.
#[test]
fn cilindro_em_chapa_girada() {
    let n = quantos(100, 15);
    todos_ok(
        semente(3),
        n,
        SoNova,
        None,
        1e-9,
        |s| caso_de_dois(gera_tipo(3, s)),
        sem_forma,
    );
    todos_ok(
        semente(3),
        n,
        HojeDepoisNova,
        Some(PRAZO),
        2e-8,
        |s| caso_de_dois(gera_tipo(3, s)),
        sem_forma,
    );
}

/// Dois cilindros que se cruzam, folga 1e-8 m³ nos dois caminhos. Em debug, sem cilindro de mais de 48 lados.
#[test]
fn cilindros_cruzados() {
    for caminho in [HojeDepoisNova, SoNova] {
        todos_ok(
            semente(4),
            quantos(60, 6),
            caminho,
            prazo_de(caminho),
            1e-8,
            |s| sem_cilindro_grande_em_debug(s, |s| caso_de_dois(gera_tipo(4, s)), 0),
            sem_forma,
        );
    }
}

/// Os mesmos cilindros que se cruzam, girados. Folga 1e-8 m³ nos dois caminhos. Em debug, sem cilindro de mais de 48 lados.
#[test]
fn cilindros_cruzados_girados() {
    for caminho in [HojeDepoisNova, SoNova] {
        todos_ok(
            semente(5),
            quantos(60, 6),
            caminho,
            prazo_de(caminho),
            1e-8,
            |s| sem_cilindro_grande_em_debug(s, |s| caso_de_dois(gera_tipo(5, s)), 0),
            sem_forma,
        );
    }
}

/// Prismas ao acaso (tipo 6). A folga de cada caso é `25e-6 * área_da_união / 3`, a da conta de hoje: a solda junta pontos
/// a até 0,025 mm, e esse deslocamento vezes a área vira volume. Pior medido: 0,54 cm³ na conta de hoje e 0,24 cm³ na nova.
/// Os casos que a união recusa são contados, não conferidos: `NaoEncosta` e `SemPecaFechada`.
#[derive(Debug, Default, PartialEq)]
struct Contagem {
    ok: usize,
    nao_encosta: usize,
    sem_peca_fechada: usize,
}

fn conta_prismas(caminho: Caminho, n: usize) -> Contagem {
    let mut s = Sorteio::com_semente(semente(6));
    let mut c = Contagem::default();
    for i in 0..n {
        let caso = caso_de_dois(gera_tipo(6, &mut s));
        let (m, r) = une(caminho, &caso.pecas, prazo_de(caminho));
        match r {
            Ok(j) => {
                let modelo = m.modelo();
                let area: f64 = j
                    .faces
                    .iter()
                    .filter_map(|f| modelo.faces.get(f))
                    .map(|face| area_pelo_contorno(modelo, face))
                    .sum();
                confere_volume_e_peca(
                    &m,
                    &j,
                    caixa_das_pecas(&caso.pecas),
                    caso.esperado,
                    25e-6 * area / 3.0,
                );
                c.ok += 1;
            }
            Err(ErroJuntar::NaoEncosta) => c.nao_encosta += 1,
            Err(ErroJuntar::SemPecaFechada) => c.sem_peca_fechada += 1,
            Err(erro) => panic!("caso {i} de {caminho:?}: erro fora da tabela: `{erro}`"),
        }
    }
    println!("prismas_ao_acaso {caminho:?} n={n}: {c:?}");
    c
}

#[test]
fn prismas_ao_acaso() {
    let n = quantos(500, 60);
    let hoje_depois = conta_prismas(HojeDepoisNova, n);
    let so_nova = conta_prismas(SoNova, n);
    let (esperado_hoje, esperado_nova) = if cfg!(debug_assertions) {
        // Medidos em debug (n = 60) na primeira rodada: 56 Ok e 4 NaoEncosta nos dois caminhos.
        (
            Contagem {
                ok: 56,
                nao_encosta: 4,
                sem_peca_fechada: 0,
            },
            Contagem {
                ok: 56,
                nao_encosta: 4,
                sem_peca_fechada: 0,
            },
        )
    } else {
        (
            Contagem {
                ok: 453,
                nao_encosta: 47,
                sem_peca_fechada: 0,
            },
            Contagem {
                ok: 452,
                nao_encosta: 47,
                sem_peca_fechada: 1,
            },
        )
    };
    assert_eq!(hoje_depois, esperado_hoje, "HojeDepoisNova");
    assert_eq!(so_nova, esperado_nova, "SoNova");
}

/// Uma chapa com furos de cada lado (duas chapas, uma em cima da outra). Os dois laços grandes (topo da de baixo e base da
/// de cima) ficam com todos os furos: um furo passante aparece como laço interno nas duas faces grandes.
fn confere_duas_chapas_com_furos(por_lado: usize) {
    let (mut m, grupos) = duas_chapas_com_furos(por_lado);
    let alvos = alvos_dos_grupos(&m, &grupos);
    let r = com_caminho(SoNova, || juntar(&mut m, &alvos, None));
    let j =
        r.unwrap_or_else(|erro| panic!("duas chapas com {} furos: `{erro}`", por_lado * por_lado));
    let furos = por_lado * por_lado;
    let esperado = (1.0 - area_dos_furos(por_lado)) * 0.04;
    // As duas chapas ocupam de (0, 0, 0) a (1, 1, 0,04) m.
    let caixa = (DVec3::ZERO, DVec3::new(1.0, 1.0, 0.04));
    confere_volume_e_peca(&m, &j, caixa, esperado, 1e-9);
    let com_laco: Vec<usize> = j
        .faces
        .iter()
        .filter_map(|f| m.modelo().faces.get(f))
        .map(|face| face.holes.len())
        .filter(|n| *n > 0)
        .collect();
    assert_eq!(
        com_laco,
        vec![furos, furos],
        "as duas faces grandes, cada uma com {furos} laços internos"
    );
}

/// Cem furos nas duas chapas (dez por lado). Só release: em debug a união demora demais (o teste roda sem prazo).
#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "rodada diária: em debug a união demora demais (o teste roda sem prazo)"
)]
fn cem_furos_nas_duas_chapas() {
    confere_duas_chapas_com_furos(10);
}

/// A versão pequena de `cem_furos_nas_duas_chapas` (dois por lado, quatro furos), que roda sempre.
#[test]
fn quatro_furos_nas_duas_chapas() {
    confere_duas_chapas_com_furos(2);
}

/// Cem furos nas duas chapas, uma azul e outra vermelha (só release, como `cem_furos_nas_duas_chapas`): a conta nova
/// une com o prazo de 30 s, as duas cores ficam e cada face grande tem 100 laços internos.
#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "rodada diária: em debug a união demora demais (o teste tem prazo de 30 s)"
)]
fn cem_furos_em_duas_cores() {
    let (mut m, grupos) = duas_chapas_com_furos(10);
    let cores: Vec<(Vec<Id>, &str)> = grupos
        .iter()
        .zip(["Azul", "Vermelha"])
        .map(|(g, cor)| (faces_do(&m, *g).into_iter().collect(), cor))
        .collect();
    m.operar(None, |x| {
        for (fs, cor) in &cores {
            x.materials.insert((*cor).into(), Default::default());
            for f in fs {
                x.faces.get_mut(f).expect("face").material = Some((*cor).into());
            }
        }
        Ok(())
    })
    .expect("cores");
    let alvos = alvos_dos_grupos(&m, &grupos);
    let inicio = Instant::now();
    let j = com_caminho(HojeDepoisNova, || {
        juntar(&mut m, &alvos, Some(Duration::from_secs(30)))
    })
    .unwrap_or_else(|erro| panic!("duas cores com 100 furos: `{erro}`"));
    eprintln!(
        "cem furos em duas cores: {:.3} s",
        inicio.elapsed().as_secs_f64()
    );
    let presentes: BTreeSet<String> = faces_do(&m, j.grupo)
        .iter()
        .filter_map(|f| m.modelo().faces.get(f)?.material.clone())
        .collect();
    assert!(
        presentes.contains("Azul") && presentes.contains("Vermelha"),
        "as duas cores tinham de ficar: {presentes:?}"
    );
    let com_laco: Vec<usize> = j
        .faces
        .iter()
        .filter_map(|f| m.modelo().faces.get(f))
        .map(|face| face.holes.len())
        .filter(|n| *n > 0)
        .collect();
    assert_eq!(
        com_laco,
        vec![100, 100],
        "as duas faces grandes, cada uma com 100 laços internos"
    );
}

/// Três cilindros que se cruzam, na conta nova, sem prazo. Folga 1e-8 m³. Em debug, sem cilindro de mais de 48 lados.
#[test]
fn tres_cilindros_cruzados() {
    todos_ok(
        semente(12),
        quantos(60, 4),
        SoNova,
        None,
        1e-8,
        |s| sem_cilindro_grande_em_debug(s, caso_12, 0),
        sem_forma,
    );
}

/// Um miolo prismático com cilindros apoiados em faces giradas. Folga 1e-8 m³ nos dois caminhos. Em debug, sem cilindro
/// de mais de 48 lados (a partir da peça 1: a do miolo fica de fora).
#[test]
fn cilindros_em_faces_giradas_de_um_miolo() {
    for caminho in [HojeDepoisNova, SoNova] {
        todos_ok(
            semente(10),
            quantos(60, 6),
            caminho,
            prazo_de(caminho),
            1e-8,
            |s| sem_cilindro_grande_em_debug(s, caso_10, 1),
            sem_forma,
        );
    }
}

/// Um caso dos tipos 2 a 5, levado a 100 m de distância (x e y), em `HojeDepoisNova`. Folga 1e-8 m³.
#[test]
fn longe_da_origem() {
    todos_ok(
        semente(13),
        quantos(30, 4),
        HojeDepoisNova,
        Some(PRAZO),
        1e-8,
        |s| {
            let caso = caso_13(s);
            levar(&caso, DVec3::new(100.0, 100.0, 0.0))
        },
        sem_forma,
    );
}

/// Fila de dez caixas com um cilindro em cada uma das dez primeiras. Só release. Em `HojeDepoisNova`, tem de dar Ok, com o
/// volume dentro de 1e-8 m³ do esperado, a peça fechada e a posição.
#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "rodada diária: em debug a união passa do prazo de 5 s"
)]
fn fila_de_dez_pecas() {
    let mut s = Sorteio::com_semente(semente(14));
    let caso = caso_14(10, &mut s);
    let (m, r) = une(HojeDepoisNova, &caso.pecas, Some(PRAZO));
    match r {
        Ok(j) => confere_volume_e_peca(&m, &j, caixa_das_pecas(&caso.pecas), caso.esperado, 1e-8),
        Err(erro) => panic!("fila de dez peças: a união recusou com `{erro}`"),
    }
}
