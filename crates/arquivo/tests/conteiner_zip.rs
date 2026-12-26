//! O contêiner ZIP: ida e volta, saída determinística e entradas hostis. Tudo no ZIP real,
//! em memória. Os cabeçalhos estragados de propósito são trocados byte a byte (o ZIP é um
//! formato simples e documentado: assinatura, campos de tamanho fixo e depois o nome).

mod comum;

use std::io::Cursor;

use arquivo::*;
use comum::*;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

/// Os recursos do projeto de exemplo: o conteúdo é `test` e `test2`.
const HASH_PNG: &str = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08.png";
const HASH_GLB: &str = "60303ae22b998861bce3b28f33eec1be758a213c86c93c076dbe9f558c11c752.glb";

const PNG: &[u8] = &[
    0x89, b'P', b'N', b'G', 13, 10, 26, 10, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10,
];

fn entrada(nome: &str, bytes: &[u8]) -> Entrada {
    Entrada {
        nome: nome.into(),
        bytes: bytes.to_vec(),
    }
}

fn escrever(entradas: &[Entrada]) -> Vec<u8> {
    let mut v = Cursor::new(Vec::new());
    ConteinerZip.escrever(entradas, &mut v).unwrap();
    v.into_inner()
}

fn ler(bytes: &[u8], limites: &Limites) -> Result<Vec<Entrada>, ErroPacote> {
    ConteinerZip.ler(&mut Cursor::new(bytes), limites)
}

/// Entradas de um pacote de verdade, com miniatura e dois recursos.
fn entradas_do_pacote() -> Vec<Entrada> {
    let mut recursos = std::collections::BTreeMap::new();
    recursos.insert(HASH_PNG.to_owned(), b"test".to_vec());
    recursos.insert(HASH_GLB.to_owned(), b"test2".to_vec());
    montar_entradas(
        &manifesto_fixo(),
        &projeto_completo(),
        Some(PNG),
        &recursos,
        &std::collections::BTreeMap::new(),
    )
    .unwrap()
}

/// Posições de todas as ocorrências de `agulha`.
fn achar(palheiro: &[u8], agulha: &[u8]) -> Vec<usize> {
    palheiro
        .windows(agulha.len())
        .enumerate()
        .filter(|(_, j)| *j == agulha)
        .map(|(i, _)| i)
        .collect()
}

/// Troca todas as ocorrências (mesmo tamanho): o nome aparece no cabeçalho local e no
/// diretório central.
fn trocar_nome(bytes: &mut [u8], de: &[u8], para: &[u8]) {
    assert_eq!(de.len(), para.len());
    let posicoes = achar(bytes, de);
    assert!(posicoes.len() >= 2, "o nome deveria aparecer duas vezes");
    for p in posicoes {
        bytes[p..p + de.len()].copy_from_slice(para);
    }
}

/// Início (posição da assinatura) do cabeçalho local e do central da entrada de nome dado.
fn cabecalhos(bytes: &[u8], nome: &str) -> (usize, usize) {
    let n = nome.as_bytes();
    let locais = achar(bytes, b"PK\x03\x04");
    let centrais = achar(bytes, b"PK\x01\x02");
    let local = *locais
        .iter()
        .find(|&&p| &bytes[p + 30..p + 30 + n.len()] == n)
        .unwrap();
    let central = *centrais
        .iter()
        .find(|&&p| &bytes[p + 46..p + 46 + n.len()] == n)
        .unwrap();
    (local, central)
}

fn escrever_u16(bytes: &mut [u8], pos: usize, v: u16) {
    bytes[pos..pos + 2].copy_from_slice(&v.to_le_bytes());
}
fn escrever_u32(bytes: &mut [u8], pos: usize, v: u32) {
    bytes[pos..pos + 4].copy_from_slice(&v.to_le_bytes());
}

#[test]
fn ida_e_volta_na_mesma_ordem() {
    let entradas = entradas_do_pacote();
    let bytes = escrever(&entradas);
    assert_eq!(&bytes[..4], b"PK\x03\x04");
    assert_eq!(ler(&bytes, &Limites::default()).unwrap(), entradas);
}

#[test]
fn pacote_completo_ida_e_volta_pelo_zip() {
    let entradas = entradas_do_pacote();
    let lidas = ler(&escrever(&entradas), &Limites::default()).unwrap();
    let pacote = Pacote::de_entradas(lidas, &Limites::default()).unwrap();
    assert_eq!(pacote.projeto, projeto_completo());
    assert_eq!(pacote.manifesto, manifesto_fixo());
    assert_eq!(pacote.miniatura.as_deref(), Some(PNG));
}

#[test]
fn saida_e_deterministica_e_sem_campos_variaveis() {
    let entradas = entradas_do_pacote();
    let a = escrever(&entradas);
    std::thread::sleep(std::time::Duration::from_millis(1100));
    let b = escrever(&entradas);
    assert_eq!(
        a, b,
        "mesmas entradas, mesmos bytes (mesmo com o relógio andando)"
    );
    // Pelo pacote: mesmo projeto e mesmo manifesto.
    let p = Pacote {
        manifesto: manifesto_fixo(),
        projeto: projeto_completo(),
        miniatura: Some(PNG.to_vec()),
        recursos: Default::default(),
        recursos_corrompidos: Vec::new(),
        laudos: std::collections::BTreeMap::new(),
    };
    assert_eq!(
        escrever(&p.para_entradas().unwrap()),
        escrever(&p.clone().para_entradas().unwrap())
    );

    // O que está gravado: data fixa, sem comentário, UTF-8, método por tipo.
    let mut zip = ZipArchive::new(Cursor::new(&a[..])).unwrap();
    assert!(zip.comment().is_empty());
    assert_eq!(zip.len(), entradas.len());
    for (i, esperada) in entradas.iter().enumerate() {
        let f = zip.by_index(i).unwrap();
        let nome = f.name().unwrap().into_owned();
        assert_eq!(nome, esperada.nome, "ordem dada");
        let d = f.last_modified().unwrap();
        assert_eq!(
            (
                d.year(),
                d.month(),
                d.day(),
                d.hour(),
                d.minute(),
                d.second()
            ),
            (1980, 1, 1, 0, 0, 0),
            "{nome}"
        );
        assert!(!f.encrypted());
        let esperado = if nome.ends_with(".json") {
            CompressionMethod::Deflated
        } else {
            CompressionMethod::Stored
        };
        assert_eq!(f.compression(), esperado, "{nome}");
        assert_eq!(f.unix_mode().map(|m| m & 0o777), Some(0o644), "{nome}");
    }
}

#[test]
fn nomes_em_utf8_ida_e_volta() {
    let entradas = vec![entrada("recursos/ação-ü.json", b"{}")];
    let bytes = escrever(&entradas);
    assert_eq!(ler(&bytes, &Limites::default()).unwrap(), entradas);
}

#[test]
fn zip_vazio_abre_como_sem_entradas_e_nao_como_projeto() {
    let bytes = escrever(&[]);
    let entradas = ler(&bytes, &Limites::default()).unwrap();
    assert!(entradas.is_empty());
    assert!(matches!(
        Pacote::de_entradas(entradas, &Limites::default()),
        Err(ErroPacote::NaoEProjeto(MotivoNaoProjeto::ManifestoAusente))
    ));
}

#[test]
fn zip_sem_manifesto_nao_e_projeto() {
    let bytes = escrever(&[entrada("projeto.json", b"{}")]);
    let entradas = ler(&bytes, &Limites::default()).unwrap();
    assert!(matches!(
        Pacote::de_entradas(entradas, &Limites::default()),
        Err(ErroPacote::NaoEProjeto(MotivoNaoProjeto::ManifestoAusente))
    ));
}

#[test]
fn arquivo_que_nao_e_zip_nao_e_projeto() {
    for lixo in [
        &b""[..],
        b"PK",
        b"texto qualquer, nem de longe um zip",
        PNG,
        b"\x7fELF....",
    ] {
        let erro = ler(lixo, &Limites::default()).unwrap_err();
        assert!(
            matches!(erro, ErroPacote::NaoEProjeto(MotivoNaoProjeto::NaoEZip)),
            "{lixo:?}: {erro:?}"
        );
    }
    // Com prefixo antes de um ZIP de verdade (executável, polígloto): também não.
    let mut com_prefixo = b"MZ-prefixo".to_vec();
    com_prefixo.extend(escrever(&entradas_do_pacote()));
    assert!(matches!(
        ler(&com_prefixo, &Limites::default()),
        Err(ErroPacote::NaoEProjeto(MotivoNaoProjeto::NaoEZip))
    ));
}

#[test]
fn arquivo_truncado_em_qualquer_ponto_da_erro_sem_panico() {
    let bytes = escrever(&entradas_do_pacote());
    for corte in 0..bytes.len() {
        let erro = ler(&bytes[..corte], &Limites::default())
            .expect_err(&format!("cortado em {corte} de {}", bytes.len()));
        assert!(
            matches!(
                erro,
                ErroPacote::NaoEProjeto(MotivoNaoProjeto::NaoEZip)
                    | ErroPacote::ConteinerInvalido { .. }
            ),
            "corte {corte}: {erro:?}"
        );
    }
}

/// Posição e tamanho dos dados (já gravados) da entrada de nome dado.
fn dados_da_entrada(bytes: &[u8], nome: &str) -> (usize, usize) {
    let mut zip = ZipArchive::new(Cursor::new(bytes)).unwrap();
    let f = zip.by_name(nome).unwrap();
    (
        f.data_start().unwrap() as usize,
        f.compressed_size() as usize,
    )
}

#[test]
fn byte_trocado_no_meio_da_entrada_e_pego_pelo_crc() {
    let bytes = escrever(&entradas_do_pacote());
    for nome in [
        "miniatura.png",
        "projeto.json",
        &format!("recursos/{HASH_GLB}"),
    ] {
        let (inicio, tamanho) = dados_da_entrada(&bytes, nome);
        assert!(tamanho > 4, "{nome}");
        let mut estragado = bytes.clone();
        estragado[inicio + tamanho / 2] ^= 0x01;
        let erro = ler(&estragado, &Limites::default()).unwrap_err();
        assert!(
            matches!(erro, ErroPacote::ConteinerInvalido { .. }),
            "{nome}: {erro:?}"
        );
    }
}

#[test]
fn bomba_de_descompressao_para_no_limite() {
    // 8 MiB de zeros viram uns 8 KiB: o arquivo é pequeno, o conteúdo não.
    let zeros = vec![0u8; 8 << 20];
    let bytes = escrever(&[entrada("miniatura.json", &zeros)]);
    assert!(bytes.len() < 100_000, "{}", bytes.len());
    let limites = Limites {
        max_entrada: 1 << 20,
        ..Limites::default()
    };
    let erro = ler(&bytes, &limites).unwrap_err();
    assert!(
        matches!(&erro, ErroPacote::EntradaGrande { nome, limite } if nome == "miniatura.json" && *limite == 1 << 20),
        "{erro:?}"
    );
    // Sem passar do limite de cada uma, mas passando do total.
    let meia = vec![0u8; 600 << 10];
    let bytes = escrever(&[entrada("a.json", &meia), entrada("b.json", &meia)]);
    let limites = Limites {
        max_total: 1 << 20,
        ..Limites::default()
    };
    assert!(matches!(
        ler(&bytes, &limites),
        Err(ErroPacote::PacoteGrande { limite }) if limite == 1 << 20
    ));
}

#[test]
fn tamanho_declarado_que_mente_para_menos_nao_engana() {
    let zeros = vec![0u8; 100 << 10];
    let mut bytes = escrever(&[entrada("a.json", &zeros)]);
    let (local, central) = cabecalhos(&bytes, "a.json");
    // Tamanho descompactado declarado: 10 bytes, nos dois cabeçalhos.
    escrever_u32(&mut bytes, local + 22, 10);
    escrever_u32(&mut bytes, central + 24, 10);
    let limites = Limites {
        max_entrada: 1 << 20,
        ..Limites::default()
    };
    let erro = ler(&bytes, &limites).unwrap_err();
    assert!(
        matches!(erro, ErroPacote::ConteinerInvalido { .. }),
        "{erro:?}"
    );
}

#[test]
fn tamanho_declarado_gigante_e_recusado_sem_ler() {
    let mut bytes = escrever(&[entrada("a.json", b"{}")]);
    let (local, central) = cabecalhos(&bytes, "a.json");
    escrever_u32(&mut bytes, local + 22, u32::MAX - 1);
    escrever_u32(&mut bytes, central + 24, u32::MAX - 1);
    assert!(matches!(
        ler(&bytes, &Limites::default()),
        Err(ErroPacote::EntradaGrande { .. })
    ));
}

#[test]
fn entradas_demais() {
    let bytes = escrever(&[
        entrada("a.json", b"1"),
        entrada("b.json", b"2"),
        entrada("c.json", b"3"),
    ]);
    let limites = Limites {
        max_entradas: 2,
        ..Limites::default()
    };
    assert!(matches!(
        ler(&bytes, &limites),
        Err(ErroPacote::EntradasDemais { limite: 2 })
    ));
}

#[test]
fn nome_com_ponto_ponto_e_recusado() {
    let mut bytes = escrever(&[entrada("xx/evil", b"1")]);
    trocar_nome(&mut bytes, b"xx/evil", b"../evil");
    let erro = ler(&bytes, &Limites::default()).unwrap_err();
    assert!(
        matches!(&erro, ErroPacote::NomeInvalido { nome } if nome == "../evil"),
        "{erro:?}"
    );
    // Absoluto e com barra invertida.
    for (de, para) in [
        (&b"xx/evil"[..], &b"/x/evil"[..]),
        (b"xx/evil", b"xx\\evil"),
    ] {
        let mut bytes = escrever(&[entrada("xx/evil", b"1")]);
        trocar_nome(&mut bytes, de, para);
        assert!(matches!(
            ler(&bytes, &Limites::default()),
            Err(ErroPacote::NomeInvalido { .. })
        ));
    }
}

#[test]
fn nome_que_nao_e_utf8_e_recusado() {
    let mut bytes = escrever(&[entrada("abc", b"1")]);
    trocar_nome(&mut bytes, b"abc", &[0xff, 0xfe, 0xfd]);
    assert!(matches!(
        ler(&bytes, &Limites::default()),
        Err(ErroPacote::ConteinerInvalido { .. })
    ));
}

#[test]
fn entrada_duplicada_e_recusada() {
    let mut bytes = escrever(&[entrada("a.json", b"1"), entrada("b.json", b"2")]);
    trocar_nome(&mut bytes, b"b.json", b"a.json");
    let erro = ler(&bytes, &Limites::default()).unwrap_err();
    assert!(
        matches!(erro, ErroPacote::ConteinerInvalido { .. }),
        "{erro:?}"
    );
}

#[test]
fn cabecalho_local_diferente_do_central_e_recusado() {
    let mut bytes = escrever(&[entrada("a.json", b"1")]);
    // Só o nome do cabeçalho local (a primeira ocorrência).
    let p = achar(&bytes, b"a.json")[0];
    bytes[p] = b'b';
    let erro = ler(&bytes, &Limites::default()).unwrap_err();
    assert!(
        matches!(erro, ErroPacote::ConteinerInvalido { .. }),
        "{erro:?}"
    );
}

#[test]
fn link_simbolico_e_recusado() {
    let opcoes = SimpleFileOptions::default();
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    zip.add_symlink("atalho", "/etc/passwd", opcoes).unwrap();
    let bytes = zip.finish().unwrap().into_inner();
    let erro = ler(&bytes, &Limites::default()).unwrap_err();
    assert!(
        matches!(
            &erro,
            ErroPacote::EntradaNaoSuportada { nome, motivo: MotivoEntradaNaoSuportada::LinkSimbolico }
                if nome == "atalho"
        ),
        "{erro:?}"
    );
}

/// Um `.axarq` recompactado pelo Windows (entradas de diretório) ou pelo macOS (`__MACOSX/`)
/// continua abrindo: diretórios e tudo sob `__MACOSX/` são ignorados.
#[test]
fn diretorios_e_macosx_sao_ignorados_e_o_resto_le() {
    let opcoes = SimpleFileOptions::default();
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    zip.add_directory("desenhos/", opcoes).unwrap();
    zip.start_file("manifesto.json", opcoes).unwrap();
    std::io::Write::write_all(&mut zip, b"{}").unwrap();
    zip.add_directory("recursos/", opcoes).unwrap();
    zip.add_directory("__MACOSX/", opcoes).unwrap();
    zip.start_file("__MACOSX/._manifesto.json", opcoes).unwrap();
    std::io::Write::write_all(&mut zip, b"lixo do macos").unwrap();
    zip.start_file("recursos/x.png", opcoes).unwrap();
    std::io::Write::write_all(&mut zip, b"png").unwrap();
    let bytes = zip.finish().unwrap().into_inner();
    let lidas = ler(&bytes, &Limites::default()).unwrap();
    assert_eq!(
        lidas,
        vec![
            entrada("manifesto.json", b"{}"),
            entrada("recursos/x.png", b"png")
        ]
    );
}

#[test]
fn arquivo_maior_que_o_limite_nem_abre_o_diretorio_central() {
    let limites = Limites {
        max_total: 0,
        max_entradas: 0,
        ..Limites::default()
    };
    assert_eq!(limites.max_arquivo(), 4 << 20);
    let erro = ler(&vec![0u8; (4 << 20) + 1], &limites).unwrap_err();
    assert!(
        matches!(erro, ErroPacote::ArquivoGrande { tamanho, limite } if tamanho == (4 << 20) + 1 && limite == 4 << 20),
        "{erro:?}"
    );
    // No limite exato passa pela conferência (e então falha por não ser ZIP).
    let erro = ler(&vec![0u8; 4 << 20], &limites).unwrap_err();
    assert!(matches!(erro, ErroPacote::NaoEProjeto(_)), "{erro:?}");
    // O padrão: o total de 1 GiB, mais a folga.
    assert_eq!(
        Limites::default().max_arquivo(),
        (1 << 30) + (1 << 26) + (4 << 20) + 10_000 * 1024
    );
}

/// Zip com dois recursos armazenados; devolve os bytes e a posição do conteúdo do primeiro.
fn zip_com_dois_recursos() -> (Vec<u8>, usize) {
    let entradas = [
        entrada("manifesto.json", b"{\"a\": 1}"),
        entrada("projeto.json", b"{\"b\": 2}"),
        entrada("recursos/a.png", b"conteudo-do-recurso-um"),
        entrada("recursos/b.png", b"conteudo-do-recurso-dois"),
    ];
    let bytes = escrever(&entradas);
    let pos = achar(&bytes, b"conteudo-do-recurso-um")[0];
    (bytes, pos)
}

/// Achado 9: depois de um erro de CRC numa entrada de recurso, o contêiner segue para a
/// próxima entrada (a leitura estrita continua falhando).
#[test]
fn crc_errado_num_recurso_na_leitura_tolerante_anota_e_segue_na_proxima_entrada() {
    let (mut bytes, pos) = zip_com_dois_recursos();
    bytes[pos + 3] ^= 0x01;
    assert!(matches!(
        ler(&bytes, &Limites::default()),
        Err(ErroPacote::ConteinerInvalido { .. })
    ));
    let lidas = ConteinerZip
        .ler_tolerante(&mut Cursor::new(&bytes), &Limites::default())
        .unwrap();
    assert_eq!(lidas.recursos_corrompidos, ["recursos/a.png"]);
    assert_eq!(
        lidas.entradas,
        vec![
            entrada("manifesto.json", b"{\"a\": 1}"),
            entrada("projeto.json", b"{\"b\": 2}"),
            entrada("recursos/b.png", b"conteudo-do-recurso-dois"),
        ],
        "a entrada seguinte à estragada foi lida inteira"
    );
}

#[test]
fn crc_errado_em_json_continua_fatal_mesmo_na_leitura_tolerante() {
    let entradas = [
        entrada("manifesto.json", b"{\"a\": 1}"),
        entrada("projeto.json", b"{\"b\": 22}"),
    ];
    let mut bytes = escrever(&entradas);
    // Dentro do conteúdo do `projeto.json` (deflate: o dado fica depois do cabeçalho local).
    let (local, _) = cabecalhos(&bytes, "projeto.json");
    let dado = local + 30 + "projeto.json".len();
    bytes[dado + 1] ^= 0x55;
    let erro = ConteinerZip
        .ler_tolerante(&mut Cursor::new(&bytes), &Limites::default())
        .unwrap_err();
    assert!(
        matches!(erro, ErroPacote::ConteinerInvalido { .. }),
        "{erro:?}"
    );
}

#[test]
fn ler_manifesto_le_so_a_entrada_do_manifesto() {
    let (mut bytes, pos) = zip_com_dois_recursos();
    bytes[pos] ^= 0x01; // um recurso estragado não atrapalha
    let lido = ConteinerZip
        .ler_manifesto(&mut Cursor::new(&bytes), &Limites::default())
        .unwrap();
    assert_eq!(lido, b"{\"a\": 1}");
    // Sem manifesto: erro tipado.
    let sem = escrever(&[entrada("projeto.json", b"{}")]);
    assert!(matches!(
        ConteinerZip.ler_manifesto(&mut Cursor::new(&sem), &Limites::default()),
        Err(ErroPacote::NaoEProjeto(MotivoNaoProjeto::ManifestoAusente))
    ));
    // Nem ZIP.
    assert!(matches!(
        ConteinerZip.ler_manifesto(&mut Cursor::new(b"nada"), &Limites::default()),
        Err(ErroPacote::NaoEProjeto(MotivoNaoProjeto::NaoEZip))
    ));
}

#[test]
fn entrada_cifrada_e_recusada() {
    let mut bytes = escrever(&[entrada("a.json", b"segredo")]);
    let (local, central) = cabecalhos(&bytes, "a.json");
    // Bit 0 das flags de uso geral: "cifrada".
    bytes[local + 6] |= 1;
    bytes[central + 8] |= 1;
    let erro = ler(&bytes, &Limites::default()).unwrap_err();
    assert!(
        matches!(
            &erro,
            ErroPacote::EntradaNaoSuportada {
                motivo: MotivoEntradaNaoSuportada::Cifrada,
                ..
            }
        ),
        "{erro:?}"
    );
}

#[test]
fn metodo_de_compressao_desconhecido_e_recusado() {
    for metodo in [12u16, 14, 93, 99] {
        let mut bytes = escrever(&[entrada("a.json", b"{\"a\":1}")]);
        let (local, central) = cabecalhos(&bytes, "a.json");
        escrever_u16(&mut bytes, local + 8, metodo);
        escrever_u16(&mut bytes, central + 10, metodo);
        let erro = ler(&bytes, &Limites::default()).unwrap_err();
        assert!(
            matches!(
                &erro,
                ErroPacote::EntradaNaoSuportada {
                    motivo: MotivoEntradaNaoSuportada::Compressao { .. },
                    ..
                }
            ) || matches!(&erro, ErroPacote::ConteinerInvalido { .. }),
            "método {metodo}: {erro:?}"
        );
    }
}

#[test]
fn configuracao_padrao_usa_o_zip_e_o_documento_grava_zip_de_verdade() {
    assert!(format!("{:?}", Configuracao::padrao().conteiner).contains("ConteinerZip"));
    assert!(format!("{:?}", Configuracao::default().conteiner).contains("ConteinerZip"));

    let pasta = PastaTemp::nova("zip");
    let relogio = RelogioFalso::novo();
    let mut cfg = configuracao(&relogio);
    cfg.conteiner = std::sync::Arc::new(ConteinerZip);
    let p = projeto_completo();
    let caminho = pasta.caminho("obra.axarq");
    criar_arquivo(&caminho, &p, cfg.clone());

    let bytes = std::fs::read(&caminho).unwrap();
    assert_eq!(&bytes[..4], b"PK\x03\x04");
    let a = aberto(Documento::abrir(&caminho, cfg).unwrap());
    assert_eq!(a.projeto, p);
}

/// Achado 19: o teto da soma dos JSON vale já na leitura do ZIP.
#[test]
fn soma_dos_json_passa_do_limite_ja_na_leitura() {
    let bytes = escrever(&[
        entrada("manifesto.json", b"{\"a\": 1}"),
        entrada("projeto.json", b"{\"b\": 22}"),
        entrada("recursos/a.png", &[7u8; 5000]),
    ]);
    let juntos = 8 + 9;
    let limites = Limites {
        max_total_json: juntos - 1,
        ..Limites::default()
    };
    let erro = ler(&bytes, &limites).unwrap_err();
    assert!(
        matches!(erro, ErroPacote::JsonGrande { limite } if limite == juntos - 1),
        "{erro:?}"
    );
    // No limite exato passa (e o recurso, de 5000 bytes, não conta como JSON).
    let limites = Limites {
        max_total_json: juntos,
        ..Limites::default()
    };
    assert_eq!(ler(&bytes, &limites).unwrap().len(), 3);
}

/// Um `.skp` no cabeçalho VFF, com uma entrada ZIP por dentro cujo método de compressão no
/// cabeçalho local é `metodo` (8 é deflate).
fn skp_vff(metodo: u16) -> Vec<u8> {
    let mut v = vec![0xFF, 0xFE, 0xFF, 0x0E];
    v.extend(std::iter::repeat_n(0x11, 61));
    v.extend_from_slice(b"PK\x03\x04");
    v.extend_from_slice(&20u16.to_le_bytes()); // versão
    v.extend_from_slice(&0u16.to_le_bytes()); // flags
    v.extend_from_slice(&metodo.to_le_bytes());
    v.extend_from_slice(&[0; 20]); // hora, data, CRC, tamanhos, nome e extra zerados
    v.extend_from_slice(b"resto do ZIP");
    v
}

/// Método de compressão com que a entrada de nome dado foi gravada.
fn metodo_da_entrada(bytes: &[u8], nome: &str) -> CompressionMethod {
    let mut zip = ZipArchive::new(Cursor::new(bytes)).unwrap();
    let f = zip.by_name(nome).unwrap();
    f.compression()
}

#[test]
fn skp_com_zip_por_dentro_sai_sem_compressao() {
    let bytes = escrever(&[entrada("recursos/abc.skp", &skp_vff(8))]);
    assert_eq!(
        metodo_da_entrada(&bytes, "recursos/abc.skp"),
        CompressionMethod::Stored
    );
}

#[test]
fn skp_classico_sem_zip_por_dentro_continua_sendo_comprimido() {
    let classico: Vec<u8> = [0xFF, 0xFE, 0xFF, 0x0E]
        .into_iter()
        .chain(std::iter::repeat_n(b'a', 8000))
        .collect();
    let bytes = escrever(&[entrada("recursos/abc.skp", &classico)]);
    assert_eq!(
        metodo_da_entrada(&bytes, "recursos/abc.skp"),
        CompressionMethod::Deflated
    );
}

#[test]
fn skp_vff_com_metodo_zero_continua_sendo_comprimido() {
    let bytes = escrever(&[entrada("recursos/abc.skp", &skp_vff(0))]);
    assert_eq!(
        metodo_da_entrada(&bytes, "recursos/abc.skp"),
        CompressionMethod::Deflated
    );
}

#[test]
fn conteudo_vff_com_extensao_qualquer_sai_sem_compressao() {
    let bytes = escrever(&[entrada("recursos/abc.dat", &skp_vff(8))]);
    assert_eq!(
        metodo_da_entrada(&bytes, "recursos/abc.dat"),
        CompressionMethod::Stored
    );
}

#[test]
fn conteudo_curto_ou_com_pk_no_fim_nao_da_panico_e_volta_igual() {
    let cabecalho = [0xFF, 0xFE, 0xFF, 0x0E, b'P', b'K', 3, 4, 0, 0, 0, 0];
    let mut casos: Vec<Vec<u8>> = (0..=12)
        .map(|n| cabecalho.into_iter().take(n).collect())
        .collect();
    let mut pk_no_fim = vec![0xFF, 0xFE, 0xFF, 0x0E];
    pk_no_fim.extend(std::iter::repeat_n(0x11, 60));
    pk_no_fim.extend_from_slice(b"PK\x03\x04");
    casos.push(pk_no_fim);
    casos.push(skp_vff(8));
    casos.push(skp_vff(0));
    for conteudo in casos {
        let entradas = vec![entrada("recursos/abc.skp", &conteudo)];
        let bytes = escrever(&entradas);
        assert_eq!(
            ler(&bytes, &Limites::default()).unwrap(),
            entradas,
            "conteúdo de {} bytes",
            conteudo.len()
        );
    }
}

/// Cabeçalho local de uma entrada ZIP com o método de compressão `metodo` (0 guardado, 8 deflate).
fn cabecalho_local(metodo: u16) -> Vec<u8> {
    let mut v = b"PK\x03\x04".to_vec();
    v.extend_from_slice(&20u16.to_le_bytes()); // versão
    v.extend_from_slice(&0u16.to_le_bytes()); // flags
    v.extend_from_slice(&metodo.to_le_bytes());
    v.extend_from_slice(&[0; 20]); // hora, data, CRC, tamanhos, nome e extra zerados
    v
}

#[test]
fn skp_com_zip_deflated_so_depois_da_janela_sai_comprimido() {
    // A busca olha só os primeiros 4096 bytes: um ZIP que começa no byte 4096 não entra nela.
    let mut conteudo = vec![0xFF, 0xFE, 0xFF, 0x0E];
    conteudo.resize(4096, 0x11);
    conteudo.extend(cabecalho_local(8));
    let bytes = escrever(&[entrada("recursos/abc.skp", &conteudo)]);
    assert_eq!(
        metodo_da_entrada(&bytes, "recursos/abc.skp"),
        CompressionMethod::Deflated
    );
}

#[test]
fn skp_com_entrada_guardada_e_depois_deflate_dentro_da_janela_sai_sem_compressao() {
    let mut conteudo = vec![0xFF, 0xFE, 0xFF, 0x0E];
    conteudo.extend(std::iter::repeat_n(0x11, 61));
    conteudo.extend(cabecalho_local(0));
    conteudo.extend(cabecalho_local(8));
    let bytes = escrever(&[entrada("recursos/abc.skp", &conteudo)]);
    assert_eq!(
        metodo_da_entrada(&bytes, "recursos/abc.skp"),
        CompressionMethod::Stored
    );
}
