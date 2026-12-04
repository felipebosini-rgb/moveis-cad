//! Leitura de OBJ: geometria, unidades, nós, índices e fim de linha.

mod gltf_comum;

use gltf_comum::{Doc, assert_medidas, assert_perto};
use importador::candidatas::Triangulo;
use importador::cena::{Cena, Eixo, Formato, Opcoes};
use importador::obj::{ErroObj, ler_obj};
use importador::recursos::SemRecursos;

fn ler(texto: &str) -> Result<Cena, ErroObj> {
    ler_obj(texto.as_bytes(), &SemRecursos, &Opcoes::default())
}

fn ler_ok(texto: &str) -> Cena {
    ler(texto).expect("a leitura deveria funcionar")
}

/// Vértices (`v`) e faces (`f`, quadriláteros) de uma caixa [0,c] x [0,l] x [0,e] com
/// normais para fora. `base` é a quantidade de vértices já escritos antes dela e `dx`,
/// o deslocamento em X.
fn caixa_obj(c: f64, l: f64, e: f64, dx: f64, base: usize) -> String {
    let v = [
        [0.0, 0.0, 0.0],
        [c, 0.0, 0.0],
        [c, l, 0.0],
        [0.0, l, 0.0],
        [0.0, 0.0, e],
        [c, 0.0, e],
        [c, l, e],
        [0.0, l, e],
    ];
    let mut texto = String::new();
    for p in v {
        texto += &format!("v {} {} {}\n", p[0] + dx, p[1], p[2]);
    }
    let faces = [
        [0, 3, 2, 1],
        [4, 5, 6, 7],
        [0, 1, 5, 4],
        [3, 7, 6, 2],
        [0, 4, 7, 3],
        [1, 2, 6, 5],
    ];
    for f in faces {
        texto += &format!(
            "f {} {} {} {}\n",
            base + f[0] + 1,
            base + f[1] + 1,
            base + f[2] + 1,
            base + f[3] + 1
        );
    }
    texto
}

fn area(t: &Triangulo) -> f64 {
    let [a, b, c] = t.posicoes;
    let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    let n = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt() / 2.0
}

#[test]
fn painel_em_quadrilateros_vira_candidata() {
    let cena = ler_ok(&caixa_obj(600.0, 400.0, 18.0, 0.0, 0));
    assert_eq!(cena.formato, Formato::Obj);
    assert_eq!(cena.mm_por_unidade, 1.0);
    assert!(!cena.unidade_informada);
    assert_eq!(cena.eixo_para_cima, Eixo::Y);
    assert_eq!(cena.raizes, vec![0]);
    assert_eq!(cena.nos.len(), 1);
    assert_eq!(cena.malhas[0].triangulos.len(), 12);
    let no = &cena.nos[0];
    assert_eq!(no.indice_origem, 0);
    assert_eq!(no.pai, None);
    assert_eq!(no.malha, Some(0));
    assert_eq!(no.matriz_local[0], 1.0);
    assert!(no.corpos.is_empty());
    assert_medidas(&no.candidata.unwrap(), [600.0, 400.0, 18.0], 1e-9);
}

#[test]
fn painel_em_metros_com_a_unidade_padrao_1000() {
    let texto = caixa_obj(0.6, 0.4, 0.018, 0.0, 0);
    let opcoes = Opcoes {
        mm_por_unidade_padrao: 1000.0,
        ..Opcoes::default()
    };
    let cena = ler_obj(texto.as_bytes(), &SemRecursos, &opcoes).unwrap();
    assert_eq!(cena.mm_por_unidade, 1000.0);
    assert!(!cena.unidade_informada);
    assert_medidas(&cena.nos[0].candidata.unwrap(), [600.0, 400.0, 18.0], 1e-6);
}

#[test]
fn mesma_peca_do_glb_da_as_mesmas_medidas() {
    let mut doc = Doc::novo();
    let m = doc.malha_caixa(600.0, 400.0, 18.0);
    let no = doc.no(serde_json::json!({"mesh": m}));
    doc.raizes(&[no]);
    let glb = doc.ler_ok();
    let opcoes = Opcoes {
        mm_por_unidade_padrao: 1000.0,
        ..Opcoes::default()
    };
    let obj = ler_obj(
        caixa_obj(0.6, 0.4, 0.018, 0.0, 0).as_bytes(),
        &SemRecursos,
        &opcoes,
    )
    .unwrap();
    let a = glb.nos[0].candidata.unwrap();
    let b = obj.nos[0].candidata.unwrap();
    for (x, y) in [
        (a.comprimento_mm, b.comprimento_mm),
        (a.largura_mm, b.largura_mm),
        (a.espessura_mm, b.espessura_mm),
    ] {
        assert_perto(x, y, 1e-3, "medida do OBJ contra a do .glb");
    }
    assert_eq!(obj.mm_por_unidade, glb.mm_por_unidade);
}

#[test]
fn face_em_l_concava_tem_a_area_certa() {
    // L de 2x2 sem o canto 1x1: área 3.
    let texto = "v 0 0 0\nv 2 0 0\nv 2 1 0\nv 1 1 0\nv 1 2 0\nv 0 2 0\nf 1 2 3 4 5 6\n";
    let cena = ler_ok(texto);
    let triangulos = &cena.malhas[0].triangulos;
    assert_eq!(triangulos.len(), 4);
    let soma: f64 = triangulos.iter().map(area).sum();
    assert_perto(soma, 3.0, 1e-12, "área do L");
    assert!(cena.avisos.is_empty());
}

#[test]
fn indices_negativos_sao_relativos_ao_que_ja_foi_lido() {
    let positivos = ler_ok("v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nf 1 2 3 4\n");
    let negativos = ler_ok("v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nf -4 -3 -2 -1\n");
    assert_eq!(positivos.malhas, negativos.malhas);
    // Relativos ao que já foi lido: o segundo `f` enxerga os vértices lidos depois.
    let cena = ler_ok("v 0 0 0\nv 1 0 0\nv 0 1 0\nf -3 -2 -1\nv 0 0 1\nf -1 -2 -3\n");
    let t = &cena.malhas[0].triangulos;
    assert_eq!(t[0].posicoes[0], [0.0, 0.0, 0.0]);
    assert_eq!(t[1].posicoes[0], [0.0, 0.0, 1.0]);
    assert_eq!(t[1].posicoes[2], [1.0, 0.0, 0.0]);
}

#[test]
fn formatos_de_vertice_da_face() {
    let base = "v 0 0 0\nv 1 0 0\nv 1 1 0\nvt 0 0\nvt 1 0\nvt 1 1\nvn 0 0 1\n";
    for face in [
        "f 1 2 3",
        "f 1/1 2/2 3/3",
        "f 1//1 2//1 3//1",
        "f 1/1/1 2/2/1 3/3/1",
    ] {
        let cena = ler_ok(&format!("{base}{face}\n"));
        assert_eq!(cena.malhas[0].triangulos.len(), 1, "{face}");
        assert_eq!(cena.malhas[0].triangulos[0].posicoes[1], [1.0, 0.0, 0.0]);
        // Sem material, `uvs` fica ausente.
        assert!(cena.malhas[0].triangulos[0].uvs.is_none(), "{face}");
    }
}

#[test]
fn fim_de_linha_lf_crlf_cr_e_continuacao() {
    let lf = "v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nf 1 2 3 4\n";
    let esperado = ler_ok(lf);
    assert_eq!(esperado.malhas[0].triangulos.len(), 2);
    assert_eq!(ler_ok(&lf.replace('\n', "\r\n")).malhas, esperado.malhas);
    assert_eq!(ler_ok(&lf.replace('\n', "\r")).malhas, esperado.malhas);
    // Continuação com `\` no fim da linha (inclusive com CRLF).
    let continuado = "v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nf 1 2 \\\n3 4\n";
    assert_eq!(ler_ok(continuado).malhas, esperado.malhas);
    let continuado_crlf = continuado.replace('\n', "\r\n");
    assert_eq!(ler_ok(&continuado_crlf).malhas, esperado.malhas);
    // Sem fim de linha no último comando.
    assert_eq!(ler_ok(lf.trim_end()).malhas, esperado.malhas);
}

#[test]
fn comentarios_brancos_bom_e_diretivas_ignoradas() {
    let texto = "\u{feff}# Exportado do SketchUp\n\nmtllib\n s off\nv 0 0 0 # origem\nv 1 0 0\n\
                 vn 0 0 1\nv 1 1 0\nl 1 2\np 1\nf 1 2 3 # triângulo\nxyz qualquer coisa\n";
    let cena = ler_ok(texto);
    assert_eq!(cena.malhas[0].triangulos.len(), 1);
    assert_eq!(cena.gerador.as_deref(), Some("Exportado do SketchUp"));
}

#[test]
fn sem_comentario_o_gerador_e_nenhum() {
    let cena = ler_ok("v 0 0 0\nv 1 0 0\nv 1 1 0\n# Blender\nf 1 2 3\n");
    assert_eq!(cena.gerador, None);
}

#[test]
fn vertice_com_w_e_cor_le_so_a_posicao() {
    let cena = ler_ok("v 1 2 3 1\nv 4 5 6 0.5 0.5 0.5\nv 7 8 9 1 1 1\nf 1 2 3\n");
    let p = cena.malhas[0].triangulos[0].posicoes;
    assert_eq!(p, [[1.0, 2.0, 3.0], [4.0, 5.0, 6.0], [7.0, 8.0, 9.0]]);
}

#[test]
fn expoente_nos_numeros() {
    let cena = ler_ok("v 1e2 -2.5E1 +3\nv 0 0 0\nv 1 0 0\nf 1 2 3\n");
    assert_eq!(
        cena.malhas[0].triangulos[0].posicoes[0],
        [100.0, -25.0, 3.0]
    );
}

#[test]
fn dois_objetos_dao_dois_nos() {
    let mut texto = String::from("o Lateral\n");
    texto += &caixa_obj(18.0, 400.0, 700.0, 0.0, 0);
    texto += "o Tampo\n";
    texto += &caixa_obj(600.0, 400.0, 18.0, 100.0, 8);
    let cena = ler_ok(&texto);
    assert_eq!(cena.nos.len(), 2);
    assert_eq!(cena.raizes, vec![0, 1]);
    assert_eq!(cena.nos[0].nome.as_deref(), Some("Lateral"));
    assert_eq!(cena.nos[1].nome.as_deref(), Some("Tampo"));
    assert_eq!(cena.nos[1].indice_origem, 1);
    assert_eq!(cena.nos[1].malha, Some(1));
    assert_eq!(cena.malhas[1].nome.as_deref(), Some("Tampo"));
    assert_medidas(&cena.nos[0].candidata.unwrap(), [700.0, 400.0, 18.0], 1e-9);
    assert_medidas(&cena.nos[1].candidata.unwrap(), [600.0, 400.0, 18.0], 1e-9);
}

#[test]
fn nomes_dos_nos_por_objeto_e_grupo() {
    let tri = "v 0 0 0\nv 1 0 0\nv 1 1 0\n";
    let texto = format!(
        "{tri}f 1 2 3\n\
         o Obj\nf 1 2 3\n\
         g Grupo\nf 1 2 3\n\
         g\nf 1 2 3\n\
         o Outro\ng A B\nf 1 2 3\n\
         g Solto\nf 1 2 3\n"
    );
    let cena = ler_ok(&texto);
    let nomes: Vec<Option<&str>> = cena.nos.iter().map(|n| n.nome.as_deref()).collect();
    assert_eq!(
        nomes,
        vec![
            None,
            Some("Obj"),
            Some("Obj/Grupo"),
            Some("Obj"),
            Some("Outro/A B"),
            Some("Outro/Solto"),
        ]
    );
    // Só `g`: o nome do grupo.
    let cena = ler_ok(&format!("{tri}g Parede\nf 1 2 3\n"));
    assert_eq!(cena.nos[0].nome.as_deref(), Some("Parede"));
}

#[test]
fn no_sem_faces_nao_e_criado() {
    let texto = "o Vazio\nv 0 0 0\nv 1 0 0\nv 1 1 0\ng Tambem\no Cheio\nf 1 2 3\no Fim\n";
    let cena = ler_ok(texto);
    assert_eq!(cena.nos.len(), 1);
    assert_eq!(cena.nos[0].nome.as_deref(), Some("Cheio"));
    assert_eq!(cena.nos[0].indice_origem, 0);
}

#[test]
fn um_objeto_com_dois_paineis_traz_os_corpos() {
    let mut texto = String::from("o Armario\n");
    texto += &caixa_obj(18.0, 400.0, 700.0, 0.0, 0);
    texto += &caixa_obj(18.0, 400.0, 700.0, 600.0, 8);
    let cena = ler_ok(&texto);
    assert_eq!(cena.nos.len(), 1);
    let no = &cena.nos[0];
    assert_eq!(no.corpos.len(), 2);
    for corpo in &no.corpos {
        assert_eq!(corpo.triangulos.len(), 12);
        assert_medidas(&corpo.candidata.unwrap(), [700.0, 400.0, 18.0], 1e-9);
    }
    assert!(no.candidata.is_none());
}

#[test]
fn faces_invalidas_sao_puladas_com_aviso_agregado() {
    // Quadrilátero de quatro pontos iguais (degenerado) e gravata-borboleta (se cruza).
    let texto = "v 0 0 0\nv 1 1 0\nv 1 0 0\nv 0 1 0\nv 5 5 5\n\
                 f 5 5 5 5\nf 1 2 3 4\nf 1 3 4\n";
    let cena = ler_ok(texto);
    assert_eq!(cena.malhas[0].triangulos.len(), 1);
    assert_eq!(cena.avisos.len(), 1);
    assert!(
        cena.avisos[0].starts_with("2 faces inválidas"),
        "{:?}",
        cena.avisos
    );
}

#[test]
fn arquivo_sem_faces_da_cena_vazia_com_aviso() {
    let cena = ler_ok("v 0 0 0\nv 1 0 0\n");
    assert!(cena.nos.is_empty());
    assert!(cena.malhas.is_empty());
    assert_eq!(cena.avisos.len(), 1);
    assert!(cena.avisos[0].contains("nenhuma face"), "{:?}", cena.avisos);
    assert!(ler_ok("").nos.is_empty());
}
