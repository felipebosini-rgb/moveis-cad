//! O exemplo da versão 27 do formato (D8, M1a): um projeto com as sete vistas de detalhamento de
//! marcenaria (`TipoDaVista::DetalheDeMarcenaria`, uma por `ConteudoDaMarcenaria`, e um segundo corte) e
//! uma cota da vista externa ligada a dois cantos de chapas do móvel (`ReferenciaObjeto::Chapa`) abre, é
//! igual ao esperado e faz ida e volta sem perda; a novidade da 27, o bloco `0x5c0` com a impressão
//! digital do arquivo recebido (`arquivo_original`), também; o projeto da versão 26 abre e, regravado,
//! muda só o número da versão; o programa atual recusa arquivo de versão mais nova.
//!
//! O exemplo são as **entradas** do pacote, soltas em `tests/dados/v27/`, e o ZIP real
//! `tests/dados/exemplo-v27.axarq` (gravado pelo programa de hoje e **nunca mais regravado**).
//!
//! Para gravar (só ao criar o exemplo; recusa se já existe):
//! `GRAVAR_EXEMPLO=1 cargo test -p arquivo --test formato_v27 -- --ignored`.

mod comum;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use arquivo::*;
use comum::*;
use modelo::{
    ArquivoRecebido, Chapa, Comodo, ConteudoDaMarcenaria, Cota, CreditoDoObjeto, DefinicaoDeVista,
    Desenho2D, Documento2D, DonoDesenho, Entidade2D, EscalaDaVista, Forma2D, FormatoDaPrancha, Id,
    IdQualquer, LigacaoObjeto, MAX_PRANCHAS, Medida, Movel, NomeTabela, ObjetoMalha, PontoPlanta,
    Prancha, Projeto, ReferenciaObjeto, TipoCota, TipoDaVista, Uuid, VERSAO_FORMATO, Vetor3D,
};
use serde_json::Value;

fn fixo<T>(n: u128) -> Id<T> {
    Id::de_uuid(Uuid::from_u128(n))
}

/// O crédito do objeto de exemplo: a mesma forma que o acervo grava para uma obra CC-BY 4.0.
fn credito_do_exemplo() -> CreditoDoObjeto {
    CreditoDoObjeto {
        titulo: "Geladeira de teste (original)".into(),
        autor: "Autora de Teste".into(),
        url: "https://exemplo.org/obras/geladeira".into(),
        licenca: "CC-BY-4.0".into(),
        alterado: "redimensionada e sem a porta".into(),
        fonte: "Acervo de exemplo".into(),
        aviso: None,
    }
}

/// As duas medidas travadas da cozinha (`0x22`) do exemplo (como no formato 25).
pub fn medidas_do_exemplo() -> Vec<modelo::MedidaTravada> {
    vec![
        modelo::MedidaTravada {
            de: PontoPlanta::novo(0.0, 0.0),
            ate: PontoPlanta::novo(3200.5, 0.0),
        },
        modelo::MedidaTravada {
            de: PontoPlanta::novo(1000.0, 2000.0),
            ate: PontoPlanta::novo(1000.0, 3500.0),
        },
    ]
}

/// As sete vistas de marcenaria do exemplo, todas do móvel `0x78` (a Torre, com três trechos): a externa,
/// a interna do trecho A, dois cortes (um com a posição do plano, outro sem, que o programa escolhe), os
/// dois quadros (peças e ferragens, esta na folha 2) e a ficha da chapa `0x500`, que é do próprio móvel.
/// Os números das vistas são `0x5a0` a `0x5a6`; a cota e o desenho dela são `0x5b0` e `0x5b1`.
pub fn vistas_do_exemplo() -> Vec<(&'static str, DefinicaoDeVista)> {
    let movel: Id<Movel> = fixo(0x78);
    let escala = |d: u32| EscalaDaVista::nova(d).expect("escala normalizada");
    vec![
        (
            "Externa de Torre",
            DefinicaoDeVista::nova(
                "Externa de Torre",
                escala(10),
                TipoDaVista::DetalheDeMarcenaria {
                    movel,
                    conteudo: ConteudoDaMarcenaria::Externa,
                },
            ),
        ),
        (
            "Interna de Torre",
            DefinicaoDeVista::nova(
                "Interna de Torre",
                escala(10),
                TipoDaVista::DetalheDeMarcenaria {
                    movel,
                    conteudo: ConteudoDaMarcenaria::Interna { trecho: 0 },
                },
            ),
        ),
        (
            "Corte de Torre, trecho A",
            DefinicaoDeVista::nova(
                "Corte de Torre, trecho A",
                escala(10),
                TipoDaVista::DetalheDeMarcenaria {
                    movel,
                    conteudo: ConteudoDaMarcenaria::Corte {
                        trecho: 0,
                        posicao: Some(Medida::de_mm(600.0).expect("medida válida")),
                    },
                },
            ),
        ),
        (
            "Corte de Torre, trecho B",
            DefinicaoDeVista::nova(
                "Corte de Torre, trecho B",
                escala(10),
                TipoDaVista::DetalheDeMarcenaria {
                    movel,
                    conteudo: ConteudoDaMarcenaria::Corte {
                        trecho: 1,
                        posicao: None,
                    },
                },
            ),
        ),
        (
            "Peças de Torre",
            DefinicaoDeVista::nova(
                "Peças de Torre",
                escala(1),
                TipoDaVista::DetalheDeMarcenaria {
                    movel,
                    conteudo: ConteudoDaMarcenaria::QuadroDePecas { pagina: 0 },
                },
            ),
        ),
        (
            "Ferragens de Torre, folha 2",
            DefinicaoDeVista::nova(
                "Ferragens de Torre, folha 2",
                escala(1),
                TipoDaVista::DetalheDeMarcenaria {
                    movel,
                    conteudo: ConteudoDaMarcenaria::QuadroDeFerragens { pagina: 1 },
                },
            ),
        ),
        (
            "Ficha de peça",
            DefinicaoDeVista::nova(
                "Ficha de peça",
                escala(5),
                TipoDaVista::DetalheDeMarcenaria {
                    movel,
                    conteudo: ConteudoDaMarcenaria::FichaDePeca {
                        chapa: fixo::<Chapa>(0x500),
                    },
                },
            ),
        ),
    ]
}

/// A cota linear da vista externa (`0x5a0`): a ponta 0 no canto de menor X, Y e Z da chapa lateral `0x500`;
/// a ponta 1 no canto de maior X, Y e Z da porta `0x502`. Duas chapas diferentes do mesmo móvel.
pub fn cota_do_exemplo() -> Cota {
    let canto = |chapa: u128, x_max: bool, y_max: bool, z_max: bool| LigacaoObjeto {
        objeto: IdQualquer {
            tabela: NomeTabela::Chapas,
            id: fixo::<Chapa>(chapa).uuid(),
        },
        referencia: ReferenciaObjeto::Chapa {
            x_max,
            y_max,
            z_max,
        },
        vista: 0,
    };
    let mut cota = Cota {
        tipo: TipoCota::Linear,
        estilo: "AX-COTA".into(),
        ponto13: Vetor3D::novo(0.0, 0.0, 0.0),
        ponto14: Vetor3D::novo(2070.0, 0.0, 0.0),
        ..Cota::default()
    };
    cota.ligacoes[0].objeto = Some(canto(0x500, false, false, false));
    cota.ligacoes[1].objeto = Some(canto(0x502, true, true, true));
    cota
}

/// O projeto do exemplo da versão 27: o da versão 25 (o da 17, com o crédito CC-BY 4.0 e as duas medidas
/// travadas da cozinha) mais as sete vistas de marcenaria, a cota ligada a chapas e o bloco `0x5c0`, com a
/// impressão digital do arquivo recebido (`arquivo_original`), que é a novidade da 27. Os exemplos antigos
/// são de `tests/dados/`.
pub fn projeto_completo_v27() -> Projeto {
    let mut p = projeto_completo_v17();
    let id_malha: Id<ObjetoMalha> = fixo(0x3c);
    p.transacao("crédito do objeto do acervo do formato 24", |tx| {
        tx.alterar(id_malha, |m| {
            m.credito = Some(credito_do_exemplo());
        })?;
        Ok(())
    })
    .expect("exemplo v27 válido");
    p.transacao("medidas travadas da cozinha do formato 25", |tx| {
        tx.alterar(fixo::<Comodo>(0x22), |c| {
            c.medidas_travadas = medidas_do_exemplo();
        })?;
        Ok(())
    })
    .expect("exemplo v27 válido");
    p.transacao("vistas de detalhamento de marcenaria do formato 26", |tx| {
        for (n, (_, definicao)) in vistas_do_exemplo().into_iter().enumerate() {
            tx.inserir_com_id(fixo(0x5a0 + n as u128), definicao)?;
        }
        let mut documento = Documento2D::novo();
        let mut e = Entidade2D::nova(Forma2D::Cota(cota_do_exemplo()));
        e.id = fixo(0x5b1);
        e.comuns.camada = "AX-COTA".into();
        documento.modelo.push(e);
        tx.inserir_com_id(
            fixo(0x5b0),
            Desenho2D {
                dono: DonoDesenho::Vista { vista: fixo(0x5a0) },
                nome: "Cota da externa de Torre".into(),
                documento,
                origem: modelo::OrigemDesenho::Livre,
            },
        )?;
        Ok(())
    })
    .expect("exemplo v27 válido");
    let bloco_antigo = p
        .malhas()
        .obter(fixo::<ObjetoMalha>(0x3c))
        .expect("o bloco 0x3c existe no exemplo")
        .clone();
    p.transacao(
        "impressão digital do arquivo recebido do formato 27",
        |tx| {
            let mut bloco = bloco_antigo.clone();
            bloco.nome = "Residência de exemplo".into();
            bloco.recurso_original = None;
            bloco.credito = None;
            bloco.arquivo_original = Some(ArquivoRecebido::novo(
                "residencia-de-exemplo.skp",
                240_123_456,
                hash_sha256(b"original"),
            ));
            tx.inserir_com_id(fixo(0x5c0), bloco)?;
            Ok(())
        },
    )
    .expect("exemplo v27 válido");
    p
}

/// Confere os dois casos do formato 27 depois de abrir, ou de salvar e reabrir: o bloco antigo `0x3c`
/// segue com o `recurso_original` dele e sem impressão digital; o bloco novo `0x5c0` tem a impressão
/// digital e nenhum `recurso_original`.
fn confere_os_dois_casos(projeto: &Projeto) {
    let antigo = projeto
        .malhas()
        .obter(fixo::<ObjetoMalha>(0x3c))
        .expect("o bloco 0x3c existe");
    assert!(
        antigo.recurso_original.is_some(),
        "o bloco antigo segue com o recurso original"
    );
    assert_eq!(antigo.arquivo_original, None);
    let novo = projeto
        .malhas()
        .obter(fixo::<ObjetoMalha>(0x5c0))
        .expect("o bloco 0x5c0 existe");
    assert_eq!(novo.recurso_original, None);
    assert_eq!(
        novo.arquivo_original,
        Some(ArquivoRecebido::novo(
            "residencia-de-exemplo.skp",
            240_123_456,
            hash_sha256(b"original"),
        ))
    );
}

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
        NOME_LAUDO_V27.to_owned(),
        TEXTO_LAUDO_V27.as_bytes().to_vec(),
    );
    Pacote {
        manifesto: manifesto_fixo(),
        projeto: projeto_completo_v27(),
        miniatura: Some(MINIATURA.to_vec()),
        recursos,
        recursos_corrompidos: Vec::new(),
        laudos,
    }
}

const MINIATURA: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4,
    0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8, 0xcf, 0xc0, 0xf0,
    0x1f, 0x00, 0x05, 0x00, 0x01, 0xff, 0x89, 0x99, 0x3d, 0x1d, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45,
    0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

const NOME_LAUDO_V27: &str =
    "60303ae22b998861bce3b28f33eec1be758a213c86c93c076dbe9f558c11c752-1000-v1.json";

const TEXTO_LAUDO_V27: &str = r#"{
  "versao_regras": 1,
  "decisao": "quarentena",
  "achados": [
    { "codigo": "B01", "mensagem": "bloco acima do limite de triângulos" },
    { "codigo": "B04", "mensagem": "dimensão fora de escala" }
  ]
}
"#;

/// SHA-256 de `exemplo-v27.axarq`. Se mudar, alguém regravou o arquivo (proibido). Preenchido uma vez,
/// com a saída de `gravar_exemplo_v27`.
const SHA256_DO_EXEMPLO_V27: &str =
    "8a93f94f163e8de063bdb4a242021032c09da9c80f86353971697857a66aa66e";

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

/// Abre a pasta `v27` do exemplo como está gravada (sem tirar `\r` e sem trocar a versão) e confere com
/// o projeto esperado e com a versão do formato.
#[test]
fn exemplo_v27_abre_e_e_igual_ao_esperado() {
    let entradas = ler_pasta(&dados("v27"));
    let lido =
        Pacote::de_entradas(entradas.clone(), &Limites::default()).expect("o exemplo v27 abre");
    assert_eq!(lido, esperado());
    assert_eq!(lido.manifesto.versao_formato, VERSAO_FORMATO);
}

/// Gravar de novo o exemplo v27 dá o mesmo arquivo, byte a byte. O exemplo segue congelado: o rigor do
/// formato está aqui, não só nos valores lidos.
#[test]
fn exemplo_v27_regravado_e_igual_byte_a_byte() {
    let mut gravado = esperado().para_entradas().unwrap();
    gravado.sort_by(|a, b| a.nome.cmp(&b.nome));
    // O exemplo, sem `\r` nos `.json` e com o número da versão trocado para o atual, em texto.
    let mut exemplo = ler_pasta(&dados("v27"));
    for e in exemplo.iter_mut().filter(|e| e.nome.ends_with(".json")) {
        e.bytes.retain(|&b| b != b'\r');
        let texto = String::from_utf8(std::mem::take(&mut e.bytes)).expect("json em UTF-8");
        let trocado = texto
            .replace(
                "\"versao_formato\":27",
                &format!("\"versao_formato\":{VERSAO_FORMATO}"),
            )
            .replace(
                "\"versao_formato\": 27",
                &format!("\"versao_formato\": {VERSAO_FORMATO}"),
            );
        e.bytes = trocado.into_bytes();
    }
    assert_eq!(gravado, exemplo);
}

#[test]
fn exemplo_v27_abre_como_documento_e_confere_vistas_e_ligacao() {
    let pasta = PastaTemp::nova("v27");
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("exemplo.axarq");
    fs::write(&caminho, em_bytes(&ler_pasta(&dados("v27")))).unwrap();
    let a = aberto(Documento::abrir(&caminho, configuracao(&relogio)).unwrap());
    assert_eq!(a.projeto, projeto_completo_v27());
    // Abrir uma versão anterior avisa uma vez (o programa grava a versão atual ao salvar).
    assert!(
        matches!(
            a.avisos.as_slice(),
            [Aviso::ArquivoDeVersaoAnterior { arquivo: 27, programa }] if *programa == VERSAO_FORMATO
        ),
        "{:?}",
        a.avisos
    );
    confere_os_dois_casos(&a.projeto);
    // As sete vistas de marcenaria vêm do arquivo, com o conteúdo e a escala de cada uma.
    for (n, (nome, definicao)) in vistas_do_exemplo().into_iter().enumerate() {
        let lida = a
            .projeto
            .vistas()
            .obter(fixo(0x5a0 + n as u128))
            .unwrap_or_else(|| panic!("a vista {nome} existe no exemplo v27"));
        assert_eq!(lida, &definicao, "{nome}");
    }
    // A cota da externa vem do arquivo com as duas pontas ligadas a cantos de chapas diferentes.
    let desenho = a
        .projeto
        .desenhos()
        .obter(fixo(0x5b0))
        .expect("o desenho da cota existe no exemplo v27");
    let Forma2D::Cota(cota) = &desenho.documento.modelo[0].forma else {
        panic!("a entidade do desenho é uma cota");
    };
    assert_eq!(
        cota.ligacoes[0].objeto,
        cota_do_exemplo().ligacoes[0].objeto
    );
    assert_eq!(
        cota.ligacoes[1].objeto,
        cota_do_exemplo().ligacoes[1].objeto
    );
    assert_eq!(
        cota.ligacoes[1].objeto.as_ref().map(|l| l.referencia),
        Some(ReferenciaObjeto::Chapa {
            x_max: true,
            y_max: true,
            z_max: true,
        })
    );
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
    confere_os_dois_casos(&relido.projeto);
    assert_eq!(relido.miniatura, esperado().miniatura);
    assert_eq!(relido.recursos, esperado().recursos);
    assert_eq!(relido.laudos, esperado().laudos);
}

#[test]
fn exemplo_v27_axarq_nao_foi_regravado() {
    let bytes = fs::read(dados("exemplo-v27.axarq")).expect("o exemplo da versão 27 existe");
    assert_eq!(hash_sha256(&bytes), SHA256_DO_EXEMPLO_V27);
}

#[test]
fn exemplo_v27_axarq_e_um_zip_real_que_abre_e_e_igual_ao_esperado() {
    let bytes = fs::read(dados("exemplo-v27.axarq")).expect("o exemplo da versão 27 existe");
    assert_eq!(&bytes[..4], b"PK\x03\x04");
    let entradas = ConteinerZip
        .ler(&mut std::io::Cursor::new(&bytes[..]), &Limites::default())
        .expect("o ZIP do exemplo v27 abre");
    let nomes: Vec<&str> = entradas.iter().map(|e| e.nome.as_str()).collect();
    let esperadas = esperado().para_entradas().unwrap();
    let nomes_esperados: Vec<&str> = esperadas.iter().map(|e| e.nome.as_str()).collect();
    assert_eq!(nomes, nomes_esperados);
    let lido = Pacote::de_entradas(entradas, &Limites::default()).expect("o exemplo v27 abre");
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
    let mut v: Value = serde_json::from_slice(&manifesto.bytes).unwrap();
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

/// Um projeto da versão 26 (com as sete vistas de marcenaria e a cota a chapa) abre, mantém as vistas e,
/// regravado, muda só o número da versão nos dois JSON de topo: o resto das entradas fica igual, byte a byte.
#[test]
fn projeto_v26_regrava_so_a_versao() {
    let bytes = fs::read(dados("exemplo-v26.axarq")).expect("o exemplo da versão 26 existe");
    let original = ConteinerZip
        .ler(&mut std::io::Cursor::new(&bytes[..]), &Limites::default())
        .expect("o ZIP do exemplo v26 abre");
    let lido = Pacote::de_entradas(original.clone(), &Limites::default())
        .expect("o exemplo v26 abre no programa atual");
    for (n, (nome, definicao)) in vistas_do_exemplo().into_iter().enumerate() {
        assert_eq!(
            lido.projeto.vistas().obter(fixo(0x5a0 + n as u128)),
            Some(&definicao),
            "a vista {nome} continua no projeto antigo"
        );
    }
    assert_eq!(
        lido.projeto
            .obter(fixo::<Comodo>(0x22))
            .map(|c| c.medidas_travadas.clone()),
        Some(medidas_do_exemplo()),
        "as medidas travadas do formato 25 continuam"
    );
    let regravado = lido.para_entradas().unwrap();

    let mapa = |v: &[Entrada]| -> BTreeMap<String, Vec<u8>> {
        v.iter()
            .map(|e| (e.nome.clone(), e.bytes.clone()))
            .collect()
    };
    let (antigo, novo) = (mapa(&original), mapa(&regravado));
    assert_eq!(
        antigo.keys().collect::<Vec<_>>(),
        novo.keys().collect::<Vec<_>>(),
        "as mesmas entradas"
    );
    for (nome, bytes_antigos) in &antigo {
        let bytes_novos = &novo[nome];
        if nome == NOME_MANIFESTO || nome == "projeto.json" {
            let mut a: Value = serde_json::from_slice(bytes_antigos).unwrap();
            let mut b: Value = serde_json::from_slice(bytes_novos).unwrap();
            for v in [&mut a, &mut b] {
                if let Some(obj) = v.as_object_mut() {
                    obj.remove("versao_formato");
                }
                if let Some(meta) = v.get_mut("meta").and_then(Value::as_object_mut) {
                    meta.remove("versao_formato");
                }
            }
            assert_eq!(a, b, "{nome}: só o número da versão muda");
        } else {
            assert_eq!(bytes_novos, bytes_antigos, "{nome} fica igual");
        }
    }
    let versao_nova = |m: &BTreeMap<String, Vec<u8>>| -> u64 {
        serde_json::from_slice::<Value>(&m[NOME_MANIFESTO]).unwrap()["versao_formato"]
            .as_u64()
            .unwrap()
    };
    assert_eq!(versao_nova(&antigo), 26);
    assert_eq!(versao_nova(&novo), u64::from(VERSAO_FORMATO));
}

/// Um projeto com `MAX_PRANCHAS` pranchas, cada uma com o seu desenho (como o programa cria: a
/// prancha e o desenho inicial no mesmo passo, numa transação só), grava e abre com o limite padrão
/// do leitor, e volta igual. Cada desenho vira uma entrada `desenhos/<id>.json`: o número de entradas
/// passa de `MAX_PRANCHAS`, e o leitor aceita até `Limites::max_entradas` (10.000).
#[test]
fn projeto_com_o_maximo_de_pranchas_com_desenho_grava_e_abre() {
    let mut projeto = Projeto::novo("Teto de pranchas");
    projeto
        .transacao("pranchas até o teto do formato 26", |tx| {
            for n in 1..=MAX_PRANCHAS {
                tx.criar_prancha(Prancha::nova(
                    format!("Prancha {n}"),
                    u32::try_from(n).expect("número de prancha cabe em u32"),
                    FormatoDaPrancha::A3_PAISAGEM,
                ))?;
            }
            Ok(())
        })
        .expect("um projeto no teto de pranchas é válido");
    assert_eq!(projeto.pranchas().len(), MAX_PRANCHAS);
    assert_eq!(projeto.desenhos().len(), MAX_PRANCHAS);

    let pacote = Pacote {
        manifesto: manifesto_fixo(),
        projeto,
        miniatura: None,
        recursos: BTreeMap::new(),
        recursos_corrompidos: Vec::new(),
        laudos: BTreeMap::new(),
    };
    let entradas = pacote.para_entradas().expect("o projeto no teto grava");
    assert!(
        entradas.len() > MAX_PRANCHAS,
        "{} entradas para {MAX_PRANCHAS} pranchas",
        entradas.len()
    );
    let lido = Pacote::de_entradas(entradas, &Limites::default())
        .expect("o leitor com o limite padrão abre o projeto no teto");
    assert_eq!(lido, pacote);
}

#[test]
#[ignore = "grava os exemplos v27 que ainda não existem (nunca regrava)"]
fn gravar_exemplo_v27() {
    if std::env::var_os("GRAVAR_EXEMPLO").is_none() {
        panic!("defina GRAVAR_EXEMPLO=1 para gravar os exemplos da versão 27");
    }
    let pasta = dados("v27");
    let zip_caminho = dados("exemplo-v27.axarq");
    assert!(
        !pasta.exists() && !zip_caminho.exists(),
        "os exemplos v27 já existem — nunca regrave"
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
    println!("SHA256_DO_EXEMPLO_V27 = {}", hash_sha256(&bytes));
}
