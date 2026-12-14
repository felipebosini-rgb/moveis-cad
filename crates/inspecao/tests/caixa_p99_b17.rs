//! R9: a caixa P99 que o B17 usa (`caixa_p99_da_cena`) segue a regra do exame: vértices únicos por
//! nó, e um triângulo com vértice não finito sai inteiro. Com o mesmo corpo em dois nós e um
//! triângulo solto a 100 m, a regra do exame acha a caixa do corpo (1 m). Se a caixa deduplicasse
//! a cena inteira, o solto (que aparece uma vez só) entraria no P99 e puxaria a caixa para 100 m.

use importador::recursos::SemRecursos;
use importador::{Formato, Opcoes, ler_bytes};
use inspecao::sinteticos::montar_glb;

/// GLB com 3 nós: 0 e 1 usam a mesma malha (um quadrado de 1 m, 121 vértices); 2 é um triângulo
/// solto a 100 m do corpo.
fn glb_corpo_repetido_e_triangulo_solto() -> Vec<u8> {
    let n = 10usize;
    let mut corpo: Vec<[f32; 3]> = Vec::new();
    for j in 0..=n {
        for i in 0..=n {
            corpo.push([i as f32 * 0.1, j as f32 * 0.1, 0.0]);
        }
    }
    let id = |i: usize, j: usize| (j * (n + 1) + i) as u32;
    let mut idx_corpo: Vec<u32> = Vec::new();
    for j in 0..n {
        for i in 0..n {
            idx_corpo.extend([
                id(i, j),
                id(i + 1, j),
                id(i + 1, j + 1),
                id(i, j),
                id(i + 1, j + 1),
                id(i, j + 1),
            ]);
        }
    }
    let solto: [[f32; 3]; 3] = [[100.0, 0.0, 0.0], [100.1, 0.0, 0.0], [100.0, 0.1, 0.0]];
    let mut bin = Vec::new();
    for p in &corpo {
        for c in p {
            bin.extend_from_slice(&c.to_le_bytes());
        }
    }
    let corpo_pos_len = bin.len();
    for i in &idx_corpo {
        bin.extend_from_slice(&i.to_le_bytes());
    }
    let corpo_idx_len = bin.len() - corpo_pos_len;
    let solto_ini = bin.len();
    for p in &solto {
        for c in p {
            bin.extend_from_slice(&c.to_le_bytes());
        }
    }
    let solto_pos_len = bin.len() - solto_ini;
    let solto_idx_ini = bin.len();
    for i in [0u32, 1, 2] {
        bin.extend_from_slice(&i.to_le_bytes());
    }
    let solto_idx_len = bin.len() - solto_idx_ini;
    let json = format!(
        r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[0,1,2]}}],"nodes":[{{"name":"CorpoA","mesh":0}},{{"name":"CorpoB","mesh":0}},{{"name":"Solto","mesh":1}}],"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}},"indices":1}}]}},{{"primitives":[{{"attributes":{{"POSITION":2}},"indices":3}}]}}],"buffers":[{{"byteLength":{}}}],"bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":{corpo_pos_len}}},{{"buffer":0,"byteOffset":{corpo_pos_len},"byteLength":{corpo_idx_len}}},{{"buffer":0,"byteOffset":{solto_ini},"byteLength":{solto_pos_len}}},{{"buffer":0,"byteOffset":{solto_idx_ini},"byteLength":{solto_idx_len}}}],"accessors":[{{"bufferView":0,"componentType":5126,"count":{},"type":"VEC3","min":[0,0,0],"max":[1,1,0]}},{{"bufferView":1,"componentType":5125,"count":{},"type":"SCALAR"}},{{"bufferView":2,"componentType":5126,"count":3,"type":"VEC3","min":[100,0,0],"max":[100.1,0.1,0]}},{{"bufferView":3,"componentType":5125,"count":3,"type":"SCALAR"}}]}}"#,
        bin.len(),
        corpo.len(),
        idx_corpo.len()
    );
    montar_glb(&json, &bin)
}

/// R9: a caixa P99 da cena tem de ser a do corpo (lado de 1 m = 1 000 mm), não a que pega o
/// triângulo solto a 100 m.
#[test]
fn caixa_p99_da_cena_segue_a_regra_do_exame() {
    let glb = glb_corpo_repetido_e_triangulo_solto();
    let cena = ler_bytes(Formato::Glb, &glb, &SemRecursos, &Opcoes::default()).expect("ler GLB");
    let caixa = inspecao::caixa_p99_da_cena(&cena).expect("caixa P99");
    let lado = (caixa[3] - caixa[0])
        .max(caixa[4] - caixa[1])
        .max(caixa[5] - caixa[2]);
    assert!(
        lado < 10_000.0,
        "a caixa P99 pegou o triângulo solto a 100 m (lado de {lado} mm); o exame acha só o corpo"
    );
}

/// A mesma regra, do lado do exame: o triângulo solto sai como B17 (perdido longe do corpo).
#[test]
fn exame_acha_o_solto_como_b17_com_a_caixa_do_corpo() {
    let glb = glb_corpo_repetido_e_triangulo_solto();
    let cena = ler_bytes(Formato::Glb, &glb, &SemRecursos, &Opcoes::default()).expect("ler GLB");
    let laudo = inspecao::inspecionar(&cena, &inspecao::RegrasDeInspecao::padrao());
    assert!(
        laudo
            .achados
            .iter()
            .any(|a| a.codigo == inspecao::Codigo::B17),
        "o exame deveria achar o triângulo solto como B17"
    );
}
