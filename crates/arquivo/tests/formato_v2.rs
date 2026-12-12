//! O exemplo da versão 2 do formato (Modo Arquitetura) continua abrindo, agora **pela cadeia de
//! conversões 2 → 3 → 4 → 5** (o desenho 2D troca o texto opaco `conteudo` pelo `documento`; as
//! tabelas de vistas e de pranchas entram vazias; a versão sobe), sem perder
//! nenhum dado, inclusive os de arquitetura (níveis, cômodos, pisos, forros, fases).
//!
//! O exemplo são as **entradas** do pacote, soltas em `tests/dados/v2/`, e o arquivo ZIP real
//! `tests/dados/exemplo-v2.axarq` (gravado pela etapa 1 do Modo Arquitetura e **nunca mais
//! regravado**: é a prova de que o que o programa gravou na versão 2 continua abrindo). Os
//! recursos de exemplo têm o conteúdo `test` e `test2`, cujo SHA-256 é o `hash` gravado na
//! tabela `recursos`.
//!
//! Nada aqui grava os arquivos da versão 2: eles são históricos (o teste do SHA-256 acusa
//! qualquer mudança no `.axarq`). O exemplo da versão atual é o de `formato_v5.rs`.
//!
//! Exceção já feita: campos **acrescentados** à versão 2 com valor padrão ao ler (hoje os
//! limites de espessura de chapa em `padrao.limites`) não estão nos arquivos de exemplo, que
//! seguem como foram gravados. O teste de abrir prova que o arquivo antigo, sem eles, abre
//! igual ao esperado; o de "nada se perde na conversão" tira esses campos do projeto
//! convertido antes de compará-lo com o JSON da época.

mod comum;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use arquivo::*;
use comum::*;
use modelo::VERSAO_FORMATO;

/// Campos acrescentados à versão 2 depois dos arquivos de exemplo, sempre com valor padrão ao
/// ler (por isso o exemplo antigo continua abrindo, igual ao esperado). Hoje: os limites de
/// espessura de chapa na importação, em `padrao.limites`, e a folga de encaixe do móvel entre
/// paredes (F9), em `padrao`. O que se grava hoje os traz; o arquivo antigo não. Não é preciso
/// converter nada para eles (valor padrão ao ler): a folga é da versão 5 do formato, e a
/// conversão 4 → 5 só sobe a versão.
const CAMPOS_ACRESCENTADOS_DEPOIS: [&str; 3] = [
    "espessura_minima_chapa",
    "espessura_maxima_chapa",
    "folga_de_encaixe",
];

/// Tira de um JSON os [`CAMPOS_ACRESCENTADOS_DEPOIS`], em qualquer profundidade, e devolve
/// quantos tirou (para conferir que estavam lá).
fn sem_campos_acrescentados(valor: &mut serde_json::Value) -> usize {
    match valor {
        serde_json::Value::Object(mapa) => {
            let mut tirados = 0;
            for campo in CAMPOS_ACRESCENTADOS_DEPOIS {
                tirados += usize::from(mapa.remove(campo).is_some());
            }
            tirados
                + mapa
                    .values_mut()
                    .map(sem_campos_acrescentados)
                    .sum::<usize>()
        }
        serde_json::Value::Array(itens) => itens.iter_mut().map(sem_campos_acrescentados).sum(),
        _ => 0,
    }
}

/// PNG de 1×1 pixel.
const MINIATURA: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4,
    0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8, 0xcf, 0xc0, 0xf0,
    0x1f, 0x00, 0x05, 0x00, 0x01, 0xff, 0x89, 0x99, 0x3d, 0x1d, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45,
    0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

/// SHA-256 de `exemplo-v2.axarq`. Se mudar, alguém regravou o arquivo (proibido).
const SHA256_DO_EXEMPLO_V2: &str =
    "2b1de40d097a47d0d41fb3d98ace19fc46fbc7e065009b75da5c365eb588ae87";

/// O pacote que o exemplo da versão 2 vira ao abrir (já na versão atual): o mesmo projeto,
/// com o desenho 2D convertido à mão a partir do JSON da época.
fn esperado() -> Pacote {
    let mut recursos = BTreeMap::new();
    recursos.insert(
        "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08.png".to_owned(),
        b"test".to_vec(),
    );
    recursos.insert(
        "60303ae22b998861bce3b28f33eec1be758a213c86c93c076dbe9f558c11c752.glb".to_owned(),
        b"test2".to_vec(),
    );
    Pacote {
        manifesto: manifesto_fixo(),
        projeto: projeto_v2_json_para_v6(projeto_completo_v2_json()),
        miniatura: Some(MINIATURA.to_vec()),
        recursos,
        recursos_corrompidos: Vec::new(),
        laudos: std::collections::BTreeMap::new(),
    }
}

/// Lê as entradas da pasta do exemplo (nomes com `/`), em ordem de nome.
fn ler_pasta(raiz: &Path) -> Vec<Entrada> {
    fn visitar(raiz: &Path, pasta: &Path, saida: &mut Vec<Entrada>) {
        for e in fs::read_dir(pasta).unwrap() {
            let caminho = e.unwrap().path();
            if caminho.is_dir() {
                visitar(raiz, &caminho, saida);
            } else {
                let nome = caminho
                    .strip_prefix(raiz)
                    .unwrap()
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("/");
                saida.push(Entrada {
                    nome,
                    bytes: fs::read(&caminho).unwrap(),
                });
            }
        }
    }
    let mut v = Vec::new();
    visitar(raiz, raiz, &mut v);
    v.sort_by(|a, b| a.nome.cmp(&b.nome));
    v
}

fn id_do_desenho(n: u128) -> modelo::Id<modelo::Desenho2D> {
    modelo::Id::de_uuid(modelo::Uuid::from_u128(n))
}

fn entrada<'a>(entradas: &'a [Entrada], nome: &str) -> &'a Entrada {
    entradas.iter().find(|e| e.nome == nome).unwrap()
}

#[test]
fn exemplo_v2_axarq_nao_foi_regravado() {
    let bytes = fs::read(dados("exemplo-v2.axarq")).expect("o exemplo da versão 2 existe");
    assert_eq!(hash_sha256(&bytes), SHA256_DO_EXEMPLO_V2);
}

#[test]
fn exemplo_v2_abre_pela_conversao_e_e_igual_ao_esperado() {
    let entradas = ler_pasta(&dados("v2"));
    // O arquivo é mesmo da versão 2: o manifesto grava 2 e o desenho 2D ainda tem `conteudo`.
    let manifesto: serde_json::Value =
        serde_json::from_slice(&entrada(&entradas, "manifesto.json").bytes).unwrap();
    assert_eq!(manifesto["versao_formato"], 2);
    let projeto: serde_json::Value =
        serde_json::from_slice(&entrada(&entradas, "projeto.json").bytes).unwrap();
    assert_eq!(projeto["meta"]["versao_formato"], 2);
    assert!(projeto.get("niveis").is_some_and(|n| n.is_object()));
    for e in entradas.iter().filter(|e| e.nome.starts_with("desenhos/")) {
        let texto = std::str::from_utf8(&e.bytes).unwrap();
        assert!(texto.contains("\"conteudo\""), "{}", e.nome);
        assert!(!texto.contains("\"documento\""), "{}", e.nome);
    }

    let lido = Pacote::de_entradas(entradas, &Limites::default()).expect("o exemplo v2 abre");
    assert_eq!(lido, esperado());
    assert_eq!(lido.manifesto.versao_formato, VERSAO_FORMATO);
    assert_eq!(lido.projeto.meta().versao_formato, VERSAO_FORMATO);
    assert_eq!(lido.manifesto.id_projeto, manifesto_fixo().id_projeto);
}

/// A conversão 2 → 3 não perde nada: tudo o que não é desenho 2D (inclusive os objetos de
/// arquitetura da versão 2) sai do pacote convertido idêntico ao JSON gravado na época, e o
/// texto antigo do desenho está em `legado_texto`.
#[test]
fn exemplo_v2_converte_sem_perder_dado_de_arquitetura() {
    let entradas = ler_pasta(&dados("v2"));
    let antigo: serde_json::Value =
        serde_json::from_slice(&entrada(&entradas, "projeto.json").bytes).unwrap();
    let lido = Pacote::de_entradas(entradas, &Limites::default()).expect("o exemplo v2 abre");

    // O exemplo tem dados de arquitetura de verdade.
    assert_eq!(lido.projeto.niveis().len(), 2);
    assert_eq!(lido.projeto.comodos().len(), 2);
    assert_eq!(lido.projeto.pisos().len(), 3);
    assert_eq!(lido.projeto.forros().len(), 3);
    lido.projeto.validar().unwrap();

    let mut novo = serde_json::to_value(&lido.projeto).unwrap();
    // O projeto convertido traz os campos acrescentados depois (com o valor padrão); o JSON da
    // época não os tem. Conferimos que estão lá, tiramos e comparamos o resto.
    assert!(
        sem_campos_acrescentados(&mut novo) > 0,
        "o projeto de hoje traz os campos acrescentados depois"
    );
    let mut antigo = antigo;
    assert_eq!(
        sem_campos_acrescentados(&mut antigo),
        0,
        "o arquivo antigo não tem os campos acrescentados depois"
    );
    let tabelas = antigo.as_object().unwrap();
    assert!(tabelas.len() > 10);
    for (tabela, conteudo_antigo) in tabelas {
        if tabela == "meta" {
            // Só a versão muda.
            let mut meta = conteudo_antigo.clone();
            meta["versao_formato"] = serde_json::json!(VERSAO_FORMATO);
            assert_eq!(novo["meta"], meta);
        } else if tabela == "moveis" {
            // As receitas ganharam `trechos` (conversão 5 → 6).
            let antigo =
                serde_json::json!({"meta": {"versao_formato": 4}, "moveis": conteudo_antigo});
            assert_eq!(novo["moveis"], json_v4_para_v6(antigo)["moveis"]);
        } else {
            assert_eq!(&novo[tabela], conteudo_antigo, "tabela {tabela}");
        }
    }

    // Os desenhos: o texto antigo está guardado, o resto do desenho é o mesmo.
    let planta = lido.projeto.desenhos().obter(id_do_desenho(0x46)).unwrap();
    assert_eq!(planta.nome, "Planta da cozinha");
    assert_eq!(planta.documento, modelo::Documento2D::novo());
    let folha = lido.projeto.desenhos().obter(id_do_desenho(0x47)).unwrap();
    assert_eq!(folha.nome, "Folha A3");
    assert_eq!(
        folha.documento.legado_texto.as_deref(),
        Some("{\"reservado\":true}")
    );
    let mut vazio = modelo::Documento2D::novo();
    vazio.legado_texto = folha.documento.legado_texto.clone();
    assert_eq!(folha.documento, vazio);

    assert_eq!(lido.miniatura.as_deref(), Some(MINIATURA));
    assert_eq!(lido.recursos.len(), 2);
}

#[test]
fn exemplo_v2_abre_como_documento() {
    let pasta = PastaTemp::nova("v2");
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("exemplo.axarq");
    fs::write(&caminho, em_bytes(&ler_pasta(&dados("v2")))).unwrap();
    let a = aberto(Documento::abrir(&caminho, configuracao(&relogio)).unwrap());
    assert_eq!(a.projeto, esperado().projeto);
    assert_eq!(a.documento.id_projeto(), manifesto_fixo().id_projeto);
    assert_eq!(
        a.documento.id_gravacao(),
        Some(manifesto_fixo().id_gravacao)
    );
    assert_eq!(a.documento.miniatura(), Some(MINIATURA));
    assert_eq!(a.documento.recursos(), &esperado().recursos);
    // E grava de volta (já na versão atual) com os mesmos recursos e miniatura.
    let mut doc = a.documento;
    doc.salvar(&a.projeto).unwrap();
    let bytes = fs::read(&caminho).unwrap();
    let entradas = ConteinerDeTeste
        .ler(&mut std::io::Cursor::new(&bytes[..]), &Limites::default())
        .unwrap();
    let manifesto: serde_json::Value =
        serde_json::from_slice(&entrada(&entradas, "manifesto.json").bytes).unwrap();
    assert_eq!(manifesto["versao_formato"], VERSAO_FORMATO);
    let relido = Pacote::de_entradas(entradas, &Limites::default()).unwrap();
    assert_eq!(relido.projeto, esperado().projeto);
    assert_eq!(relido.miniatura, esperado().miniatura);
    assert_eq!(relido.recursos, esperado().recursos);
}

#[test]
fn exemplo_v2_axarq_e_um_zip_real_que_abre_e_converte() {
    let bytes = fs::read(dados("exemplo-v2.axarq")).expect("o exemplo da versão 2 existe");
    assert_eq!(&bytes[..4], b"PK\x03\x04");
    let entradas = ConteinerZip
        .ler(&mut std::io::Cursor::new(&bytes[..]), &Limites::default())
        .expect("o ZIP do exemplo v2 abre");
    // As mesmas entradas da pasta solta (o ZIP as guarda na ordem fixa do formato).
    let mut do_zip: Vec<&str> = entradas.iter().map(|e| e.nome.as_str()).collect();
    do_zip.sort_unstable();
    let solta = ler_pasta(&dados("v2"));
    let da_pasta: Vec<&str> = solta.iter().map(|e| e.nome.as_str()).collect();
    assert_eq!(do_zip, da_pasta);
    let lido = Pacote::de_entradas(entradas, &Limites::default()).expect("o exemplo v2 abre");
    assert_eq!(lido, esperado());
    assert_eq!(lido.manifesto.versao_formato, VERSAO_FORMATO);
    assert_eq!(lido.miniatura.as_deref(), Some(MINIATURA));
}

#[test]
fn exemplo_v2_axarq_abre_como_documento_e_regrava_na_versao_atual() {
    let pasta = PastaTemp::nova("v2-zip");
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("exemplo.axarq");
    fs::copy(dados("exemplo-v2.axarq"), &caminho).unwrap();
    let mut cfg = configuracao(&relogio);
    cfg.conteiner = std::sync::Arc::new(ConteinerZip);
    let a = aberto(Documento::abrir(&caminho, cfg).unwrap());
    assert_eq!(a.projeto, esperado().projeto);
    // Arquivo de versão anterior: o único aviso é o de que o programa o regrava na versão atual.
    assert!(
        matches!(
            a.avisos.as_slice(),
            [Aviso::ArquivoDeVersaoAnterior { arquivo: 2, .. }]
        ),
        "{:?}",
        a.avisos
    );
    assert_eq!(a.documento.id_projeto(), manifesto_fixo().id_projeto);
    assert_eq!(a.documento.recursos(), &esperado().recursos);
    // Regravado pelo programa de hoje: já é um arquivo da versão atual, com o mesmo projeto,
    // os mesmos recursos e o texto antigo do desenho guardado.
    let mut doc = a.documento;
    doc.salvar(&a.projeto).unwrap();
    doc.fechar().unwrap();
    let bytes = fs::read(&caminho).unwrap();
    let entradas = ConteinerZip
        .ler(&mut std::io::Cursor::new(&bytes[..]), &Limites::default())
        .unwrap();
    let manifesto: serde_json::Value =
        serde_json::from_slice(&entrada(&entradas, "manifesto.json").bytes).unwrap();
    assert_eq!(manifesto["versao_formato"], VERSAO_FORMATO);
    let relido = Pacote::de_entradas(entradas, &Limites::default()).unwrap();
    assert_eq!(relido.projeto, esperado().projeto);
    assert_eq!(relido.recursos, esperado().recursos);
    assert_eq!(relido.miniatura, esperado().miniatura);
    assert_eq!(
        relido
            .projeto
            .desenhos()
            .obter(id_do_desenho(0x47))
            .unwrap()
            .documento
            .legado_texto
            .as_deref(),
        Some("{\"reservado\":true}")
    );
}
