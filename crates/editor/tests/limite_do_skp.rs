//! Limites do .skp e da versão limpa. O .skp não é guardado no projeto (desde o formato 27): o que vai
//! gravado é o `.glb` da versão limpa, que o programa relê com `Limites::da_versao_limpa`. Testes:
//! (a) a importação de um .skp deixa na sessão um GLB, e nenhum recurso tem os bytes do .skp;
//! (b) o maior número de triângulos que o leitor aceita cabe no limite da versão limpa;
//! (c) um projeto com 4.100.000 triângulos salva e reabre sem aviso, e o padrão de 4 milhões ainda recusa
//! esse GLB (o limite de fora não mudou).

//! `gerar_skp_grande` (ignorado por padrão) gera um .skp grande e sintético, de coordenadas em polegadas, só
//! para medir memória e tempo. Não é um arquivo real. Uso:
//! `AXIORDOS_SKP_GRANDE=/tmp/skp-grande/grande.skp cargo test --release -j2 -p editor --locked --test limite_do_skp -- --ignored --nocapture gerar_skp_grande`.
//! `AXIORDOS_SKP_FACES` ajusta o número de faces (padrão 1.100.000: uns 4,4 milhões de triângulos).
//! `AXIORDOS_SKP_TEXTURAS` ajusta as texturas de ruído PNG de 512 x 512 usadas por algumas faces (padrão 200,
//! uns 157 MB, para o arquivo passar de 260 MB). São ruído, não imagem de cliente.
//! Sem `AXIORDOS_SKP_GRANDE` o teste escreve NÃO RODOU e volta.

#![cfg(feature = "skp")]

use arquivo::{Aberto, Abertura, Configuracao, Documento};
use editor::exemplo::projeto_de_exemplo;
use editor::recurso_arquivo::hash_sha256;
use editor::{AvisoAoAbrir, ComoEntra, Sessao};
use importador::Acompanhamento;
use importador::candidatas::Triangulo;
use importador::cena::{Cena, Eixo, Limites, Malha, Material, No};
use importador::escrita_glb::escrever_glb;
use importador::recursos::SemRecursos;
use importador::{Formato, Opcoes};
use modelo::{ObjetoMalha, Recurso, Transformacao};
use openskp::create::{DefinitionOptions, FaceOptions, InstanceOptions, create};

const IDENTIDADE: [f64; 16] = [
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
];

/// Uma cena sintética com `n_triangulos` distintos, em malhas de 100 mil triângulos com um nó cada: a
/// medição por nó fica menor do que com uma malha só.
fn cena_sintetica(n_triangulos: usize) -> Cena {
    const POR_MALHA: usize = 100_000;
    let malhas_total = n_triangulos.div_ceil(POR_MALHA);
    let mut malhas = Vec::with_capacity(malhas_total);
    let mut nos = Vec::with_capacity(malhas_total);
    for m in 0..malhas_total {
        let inicio = m * POR_MALHA;
        let fim = (inicio + POR_MALHA).min(n_triangulos);
        let mut triangulos = Vec::with_capacity(fim - inicio);
        for i in inicio..fim {
            let x = (i % 1000) as f64 * 0.01;
            let y = (i / 1000) as f64 * 0.01;
            triangulos.push(Triangulo {
                posicoes: [[x, y, 0.0], [x + 0.008, y, 0.0], [x, y + 0.008, 0.0]],
                material: Some(0),
                uvs: None,
                uv_para_veio: true,
            });
        }
        malhas.push(Malha {
            nome: Some(format!("Malha {m}")),
            triangulos,
            extras: None,
        });
        nos.push(No {
            nome: Some(format!("Bloco {m}")),
            pai: None,
            filhos: Vec::new(),
            malha: Some(m),
            candidata: None,
            corpos: Vec::new(),
            matriz_local: IDENTIDADE,
            matriz_global: IDENTIDADE,
            indice_origem: m,
            extras: None,
        });
    }
    let material = Material {
        nome: Some("Padrao".to_owned()),
        cor_base: [0.8, 0.8, 0.8, 1.0],
        opacidade: 1.0,
        vidro: false,
        textura_cor_base: None,
        extras: None,
    };
    Cena {
        formato: Formato::Glb,
        mm_por_unidade: 1000.0,
        unidade_informada: true,
        eixo_para_cima: Eixo::Y,
        gerador: None,
        medicao_incompleta: None,
        malhas,
        nos,
        raizes: (0..malhas_total).collect(),
        materiais: vec![material],
        texturas: Vec::new(),
        avisos: Vec::new(),
        ocorrencias: Vec::new(),
        extras: None,
    }
}

/// Um .skp pequeno e sintético, igual ao de `memoria_da_importacao.rs`: uma face de 100 x 100 na raiz e a
/// definição "Caixa" (uma face de 50 x 50) colocada uma vez.
fn skp_pequeno() -> Vec<u8> {
    let mut b = create();
    let mut definicao = b
        .add_component_definition("Caixa", &DefinitionOptions::default())
        .expect("definição");
    definicao
        .add_face(
            &[
                [0.0, 0.0, 0.0],
                [50.0, 0.0, 0.0],
                [50.0, 50.0, 0.0],
                [0.0, 50.0, 0.0],
            ],
            &FaceOptions::default(),
        )
        .expect("face da definição");
    let handle = definicao.close().expect("fechar a definição");
    b.add_face(
        &[
            [0.0, 0.0, 0.0],
            [100.0, 0.0, 0.0],
            [100.0, 100.0, 0.0],
            [0.0, 100.0, 0.0],
        ],
        &FaceOptions::default(),
    )
    .expect("face da raiz");
    b.add_instance(
        handle,
        &InstanceOptions {
            translation: [200.0, 0.0, 0.0],
            ..Default::default()
        },
    )
    .expect("instância");
    b.to_bytes().expect("bytes do .skp")
}

/// Pasta temporária própria do teste, criada agora e apagada no fim do teste.
fn pasta_do_teste(nome: &str) -> std::path::PathBuf {
    let pasta = std::env::temp_dir().join(format!("limite_do_skp_{nome}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&pasta);
    std::fs::create_dir_all(&pasta).expect("pasta do teste");
    pasta
}

#[test]
fn skp_que_o_leitor_aceita_cabe_nos_triangulos_da_versao_limpa() {
    // O leitor aceita até `triangulos_maximos`; o GLB que ele gera é relido com o limite da versão limpa.
    let do_leitor = leitor_skp::Opcoes::default().triangulos_maximos;
    let da_versao_limpa = importador::cena::Limites::da_versao_limpa().max_triangulos_lidos as u64;
    assert!(
        do_leitor <= da_versao_limpa,
        "o leitor aceita {do_leitor} triângulos, mas a versão limpa lê até {da_versao_limpa}"
    );
}

#[test]
fn importar_skp_deixa_glb_e_nao_os_bytes_do_skp() {
    let skp = skp_pequeno();
    let pasta = pasta_do_teste("skp_vira_glb");
    let caminho = pasta.join("projeto.skp");
    std::fs::write(&caminho, &skp).expect("gravar o .skp de teste");

    let mut sessao = Sessao::nova();
    let pedido = sessao
        .pedido_de_importacao()
        .unwrap_or_else(|_| panic!("pedido de importação"));
    let mut importacao = pedido
        .preparar_do_disco(
            &caminho,
            "projeto.skp",
            &SemRecursos,
            &Acompanhamento::default(),
        )
        .unwrap_or_else(|_| panic!("preparar o .skp"));
    for i in 0..importacao.decisoes().len() {
        importacao
            .responder_decisao(i, false)
            .unwrap_or_else(|_| panic!("responder decisão"));
    }
    assert!(importacao.pode_confirmar(), "faltam decisões");
    sessao
        .confirmar_importacao(&importacao, ComoEntra::Decoracao)
        .unwrap_or_else(|_| panic!("confirmar a importação"));

    let glbs: Vec<Vec<u8>> = sessao
        .arquivos_dos_recursos()
        .values()
        .filter(|a| a.extensao_no_arquivo() == "glb")
        .map(|a| a.conteudo_no_arquivo().into_owned())
        .collect();
    assert_eq!(glbs.len(), 1, "a importação guarda um GLB");
    assert!(glbs[0].starts_with(b"glTF"), "o recurso guardado é GLB");
    assert!(
        sessao
            .arquivos_dos_recursos()
            .values()
            .all(|a| &a.conteudo_no_arquivo()[..] != skp.as_slice()),
        "nenhum recurso do projeto tem os bytes do .skp"
    );
    let _ = std::fs::remove_dir_all(&pasta);
}

/// GLB de uma malha em faixa (`"mode":5`) com 4.200.002 índices u8, todos 200 (não há vértice 200 nos três
/// da posição): anuncia 4.200.000 triângulos e tem uns 4 MB. Com o limite de fora (4 milhões) é recusado por
/// triângulos; com o da versão limpa para no primeiro triângulo, por índice fora do intervalo. Monta o JSON e o
/// binário à mão, como o teste de `editor/src/importacao.rs`.
fn glb_faixa_grande_e_invalida() -> Vec<u8> {
    const INDICES: usize = 4_200_002;
    // Posições: três vértices de 3 floats, 36 bytes no começo do binário.
    let mut binario: Vec<u8> = Vec::new();
    for vertice in [[0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] {
        for coordenada in vertice {
            binario.extend_from_slice(&coordenada.to_le_bytes());
        }
    }
    // Índices u8 de 1 byte cada, todos 200: fora dos três vértices.
    binario.resize(binario.len() + INDICES, 200);
    let bytes_do_binario = binario.len();
    let json = format!(
        r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[0]}}],"nodes":[{{"mesh":0}}],"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}},"indices":1,"mode":5}}]}}],"accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[0.0,0.0,0.0],"max":[1.0,1.0,0.0]}},{{"bufferView":1,"componentType":5121,"count":{INDICES},"type":"SCALAR"}}],"bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":36}},{{"buffer":0,"byteOffset":36,"byteLength":{INDICES}}}],"buffers":[{{"byteLength":{bytes_do_binario}}}]}}"#
    );
    let mut json_bytes = json.into_bytes();
    while !json_bytes.len().is_multiple_of(4) {
        json_bytes.push(b' ');
    }
    let mut bin = binario;
    while !bin.len().is_multiple_of(4) {
        bin.push(0);
    }
    let total = 12 + 8 + json_bytes.len() + 8 + bin.len();
    let mut glb = Vec::with_capacity(total);
    glb.extend_from_slice(b"glTF");
    glb.extend_from_slice(&2u32.to_le_bytes());
    glb.extend_from_slice(&(total as u32).to_le_bytes());
    glb.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    glb.extend_from_slice(b"JSON");
    glb.extend_from_slice(&json_bytes);
    glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    glb.extend_from_slice(b"BIN\0");
    glb.extend_from_slice(&bin);
    glb
}

/// Monta o projeto de exemplo com um bloco que usa `glb`, salva num `.axarq` de uma pasta do teste e o reabre
/// pela sessão, como ao abrir um arquivo. Devolve a sessão reaberta e os avisos da abertura. A pasta é apagada
/// no fim (a sessão reaberta fica na memória).
fn salvar_e_reabrir_com_bloco(glb: &[u8], nome_da_pasta: &str) -> (Sessao, Vec<AvisoAoAbrir>) {
    let hash = hash_sha256(glb);
    let mut projeto = projeto_de_exemplo();
    let ambiente = projeto
        .ambientes()
        .iter()
        .next()
        .expect("projeto de exemplo tem ambiente")
        .0;
    projeto
        .transacao("Inserir bloco de teste", |tx| {
            let id_rec = tx.inserir(Recurso {
                nome_original: "bloco.glb".to_owned(),
                extensao: "glb".to_owned(),
                hash: hash.clone(),
            });
            let _ = tx.inserir(ObjetoMalha {
                credito: None,
                parametrico: None,
                nome: "Bloco grande".to_owned(),
                recurso: id_rec,
                posicao: Transformacao::translacao(0.0, 0.0, 0.0),
                ambiente,
                etiquetas: Vec::new(),
                dicas: None,
                mm_por_unidade: None,
                partes_ocultas: Vec::new(),
                impressoes_das_partes: Vec::new(),
                quarentena: None,
                partes_em_quarentena: Vec::new(),
                impressoes_das_partes_em_quarentena: Vec::new(),
                liberado_pela_pessoa: false,
                recurso_original: None,
                arquivo_original: None,
                laudo: None,
            });
            Ok(())
        })
        .unwrap_or_else(|_| panic!("transação do bloco"));

    let pasta = pasta_do_teste(nome_da_pasta);
    let caminho = pasta.join("projeto.axarq");
    let cfg = Configuracao {
        pasta_recuperacao: Some(pasta.join("recuperacao")),
        ..Configuracao::padrao()
    };
    let mut documento =
        Documento::novo(&projeto, cfg.clone()).unwrap_or_else(|_| panic!("novo documento"));
    let recurso = documento
        .adicionar_recurso(glb.to_vec(), "glb", "bloco.glb")
        .unwrap_or_else(|_| panic!("salvar o GLB"));
    assert_eq!(recurso.hash, hash);
    documento
        .salvar_como(&caminho, &projeto)
        .unwrap_or_else(|_| panic!("salvar"));
    drop(documento);

    let Abertura::Aberto(aberto) =
        Documento::abrir(&caminho, cfg).unwrap_or_else(|_| panic!("reabrir o arquivo"))
    else {
        panic!("o projeto salvo não abriu");
    };
    let Aberto {
        documento: doc_reaberto,
        projeto,
        ..
    } = *aberto;
    let (reaberta, avisos) = Sessao::de_arquivo_com_laudos_e_pulo(
        projeto,
        doc_reaberto.recursos(),
        doc_reaberto.laudos(),
        &Acompanhamento::default(),
        None,
    )
    .expect("a sessão reabre");
    // No Windows a pasta não sai enquanto o documento estiver aberto.
    drop(doc_reaberto);
    let _ = std::fs::remove_dir_all(&pasta);
    (reaberta, avisos)
}

#[test]
#[cfg_attr(debug_assertions, ignore = "rodada diária: 4,1 milhões de triângulos")]
fn projeto_com_4_100_000_triangulos_salva_e_reabre_sem_aviso() {
    // A versão limpa com 4,1 milhões de triângulos: salva num .axarq e reabre pela sessão sem aviso. Não monta
    // a sessão antes de salvar nem a vista na reabertura: conta os triângulos da cena importada. Na mesma
    // leitura, o padrão de 4 milhões tem de continuar recusando o mesmo GLB.
    let glb = escrever_glb(&cena_sintetica(4_100_000)).expect("escrever o GLB");
    let (reaberta, avisos) = salvar_e_reabrir_com_bloco(&glb, "reabre_4_milhoes");
    let triangulos_depois: u64 = reaberta
        .cenas_importadas()
        .values()
        .flat_map(|cena| cena.malhas.iter())
        .map(|malha| malha.triangulos.len() as u64)
        .sum();
    drop(reaberta);

    assert_eq!(avisos.len(), 0, "reabrir deu aviso");
    assert_eq!(triangulos_depois, 4_100_000, "a decoração reabre inteira");

    // O padrão de fora não mudou: o mesmo GLB é recusado com 4 milhões.
    match importador::ler_bytes(Formato::Glb, &glb, &SemRecursos, &Opcoes::default()) {
        Err(erro) => assert!(
            format!("{erro:?}").contains("LimiteExcedido"),
            "o padrão devia recusar por triângulos: {erro:?}"
        ),
        Ok(_) => panic!("o padrão de 4 milhões devia recusar 4,1 milhões de triângulos"),
    }
}

/// Reabrir o projeto com um bloco de índice fora do intervalo (e 4,2 milhões de triângulos anunciados) usa o
/// limite da versão limpa: o aviso é o do índice, e não o do limite de triângulos. Quebra se a abertura do
/// `.axarq` deixar de trocar o limite. O texto esperado vem da mesma leitura da versão limpa, não de um texto copiado.
#[test]
fn reabrir_o_projeto_usa_o_limite_da_versao_limpa() {
    let glb = glb_faixa_grande_e_invalida();
    let (reaberta, avisos) = salvar_e_reabrir_com_bloco(&glb, "reabre_versao_limpa");
    drop(reaberta);

    let esperado = importador::ler_bytes(
        Formato::Glb,
        &glb,
        &SemRecursos,
        &Opcoes {
            limites: Limites::da_versao_limpa(),
            ..Opcoes::default()
        },
    )
    .expect_err("a versão limpa devia recusar o índice 200")
    .to_string();
    let padrao = importador::ler_bytes(Formato::Glb, &glb, &SemRecursos, &Opcoes::default())
        .expect_err("o padrão devia recusar 4,2 milhões de triângulos")
        .to_string();
    assert_ne!(esperado, padrao, "os dois limites deram o mesmo erro");

    match avisos.as_slice() {
        [AvisoAoAbrir::DecoracaoIlegivel { motivo, .. }] => assert_eq!(
            motivo, &esperado,
            "a abertura devia ler com o limite da versão limpa"
        ),
        outros => panic!("o bloco devia dar um aviso de leitura: {outros:?}"),
    }
}

/// Gerador linear congruente de 64 bits, com semente fixa: a mesma sequência em toda máquina.
struct Aleatorio(u64);

impl Aleatorio {
    /// Um número entre 0 (incluso) e 1 (sem incluir).
    fn proximo(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// Quantas definições o gerador monta (cada uma com faces e duas instâncias).
const DEFINICOES_DO_GERADOR: usize = 400;
/// Faces no total quando `AXIORDOS_SKP_FACES` não é dada. Cada face quadrada conta 4 triângulos (2 de frente e 2 de verso).
const FACES_PADRAO_DO_GERADOR: usize = 1_100_000;
/// Texturas de ruído quando `AXIORDOS_SKP_TEXTURAS` não é dada: 200 de 512 x 512 (uns 157 MB), para o arquivo
/// passar de 260 MB (a geometria sozinha comprime para uns 140 MB com 1,1 milhão de faces).
const TEXTURAS_PADRAO_DO_GERADOR: usize = 200;

/// Soma dos tamanhos descomprimidos declarados no ZIP interno de um VFF (o que o leitor confere antes de
/// descomprimir). Zero quando não há ZIP.
fn declarado_no_zip(bytes: &[u8]) -> u64 {
    let Some(inicio) =
        (0..bytes.len().saturating_sub(3).min(4096)).find(|&i| &bytes[i..i + 4] == b"PK\x03\x04")
    else {
        return 0;
    };
    let Ok(zip) = openskp::zip::ZipArchive::new(&bytes[inicio..]) else {
        return 0;
    };
    (0..zip.len() as u32)
        .filter_map(|i| zip.stat(i).ok())
        .fold(0u64, |soma, entrada| {
            soma.saturating_add(entrada.uncomp_size)
        })
}

#[test]
#[ignore = "gera um .skp de mais de 256 MB; ver o topo do arquivo"]
fn gerar_skp_grande() {
    let Some(caminho) = std::env::var_os("AXIORDOS_SKP_GRANDE") else {
        eprintln!(
            "gerar_skp_grande: NÃO RODOU (defina AXIORDOS_SKP_GRANDE com o caminho do arquivo a gravar)"
        );
        return;
    };
    let faces_total: usize = std::env::var("AXIORDOS_SKP_FACES")
        .ok()
        .and_then(|valor| valor.parse().ok())
        .unwrap_or(FACES_PADRAO_DO_GERADOR);
    let texturas_total: usize = std::env::var("AXIORDOS_SKP_TEXTURAS")
        .ok()
        .and_then(|valor| valor.parse().ok())
        .unwrap_or(TEXTURAS_PADRAO_DO_GERADOR);
    let faces_por_definicao = (faces_total / DEFINICOES_DO_GERADOR).max(1);
    let faces_reais = faces_por_definicao * DEFINICOES_DO_GERADOR;
    let inicio = std::time::Instant::now();
    let mut b = openskp::create_vff::create_vff(openskp::create_vff::VffCreateOptions {
        guid_seed: Some(1),
        save_time: Some(1_700_000_000),
        definition_time: Some(1_700_000_000),
        ..Default::default()
    })
    .expect("criar o gerador de .skp");
    let mut aleatorio = Aleatorio(0x5eed_5eed_5eed_5eed);
    // Texturas de ruído (quase não comprimem), para completar o tamanho quando a geometria não basta.
    let mut materiais = Vec::new();
    for k in 0..texturas_total {
        let pixels: Vec<u8> = (0..512 * 512 * 3)
            .map(|_| (aleatorio.proximo() * 256.0) as u8)
            .collect();
        let png = openskp::glb_textures::encode_png_u8(&pixels, 512, 512, 3).expect("PNG de ruído");
        let material = b
            .add_texture_material_bytes(
                &format!("Ruido{k}"),
                &png,
                &openskp::create_vff::VffTextureOptions {
                    image_name: Some(format!("ruido{k}.png")),
                    filename: Some(format!("ruido{k}.png")),
                    ..Default::default()
                },
            )
            .expect("adicionar a textura");
        materiais.push(material);
    }
    // Coordenadas em polegadas (a unidade do SketchUp). As instâncias espalham até 30 m (uns 1.181 polegadas).
    let polegadas_em_30_m = 30.0 * 100.0 / 2.54;
    let mut handles = Vec::with_capacity(DEFINICOES_DO_GERADOR);
    for d in 0..DEFINICOES_DO_GERADOR {
        let mut definicao = b
            .add_component_definition(
                &format!("Peca {d}"),
                &openskp::create::DefinitionOptions::default(),
            )
            .unwrap_or_else(|erro| panic!("definição {d}: {erro:?}"));
        for k in 0..faces_por_definicao {
            let x = aleatorio.proximo() * 100.0;
            let y = aleatorio.proximo() * 100.0;
            // Altura pseudoaleatória (0 a 100 polegadas) para as faces não ficarem no mesmo plano.
            let z = aleatorio.proximo() * 100.0;
            let lado = 0.5 + aleatorio.proximo() * 2.0;
            let material = match k % (materiais.len() + 1) {
                0 => None,
                r => Some(materiais[r - 1]),
            };
            definicao
                .add_face(
                    &[
                        [x, y, z],
                        [x + lado, y, z],
                        [x + lado, y + lado, z],
                        [x, y + lado, z],
                    ],
                    &openskp::create::FaceOptions {
                        material,
                        ..Default::default()
                    },
                )
                .unwrap_or_else(|erro| panic!("face na definição {d}: {erro:?}"));
        }
        handles.push(
            definicao
                .close()
                .unwrap_or_else(|erro| panic!("fechar a definição {d}: {erro:?}")),
        );
    }
    // O builder exige todas as definições antes de qualquer instância.
    for handle in handles {
        for _ in 0..2 {
            let translacao = [
                aleatorio.proximo() * polegadas_em_30_m,
                aleatorio.proximo() * polegadas_em_30_m,
                0.0,
            ];
            b.add_instance(
                &handle,
                &openskp::create::InstanceOptions {
                    translation: translacao,
                    ..Default::default()
                },
            )
            .unwrap_or_else(|erro| panic!("instância: {erro:?}"));
        }
    }
    let bytes = b.to_bytes().expect("bytes do .skp");
    let tamanho = bytes.len() as u64;
    let declarado = declarado_no_zip(&bytes);
    let memoria = leitor_skp::memoria_estimada(&bytes, &leitor_skp::Opcoes::default());
    let caminho = std::path::PathBuf::from(caminho);
    if let Some(pasta) = caminho.parent() {
        std::fs::create_dir_all(pasta).expect("pasta do arquivo");
    }
    std::fs::write(&caminho, &bytes).expect("gravar o .skp");
    let triangulos = faces_reais as u64 * 4;
    eprintln!(
        "gerar_skp_grande: {tamanho} bytes ({:.1} MB), declarado {declarado} bytes ({:.1} MB), {faces_reais} faces, {triangulos} triângulos nas definições, {texturas_total} texturas, memoria_estimada {memoria:?}, {:?}",
        tamanho as f64 / 1_048_576.0,
        declarado as f64 / 1_048_576.0,
        inicio.elapsed()
    );
    assert!(
        (260 * 1024 * 1024..=480 * 1024 * 1024).contains(&tamanho),
        "o arquivo tem {tamanho} bytes; a medida pede de 260 MB a 480 MB"
    );
    assert!(
        (4_000_001..=9_000_000).contains(&triangulos),
        "{triangulos} triângulos nas definições; a medida pede de 4 a 9 milhões"
    );
    assert!(
        declarado <= 2 * 1024 * 1024 * 1024,
        "o ZIP declara {declarado} bytes; o limite é 2 GB"
    );
    assert!(
        memoria.is_some(),
        "o leitor recusaria este arquivo antes de ler (memoria_estimada é None)"
    );
}
