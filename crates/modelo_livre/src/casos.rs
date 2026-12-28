//! Casos de prova do modelo livre, para os testes de outros crates (o editor, por exemplo) que não têm o núcleo.
//! Não entram no programa: o programa só usa `ModeloLivre` pela porta.

use std::collections::BTreeMap;
use std::sync::Arc;

use glam::{DMat4, DVec3};
use sketchcraft::model::{Definition, Face, Instance, Model};

use crate::seguro::ModeloLivre;

/// Modelo acima do teto de cantos do núcleo, que mesmo assim abre: um anel de 1000 cantos (diâmetro de 1 m) em 1000
/// faces que compartilham o mesmo contorno, colocado 21 vezes (de 0 a 200 mm em X). Cada colocação tem 1000 × 1000
/// cantos, e 21 delas passam de 20 milhões. As cópias (arestas + faces + colocações) ficam em 42 mil, bem abaixo do
/// teto de expansão. A malha desse modelo sai incompleta e vazia; as medidas saem (1200 × 1000 × 0 mm).
pub fn modelo_acima_do_teto_de_cantos() -> ModeloLivre {
    let mut m = Model::default();
    let n = 1000usize;
    let anel: Vec<u32> = (0..n)
        .map(|i| {
            let t = i as f64 / n as f64 * std::f64::consts::TAU;
            m.vertex(DVec3::new(0.5 * t.cos(), 0.5 * t.sin(), 0.0))
        })
        .collect();
    for i in 0..n {
        m.edge(anel[i], anel[(i + 1) % n]);
    }
    m.next_id = 900_000;
    for _ in 0..1000 {
        m.next_id += 1;
        let id = m.next_id;
        m.faces.insert(
            id,
            Face {
                outer: anel.clone(),
                ..Default::default()
            },
        );
    }
    let mut raiz = Model {
        next_id: 500_000,
        ..Default::default()
    };
    raiz.next_id += 1;
    let def = raiz.next_id;
    raiz.definitions.insert(
        def,
        Definition {
            name: "Anel".into(),
            model: Arc::new(m),
            attrs: BTreeMap::new(),
            ..Default::default()
        },
    );
    for k in 0..21 {
        raiz.next_id += 1;
        let id = raiz.next_id;
        raiz.instances.insert(
            id,
            Instance {
                def,
                name: format!("Anel {k}"),
                transform: DMat4::from_translation(DVec3::new(k as f64 * 0.01, 0.0, 0.0)),
                tag: None,
                hidden: false,
                attrs: BTreeMap::new(),
                parent: None,
            },
        );
    }
    ModeloLivre::de_model(raiz).expect("o caso de prova abre").0
}

/// Caixas de 600 mm, uma por posição de uma grade de 100 colunas (passo de 0,7 m), montadas direto no `Model` (sem
/// `operar`, que refaz a operação inteira a cada peça). Cada caixa tem 26 entidades: 8 pontos, 12 arestas e 6 faces.
/// Usa-se para medir a tesselação e o tempo até a primeira imagem com 20 mil (769 caixas) e 200 mil entidades.
pub fn caixas_diretas(caixas: usize) -> ModeloLivre {
    caixas_em((0..caixas).map(|i| ((i % 100) as f64 * 0.7, (i / 100) as f64 * 0.7)))
}

/// Duas caixas no mesmo lugar: cada triângulo tem um gêmeo à mesma distância, então o acerto empata de verdade
/// (I1, desempate do menor índice).
pub fn caixas_coincidentes() -> ModeloLivre {
    caixas_em([(0.0, 0.0), (0.0, 0.0)])
}

/// Uma caixa de 0,6 m com o canto em (x, y), montada no `Model` `m` (sem o núcleo de CSG).
fn caixa_em_modelo(m: &mut Model, x: f64, y: f64) {
    // Vértice i: bit 0 = x, bit 1 = y, bit 2 = z.
    let v: Vec<u32> = (0..8usize)
        .map(|b| {
            let p = DVec3::new(
                x + 0.6 * (b & 1) as f64,
                y + 0.6 * ((b >> 1) & 1) as f64,
                0.6 * ((b >> 2) & 1) as f64,
            );
            m.vertex(p)
        })
        .collect();
    let arestas = [
        (0, 1),
        (1, 3),
        (3, 2),
        (2, 0),
        (4, 5),
        (5, 7),
        (7, 6),
        (6, 4),
        (0, 4),
        (1, 5),
        (3, 7),
        (2, 6),
    ];
    for (a, b) in arestas {
        m.edge(v[a], v[b]);
    }
    let contornos: [[usize; 4]; 6] = [
        [0, 1, 3, 2],
        [4, 6, 7, 5],
        [0, 4, 5, 1],
        [2, 3, 7, 6],
        [0, 2, 6, 4],
        [1, 5, 7, 3],
    ];
    for c in contornos {
        m.next_id += 1;
        let id = m.next_id;
        m.faces.insert(
            id,
            Face {
                outer: c.iter().map(|&k| v[k]).collect(),
                ..Default::default()
            },
        );
    }
}

/// Caixas de 0,6 m por posição (x, y), no modelo direto (sem o núcleo de CSG).
fn caixas_em(posicoes: impl IntoIterator<Item = (f64, f64)>) -> ModeloLivre {
    let mut m = Model::default();
    for (x, y) in posicoes {
        caixa_em_modelo(&mut m, x, y);
    }
    ModeloLivre::de_model(m).expect("as caixas abrem").0
}

/// Um componente: instância de uma caixa de 0,6 m com o canto na origem, dentro do grupo `pai`, com a origem em
/// `origem` (m). Tudo num só `operar`, para valer de uma vez. Devolve o id da instância.
pub fn componente_no_grupo(m: &mut ModeloLivre, pai: u32, origem: DVec3) -> u32 {
    inserir_componente(m, Some(pai), origem)
}

/// Um componente solto, sem grupo: a mesma caixa de 0,6 m de `componente_no_grupo`, com a origem em `origem` (m).
/// Devolve o id da instância.
pub fn componente_solto(m: &mut ModeloLivre, origem: DVec3) -> u32 {
    inserir_componente(m, None, origem)
}

/// Insere a instância da caixa de 0,6 m, com `pai` (grupo) ou sem pai, em `origem`. Num só `operar`.
fn inserir_componente(m: &mut ModeloLivre, pai: Option<u32>, origem: DVec3) -> u32 {
    m.operar(None, |r| {
        let mut caixa = Model::default();
        caixa_em_modelo(&mut caixa, 0.0, 0.0);
        r.next_id += 1;
        let def = r.next_id;
        r.definitions.insert(
            def,
            Definition {
                name: "Componente".into(),
                model: Arc::new(caixa),
                attrs: BTreeMap::new(),
                ..Default::default()
            },
        );
        r.next_id += 1;
        let id = r.next_id;
        r.instances.insert(
            id,
            Instance {
                def,
                name: "Componente".into(),
                transform: DMat4::from_translation(origem),
                tag: None,
                hidden: false,
                attrs: BTreeMap::new(),
                parent: pai,
            },
        );
        Ok(id)
    })
    .expect("o componente entra no modelo")
}

/// A geometria, como o projeto a guarda, de uma caixa de 600 mm com uma linha solta presa ao canto do topo (para fora
/// da caixa) e a face do topo gravada com uma espora (canto, ponta, canto). É o arquivo que precisa de reparo ao abrir:
/// `de_geometria` devolve reparos. Não passa pela porta (a espora não passaria), por isso a serialização é direta.
pub fn geometria_com_espora() -> modelo::GeometriaLivre {
    use crate::desenho;
    use crate::geometria::{caixa_em_mm, de_geometria};
    use glam::DVec3;
    use modelo::{FORMATO_GEOMETRIA_LIVRE, Secao};
    use serde_json::Value;

    let (mut m, _) =
        de_geometria(&caixa_em_mm([600.0, 600.0, 600.0]).expect("caixa")).expect("caixa abre");
    let grupo = Some(
        *m.modelo()
            .groups
            .keys()
            .next()
            .expect("a caixa tem um grupo"),
    );
    let d = desenho::desenhar_linha(
        &mut m,
        grupo,
        DVec3::new(0.0, 0.0, 0.6),
        DVec3::new(-0.2, -0.2, 0.6),
        None,
    )
    .expect("linha solta");
    let mut cru: Model = m.modelo().clone();
    let topo = *cru
        .faces
        .keys()
        .find(|f| cru.normal(**f).normalize().z > 0.9)
        .expect("face do topo");
    let e = cru.edges[&d.arestas[0]].clone();
    let (canto, ponta) = if cru.p(e.a).x == 0.0 {
        (e.a, e.b)
    } else {
        (e.b, e.a)
    };
    let face = cru.faces.get_mut(&topo).expect("topo");
    let i = face
        .outer
        .iter()
        .position(|v| *v == canto)
        .expect("canto no topo");
    face.outer.insert(i + 1, ponta);
    face.outer.insert(i + 2, canto);
    let Value::Object(mapa) = serde_json::to_value(&cru).expect("o modelo grava") else {
        panic!("o modelo não grava como objeto");
    };
    modelo::GeometriaLivre {
        formato: FORMATO_GEOMETRIA_LIVRE,
        secoes: mapa
            .into_iter()
            .map(|(nome, valor)| (nome, Secao::de_json(valor)))
            .collect(),
    }
}

/// A geometria, como o projeto a guarda, de um bloco de 0,9 x 0,4 x 0,72 m com rabo de andorinha no topo (boca de 0,3,
/// fundo de 0,4, fundura de 0,1). O fundo do rabo, puxado para cima, encosta nas laterais que se estreitam: o limite
/// dele é 0 (é o caso B6.8 de `tests/puxar.rs`, aqui para a sessão do editor, que não tem o núcleo de CSG).
pub fn geometria_rabo_de_andorinha() -> modelo::GeometriaLivre {
    use crate::geometria::para_geometria;
    use sketchcraft::csg;

    let p = |x: f64, z: f64| DVec3::new(x, 0.0, z);
    let perfil = [
        p(0.0, 0.0),
        p(0.9, 0.0),
        p(0.9, 0.72),
        p(0.6, 0.72),
        p(0.65, 0.62),
        p(0.25, 0.62),
        p(0.3, 0.72),
        p(0.0, 0.72),
    ];
    let mut m = ModeloLivre::novo();
    m.operar(None, |m| {
        csg::to_group(
            m,
            &csg::prism(&perfil, DVec3::new(0.0, 0.4, 0.0), None),
            "rabo",
        )
    })
    .expect("o rabo entra");
    para_geometria(&m).expect("o rabo grava")
}
