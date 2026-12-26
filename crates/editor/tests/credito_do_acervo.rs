//! Crédito CC-BY 4.0 do objeto do acervo: a inserção grava o crédito (autor, título original, link,
//! licença e alterações) no objeto; desfazer e refazer levam o crédito junto.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use acervo::Acervos;
use editor::Sessao;
use modelo::CreditoDoObjeto;
use serde_json::{Value, json};

const CADEIRA_CC_BY: &str = "wikimedia/cadeira_cc_by";

/// Pasta temporária única por teste, apagada ao sair.
struct Pasta(PathBuf);

impl Pasta {
    fn nova(nome: &str) -> Pasta {
        static N: AtomicU32 = AtomicU32::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let caminho = std::env::temp_dir().join(format!(
            "axiordos-credito-acervo-{}-{n}-{nome}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&caminho);
        fs::create_dir_all(&caminho).unwrap();
        Pasta(caminho)
    }
}

impl Drop for Pasta {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn registro(caminho: &str, papel: &str, bytes: &[u8]) -> Value {
    json!({
        "caminho": caminho,
        "papel": papel,
        "sha256": editor::recurso_arquivo::hash_sha256(bytes),
        "bytes": bytes.len(),
    })
}

/// Pacote extra de teste com um objeto CC-BY (com o texto da licença real da pasta do repositório).
fn pacote_extra_de_teste(nome: &str, glb: &[u8]) -> (Pasta, Acervos) {
    pacote_extra_de_item(nome, CADEIRA_CC_BY, "Cadeira original de teste", glb)
}

/// Como [`pacote_extra_de_teste`], com o identificador e o título original do item.
fn pacote_extra_de_item(
    nome: &str,
    item_id: &str,
    titulo_original: &str,
    glb: &[u8],
) -> (Pasta, Acervos) {
    let pasta = Pasta::nova(nome);
    let raiz = pasta.0.clone();
    fs::create_dir_all(raiz.join("objetos")).unwrap();
    fs::create_dir_all(raiz.join("LICENCAS")).unwrap();
    fs::write(
        raiz.join("LICENCAS/CC-BY-4.0.txt"),
        include_bytes!("../../../acervo-extra/LICENCAS/CC-BY-4.0.txt"),
    )
    .unwrap();
    let miniatura: &[u8] = b"\xFF\xD8\xFFminiatura de teste";
    fs::write(raiz.join("objetos/Cadeira01.glb"), glb).unwrap();
    fs::write(raiz.join("objetos/Cadeira01-miniatura.jpg"), miniatura).unwrap();
    let manifesto = json!({
        "formato": 1,
        "versao": "acervo-extra-v1",
        "itens": [{
            "id": item_id,
            "revisao": 1,
            "nome": "Cadeira de teste CC",
            "categoria": "objeto",
            "fonte": "Wikimedia Commons",
            "url": "https://commons.wikimedia.org/wiki/File:Cadeira_teste.glb",
            "autor": "Maria de Teste",
            "licenca": "CC-BY-4.0",
            "titulo_original": titulo_original,
            "obtido_em": "2026-12-20",
            "arquivos": [
                registro("objetos/Cadeira01.glb", "objeto", glb),
                registro("objetos/Cadeira01-miniatura.jpg", "miniatura", miniatura)
            ],
            "alterado": "redimensionada e exportada em GLB",
            "subcategoria": "cadeira",
            "apoio": "chao",
            "medida_mm": [1000.0, 500.0, 400.0]
        }]
    });
    fs::write(
        raiz.join("acervo.json"),
        serde_json::to_vec(&manifesto).unwrap(),
    )
    .unwrap();
    let acervo = Acervos::abrir_com_extra(None, None, Some(&raiz));
    assert!(acervo.instalado(acervo::TipoDePacote::Extra).is_some());
    (pasta, acervo)
}

/// Índices dos 12 triângulos da caixa de [`glb_caixa`].
const INDICES_CAIXA: [u16; 36] = [
    0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 3, 7, 6, 3, 6, 2, 0, 4, 7, 0, 7, 3, 1, 2,
    6, 1, 6, 5,
];

fn glb_caixa(c: f64, l: f64, e: f64, translacao: [f64; 3]) -> Vec<u8> {
    glb_com_indices(c, l, e, translacao, &INDICES_CAIXA)
}

/// A caixa com o triângulo (0, 2, 1) repetido: a correção B03 tira a cópia e muda o visual da malha.
fn glb_caixa_com_face_duplicada(c: f64, l: f64, e: f64, translacao: [f64; 3]) -> Vec<u8> {
    let mut indices = INDICES_CAIXA.to_vec();
    indices.extend([0, 2, 1]);
    glb_com_indices(c, l, e, translacao, &indices)
}

/// GLB da caixa de lados `c`, `l`, `e` com os triângulos dados por `indices`.
fn glb_com_indices(c: f64, l: f64, e: f64, translacao: [f64; 3], indices: &[u16]) -> Vec<u8> {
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
    let mut bin = Vec::new();
    for p in posicoes {
        for v in p {
            bin.extend((v as f32).to_le_bytes());
        }
    }
    for &i in indices {
        bin.extend(i.to_le_bytes());
    }
    while bin.len() % 4 != 0 {
        bin.push(0);
    }
    let bytes_indices = indices.len() * 2;
    let raiz = json!({
        "asset": {"version": "2.0"},
        "scene": 0,
        "scenes": [{"nodes": [0]}],
        "nodes": [{"mesh": 0, "translation": translacao}],
        "meshes": [{"primitives": [{"attributes": {"POSITION": 0}, "indices": 1}]}],
        "accessors": [
            {"bufferView": 0, "componentType": 5126, "count": 8, "type": "VEC3",
             "min": [0.0, 0.0, 0.0], "max": [c, l, e]},
            {"bufferView": 1, "componentType": 5123, "count": indices.len(), "type": "SCALAR"}
        ],
        "bufferViews": [
            {"buffer": 0, "byteOffset": 0, "byteLength": 96},
            {"buffer": 0, "byteOffset": 96, "byteLength": bytes_indices}
        ],
        "buffers": [{"byteLength": 96 + bytes_indices}]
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

fn credito_esperado() -> CreditoDoObjeto {
    CreditoDoObjeto {
        titulo: "Cadeira original de teste".into(),
        autor: "Maria de Teste".into(),
        url: "https://commons.wikimedia.org/wiki/File:Cadeira_teste.glb".into(),
        licenca: "CC-BY-4.0".into(),
        alterado: "redimensionada e exportada em GLB".into(),
        fonte: "Wikimedia Commons".into(),
        aviso: None,
    }
}

#[test]
fn inserir_objeto_cc_by_grava_o_credito_no_objeto() {
    let glb = glb_caixa(1.0, 0.5, 0.4, [0.0; 3]);
    let (_pasta, acervo) = pacote_extra_de_teste("inserir", &glb);
    let mut s = Sessao::nova();
    let id = s
        .inserir_objeto_do_acervo(&acervo, CADEIRA_CC_BY, None)
        .expect("insere a cadeira CC-BY");
    let objeto = s.projeto().obter(id).expect("o objeto está no projeto");
    assert_eq!(objeto.credito, Some(credito_esperado()));
    s.projeto().validar().unwrap();
}

#[test]
fn inserir_cc_by_com_malha_corrigida_soma_o_trecho_e_sadia_nao() {
    const COM_CORRECAO: &str = "redimensionada e exportada em GLB; malha corrigida no Axiordos Arq";

    // Faces duplicadas: a correção muda a malha, então o crédito diz que ela foi corrigida.
    let duplicada = glb_caixa_com_face_duplicada(1.0, 0.5, 0.4, [0.0; 3]);
    let (_pasta, acervo) = pacote_extra_de_teste("malha-corrigida", &duplicada);
    let mut s = Sessao::nova();
    let id = s
        .inserir_objeto_do_acervo(&acervo, CADEIRA_CC_BY, None)
        .expect("insere a caixa com face duplicada");
    let objeto = s.projeto().obter(id).expect("o objeto está no projeto");
    assert!(
        objeto.recurso_original.is_none(),
        "o programa não grava mais o original: a malha corrigida não guarda recurso_original"
    );
    let registro = objeto
        .arquivo_original
        .as_ref()
        .expect("a importação grava o registro do arquivo recebido, mesmo com a correção");
    assert_eq!(registro.nome, "wikimedia__cadeira_cc_by.glb");
    assert_eq!(registro.tamanho, duplicada.len() as u64);
    assert_eq!(
        registro.sha256,
        editor::recurso_arquivo::hash_sha256(&duplicada)
    );
    assert_eq!(
        objeto.credito.as_ref().map(|c| c.alterado.as_str()),
        Some(COM_CORRECAO)
    );
    s.projeto().validar().unwrap();

    // Desfazer leva o objeto e o crédito; refazer devolve o mesmo texto, sem repetir o trecho.
    s.desfazer().expect("desfaz a inserção");
    assert!(s.projeto().obter(id).is_none());
    s.refazer().expect("refaz a inserção");
    assert_eq!(
        s.projeto()
            .obter(id)
            .and_then(|o| o.credito.clone())
            .map(|c| c.alterado),
        Some(COM_CORRECAO.to_owned())
    );

    // GLB sadio: a malha não muda, então o crédito fica como o do manifesto.
    let sadia = glb_caixa(1.0, 0.5, 0.4, [0.0; 3]);
    let (_pasta_sadia, acervo_sadio) = pacote_extra_de_teste("malha-sadia", &sadia);
    let mut s_sadia = Sessao::nova();
    let id_sadio = s_sadia
        .inserir_objeto_do_acervo(&acervo_sadio, CADEIRA_CC_BY, None)
        .expect("insere a caixa sadia");
    let sadio = s_sadia
        .projeto()
        .obter(id_sadio)
        .expect("o objeto está no projeto");
    assert!(sadio.recurso_original.is_none());
    assert_eq!(sadio.credito, Some(credito_esperado()));
}

#[test]
fn desfazer_e_refazer_levam_o_credito_junto_com_o_objeto() {
    let glb = glb_caixa(1.0, 0.5, 0.4, [0.0; 3]);
    let (_pasta, acervo) = pacote_extra_de_teste("desfazer", &glb);
    let mut s = Sessao::nova();
    let id = s
        .inserir_objeto_do_acervo(&acervo, CADEIRA_CC_BY, None)
        .expect("insere");
    let com_objeto = s.projeto().clone();

    s.desfazer().expect("há um passo para desfazer");
    assert!(s.projeto().obter(id).is_none());
    s.refazer().expect("há um passo para refazer");
    assert_eq!(*s.projeto(), com_objeto);
    assert_eq!(
        s.projeto().obter(id).and_then(|o| o.credito.clone()),
        Some(credito_esperado())
    );
}

#[test]
fn trocar_a_malha_por_arquivo_do_usuario_tira_o_credito() {
    use editor::ComoEntra;
    use importador::recursos::SemRecursos;

    let glb = glb_caixa(1.0, 0.5, 0.4, [0.0; 3]);
    let (_pasta, acervo) = pacote_extra_de_teste("troca", &glb);
    let mut s = Sessao::nova();
    let id = s
        .inserir_objeto_do_acervo(&acervo, CADEIRA_CC_BY, None)
        .expect("insere");
    assert_eq!(
        s.projeto().obter(id).and_then(|o| o.credito.clone()),
        Some(credito_esperado())
    );

    let do_usuario = glb_caixa(2.0, 0.5, 0.4, [0.0; 3]);
    let importacao = s
        .preparar_importacao(&do_usuario, "arquivo_do_usuario.glb", &SemRecursos)
        .expect("prepara o arquivo do usuário");
    s.pedir_troca(id);
    s.trocar_por_arquivo_importado(id, &importacao, ComoEntra::Decoracao)
        .expect("troca a malha");
    assert_eq!(s.projeto().obter(id).and_then(|o| o.credito.clone()), None);
    s.projeto().validar().unwrap();
}

#[test]
fn quarentena_e_tirar_da_quarentena_mantem_o_credito_e_desfazer_tambem() {
    let glb = glb_caixa(1.0, 0.5, 0.4, [0.0; 3]);
    let (_pasta, acervo) = pacote_extra_de_teste("quarentena", &glb);
    let mut s = Sessao::nova();
    let id = s
        .inserir_objeto_do_acervo(&acervo, CADEIRA_CC_BY, None)
        .expect("insere");

    s.por_em_quarentena(id, vec!["B01".into()])
        .expect("põe o bloco em quarentena");
    assert_eq!(
        s.projeto().obter(id).and_then(|o| o.credito.clone()),
        Some(credito_esperado()),
        "a quarentena não tira o crédito"
    );
    s.tirar_da_quarentena(id).expect("tira da quarentena");
    assert_eq!(
        s.projeto().obter(id).and_then(|o| o.credito.clone()),
        Some(credito_esperado()),
        "tirar da quarentena não tira o crédito"
    );
    s.desfazer().expect("desfaz tirar da quarentena");
    s.desfazer().expect("desfaz a quarentena");
    assert_eq!(
        s.projeto().obter(id).and_then(|o| o.credito.clone()),
        Some(credito_esperado())
    );
    s.projeto().validar().unwrap();
}

#[test]
fn trocar_por_outro_objeto_do_acervo_muda_o_credito_para_o_do_novo() {
    use editor::ComoEntra;
    use importador::Acompanhamento;

    let glb_cadeira = glb_caixa(1.0, 0.5, 0.4, [0.0; 3]);
    let (_pasta, acervo) = pacote_extra_de_teste("troca_cadeira", &glb_cadeira);
    let glb_mesa = glb_caixa(1.6, 0.8, 0.75, [0.0; 3]);
    const MESA_CC_BY: &str = "wikimedia/mesa_cc_by";
    let (_pasta_mesa, acervo_mesa) = pacote_extra_de_item(
        "troca_mesa",
        MESA_CC_BY,
        "Mesa original de teste",
        &glb_mesa,
    );

    let mut s = Sessao::nova();
    let id = s
        .inserir_objeto_do_acervo(&acervo, CADEIRA_CC_BY, None)
        .expect("insere a cadeira");
    let com_cadeira = s.projeto().clone();
    let preparado = s
        .pedido_de_importacao()
        .expect("há pedido de importação")
        .preparar_objeto_do_acervo(&acervo_mesa, MESA_CC_BY, &Acompanhamento::default())
        .expect("prepara a mesa do acervo");

    s.pedir_troca(id);
    s.trocar_por_arquivo_importado(id, preparado.importacao(), ComoEntra::Decoracao)
        .expect("troca a cadeira pela mesa do acervo");
    let credito_da_mesa = CreditoDoObjeto {
        titulo: "Mesa original de teste".into(),
        ..credito_esperado()
    };
    assert_eq!(
        s.projeto().obter(id).and_then(|o| o.credito.clone()),
        Some(credito_da_mesa),
        "o objeto passa a levar o crédito do novo"
    );
    s.projeto().validar().unwrap();

    // A troca são dois passos de desfazer ("Importar" e "Trocar arquivo de ..."): o primeiro
    // devolve a cadeira com o crédito dela; o segundo tira a mesa importada.
    s.desfazer().expect("desfaz a troca");
    assert_eq!(
        s.projeto().obter(id).and_then(|o| o.credito.clone()),
        Some(credito_esperado()),
        "desfazer a troca devolve o crédito da cadeira"
    );
    s.desfazer().expect("desfaz a importação da mesa");
    assert_eq!(*s.projeto(), com_cadeira);
}

#[test]
fn importar_o_mesmo_glb_como_arquivo_herda_o_credito_do_objeto_que_ja_usa_o_recurso() {
    use importador::recursos::SemRecursos;

    let glb = glb_caixa(1.0, 0.5, 0.4, [0.0; 3]);
    let (_pasta, acervo) = pacote_extra_de_teste("herda", &glb);
    let mut s = Sessao::nova();
    let id_acervo = s
        .inserir_objeto_do_acervo(&acervo, CADEIRA_CC_BY, None)
        .expect("insere a cadeira CC-BY");
    // O mesmo arquivo (mesmo hash) importado pelo usuário divide o recurso com a cadeira: herda o crédito.
    let id_copia = s
        .importar_decoracao(&glb, "copia_da_cadeira.glb", &SemRecursos)
        .expect("importa o mesmo GLB como decoração");
    let copia = s
        .projeto()
        .obter(id_copia)
        .expect("a cópia está no projeto");
    assert_eq!(
        s.projeto().obter(id_acervo).map(|o| o.recurso),
        Some(copia.recurso),
        "o caso testado é o de recurso compartilhado"
    );
    assert_eq!(copia.credito, Some(credito_esperado()));
}

#[test]
fn importar_de_novo_herda_quando_todos_os_objetos_do_recurso_tem_o_mesmo_credito() {
    use importador::recursos::SemRecursos;

    let glb = glb_caixa(1.0, 0.5, 0.4, [0.0; 3]);
    let (_pasta, acervo) = pacote_extra_de_teste("herda-todos", &glb);
    let mut s = Sessao::nova();
    let id_a = s
        .inserir_objeto_do_acervo(&acervo, CADEIRA_CC_BY, None)
        .expect("insere a cadeira CC-BY");
    let id_b = s
        .inserir_objeto_do_acervo(&acervo, CADEIRA_CC_BY, None)
        .expect("insere a segunda cadeira CC-BY");
    let recurso = s.projeto().obter(id_a).map(|o| o.recurso);
    assert_eq!(recurso, s.projeto().obter(id_b).map(|o| o.recurso));
    // Os dois objetos do recurso trazem o mesmo crédito: quem importa o arquivo de novo herda.
    let id_copia = s
        .importar_decoracao(&glb, "copia.glb", &SemRecursos)
        .expect("importa o mesmo GLB");
    assert_eq!(
        s.projeto().obter(id_copia).and_then(|o| o.credito.clone()),
        Some(credito_esperado())
    );
}

#[test]
fn importar_de_novo_nao_herda_quando_um_objeto_do_recurso_nao_tem_credito() {
    use importador::recursos::SemRecursos;

    let glb = glb_caixa(1.0, 0.5, 0.4, [0.0; 3]);
    let (_pasta, acervo) = pacote_extra_de_teste("nao-herda", &glb);
    let mut s = Sessao::nova();
    // O usuário importou o arquivo antes: o objeto não tem crédito.
    let id_usuario = s
        .importar_decoracao(&glb, "arquivo_do_usuario.glb", &SemRecursos)
        .expect("importa o arquivo do usuário");
    // A obra CC-BY com a mesma geometria reaproveita o recurso dele.
    let id_obra = s
        .inserir_objeto_do_acervo(&acervo, CADEIRA_CC_BY, None)
        .expect("insere a cadeira CC-BY");
    assert_eq!(
        s.projeto().obter(id_usuario).map(|o| o.recurso),
        s.projeto().obter(id_obra).map(|o| o.recurso),
        "o caso testado é o de recurso compartilhado"
    );
    // Importar o mesmo arquivo de novo não pode herdar o crédito da autora: nem todo objeto do recurso tem.
    let id_novo = s
        .importar_decoracao(&glb, "arquivo_de_novo.glb", &SemRecursos)
        .expect("importa de novo o arquivo do usuário");
    assert_eq!(
        s.projeto().obter(id_novo).and_then(|o| o.credito.clone()),
        None
    );
    // A obra continua com o seu crédito.
    assert_eq!(
        s.projeto().obter(id_obra).and_then(|o| o.credito.clone()),
        Some(credito_esperado())
    );
}

/// Um projeto com um objeto que leva crédito CC-BY (o `alterado` com a frase "malha sem mudança") e um
/// segundo recurso para trocar a malha.
fn sessao_com_objeto_creditado() -> (
    Sessao,
    modelo::Id<modelo::ObjetoMalha>,
    modelo::Id<modelo::Recurso>,
) {
    use modelo::{Ambiente, ObjetoMalha, Projeto, Recurso, Transformacao};
    use std::collections::BTreeMap;

    let mut projeto = Projeto::novo("Credito");
    let mut ids = None;
    projeto
        .transacao("Objeto com crédito", |tx| {
            let ambiente = tx.inserir(Ambiente {
                nome: "A".into(),
                pe_direito: 2600.0,
                ordem: 1,
                etiquetas: vec![],
                nivel: None,
                codigo: 0,
            });
            let rec_a = tx.inserir(Recurso {
                hash: "a".repeat(64),
                extensao: "glb".into(),
                nome_original: "a.glb".into(),
            });
            let rec_b = tx.inserir(Recurso {
                hash: "b".repeat(64),
                extensao: "glb".into(),
                nome_original: "b.glb".into(),
            });
            let objeto = tx.inserir(ObjetoMalha {
                credito: Some(CreditoDoObjeto {
                    alterado: "malha sem mudança; cor ajustada".into(),
                    ..credito_esperado()
                }),
                parametrico: None,
                ambiente,
                recurso: rec_a,
                nome: "Cadeira".into(),
                posicao: Transformacao::translacao(0.0, 0.0, 0.0),
                dicas: None,
                etiquetas: vec![],
                partes_ocultas: vec![],
                mm_por_unidade: None,
                impressoes_das_partes: vec![],
                quarentena: None,
                partes_em_quarentena: vec![],
                impressoes_das_partes_em_quarentena: vec![],
                liberado_pela_pessoa: false,
                recurso_original: None,
                arquivo_original: None,
                laudo: None,
            });
            ids = Some((objeto, rec_b));
            Ok(())
        })
        .expect("transação do projeto de teste");
    let (objeto, rec_b) = ids.expect("ids");
    let (s, _) = Sessao::de_arquivo(projeto, &BTreeMap::new());
    (s, objeto, rec_b)
}

#[test]
fn trocar_a_malha_do_bloco_soma_partes_removidas_no_credito_e_desfazer_devolve() {
    let (mut s, objeto, rec_b) = sessao_com_objeto_creditado();
    s.trocar_recurso(objeto, rec_b, None)
        .expect("troca o recurso do bloco");
    assert_eq!(
        s.projeto()
            .obter(objeto)
            .and_then(|o| o.credito.as_ref().map(|c| c.alterado.clone())),
        Some("cor ajustada; partes removidas no Axiordos Arq".to_owned()),
        "a malha mudou: a frase sem mudança sai e a troca entra uma vez"
    );
    s.desfazer().expect("desfaz a troca");
    assert_eq!(
        s.projeto()
            .obter(objeto)
            .and_then(|o| o.credito.as_ref().map(|c| c.alterado.clone())),
        Some("malha sem mudança; cor ajustada".to_owned()),
        "desfazer devolve o texto do licenciador"
    );
}
