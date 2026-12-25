//! Tempo do movimento do mouse no modo de edição (etapa 2A, I1): a captura (`capturar`, o que a marca do cursor e a
//! medida usam a cada movimento) e a escolha (`escolher`, o clique) com **as entidades no próprio objeto em edição**:
//! 20 mil (meta) e 200 mil (lacuna medida). Três vistas: de perto (o objeto ocupa a tela), de longe (8 larguras) e
//! atrás de uma parede de outro objeto. Perspectiva, 1366 x 768, câmera fixa. Os cursores caem sobre o objeto (é ali
//! que a captura trabalha).
//!
//! Meta: p95 abaixo de 16 ms em release, com 20 mil (movimento e clique). Com 200 mil, o número sai declarado.
//!
//! Marcado `#[ignore]`: é uma medida, não um teste de regra. Rodar com
//! `cargo test --release -p editor --test tempo_do_movimento -- --ignored --nocapture --test-threads=1`.

use std::time::Instant;

use editor::escolha::{RegraDeGrupo, escolher, escolher_com_regra};
use editor::inferencia::{Contexto, EstadoDaInferencia, capturar};
use modelo::{Id, ObjetoLivre, Projecao, Transformacao};
use modelo_livre::{AlvosLivres, ModeloLivre, casos, malha_do_modelo};
use vista3d::matematica::V3;
use vista3d::{CameraVista, CenaVista, MalhaMundo, ReferenciaObjeto};

const L: f64 = 1366.0;
const A: f64 = 768.0;

/// O objeto em edição com `caixas` caixas de 600 mm (26 entidades cada), no mundo, e o que a vista precisa dele.
struct Cenario {
    cena: CenaVista,
    id: u32,
    alvos: AlvosLivres,
    t: Transformacao,
    /// Centro e largura da caixa do objeto, em mm no mundo (a câmera se põe em relação a isso).
    centro: V3,
    largura: f64,
    entidades: usize,
}

/// O objeto (de `caixas` caixas), e, se `parede`, uma parede de outro objeto entre a câmera e ele.
fn cenario(caixas: usize) -> Cenario {
    cenario_do_modelo(casos::caixas_diretas(caixas))
}

/// O objeto dado (já montado), e o que a vista precisa dele.
fn cenario_do_modelo(modelo: ModeloLivre) -> Cenario {
    let entidades = modelo_livre::contar_entidades(modelo.modelo());
    let alvos = AlvosLivres::de_modelo(&modelo);
    let t = Transformacao::translacao(0.0, 0.0, 0.0);
    let malha = malha_do_modelo(&modelo);
    let mut c = CenaVista::vazia();
    let mut min = [f64::MAX; 3];
    let mut max = [f64::MIN; 3];
    let mut sopa = Vec::with_capacity(malha.triangulos.len());
    for tri in &malha.triangulos {
        let v = tri.vertices.map(|i| t.aplicar(malha.vertices[i as usize]));
        for p in &v {
            for k in 0..3 {
                min[k] = min[k].min(p[k]);
                max[k] = max[k].max(p[k]);
            }
        }
        sopa.push((v, [190, 192, 200, 255]));
    }
    let id = c.adicionar(
        ReferenciaObjeto::ModeloLivre {
            objeto: Id::<ObjetoLivre>::novo(),
        },
        "Objeto em edição".into(),
        MalhaMundo::de_sopa(sopa),
    );
    let centro = [
        (min[0] + max[0]) / 2.0,
        (min[1] + max[1]) / 2.0,
        (min[2] + max[2]) / 2.0,
    ];
    let largura = (max[0] - min[0]).max(max[1] - min[1]).max(max[2] - min[2]);
    Cenario {
        cena: c,
        id,
        alvos,
        t,
        centro,
        largura,
        entidades,
    }
}

/// A câmera olha o objeto de `dist` mm de distância, pelo lado de menos Y, com uma leve elevação.
fn camera_de(centro: V3, dist: f64) -> CameraVista {
    let olho = [centro[0], centro[1] - dist, centro[2] + dist * 0.35];
    CameraVista {
        olho,
        alvo: centro,
        cima: [0.0, 0.0, 1.0],
        projecao: Projecao::Perspectiva {
            campo_de_visao: 45.0,
        },
        perto: 10.0,
        longe: dist * 50.0,
    }
}

/// Acrescenta à cena uma parede de outro objeto no meio do caminho da câmera até o centro (perpendicular ao olhar).
fn com_parede(c: &mut Cenario, cam: &CameraVista) {
    let meio = [
        cam.olho[0] + (c.centro[0] - cam.olho[0]) * 0.4,
        cam.olho[1] + (c.centro[1] - cam.olho[1]) * 0.4,
        cam.olho[2] + (c.centro[2] - cam.olho[2]) * 0.4,
    ];
    let lado = c.largura * 4.0;
    c.cena.adicionar(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        "parede".into(),
        MalhaMundo::caixa_orientada(
            &Transformacao::translacao(meio[0] - lado / 2.0, meio[1] - 50.0, meio[2] - lado / 2.0),
            lado,
            100.0,
            lado,
            [230, 220, 200, 255],
        ),
    );
}

/// Cursores espalhados pela caixa de tela do objeto (sequência determinística, sem depender do relógio).
fn cursores_sobre_o_objeto(cam: &CameraVista, c: &Cenario, n: usize) -> Vec<(f64, f64)> {
    let mut min = (f64::MAX, f64::MAX);
    let mut max = (f64::MIN, f64::MIN);
    for k in 0..8 {
        let p = [
            if k & 1 == 0 {
                c.centro[0] - c.largura / 2.0
            } else {
                c.centro[0] + c.largura / 2.0
            },
            if k & 2 == 0 {
                c.centro[1] - c.largura / 2.0
            } else {
                c.centro[1] + c.largura / 2.0
            },
            if k & 4 == 0 {
                c.centro[2] - c.largura / 2.0
            } else {
                c.centro[2] + c.largura / 2.0
            },
        ];
        if let Some((x, y, _)) = cam.projetar(p, L, A) {
            min = (min.0.min(x), min.1.min(y));
            max = (max.0.max(x), max.1.max(y));
        }
    }
    // A caixa de tela, recortada à vista.
    let (x0, y0) = (min.0.max(0.0), min.1.max(0.0));
    let (x1, y1) = (max.0.min(L), max.1.min(A));
    let mut semente: u64 = 0x2545_F491_4F6C_DD1D;
    let mut proximo = move || {
        semente ^= semente << 13;
        semente ^= semente >> 7;
        semente ^= semente << 17;
        (semente >> 11) as f64 / (1u64 << 53) as f64
    };
    (0..n)
        .map(|_| (x0 + proximo() * (x1 - x0), y0 + proximo() * (y1 - y0)))
        .collect()
}

fn resumo(mut v: Vec<f64>) -> (f64, f64, f64) {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let mediana = v[v.len() / 2];
    let p95 = v[(v.len() * 95) / 100];
    let maximo = *v.last().unwrap();
    (mediana, p95, maximo)
}

fn medir(nome: &str, caixas: usize, distancia_em_larguras: f64, parede: bool) {
    let t0 = Instant::now();
    let mut c = cenario(caixas);
    let montagem = t0.elapsed();
    let cam = camera_de(c.centro, c.largura * distancia_em_larguras);
    if parede {
        com_parede(&mut c, &cam);
    }
    let ctx = Contexto {
        cena: &c.cena,
        camera: &cam,
        largura: L,
        altura: A,
        corte: None,
        id_do_objeto: c.id,
        alvos: &c.alvos,
        transformacao: c.t,
        piso_mm: 0.0,
        escala: 1.0,
    };
    let pontos = cursores_sobre_o_objeto(&cam, &c, 400);
    let estado = EstadoDaInferencia::default();
    let mut tempos_captura = Vec::with_capacity(pontos.len());
    let mut tempos_escolha = Vec::with_capacity(pontos.len());
    let mut acertos = 0usize;
    for p in &pontos {
        let t1 = Instant::now();
        if capturar(&ctx, &estado, *p).is_some() {
            acertos += 1;
        }
        tempos_captura.push(t1.elapsed().as_secs_f64() * 1e3);
        let t2 = Instant::now();
        let _ = escolher(&ctx, *p);
        tempos_escolha.push(t2.elapsed().as_secs_f64() * 1e3);
    }
    let (cm, cp, cx) = resumo(tempos_captura);
    let (em, ep, ex) = resumo(tempos_escolha);
    println!(
        "{nome} ({} entidades no objeto): montagem {:.0} ms; capturar (movimento) mediana {cm:.3}, p95 {cp:.3}, máx {cx:.3} ms; \
         escolher (clique) mediana {em:.3}, p95 {ep:.3}, máx {ex:.3} ms; capturas {acertos}/{}",
        c.entidades,
        montagem.as_secs_f64() * 1e3,
        pontos.len()
    );
}

#[test]
#[ignore = "medida de tempo: rodar em release com --ignored"]
fn movimento_com_20_mil_entidades_no_objeto_em_edicao() {
    medir("20 mil, de perto", 769, 1.5, false);
    medir("20 mil, de longe", 769, 8.0, false);
    medir("20 mil, atrás de parede", 769, 3.0, true);
}

#[test]
#[ignore = "medida de tempo: rodar em release com --ignored"]
fn movimento_com_200_mil_entidades_no_objeto_em_edicao() {
    medir("200 mil, de perto", 7692, 1.5, false);
    medir("200 mil, de longe", 7692, 8.0, false);
    medir("200 mil, atrás de parede", 7692, 3.0, true);
}

/// As caixas de `caixas`, com a metade das primeiras (cada caixa tem 6 faces, em ordem de id) num grupo de peça e
/// esses grupos dentro de um grupo do usuário: é o objeto com grupo fechado. Devolve o modelo e o id desse grupo (P).
fn caixas_com_metade_num_grupo(caixas: usize) -> (ModeloLivre, u32) {
    let mut m = casos::caixas_diretas(caixas);
    let mut faces: Vec<u32> = m.modelo().faces.keys().copied().collect();
    faces.sort_unstable();
    assert_eq!(faces.len(), caixas * 6, "cada caixa tem 6 faces");
    let metade = caixas / 2;
    let p = m
        .operar(None, |x| {
            let mut pecas = Vec::with_capacity(metade);
            for caixa in faces.chunks(6).take(metade) {
                pecas.push(x.group(caixa, "Peça".to_string())?);
            }
            x.group(&pecas, "Conjunto".to_string())
        })
        .expect("grupo do usuário sobre a metade das caixas");
    (m, p)
}

/// Como `medir`, mas só a escolha (clique) e com o objeto de metade num grupo: a mesma escolha com `Fechados`
/// (o clique com grupo fechado) e com `Desligada` (o de antes), nas mesmas vistas.
fn medir_com_grupo_fechado(nome: &str, caixas: usize, distancia_em_larguras: f64, parede: bool) {
    let t0 = Instant::now();
    let (modelo, p) = caixas_com_metade_num_grupo(caixas);
    let mut c = cenario_do_modelo(modelo);
    let montagem = t0.elapsed();
    let cam = camera_de(c.centro, c.largura * distancia_em_larguras);
    if parede {
        com_parede(&mut c, &cam);
    }
    let ctx = Contexto {
        cena: &c.cena,
        camera: &cam,
        largura: L,
        altura: A,
        corte: None,
        id_do_objeto: c.id,
        alvos: &c.alvos,
        transformacao: c.t,
        piso_mm: 0.0,
        escala: 1.0,
    };
    let pontos = cursores_sobre_o_objeto(&cam, &c, 400);
    let tempos = |regra: RegraDeGrupo| -> Vec<f64> {
        pontos
            .iter()
            .map(|p| {
                let t = Instant::now();
                let _ = escolher_com_regra(&ctx, regra, *p);
                t.elapsed().as_secs_f64() * 1e3
            })
            .collect()
    };
    let (dm, dp, dx) = resumo(tempos(RegraDeGrupo::Desligada));
    let (fm, fp, fx) = resumo(tempos(RegraDeGrupo::Fechados));
    // Com o grupo P aberto (G4b): o clique dentro de P, com as peças de P à vista.
    let (am, ap, ax) = resumo(tempos(RegraDeGrupo::Aberto(p)));
    println!(
        "{nome} ({} entidades no objeto): montagem {:.0} ms; escolher Desligada mediana {dm:.3}, p95 {dp:.3}, máx {dx:.3} ms; \
         escolher Fechados mediana {fm:.3}, p95 {fp:.3}, máx {fx:.3} ms; escolher Aberto(P) mediana {am:.3}, p95 {ap:.3}, máx {ax:.3} ms; \
         razão p95 {:.2}; razão Aberto(P) p95 {:.2}; pontos {}",
        c.entidades,
        montagem.as_secs_f64() * 1e3,
        fp / dp,
        ap / dp,
        pontos.len()
    );
}

#[test]
#[ignore = "medida de tempo: rodar em release com --ignored"]
fn movimento_com_20_mil_e_metade_num_grupo_fechado() {
    medir_com_grupo_fechado("20 mil com metade num grupo, de perto", 769, 1.5, false);
    medir_com_grupo_fechado("20 mil com metade num grupo, de longe", 769, 8.0, false);
    medir_com_grupo_fechado(
        "20 mil com metade num grupo, atrás de parede",
        769,
        3.0,
        true,
    );
}
