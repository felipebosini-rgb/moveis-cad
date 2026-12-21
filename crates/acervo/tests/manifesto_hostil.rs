//! Manifestos hostis: cada um é recusado com erro (nunca com pânico), e a mensagem diz o motivo.
//!
//! Os casos partem de um manifesto válido (`base_ceu` e `base_material`) e mudam só o campo testado.

use acervo::{ARQUIVO_MAXIMO_BYTES, MANIFESTO_MAXIMO_BYTES, ler_manifesto};
use serde_json::{Value, json};

fn sha() -> String {
    "0123456789abcdef".repeat(4)
}

fn arq(caminho: &str, papel: &str, bytes: u64) -> Value {
    json!({ "caminho": caminho, "papel": papel, "sha256": sha(), "bytes": bytes })
}

fn item_ceu(id: &str, caminho: &str) -> Value {
    json!({
        "id": id,
        "revisao": 1,
        "nome": "Céu de teste",
        "categoria": "ceu",
        "fonte": "Poly Haven",
        "url": "https://polyhaven.com/a/quarry_01",
        "autor": "Poly Haven",
        "licenca": "CC0-1.0",
        "obtido_em": "2026-12-05",
        "arquivos": [arq(caminho, "ceu", 1024)],
        "alterado": "sem alteração"
    })
}

fn item_material(id: &str, pasta: &str) -> Value {
    json!({
        "id": id,
        "revisao": 1,
        "nome": "Carvalho",
        "categoria": "madeira",
        "fonte": "ambientCG",
        "url": "https://ambientcg.com/view?id=Wood049",
        "autor": "ambientCG",
        "licenca": "CC0-1.0",
        "obtido_em": "2026-12-05",
        "arquivos": [
            arq(&format!("{pasta}/cor.jpg"), "cor", 100),
            arq(&format!("{pasta}/rugosidade.jpg"), "rugosidade", 100),
            arq(&format!("{pasta}/miniatura.jpg"), "miniatura", 100),
        ],
        "tamanho_mm": [600.0, 600.0],
        "alterado": "sem alteração"
    })
}

fn manifesto(itens: Vec<Value>) -> Value {
    json!({ "formato": 1, "versao": "acervo-v1", "itens": itens })
}

fn base_ceu() -> Value {
    manifesto(vec![item_ceu(
        "polyhaven/quarry_01",
        "ceus/quarry_01_1k.hdr",
    )])
}

fn base_material() -> Value {
    manifesto(vec![item_material(
        "ambientcg/Wood049",
        "materiais/ambientcg-wood049",
    )])
}

/// Primeiro item do manifesto, para mudar um campo.
fn item(doc: &mut Value) -> &mut Value {
    &mut doc["itens"][0]
}

/// Primeiro arquivo do primeiro item.
fn arquivo(doc: &mut Value, indice: usize) -> &mut Value {
    &mut doc["itens"][0]["arquivos"][indice]
}

/// Recusa o documento e devolve a mensagem. Falha o teste se o documento for aceito.
fn recusado(doc: &Value) -> String {
    let bytes = serde_json::to_vec(doc).expect("serializa");
    match ler_manifesto(&bytes) {
        Ok(_) => panic!("manifesto aceito indevidamente: {doc}"),
        Err(erro) => erro.to_string(),
    }
}

fn recusado_com(doc: &Value, trecho: &str) {
    let mensagem = recusado(doc);
    assert!(
        mensagem.contains(trecho),
        "a mensagem devia falar de \"{trecho}\", veio: {mensagem}"
    );
}

#[test]
fn controles_validos_passam() {
    for doc in [base_ceu(), base_material()] {
        let bytes = serde_json::to_vec(&doc).expect("serializa");
        ler_manifesto(&bytes).expect("o documento de base é válido");
    }
}

#[test]
fn json_quebrado_e_recusado() {
    let erro = ler_manifesto(b"{ \"formato\": 1, \"versao\": ").unwrap_err();
    assert!(erro.to_string().contains("JSON"));
}

#[test]
fn vazio_e_recusado() {
    assert!(ler_manifesto(b"").is_err());
    let mut doc = base_ceu();
    doc["itens"] = json!([]);
    recusado_com(&doc, "nenhum item");
}

#[test]
fn acima_do_limite_de_bytes_e_recusado_antes_de_analisar() {
    let mut bytes = serde_json::to_vec(&base_ceu()).expect("serializa");
    bytes.resize(MANIFESTO_MAXIMO_BYTES + 1, b' ');
    let erro = ler_manifesto(&bytes).unwrap_err();
    assert!(erro.to_string().contains("limite"), "{erro}");
}

#[test]
fn formato_2_e_recusado() {
    let mut doc = base_ceu();
    doc["formato"] = json!(2);
    recusado_com(&doc, "formato");
}

#[test]
fn campo_desconhecido_e_recusado_em_cada_nivel() {
    let mut no_topo = base_ceu();
    no_topo["extra"] = json!(1);
    recusado(&no_topo);

    let mut no_item = base_ceu();
    item(&mut no_item)["extra"] = json!("x");
    recusado(&no_item);

    let mut no_arquivo = base_ceu();
    arquivo(&mut no_arquivo, 0)["extra"] = json!("x");
    recusado(&no_arquivo);

    let mut nos_valores = base_material();
    item(&mut nos_valores)["valores"] = json!({ "rugosidade": 0.5, "extra": 1 });
    recusado(&nos_valores);
}

#[test]
fn licenca_fora_da_lista_e_recusada() {
    let mut doc = base_ceu();
    item(&mut doc)["licenca"] = json!("CC-BY-4.0");
    recusado_com(&doc, "licença");
}

#[test]
fn licenca_com_caixa_errada_e_recusada() {
    let mut doc = base_ceu();
    item(&mut doc)["licenca"] = json!("cc0-1.0");
    recusado_com(&doc, "licença");
}

#[test]
fn apache_sem_aviso_e_recusado() {
    let mut doc = base_ceu();
    item(&mut doc)["licenca"] = json!("Apache-2.0");
    recusado_com(&doc, "aviso");
}

#[test]
fn aviso_fora_de_licencas_e_recusado() {
    for aviso in ["../segredo.txt", "LEIA/NOTICE.txt", "NOTICE.txt"] {
        let mut doc = base_ceu();
        item(&mut doc)["licenca"] = json!("Apache-2.0");
        item(&mut doc)["aviso"] = json!(aviso);
        recusado_com(&doc, "aviso");
    }
}

#[test]
fn aviso_so_aceita_arquivo_direto_em_licencas_com_nome_seguro() {
    // Válidos: um .txt direto em LICENCAS/, com nome ASCII seguro.
    for aviso in [
        "LICENCAS/polyhaven-NOTICE.txt",
        "LICENCAS/ambientcg_aviso-1.txt",
    ] {
        let mut doc = base_ceu();
        item(&mut doc)["licenca"] = json!("Apache-2.0");
        item(&mut doc)["aviso"] = json!(aviso);
        let bytes = serde_json::to_vec(&doc).expect("serializa");
        assert!(ler_manifesto(&bytes).is_ok(), "devia aceitar {aviso}");
    }
    // Recusados: subpasta, extensão errada, nome fora do ASCII seguro e os textos de licença da própria pasta.
    let casos = [
        ("LICENCAS/polyhaven/NOTICE.txt", "subpasta"),
        ("LICENCAS/NOTICE-x.md", ".txt"),
        ("LICENCAS/aviso.exe", ".txt"),
        ("LICENCAS/.txt", "ASCII"),
        ("LICENCAS/café.txt", "ASCII"),
        ("LICENCAS/CC0-1.0.txt", "licença"),
        ("LICENCAS/Apache-2.0.txt", "licença"),
        ("LICENCAS/cc0-1.0.txt", "licença"),
    ];
    for (aviso, trecho) in casos {
        let mut doc = base_ceu();
        item(&mut doc)["licenca"] = json!("Apache-2.0");
        item(&mut doc)["aviso"] = json!(aviso);
        recusado_com(&doc, trecho);
    }
}

#[test]
fn arquivo_e_pasta_ao_mesmo_tempo_sao_recusados() {
    // `ceus/a.hdr` é arquivo e, ao mesmo tempo, pasta de `ceus/a.hdr/b.hdr`: nos dois sentidos e sem caixa.
    let casos = [
        ("ceus/a.hdr", "ceus/a.hdr/b.hdr"),
        ("ceus/a.hdr/b.hdr", "ceus/a.hdr"),
        ("ceus/x.hdr", "ceus/X.HDR/b.hdr"),
    ];
    for (primeiro, segundo) in casos {
        let doc = manifesto(vec![
            item_ceu("polyhaven/a", primeiro),
            item_ceu("polyhaven/b", segundo),
        ]);
        recusado_com(&doc, "ao mesmo tempo");
    }
}

#[test]
fn id_duplicado_e_recusado() {
    let doc = manifesto(vec![
        item_ceu("polyhaven/quarry_01", "ceus/a.hdr"),
        item_ceu("polyhaven/quarry_01", "ceus/b.hdr"),
    ]);
    recusado_com(&doc, "duplicado");
}

#[test]
fn id_sem_barra_ou_com_duas_barras_e_recusado() {
    for id in ["quarry01", "a/b/c", "/quarry", "Poly/quarry", ""] {
        let mut doc = base_ceu();
        item(&mut doc)["id"] = json!(id);
        recusado(&doc);
    }
}

#[test]
fn caminhos_perigosos_sao_recusados() {
    let casos = [
        ("ceus/../quarry.hdr", "\"..\""),
        ("/ceus/quarry.hdr", "absoluto"),
        ("ceus\\quarry.hdr", "caractere"),
        ("C:/ceus/quarry.hdr", "caractere"),
        ("ceus/C:quarry.hdr", "caractere"),
        ("ceus//quarry.hdr", "vazio"),
        ("ceus/./quarry.hdr", "\".\""),
        ("ceus/quarry\n.hdr", "caractere"),
    ];
    for (caminho, trecho) in casos {
        let mut doc = base_ceu();
        arquivo(&mut doc, 0)["caminho"] = json!(caminho);
        recusado_com(&doc, trecho);
    }
}

#[test]
fn nomes_reservados_do_windows_e_8_3_sao_recusados() {
    let casos = [
        "materiais/ambientcg-wood049/CON.jpg",
        "materiais/ambientcg-wood049/prn.jpg",
        "materiais/ambientcg-wood049/LPT3.jpg",
        "materiais/ambientcg-wood049/PROJET~1.jpg",
        "materiais/ambientcg-wood049./cor.jpg",
        "materiais/ambientcg-wood049/cor.jpg ",
        // Reservados que o Windows trata como dispositivo mesmo com espaço antes da extensão.
        "materiais/ambientcg-wood049/CON .jpg",
        "materiais/ambientcg-wood049/nul .jpg",
        "materiais/ambientcg-wood049/aux .jpg",
        // COM0 e LPT0 entram na lista (COM0-9 e LPT0-9).
        "materiais/ambientcg-wood049/COM0.jpg",
        "materiais/ambientcg-wood049/lpt0.jpg",
        // Dispositivos com sufixo `$` e sobrescritos (COM¹, LPT²).
        "materiais/ambientcg-wood049/CONIN$.jpg",
        "materiais/ambientcg-wood049/CONOUT$.jpg",
        "materiais/ambientcg-wood049/COM¹.jpg",
        "materiais/ambientcg-wood049/LPT².jpg",
    ];
    for caminho in casos {
        let mut doc = base_material();
        arquivo(&mut doc, 0)["caminho"] = json!(caminho);
        recusado(&doc);
    }
}

#[test]
fn caminho_so_com_ascii_seguro_e_aceito_e_o_resto_e_recusado() {
    // Cada segmento usa só A-Z, a-z, 0-9, _, . e -. Acentos, espaço, bidi e largura zero ficam de fora.
    let validos = [
        "materiais/ambientcg-wood049/cor_1.jpg",
        "materiais/ambientcg-wood049/Cor-2.jpg",
    ];
    for caminho in validos {
        let mut doc = base_material();
        arquivo(&mut doc, 0)["caminho"] = json!(caminho);
        let bytes = serde_json::to_vec(&doc).expect("serializa");
        assert!(ler_manifesto(&bytes).is_ok(), "devia aceitar {caminho}");
    }
    let casos = [
        ("materiais/ambientcg-wood049/café.jpg", "ASCII"),
        ("materiais/ambientcg-wood049/a\u{202e}gpj.jpg", "ASCII"),
        ("materiais/ambientcg-wood049/a\u{3000}.jpg", "ASCII"),
        ("materiais/ambientcg-wood049/a\u{200b}.jpg", "ASCII"),
        ("materiais/ambientcg-wood049/cor fina.jpg", "ASCII"),
        ("materiais/ambientcg-wood049/ｃｏｒ.jpg", "ASCII"),
    ];
    for (caminho, trecho) in casos {
        let mut doc = base_material();
        arquivo(&mut doc, 0)["caminho"] = json!(caminho);
        recusado_com(&doc, trecho);
    }
}

#[test]
fn caminho_repetido_sem_diferenciar_maiusculas_e_recusado() {
    let doc = manifesto(vec![
        item_material("ambientcg/Wood049", "materiais/ambientcg-wood049"),
        {
            let mut segundo = item_material("ambientcg/Wood050", "materiais/ambientcg-wood049");
            segundo["arquivos"] = json!([
                arq("materiais/ambientcg-wood049/COR.jpg", "cor", 100),
                arq(
                    "materiais/ambientcg-wood049/RUGOSIDADE.jpg",
                    "rugosidade",
                    100
                ),
                arq(
                    "materiais/ambientcg-wood049/MINIATURA.jpg",
                    "miniatura",
                    100
                ),
            ]);
            segundo
        },
    ]);
    recusado_com(&doc, "repetido");
}

#[test]
fn extensao_errada_para_o_papel_e_recusada() {
    let mut material = base_material();
    arquivo(&mut material, 0)["caminho"] = json!("materiais/ambientcg-wood049/cor.txt");
    recusado(&material);

    let mut maiuscula = base_material();
    arquivo(&mut maiuscula, 0)["caminho"] = json!("materiais/ambientcg-wood049/cor.JPG");
    recusado(&maiuscula);

    let mut ceu = base_ceu();
    arquivo(&mut ceu, 0)["caminho"] = json!("ceus/quarry_01_1k.jpg");
    recusado(&ceu);
}

#[test]
fn papel_na_pasta_errada_e_recusado() {
    let mut doc = base_material();
    arquivo(&mut doc, 0)["caminho"] = json!("ceus/cor.jpg");
    recusado_com(&doc, "deve ficar");

    let mut ceu = base_ceu();
    arquivo(&mut ceu, 0)["caminho"] = json!("objetos/quarry.hdr");
    recusado(&ceu);
}

#[test]
fn papel_que_nao_cabe_na_categoria_e_recusado() {
    let mut doc = base_ceu();
    arquivo(&mut doc, 0)["papel"] = json!("cor");
    recusado_com(&doc, "não cabe");
}

#[test]
fn sha256_curto_ou_maiusculo_e_recusado() {
    let mut curto = base_ceu();
    arquivo(&mut curto, 0)["sha256"] = json!("abc");
    recusado_com(&curto, "sha256");

    let mut maiusculo = base_ceu();
    arquivo(&mut maiusculo, 0)["sha256"] = json!(sha().to_uppercase());
    recusado_com(&maiusculo, "sha256");
}

#[test]
fn bytes_zero_ou_acima_do_limite_sao_recusados() {
    let mut zero = base_ceu();
    arquivo(&mut zero, 0)["bytes"] = json!(0);
    recusado(&zero);

    let mut grande = base_ceu();
    arquivo(&mut grande, 0)["bytes"] = json!(ARQUIVO_MAXIMO_BYTES + 1);
    recusado(&grande);
}

#[test]
fn soma_acima_do_teto_e_recusada() {
    // Onze céus de 60 MiB cada: cada um cabe no limite de arquivo, a soma (660 MiB) não cabe no teto de 600 MiB.
    let sessenta_mib = 60 * 1024 * 1024;
    let itens: Vec<Value> = (0..11)
        .map(|i| {
            let mut it = item_ceu(&format!("fonte/c{i}"), &format!("ceus/c{i}.hdr"));
            it["arquivos"] = json!([arq(&format!("ceus/c{i}.hdr"), "ceu", sessenta_mib)]);
            it
        })
        .collect();
    recusado_com(&manifesto(itens), "teto");
}

#[test]
fn material_sem_cor_e_recusado() {
    let mut doc = base_material();
    item(&mut doc)["arquivos"]
        .as_array_mut()
        .expect("lista")
        .retain(|a| a["papel"] != "cor");
    recusado_com(&doc, "cor");
}

#[test]
fn material_sem_tamanho_mm_e_recusado() {
    let mut doc = base_material();
    item(&mut doc)
        .as_object_mut()
        .expect("objeto")
        .remove("tamanho_mm");
    recusado_com(&doc, "tamanho_mm");
}

#[test]
fn tamanho_mm_fora_da_faixa_e_recusado() {
    for tamanho in [
        json!([0.0, 600.0]),
        json!([600.0, 1e9]),
        json!([-5.0, 600.0]),
    ] {
        let mut doc = base_material();
        item(&mut doc)["tamanho_mm"] = tamanho;
        recusado(&doc);
    }
}

#[test]
fn valores_fora_da_faixa_sao_recusados() {
    let mut rugosidade = base_material();
    item(&mut rugosidade)["valores"] = json!({ "rugosidade": 1.5 });
    recusado_com(&rugosidade, "valores");

    let mut indice = base_material();
    item(&mut indice)["valores"] = json!({ "indice_refracao": 0.5 });
    recusado_com(&indice, "valores");
}

#[test]
fn data_invalida_e_recusada() {
    let mut doc = base_ceu();
    item(&mut doc)["obtido_em"] = json!("2026-13-01");
    recusado_com(&doc, "data");

    let mut formato = base_ceu();
    item(&mut formato)["obtido_em"] = json!("05/12/2026");
    recusado_com(&formato, "data");
}

#[test]
fn url_http_e_recusada() {
    let mut doc = base_ceu();
    item(&mut doc)["url"] = json!("http://polyhaven.com/a/quarry_01");
    recusado_com(&doc, "https");
}

#[test]
fn textos_vazios_ou_longos_ou_com_controle_sao_recusados() {
    let mut vazio = base_ceu();
    item(&mut vazio)["autor"] = json!("   ");
    recusado_com(&vazio, "autor");

    let mut longo = base_ceu();
    item(&mut longo)["nome"] = json!("x".repeat(121));
    recusado_com(&longo, "nome");

    let mut controle = base_ceu();
    item(&mut controle)["fonte"] = json!("Poly\u{0007}Haven");
    recusado_com(&controle, "fonte");
}

#[test]
fn textos_com_formatacao_bidi_ou_invisivel_sao_recusados() {
    // Caracteres que trocam a ordem de leitura ou somem na tela: o crédito de autoria não pode mentir.
    let invisiveis: Vec<char> = ['\u{200e}', '\u{200f}', '\u{feff}']
        .into_iter()
        .chain('\u{202a}'..='\u{202e}')
        .chain('\u{2066}'..='\u{2069}')
        .collect();
    for campo in ["nome", "fonte", "autor", "alterado"] {
        for caractere in &invisiveis {
            let mut doc = base_ceu();
            item(&mut doc)[campo] = json!(format!("Poly{caractere}Haven"));
            recusado_com(&doc, campo);
        }
    }
}

#[test]
fn revisao_zero_e_recusada() {
    let mut doc = base_ceu();
    item(&mut doc)["revisao"] = json!(0);
    recusado_com(&doc, "revisão");
}

#[test]
fn material_so_com_cor_e_aceito() {
    // Só a cor é obrigatória: rugosidade, relevo e miniatura são opcionais (no máximo 1 de cada).
    let mut doc = base_material();
    item(&mut doc)["arquivos"]
        .as_array_mut()
        .expect("lista")
        .retain(|a| a["papel"] == "cor");
    let bytes = serde_json::to_vec(&doc).expect("serializa");
    ler_manifesto(&bytes).expect("material só com cor é válido");
}

#[test]
fn material_com_mais_de_um_arquivo_de_cada_papel_opcional_e_recusado() {
    for (papel, trecho) in [("rugosidade", "rugosidade"), ("miniatura", "miniatura")] {
        let mut doc = base_material();
        let extra = arq(
            &format!("materiais/ambientcg-wood049/{papel}-2.jpg"),
            papel,
            100,
        );
        item(&mut doc)["arquivos"]
            .as_array_mut()
            .expect("lista")
            .push(extra);
        recusado_com(&doc, trecho);
    }
}

#[test]
fn data_com_dia_que_o_mes_nao_tem_e_recusada() {
    for data in [
        "2026-02-31",
        "2026-04-31",
        "2026-06-31",
        "2026-09-31",
        "2026-11-31",
        "2026-02-29",
        "1900-02-29",
    ] {
        let mut doc = base_ceu();
        item(&mut doc)["obtido_em"] = json!(data);
        recusado_com(&doc, "data");
    }
}

#[test]
fn data_com_dia_valido_para_o_mes_e_aceita() {
    // Fevereiro com bissexto: 2024 e 2000 são bissextos; 1900 não é.
    for data in [
        "2024-02-29",
        "2000-02-29",
        "2026-02-28",
        "2026-12-31",
        "2026-04-30",
    ] {
        let mut doc = base_ceu();
        item(&mut doc)["obtido_em"] = json!(data);
        let bytes = serde_json::to_vec(&doc).expect("serializa");
        ler_manifesto(&bytes).unwrap_or_else(|erro| panic!("devia aceitar {data}: {erro}"));
    }
}

#[test]
fn limites_de_itens_e_de_arquivos_sao_reexportados() {
    // Os dois limites ficam na raiz do crate, como os demais.
    assert_eq!(acervo::ITENS_MAXIMOS, 2000);
    assert_eq!(acervo::ARQUIVOS_MAXIMOS, 2000);
}

/// Objeto com os três campos novos (subcategoria, apoio e medida), no formato do manifesto.
fn item_objeto(id: &str) -> Value {
    json!({
        "id": id,
        "revisao": 1,
        "nome": "Mesa de teste",
        "categoria": "objeto",
        "fonte": "Poly Haven",
        "url": "https://polyhaven.com/a/side_table_01",
        "autor": "Poly Haven",
        "licenca": "CC0-1.0",
        "obtido_em": "2026-12-05",
        "arquivos": [arq("objetos/side_table_01.glb", "objeto", 1024)],
        "alterado": "sem alteração",
        "subcategoria": "mesa",
        "medida_mm": [550.0, 450.0, 550.7],
        "apoio": "chao"
    })
}

fn base_objeto() -> Value {
    manifesto(vec![item_objeto("polyhaven/side_table_01")])
}

#[test]
fn objeto_com_subcategoria_apoio_e_medida_passa() {
    let bytes = serde_json::to_vec(&base_objeto()).expect("serializa");
    let manifesto = ler_manifesto(&bytes).expect("o objeto com os três campos é aceito");
    let item = &manifesto.itens[0];
    assert_eq!(item.subcategoria, Some(acervo::Subcategoria::Mesa));
    assert_eq!(item.apoio, Some(acervo::Apoio::Chao));
    assert_eq!(item.medida_mm, Some([550.0, 450.0, 550.7]));
}

#[test]
fn objeto_sem_os_campos_novos_continua_valido() {
    // Manifesto antigo (formato 1): os três campos são opcionais na leitura.
    let mut doc = base_objeto();
    let objeto = item(&mut doc);
    objeto
        .as_object_mut()
        .expect("objeto")
        .remove("subcategoria");
    objeto.as_object_mut().expect("objeto").remove("medida_mm");
    objeto.as_object_mut().expect("objeto").remove("apoio");
    let bytes = serde_json::to_vec(&doc).expect("serializa");
    let manifesto = ler_manifesto(&bytes).expect("sem os campos novos, o manifesto ainda passa");
    assert_eq!(manifesto.itens[0].medida_mm, None);
}

#[test]
fn campos_do_objeto_so_valem_para_objeto() {
    for campo in [
        ("subcategoria", json!("mesa")),
        ("apoio", json!("chao")),
        ("medida_mm", json!([600.0, 600.0, 600.0])),
    ] {
        let mut doc = base_ceu();
        item(&mut doc)
            .as_object_mut()
            .expect("objeto")
            .insert(campo.0.to_string(), campo.1);
        recusado_com(&doc, "só valem para objeto");
    }
}

#[test]
fn medida_do_objeto_fora_da_faixa_ou_nao_finita_e_recusada() {
    for lado in [0.5, 0.0, -3.0, 20_000.5, 1e12] {
        let mut doc = base_objeto();
        item(&mut doc)["medida_mm"] = json!([lado, 450.0, 550.0]);
        recusado_com(&doc, "medida_mm");
    }
    // Os limites [1, 20000] são aceitos.
    for lado in [1.0, 20_000.0] {
        let mut doc = base_objeto();
        item(&mut doc)["medida_mm"] = json!([lado, 450.0, 550.0]);
        ler_manifesto(&serde_json::to_vec(&doc).expect("serializa"))
            .expect("o limite do lado é aceito");
    }
}

#[test]
fn subcategoria_e_apoio_fora_da_lista_sao_recusados() {
    let mut doc = base_objeto();
    item(&mut doc)["subcategoria"] = json!("janela");
    recusado_com(&doc, "janela");

    let mut doc = base_objeto();
    item(&mut doc)["apoio"] = json!("piso");
    recusado_com(&doc, "piso");
}

#[test]
fn campos_novos_ausentes_nao_sao_gravados() {
    let bytes = serde_json::to_vec(&base_ceu()).expect("serializa");
    let manifesto = ler_manifesto(&bytes).expect("aceito");
    let gravado = serde_json::to_string(&manifesto).expect("grava");
    for campo in ["subcategoria", "medida_mm", "apoio"] {
        assert!(
            !gravado.contains(campo),
            "{campo} não devia aparecer: {gravado}"
        );
    }
}
