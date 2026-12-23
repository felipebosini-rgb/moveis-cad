//! Acervo de teste para as telas e a aparência (só nos testes e nas capturas): imagens coloridas
//! simples geradas aqui, com o manifesto e os textos de licença de verdade. O manifesto passa na
//! validação do pacote `acervo`; os arquivos têm o tamanho e o sha256 que ele diz. O JSON sai de
//! `format!` porque o programa não depende de `serde_json` (e não vai depender só para teste).

use std::fs;
use std::path::Path;

use acervo::{Acervos, sha256_hex};
use vista3d::exportacao::png::{FormatoPng, codificar_png};

/// PNG colorido de `largura` x `altura`, em quadriculado da cor e de uma versão mais escura dela.
pub fn imagem_colorida(largura: u32, altura: u32, cor: [u8; 3]) -> Vec<u8> {
    let escura = [cor[0] / 2, cor[1] / 2, cor[2] / 2];
    let mut dados = Vec::with_capacity((largura * altura * 3) as usize);
    for y in 0..altura {
        for x in 0..largura {
            let quadro = (x / 8 + y / 8) % 2 == 0;
            dados.extend_from_slice(if quadro { &cor } else { &escura });
        }
    }
    codificar_png(largura, altura, &dados, FormatoPng::Rgb8Srgb, &[]).expect("PNG de teste")
}

/// Um arquivo do acervo de teste: o caminho (com `/`), o papel e os bytes.
struct Arquivo {
    caminho: &'static str,
    papel: &'static str,
    bytes: Vec<u8>,
}

/// O registro de um arquivo no manifesto (caminho, papel, sha256 e tamanho), em JSON.
fn registro(arquivos: &[Arquivo], caminho: &str) -> String {
    let a = arquivos
        .iter()
        .find(|a| a.caminho == caminho)
        .expect("o arquivo existe");
    format!(
        r#"{{"caminho":"{}","papel":"{}","sha256":"{}","bytes":{}}}"#,
        a.caminho,
        a.papel,
        sha256_hex(&a.bytes),
        a.bytes.len()
    )
}

/// Um item do manifesto em JSON. `extra` leva os campos opcionais (`tamanho_mm`, `valores`,
/// `aviso`), já com a vírgula inicial quando houver.
#[allow(clippy::too_many_arguments)]
pub(crate) fn item(
    id: &str,
    revisao: u32,
    nome: &str,
    categoria: &str,
    fonte: &str,
    licenca: &str,
    arquivos: &[String],
    extra: &str,
) -> String {
    format!(
        r#"{{"id":"{id}","revisao":{revisao},"nome":"{nome}","categoria":"{categoria}","fonte":"{fonte}","url":"https://exemplo.invalido/{id}","autor":"{fonte}","licenca":"{licenca}","obtido_em":"2026-12-05","arquivos":[{}],"alterado":"sem alteração"{extra}}}"#,
        arquivos.join(",")
    )
}

/// Monta o acervo de teste na `pasta` e o abre. Itens: madeira (cor, relevo e rugosidade), pedra
/// (cor e miniatura própria), metal, tecido (Apache-2.0, com aviso), piso, parede, vidro, plástico,
/// um céu e um objeto.
pub fn montar_acervo_de_teste(pasta: &Path) -> Acervos {
    for dir in ["materiais", "ceus", "objetos", "LICENCAS"] {
        fs::create_dir_all(pasta.join(dir)).expect("cria a pasta do acervo de teste");
    }
    fs::write(
        pasta.join("LICENCAS/CC0-1.0.txt"),
        include_bytes!("../../../acervo/LICENCAS/CC0-1.0.txt"),
    )
    .unwrap();
    fs::write(
        pasta.join("LICENCAS/Apache-2.0.txt"),
        include_bytes!("../../../acervo/LICENCAS/Apache-2.0.txt"),
    )
    .unwrap();
    fs::write(
        pasta.join("LICENCAS/AMD-aviso.txt"),
        "Aviso de teste (Apache-2.0): este texto só existe no acervo de teste.\n",
    )
    .unwrap();

    let arquivos = [
        Arquivo {
            caminho: "materiais/Wood049_cor.png",
            papel: "cor",
            bytes: imagem_colorida(64, 64, [150, 100, 60]),
        },
        Arquivo {
            caminho: "materiais/Wood049_relevo.png",
            papel: "relevo",
            bytes: imagem_colorida(32, 32, [128, 128, 255]),
        },
        Arquivo {
            caminho: "materiais/Wood049_rugosidade.png",
            papel: "rugosidade",
            bytes: imagem_colorida(32, 32, [200, 200, 200]),
        },
        Arquivo {
            caminho: "materiais/Stone001_cor.png",
            papel: "cor",
            bytes: imagem_colorida(64, 64, [120, 120, 130]),
        },
        Arquivo {
            caminho: "materiais/Stone001_miniatura.png",
            papel: "miniatura",
            bytes: imagem_colorida(32, 32, [140, 140, 150]),
        },
        Arquivo {
            caminho: "materiais/Metal034_cor.png",
            papel: "cor",
            bytes: imagem_colorida(64, 64, [170, 175, 180]),
        },
        Arquivo {
            caminho: "materiais/Tecido01_cor.png",
            papel: "cor",
            bytes: imagem_colorida(64, 64, [90, 120, 150]),
        },
        Arquivo {
            caminho: "materiais/Piso01_cor.png",
            papel: "cor",
            bytes: imagem_colorida(64, 64, [210, 200, 180]),
        },
        Arquivo {
            caminho: "materiais/Parede01_cor.png",
            papel: "cor",
            bytes: imagem_colorida(64, 64, [240, 236, 228]),
        },
        Arquivo {
            caminho: "materiais/Vidro01_cor.png",
            papel: "cor",
            bytes: imagem_colorida(64, 64, [180, 210, 220]),
        },
        Arquivo {
            caminho: "materiais/Plastico01_cor.png",
            papel: "cor",
            bytes: imagem_colorida(64, 64, [60, 110, 170]),
        },
        Arquivo {
            caminho: "ceus/quarry_01.hdr",
            papel: "ceu",
            bytes: b"HDR de teste".to_vec(),
        },
        Arquivo {
            caminho: "objetos/Cadeira01.glb",
            papel: "objeto",
            bytes: b"glTF de teste".to_vec(),
        },
        Arquivo {
            caminho: "objetos/Mesa01.glb",
            papel: "objeto",
            bytes: b"glTF de teste".to_vec(),
        },
        Arquivo {
            caminho: "objetos/Vaso01.glb",
            papel: "objeto",
            bytes: b"glTF de teste".to_vec(),
        },
    ];
    for a in &arquivos {
        fs::write(pasta.join(a.caminho), &a.bytes).expect("grava o arquivo de teste");
    }
    let um = |caminho: &str| vec![registro(&arquivos, caminho)];
    let tres = |a: &str, b: &str, c: &str| {
        vec![
            registro(&arquivos, a),
            registro(&arquivos, b),
            registro(&arquivos, c),
        ]
    };

    let itens = [
        item(
            "ambientcg/Wood049",
            2,
            "Carvalho de teste",
            "madeira",
            "ambientCG",
            "CC0-1.0",
            &tres(
                "materiais/Wood049_cor.png",
                "materiais/Wood049_relevo.png",
                "materiais/Wood049_rugosidade.png",
            ),
            r#","tamanho_mm":[2750.0,1850.0],"valores":{"rugosidade":0.4,"metal":0.0}"#,
        ),
        item(
            "ambientcg/Stone001",
            1,
            "Pedra de teste",
            "pedra",
            "ambientCG",
            "CC0-1.0",
            &[
                registro(&arquivos, "materiais/Stone001_cor.png"),
                registro(&arquivos, "materiais/Stone001_miniatura.png"),
            ],
            r#","tamanho_mm":[600.0,600.0]"#,
        ),
        item(
            "ambientcg/Metal034",
            1,
            "Metal escovado de teste",
            "metal",
            "ambientCG",
            "CC0-1.0",
            &um("materiais/Metal034_cor.png"),
            r#","tamanho_mm":[600.0,600.0],"valores":{"metal":1.0}"#,
        ),
        item(
            "amd-gpuopen/Tecido01",
            1,
            "Tecido de teste",
            "tecido",
            "AMD GPUOpen",
            "Apache-2.0",
            &um("materiais/Tecido01_cor.png"),
            r#","aviso":"LICENCAS/AMD-aviso.txt","tamanho_mm":[1000.0,1000.0]"#,
        ),
        item(
            "kenney/Piso01",
            1,
            "Piso claro de teste",
            "piso",
            "Kenney",
            "CC0-1.0",
            &um("materiais/Piso01_cor.png"),
            r#","tamanho_mm":[300.0,300.0]"#,
        ),
        item(
            "kenney/Parede01",
            1,
            "Parede branca de teste",
            "parede",
            "Kenney",
            "CC0-1.0",
            &um("materiais/Parede01_cor.png"),
            r#","tamanho_mm":[600.0,600.0]"#,
        ),
        item(
            "ambientcg/Vidro01",
            1,
            "Vidro de teste",
            "vidro",
            "ambientCG",
            "CC0-1.0",
            &um("materiais/Vidro01_cor.png"),
            r#","tamanho_mm":[600.0,600.0],"valores":{"transparencia":0.8}"#,
        ),
        item(
            "quaternius/Plastico01",
            1,
            "Plástico azul de teste",
            "plastico",
            "Quaternius",
            "CC0-1.0",
            &um("materiais/Plastico01_cor.png"),
            r#","tamanho_mm":[600.0,600.0]"#,
        ),
        item(
            "polyhaven/quarry_01",
            1,
            "Pedreira de teste",
            "ceu",
            "Poly Haven",
            "CC0-1.0",
            &um("ceus/quarry_01.hdr"),
            "",
        ),
        item(
            "quaternius/Cadeira01",
            1,
            "Cadeira de teste",
            "objeto",
            "Quaternius",
            "CC0-1.0",
            &um("objetos/Cadeira01.glb"),
            r#","subcategoria":"cadeira","apoio":"chao","medida_mm":[450.0,500.0,900.0]"#,
        ),
        item(
            "quaternius/Mesa01",
            1,
            "Mesa de centro redonda de teste",
            "objeto",
            "Quaternius",
            "CC0-1.0",
            &um("objetos/Mesa01.glb"),
            r#","subcategoria":"mesa","apoio":"chao","medida_mm":[1200.0,1200.0,450.0]"#,
        ),
        item(
            "quaternius/Vaso01",
            1,
            "Vaso de teste",
            "objeto",
            "Quaternius",
            "CC0-1.0",
            &um("objetos/Vaso01.glb"),
            "",
        ),
    ];
    let manifesto = format!(
        r#"{{"formato":1,"versao":"acervo-v1","itens":[{}]}}"#,
        itens.join(",")
    );
    fs::write(pasta.join("acervo.json"), manifesto).unwrap();
    Acervos::abrir_um(pasta).expect("o acervo de teste abre")
}

/// Um acervo de teste só com céus (PR 4): cada `(id, nome, bytes)` vira um item de categoria `ceu`, com
/// o arquivo `ceus/<última parte do id>.hdr` (papel `ceu`, sha256 e tamanho conferidos). Os textos de
/// licença entram como em `montar_acervo_de_teste`, para o acervo abrir.
pub fn montar_acervo_com_ceus(pasta: &Path, ceus: &[(&str, &str, Vec<u8>)]) -> Acervos {
    for dir in ["ceus", "LICENCAS"] {
        fs::create_dir_all(pasta.join(dir)).expect("cria a pasta do acervo de teste");
    }
    fs::write(
        pasta.join("LICENCAS/CC0-1.0.txt"),
        include_bytes!("../../../acervo/LICENCAS/CC0-1.0.txt"),
    )
    .unwrap();
    fs::write(
        pasta.join("LICENCAS/Apache-2.0.txt"),
        include_bytes!("../../../acervo/LICENCAS/Apache-2.0.txt"),
    )
    .unwrap();
    let itens: Vec<String> = ceus
        .iter()
        .map(|(id, nome, bytes)| {
            let nome_do_arquivo = id.rsplit('/').next().unwrap_or(id);
            let caminho = format!("ceus/{nome_do_arquivo}.hdr");
            fs::write(pasta.join(&caminho), bytes).expect("grava o céu de teste");
            let registro = format!(
                r#"{{"caminho":"{caminho}","papel":"ceu","sha256":"{}","bytes":{}}}"#,
                sha256_hex(bytes),
                bytes.len()
            );
            item(id, 1, nome, "ceu", "Poly Haven", "CC0-1.0", &[registro], "")
        })
        .collect();
    let manifesto = format!(
        r#"{{"formato":1,"versao":"acervo-v1","itens":[{}]}}"#,
        itens.join(",")
    );
    fs::write(pasta.join("acervo.json"), manifesto).unwrap();
    Acervos::abrir_um(pasta).expect("o acervo de céus de teste abre")
}

/// Pasta temporária única para um teste, apagada ao sair.
pub struct PastaDeTeste(std::path::PathBuf);

impl PastaDeTeste {
    pub fn nova(nome: &str) -> PastaDeTeste {
        use std::sync::atomic::{AtomicU32, Ordering};
        static N: AtomicU32 = AtomicU32::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let caminho = std::env::temp_dir().join(format!(
            "axiordos-acervo-tela-{}-{n}-{nome}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&caminho);
        fs::create_dir_all(&caminho).expect("cria a pasta temporária");
        PastaDeTeste(caminho)
    }

    pub fn caminho(&self) -> &Path {
        &self.0
    }
}

impl Drop for PastaDeTeste {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Gera o acervo de teste numa pasta para as capturas de tela (não roda nos testes comuns):
/// `AXIORDOS_GERAR_ACERVO=<pasta> cargo test -p app gerar_acervo_para_capturas -- --ignored`.
#[test]
#[ignore = "gera o acervo de teste das capturas (ver a doc)"]
fn gerar_acervo_para_capturas() {
    let Some(pasta) = std::env::var_os("AXIORDOS_GERAR_ACERVO").filter(|v| !v.is_empty()) else {
        return;
    };
    montar_acervo_de_teste(Path::new(&pasta));
}

/// Pacote de objetos de teste na `pasta` (`acervo-objetos-v1`, PR 2): dois objetos (um de sofá, um de vaso),
/// cada um com GLB, miniatura, subcategoria, apoio e medida. O GLB é um arquivo de bytes quaisquer (a
/// abertura do pacote não lê o modelo); o que a tela precisa, o manifesto e os arquivos conferidos, está aqui.
pub fn montar_pacote_de_objetos_de_teste(pasta: &Path) -> Acervos {
    for dir in ["objetos", "LICENCAS"] {
        fs::create_dir_all(pasta.join(dir)).expect("cria a pasta do pacote de objetos de teste");
    }
    fs::write(
        pasta.join("LICENCAS/CC0-1.0.txt"),
        include_bytes!("../../../acervo/LICENCAS/CC0-1.0.txt"),
    )
    .unwrap();
    fs::write(
        pasta.join("LICENCAS/Apache-2.0.txt"),
        include_bytes!("../../../acervo/LICENCAS/Apache-2.0.txt"),
    )
    .unwrap();
    let glb_sofa = b"glTF sofa de teste".to_vec();
    let glb_vaso = b"glTF vaso de teste".to_vec();
    let miniatura = imagem_colorida(16, 16, [120, 90, 60]);
    let arquivos = [
        ("objetos/Sofa01.glb", glb_sofa.clone()),
        ("objetos/Sofa01-miniatura.png", miniatura.clone()),
        ("objetos/Vaso02.glb", glb_vaso.clone()),
        ("objetos/Vaso02-miniatura.png", miniatura.clone()),
    ];
    for (caminho, bytes) in &arquivos {
        fs::write(pasta.join(caminho), bytes).unwrap();
    }
    let registro_de = |caminho: &str, papel: &str| {
        let bytes = &arquivos.iter().find(|(c, _)| *c == caminho).unwrap().1;
        format!(
            r#"{{"caminho":"{caminho}","papel":"{papel}","sha256":"{}","bytes":{}}}"#,
            sha256_hex(bytes),
            bytes.len()
        )
    };
    let objeto = |id: &str, nome: &str, sub: &str, glb: &str, miniatura: &str| {
        format!(
            r#"{{"id":"{id}","revisao":1,"nome":"{nome}","categoria":"objeto","fonte":"Poly Haven","url":"https://exemplo.invalido/{id}","autor":"Poly Haven","licenca":"CC0-1.0","obtido_em":"2026-12-20","arquivos":[{},{}],"alterado":"sem alteração","subcategoria":"{sub}","apoio":"chao","medida_mm":[2000.0,900.0,800.0]}}"#,
            registro_de(glb, "objeto"),
            registro_de(miniatura, "miniatura"),
        )
    };
    let itens = [
        objeto(
            "polyhaven/sofa_01",
            "Sofá de teste",
            "sofa",
            "objetos/Sofa01.glb",
            "objetos/Sofa01-miniatura.png",
        ),
        objeto(
            "polyhaven/vaso_02",
            "Vaso de teste",
            "decoracao",
            "objetos/Vaso02.glb",
            "objetos/Vaso02-miniatura.png",
        ),
    ];
    let manifesto = format!(
        r#"{{"formato":1,"versao":"acervo-objetos-v1","itens":[{}]}}"#,
        itens.join(",")
    );
    fs::write(pasta.join("acervo.json"), manifesto).unwrap();
    Acervos::abrir_um(pasta).expect("o pacote de objetos de teste abre")
}

/// Um pacote extra (`acervo-extra/`) de teste: uma cadeira CC BY 4.0 com o crédito completo (autor, título
/// original, link, alterações e aviso do licenciador). Usa o texto oficial da licença do repositório.
pub fn montar_pacote_extra_de_teste(pasta: &Path) -> Acervos {
    for dir in ["objetos", "LICENCAS"] {
        fs::create_dir_all(pasta.join(dir)).expect("cria a pasta do pacote extra de teste");
    }
    fs::write(
        pasta.join("LICENCAS/CC-BY-4.0.txt"),
        include_bytes!("../../../acervo-extra/LICENCAS/CC-BY-4.0.txt"),
    )
    .unwrap();
    let glb = b"glTF cadeira CC BY de teste".to_vec();
    let miniatura = imagem_colorida(16, 16, [90, 110, 80]);
    fs::write(pasta.join("objetos/Cadeira01.glb"), &glb).unwrap();
    fs::write(pasta.join("objetos/Cadeira01-miniatura.png"), &miniatura).unwrap();
    let registro_de = |caminho: &str, papel: &str, bytes: &[u8]| {
        format!(
            r#"{{"caminho":"{caminho}","papel":"{papel}","sha256":"{}","bytes":{}}}"#,
            sha256_hex(bytes),
            bytes.len()
        )
    };
    let item = format!(
        r#"{{"id":"wikimedia/cadeira_cc_by","revisao":1,"nome":"Cadeira CC BY de teste","categoria":"objeto","fonte":"Wikimedia Commons","url":"https://commons.wikimedia.org/wiki/File:Cadeira_teste.glb","autor":"Maria de Teste","licenca":"CC-BY-4.0","titulo_original":"Cadeira original de teste","aviso_do_licenciador":"Copyright 2026 Maria de Teste. Sem garantias.","obtido_em":"2026-12-20","arquivos":[{},{}],"alterado":"redimensionada e exportada em GLB","subcategoria":"cadeira","apoio":"chao","medida_mm":[450.0,500.0,900.0]}}"#,
        registro_de("objetos/Cadeira01.glb", "objeto", &glb),
        registro_de("objetos/Cadeira01-miniatura.png", "miniatura", &miniatura),
    );
    let manifesto = format!(r#"{{"formato":1,"versao":"acervo-extra-v1","itens":[{item}]}}"#);
    fs::write(pasta.join("acervo.json"), manifesto).unwrap();
    Acervos::abrir_com_extra(None, None, Some(pasta))
}
