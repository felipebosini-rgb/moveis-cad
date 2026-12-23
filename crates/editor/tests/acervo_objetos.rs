//! Inserir um objeto do acervo (um `.glb` do papel `Objeto`) no projeto como decoração: uma transação
//! desfazível, o recurso e o objeto, a escala (glTF é em metros), a base no piso, a posição pedida,
//! a conferência do sha256 do acervo e o papel para a IA (decoração, livre).

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use acervo::Acervos;
use editor::recurso_arquivo::hash_sha256;
use editor::{ErroImportar, Item, Sessao};
use importador::recursos::SemRecursos;
use modelo::{Id, ObjetoMalha, PontoPlanta};
use serde_json::{Value, json};
use vista3d::{ReferenciaObjeto, TipoIa};

const CADEIRA: &str = "quaternius/Cadeira01";
const CEU: &str = "polyhaven/quarry_01";

/// Pasta temporária única por teste, apagada ao sair.
struct Pasta(PathBuf);

impl Pasta {
    fn nova(nome: &str) -> Pasta {
        static N: AtomicU32 = AtomicU32::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let caminho = std::env::temp_dir().join(format!(
            "axiordos-objetos-acervo-{}-{n}-{nome}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&caminho);
        fs::create_dir_all(&caminho).expect("cria a pasta temporária");
        Pasta(caminho)
    }
}

impl Drop for Pasta {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// O registro de um arquivo no manifesto (caminho, papel, sha256 e tamanho).
fn registro(caminho: &str, papel: &str, bytes: &[u8]) -> Value {
    json!({
        "caminho": caminho,
        "papel": papel,
        "sha256": acervo::sha256_hex(bytes),
        "bytes": bytes.len(),
    })
}

/// Um acervo de teste na própria pasta: a cadeira (um objeto com o `glb` dado) e um céu (que não é
/// objeto, para o caso recusado). O manifesto passa na validação do pacote `acervo`.
fn acervo_de_teste(nome: &str, glb: &[u8]) -> (Pasta, Acervos) {
    let pasta = Pasta::nova(nome);
    let raiz = pasta.0.clone();
    for dir in ["objetos", "ceus", "LICENCAS"] {
        fs::create_dir_all(raiz.join(dir)).unwrap();
    }
    fs::write(
        raiz.join("LICENCAS/CC0-1.0.txt"),
        include_bytes!("../../../acervo/LICENCAS/CC0-1.0.txt"),
    )
    .unwrap();
    fs::write(
        raiz.join("LICENCAS/Apache-2.0.txt"),
        include_bytes!("../../../acervo/LICENCAS/Apache-2.0.txt"),
    )
    .unwrap();
    let hdr: &[u8] = b"HDR de teste";
    fs::write(raiz.join("objetos/Cadeira01.glb"), glb).unwrap();
    fs::write(raiz.join("ceus/quarry_01.hdr"), hdr).unwrap();
    let manifesto = json!({
        "formato": 1,
        "versao": "acervo-v1",
        "itens": [
            {
                "id": CADEIRA,
                "revisao": 1,
                "nome": "Cadeira de teste",
                "categoria": "objeto",
                "fonte": "Quaternius",
                "url": "https://exemplo.invalido/cadeira",
                "autor": "Quaternius",
                "licenca": "CC0-1.0",
                "obtido_em": "2026-12-05",
                "arquivos": [registro("objetos/Cadeira01.glb", "objeto", glb)],
                "alterado": "sem alteração"
            },
            {
                "id": CEU,
                "revisao": 1,
                "nome": "Céu de teste",
                "categoria": "ceu",
                "fonte": "Poly Haven",
                "url": "https://exemplo.invalido/ceu",
                "autor": "Poly Haven",
                "licenca": "CC0-1.0",
                "obtido_em": "2026-12-05",
                "arquivos": [registro("ceus/quarry_01.hdr", "ceu", hdr)],
                "alterado": "sem alteração"
            }
        ]
    });
    fs::write(
        raiz.join("acervo.json"),
        serde_json::to_vec(&manifesto).unwrap(),
    )
    .unwrap();
    let acervo = Acervos::abrir_um(&raiz).expect("abre o acervo de teste");
    (pasta, acervo)
}

/// Um `.glb` mínimo e válido: uma caixa de `c` × `l` × `e` **metros** (canto na origem), num nó
/// com a translação dada (em metros, como o glTF).
fn glb_caixa(c: f64, l: f64, e: f64, translacao: [f64; 3]) -> Vec<u8> {
    let posicoes = [
        [0.0, 0.0, 0.0],
        [c, 0.0, 0.0],
        [c, l, 0.0],
        [0.0, l, 0.0],
        [0.0, 0.0, e],
        [c, 0.0, e],
        [c, l, e],
        [0.0, l, e],
    ];
    let indices: [u16; 36] = [
        0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 3, 7, 6, 3, 6, 2, 0, 4, 7, 0, 7, 3,
        1, 2, 6, 1, 6, 5,
    ];
    let mut bin = Vec::new();
    for p in posicoes {
        for v in p {
            bin.extend((v as f32).to_le_bytes());
        }
    }
    for i in indices {
        bin.extend(i.to_le_bytes());
    }
    let raiz = json!({
        "asset": {"version": "2.0"},
        "scene": 0,
        "scenes": [{"nodes": [0]}],
        "nodes": [{"mesh": 0, "translation": translacao}],
        "meshes": [{"primitives": [{"attributes": {"POSITION": 0}, "indices": 1}]}],
        "accessors": [
            {"bufferView": 0, "componentType": 5126, "count": 8, "type": "VEC3",
             "min": [0.0, 0.0, 0.0], "max": [c, l, e]},
            {"bufferView": 1, "componentType": 5123, "count": 36, "type": "SCALAR"}
        ],
        "bufferViews": [
            {"buffer": 0, "byteOffset": 0, "byteLength": 96},
            {"buffer": 0, "byteOffset": 96, "byteLength": 72}
        ],
        "buffers": [{"byteLength": 168}]
    });
    let mut texto = serde_json::to_vec(&raiz).unwrap();
    while !texto.len().is_multiple_of(4) {
        texto.push(b' ');
    }
    let mut blocos = Vec::new();
    blocos.extend((texto.len() as u32).to_le_bytes());
    blocos.extend(0x4E4F_534Au32.to_le_bytes());
    blocos.extend(&texto);
    blocos.extend((bin.len() as u32).to_le_bytes());
    blocos.extend(0x004E_4942u32.to_le_bytes());
    blocos.extend(&bin);
    let mut arquivo = Vec::new();
    arquivo.extend(b"glTF");
    arquivo.extend(2u32.to_le_bytes());
    arquivo.extend(((12 + blocos.len()) as u32).to_le_bytes());
    arquivo.extend(blocos);
    arquivo
}

/// A caixa (mínimo e máximo, em mm) da decoração `malha` na cena da sessão.
fn caixa_na_cena(s: &mut Sessao, malha: Id<ObjetoMalha>) -> ([f64; 3], [f64; 3]) {
    let cena = s.cena();
    let o = cena
        .objetos
        .iter()
        .find(|o| o.referencia == ReferenciaObjeto::Decoracao { malha })
        .expect("decoração na cena");
    (o.caixa.min, o.caixa.max)
}

#[test]
fn inserir_cria_um_recurso_glb_e_um_objeto_com_o_nome_do_item_e_seleciona() {
    let glb = glb_caixa(1.0, 0.5, 0.4, [0.0; 3]);
    let (_pasta, acervo) = acervo_de_teste("basico", &glb);
    let mut s = Sessao::nova();
    let id = s
        .inserir_objeto_do_acervo(&acervo, CADEIRA, None)
        .expect("insere a cadeira");

    assert_eq!(s.projeto().recursos().len(), 1);
    assert_eq!(s.projeto().malhas().len(), 1);
    let objeto = s.projeto().obter(id).expect("o objeto está no projeto");
    assert_eq!(objeto.nome, "Cadeira de teste");
    // A cadeira é CC0: o objeto não leva crédito.
    assert_eq!(objeto.credito, None);
    assert!(s.selecao().contem(Item::Decoracao(id)));
    let (_, recurso) = s.projeto().recursos().iter().next().unwrap();
    assert_eq!(recurso.extensao, "glb");
    assert_eq!(recurso.nome_original, "quaternius__Cadeira01.glb");
    // O conteúdo guardado no arquivo do projeto é a versão limpa .glb (Q5), com hash consistente.
    let guardado = s.arquivos_dos_recursos()[&recurso.hash]
        .conteudo_no_arquivo()
        .into_owned();
    assert!(guardado.starts_with(b"glTF"), "versão limpa em formato GLB");
    assert_eq!(recurso.hash, hash_sha256(&guardado));
    s.projeto().validar().unwrap();
    assert!(s.mensagem().contains("Cadeira de teste"));
    let registro = s.tomar_registros().pop().unwrap();
    assert_eq!(registro.nome, "Inserir Cadeira de teste do acervo");
}

#[test]
fn desfazer_tira_o_objeto_e_o_recurso_e_refazer_volta() {
    let glb = glb_caixa(1.0, 0.5, 0.4, [0.0; 3]);
    let (_pasta, acervo) = acervo_de_teste("desfazer", &glb);
    let mut s = Sessao::nova();
    let vazio = s.projeto().clone();
    s.inserir_objeto_do_acervo(&acervo, CADEIRA, None).unwrap();
    let com_objeto = s.projeto().clone();

    s.desfazer().expect("há um passo para desfazer");
    assert_eq!(*s.projeto(), vazio);
    assert_eq!(s.projeto().malhas().len(), 0);
    assert_eq!(s.projeto().recursos().len(), 0);

    s.refazer().expect("há um passo para refazer");
    assert_eq!(*s.projeto(), com_objeto);
    assert_eq!(s.projeto().malhas().len(), 1);
    assert_eq!(s.projeto().recursos().len(), 1);
    s.projeto().validar().unwrap();
}

#[test]
fn um_metro_no_glb_vira_1000_mm() {
    let glb = glb_caixa(1.0, 0.5, 0.4, [0.0; 3]);
    let (_pasta, acervo) = acervo_de_teste("escala", &glb);
    let mut s = Sessao::nova();
    let id = s.inserir_objeto_do_acervo(&acervo, CADEIRA, None).unwrap();
    let (min, max) = caixa_na_cena(&mut s, id);
    let tamanho = [max[0] - min[0], max[1] - min[1], max[2] - min[2]];
    // glTF é Y para cima: o X do GLB (1 m) é o X do projeto, o Y do GLB (0,5 m) é a altura (Z do
    // projeto, 500 mm) e o Z do GLB (0,4 m) é a profundidade na planta (400 mm).
    for (medido, esperado) in tamanho.iter().zip([1000.0, 400.0, 500.0]) {
        assert!(
            (medido - esperado).abs() < 1e-3,
            "tamanho {tamanho:?}, esperado 1000 × 400 × 500 mm"
        );
    }
}

#[test]
fn a_base_fica_no_piso_mesmo_com_o_modelo_no_ar() {
    // O modelo começa 2 m acima do piso no GLB (Y para cima): sobe 2000 mm antes de assentar.
    let glb = glb_caixa(1.0, 0.5, 0.4, [0.0, 2.0, 0.0]);
    let (_pasta, acervo) = acervo_de_teste("piso", &glb);
    let mut s = Sessao::nova();
    let id = s.inserir_objeto_do_acervo(&acervo, CADEIRA, None).unwrap();
    let (min, max) = caixa_na_cena(&mut s, id);
    assert!(min[2].abs() < 1e-3, "a base no piso: z mínimo {}", min[2]);
    assert!((max[2] - 500.0).abs() < 1e-3, "topo {}", max[2]);
}

#[test]
fn sem_posicao_entra_como_a_importacao_ao_lado_da_obra() {
    // Mesma regra da importação: a caixa cai onde a importação comum poria o mesmo arquivo.
    let glb = glb_caixa(1.0, 0.5, 0.4, [0.0, 0.0, 2.0]);
    let (_pasta, acervo) = acervo_de_teste("lado", &glb);
    let mut do_acervo = Sessao::com_projeto(editor::exemplo::projeto_de_exemplo());
    let a = do_acervo
        .inserir_objeto_do_acervo(&acervo, CADEIRA, None)
        .unwrap();
    let caixa_do_acervo = caixa_na_cena(&mut do_acervo, a);

    let mut importada = Sessao::com_projeto(editor::exemplo::projeto_de_exemplo());
    let b = importada
        .importar_decoracao(&glb, "quaternius__Cadeira01.glb", &SemRecursos)
        .unwrap();
    let caixa_importada = caixa_na_cena(&mut importada, b);
    assert_eq!(caixa_do_acervo, caixa_importada);
    // E fica depois da obra, não em cima dela.
    assert!(caixa_do_acervo.0[0] > 0.0);
}

#[test]
fn posicao_pedida_poe_o_centro_do_modelo_no_ponto_com_a_base_no_piso() {
    // Caixa de 1 m × 0,5 m × 0,4 m, deslocada no GLB: o centro da caixa na planta vai para o ponto.
    let glb = glb_caixa(1.0, 0.5, 0.4, [0.0, 2.0, 0.0]);
    let (_pasta, acervo) = acervo_de_teste("ponto", &glb);
    let mut s = Sessao::nova();
    let id = s
        .inserir_objeto_do_acervo(&acervo, CADEIRA, Some(PontoPlanta::novo(3000.0, 1500.0)))
        .unwrap();
    let (min, max) = caixa_na_cena(&mut s, id);
    assert!(((min[0] + max[0]) / 2.0 - 3000.0).abs() < 1e-3);
    assert!(((min[1] + max[1]) / 2.0 - 1500.0).abs() < 1e-3);
    assert!(min[2].abs() < 1e-3);
}

#[test]
fn duas_insercoes_do_mesmo_item_dao_dois_objetos_e_um_recurso() {
    let glb = glb_caixa(1.0, 0.5, 0.4, [0.0; 3]);
    let (_pasta, acervo) = acervo_de_teste("dedupe", &glb);
    let mut s = Sessao::nova();
    let a = s.inserir_objeto_do_acervo(&acervo, CADEIRA, None).unwrap();
    let b = s.inserir_objeto_do_acervo(&acervo, CADEIRA, None).unwrap();
    assert_ne!(a, b);
    assert_eq!(s.projeto().malhas().len(), 2);
    assert_eq!(s.projeto().recursos().len(), 1);
    s.projeto().validar().unwrap();
}

#[test]
fn desfazer_a_segunda_insercao_do_mesmo_item_mantem_o_objeto_e_o_recurso_da_primeira() {
    let glb = glb_caixa(1.0, 0.5, 0.4, [0.0; 3]);
    let (_pasta, acervo) = acervo_de_teste("dedupe-desfazer", &glb);
    let mut s = Sessao::nova();
    let primeira = s.inserir_objeto_do_acervo(&acervo, CADEIRA, None).unwrap();
    let depois_da_primeira = s.projeto().clone();

    let segunda = s.inserir_objeto_do_acervo(&acervo, CADEIRA, None).unwrap();
    assert_ne!(primeira, segunda);
    assert_eq!(s.projeto().malhas().len(), 2);
    assert_eq!(s.projeto().recursos().len(), 1);

    // Desfazer só a segunda: sobra um objeto e um recurso (o da primeira), e o projeto volta ao de antes.
    assert_eq!(
        s.desfazer().as_deref(),
        Some("Inserir Cadeira de teste do acervo")
    );
    assert_eq!(s.projeto().malhas().len(), 1);
    assert_eq!(s.projeto().recursos().len(), 1);
    assert!(s.projeto().obter(primeira).is_some());
    assert!(s.projeto().obter(segunda).is_none());
    assert_eq!(*s.projeto(), depois_da_primeira);
    s.projeto().validar().unwrap();
}

#[test]
fn o_objeto_do_acervo_pode_ser_movido_e_o_movimento_se_desfaz() {
    let glb = glb_caixa(1.0, 0.5, 0.4, [0.0; 3]);
    let (_pasta, acervo) = acervo_de_teste("mover", &glb);
    let mut s = Sessao::nova();
    let id = s.inserir_objeto_do_acervo(&acervo, CADEIRA, None).unwrap();
    let inserida = caixa_na_cena(&mut s, id);
    s.tomar_registros();
    s.posicionar_decoracao(id, 2000.0, 1000.0, 0.0, 90.0)
        .expect("move a cadeira do acervo");
    let (min, max) = caixa_na_cena(&mut s, id);
    assert!(((min[0] + max[0]) / 2.0 - 2000.0).abs() < 1e-3);
    assert!(((min[1] + max[1]) / 2.0 - 1000.0).abs() < 1e-3);
    assert!(min[2].abs() < 1e-3);

    // Dois passos na história: a inserção e o movimento.
    assert_eq!(s.desfazer().as_deref(), Some("Mover Cadeira de teste"));
    // Desfazer o movimento devolve a caixa exatamente ao lugar da inserção.
    assert_eq!(caixa_na_cena(&mut s, id), inserida);
    assert_eq!(
        s.desfazer().as_deref(),
        Some("Inserir Cadeira de teste do acervo")
    );
    assert_eq!(s.projeto().malhas().len(), 0);
    s.projeto().validar().unwrap();
}

#[test]
fn sha256_errado_no_acervo_recusa_com_erro_claro_e_nada_muda() {
    let glb = glb_caixa(1.0, 0.5, 0.4, [0.0; 3]);
    let (pasta, acervo) = acervo_de_teste("sha", &glb);
    // Troca o conteúdo do arquivo por outro de mesmo tamanho: o manifesto ainda diz o sha antigo.
    let trocado = glb_caixa(2.0, 0.5, 0.4, [0.0; 3]);
    assert_eq!(trocado.len(), glb.len());
    fs::write(pasta.0.join("objetos/Cadeira01.glb"), &trocado).unwrap();

    let mut s = Sessao::nova();
    let antes = s.projeto().clone();
    let erro = s
        .inserir_objeto_do_acervo(&acervo, CADEIRA, None)
        .expect_err("o sha256 não confere");
    match &erro {
        ErroImportar::Acervo(texto) => assert!(texto.contains("hash diferente"), "{texto}"),
        outro => panic!("erro inesperado: {outro}"),
    }
    assert!(
        s.mensagem()
            .starts_with("Não foi possível inserir Cadeira de teste")
    );
    assert_eq!(*s.projeto(), antes);
    assert!(!s.tem_registros_pendentes());
    assert!(!s.pode_desfazer());
}

#[test]
fn item_que_nao_e_objeto_ou_nao_existe_e_recusado_sem_mudar_o_projeto() {
    let glb = glb_caixa(1.0, 0.5, 0.4, [0.0; 3]);
    let (_pasta, acervo) = acervo_de_teste("recusa", &glb);
    let mut s = Sessao::nova();
    let antes = s.projeto().clone();

    let de_ceu = s
        .inserir_objeto_do_acervo(&acervo, CEU, None)
        .expect_err("céu não é objeto");
    assert!(de_ceu.to_string().contains("não é um objeto"), "{de_ceu}");

    let inexistente = s
        .inserir_objeto_do_acervo(&acervo, "nao/existe", None)
        .expect_err("o item não existe");
    assert!(
        inexistente.to_string().contains("nao/existe"),
        "{inexistente}"
    );

    assert_eq!(*s.projeto(), antes);
}

#[test]
fn projeto_so_para_leitura_recusa_a_insercao() {
    let glb = glb_caixa(1.0, 0.5, 0.4, [0.0; 3]);
    let (_pasta, acervo) = acervo_de_teste("leitura", &glb);
    let mut s = Sessao::nova();
    s.definir_somente_leitura(true);
    let antes = s.projeto().clone();
    let erro = s
        .inserir_objeto_do_acervo(&acervo, CADEIRA, None)
        .expect_err("só para leitura");
    assert!(matches!(erro, ErroImportar::SomenteLeitura));
    assert_eq!(*s.projeto(), antes);
}

#[test]
fn o_objeto_do_acervo_e_decoracao_livre_para_a_ia() {
    let glb = glb_caixa(1.0, 0.5, 0.4, [0.0; 3]);
    let (_pasta, acervo) = acervo_de_teste("papel", &glb);
    let mut s = Sessao::nova();
    let id = s.inserir_objeto_do_acervo(&acervo, CADEIRA, None).unwrap();
    let cena = s.cena();
    let o = cena
        .objetos
        .iter()
        .find(|o| o.referencia == ReferenciaObjeto::Decoracao { malha: id })
        .expect("decoração na cena");
    assert!(
        matches!(&o.papel, Some(p) if matches!(p.tipo, TipoIa::Decoracao)),
        "o papel para a IA da decoração do acervo"
    );
}

#[test]
fn preparar_em_outra_thread_e_aplicar_gera_um_unico_passo_de_desfazer() {
    let glb = glb_caixa(1.0, 0.5, 0.4, [0.0; 3]);
    let (_pasta, acervo) = acervo_de_teste("duas-etapas", &glb);
    let mut s = Sessao::nova();
    let vazio = s.projeto().clone();

    let pedido = s.pedido_de_importacao().expect("pedido de importação");
    let preparado = std::thread::spawn(move || {
        pedido
            .preparar_objeto_do_acervo(&acervo, CADEIRA, &importador::Acompanhamento::default())
            .expect("preparo em segunda thread")
    })
    .join()
    .expect("thread de preparo");

    assert_eq!(preparado.id(), CADEIRA);
    assert_eq!(preparado.nome(), "Cadeira de teste");
    // Enquanto o preparo rodou fora da sessão, nada mudou no projeto.
    assert_eq!(*s.projeto(), vazio);
    assert!(!s.pode_desfazer());

    let id = s
        .aplicar_objeto_do_acervo_preparado(&preparado, None)
        .expect("aplica na sessão");

    assert_eq!(s.projeto().malhas().len(), 1);
    assert_eq!(s.projeto().recursos().len(), 1);
    assert!(s.selecao().contem(Item::Decoracao(id)));
    assert!(s.mensagem().contains("Cadeira de teste"));
    let registros = s.tomar_registros();
    assert_eq!(registros.len(), 1);
    assert_eq!(registros[0].nome, "Inserir Cadeira de teste do acervo");

    // Exatamente 1 passo de desfazer desfaz tudo (objeto + recurso).
    assert_eq!(
        s.desfazer().as_deref(),
        Some("Inserir Cadeira de teste do acervo")
    );
    assert!(!s.pode_desfazer());
    assert_eq!(*s.projeto(), vazio);
    s.projeto().validar().unwrap();
}

#[test]
fn duas_etapas_deduplicacao_com_desfazer_mantem_primeiro_objeto_e_recurso() {
    let glb = glb_caixa(1.0, 0.5, 0.4, [0.0; 3]);
    let (_pasta, acervo) = acervo_de_teste("duas-etapas-dedupe", &glb);
    let mut s = Sessao::nova();

    let p1 = s
        .pedido_de_importacao()
        .unwrap()
        .preparar_objeto_do_acervo(&acervo, CADEIRA, &importador::Acompanhamento::default())
        .unwrap();
    let primeira = s.aplicar_objeto_do_acervo_preparado(&p1, None).unwrap();
    let depois_da_primeira = s.projeto().clone();

    let p2 = s
        .pedido_de_importacao()
        .unwrap()
        .preparar_objeto_do_acervo(&acervo, CADEIRA, &importador::Acompanhamento::default())
        .unwrap();
    let segunda = s.aplicar_objeto_do_acervo_preparado(&p2, None).unwrap();

    assert_ne!(primeira, segunda);
    assert_eq!(s.projeto().malhas().len(), 2);
    assert_eq!(s.projeto().recursos().len(), 1);

    assert_eq!(
        s.desfazer().as_deref(),
        Some("Inserir Cadeira de teste do acervo")
    );
    assert_eq!(s.projeto().malhas().len(), 1);
    assert_eq!(s.projeto().recursos().len(), 1);
    assert!(s.projeto().obter(primeira).is_some());
    assert!(s.projeto().obter(segunda).is_none());
    assert_eq!(*s.projeto(), depois_da_primeira);
    s.projeto().validar().unwrap();
}

#[test]
fn preparar_objeto_do_acervo_cancelado_devolve_cancelado() {
    let glb = glb_caixa(1.0, 0.5, 0.4, [0.0; 3]);
    let (_pasta, acervo) = acervo_de_teste("duas-etapas-cancelado", &glb);
    let s = Sessao::nova();
    let acomp = importador::Acompanhamento::default();
    acomp.cancelar();
    let erro = s
        .pedido_de_importacao()
        .unwrap()
        .preparar_objeto_do_acervo(&acervo, CADEIRA, &acomp)
        .err()
        .expect("cancelado deve falhar");
    match erro {
        ErroImportar::Arquivo(importador::ErroImportacao::Cancelado) => {}
        _ => panic!("esperava Cancelado, veio outro erro"),
    }
}

/// Um pacote de objetos de teste (`acervo-objetos-v1`, PR 2): um objeto com subcategoria, apoio, medida e
/// miniatura. Abre só com ele, como quem instalou só o pacote de objetos.
fn pacote_de_objetos_de_teste(nome: &str, glb: &[u8]) -> (Pasta, Acervos) {
    let pasta = Pasta::nova(nome);
    let raiz = pasta.0.clone();
    for dir in ["objetos", "LICENCAS"] {
        fs::create_dir_all(raiz.join(dir)).unwrap();
    }
    fs::write(
        raiz.join("LICENCAS/CC0-1.0.txt"),
        include_bytes!("../../../acervo/LICENCAS/CC0-1.0.txt"),
    )
    .unwrap();
    fs::write(
        raiz.join("LICENCAS/Apache-2.0.txt"),
        include_bytes!("../../../acervo/LICENCAS/Apache-2.0.txt"),
    )
    .unwrap();
    let miniatura: &[u8] = b"\xFF\xD8\xFFminiatura de teste";
    fs::write(raiz.join("objetos/Sofa01.glb"), glb).unwrap();
    fs::write(raiz.join("objetos/Sofa01-miniatura.jpg"), miniatura).unwrap();
    let manifesto = json!({
        "formato": 1,
        "versao": "acervo-objetos-v1",
        "itens": [{
            "id": "polyhaven/sofa_teste",
            "revisao": 1,
            "nome": "Sofá do pacote de objetos",
            "categoria": "objeto",
            "fonte": "Poly Haven",
            "url": "https://exemplo.invalido/sofa",
            "autor": "Poly Haven",
            "licenca": "CC0-1.0",
            "obtido_em": "2026-12-20",
            "arquivos": [
                registro("objetos/Sofa01.glb", "objeto", glb),
                registro("objetos/Sofa01-miniatura.jpg", "miniatura", miniatura)
            ],
            "alterado": "sem alteração",
            "subcategoria": "sofa",
            "apoio": "chao",
            "medida_mm": [1000.0, 500.0, 400.0]
        }]
    });
    fs::write(
        raiz.join("acervo.json"),
        serde_json::to_vec(&manifesto).unwrap(),
    )
    .unwrap();
    let acervo = Acervos::abrir(None, Some(&raiz));
    assert!(acervo.instalado(acervo::TipoDePacote::Objetos).is_some());
    (pasta, acervo)
}

#[test]
fn objeto_do_pacote_de_objetos_entra_pela_mesma_insercao() {
    let glb = glb_caixa(1.0, 0.5, 0.4, [0.0; 3]);
    let (_pasta, acervo) = pacote_de_objetos_de_teste("pacote-objetos", &glb);
    let mut s = Sessao::nova();
    let id = s
        .inserir_objeto_do_acervo(&acervo, "polyhaven/sofa_teste", None)
        .expect("insere o sofá do pacote de objetos");
    let objeto = s.projeto().obter(id).expect("o objeto está no projeto");
    assert_eq!(objeto.nome, "Sofá do pacote de objetos");
    s.projeto().validar().unwrap();
}
