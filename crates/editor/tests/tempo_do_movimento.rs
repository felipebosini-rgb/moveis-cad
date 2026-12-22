//! Tempo do movimento do mouse no modo de edição (etapa 2A): a captura (`capturar`, o que a marca do cursor e a
//! medida usam a cada movimento) e a escolha (`escolher`, o clique), com uma cena de 20 mil e de 200 mil caixas
//! de outros objetos, e o objeto em edição no meio. Vista 1366 x 768, perspectiva, câmera fixa.
//!
//! Marcado `#[ignore]`: é uma medida, não um teste de regra. Rodar com
//! `cargo test --release -p editor --test tempo_do_movimento -- --ignored --nocapture --test-threads=1`.

use std::time::Instant;

use editor::escolha::escolher;
use editor::inferencia::{Contexto, EstadoDaInferencia, capturar};
use modelo::{Id, ObjetoLivre, Projecao, Transformacao};
use modelo_livre::{AlvosLivres, caixa_em_mm, de_geometria, malha_do_modelo};
use vista3d::{CameraVista, CenaVista, MalhaMundo, ReferenciaObjeto};

const L: f64 = 1366.0;
const A: f64 = 768.0;

fn camera() -> CameraVista {
    CameraVista {
        olho: [6000.0, -7000.0, 5000.0],
        alvo: [6000.0, 3000.0, 0.0],
        cima: [0.0, 0.0, 1.0],
        projecao: Projecao::Perspectiva {
            campo_de_visao: 45.0,
        },
        perto: 10.0,
        longe: 100_000.0,
    }
}

/// `n` caixas de 100 mm numa grade de 300 mm, mais o objeto em edição (uma caixa de 600 mm em x = 6000).
fn cena(n: usize) -> (CenaVista, u32, AlvosLivres, Transformacao) {
    let mut c = CenaVista::vazia();
    let lado = (n as f64).sqrt().ceil() as usize;
    for i in 0..n {
        let (x, y) = ((i % lado) as f64 * 300.0, (i / lado) as f64 * 300.0);
        c.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            "caixa".into(),
            MalhaMundo::caixa_orientada(
                &Transformacao::translacao(x, y, 0.0),
                100.0,
                100.0,
                100.0,
                [200, 200, 200, 255],
            ),
        );
    }
    let geometria = caixa_em_mm([600.0, 600.0, 600.0]).expect("caixa");
    let (modelo, _) = de_geometria(&geometria).expect("abre");
    let alvos = AlvosLivres::de_modelo(&modelo);
    let t = Transformacao::translacao(6000.0, 0.0, 0.0);
    let malha = malha_do_modelo(&modelo);
    let mut sopa = Vec::new();
    for tri in &malha.triangulos {
        let v = tri.vertices.map(|i| t.aplicar(malha.vertices[i as usize]));
        sopa.push((v, [190, 192, 200, 255]));
    }
    let id = c.adicionar(
        ReferenciaObjeto::ModeloLivre {
            objeto: Id::<ObjetoLivre>::novo(),
        },
        "Objeto em edição".into(),
        MalhaMundo::de_sopa(sopa),
    );
    (c, id, alvos, t)
}

/// Pontos do cursor espalhados pela vista (sequência determinística).
fn cursores(n: usize) -> Vec<(f64, f64)> {
    let mut semente: u64 = 0x2545_F491_4F6C_DD1D;
    let mut proximo = move || {
        semente ^= semente << 13;
        semente ^= semente >> 7;
        semente ^= semente << 17;
        (semente >> 11) as f64 / (1u64 << 53) as f64
    };
    (0..n).map(|_| (proximo() * L, proximo() * A)).collect()
}

fn medir(nome: &str, n_objetos: usize) {
    let t0 = Instant::now();
    let (c, id, alvos, t) = cena(n_objetos);
    let montagem = t0.elapsed();
    let cam = camera();
    let ctx = Contexto {
        cena: &c,
        camera: &cam,
        largura: L,
        altura: A,
        corte: None,
        id_do_objeto: id,
        alvos: &alvos,
        transformacao: t,
        piso_mm: 0.0,
        escala: 1.0,
    };
    let pontos = cursores(400);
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
    let resumo = |mut v: Vec<f64>| {
        v.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let mediana = v[v.len() / 2];
        let p95 = v[(v.len() * 95) / 100];
        let maximo = *v.last().unwrap();
        (mediana, p95, maximo)
    };
    let (cm, cp, cx) = resumo(tempos_captura);
    let (em, ep, ex) = resumo(tempos_escolha);
    println!(
        "{nome}: montagem da cena {:.0} ms; capturar (movimento) mediana {cm:.3} ms, p95 {cp:.3} ms, máx {cx:.3} ms; \
         escolher (clique) mediana {em:.3} ms, p95 {ep:.3} ms, máx {ex:.3} ms; cursores que acertam {acertos}/{}",
        montagem.as_secs_f64() * 1e3,
        pontos.len()
    );
}

#[test]
#[ignore = "medida de tempo: rodar em release com --ignored"]
fn movimento_com_20_mil_objetos_e_200_mil() {
    medir("20 mil", 20_000);
    medir("200 mil", 200_000);
}
