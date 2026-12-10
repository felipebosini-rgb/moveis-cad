//! Robustez da leitura de FBX: variações determinísticas (bytes trocados e arquivo
//! truncado) dos arquivos montados nos outros testes. Cada variação tem que devolver
//! `Ok` ou `Err`, sem derrubar o processo e sem pânico na biblioteca (que aparece como
//! `FalhaInterna`).

mod fbx_comum;
use fbx_comum::*;

use importador::cena::Limites;

const VARIACOES_POR_ARQUIVO: usize = 2000;

/// Limites apertados: uma variação com contagem absurda para logo, sem ficar lenta.
fn opcoes_de_robustez() -> Opcoes {
    let mut limites = Limites::default();
    limites.tamanho_max_bytes = 1 << 20;
    limites.max_nos = 1000;
    limites.max_triangulos_lidos = 100_000;
    limites.max_triangulos_medidos = 1_000_000;
    Opcoes {
        limites,
        ..Opcoes::default()
    }
}

/// Uma variação do arquivo: ou troca de bytes, ou trunca, ou os dois.
fn variacao(base: &[u8], g: &mut Gerador) -> Vec<u8> {
    let mut v = base.to_vec();
    match g.ate(3) {
        0 => {
            let corte = g.ate(v.len() + 1);
            v.truncate(corte);
        }
        1 => {
            for _ in 0..(1 + g.ate(8)) {
                let i = g.ate(v.len());
                v[i] = g.proximo() as u8;
            }
        }
        _ => {
            for _ in 0..(1 + g.ate(4)) {
                let i = g.ate(v.len());
                v[i] ^= 1 << g.ate(8);
            }
            let corte = g.ate(v.len() + 1);
            v.truncate(corte);
        }
    }
    v
}

fn rodar(nome: &str, base: &[u8], semente: u64) -> (usize, usize) {
    let opcoes = opcoes_de_robustez();
    let mut g = Gerador::com_semente(semente);
    let (mut ok, mut erro) = (0usize, 0usize);
    for n in 0..VARIACOES_POR_ARQUIVO {
        let bytes = variacao(base, &mut g);
        match ler_com(&bytes, &opcoes) {
            Ok(cena) => {
                // Uma cena que saiu é coerente: as malhas e os índices de nó batem.
                for no in &cena.nos {
                    if let Some(m) = no.malha {
                        assert!(
                            m < cena.malhas.len(),
                            "{nome} #{n}: malha fora do intervalo"
                        );
                    }
                }
                ok += 1;
            }
            Err(ErroFbx::FalhaInterna) => {
                panic!("{nome} #{n}: pânico dentro da biblioteca (FalhaInterna)")
            }
            Err(_) => erro += 1,
        }
    }
    eprintln!("{nome}: {VARIACOES_POR_ARQUIVO} variações, {ok} Ok, {erro} Err");
    (ok, erro)
}

#[test]
fn variacoes_do_fbx_ascii_nunca_derrubam_a_leitura() {
    let base = caixa_ascii(200.0, 100.0, 50.0, Some(1.0));
    let (ok, erro) = rodar("ascii", &base, 0x00FB_0001);
    assert_eq!(ok + erro, VARIACOES_POR_ARQUIVO);
    assert!(erro > 0, "as variações deveriam quebrar algumas leituras");
}

#[test]
fn variacoes_do_fbx_binario_nunca_derrubam_a_leitura() {
    let base = caixa_binaria(200.0, 100.0, 50.0, 1.0);
    let (ok, erro) = rodar("binario", &base, 0x00FB_0002);
    assert_eq!(ok + erro, VARIACOES_POR_ARQUIVO);
    assert!(erro > 0, "as variações deveriam quebrar algumas leituras");
}

#[test]
fn variacoes_de_um_fbx_com_material_uv_e_hierarquia_nunca_derrubam_a_leitura() {
    let (vertices, faces) = caixa(100.0, 100.0, 100.0);
    let uvs: Vec<[f64; 2]> = faces
        .iter()
        .flat_map(|f| f.iter().map(|&c| [(c as f64) / 8.0, 0.5]))
        .collect();
    let mut arquivo = Arquivo::novo();
    arquivo.objetos.push(geometria(
        100,
        "Caixa",
        &vertices,
        &faces,
        Some(&[0, 0, 0, 0, 0, 0]),
        Some(&uvs),
    ));
    arquivo.objetos.push(modelo(
        200,
        "Pai",
        [10.0, 5.0, 0.0],
        [0.0, 0.0, 30.0],
        [1.0; 3],
    ));
    arquivo
        .objetos
        .push(modelo(201, "Filho", [0.0; 3], [0.0; 3], [2.0, 1.0, 1.0]));
    arquivo
        .objetos
        .push(material(300, "Madeira", [0.8, 0.2, 0.1]));
    arquivo.objetos.push(textura(400, "Madeira", "madeira.png"));
    arquivo.conexoes.push(ligar(100, 201));
    arquivo.conexoes.push(ligar(201, 200));
    arquivo.conexoes.push(ligar(200, 0));
    arquivo.conexoes.push(ligar(300, 201));
    arquivo
        .conexoes
        .push(ligar_textura(400, 300, "DiffuseColor"));
    let base = arquivo.bytes();
    let (ok, erro) = rodar("ascii-material-uv", &base, 0x00FB_0003);
    assert_eq!(ok + erro, VARIACOES_POR_ARQUIVO);
}
