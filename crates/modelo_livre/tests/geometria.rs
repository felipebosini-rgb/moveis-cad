//! A geometria do modelo livre no projeto (etapa 1B): ida e volta com o núcleo real, o prazo que não vai,
//! o formato recusado, e a ponta a ponta: cada operação uma transação, o desfazer e o refazer comparados em
//! cada passo, o `.axarq` salvo, reaberto e a edição continuada.

use std::collections::BTreeMap;
use std::io::Cursor;
use std::time::Duration;

use arquivo::{Conteiner, ConteinerZip, DataHora, Limites, Manifesto, NOME_FORMATO, Pacote};
use glam::DVec3;
use modelo::{
    Ambiente, GeometriaLivre, Historico, Id, ObjetoLivre, Projeto, Registro, Transformacao, Uuid,
    VERSAO_FORMATO,
};
use modelo_livre::{ErroLivre, ModeloLivre, de_geometria, para_geometria};
use sketchcraft::csg;
use sketchcraft::model::{Id as IdNucleo, Model};

fn p(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn rect(x: f64, y: f64, w: f64, h: f64, z: f64) -> Vec<DVec3> {
    vec![
        p(x, y, z),
        p(x + w, y, z),
        p(x + w, y + h, z),
        p(x, y + h, z),
    ]
}

fn caixa(x: f64, y: f64, z: f64, w: f64, d: f64, h: f64) -> Vec<csg::Poly> {
    csg::prism(&rect(x, y, w, d, z), p(0.0, 0.0, h), None)
}

/// Um modelo com uma caixa; devolve o modelo e o grupo da caixa.
fn com_caixa() -> (ModeloLivre, IdNucleo) {
    let mut m = ModeloLivre::novo();
    let g = m
        .operar(None, |m| {
            csg::to_group(m, &caixa(0.0, 0.0, 0.0, 0.60, 0.40, 0.72), "carcaça")
        })
        .expect("a caixa entra");
    (m, g)
}

fn texto(m: &ModeloLivre) -> String {
    serde_json::to_string(m.modelo()).expect("o modelo se escreve")
}

fn projeto_vazio() -> (Projeto, Id<ObjetoLivre>) {
    let mut projeto = Projeto::novo("obra");
    let (ambiente, _) = projeto
        .transacao("ambiente", |tx| {
            Ok(tx.inserir(Ambiente {
                codigo: 0,
                nome: "Sala".into(),
                pe_direito: 2600.0,
                ordem: 1,
                nivel: None,
                etiquetas: vec![],
            }))
        })
        .unwrap();
    let (id, _) = projeto
        .transacao("modelo livre", |tx| {
            Ok(tx.inserir(ObjetoLivre {
                ambiente,
                nome: "Carcaça".into(),
                posicao: Transformacao::identidade(),
                geometria: GeometriaLivre::vazia(),
                etiquetas: Vec::new(),
            }))
        })
        .unwrap();
    (projeto, id)
}

/// Põe a geometria de `m` no objeto do projeto, numa transação com o nome dado.
fn gravar(projeto: &mut Projeto, id: Id<ObjetoLivre>, m: &ModeloLivre, nome: &str) -> Registro {
    let geometria = para_geometria(m).expect("a geometria se lê");
    let (_, registro) = projeto
        .transacao(nome, |tx| {
            tx.alterar(id, |o| o.geometria = geometria.clone())
        })
        .expect("a transação passa");
    registro
}

#[test]
fn ida_e_volta_com_o_nucleo_e_identica() {
    let (m, _) = com_caixa();
    let geo = para_geometria(&m).unwrap();
    assert_eq!(geo.formato, 1);
    let (volta, reparos) = de_geometria(&geo).unwrap();
    assert!(reparos.is_empty(), "{reparos:?}");
    assert_eq!(
        texto(&volta),
        texto(&m),
        "o modelo volta igual, número a número"
    );
    assert_eq!(para_geometria(&volta).unwrap(), geo);
}

#[test]
fn prazo_do_nucleo_nao_vai_para_a_geometria() {
    let modelo = Model {
        deadline: Some(sketchcraft::clock::Instant::now() + Duration::from_secs(3600)),
        ..Model::default()
    };
    let (m, _) = ModeloLivre::de_model(modelo).expect("modelo vazio com prazo");
    let geo = para_geometria(&m).unwrap();
    let texto = serde_json::to_string(&geo).unwrap();
    assert!(!texto.contains("deadline"), "{texto}");
}

#[test]
fn formato_desconhecido_e_recusado_sem_ler_o_modelo() {
    let (m, _) = com_caixa();
    let mut geo = para_geometria(&m).unwrap();
    geo.formato = 2;
    let erro = de_geometria(&geo).unwrap_err();
    assert!(matches!(erro.0, ErroLivre::Geometria(_)), "{erro:?}");
}

#[test]
fn secao_que_o_nucleo_nao_le_e_recusada() {
    let (m, _) = com_caixa();
    let mut geo = para_geometria(&m).unwrap();
    geo.secoes.insert(
        "vertices".to_owned(),
        modelo::Secao::Valor(modelo::ValorLivre::novo(serde_json::json!("nao e tabela"))),
    );
    let erro = de_geometria(&geo).unwrap_err();
    assert!(matches!(erro.0, ErroLivre::Geometria(_)), "{erro:?}");
}

/// A ponta a ponta com o núcleo real: uma caixa, puxar uma face, girar, apagar uma aresta; cada passo uma
/// transação; desfazer tudo e refazer tudo, comparando o projeto em cada passo; salvar em `.axarq`, reabrir,
/// continuar editando.
#[test]
fn ponta_a_ponta_com_o_nucleo_real() {
    let (mut m, gid) = com_caixa();
    let (mut projeto, id) = projeto_vazio();
    let mut historico = Historico::novo(100);
    let mut estados = vec![projeto.clone()];

    // Passo 1: a caixa entra (a primeira geometria do objeto).
    let r = gravar(&mut projeto, id, &m, "inserir caixa");
    historico.registrar(r);
    estados.push(projeto.clone());

    // Passo 2: puxar a face de cima.
    let topo = m
        .modelo()
        .faces
        .iter()
        .find(|(_, f)| {
            f.group == Some(gid) && f.outer.iter().all(|v| m.modelo().vertices[v].p.z > 0.7)
        })
        .map(|(id, _)| *id)
        .expect("a face de cima");
    m.operar_mantendo_solido(None, |m| m.pushpull(topo, 0.2))
        .expect("puxar");
    let r = gravar(&mut projeto, id, &m, "puxar");
    historico.registrar(r);
    estados.push(projeto.clone());

    // Passo 3: girar a peça.
    m.operar_mantendo_solido(None, |m| m.rotate(&[gid], DVec3::ZERO, DVec3::Z, 33.0))
        .expect("girar");
    let r = gravar(&mut projeto, id, &m, "girar");
    historico.registrar(r);
    estados.push(projeto.clone());

    // Passo 4: apagar uma aresta (abre o sólido: o núcleo aceita, a porta de `operar` também).
    let aresta = *m.modelo().edges.keys().next().expect("há arestas");
    m.operar(None, |m| m.delete(&[aresta]))
        .expect("apagar aresta");
    let r = gravar(&mut projeto, id, &m, "apagar aresta");
    historico.registrar(r);
    estados.push(projeto.clone());
    let geometria_final = para_geometria(&m).unwrap();

    // Cada passo mudou o projeto (senão o desfazer não teria o que provar).
    assert!(estados.windows(2).all(|w| w[0] != w[1]));

    // Desfaz tudo, conferindo cada passo.
    for esperado in estados[..estados.len() - 1].iter().rev() {
        historico.desfazer(&mut projeto).expect("desfaz");
        assert_eq!(&projeto, esperado, "o desfazer volta ao passo anterior");
    }
    // Refaz tudo, conferindo cada passo.
    for esperado in &estados[1..] {
        historico.refazer(&mut projeto).expect("refaz");
        assert_eq!(&projeto, esperado, "o refazer leva ao passo seguinte");
    }
    assert_eq!(
        projeto.vista().obter(id).unwrap().geometria,
        geometria_final,
        "refeito, a geometria é a do último passo"
    );

    // Salvar em .axarq (o pacote e o ZIP do arquivo), reabrir e continuar editando.
    let pacote = Pacote {
        manifesto: Manifesto {
            formato: NOME_FORMATO.into(),
            versao_formato: VERSAO_FORMATO,
            versao_programa: "teste".into(),
            criado_em: DataHora::de_segundos(0),
            gravado_em: DataHora::de_segundos(0),
            id_projeto: Uuid::from_u128(1),
            id_gravacao: Uuid::from_u128(2),
        },
        projeto: projeto.clone(),
        miniatura: None,
        recursos: BTreeMap::new(),
        recursos_corrompidos: Vec::new(),
        laudos: BTreeMap::new(),
    };
    let entradas = pacote.para_entradas().unwrap();
    let mut arquivo = Cursor::new(Vec::new());
    ConteinerZip.escrever(&entradas, &mut arquivo).unwrap();
    let bytes = arquivo.into_inner();
    let lidas = ConteinerZip
        .ler(&mut Cursor::new(bytes.as_slice()), &Limites::default())
        .unwrap();
    let relido = Pacote::de_entradas(lidas, &Limites::default()).unwrap();
    assert_eq!(relido.projeto, projeto, "o arquivo devolve o mesmo projeto");

    let geo = relido.projeto.vista().obter(id).unwrap().geometria.clone();
    let (mut continuado, reparos) = de_geometria(&geo).unwrap();
    assert!(reparos.is_empty());
    assert_eq!(texto(&continuado), texto(&m));
    continuado
        .operar_mantendo_solido(None, |m| m.rotate(&[gid], DVec3::ZERO, DVec3::Z, 15.0))
        .expect("girar depois de reabrir");
    let mut reaberto = relido.projeto.clone();
    gravar(&mut reaberto, id, &continuado, "girar depois de reabrir");
    assert_eq!(
        para_geometria(&continuado).unwrap(),
        reaberto.vista().obter(id).unwrap().geometria
    );
}
