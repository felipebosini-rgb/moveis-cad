//! O exemplo da versão 22 do formato (D7, parte 2): o corte do prédio (`EscopoDaVista::Predio`), uma
//! planta do caderno de cada conteúdo (`TipoDaVista::PlantaDoCaderno`) e a cota de um desenho livre
//! de vista, ligada a um nível (`ReferenciaObjeto::Nivel`), abre, é igual ao esperado, faz ida e volta
//! sem perda; e o programa atual recusa arquivo de versão mais nova.
//!
//! O JSON de cada variante nova está congelado em `crates/modelo/tests/vista_v22.rs`. Este exemplo
//! congela o pacote inteiro.
//!
//! O exemplo são as **entradas** do pacote, soltas em `tests/dados/v22/`, e o arquivo ZIP real
//! `tests/dados/exemplo-v22.axarq` (gravado pelo programa de hoje e **nunca mais regravado**). O
//! projeto é o [`projeto_completo_v22`], que é o [`projeto_completo_v17`] com as vistas novas.
//!
//! Para gravar (só ao criar o exemplo; recusa se já existe):
//! `GRAVAR_EXEMPLO=1 cargo test -p arquivo --test formato_v22 -- --ignored`.

mod comum;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use arquivo::*;
use comum::*;
use modelo::{
    ConteudoDaPlanta, Cota, DefinicaoDeVista, Desenho2D, Documento2D, DonoDesenho, Entidade2D,
    EscalaDaVista, EscopoDaVista, Forma2D, Id, IdQualquer, LadoDoOlhar, LigacaoObjeto, NomeTabela,
    PontoPlanta, Projeto, ReferenciaObjeto, TipoCota, TipoDaVista, Uuid, VERSAO_FORMATO, Vetor3D,
};

fn fixo<T>(n: u128) -> Id<T> {
    Id::de_uuid(Uuid::from_u128(n))
}

/// O projeto do exemplo da versão 22: o da versão 17 mais o corte do prédio, uma planta do caderno de
/// cada conteúdo no nível da casa, e a cota de um desenho livre do corte (ligada ao nível).
pub fn projeto_completo_v22() -> Projeto {
    let mut p = projeto_completo_v17();
    let nivel: Id<modelo::Nivel> = p
        .niveis()
        .iter()
        .next()
        .map(|(id, _)| id)
        .expect("o exemplo tem um nível");
    p.transacao("vistas do formato 22", |tx| {
        tx.inserir_com_id(
            fixo(0x500),
            DefinicaoDeVista::nova(
                "Corte AA",
                EscalaDaVista::nova(50).unwrap(),
                TipoDaVista::Corte {
                    escopo: EscopoDaVista::Predio,
                    de: PontoPlanta::novo(0.0, 0.0),
                    ate: PontoPlanta::novo(4000.0, 0.0),
                    olhar: LadoDoOlhar::ParaEsquerda,
                },
            ),
        )?;
        for (k, (nome, conteudo)) in [
            ("Planta baixa do caderno", ConteudoDaPlanta::SemMoveis),
            ("Demolir e construir", ConteudoDaPlanta::DemolirEConstruir),
            ("Pontos", ConteudoDaPlanta::Pontos),
        ]
        .into_iter()
        .enumerate()
        {
            tx.inserir_com_id(
                fixo(0x501 + k as u128),
                DefinicaoDeVista::nova(
                    nome,
                    EscalaDaVista::nova(50).unwrap(),
                    TipoDaVista::PlantaDoCaderno {
                        escopo: EscopoDaVista::Nivel { nivel: Some(nivel) },
                        conteudo,
                    },
                ),
            )?;
        }
        // Desenho livre do corte AA: uma cota do piso ao topo do pé-direito do nível.
        let mut cota = Cota {
            tipo: TipoCota::Linear,
            estilo: "AX-COTA".into(),
            ponto13: Vetor3D::novo(0.0, 0.0, 0.0),
            ponto14: Vetor3D::novo(0.0, 2800.0, 0.0),
            ..Cota::default()
        };
        let no_nivel = |topo: bool| LigacaoObjeto {
            objeto: IdQualquer {
                tabela: NomeTabela::Niveis,
                id: nivel.uuid(),
            },
            referencia: ReferenciaObjeto::Nivel { topo, fim: false },
            vista: 0,
        };
        cota.ligacoes[0].objeto = Some(no_nivel(false));
        cota.ligacoes[1].objeto = Some(no_nivel(true));
        let mut documento = Documento2D::novo();
        let mut e = Entidade2D::nova(Forma2D::Cota(cota));
        e.id = fixo(0x511);
        e.comuns.camada = "AX-COTA".into();
        documento.modelo.push(e);
        tx.inserir_com_id(
            fixo(0x510),
            Desenho2D {
                dono: DonoDesenho::Vista { vista: fixo(0x500) },
                nome: "Cotas do corte AA".into(),
                documento,
                origem: modelo::OrigemDesenho::Livre,
            },
        )?;
        Ok(())
    })
    .expect("exemplo v22 válido");
    p
}

/// SHA-256 de `exemplo-v22.axarq`. Se mudar, alguém regravou o arquivo (proibido).
const SHA256_DO_EXEMPLO_V22: &str =
    "bfb7c4b01e8c14657e2f699d4b819ea1f01503c92778f9ce6426601f5dda53ea";

const MINIATURA: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4,
    0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8, 0xcf, 0xc0, 0xf0,
    0x1f, 0x00, 0x05, 0x00, 0x01, 0xff, 0x89, 0x99, 0x3d, 0x1d, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45,
    0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

const NOME_LAUDO_V22: &str =
    "60303ae22b998861bce3b28f33eec1be758a213c86c93c076dbe9f558c11c752-1000-v1.json";

const TEXTO_LAUDO_V21: &str = r#"{
  "versao_regras": 1,
  "decisao": "quarentena",
  "achados": [
    { "codigo": "B01", "mensagem": "bloco acima do limite de triângulos" },
    { "codigo": "B04", "mensagem": "dimensão fora de escala" }
  ]
}
"#;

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
    recursos.insert(
        "0682c5f2076f099c34cfdd15a9e063849ed437a49677e6fcc5b4198c76575be5.glb".to_owned(),
        b"original".to_vec(),
    );
    let mut laudos = BTreeMap::new();
    laudos.insert(
        NOME_LAUDO_V22.to_owned(),
        TEXTO_LAUDO_V21.as_bytes().to_vec(),
    );
    Pacote {
        manifesto: manifesto_fixo(),
        projeto: projeto_completo_v22(),
        miniatura: Some(MINIATURA.to_vec()),
        recursos,
        recursos_corrompidos: Vec::new(),
        laudos,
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

#[test]
fn exemplo_v22_abre_e_e_igual_ao_esperado() {
    let entradas = ler_pasta(&dados("v22"));
    let lido =
        Pacote::de_entradas(entradas.clone(), &Limites::default()).expect("o exemplo v22 abre");
    assert_eq!(lido, esperado());
    assert_eq!(lido.manifesto.versao_formato, VERSAO_FORMATO);

    // O que o programa grava (as entradas do pacote esperado) é a pasta do exemplo, byte a byte.
    let mut gravado = esperado().para_entradas().unwrap();
    gravado.sort_by(|a, b| a.nome.cmp(&b.nome));
    let sem_cr = |v: Vec<Entrada>| -> Vec<Entrada> {
        v.into_iter()
            .map(|mut e| {
                if e.nome.ends_with(".json") {
                    e.bytes.retain(|&b| b != b'\r');
                }
                e
            })
            .collect()
    };
    assert_eq!(gravado, sem_cr(entradas));
}

#[test]
fn exemplo_v22_abre_como_documento_e_preserva_laudos() {
    let pasta = PastaTemp::nova("v22");
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("exemplo.axarq");
    fs::write(&caminho, em_bytes(&ler_pasta(&dados("v22")))).unwrap();
    let a = aberto(Documento::abrir(&caminho, configuracao(&relogio)).unwrap());
    assert_eq!(a.projeto, projeto_completo_v22());
    assert!(a.avisos.is_empty(), "{:?}", a.avisos);
    assert_eq!(a.documento.id_projeto(), manifesto_fixo().id_projeto);
    assert_eq!(a.documento.miniatura(), Some(MINIATURA));
    assert_eq!(a.documento.recursos(), &esperado().recursos);
    assert_eq!(a.documento.laudos(), &esperado().laudos);

    let mut doc = a.documento;
    doc.salvar(&a.projeto).unwrap();
    let bytes = fs::read(&caminho).unwrap();
    let relido = Pacote::de_entradas(
        ConteinerDeTeste
            .ler(&mut std::io::Cursor::new(&bytes[..]), &Limites::default())
            .unwrap(),
        &Limites::default(),
    )
    .unwrap();
    assert_eq!(relido.projeto, esperado().projeto);
    assert_eq!(relido.miniatura, esperado().miniatura);
    assert_eq!(relido.recursos, esperado().recursos);
    assert_eq!(relido.laudos, esperado().laudos);
}

#[test]
fn exemplo_v22_axarq_nao_foi_regravado() {
    let bytes = fs::read(dados("exemplo-v22.axarq")).expect("o exemplo da versão 22 existe");
    assert_eq!(hash_sha256(&bytes), SHA256_DO_EXEMPLO_V22);
}

#[test]
fn exemplo_v22_axarq_e_um_zip_real_que_abre_e_e_igual_ao_esperado() {
    let bytes = fs::read(dados("exemplo-v22.axarq")).expect("o exemplo da versão 22 existe");
    assert_eq!(&bytes[..4], b"PK\x03\x04");
    let entradas = ConteinerZip
        .ler(&mut std::io::Cursor::new(&bytes[..]), &Limites::default())
        .expect("o ZIP do exemplo v22 abre");
    let nomes: Vec<&str> = entradas.iter().map(|e| e.nome.as_str()).collect();
    let esperadas = esperado().para_entradas().unwrap();
    let nomes_esperados: Vec<&str> = esperadas.iter().map(|e| e.nome.as_str()).collect();
    assert_eq!(nomes, nomes_esperados);
    let lido = Pacote::de_entradas(entradas, &Limites::default()).expect("o exemplo v22 abre");
    assert_eq!(lido, esperado());
    assert_eq!(lido.manifesto.versao_formato, VERSAO_FORMATO);
    assert_eq!(lido.miniatura.as_deref(), Some(MINIATURA));
}

#[test]
fn versao_futura_e_recusada_pelo_programa_atual() {
    let futura = VERSAO_FORMATO + 1;
    let mut entradas = esperado().para_entradas().unwrap();
    let manifesto = entradas
        .iter_mut()
        .find(|e| e.nome == NOME_MANIFESTO)
        .unwrap();
    let mut v: serde_json::Value = serde_json::from_slice(&manifesto.bytes).unwrap();
    v["versao_formato"] = serde_json::json!(futura);
    manifesto.bytes = serde_json::to_vec_pretty(&v).unwrap();

    let err = Pacote::de_entradas(entradas, &Limites::default())
        .expect_err("arquivo de versão mais nova precisa ser recusado");
    assert!(
        matches!(
            err,
            ErroPacote::VersaoMaisNova {
                arquivo,
                programa,
            } if arquivo == futura && programa == VERSAO_FORMATO
        ),
        "erro inesperado: {err:?}"
    );
}

#[test]
#[ignore = "grava os exemplos v22 que ainda não existem (nunca regrava)"]
fn gravar_exemplo_v22() {
    if std::env::var_os("GRAVAR_EXEMPLO").is_none() {
        panic!("defina GRAVAR_EXEMPLO=1 para gravar os exemplos da versão 22");
    }
    let pasta = dados("v22");
    let zip_caminho = dados("exemplo-v22.axarq");
    assert!(
        !pasta.exists() && !zip_caminho.exists(),
        "os exemplos v22 já existem — nunca regrave"
    );
    let entradas = esperado().para_entradas().unwrap();
    for e in &entradas {
        let destino = pasta.join(&e.nome);
        fs::create_dir_all(destino.parent().unwrap()).unwrap();
        fs::write(&destino, &e.bytes).unwrap();
    }
    let mut buf = std::io::Cursor::new(Vec::new());
    ConteinerZip.escrever(&entradas, &mut buf).unwrap();
    let bytes = buf.into_inner();
    fs::write(&zip_caminho, &bytes).unwrap();
    println!("SHA256_DO_EXEMPLO_V22 = {}", hash_sha256(&bytes));
}
