//! Casos hostis e fuzz determinístico de `EXT_meshopt_compression`: nenhum arquivo pode
//! entrar em pânico, e os limites de orçamento barram antes de alocar.

mod gltf_comum;
mod gltf_meshopt_comum;
use gltf_comum::*;
use gltf_meshopt_comum::*;

use importador::gltf::{ler_glb, ler_glb_com_recursos};
use importador::recursos::RecursosEmMemoria;
use meshopt::{encode_index_buffer, encode_index_sequence};
use serde_json::{Value, json};
use std::panic::{AssertUnwindSafe, catch_unwind};

/// Opções com um ajuste nos limites.
fn opcoes_com(ajuste: impl FnOnce(&mut Limites)) -> Opcoes {
    Opcoes {
        limites: limites(ajuste),
        ..Default::default()
    }
}

/// Modelo com um único bufferView comprimido (índice 0) e um POSITION não comprimido, lido
/// como POSITION (VEC3 f32, `count` vértices). O bufferView core tem `count × stride`
/// bytes, do tamanho de `descomprimido`.
fn com_posicao(comprimidos: &[u8], extensao: Value, descomprimido: &[u8], count: usize) -> Modelo {
    let mut m = Modelo::novo();
    m.usar(&["EXT_meshopt_compression"]);
    let visao = m.visao_comprimida(comprimidos, extensao, descomprimido);
    assert_eq!(visao, 0);
    let pos = m.doc.acessor_em(visao, COMPONENTE_F32, count, "VEC3");
    let malha = m.doc.malha(vec![Doc::primitiva(pos, None, None, 4, None)]);
    let no = m.doc.no(json!({"mesh": malha}));
    m.doc.raizes(&[no]);
    m
}

/// Modelo com um bufferView comprimido (índice 0) usado como índices de um triângulo,
/// com POSITION não comprimido.
fn com_indices(
    comprimidos: &[u8],
    extensao: Value,
    descomprimido: &[u8],
    componente: u32,
    count: usize,
) -> Modelo {
    let (pontos, _) = caixa(600.0, 400.0, 18.0);
    let mut m = Modelo::novo();
    m.usar(&["EXT_meshopt_compression"]);
    let visao = m.visao_comprimida(comprimidos, extensao, descomprimido);
    assert_eq!(visao, 0);
    let ind = m.doc.acessor_em(visao, componente, count, "SCALAR");
    let pos = m.doc.acessor_posicoes(&pontos[..]);
    let malha = m
        .doc
        .malha(vec![Doc::primitiva(pos, None, Some(ind), 4, None)]);
    let no = m.doc.no(json!({"mesh": malha}));
    m.doc.raizes(&[no]);
    m
}

/// O bufferView comprimido (índice 0) do modelo, para editar o JSON dele.
fn visao_0(m: &mut Modelo) -> &mut Value {
    &mut m.doc.raiz["bufferViews"][0]
}

fn erro_do(mut m: Modelo, opcoes: &Opcoes) -> ErroGltf {
    let bytes = m.glb();
    ler_glb_com_recursos(&bytes, &m.recursos(), opcoes).expect_err("deveria dar erro")
}

fn dados_invalidos(erro: &ErroGltf) -> bool {
    matches!(erro, ErroGltf::DadoInvalido { .. })
}

#[test]
fn byte_length_gigante_barrado_antes_de_alocar() {
    // 4 GiB de saída num arquivo de 8 bytes: a proporção (no máximo 64 bytes por byte
    // comprimido) barra antes de qualquer alocação, e antes do orçamento (1 GiB).
    let comprimidos = [0u8; 8];
    let count = 1usize << 30;
    let mut m = com_posicao(&comprimidos, ext(4, count, "ATTRIBUTES", None), &[], count);
    visao_0(&mut m)["byteLength"] = json!(count * 4);
    let erro = erro_do(m, &Opcoes::default());
    assert!(
        dados_invalidos(&erro),
        "esperado DadoInvalido, veio {erro:?}"
    );
    assert!(
        erro.to_string().contains("pequenos demais") || erro.to_string().contains("podem produzir"),
        "{erro}"
    );
}

#[test]
fn proporcao_barra_stride_grande_com_dados_pequenos_antes_de_alocar() {
    // Caso da sonda A (stride 256, 3.932.160 elementos, 960 MiB), com 600 bytes comprimidos:
    // passa do mínimo de 513 bytes, mas 64 × 600 é bem menor que 960 MiB. Tem que barrar pela
    // proporção, antes de alocar (o orçamento padrão de 1 GiB ainda caberia).
    let comprimidos = vec![0xa0u8; 600];
    let count = 3_932_160usize;
    let mut m = com_posicao(
        &comprimidos,
        ext(256, count, "ATTRIBUTES", None),
        &[],
        count,
    );
    visao_0(&mut m)["byteLength"] = json!(count * 256);
    let erro = erro_do(m, &Opcoes::default());
    assert!(dados_invalidos(&erro), "{erro:?}");
    assert!(erro.to_string().contains("podem produzir"), "{erro}");
}

#[test]
fn orcamento_do_arquivo_pequeno_barra_a_descompressao() {
    // Limite logo acima do arquivo: 100 bytes de folga, e o bufferView pede 400. Os dados
    // comprimidos são de verdade (a proporção deixa passar), então é o orçamento que barra.
    let comprimidos = codificar_vertices(&[[0u8; 4]; 100]);
    let mut m = com_posicao(
        &comprimidos,
        ext(4, 100, "ATTRIBUTES", None),
        &[0u8; 400],
        100,
    );
    let bytes = m.glb();
    let opcoes = opcoes_com(|l| l.tamanho_max_bytes = bytes.len() + 100);
    let erro = ler_glb_com_recursos(&bytes, &m.recursos(), &opcoes).expect_err("orçamento");
    assert!(matches!(erro, ErroGltf::LimiteExcedido { .. }), "{erro:?}");
}

#[test]
fn byte_length_diferente_de_count_vezes_stride() {
    let comprimidos = [0u8; 16];
    let mut m = com_posicao(&comprimidos, ext(12, 8, "ATTRIBUTES", None), &[0u8; 96], 8);
    visao_0(&mut m)["byteLength"] = json!(50);
    assert!(dados_invalidos(&erro_do(m, &Opcoes::default())));
}

#[test]
fn stride_invalido_no_modo_attributes() {
    for stride in [0usize, 6, 260] {
        let count = 4usize;
        let tamanho = stride * count;
        let comprimidos = [0u8; 16];
        let m = com_posicao(
            &comprimidos,
            ext(stride, count, "ATTRIBUTES", None),
            &vec![0u8; tamanho],
            count,
        );
        assert!(
            dados_invalidos(&erro_do(m, &Opcoes::default())),
            "stride {stride}"
        );
    }
}

#[test]
fn modo_e_filtro_desconhecidos_ou_fora_de_lugar() {
    let (_, indices) = caixa(600.0, 400.0, 18.0);
    let comp = encode_index_buffer(&indices, 8).unwrap();
    let descomp = bytes_u32_lista(&indices);

    // Modo inexistente.
    let m = com_indices(
        &comp,
        ext(4, 36, "STRIP", None),
        &descomp,
        COMPONENTE_U32,
        36,
    );
    assert!(dados_invalidos(&erro_do(m, &Opcoes::default())), "modo");

    // Filtro inexistente.
    let m = com_posicao(
        &[0u8; 16],
        ext(4, 4, "ATTRIBUTES", Some("FOO")),
        &[0u8; 16],
        4,
    );
    assert!(dados_invalidos(&erro_do(m, &Opcoes::default())), "filtro");

    // Filtro em TRIANGLES: só vale em ATTRIBUTES.
    let m = com_indices(
        &comp,
        ext(4, 36, "TRIANGLES", Some("OCTAHEDRAL")),
        &descomp,
        COMPONENTE_U32,
        36,
    );
    assert!(
        dados_invalidos(&erro_do(m, &Opcoes::default())),
        "filtro em TRIANGLES"
    );

    // OCTAHEDRAL exige stride 4 ou 8; QUATERNION exige 8.
    let m = com_posicao(
        &[0u8; 16],
        ext(12, 1, "ATTRIBUTES", Some("OCTAHEDRAL")),
        &[0u8; 12],
        1,
    );
    assert!(dados_invalidos(&erro_do(m, &Opcoes::default())), "octa");
    let m = com_posicao(
        &[0u8; 16],
        ext(4, 1, "ATTRIBUTES", Some("QUATERNION")),
        &[0u8; 4],
        1,
    );
    assert!(dados_invalidos(&erro_do(m, &Opcoes::default())), "quat");
}

#[test]
fn triangles_com_contagem_ou_stride_invalidos() {
    let (_, indices) = caixa(600.0, 400.0, 18.0);
    let comp = encode_index_buffer(&indices, 8).unwrap();

    // Contagem que não é múltipla de 3 (35 índices).
    let m = com_indices(
        &comp,
        ext(4, 35, "TRIANGLES", None),
        &[0u8; 140],
        COMPONENTE_U32,
        35,
    );
    assert!(dados_invalidos(&erro_do(m, &Opcoes::default())), "contagem");

    // Stride 3 não existe para índices (só 2 ou 4).
    let m = com_indices(
        &comp,
        ext(3, 36, "TRIANGLES", None),
        &[0u8; 108],
        COMPONENTE_U16,
        36,
    );
    assert!(dados_invalidos(&erro_do(m, &Opcoes::default())), "stride");
}

#[test]
fn dados_comprimidos_passam_do_fim_do_buffer() {
    let mut m = com_posicao(&[0u8; 16], ext(4, 4, "ATTRIBUTES", None), &[0u8; 16], 4);
    m.doc.raiz["bufferViews"][0]["extensions"]["EXT_meshopt_compression"]["byteLength"] =
        json!(1_000_000);
    assert!(dados_invalidos(&erro_do(m, &Opcoes::default())));
}

#[test]
fn buffer_de_origem_sem_dados_ou_inexistente() {
    // Buffer 1 é o placeholder, sem dados: a origem comprimida não pode estar nele.
    let mut m = com_posicao(&[0u8; 16], ext(4, 4, "ATTRIBUTES", None), &[0u8; 16], 4);
    m.doc.raiz["bufferViews"][0]["extensions"]["EXT_meshopt_compression"]["buffer"] = json!(1);
    let erro = erro_do(m, &Opcoes::default());
    assert_eq!(erro, ErroGltf::BufferSemDados { buffer: 1 });

    // Buffer que não existe.
    let mut m = com_posicao(&[0u8; 16], ext(4, 4, "ATTRIBUTES", None), &[0u8; 16], 4);
    m.doc.raiz["bufferViews"][0]["extensions"]["EXT_meshopt_compression"]["buffer"] = json!(9);
    let erro = erro_do(m, &Opcoes::default());
    assert!(
        matches!(
            erro,
            ErroGltf::IndiceForaDoIntervalo {
                o_que: "buffer",
                ..
            }
        ),
        "{erro:?}"
    );
}

#[test]
fn triangulos_acima_do_limite_sao_recusados() {
    let (_, indices) = caixa(600.0, 400.0, 18.0);
    let comp = encode_index_buffer(&indices, 8).unwrap();
    let m = com_indices(
        &comp,
        ext(4, 36, "TRIANGLES", None),
        &bytes_u32_lista(&indices),
        COMPONENTE_U32,
        36,
    );
    let opcoes = opcoes_com(|l| l.max_triangulos_lidos = 2);
    let erro = erro_do(m, &opcoes);
    assert!(
        matches!(erro, ErroGltf::LimiteExcedido { limite, .. } if limite == "o número de triângulos lidos"),
        "{erro:?}"
    );
}

#[test]
fn cabecalho_do_codificador_corrompido_da_erro_claro() {
    // Versão do codificador de vértices (0xa0) trocada: o decodificador tem que recusar.
    let (pontos, _) = caixa(600.0, 400.0, 18.0);
    let mut comp = codificar_vertices(&pontos[..]);
    comp[0] = 0x00;
    let m = com_posicao(
        &comp,
        ext(12, 8, "ATTRIBUTES", None),
        &bytes_f32(&pontos[..]),
        8,
    );
    let erro = erro_do(m, &Opcoes::default());
    assert!(dados_invalidos(&erro), "{erro:?}");
    assert!(erro.to_string().contains("cabeçalho"), "{erro}");
}

#[test]
fn indices_com_cabecalho_corrompido_da_erro_claro() {
    let (_, indices) = caixa(600.0, 400.0, 18.0);
    let mut comp = encode_index_sequence(&indices, 8).unwrap();
    comp[0] = 0x00;
    let m = com_indices(
        &comp,
        ext(4, 36, "INDICES", None),
        &bytes_u32_lista(&indices),
        COMPONENTE_U32,
        36,
    );
    assert!(dados_invalidos(&erro_do(m, &Opcoes::default())));
}

/// Gerador congruencial linear (determinístico, sem crate nova).
struct Lcg(u64);

impl Lcg {
    fn proximo(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0 >> 33
    }

    fn ate(&mut self, n: usize) -> usize {
        (self.proximo() % n as u64) as usize
    }
}

/// Início do bloco BIN de um `.glb` (depois do bloco JSON).
fn inicio_do_bin(bytes: &[u8]) -> usize {
    let json = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    (20 + json + 8).min(bytes.len())
}

/// Posições dos dígitos ASCII no bloco JSON (mutar um dígito mantém o JSON válido).
fn digitos_do_json(bytes: &[u8]) -> Vec<usize> {
    let json = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    (20..20 + json)
        .filter(|&i| bytes[i].is_ascii_digit())
        .collect()
}

#[test]
fn fuzz_2000_variacoes_sem_panico() {
    // Sementes: uma chapa com reserva, outra sem, e uma sequência de índices.
    let mut sementes: Vec<(Vec<u8>, RecursosEmMemoria)> = Vec::new();
    for com_reserva in [false, true] {
        let mut m = chapa_meshopt(com_reserva);
        sementes.push((m.glb(), m.recursos()));
    }
    {
        let (_, indices) = caixa(600.0, 400.0, 18.0);
        let comp = encode_index_sequence(&indices, 8).unwrap();
        let mut m = com_indices(
            &comp,
            ext(4, 36, "INDICES", None),
            &bytes_u32_lista(&indices),
            COMPONENTE_U32,
            36,
        );
        sementes.push((m.glb(), m.recursos()));
    }

    let mut lcg = Lcg(0x5EED_2026);
    let opcoes = opcoes_com(|l| l.tamanho_max_bytes = 1 << 20);
    let mut aceitos = 0usize;
    let mut recusados = 0usize;
    for i in 0..2000 {
        let (base, recursos) = &sementes[i % sementes.len()];
        let mut bytes = base.clone();
        let inicio_bin = inicio_do_bin(base);
        let digitos = digitos_do_json(base);
        for _ in 0..1 + lcg.ate(4) {
            if !digitos.is_empty() && lcg.ate(5) == 0 {
                let pos = digitos[lcg.ate(digitos.len())];
                bytes[pos] = b'0' + lcg.ate(10) as u8;
            } else if inicio_bin < bytes.len() && lcg.ate(10) < 7 {
                let pos = inicio_bin + lcg.ate(bytes.len() - inicio_bin);
                bytes[pos] = lcg.proximo() as u8;
            } else {
                let pos = lcg.ate(bytes.len());
                bytes[pos] = lcg.proximo() as u8;
            }
        }
        if lcg.ate(20) == 0 {
            let corte = lcg.ate(bytes.len());
            bytes.truncate(corte);
        }
        let resultado = catch_unwind(AssertUnwindSafe(|| {
            ler_glb_com_recursos(&bytes, recursos, &opcoes)
        }));
        match resultado {
            Ok(Ok(_)) => aceitos += 1,
            Ok(Err(_)) => recusados += 1,
            Err(_) => panic!("pânico na variação {i} do fuzz de meshopt"),
        }
    }
    assert_eq!(aceitos + recusados, 2000);
    assert!(recusados > 0, "o fuzz deveria exercitar caminhos de erro");
}

/// Chapa comprimida (POSITION ATTRIBUTES, índices TRIANGLES), para o fuzz.
fn chapa_meshopt(com_reserva: bool) -> Modelo {
    let (pontos, indices) = caixa(600.0, 400.0, 18.0);
    let mut m = Modelo::novo();
    m.com_reserva = com_reserva;
    m.usar(&["EXT_meshopt_compression"]);
    let comp_pos = codificar_vertices(&pontos[..]);
    let vp = m.visao_comprimida(
        &comp_pos,
        ext(12, 8, "ATTRIBUTES", None),
        &bytes_f32(&pontos[..]),
    );
    let comp_ind = encode_index_buffer(&indices, 8).unwrap();
    let vi = m.visao_comprimida(
        &comp_ind,
        ext(4, 36, "TRIANGLES", None),
        &bytes_u32_lista(&indices),
    );
    let pos = m.doc.acessor_em(vp, COMPONENTE_F32, 8, "VEC3");
    let ind = m.doc.acessor_em(vi, COMPONENTE_U32, 36, "SCALAR");
    let malha = m
        .doc
        .malha(vec![Doc::primitiva(pos, None, Some(ind), 4, None)]);
    let no = m.doc.no(json!({"mesh": malha}));
    m.doc.raizes(&[no]);
    m
}

/// Um `.glb` com `visoes` bufferViews sobre a mesma região comprimida (4096 vértices zero,
/// stride 12, 48 KiB descomprimidos cada). Cada bufferView é lido por um POSITION de 3
/// elementos. O buffer 1 é só o placeholder (sem dados), como nos arquivos que exigem a extensão.
fn visoes_na_mesma_regiao(visoes: usize) -> Vec<u8> {
    const VERTICES: usize = 4096;
    const PASSO: usize = 12;
    let descomprimido = VERTICES * PASSO;
    let comprimido = codificar_vertices(&vec![[0f32; 3]; VERTICES]);
    let mut m = Modelo::novo();
    m.usar(&["EXT_meshopt_compression"]);
    m.doc.bin.extend_from_slice(&comprimido);
    let extensao = json!({
        "buffer": 0,
        "byteOffset": 0,
        "byteLength": comprimido.len(),
        "byteStride": PASSO,
        "count": VERTICES,
        "mode": "ATTRIBUTES"
    });
    let mut primitivas = Vec::new();
    for i in 0..visoes {
        m.doc.raiz["bufferViews"]
            .as_array_mut()
            .expect("lista de bufferViews")
            .push(json!({
                "buffer": 1,
                "byteOffset": i * descomprimido,
                "byteLength": descomprimido,
                "byteStride": PASSO,
                "extensions": {"EXT_meshopt_compression": extensao.clone()}
            }));
        let posicao = m.doc.acessor_em(i, COMPONENTE_F32, 3, "VEC3");
        primitivas.push(Doc::primitiva(posicao, None, None, 4, None));
    }
    let malha = m.doc.malha(primitivas);
    let no = m.doc.no(json!({"mesh": malha}));
    m.doc.raizes(&[no]);
    m.doc.raiz["buffers"] = json!([
        {"byteLength": m.doc.bin.len()},
        {"byteLength": visoes * descomprimido}
    ]);
    montar_glb(&m.doc.raiz, Some(&m.doc.bin))
}

/// D1 da segunda revisão: bufferViews sobre a mesma região comprimida. Cada um passava sozinho
/// na proporção do modo, e o total não era cobrado: 250 deles (48 KiB cada, de uma região de
/// poucas centenas de bytes) eram todos descomprimidos (12 MiB). O total tem de caber em 64
/// vezes o tamanho do arquivo, e a recusa vem antes da alocação.
#[test]
fn bufferviews_na_mesma_regiao_comprimida_passam_do_teto_do_arquivo() {
    let bytes = visoes_na_mesma_regiao(250);
    let erro =
        ler_glb(&bytes, &Opcoes::default()).expect_err("o total passa de 64 vezes o arquivo");
    assert!(matches!(erro, ErroGltf::LimiteExcedido { .. }), "{erro:?}");
}

/// Controle do D1: uma só visão cabe no teto do arquivo e continua sendo lida.
#[test]
fn uma_visao_na_regiao_comprimida_continua_lida() {
    let bytes = visoes_na_mesma_regiao(1);
    ler_glb(&bytes, &Opcoes::default()).expect("um bufferView só cabe no teto");
}

/// M3 da segunda revisão: o `byteStride` do bufferView core, quando existe, tem de ser o da
/// extensão. Um valor diferente é recusado antes de qualquer decodificação.
#[test]
fn bytestride_do_bufferview_diferente_da_extensao_e_recusado() {
    let (pontos, _) = caixa(600.0, 400.0, 18.0);
    let mut m = Modelo::novo();
    m.usar(&["EXT_meshopt_compression"]);
    let visao = m.visao_comprimida(
        &codificar_vertices(&pontos[..]),
        ext(12, 8, "ATTRIBUTES", None),
        &bytes_f32(&pontos),
    );
    m.doc.raiz["bufferViews"][visao]["byteStride"] = json!(8);
    let pos = m.doc.acessor_em(visao, COMPONENTE_F32, 8, "VEC3");
    let malha = m.doc.malha(vec![Doc::primitiva(pos, None, None, 4, None)]);
    let no = m.doc.no(json!({"mesh": malha}));
    m.doc.raizes(&[no]);
    let erro = m
        .ler()
        .expect_err("o byteStride diferente da extensão deve ser recusado");
    assert!(matches!(erro, ErroGltf::DadoInvalido { .. }), "{erro:?}");
    assert!(erro.to_string().contains("byteStride"), "{erro}");
}
