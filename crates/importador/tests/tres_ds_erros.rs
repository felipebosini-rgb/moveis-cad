//! Erros da leitura de 3DS: estrutura de blocos inválida, contagens maiores que o bloco,
//! índices fora do intervalo, materiais inexistentes e valores não finitos.

mod tres_ds_comum;
use tres_ds_comum::*;

use importador::cena::ErroCena;

fn erro(bytes: &[u8]) -> Erro3ds {
    ler(bytes).expect_err("deveria dar erro")
}

fn eh_bloco_invalido(e: &Erro3ds, id_esperado: u16) -> bool {
    matches!(e, Erro3ds::BlocoInvalido { id, .. } if *id == id_esperado)
}

/// Arquivo com um painel, para servir de base às alterações.
fn base() -> Vec<u8> {
    arquivo(&[painel("P", [0.0; 3], 600.0, 400.0, 18.0)], &[])
}

/// Arquivo com um objeto cuja malha tem os blocos dados.
fn com_malha(filhos: &[Vec<u8>]) -> Vec<u8> {
    arquivo(&[objeto("P", &[malha(filhos)])], &[])
}

/// Troca o tamanho declarado (u32) do bloco que começa em `posicao`.
fn com_tamanho(mut bytes: Vec<u8>, posicao: usize, tamanho: u32) -> Vec<u8> {
    bytes[posicao + 2..posicao + 6].copy_from_slice(&tamanho.to_le_bytes());
    bytes
}

/// Posição do primeiro bloco `id` dentro de `bytes` (procura pelo id e confere que o
/// tamanho cabe), só para os testes.
fn posicao_do_bloco(bytes: &[u8], id: u16) -> usize {
    let alvo = id.to_le_bytes();
    (6..bytes.len() - 6)
        .find(|&i| bytes[i..i + 2] == alvo)
        .unwrap_or_else(|| panic!("bloco {id:#06X} não encontrado"))
}

#[test]
fn arquivo_menor_que_o_cabecalho() {
    for tamanho in 0..6 {
        let erro = erro(&base()[..tamanho]);
        assert!(matches!(erro, Erro3ds::CabecalhoInvalido(_)), "{erro:?}");
    }
}

#[test]
fn arquivo_que_nao_comeca_com_4d4d() {
    let mut bytes = base();
    bytes[0] = 0x00;
    assert!(matches!(erro(&bytes), Erro3ds::CabecalhoInvalido(_)));
    assert!(matches!(
        erro(b"glTF\x02\0\0\0\x0c\0\0\0"),
        Erro3ds::CabecalhoInvalido(_)
    ));
}

#[test]
fn bloco_principal_com_tamanho_menor_que_6() {
    for tamanho in [0u32, 1, 5] {
        let erro = erro(&com_tamanho(base(), 0, tamanho));
        assert!(eh_bloco_invalido(&erro, PRINCIPAL), "{tamanho}: {erro:?}");
    }
}

#[test]
fn bloco_principal_maior_que_o_arquivo() {
    let bytes = base();
    let declarado = bytes.len() as u32 + 1;
    let erro = erro(&com_tamanho(bytes, 0, declarado));
    assert!(eh_bloco_invalido(&erro, PRINCIPAL), "{erro:?}");
}

#[test]
fn bloco_filho_com_tamanho_zero() {
    let bytes = base();
    let p = posicao_do_bloco(&bytes, EDITOR);
    let erro = erro(&com_tamanho(bytes, p, 0));
    assert!(eh_bloco_invalido(&erro, EDITOR), "{erro:?}");
}

#[test]
fn bloco_filho_com_tamanho_menor_que_o_cabecalho() {
    let bytes = base();
    let p = posicao_do_bloco(&bytes, OBJETO);
    for tamanho in [1u32, 5] {
        let erro = erro(&com_tamanho(bytes.clone(), p, tamanho));
        assert!(eh_bloco_invalido(&erro, OBJETO), "{tamanho}: {erro:?}");
    }
}

#[test]
fn bloco_filho_maior_que_o_pai() {
    let bytes = base();
    let p = posicao_do_bloco(&bytes, MALHA);
    let tamanho_atual = u32::from_le_bytes(bytes[p + 2..p + 6].try_into().unwrap());
    // Maior que o objeto que o contém (mas ainda dentro do arquivo, pois há o resto).
    let erro = erro(&com_tamanho(bytes.clone(), p, tamanho_atual + 1));
    assert!(
        eh_bloco_invalido(&erro, MALHA) || eh_bloco_invalido(&erro, OBJETO),
        "{erro:?}"
    );
    let erro = self::erro(&com_tamanho(bytes, p, u32::MAX));
    assert!(eh_bloco_invalido(&erro, MALHA), "{erro:?}");
}

#[test]
fn bytes_soltos_no_fim_de_um_bloco_pai() {
    // Dentro do bloco do editor sobram 3 bytes, menos que um cabeçalho de bloco.
    let mut editor = painel("P", [0.0; 3], 600.0, 400.0, 18.0);
    editor.extend([1, 2, 3]);
    let erro = erro(&arquivo(&[editor], &[]));
    assert!(eh_bloco_invalido(&erro, EDITOR), "{erro:?}");
}

#[test]
fn vertices_com_mais_pontos_do_que_cabem_no_bloco() {
    let mut c = 5u16.to_le_bytes().to_vec();
    c.extend(f32s(&[0.0; 6])); // só 2 vértices
    let erro = erro(&com_malha(&[bloco(VERTICES, &c)]));
    assert!(eh_bloco_invalido(&erro, VERTICES), "{erro:?}");
}

#[test]
fn faces_com_mais_triangulos_do_que_cabem_no_bloco() {
    let mut c = 9u16.to_le_bytes().to_vec();
    c.extend(u16s(&[0, 1, 2, 0]));
    let erro = erro(&com_malha(&[bloco(FACES, &c)]));
    assert!(eh_bloco_invalido(&erro, FACES), "{erro:?}");
}

#[test]
fn uvs_com_mais_pares_do_que_cabem_no_bloco() {
    let mut c = 4u16.to_le_bytes().to_vec();
    c.extend(f32s(&[0.0, 0.0]));
    let erro = erro(&com_malha(&[bloco(UVS, &c)]));
    assert!(eh_bloco_invalido(&erro, UVS), "{erro:?}");
}

#[test]
fn material_das_faces_com_mais_indices_do_que_cabem() {
    let (v, f) = caixa([0.0; 3], 600.0, 400.0, 18.0);
    let mut c = nome("M");
    c.extend(9u16.to_le_bytes());
    c.extend(u16s(&[0, 1]));
    let erro = erro(&arquivo(
        &[
            material("M", [1, 2, 3], None),
            objeto(
                "P",
                &[malha(&[
                    vertices(&v),
                    faces(&f, &[bloco(MATERIAL_DAS_FACES, &c)]),
                ])],
            ),
        ],
        &[],
    ));
    assert!(eh_bloco_invalido(&erro, MATERIAL_DAS_FACES), "{erro:?}");
}

#[test]
fn bloco_curto_demais_para_a_contagem() {
    for id in [VERTICES, FACES, UVS] {
        let erro = erro(&com_malha(&[bloco(id, &[1])]));
        assert!(eh_bloco_invalido(&erro, id), "{id:#06X}: {erro:?}");
        let erro = self::erro(&com_malha(&[bloco(id, &[])]));
        assert!(eh_bloco_invalido(&erro, id), "{id:#06X} vazio: {erro:?}");
    }
}

#[test]
fn nome_do_objeto_sem_nul() {
    let erro = erro(&arquivo(&[bloco(OBJETO, b"sem terminador")], &[]));
    assert!(eh_bloco_invalido(&erro, OBJETO), "{erro:?}");
}

#[test]
fn nome_do_material_sem_nul() {
    let m = bloco_de(MATERIAL, &[bloco(0xA000, b"sem terminador")]);
    let erro = erro(&arquivo(&[m], &[]));
    assert!(eh_bloco_invalido(&erro, 0xA000), "{erro:?}");
}

#[test]
fn nome_do_material_das_faces_sem_nul() {
    let (v, f) = caixa([0.0; 3], 600.0, 400.0, 18.0);
    let erro = erro(&com_malha(&[
        vertices(&v),
        faces(&f, &[bloco(MATERIAL_DAS_FACES, b"abc")]),
    ]));
    assert!(eh_bloco_invalido(&erro, MATERIAL_DAS_FACES), "{erro:?}");
}

#[test]
fn nome_do_no_animado_sem_nul() {
    let no = bloco_de(NO_DE_OBJETO, &[bloco(CABECALHO_DO_NO, b"sem terminador")]);
    let erro = erro(&arquivo(
        &[painel("P", [0.0; 3], 600.0, 400.0, 18.0)],
        &[bloco_de(KEYFRAMER, &[no])],
    ));
    assert!(eh_bloco_invalido(&erro, CABECALHO_DO_NO), "{erro:?}");
}

#[test]
fn cor_e_id_com_bloco_curto() {
    let m = bloco_de(MATERIAL, &[bloco_de(0xA020, &[bloco(0x0011, &[1, 2])])]);
    let erro = erro(&arquivo(&[m], &[]));
    assert!(eh_bloco_invalido(&erro, 0x0011), "{erro:?}");

    let no = bloco_de(NO_DE_OBJETO, &[bloco(ID_DO_NO, &[1])]);
    let erro = self::erro(&arquivo(&[], &[bloco_de(KEYFRAMER, &[no])]));
    assert!(eh_bloco_invalido(&erro, ID_DO_NO), "{erro:?}");
}

#[test]
fn bloco_repetido_no_mesmo_objeto() {
    let (v, f) = caixa([0.0; 3], 600.0, 400.0, 18.0);
    for repetido in [vertices(&v), faces(&f, &[]), uvs(&[[0.0, 0.0]])] {
        let id = u16::from_le_bytes([repetido[0], repetido[1]]);
        let mut filhos = vec![vertices(&v), faces(&f, &[]), uvs(&[[0.0, 0.0]])];
        filhos.push(repetido);
        let erro = erro(&com_malha(&filhos));
        assert!(eh_bloco_invalido(&erro, id), "{id:#06X}: {erro:?}");
    }
}

#[test]
fn face_com_indice_de_vertice_fora_do_intervalo() {
    let (v, _) = caixa([0.0; 3], 600.0, 400.0, 18.0);
    let erro = erro(&com_malha(&[vertices(&v), faces(&[[0, 1, 8]], &[])]));
    match erro {
        Erro3ds::IndiceInvalido {
            objeto,
            o_que,
            indice,
            total,
        } => {
            assert_eq!(objeto, "P");
            assert_eq!(o_que, "vértice");
            assert_eq!((indice, total), (8, 8));
        }
        outro => panic!("erro inesperado: {outro:?}"),
    }
}

#[test]
fn face_sem_nenhum_vertice() {
    let erro = erro(&com_malha(&[faces(&[[0, 1, 2]], &[])]));
    assert!(
        matches!(erro, Erro3ds::IndiceInvalido { total: 0, .. }),
        "{erro:?}"
    );
}

#[test]
fn material_de_face_com_nome_inexistente() {
    let (v, f) = caixa([0.0; 3], 600.0, 400.0, 18.0);
    let erro = erro(&arquivo(
        &[
            material("Outro", [1, 2, 3], None),
            objeto(
                "P",
                &[malha(&[
                    vertices(&v),
                    faces(&f, &[material_das_faces("Fantasma", &[0])]),
                ])],
            ),
        ],
        &[],
    ));
    match erro {
        Erro3ds::MaterialInexistente { objeto, nome } => {
            assert_eq!(objeto, "P");
            assert_eq!(nome, "Fantasma");
        }
        outro => panic!("erro inesperado: {outro:?}"),
    }
}

#[test]
fn material_de_face_com_indice_de_face_fora_do_intervalo() {
    let (v, f) = caixa([0.0; 3], 600.0, 400.0, 18.0);
    let erro = erro(&arquivo(
        &[
            material("M", [1, 2, 3], None),
            objeto(
                "P",
                &[malha(&[
                    vertices(&v),
                    faces(&f, &[material_das_faces("M", &[0, 12])]),
                ])],
            ),
        ],
        &[],
    ));
    match erro {
        Erro3ds::IndiceInvalido {
            o_que,
            indice,
            total,
            ..
        } => {
            assert_eq!(o_que, "face");
            assert_eq!((indice, total), (12, 12));
        }
        outro => panic!("erro inesperado: {outro:?}"),
    }
}

#[test]
fn vertice_nao_finito() {
    for ruim in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let (mut v, f) = caixa([0.0; 3], 600.0, 400.0, 18.0);
        v[3][1] = ruim;
        let erro = erro(&com_malha(&[vertices(&v), faces(&f, &[])]));
        assert!(
            matches!(erro, Erro3ds::Cena(ErroCena::ValorNaoFinito { .. })),
            "{erro:?}"
        );
    }
}

#[test]
fn unidade_padrao_invalida() {
    for ruim in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        let opcoes = Opcoes {
            mm_por_unidade_padrao: ruim,
            ..Opcoes::default()
        };
        let erro = ler_3ds(&base(), &SemRecursos, &opcoes).unwrap_err();
        assert!(
            matches!(erro, Erro3ds::Cena(ErroCena::ValorNaoFinito { .. })),
            "{ruim}: {erro:?}"
        );
    }
}

#[test]
fn mensagens_em_portugues() {
    let casos = [
        erro(&base()[..3]),
        erro(&com_tamanho(base(), 0, 2)),
        erro(&com_malha(&[faces(&[[0, 1, 2]], &[])])),
    ];
    for e in casos {
        let texto = e.to_string();
        assert!(!texto.is_empty());
        assert!(texto.contains("3ds") || texto.contains("3DS"), "{texto}");
        assert!(!texto.contains("NaoImplementado"));
    }
}
