//! Auxiliares dos testes de `importador::collada`: montagem de documentos Collada
//! pequenos em texto (caixas, fontes, cenas).

#![allow(dead_code)]

#[allow(unused_imports)]
pub use importador::cena::{Cena, Formato, Limites, Opcoes};
pub use importador::collada::{ErroCollada, ler_collada};
use importador::recursos::SemRecursos;

pub const IDENTIDADE: [f64; 16] = [
    1.0, 0.0, 0.0, 0.0, //
    0.0, 1.0, 0.0, 0.0, //
    0.0, 0.0, 1.0, 0.0, //
    0.0, 0.0, 0.0, 1.0,
];

/// Asset em milímetros, com Z para cima.
pub const ASSET_MM: &str = r#"<unit meter="0.001" name="milimetro"/><up_axis>Z_UP</up_axis>"#;

/// Monta um documento Collada 1.4: `asset` vai dentro de `<asset>`, `corpo` dentro de
/// `<COLLADA>`.
pub fn documento(asset: &str, corpo: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
         <COLLADA xmlns=\"http://www.collada.org/2005/11/COLLADASchema\" version=\"1.4.1\">\
         <asset>{asset}</asset>{corpo}</COLLADA>"
    )
}

/// `library_visual_scenes` com uma cena `Cena` e a `<scene>` que a instancia.
pub fn cena_com(nos: &str) -> String {
    format!(
        "<library_visual_scenes><visual_scene id=\"Cena\">{nos}</visual_scene>\
         </library_visual_scenes>\
         <scene><instance_visual_scene url=\"#Cena\"/></scene>"
    )
}

/// Lê com as opções dadas, sem recursos externos.
pub fn ler_com(xml: &str, opcoes: &Opcoes) -> Result<Cena, ErroCollada> {
    ler_collada(xml.as_bytes(), &SemRecursos, opcoes)
}

/// Lê com as opções padrão.
pub fn ler(xml: &str) -> Result<Cena, ErroCollada> {
    ler_com(xml, &Opcoes::default())
}

/// Assinatura de PNG seguida de lixo: o suficiente para o importador (que não decodifica).
pub const PNG_MINIMO: &[u8] = b"\x89PNG\r\n\x1a\nimagem de teste";

/// Lê com `a.png` (um PNG de teste) na pasta do modelo, e espera sucesso.
pub fn ler_ok_com_png(xml: &str) -> Cena {
    let recursos = importador::recursos::RecursosEmMemoria::novo().com("a.png", PNG_MINIMO);
    ler_collada(xml.as_bytes(), &recursos, &Opcoes::default())
        .unwrap_or_else(|e| panic!("a leitura devia dar certo, mas deu erro: {e}"))
}

/// Lê e espera sucesso (mostra a mensagem do erro se falhar).
pub fn ler_ok(xml: &str) -> Cena {
    ler(xml).unwrap_or_else(|e| panic!("a leitura devia dar certo, mas deu erro: {e}"))
}

/// Lê e espera erro.
pub fn ler_erro(xml: &str) -> ErroCollada {
    match ler(xml) {
        Ok(_) => panic!("a leitura devia falhar"),
        Err(e) => e,
    }
}

/// Texto de um `source` com um `float_array` e o acessor de `stride` componentes.
pub fn fonte(id: &str, valores: &[f64], stride: usize, nomes: &[&str]) -> String {
    let numeros: Vec<String> = valores.iter().map(|v| v.to_string()).collect();
    let params: String = nomes
        .iter()
        .map(|n| format!("<param name=\"{n}\" type=\"float\"/>"))
        .collect();
    format!(
        "<source id=\"{id}\"><float_array id=\"{id}-array\" count=\"{}\">{}</float_array>\
         <technique_common><accessor source=\"#{id}-array\" count=\"{}\" stride=\"{stride}\">\
         {params}</accessor></technique_common></source>",
        valores.len(),
        numeros.join(" "),
        valores.len() / stride
    )
}

/// Os oito cantos de uma caixa: o canto `i` tem x, y e z escolhidos pelos bits 0, 1 e 2.
pub fn cantos(origem: [f64; 3], tamanho: [f64; 3]) -> [[f64; 3]; 8] {
    let mut cantos = [[0.0; 3]; 8];
    for (i, canto) in cantos.iter_mut().enumerate() {
        for eixo in 0..3 {
            canto[eixo] = origem[eixo] + tamanho[eixo] * ((i >> eixo) & 1) as f64;
        }
    }
    cantos
}

/// As seis faces da caixa como quadriláteros (índices dos cantos), com a normal para
/// fora.
pub const FACES: [[usize; 4]; 6] = [
    [0, 2, 3, 1],
    [4, 5, 7, 6],
    [0, 1, 5, 4],
    [2, 6, 7, 3],
    [0, 4, 6, 2],
    [1, 3, 7, 5],
];

/// Como a primitiva da geometria é escrita.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Primitiva {
    /// `triangles`.
    Triangulos,
    /// `polylist` com quadriláteros.
    Polylist,
    /// `polygons` (um `p` por quadrilátero).
    Poligonos,
}

/// Uma `geometry` com `id`, composta por uma caixa (origem, tamanho) para cada item de
/// `caixas`, tudo numa malha só. `material` é o símbolo das primitivas, se houver.
pub fn geometria(
    id: &str,
    caixas: &[([f64; 3], [f64; 3])],
    primitiva: Primitiva,
    material: Option<&str>,
) -> String {
    let mut posicoes: Vec<f64> = Vec::new();
    let mut quadrilateros: Vec<[usize; 4]> = Vec::new();
    for (k, (origem, tamanho)) in caixas.iter().enumerate() {
        for canto in cantos(*origem, *tamanho) {
            posicoes.extend(canto);
        }
        for face in FACES {
            quadrilateros.push(face.map(|i| i + 8 * k));
        }
    }
    let atributo_material = material
        .map(|m| format!(" material=\"{m}\""))
        .unwrap_or_default();
    let entrada = format!("<input semantic=\"VERTEX\" source=\"#{id}-vert\" offset=\"0\"/>");
    let primitiva_xml = match primitiva {
        Primitiva::Triangulos => {
            let p: Vec<String> = quadrilateros
                .iter()
                .flat_map(|q| [[q[0], q[1], q[2]], [q[0], q[2], q[3]]])
                .flatten()
                .map(|i| i.to_string())
                .collect();
            format!(
                "<triangles{atributo_material} count=\"{}\">{entrada}<p>{}</p></triangles>",
                quadrilateros.len() * 2,
                p.join(" ")
            )
        }
        Primitiva::Polylist => {
            let vcount = vec!["4"; quadrilateros.len()].join(" ");
            let p: Vec<String> = quadrilateros
                .iter()
                .flatten()
                .map(|i| i.to_string())
                .collect();
            format!(
                "<polylist{atributo_material} count=\"{}\">{entrada}<vcount>{vcount}</vcount>\
                 <p>{}</p></polylist>",
                quadrilateros.len(),
                p.join(" ")
            )
        }
        Primitiva::Poligonos => {
            let ps: String = quadrilateros
                .iter()
                .map(|q| format!("<p>{} {} {} {}</p>", q[0], q[1], q[2], q[3]))
                .collect();
            format!(
                "<polygons{atributo_material} count=\"{}\">{entrada}{ps}</polygons>",
                quadrilateros.len()
            )
        }
    };
    format!(
        "<geometry id=\"{id}\" name=\"{id}-nome\"><mesh>{}\
         <vertices id=\"{id}-vert\"><input semantic=\"POSITION\" source=\"#{id}-pos\"/>\
         </vertices>{primitiva_xml}</mesh></geometry>",
        fonte(&format!("{id}-pos"), &posicoes, 3, &["X", "Y", "Z"])
    )
}

/// Documento completo com uma geometria (painel `comprimento` x `largura` x `espessura`,
/// em milímetros) e um nó que a instancia.
pub fn documento_painel(comprimento: f64, largura: f64, espessura: f64, prim: Primitiva) -> String {
    documento(
        ASSET_MM,
        &format!(
            "<library_geometries>{}</library_geometries>{}",
            geometria(
                "painel",
                &[([0.0; 3], [comprimento, largura, espessura])],
                prim,
                None
            ),
            cena_com("<node id=\"n\" name=\"Painel\"><instance_geometry url=\"#painel\"/></node>")
        ),
    )
}

/// Compara números com tolerância.
pub fn quase(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

/// `Limites` padrão com o ajuste dado.
pub fn limites(ajuste: impl FnOnce(&mut Limites)) -> Limites {
    let mut l = Limites::default();
    ajuste(&mut l);
    l
}

/// Uma `geometry` de id `g` com as posições dadas (xyz seguidos) e as primitivas dadas
/// (texto XML). O `vertices` tem id `g-vert`, e `entrada_vertex()` o referencia.
pub fn geometria_livre(posicoes: &[f64], primitivas: &str) -> String {
    format!(
        "<geometry id=\"g\" name=\"G\"><mesh>{}\
         <vertices id=\"g-vert\"><input semantic=\"POSITION\" source=\"#g-pos\"/></vertices>\
         {primitivas}</mesh></geometry>",
        fonte("g-pos", posicoes, 3, &["X", "Y", "Z"])
    )
}

/// `input` VERTEX com offset 0 para a geometria de `geometria_livre`.
pub fn entrada_vertex() -> &'static str {
    "<input semantic=\"VERTEX\" source=\"#g-vert\" offset=\"0\"/>"
}

/// Documento com a geometria dada (de id `g`) instanciada por um nó.
pub fn documento_geometria(geometria: &str) -> String {
    documento(
        ASSET_MM,
        &format!(
            "<library_geometries>{geometria}</library_geometries>{}",
            cena_com("<node id=\"n\"><instance_geometry url=\"#g\"/></node>")
        ),
    )
}

/// Soma das áreas dos triângulos de uma malha.
pub fn area_total(cena: &Cena, malha: usize) -> f64 {
    cena.malhas[malha]
        .triangulos
        .iter()
        .map(|t| {
            let [a, b, c] = t.posicoes;
            let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
            let n = [
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ];
            0.5 * (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt()
        })
        .sum()
}
