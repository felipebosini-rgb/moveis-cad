//! Testes do gerador de ícone do Windows (`build_icone.rs`, compartilhado com o instalador): o
//! `.res` do ícone real da marca, e os `.ico` malformados que têm que dar erro claro.

use super::build_icone::res_do_ico;

const ICO_REAL: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/icones/marca/axiordos-arq.ico");

/// Uma entrada lida de volta do `.res`: tipo, nome, flags e os dados.
struct Entrada<'a> {
    tipo: u16,
    nome: u16,
    flags: u16,
    idioma: u16,
    dados: &'a [u8],
}

/// Lê as entradas do `.res` e confere o alinhamento de cada uma.
fn ler_res(res: &[u8]) -> Vec<Entrada<'_>> {
    let mut entradas = Vec::new();
    let mut p = 0;
    while p < res.len() {
        assert_eq!(p % 4, 0, "entrada fora de alinhamento de 4 bytes");
        let tamanho = u32::from_le_bytes(res[p..p + 4].try_into().unwrap()) as usize;
        let cabecalho = u32::from_le_bytes(res[p + 4..p + 8].try_into().unwrap()) as usize;
        assert_eq!(cabecalho, 32, "cabeçalho de entrada diferente de 32 bytes");
        assert_eq!(
            &res[p + 8..p + 10],
            &[0xFF, 0xFF],
            "TYPE sem o marcador 0xFFFF"
        );
        let tipo = u16::from_le_bytes([res[p + 10], res[p + 11]]);
        assert_eq!(
            &res[p + 12..p + 14],
            &[0xFF, 0xFF],
            "NAME sem o marcador 0xFFFF"
        );
        let nome = u16::from_le_bytes([res[p + 14], res[p + 15]]);
        let flags = u16::from_le_bytes([res[p + 20], res[p + 21]]);
        let idioma = u16::from_le_bytes([res[p + 22], res[p + 23]]);
        let ini = p + cabecalho;
        entradas.push(Entrada {
            tipo,
            nome,
            flags,
            idioma,
            dados: &res[ini..ini + tamanho],
        });
        p = ini + tamanho.next_multiple_of(4);
    }
    assert_eq!(p, res.len(), "o .res termina no meio de uma entrada");
    entradas
}

/// Monta um `.ico` com uma imagem só, cujo cabeçalho traz `planos` e `bits` dados.
fn ico_de_uma_imagem(planos: u16, bits: u16, dados: &[u8]) -> Vec<u8> {
    let mut ico = vec![0, 0, 1, 0, 1, 0];
    ico.extend_from_slice(&[16, 16, 0, 0]);
    ico.extend_from_slice(&planos.to_le_bytes());
    ico.extend_from_slice(&bits.to_le_bytes());
    ico.extend_from_slice(&(dados.len() as u32).to_le_bytes());
    ico.extend_from_slice(&22u32.to_le_bytes());
    ico.extend_from_slice(dados);
    ico
}

#[test]
fn a_primeira_entrada_do_res_e_a_vazia_do_rc_exe() {
    let res = res_do_ico(&std::fs::read(ICO_REAL).unwrap()).unwrap();
    assert_eq!(
        &res[..32],
        &[
            0x00, 0x00, 0x00, 0x00, 0x20, 0x00, 0x00, 0x00, 0xFF, 0xFF, 0x00, 0x00, 0xFF, 0xFF,
            0x00, 0x00, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ]
    );
}

#[test]
fn o_res_do_icone_real_tem_um_grupo_e_sete_imagens_iguais_ao_ico() {
    let ico = std::fs::read(ICO_REAL).unwrap();
    let res = res_do_ico(&ico).unwrap();
    let entradas = ler_res(&res);
    // A primeira é a vazia; depois, 7 RT_ICON (ids 1..7) e 1 RT_GROUP_ICON (id 1).
    assert_eq!(entradas.len(), 1 + 7 + 1);
    assert_eq!(entradas[0].tipo, 0);
    let icones: Vec<&Entrada> = entradas.iter().filter(|e| e.tipo == 3).collect();
    let grupos: Vec<&Entrada> = entradas.iter().filter(|e| e.tipo == 14).collect();
    assert_eq!(icones.len(), 7);
    assert_eq!(grupos.len(), 1);
    assert_eq!(grupos[0].nome, 1);
    assert_eq!(grupos[0].flags, 0x1030);
    assert_eq!(grupos[0].idioma, 0x0409);
    for (i, icone) in icones.iter().enumerate() {
        assert_eq!(icone.nome as usize, i + 1);
        assert_eq!(icone.flags, 0x1010);
        assert_eq!(icone.idioma, 0x0409);
    }
    // Os dados de cada RT_ICON são os bytes da imagem como estão no .ico.
    let quantidade = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    assert_eq!(quantidade, 7);
    for (i, icone) in icones.iter().enumerate() {
        let p = 6 + 16 * i;
        let tamanho = u32::from_le_bytes(ico[p + 8..p + 12].try_into().unwrap()) as usize;
        let inicio = u32::from_le_bytes(ico[p + 12..p + 16].try_into().unwrap()) as usize;
        assert_eq!(icone.dados, &ico[inicio..inicio + tamanho]);
    }
    // O grupo: GRPICONDIR (6) + 14 bytes por imagem, com o id de cada RT_ICON.
    let g = grupos[0].dados;
    assert_eq!(g.len(), 6 + 14 * 7);
    assert_eq!(&g[..6], &[0, 0, 1, 0, 7, 0]);
    for (i, icone) in icones.iter().enumerate() {
        let p = 6 + 14 * i;
        assert_eq!(u16::from_le_bytes([g[p + 12], g[p + 13]]) as usize, i + 1);
        let tamanho = u32::from_le_bytes(g[p + 8..p + 12].try_into().unwrap());
        assert_eq!(tamanho as usize, icone.dados.len());
    }
}

#[test]
fn ico_truncado_ou_de_outro_tipo_da_erro_claro() {
    let ico = std::fs::read(ICO_REAL).unwrap();
    // Menor que o cabeçalho.
    let erro = res_do_ico(&ico[..4]).unwrap_err();
    assert!(erro.contains("cabeçalho"), "{erro}");
    // O diretório não cabe.
    let erro = res_do_ico(&ico[..30]).unwrap_err();
    assert!(erro.contains("truncado"), "{erro}");
    // Falta o último byte da última imagem.
    let erro = res_do_ico(&ico[..ico.len() - 1]).unwrap_err();
    assert!(erro.contains("fora do arquivo"), "{erro}");
    // Tipo diferente de 1 (cursor, por exemplo).
    let mut cursor = ico.clone();
    cursor[2] = 2;
    let erro = res_do_ico(&cursor).unwrap_err();
    assert!(erro.contains("tipo 2"), "{erro}");
    // Nenhuma imagem.
    let mut vazio = ico.clone();
    vazio[4] = 0;
    vazio[5] = 0;
    assert!(res_do_ico(&vazio).unwrap_err().contains("nenhuma imagem"));
}

#[test]
fn entrada_com_deslocamento_fora_do_arquivo_da_erro() {
    let mut ico = std::fs::read(ICO_REAL).unwrap();
    // Deslocamento da primeira imagem (campo em 6 + 12) passa do fim do arquivo.
    ico[18..22].copy_from_slice(&0xFFFF_0000u32.to_le_bytes());
    let erro = res_do_ico(&ico).unwrap_err();
    assert!(
        erro.contains("imagem 1 aponta para fora do arquivo"),
        "{erro}"
    );
    // Tamanho que estoura o deslocamento (soma sem transbordar no u32, mas acima do arquivo).
    let mut ico = std::fs::read(ICO_REAL).unwrap();
    ico[14..18].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(res_do_ico(&ico).unwrap_err().contains("fora do arquivo"));
}

#[test]
fn planos_e_bits_zerados_viram_1_e_32_no_grupo() {
    let res = res_do_ico(&ico_de_uma_imagem(0, 0, &[0x89, b'P', b'N', b'G'])).unwrap();
    let entradas = ler_res(&res);
    let grupo = entradas.iter().find(|e| e.tipo == 14).unwrap();
    assert_eq!(
        u16::from_le_bytes([grupo.dados[6 + 4], grupo.dados[6 + 5]]),
        1
    );
    assert_eq!(
        u16::from_le_bytes([grupo.dados[6 + 6], grupo.dados[6 + 7]]),
        32
    );
}
