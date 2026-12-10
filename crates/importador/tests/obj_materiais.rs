//! Leitura de OBJ: materiais (`mtllib`, `usemtl`, MTL), texturas e UVs.

use importador::cena::{Cena, Opcoes};
use importador::obj::{ErroObj, ler_obj};
use importador::recursos::{ErroRecurso, RecursosEmMemoria, SemRecursos};

/// Painel 600 x 400 x 18 em quadriláteros com `vt` (um por canto: vértice `i` usa o
/// `vt` `i % 4 + 1`, de modo que U cresce ao longo de X nas faces grandes), usando o
/// material `material` e carregando o MTL `mtl`.
fn painel(mtl: &str, material: &str) -> String {
    let v = [
        [0, 0, 0],
        [600, 0, 0],
        [600, 400, 0],
        [0, 400, 0],
        [0, 0, 18],
        [600, 0, 18],
        [600, 400, 18],
        [0, 400, 18],
    ];
    let mut texto = format!("mtllib {mtl}\n");
    for p in v {
        texto += &format!("v {} {} {}\n", p[0], p[1], p[2]);
    }
    texto += "vt 0 0\nvt 1 0\nvt 1 1\nvt 0 1\n";
    texto += &format!("usemtl {material}\n");
    let faces = [
        [0, 3, 2, 1],
        [4, 5, 6, 7],
        [0, 1, 5, 4],
        [3, 7, 6, 2],
        [0, 4, 7, 3],
        [1, 2, 6, 5],
    ];
    for f in faces {
        let vertices: Vec<String> = f
            .iter()
            .map(|&i| format!("{}/{}", i + 1, i % 4 + 1))
            .collect();
        texto += &format!("f {}\n", vertices.join(" "));
    }
    texto
}

/// Uma imagem de teste (assinatura de JPEG): o importador não decodifica, só confere o formato.
const IMAGEM: &[u8] = b"\xFF\xD8\xFF\xE0imagem de teste";

/// Os arquivos de textura que os `.mtl` destes testes citam, na pasta do modelo.
fn recursos_com_imagens(mtl: &str) -> RecursosEmMemoria {
    RecursosEmMemoria::novo()
        .com("m.mtl", mtl)
        .com("madeira.jpg", IMAGEM)
        .com("a.jpg", IMAGEM)
        .com("pasta/madeira clara.jpg", IMAGEM)
}

fn ler_com_mtl(obj: &str, mtl: &str) -> Cena {
    let recursos = recursos_com_imagens(mtl);
    ler_obj(obj.as_bytes(), &recursos, &Opcoes::default()).expect("leitura")
}

const MTL_MADEIRA: &str = "newmtl Madeira\nKd 0.5 0.25 0.125\nmap_Kd madeira.jpg\n";

#[test]
fn material_com_textura_traz_uvs_e_veio() {
    let cena = ler_com_mtl(&painel("m.mtl", "Madeira"), MTL_MADEIRA);
    assert!(cena.avisos.is_empty(), "{:?}", cena.avisos);
    assert_eq!(cena.materiais.len(), 1);
    let material = &cena.materiais[0];
    assert_eq!(material.nome.as_deref(), Some("Madeira"));
    assert_eq!(material.cor_base, [0.5, 0.25, 0.125, 1.0]);
    assert_eq!(material.textura_cor_base, Some(0));
    assert_eq!(cena.texturas.len(), 1);
    assert_eq!(cena.texturas[0].arquivo.as_deref(), Some("madeira.jpg"));
    let triangulos = &cena.malhas[0].triangulos;
    assert!(
        triangulos
            .iter()
            .all(|t| t.material == Some(0) && t.uvs.is_some())
    );
    let candidata = cena.nos[0].candidata.unwrap();
    assert_eq!(candidata.material, Some(0));
    let veio = candidata.veio.expect("com textura confiável o veio vem");
    assert!((veio.direcao[0].abs() - 1.0).abs() < 1e-9, "{veio:?}");
}

#[test]
fn sem_o_mtl_ha_aviso_e_o_material_fica_so_com_o_nome() {
    let cena = ler_obj(
        painel("falta.mtl", "Madeira").as_bytes(),
        &SemRecursos,
        &Opcoes::default(),
    )
    .unwrap();
    assert_eq!(cena.avisos.len(), 1);
    assert_eq!(
        cena.avisos[0],
        "O arquivo de materiais \"falta.mtl\" não foi encontrado; os materiais ficaram só com o nome."
    );
    assert_eq!(cena.materiais.len(), 1);
    assert_eq!(cena.materiais[0].nome.as_deref(), Some("Madeira"));
    assert_eq!(cena.materiais[0].cor_base, [1.0, 1.0, 1.0, 1.0]);
    assert_eq!(cena.materiais[0].textura_cor_base, None);
    assert!(cena.texturas.is_empty());
    assert!(cena.malhas[0].triangulos.iter().all(|t| t.uvs.is_none()));
    assert!(cena.nos[0].candidata.unwrap().veio.is_none());
}

#[test]
fn mtl_sem_o_material_pedido_deixa_so_o_nome() {
    let cena = ler_com_mtl(&painel("m.mtl", "Outro"), MTL_MADEIRA);
    assert_eq!(cena.materiais.len(), 1);
    assert_eq!(cena.materiais[0].nome.as_deref(), Some("Outro"));
    assert_eq!(cena.materiais[0].textura_cor_base, None);
}

#[test]
fn mtl_em_subpasta_e_procurado_so_pelo_nome_do_arquivo() {
    let recursos = recursos_com_imagens(MTL_MADEIRA);
    for caminho in ["materiais/m.mtl", "..\\materiais\\m.mtl", "../m.mtl"] {
        let cena = ler_obj(
            painel(caminho, "Madeira").as_bytes(),
            &recursos,
            &Opcoes::default(),
        )
        .unwrap();
        assert!(cena.avisos.is_empty(), "{caminho}: {:?}", cena.avisos);
        assert_eq!(cena.materiais[0].textura_cor_base, Some(0), "{caminho}");
    }
}

#[test]
fn mtllib_com_varios_nomes_e_com_nome_com_espaco() {
    let recursos = RecursosEmMemoria::novo()
        .com("a.mtl", "newmtl A\nKd 1 0 0\n")
        .com("meu material.mtl", "newmtl B\nKd 0 1 0\n");
    let texto = "mtllib a.mtl nao_existe.mtl\nmtllib meu material.mtl\n\
                 v 0 0 0\nv 1 0 0\nv 1 1 0\nusemtl A\nf 1 2 3\nusemtl B\nf 1 2 3\n";
    let cena = ler_obj(texto.as_bytes(), &recursos, &Opcoes::default()).unwrap();
    assert_eq!(cena.materiais[0].cor_base, [1.0, 0.0, 0.0, 1.0]);
    assert_eq!(cena.materiais[1].cor_base, [0.0, 1.0, 0.0, 1.0]);
    // Só o "nao_existe.mtl" não foi achado.
    assert_eq!(cena.avisos.len(), 1);
    assert!(
        cena.avisos[0].contains("nao_existe.mtl"),
        "{:?}",
        cena.avisos
    );
}

#[test]
fn usemtl_da_material_por_triangulo_e_cria_o_material_na_primeira_vez() {
    let texto = "v 0 0 0\nv 1 0 0\nv 1 1 0\nf 1 2 3\nusemtl B\nf 1 2 3\nusemtl A\nf 1 2 3\n\
                 usemtl B\nf 1 2 3\nusemtl\nf 1 2 3\n";
    let cena = ler_obj(texto.as_bytes(), &SemRecursos, &Opcoes::default()).unwrap();
    let nomes: Vec<_> = cena.materiais.iter().map(|m| m.nome.as_deref()).collect();
    assert_eq!(nomes, vec![Some("B"), Some("A")]);
    let usados: Vec<_> = cena.malhas[0]
        .triangulos
        .iter()
        .map(|t| t.material)
        .collect();
    assert_eq!(usados, vec![None, Some(0), Some(1), Some(0), None]);
}

#[test]
fn o_material_vale_para_o_no_seguinte_ate_ser_trocado() {
    let texto = "v 0 0 0\nv 1 0 0\nv 1 1 0\nusemtl A\no X\nf 1 2 3\no Y\nf 1 2 3\n";
    let cena = ler_obj(texto.as_bytes(), &SemRecursos, &Opcoes::default()).unwrap();
    assert_eq!(cena.nos.len(), 2);
    assert!(
        cena.malhas
            .iter()
            .all(|m| m.triangulos[0].material == Some(0))
    );
}

#[test]
fn alfa_por_d_e_por_tr() {
    let mtl = "newmtl A\nKd 1 1 1\nd 0.25\nnewmtl B\nTr 0.25\nnewmtl C\nd -halo 0.5\n\
               newmtl D\nd 0.9\nTr 0.5\n";
    let texto = "mtllib m.mtl\nv 0 0 0\nv 1 0 0\nv 1 1 0\nusemtl A\nf 1 2 3\nusemtl B\nf 1 2 3\n\
                 usemtl C\nf 1 2 3\nusemtl D\nf 1 2 3\n";
    let cena = ler_com_mtl(texto, mtl);
    let alfas: Vec<f64> = cena.materiais.iter().map(|m| m.cor_base[3]).collect();
    assert_eq!(alfas, vec![0.25, 0.75, 0.5, 0.5]);
}

#[test]
fn opcoes_do_map_kd_sao_puladas_e_o_nome_pode_ter_espacos() {
    let mtl = "newmtl M\nmap_Kd -blendu on -clamp on -mm 0 1 -o 0.1 0.2 -s 1 1 1 -t 0 0 \
               -texres 256 -bm 1 -boost 2 -imfchan r -type sphere pasta/madeira clara.jpg\n";
    let cena = ler_com_mtl(&painel("m.mtl", "M"), mtl);
    assert!(cena.avisos.is_empty(), "{:?}", cena.avisos);
    assert_eq!(
        cena.texturas[0].arquivo.as_deref(),
        Some("pasta/madeira clara.jpg")
    );
    assert!(cena.malhas[0].triangulos.iter().all(|t| t.uvs.is_some()));
}

#[test]
fn escala_de_textura_que_distorce_o_u_tira_as_uvs() {
    for escala in ["-s 2 1", "-s 2", "-s -1 -1", "-s 1 -1", "-s 0 0", "-s abc"] {
        let mtl = format!("newmtl M\nmap_Kd {escala} madeira.jpg\n");
        let cena = ler_com_mtl(&painel("m.mtl", "M"), &mtl);
        assert_eq!(cena.materiais[0].textura_cor_base, Some(0), "{escala}");
        assert_eq!(
            cena.texturas[0].arquivo.as_deref(),
            Some("madeira.jpg"),
            "{escala}"
        );
        assert!(
            cena.malhas[0].triangulos.iter().all(|t| t.uvs.is_none()),
            "{escala}"
        );
        assert!(cena.nos[0].candidata.unwrap().veio.is_none(), "{escala}");
    }
    // Escala igual nos dois eixos mantém a direção de U.
    let mtl = "newmtl M\nmap_Kd -s 2 2 2 madeira.jpg\n";
    let cena = ler_com_mtl(&painel("m.mtl", "M"), mtl);
    assert!(cena.malhas[0].triangulos.iter().all(|t| t.uvs.is_some()));
}

#[test]
fn so_o_material_de_escala_ruim_perde_as_uvs() {
    let mtl = "newmtl Bom\nmap_Kd a.jpg\nnewmtl Ruim\nmap_Kd -s 3 1 a.jpg\n";
    let texto = "mtllib m.mtl\nv 0 0 0\nv 1 0 0\nv 1 1 0\nvt 0 0\nvt 1 0\nvt 1 1\n\
                 usemtl Bom\nf 1/1 2/2 3/3\nusemtl Ruim\nf 1/1 2/2 3/3\n";
    let cena = ler_com_mtl(texto, mtl);
    // As duas usam o mesmo arquivo: uma textura só.
    assert_eq!(cena.texturas.len(), 1);
    // O OBJ põe a origem da textura embaixo; a cena a quer em cima (`v` vira `1 - v`).
    let t = &cena.malhas[0].triangulos;
    assert_eq!(t[0].uvs, Some([[0.0, 1.0], [1.0, 1.0], [1.0, 0.0]]));
    assert_eq!(t[1].uvs, None);
}

#[test]
fn triangulo_com_vertice_sem_vt_fica_sem_uvs() {
    let mtl = "newmtl M\nmap_Kd a.jpg\n";
    let texto = "mtllib m.mtl\nv 0 0 0\nv 1 0 0\nv 1 1 0\nvt 0 0\nvt 1 0\nusemtl M\n\
                 f 1/1 2/2 3\nf 1/1 2/2 3/1\n";
    let cena = ler_com_mtl(texto, mtl);
    let t = &cena.malhas[0].triangulos;
    assert_eq!(t[0].uvs, None);
    assert!(t[1].uvs.is_some());
}

#[test]
fn material_sem_textura_nao_leva_uvs() {
    let mtl = "newmtl M\nKd 0.1 0.2 0.3\n";
    let cena = ler_com_mtl(&painel("m.mtl", "M"), mtl);
    assert!(cena.malhas[0].triangulos.iter().all(|t| t.uvs.is_none()));
    assert!(cena.texturas.is_empty());
}

#[test]
fn mtl_com_linhas_mal_formadas_segue_com_aviso() {
    let mtl = "newmtl M\nKd abc\nKd 0.5 0.5\nKd 0.2 0.4 0.6\nmap_Kd\nd xyz\n";
    let cena = ler_com_mtl(&painel("m.mtl", "M"), mtl);
    assert_eq!(cena.materiais[0].cor_base, [0.2, 0.4, 0.6, 1.0]);
    assert_eq!(cena.texturas.len(), 0);
    assert_eq!(cena.avisos.len(), 1);
    assert!(cena.avisos[0].contains("m.mtl"), "{:?}", cena.avisos);
}

#[test]
fn mtl_maior_que_o_orcamento_e_erro() {
    let recursos = RecursosEmMemoria::novo().com("m.mtl", vec![b' '; 500]);
    let obj = painel("m.mtl", "M");
    let mut opcoes = Opcoes::default();
    opcoes.limites.tamanho_max_bytes = obj.len() + 100;
    let erro = ler_obj(obj.as_bytes(), &recursos, &opcoes).unwrap_err();
    assert!(
        matches!(
            erro,
            ErroObj::Recurso { ref nome, erro: ErroRecurso::GrandeDemais { .. } } if nome == "m.mtl"
        ),
        "{erro:?}"
    );
}

#[test]
fn o_mesmo_mtllib_repetido_so_e_lido_uma_vez() {
    let recursos = RecursosEmMemoria::novo().com("m.mtl", "newmtl M\nKd 1 0 0\n");
    let mut texto = String::new();
    for _ in 0..50 {
        texto += "mtllib m.mtl\nmtllib falta.mtl\n";
    }
    texto += "v 0 0 0\nv 1 0 0\nv 1 1 0\nusemtl M\nf 1 2 3\n";
    let cena = ler_obj(texto.as_bytes(), &recursos, &Opcoes::default()).unwrap();
    assert_eq!(cena.avisos.len(), 1, "{:?}", cena.avisos);
    assert_eq!(cena.materiais[0].cor_base, [1.0, 0.0, 0.0, 1.0]);
}

#[test]
fn textura_do_mtl_vira_bytes_e_materiais_com_o_mesmo_arquivo_dividem_a_imagem() {
    let mtl = "newmtl A\nmap_Kd madeira.jpg\nnewmtl B\nmap_Kd madeira.jpg\n";
    let texto = "mtllib m.mtl\nv 0 0 0\nv 1 0 0\nv 1 1 0\nvt 0 0\nvt 1 0\nvt 1 1\n\
                 usemtl A\nf 1/1 2/2 3/3\nusemtl B\nf 1/1 2/2 3/3\n";
    let cena = ler_com_mtl(texto, mtl);
    // Um arquivo, uma textura, uma imagem (o mesmo `Arc`).
    assert_eq!(cena.texturas.len(), 1);
    assert_eq!(cena.texturas[0].bytes.as_deref(), Some(IMAGEM));
    assert!(cena.avisos.is_empty(), "{:?}", cena.avisos);
}

#[test]
fn textura_que_falta_fica_so_com_a_cor_e_avisa() {
    let mtl = "newmtl Madeira\nKd 0.5 0.25 0.125\nmap_Kd nao-existe.jpg\n";
    let recursos = RecursosEmMemoria::novo().com("m.mtl", mtl);
    let cena = ler_obj(
        painel("m.mtl", "Madeira").as_bytes(),
        &recursos,
        &Opcoes::default(),
    )
    .unwrap();
    assert_eq!(cena.texturas.len(), 1);
    assert!(cena.texturas[0].bytes.is_none());
    assert_eq!(cena.materiais[0].textura_cor_base, Some(0));
    assert!(cena.avisos.iter().any(|a| a.contains("nao-existe.jpg")));
}
