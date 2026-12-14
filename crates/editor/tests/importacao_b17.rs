//! "Remover pontos perdidos" (B17) depois do B07 (N4): o B17 usa a caixa do referencial atual (já
//! recentrado), nunca apaga o bloco inteiro e o bloco é reexaminado depois da remoção.

use editor::Sessao;
use importador::recursos::SemRecursos;
use inspecao::Codigo;

/// Malha de 20 × 20 quadrados de 100 mm a 20 km da origem (o B07 recentra; com centenas de
/// vértices o P99 deixa de fora um ponto isolado) e um triângulo solto a 5 km.
fn obj_malha_longe_com_ponto_perdido() -> String {
    let x0 = 20_000_000.0;
    let n = 20usize;
    let mut obj = String::from("o C\n");
    for j in 0..=n {
        for i in 0..=n {
            obj.push_str(&format!(
                "v {} {} 0\n",
                x0 + (i as f64) * 100.0,
                (j as f64) * 100.0
            ));
        }
    }
    let idx = |i: usize, j: usize| j * (n + 1) + i + 1;
    for j in 0..n {
        for i in 0..n {
            let (a, b, c, d) = (idx(i, j), idx(i + 1, j), idx(i + 1, j + 1), idx(i, j + 1));
            obj.push_str(&format!("f {a} {b} {c}\nf {a} {c} {d}\n"));
        }
    }
    // Triângulo perdido a 5 km (fora do corpo principal).
    let base = (n + 1) * (n + 1) + 1;
    obj.push_str(&format!(
        "v 5000000 0 0\nv 5000100 0 0\nv 5000000 100 0\nf {} {} {}\n",
        base,
        base + 1,
        base + 2
    ));
    obj
}

fn triangulos_visiveis(cena: &importador::Cena) -> usize {
    cena.malhas.iter().map(|m| m.triangulos.len()).sum()
}

#[test]
fn b17_depois_do_b07_nao_apaga_o_bloco_inteiro() {
    let mut s = Sessao::nova();
    let mut imp = s
        .preparar_importacao(
            obj_malha_longe_com_ponto_perdido().as_bytes(),
            "longe.obj",
            &SemRecursos,
        )
        .expect("preparar");
    let pos = imp
        .decisoes()
        .iter()
        .position(|d| d.codigo == Codigo::B17)
        .expect("o ponto perdido a 5 km deve gerar a decisão B17");
    imp.responder_decisao(pos, true)
        .expect("remover pontos perdidos");
    let restantes = triangulos_visiveis(imp.cena());
    assert_eq!(
        restantes, 800,
        "o corpo principal tem 800 triângulos: sobrou {restantes} (menos apagou o bloco, mais não tirou o ponto)"
    );
    assert!(imp.precisa_guardar_original());
}

/// Quantos triângulos a importação mostra quando a pessoa responde `remover` à decisão B17.
fn triangulos_respondendo_b17(s: &mut Sessao, remover: bool) -> usize {
    let mut imp = s
        .preparar_importacao(
            obj_malha_longe_com_ponto_perdido().as_bytes(),
            "longe.obj",
            &SemRecursos,
        )
        .expect("preparar");
    let pos = imp
        .decisoes()
        .iter()
        .position(|d| d.codigo == Codigo::B17)
        .expect("a decisão B17 deve ser pedida de novo na reimportação");
    imp.responder_decisao(pos, remover).expect("responder B17");
    triangulos_visiveis(imp.cena())
}

#[test]
fn reimportar_com_manter_pontos_nao_usa_cache_de_quem_removeu() {
    // Referência: importação nova, com "Manter".
    let base = triangulos_respondendo_b17(&mut Sessao::nova(), false);

    // A pessoa remove os pontos e confirma; a mesma sessão reimporta o mesmo arquivo.
    let mut s = Sessao::nova();
    let mut imp = s
        .preparar_importacao(
            obj_malha_longe_com_ponto_perdido().as_bytes(),
            "longe.obj",
            &SemRecursos,
        )
        .expect("preparar");
    let pos = imp
        .decisoes()
        .iter()
        .position(|d| d.codigo == Codigo::B17)
        .expect("decisão B17");
    imp.responder_decisao(pos, true).expect("remover");
    s.confirmar_importacao(&imp, editor::ComoEntra::Decoracao)
        .expect("confirmar");

    let reimportado = triangulos_respondendo_b17(&mut s, false);
    assert_eq!(
        reimportado, base,
        "o cache guardou o bloco sem os pontos e 'Manter' não os devolveu"
    );
}

/// GLB com 2 nós: 0 = nó vazio (o B13 tira, e o bloco vira o nó 0 na cena corrigida), 1 = bloco
/// com 800 triângulos de 10 cm e um triângulo perdido a 500 m. A decisão B17 aponta para o nó 1 da
/// cena lida.
fn glb_no_vazio_antes_do_bloco_com_ponto_perdido() -> Vec<u8> {
    let n = 20usize;
    let mut pos: Vec<[f32; 3]> = Vec::new();
    for j in 0..=n {
        for i in 0..=n {
            pos.push([i as f32 * 0.1, j as f32 * 0.1, 0.0]);
        }
    }
    let mut idx: Vec<u32> = Vec::new();
    let id = |i: usize, j: usize| (j * (n + 1) + i) as u32;
    for j in 0..n {
        for i in 0..n {
            idx.extend([
                id(i, j),
                id(i + 1, j),
                id(i + 1, j + 1),
                id(i, j),
                id(i + 1, j + 1),
                id(i, j + 1),
            ]);
        }
    }
    let b = pos.len() as u32;
    pos.extend([[500.0, 0.0, 0.0], [500.1, 0.0, 0.0], [500.0, 0.1, 0.0]]);
    idx.extend([b, b + 1, b + 2]);
    let mut bin = Vec::new();
    for p in &pos {
        for c in p {
            bin.extend_from_slice(&c.to_le_bytes());
        }
    }
    let pos_len = bin.len();
    for i in &idx {
        bin.extend_from_slice(&i.to_le_bytes());
    }
    let idx_len = bin.len() - pos_len;
    let json = format!(
        r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[0,1]}}],"nodes":[{{"name":"NoVazio"}},{{"name":"Bloco","mesh":0}}],"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}},"indices":1}}]}}],"buffers":[{{"byteLength":{}}}],"bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":{pos_len}}},{{"buffer":0,"byteOffset":{pos_len},"byteLength":{idx_len}}}],"accessors":[{{"bufferView":0,"componentType":5126,"count":{},"type":"VEC3","min":[0,0,0],"max":[500.1,2.0,0]}},{{"bufferView":1,"componentType":5125,"count":{},"type":"SCALAR"}}]}}"#,
        bin.len(),
        pos.len(),
        idx.len()
    );
    inspecao::sinteticos::montar_glb(&json, &bin)
}

/// R3: o B13 tira o nó vazio antes do bloco, então o índice do nó na cena lida (1) não existe mais
/// na cena corrigida (onde o bloco é o nó 0). A remoção tem de achar o nó pelo mapa da correção e
/// tirar o ponto perdido (801 -> 800), e não aplicar a decisão sem tirar nada.
#[test]
fn b17_com_no_vazio_antes_do_bloco_remove_o_ponto_do_no_certo() {
    let mut s = Sessao::nova();
    let glb = glb_no_vazio_antes_do_bloco_com_ponto_perdido();
    let mut imp = s
        .preparar_importacao(&glb, "b.glb", &SemRecursos)
        .expect("preparar");
    let pos = imp
        .decisoes()
        .iter()
        .position(|d| d.codigo == Codigo::B17)
        .expect("o ponto perdido a 500 m deve gerar a decisão B17");
    imp.responder_decisao(pos, true)
        .expect("remover pontos perdidos");
    let restantes = triangulos_visiveis(imp.cena());
    assert_eq!(
        restantes, 800,
        "o ponto perdido não foi removido (sobraram {restantes} triângulos)"
    );
    assert!(imp.precisa_guardar_original());
}
