//! Leitura de arquivos 3DS montados no próprio teste: medidas, materiais, texturas,
//! hierarquia, corpos soltos e avisos.

mod tres_ds_comum;
use tres_ds_comum::*;

use importador::candidatas::OrigemVeio;
use importador::cena::{Eixo, Formato};
use serde_json::json;

const IDENTIDADE: [f64; 16] = [
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
];

fn nomes(cena: &Cena) -> Vec<Option<&str>> {
    cena.nos.iter().map(|n| n.nome.as_deref()).collect()
}

#[test]
fn painel_vira_candidata_em_milimetros() {
    let bytes = arquivo(
        &[painel("Lateral", [100.0, 200.0, 300.0], 600.0, 400.0, 18.0)],
        &[],
    );
    let cena = ler_ok(&bytes);
    assert_eq!(cena.formato, Formato::TresDs);
    assert_eq!(cena.eixo_para_cima, Eixo::Z);
    assert_eq!(cena.mm_por_unidade, 1.0);
    assert!(!cena.unidade_informada);
    assert_eq!(cena.nos.len(), 1);
    assert_eq!(cena.raizes, vec![0]);
    assert_eq!(cena.malhas.len(), 1);
    assert_eq!(cena.malhas[0].triangulos.len(), 12);
    assert_eq!(cena.malhas[0].nome.as_deref(), Some("Lateral"));
    let no = &cena.nos[0];
    assert_eq!(no.nome.as_deref(), Some("Lateral"));
    assert_eq!(no.malha, Some(0));
    assert_eq!(no.matriz_local, IDENTIDADE);
    assert_eq!(no.matriz_global, IDENTIDADE);
    assert!(no.corpos.is_empty());
    assert_medidas(&no.candidata.unwrap(), [600.0, 400.0, 18.0], 1e-3);
    assert!(cena.avisos.is_empty(), "{:?}", cena.avisos);
}

#[test]
fn arquivo_em_metros_com_a_unidade_padrao_das_opcoes() {
    let bytes = arquivo(&[painel("P", [0.0, 0.0, 0.0], 0.6, 0.4, 0.018)], &[]);
    let opcoes = Opcoes {
        mm_por_unidade_padrao: 1000.0,
        ..Opcoes::default()
    };
    let cena = ler_3ds(&bytes, &SemRecursos, &opcoes).unwrap();
    assert_eq!(cena.mm_por_unidade, 1000.0);
    assert!(!cena.unidade_informada);
    assert_medidas(&cena.nos[0].candidata.unwrap(), [600.0, 400.0, 18.0], 1e-3);
}

#[test]
fn a_mesma_peca_do_glb_da_as_mesmas_medidas() {
    // O .glb equivalente (painel 600 x 400 x 18 mm, em metros) é medido pelo mesmo
    // código comum: aqui só se confere o painel em metros e em milímetros.
    let em_mm = ler_ok(&arquivo(&[painel("P", [0.0; 3], 600.0, 400.0, 18.0)], &[]));
    let opcoes = Opcoes {
        mm_por_unidade_padrao: 1000.0,
        ..Opcoes::default()
    };
    let em_m = ler_3ds(
        &arquivo(&[painel("P", [0.0; 3], 0.6, 0.4, 0.018)], &[]),
        &SemRecursos,
        &opcoes,
    )
    .unwrap();
    let a = em_mm.nos[0].candidata.unwrap();
    let b = em_m.nos[0].candidata.unwrap();
    assert_perto(a.comprimento_mm, b.comprimento_mm, 1e-3);
    assert_perto(a.largura_mm, b.largura_mm, 1e-3);
    assert_perto(a.espessura_mm, b.espessura_mm, 1e-3);
}

#[test]
fn dois_objetos_viram_dois_nos_raizes() {
    let bytes = arquivo(
        &[
            painel("A", [0.0; 3], 600.0, 400.0, 18.0),
            painel("B", [1000.0, 0.0, 0.0], 800.0, 500.0, 15.0),
        ],
        &[],
    );
    let cena = ler_ok(&bytes);
    assert_eq!(cena.nos.len(), 2);
    assert_eq!(cena.raizes, vec![0, 1]);
    assert_eq!(nomes(&cena), [Some("A"), Some("B")]);
    assert_eq!(cena.nos[0].indice_origem, 0);
    assert_eq!(cena.nos[1].indice_origem, 1);
    assert_medidas(&cena.nos[0].candidata.unwrap(), [600.0, 400.0, 18.0], 1e-3);
    assert_medidas(&cena.nos[1].candidata.unwrap(), [800.0, 500.0, 15.0], 1e-3);
}

#[test]
fn a_matriz_da_malha_nao_e_aplicada_e_fica_nos_extras() {
    let (v, f) = caixa([0.0; 3], 600.0, 400.0, 18.0);
    let m = [
        1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 5000.0, 6000.0, 7000.0,
    ];
    let bytes = arquivo(
        &[objeto(
            "P",
            &[malha(&[vertices(&v), faces(&f, &[]), matriz(m)])],
        )],
        &[],
    );
    let cena = ler_ok(&bytes);
    let no = &cena.nos[0];
    assert_eq!(no.matriz_global, IDENTIDADE);
    // Os vértices ficam como estão.
    assert_eq!(cena.malhas[0].triangulos[0].posicoes[0], [0.0, 0.0, 0.0]);
    assert_eq!(
        no.extras,
        Some(
            json!({"matriz_local_3ds": [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 5000.0, 6000.0, 7000.0]})
        )
    );
    assert_medidas(&no.candidata.unwrap(), [600.0, 400.0, 18.0], 1e-3);
}

#[test]
fn escala_mestre_vai_nos_extras_da_cena_e_nao_e_aplicada() {
    let bytes = arquivo(
        &[
            bloco(ESCALA_MESTRE, &f32s(&[2.0])),
            painel("P", [0.0; 3], 600.0, 400.0, 18.0),
        ],
        &[],
    );
    let cena = ler_ok(&bytes);
    assert_eq!(cena.extras, Some(json!({"escala_mestre": 2.0})));
    assert_medidas(&cena.nos[0].candidata.unwrap(), [600.0, 400.0, 18.0], 1e-3);
    assert!(
        cena.avisos.iter().any(|a| a.contains("escala mestre")),
        "{:?}",
        cena.avisos
    );
}

#[test]
fn escala_mestre_um_nao_gera_aviso() {
    let bytes = arquivo(
        &[
            bloco(ESCALA_MESTRE, &f32s(&[1.0])),
            painel("P", [0.0; 3], 600.0, 400.0, 18.0),
        ],
        &[],
    );
    let cena = ler_ok(&bytes);
    assert!(cena.avisos.is_empty());
}

#[test]
fn luzes_cameras_e_blocos_desconhecidos_sao_ignorados() {
    let bytes = arquivo(
        &[
            bloco(0x7777, &[1, 2, 3]),
            objeto("Luz", &[bloco(0x4600, &f32s(&[1.0, 2.0, 3.0]))]),
            objeto("Camera", &[bloco(0x4700, &f32s(&[0.0; 8]))]),
            painel("P", [0.0; 3], 600.0, 400.0, 18.0),
        ],
        &[bloco(0x9999, &[0; 10])],
    );
    let cena = ler_ok(&bytes);
    assert_eq!(nomes(&cena), [Some("P")]);
}

#[test]
fn dois_blocos_de_malha_no_mesmo_objeto_somam_triangulos() {
    let (v1, f1) = caixa([0.0; 3], 600.0, 400.0, 18.0);
    let (v2, f2) = caixa([2000.0, 0.0, 0.0], 600.0, 400.0, 18.0);
    let bytes = arquivo(
        &[objeto(
            "Dois",
            &[
                malha(&[vertices(&v1), faces(&f1, &[])]),
                malha(&[vertices(&v2), faces(&f2, &[])]),
            ],
        )],
        &[],
    );
    let cena = ler_ok(&bytes);
    assert_eq!(cena.nos.len(), 1);
    assert_eq!(cena.malhas[0].triangulos.len(), 24);
    // Os índices de cada bloco valem para os vértices do próprio bloco.
    assert_eq!(
        cena.malhas[0].triangulos[12].posicoes[0],
        [2000.0, 0.0, 0.0]
    );
    assert_eq!(cena.nos[0].corpos.len(), 2);
}

#[test]
fn objeto_com_dois_paineis_traz_os_corpos() {
    let (mut v, mut f) = caixa([0.0; 3], 600.0, 400.0, 18.0);
    let (v2, f2) = caixa([0.0, 0.0, 500.0], 800.0, 300.0, 15.0);
    let base = v.len() as u16;
    v.extend(v2);
    f.extend(f2.iter().map(|t| [t[0] + base, t[1] + base, t[2] + base]));
    let bytes = arquivo(
        &[objeto("Movel", &[malha(&[vertices(&v), faces(&f, &[])])])],
        &[],
    );
    let cena = ler_ok(&bytes);
    let no = &cena.nos[0];
    assert!(no.candidata.is_none());
    assert_eq!(no.corpos.len(), 2);
    assert_medidas(&no.corpos[0].candidata.unwrap(), [600.0, 400.0, 18.0], 1e-3);
    assert_medidas(&no.corpos[1].candidata.unwrap(), [800.0, 300.0, 15.0], 1e-3);
    assert_eq!(no.corpos[0].triangulos, (0..12).collect::<Vec<_>>());
    assert_eq!(no.corpos[1].triangulos, (12..24).collect::<Vec<_>>());
}

#[test]
fn material_por_face_e_cor_do_material() {
    let (v, f) = caixa([0.0; 3], 600.0, 400.0, 18.0);
    let bytes = arquivo(
        &[
            material("Branco", [255, 255, 255], None),
            material("Madeira", [153, 102, 51], None),
            objeto(
                "P",
                &[malha(&[
                    vertices(&v),
                    faces(
                        &f,
                        &[
                            material_das_faces("Madeira", &[0, 1, 2]),
                            material_das_faces("Branco", &[3, 4]),
                        ],
                    ),
                ])],
            ),
        ],
        &[],
    );
    let cena = ler_ok(&bytes);
    assert_eq!(cena.materiais.len(), 2);
    assert_eq!(cena.materiais[0].nome.as_deref(), Some("Branco"));
    assert_eq!(cena.materiais[1].nome.as_deref(), Some("Madeira"));
    assert_eq!(cena.materiais[1].cor_base, [0.6, 0.4, 0.2, 1.0]);
    assert_eq!(cena.materiais[0].textura_cor_base, None);
    let materiais: Vec<_> = cena.malhas[0]
        .triangulos
        .iter()
        .map(|t| t.material)
        .collect();
    assert_eq!(
        &materiais[..6],
        [Some(1), Some(1), Some(1), Some(0), Some(0), None]
    );
    assert!(materiais[5..].iter().all(Option::is_none));
    assert!(cena.malhas[0].triangulos.iter().all(|t| t.uvs.is_none()));
}

#[test]
fn cores_em_ponto_flutuante_e_transparencia() {
    let m = bloco_de(
        MATERIAL,
        &[
            bloco(0xA000, &nome("Vidro")),
            bloco_de(0xA020, &[bloco(0x0010, &f32s(&[0.25, 0.5, 1.0]))]),
            bloco_de(0xA050, &[bloco(0x0030, &25i16.to_le_bytes())]),
        ],
    );
    let m2 = bloco_de(
        MATERIAL,
        &[
            bloco(0xA000, &nome("Fosco")),
            bloco_de(0xA020, &[bloco(0x0013, &f32s(&[0.0, 0.0, 0.0]))]),
            bloco_de(0xA050, &[bloco(0x0031, &f32s(&[50.0]))]),
        ],
    );
    let m3 = bloco_de(MATERIAL, &[bloco(0xA000, &nome("Sem cor"))]);
    let cena = ler_ok(&arquivo(
        &[m, m2, m3, painel("P", [0.0; 3], 600.0, 400.0, 18.0)],
        &[],
    ));
    assert_eq!(cena.materiais[0].cor_base, [0.25, 0.5, 1.0, 0.75]);
    assert_eq!(cena.materiais[1].cor_base, [0.0, 0.0, 0.0, 0.5]);
    assert_eq!(cena.materiais[2].cor_base, [1.0, 1.0, 1.0, 1.0]);
}

/// Painel com uma textura de madeira cujo U cresce ao longo do comprimento (x).
fn painel_com_textura(mapa: &[Vec<u8>]) -> Vec<u8> {
    let (v, f) = caixa([0.0; 3], 600.0, 400.0, 18.0);
    let pares: Vec<[f32; 2]> = v.iter().map(|p| [p[0] / 600.0, p[1] / 400.0]).collect();
    let mut mat = vec![
        bloco(0xA000, &nome("Madeira")),
        bloco_de(0xA020, &[bloco(0x0011, &[200, 150, 100])]),
    ];
    let mut filhos_mapa = vec![bloco(0xA300, &nome("madeira.jpg"))];
    filhos_mapa.extend(mapa.iter().cloned());
    mat.push(bloco_de(0xA200, &filhos_mapa));
    arquivo(
        &[
            bloco_de(MATERIAL, &mat),
            objeto(
                "P",
                &[malha(&[
                    vertices(&v),
                    faces(
                        &f,
                        &[material_das_faces("Madeira", &(0..12).collect::<Vec<_>>())],
                    ),
                    uvs(&pares),
                ])],
            ),
        ],
        &[],
    )
}

#[test]
fn uv_mais_textura_da_veio() {
    let cena = ler_ok_com_madeira(&painel_com_textura(&[]));
    assert_eq!(cena.texturas.len(), 1);
    assert_eq!(cena.texturas[0].arquivo.as_deref(), Some("madeira.jpg"));
    assert!(
        cena.texturas[0].bytes.is_some(),
        "a imagem do recursos entra"
    );
    assert_eq!(cena.materiais[0].textura_cor_base, Some(0));
    assert!(cena.malhas[0].triangulos.iter().all(|t| t.uvs.is_some()));
    let c = cena.nos[0].candidata.unwrap();
    let veio = c.veio.expect("deveria ter veio");
    assert_eq!(veio.origem, OrigemVeio::TexturaU);
    assert_perto(veio.direcao[0].abs(), 1.0, 1e-6);
    assert!(cena.avisos.is_empty(), "{:?}", cena.avisos);
}

#[test]
fn textura_com_escala_igual_e_positiva_continua_confiavel() {
    let escalas = [
        bloco(0xA354, &f32s(&[2.0])),
        bloco(0xA356, &f32s(&[2.0])),
        bloco(0xA35C, &f32s(&[0.0])),
    ];
    let cena = ler_ok(&painel_com_textura(&escalas));
    assert!(cena.nos[0].candidata.unwrap().veio.is_some());
}

#[test]
fn textura_que_muda_a_direcao_de_u_nao_da_uvs_nem_veio() {
    let casos: [(&str, Vec<Vec<u8>>); 4] = [
        (
            "escalas diferentes",
            vec![bloco(0xA354, &f32s(&[1.0])), bloco(0xA356, &f32s(&[2.0]))],
        ),
        (
            "escala negativa",
            vec![bloco(0xA354, &f32s(&[-1.0])), bloco(0xA356, &f32s(&[-1.0]))],
        ),
        ("rotação", vec![bloco(0xA35C, &f32s(&[90.0]))]),
        ("escala só em V", vec![bloco(0xA356, &f32s(&[3.0]))]),
    ];
    for (nome_do_caso, mapa) in casos {
        let cena = ler_ok(&painel_com_textura(&mapa));
        assert!(
            cena.malhas[0].triangulos.iter().all(|t| t.uvs.is_none()),
            "{nome_do_caso}"
        );
        assert!(
            cena.nos[0].candidata.unwrap().veio.is_none(),
            "{nome_do_caso}"
        );
        // A textura continua registrada; o aviso explica a ausência do veio.
        assert_eq!(
            cena.materiais[0].textura_cor_base,
            Some(0),
            "{nome_do_caso}"
        );
        assert!(
            cena.avisos.iter().any(|a| a.contains("textura")),
            "{nome_do_caso}: {:?}",
            cena.avisos
        );
    }
}

#[test]
fn uv_com_numero_diferente_de_vertices_e_ignorada_com_aviso() {
    let (v, f) = caixa([0.0; 3], 600.0, 400.0, 18.0);
    let bytes = arquivo(
        &[
            material("Madeira", [200, 150, 100], Some("m.jpg")),
            objeto(
                "P",
                &[malha(&[
                    vertices(&v),
                    faces(
                        &f,
                        &[material_das_faces("Madeira", &(0..12).collect::<Vec<_>>())],
                    ),
                    uvs(&[[0.0, 0.0], [1.0, 0.0]]),
                ])],
            ),
        ],
        &[],
    );
    let cena = ler_ok(&bytes);
    assert!(cena.malhas[0].triangulos.iter().all(|t| t.uvs.is_none()));
    assert!(cena.nos[0].candidata.unwrap().veio.is_none());
    assert!(
        cena.avisos.iter().any(|a| a.contains("textura")),
        "{:?}",
        cena.avisos
    );
}

#[test]
fn uv_nao_finita_deixa_o_triangulo_sem_uvs() {
    let (v, f) = caixa([0.0; 3], 600.0, 400.0, 18.0);
    let mut pares: Vec<[f32; 2]> = v.iter().map(|p| [p[0] / 600.0, p[1] / 400.0]).collect();
    pares[0] = [f32::NAN, 0.0];
    let bytes = arquivo(
        &[
            material("Madeira", [200, 150, 100], Some("m.jpg")),
            objeto(
                "P",
                &[malha(&[
                    vertices(&v),
                    faces(
                        &f,
                        &[material_das_faces("Madeira", &(0..12).collect::<Vec<_>>())],
                    ),
                    uvs(&pares),
                ])],
            ),
        ],
        &[],
    );
    let cena = ler_ok(&bytes);
    for t in &cena.malhas[0].triangulos {
        let usa_o_vertice_0 = t.posicoes.contains(&[0.0, 0.0, 0.0]);
        assert_eq!(t.uvs.is_none(), usa_o_vertice_0);
    }
}

#[test]
fn material_definido_depois_do_objeto_tambem_vale() {
    let (v, f) = caixa([0.0; 3], 600.0, 400.0, 18.0);
    let bytes = arquivo(
        &[
            objeto(
                "P",
                &[malha(&[
                    vertices(&v),
                    faces(&f, &[material_das_faces("Cor", &[0, 1])]),
                ])],
            ),
            material("Cor", [255, 0, 0], None),
        ],
        &[],
    );
    let cena = ler_ok(&bytes);
    assert_eq!(cena.malhas[0].triangulos[0].material, Some(0));
}

// ---------------------------------------------------------------------------
// Hierarquia (keyframer)
// ---------------------------------------------------------------------------

fn keyframer(nos: &[Vec<u8>]) -> Vec<u8> {
    bloco_de(KEYFRAMER, nos)
}

#[test]
fn hierarquia_pai_e_filho_pelo_keyframer() {
    let bytes = arquivo(
        &[
            painel("Filho", [0.0; 3], 600.0, 400.0, 18.0),
            painel("Pai", [2000.0, 0.0, 0.0], 800.0, 500.0, 15.0),
        ],
        &[keyframer(&[
            no_animado("Pai", None, 0, 0xFFFF),
            no_animado("Filho", None, 1, 0),
        ])],
    );
    let cena = ler_ok(&bytes);
    // Pré-ordem: o pai vem antes.
    assert_eq!(nomes(&cena), [Some("Pai"), Some("Filho")]);
    assert_eq!(cena.raizes, vec![0]);
    assert_eq!(cena.nos[0].filhos, vec![1]);
    assert_eq!(cena.nos[1].pai, Some(0));
    assert_eq!(cena.nos[0].indice_origem, 1);
    assert_eq!(cena.nos[1].indice_origem, 0);
    // A hierarquia não muda as medidas (vértices já em coordenadas do mundo).
    assert_eq!(cena.nos[1].matriz_global, IDENTIDADE);
    assert_medidas(&cena.nos[1].candidata.unwrap(), [600.0, 400.0, 18.0], 1e-3);
    assert!(cena.avisos.is_empty(), "{:?}", cena.avisos);
}

#[test]
fn sem_o_bloco_de_id_o_id_e_a_ordem_no_keyframer() {
    fn sem_id(nome_do_no: &str, pai: u16) -> Vec<u8> {
        let mut cab = nome(nome_do_no);
        cab.extend(u16s(&[0, 0, pai]));
        bloco_de(NO_DE_OBJETO, &[bloco(CABECALHO_DO_NO, &cab)])
    }
    let bytes = arquivo(
        &[
            painel("A", [0.0; 3], 600.0, 400.0, 18.0),
            painel("B", [2000.0, 0.0, 0.0], 800.0, 500.0, 15.0),
        ],
        &[keyframer(&[sem_id("A", 0xFFFF), sem_id("B", 0)])],
    );
    let cena = ler_ok(&bytes);
    assert_eq!(nomes(&cena), [Some("A"), Some("B")]);
    assert_eq!(cena.nos[1].pai, Some(0));
}

#[test]
fn dummy_vira_no_sem_malha_com_o_nome_da_instancia() {
    let bytes = arquivo(
        &[painel("Painel", [0.0; 3], 600.0, 400.0, 18.0)],
        &[keyframer(&[
            no_animado("$$$DUMMY", Some("Conjunto"), 0, 0xFFFF),
            no_animado("Painel", None, 1, 0),
        ])],
    );
    let cena = ler_ok(&bytes);
    assert_eq!(cena.nos.len(), 2);
    assert_eq!(cena.nos[0].nome.as_deref(), Some("Conjunto"));
    assert_eq!(cena.nos[0].malha, None);
    assert!(cena.nos[0].candidata.is_none());
    assert_eq!(cena.nos[0].filhos, vec![1]);
    assert_eq!(cena.nos[1].nome.as_deref(), Some("Painel"));
    assert_eq!(cena.nos[1].malha, Some(0));
    assert!(cena.nos[1].candidata.is_some());
}

#[test]
fn objeto_fora_do_keyframer_fica_na_raiz() {
    let bytes = arquivo(
        &[
            painel("A", [0.0; 3], 600.0, 400.0, 18.0),
            painel("B", [2000.0, 0.0, 0.0], 800.0, 500.0, 15.0),
        ],
        &[keyframer(&[no_animado("A", None, 0, 0xFFFF)])],
    );
    let cena = ler_ok(&bytes);
    assert_eq!(cena.raizes, vec![0, 1]);
}

fn confere_hierarquia_ignorada(bytes: &[u8]) {
    let cena = ler_ok(bytes);
    // Todos raízes, só os objetos com malha, na ordem do arquivo.
    assert_eq!(nomes(&cena), [Some("A"), Some("B")]);
    assert_eq!(cena.raizes, vec![0, 1]);
    assert!(
        cena.nos
            .iter()
            .all(|n| n.pai.is_none() && n.filhos.is_empty())
    );
    assert!(
        cena.avisos.iter().any(|a| a.contains("hierarquia")),
        "{:?}",
        cena.avisos
    );
    assert!(cena.nos.iter().all(|n| n.candidata.is_some()));
}

fn dois_paineis(kf: Vec<Vec<u8>>) -> Vec<u8> {
    arquivo(
        &[
            painel("A", [0.0; 3], 600.0, 400.0, 18.0),
            painel("B", [2000.0, 0.0, 0.0], 800.0, 500.0, 15.0),
        ],
        &[keyframer(&kf)],
    )
}

#[test]
fn instancia_ignora_a_hierarquia_com_aviso() {
    // "A" citado duas vezes (instâncias).
    confere_hierarquia_ignorada(&dois_paineis(vec![
        no_animado("A", None, 0, 0xFFFF),
        no_animado("A", Some("A.001"), 1, 0),
        no_animado("B", None, 2, 0),
    ]));
}

#[test]
fn pai_inexistente_ignora_a_hierarquia_com_aviso() {
    confere_hierarquia_ignorada(&dois_paineis(vec![
        no_animado("A", None, 0, 7),
        no_animado("B", None, 1, 0),
    ]));
}

#[test]
fn ciclo_ignora_a_hierarquia_com_aviso() {
    confere_hierarquia_ignorada(&dois_paineis(vec![
        no_animado("A", None, 0, 1),
        no_animado("B", None, 1, 0),
    ]));
}

#[test]
fn no_pai_de_si_mesmo_ignora_a_hierarquia_com_aviso() {
    confere_hierarquia_ignorada(&dois_paineis(vec![
        no_animado("A", None, 0, 0),
        no_animado("B", None, 1, 0xFFFF),
    ]));
}

#[test]
fn ids_repetidos_ignoram_a_hierarquia_com_aviso() {
    confere_hierarquia_ignorada(&dois_paineis(vec![
        no_animado("A", None, 3, 0xFFFF),
        no_animado("B", None, 3, 3),
    ]));
}

#[test]
fn no_do_keyframer_sem_cabecalho_ignora_a_hierarquia_com_aviso() {
    confere_hierarquia_ignorada(&dois_paineis(vec![
        no_animado("A", None, 0, 0xFFFF),
        bloco_de(NO_DE_OBJETO, &[bloco(ID_DO_NO, &u16s(&[1]))]),
    ]));
}

#[test]
fn nomes_de_objetos_repetidos_ignoram_a_hierarquia_com_aviso() {
    let bytes = arquivo(
        &[
            painel("A", [0.0; 3], 600.0, 400.0, 18.0),
            painel("A", [2000.0, 0.0, 0.0], 800.0, 500.0, 15.0),
        ],
        &[keyframer(&[no_animado("A", None, 0, 0xFFFF)])],
    );
    let cena = ler_ok(&bytes);
    assert_eq!(cena.nos.len(), 2);
    assert!(cena.nos.iter().all(|n| n.pai.is_none()));
    assert!(cena.avisos.iter().any(|a| a.contains("hierarquia")));
}

#[test]
fn objeto_citado_so_pelo_keyframer_vira_no_sem_malha() {
    let bytes = arquivo(
        &[painel("A", [0.0; 3], 600.0, 400.0, 18.0)],
        &[keyframer(&[
            no_animado("A", None, 0, 1),
            no_animado("Vazio", None, 1, 0xFFFF),
        ])],
    );
    let cena = ler_ok(&bytes);
    assert_eq!(nomes(&cena), [Some("Vazio"), Some("A")]);
    assert_eq!(cena.nos[0].malha, None);
    assert_eq!(cena.nos[1].pai, Some(0));
}

#[test]
fn cadeia_profunda_de_pais_nao_estoura_a_pilha() {
    // 20 mil nós em cadeia no keyframer (todos "dummy"), com um painel no fim.
    let mut kf = Vec::new();
    let n = 20_000u32;
    for i in 0..n {
        let pai = if i == 0 { 0xFFFF } else { (i - 1) as u16 };
        let id = i as u16;
        kf.push(no_animado("$$$DUMMY", Some("d"), id, pai));
    }
    // ids acima de 65535 não existem; mantém a cadeia dentro de u16.
    let bytes = arquivo(
        &[painel("P", [0.0; 3], 600.0, 400.0, 18.0)],
        &[keyframer(&kf)],
    );
    let cena = ler_ok(&bytes);
    assert_eq!(cena.nos.len(), n as usize + 1);
    assert_eq!(cena.nos[n as usize - 1].pai, Some(n as usize - 2));
}

#[test]
fn trilhas_de_animacao_nao_sao_lidas() {
    let mut trilha = bloco(0xB020, &[0xFF; 40]);
    trilha.extend(bloco(0xB021, &[0xFF; 3]));
    let no = {
        let mut cab = nome("A");
        cab.extend(u16s(&[0, 0, 0xFFFF]));
        bloco(
            NO_DE_OBJETO,
            &[
                bloco(CABECALHO_DO_NO, &cab),
                bloco(ID_DO_NO, &u16s(&[0])),
                trilha,
            ]
            .concat(),
        )
    };
    let bytes = arquivo(
        &[painel("A", [0.0; 3], 600.0, 400.0, 18.0)],
        &[keyframer(&[no])],
    );
    let cena = ler_ok(&bytes);
    assert_eq!(cena.nos.len(), 1);
}

#[test]
fn bytes_depois_do_bloco_principal_sao_ignorados_com_aviso() {
    let mut bytes = arquivo(&[painel("P", [0.0; 3], 600.0, 400.0, 18.0)], &[]);
    bytes.extend([0u8; 13]);
    let cena = ler_ok(&bytes);
    assert_eq!(cena.nos.len(), 1);
    assert!(
        cena.avisos.iter().any(|a| a.contains("depois do fim")),
        "{:?}",
        cena.avisos
    );
}

#[test]
fn nomes_em_latin1_sao_lidos() {
    let mut conteudo = vec![b'C', b'o', b'l', 0xE3, b'o', 0];
    let (v, f) = caixa([0.0; 3], 600.0, 400.0, 18.0);
    conteudo.extend(malha(&[vertices(&v), faces(&f, &[])]));
    let bytes = arquivo(&[bloco(OBJETO, &conteudo)], &[]);
    let cena = ler_ok(&bytes);
    assert_eq!(cena.nos[0].nome.as_deref(), Some("Colão"));
}

#[test]
fn objeto_com_malha_sem_faces_nao_vira_no() {
    let bytes = arquivo(&[objeto("Vazio", &[malha(&[])])], &[]);
    let cena = ler_ok(&bytes);
    assert!(cena.nos.is_empty());
    assert!(cena.malhas.is_empty());
}

#[test]
fn limite_de_triangulos_lidos() {
    let bytes = arquivo(&[painel("P", [0.0; 3], 600.0, 400.0, 18.0)], &[]);
    let opcoes = Opcoes {
        limites: limites(|l| l.max_triangulos_lidos = 11),
        ..Opcoes::default()
    };
    let erro = ler_3ds(&bytes, &SemRecursos, &opcoes).unwrap_err();
    assert!(matches!(
        erro,
        Erro3ds::Cena(importador::cena::ErroCena::LimiteExcedido { .. })
    ));
}

#[test]
fn limite_de_nos() {
    let bytes = arquivo(
        &[
            painel("A", [0.0; 3], 600.0, 400.0, 18.0),
            painel("B", [0.0; 3], 600.0, 400.0, 18.0),
        ],
        &[],
    );
    let mut opcoes = Opcoes::default();
    opcoes.limites.max_nos = 1;
    assert!(matches!(
        ler_3ds(&bytes, &SemRecursos, &opcoes),
        Err(Erro3ds::Cena(
            importador::cena::ErroCena::LimiteExcedido { .. }
        ))
    ));
}

#[test]
fn limite_de_tamanho_do_arquivo() {
    let bytes = arquivo(&[painel("A", [0.0; 3], 600.0, 400.0, 18.0)], &[]);
    let mut opcoes = Opcoes::default();
    opcoes.limites.tamanho_max_bytes = bytes.len() - 1;
    assert!(matches!(
        ler_3ds(&bytes, &SemRecursos, &opcoes),
        Err(Erro3ds::Cena(
            importador::cena::ErroCena::LimiteExcedido { .. }
        ))
    ));
}
