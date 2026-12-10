//! Robustez: nenhum arquivo corrompido pode causar pânico, estouro de pilha, laço
//! infinito ou alocação gigante. A função só pode devolver `Ok` ou `Err`.
//!
//! Os casos vêm de um gerador pseudoaleatório simples (xorshift64*) com semente fixa,
//! para o teste ser reproduzível e sem dependências.

mod tres_ds_comum;
use tres_ds_comum::*;

use std::time::{Duration, Instant};

struct Gerador(u64);

impl Gerador {
    fn proximo(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn ate(&mut self, limite: usize) -> usize {
        (self.proximo() % limite as u64) as usize
    }
}

/// Limites apertados: a robustez inclui não gastar tempo nem memória demais.
fn opcoes() -> Opcoes {
    Opcoes {
        limites: limites(|l| {
            l.tamanho_max_bytes = 1 << 20;
            l.max_nos = 10_000;
            l.max_triangulos_lidos = 100_000;
            l.max_triangulos_medidos = 1_000_000;
        }),
        ..Opcoes::default()
    }
}

fn tentar(bytes: &[u8]) -> bool {
    // O resultado não importa; só não pode haver pânico.
    ler_3ds(bytes, &SemRecursos, &opcoes()).is_ok()
}

/// Um arquivo que usa quase todos os blocos conhecidos.
fn completo() -> Vec<u8> {
    let (v, f) = caixa([0.0; 3], 600.0, 400.0, 18.0);
    let pares: Vec<[f32; 2]> = v.iter().map(|p| [p[0] / 600.0, p[1] / 400.0]).collect();
    let (v2, f2) = caixa([0.0, 1000.0, 0.0], 500.0, 300.0, 15.0);
    let mat = bloco_de(
        MATERIAL,
        &[
            bloco(0xA000, &nome("Madeira")),
            bloco_de(0xA020, &[bloco(0x0011, &[200, 150, 100])]),
            bloco_de(0xA050, &[bloco(0x0030, &10i16.to_le_bytes())]),
            bloco_de(
                0xA200,
                &[
                    bloco(0xA300, &nome("madeira.jpg")),
                    bloco(0xA354, &f32s(&[1.0])),
                    bloco(0xA356, &f32s(&[1.0])),
                    bloco(0xA35C, &f32s(&[0.0])),
                ],
            ),
        ],
    );
    let m = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0];
    arquivo(
        &[
            bloco(ESCALA_MESTRE, &f32s(&[1.0])),
            mat,
            objeto(
                "P",
                &[malha(&[
                    vertices(&v),
                    faces(&f, &[material_das_faces("Madeira", &[0, 1, 2, 3])]),
                    uvs(&pares),
                    matriz(m),
                ])],
            ),
            objeto("Q", &[malha(&[vertices(&v2), faces(&f2, &[])])]),
            objeto("Luz", &[bloco(0x4600, &f32s(&[0.0; 3]))]),
        ],
        &[bloco_de(
            KEYFRAMER,
            &[
                no_animado("$$$DUMMY", Some("Conjunto"), 0, 0xFFFF),
                no_animado("P", None, 1, 0),
                no_animado("Q", None, 2, 0),
            ],
        )],
    )
}

#[test]
fn o_arquivo_completo_sem_alteracao_e_lido() {
    let cena = ler_ok_com_madeira(&completo());
    assert_eq!(cena.nos.len(), 3);
    assert!(cena.avisos.is_empty(), "{:?}", cena.avisos);
}

#[test]
fn truncado_em_todos_os_comprimentos() {
    let bytes = completo();
    for tamanho in 0..bytes.len() {
        assert!(
            !tentar(&bytes[..tamanho]),
            "tamanho {tamanho} deveria dar erro"
        );
    }
}

#[test]
fn bytes_invertidos_em_posicoes_aleatorias() {
    let original = completo();
    let mut g = Gerador(0x9E37_79B9_7F4A_7C15);
    let mut aceitos = 0;
    let casos = 5000;
    for _ in 0..casos {
        let mut bytes = original.clone();
        for _ in 0..1 + g.ate(4) {
            let posicao = g.ate(bytes.len());
            bytes[posicao] ^= 1u8 << g.ate(8);
        }
        if tentar(&bytes) {
            aceitos += 1;
        }
    }
    // Há alterações inofensivas (nomes, cores, coordenadas), mas não todas.
    assert!(aceitos > 0 && aceitos < casos, "aceitos: {aceitos}");
}

#[test]
fn bytes_aleatorios_depois_do_cabecalho_4d4d() {
    let mut g = Gerador(0xD1B5_4A32_D192_ED03);
    for caso in 0..4000 {
        let tamanho = g.ate(300);
        let mut bytes = vec![0x4D, 0x4D];
        // Metade dos casos declara um tamanho coerente, para a leitura ir mais fundo.
        let declarado = if caso % 2 == 0 {
            (tamanho + 6) as u32
        } else {
            g.proximo() as u32
        };
        bytes.extend(declarado.to_le_bytes());
        bytes.extend((0..tamanho).map(|_| g.proximo() as u8));
        tentar(&bytes);
    }
}

#[test]
fn blocos_aleatorios_com_ids_conhecidos_e_tamanhos_coerentes() {
    // Estruturas bem formadas por fora e com conteúdo aleatório por dentro.
    let ids = [
        EDITOR,
        MATERIAL,
        OBJETO,
        MALHA,
        VERTICES,
        FACES,
        MATERIAL_DAS_FACES,
        UVS,
        MATRIZ,
        KEYFRAMER,
        NO_DE_OBJETO,
        CABECALHO_DO_NO,
        NOME_DA_INSTANCIA,
        ID_DO_NO,
        0xA000,
        0xA020,
        0xA050,
        0xA200,
        0xA300,
        0xA354,
        0xA356,
        0xA35C,
        0x0010,
        0x0011,
        0x0030,
        0x0031,
    ];
    let mut g = Gerador(0x1234_5678_9ABC_DEF1);
    for _ in 0..4000 {
        let mut filhos = Vec::new();
        for _ in 0..1 + g.ate(6) {
            let id = ids[g.ate(ids.len())];
            let conteudo: Vec<u8> = (0..g.ate(60)).map(|_| g.proximo() as u8).collect();
            // Às vezes o conteúdo é, ele mesmo, uma sequência de blocos.
            let conteudo = if g.ate(2) == 0 {
                let interno = ids[g.ate(ids.len())];
                let sub: Vec<u8> = (0..g.ate(30)).map(|_| g.proximo() as u8).collect();
                bloco(interno, &sub)
            } else {
                conteudo
            };
            filhos.push(bloco(id, &conteudo));
        }
        tentar(&bloco_de(PRINCIPAL, &[bloco_de(EDITOR, &filhos)]));
        tentar(&bloco_de(PRINCIPAL, &[bloco_de(KEYFRAMER, &filhos)]));
    }
}

#[test]
fn contagens_enormes_nao_alocam_nem_estouram() {
    // u16::MAX vértices, faces e uvs declarados em blocos minúsculos.
    for id in [VERTICES, FACES, UVS] {
        let bytes = arquivo(
            &[objeto(
                "P",
                &[malha(&[bloco(id, &0xFFFFu16.to_le_bytes())])],
            )],
            &[],
        );
        assert!(!tentar(&bytes), "{id:#06X}");
    }
    // O mesmo para o material das faces, dentro do bloco de faces.
    let mut c = nome("M");
    c.extend(0xFFFFu16.to_le_bytes());
    let bytes = arquivo(
        &[objeto(
            "P",
            &[malha(&[faces(&[], &[bloco(MATERIAL_DAS_FACES, &c)])])],
        )],
        &[],
    );
    assert!(!tentar(&bytes));
}

#[test]
fn muitos_objetos_pequenos_dentro_do_limite_de_tempo() {
    let inicio = Instant::now();
    let objetos: Vec<Vec<u8>> = (0..2000)
        .map(|i| {
            painel(
                &format!("P{i}"),
                [i as f32 * 1000.0, 0.0, 0.0],
                600.0,
                400.0,
                18.0,
            )
        })
        .collect();
    let bytes = arquivo(&objetos, &[]);
    let opcoes = Opcoes {
        limites: limites(|l| l.max_triangulos_medidos = 1_000_000),
        ..Opcoes::default()
    };
    let cena = ler_3ds(&bytes, &SemRecursos, &opcoes).unwrap();
    assert_eq!(cena.nos.len(), 2000);
    assert!(inicio.elapsed() < Duration::from_secs(30));
}

#[test]
fn keyframer_com_muitos_nos_em_ciclo_e_em_cadeia() {
    // Cadeia 0 <- 1 <- 2 ... e um ciclo no fim: tem de dar aviso, não laço infinito.
    let n = 5000u16;
    let mut kf = Vec::new();
    for i in 0..n {
        let pai = if i == 0 { n - 1 } else { i - 1 };
        kf.push(no_animado("$$$DUMMY", Some("d"), i, pai));
    }
    let bytes = arquivo(
        &[painel("P", [0.0; 3], 600.0, 400.0, 18.0)],
        &[bloco_de(KEYFRAMER, &kf)],
    );
    let cena = ler_ok(&bytes);
    assert_eq!(cena.nos.len(), 1);
    assert!(cena.avisos.iter().any(|a| a.contains("hierarquia")));
}

#[test]
fn faces_degeneradas_aos_milhares_nao_estouram_limites() {
    // 65535 faces com os três índices iguais: lidas, mas sem área.
    let v = [[0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0]];
    let f: Vec<[u16; 3]> = vec![[0, 0, 0]; 65_535];
    let bytes = arquivo(
        &[objeto("P", &[malha(&[vertices(&v), faces(&f, &[])])])],
        &[],
    );
    let cena = ler_ok(&bytes);
    assert!(cena.nos[0].candidata.is_none());
}
