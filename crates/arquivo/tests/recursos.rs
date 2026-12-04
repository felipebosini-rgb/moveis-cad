//! Recursos com SHA-256: nome pelo conteúdo, conferência ao abrir, recurso ausente (aviso),
//! recurso que ninguém cita (ignorado) e recurso novo. Tudo com o ZIP real.

mod comum;

use std::fs;
use std::path::Path;
use std::sync::Arc;

use arquivo::*;
use comum::*;
use modelo::{Projeto, Recurso};

fn cfg_zip(relogio: &RelogioFalso) -> Configuracao {
    let mut c = configuracao(relogio);
    c.conteiner = Arc::new(ConteinerZip);
    c
}

fn abrir(caminho: &Path, relogio: &RelogioFalso) -> Aberto {
    aberto(Documento::abrir(caminho, cfg_zip(relogio)).unwrap())
}

/// Insere a linha na tabela `recursos` por transação; devolve o registro.
fn inserir_recurso(p: &mut Projeto, r: Recurso) -> modelo::Registro {
    p.transacao("novo recurso", |tx| {
        tx.inserir(r);
        Ok(())
    })
    .unwrap()
    .1
}

fn nomes_no_zip(caminho: &Path) -> Vec<String> {
    let zip = zip::ZipArchive::new(fs::File::open(caminho).unwrap()).unwrap();
    zip.file_names().map(|n| n.unwrap().into_owned()).collect()
}

/// Reescreve o arquivo trocando as entradas pelo que `f` devolver.
fn reescrever(caminho: &Path, f: impl FnOnce(Vec<Entrada>) -> Vec<Entrada>) {
    let entradas = ConteinerZip
        .ler(&mut fs::File::open(caminho).unwrap(), &Limites::default())
        .unwrap();
    let mut destino = fs::File::create(caminho).unwrap();
    ConteinerZip.escrever(&f(entradas), &mut destino).unwrap();
}

/// Um projeto gravado com um recurso `test` (png) citado pela tabela.
fn projeto_gravado(
    pasta: &PastaTemp,
    relogio: &RelogioFalso,
) -> (std::path::PathBuf, Projeto, Recurso) {
    let mut p = Projeto::novo("Com recurso");
    let rec = PastaTemp::nova("rec-recurso");
    let mut cfg = cfg_zip(relogio);
    cfg.pasta_recuperacao = Some(rec.0.clone());
    let mut doc = Documento::novo(&p, cfg).unwrap();
    let r = doc
        .adicionar_recurso(b"test".to_vec(), "PNG", "carvalho.png")
        .unwrap();
    doc.registrar(&inserir_recurso(&mut p, r.clone())).unwrap();
    let caminho = pasta.caminho("obra.axarq");
    doc.salvar_como(&caminho, &p).unwrap();
    doc.fechar().unwrap();
    (caminho, p, r)
}

const HASH_TEST: &str = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";

#[test]
fn sha256_em_hexadecimal_minusculo() {
    assert_eq!(
        hash_sha256(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(hash_sha256(b"test"), HASH_TEST);
    assert_eq!(
        hash_sha256(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(hash_sha256(&vec![b'a'; 1_000_000]).len(), TAMANHO_HASH);
}

#[test]
fn recurso_de_bytes_calcula_o_hash_e_confere_a_extensao() {
    let r = recurso_de_bytes(b"test", "PNG", "a.png").unwrap();
    assert_eq!(r.hash, HASH_TEST);
    assert_eq!(r.extensao, "png");
    assert_eq!(r.nome_original, "a.png");
    assert_eq!(nome_do_recurso(&r), format!("{HASH_TEST}.png"));
    for ruim in [
        "",
        ".png",
        "p/g",
        "p g",
        "ação",
        "x".repeat(MAX_EXTENSAO + 1).as_str(),
    ] {
        assert!(
            matches!(
                recurso_de_bytes(b"x", ruim, "o"),
                Err(ErroPacote::RecursoInvalido { .. })
            ),
            "{ruim:?}"
        );
    }
}

#[test]
fn recurso_novo_vai_para_o_arquivo_e_o_mesmo_conteudo_e_um_so() {
    let pasta = PastaTemp::nova("recurso-novo");
    let relogio = RelogioFalso::novo();
    let mut p = Projeto::novo("Obra");
    let rec = PastaTemp::nova("rec-recurso-novo");
    let mut cfg = cfg_zip(&relogio);
    cfg.pasta_recuperacao = Some(rec.0.clone());
    let mut doc = Documento::novo(&p, cfg).unwrap();
    let a = doc
        .adicionar_recurso(b"test".to_vec(), "png", "um.png")
        .unwrap();
    let b = doc
        .adicionar_recurso(b"test".to_vec(), "png", "outro-nome.png")
        .unwrap();
    assert_eq!(a.hash, b.hash);
    assert_eq!(doc.recursos().len(), 1, "o mesmo conteúdo é um recurso só");
    // Ainda sem linha na tabela: não vai para o arquivo.
    let caminho = pasta.caminho("obra.axarq");
    doc.salvar_como(&caminho, &p).unwrap();
    assert!(
        !nomes_no_zip(&caminho)
            .iter()
            .any(|n| n.starts_with("recursos/"))
    );
    // Com a linha: vai, uma vez só.
    assert_eq!(procurar_recurso(&p, &a.hash), None);
    let registro = inserir_recurso(&mut p, a.clone());
    assert_eq!(
        procurar_recurso(&p, &a.hash).map(|id| p.obter(id).cloned()),
        Some(Some(a.clone()))
    );
    doc.registrar(&registro).unwrap();
    doc.salvar(&p).unwrap();
    let nomes = nomes_no_zip(&caminho);
    assert_eq!(
        nomes.iter().filter(|n| n.starts_with("recursos/")).count(),
        1,
        "{nomes:?}"
    );
    doc.fechar().unwrap();

    let reaberto = abrir(&caminho, &relogio);
    assert!(reaberto.avisos.is_empty());
    assert_eq!(reaberto.projeto, p);
    assert_eq!(
        reaberto
            .documento
            .recursos()
            .get(&format!("{HASH_TEST}.png"))
            .map(Vec::as_slice),
        Some(&b"test"[..])
    );
}

#[test]
fn hash_que_nao_confere_e_erro_tipado() {
    let pasta = PastaTemp::nova("hash-errado");
    let relogio = RelogioFalso::novo();
    let (caminho, _, r) = projeto_gravado(&pasta, &relogio);
    let nome = format!("recursos/{}", nome_do_recurso(&r));
    reescrever(&caminho, |mut es| {
        let e = es.iter_mut().find(|e| e.nome == nome).unwrap();
        e.bytes = b"tesx".to_vec();
        es
    });
    let Err(erro) = Documento::abrir(&caminho, cfg_zip(&relogio)) else {
        panic!("deveria recusar")
    };
    match erro {
        Erro::Pacote(ErroPacote::RecursoCorrompido {
            nome,
            hash_calculado,
        }) => {
            assert_eq!(nome, nome_do_recurso(&r));
            assert_eq!(hash_calculado, hash_sha256(b"tesx"));
        }
        outro => panic!("{outro:?}"),
    }
    // A trava não ficou presa pela abertura que falhou.
    assert!(!pasta.listar().contains(&"obra.axarq.trava".to_owned()));
}

#[test]
fn recurso_citado_que_falta_abre_com_aviso() {
    let pasta = PastaTemp::nova("ausente");
    let relogio = RelogioFalso::novo();
    let (caminho, p, r) = projeto_gravado(&pasta, &relogio);
    let nome = nome_do_recurso(&r);
    reescrever(&caminho, |es| {
        es.into_iter()
            .filter(|e| !e.nome.starts_with("recursos/"))
            .collect()
    });
    let a = abrir(&caminho, &relogio);
    assert_eq!(a.projeto, p, "o projeto abre inteiro");
    assert_eq!(
        a.avisos,
        vec![Aviso::RecursosAusentes {
            nomes: vec![nome.clone()]
        }]
    );
    assert!(a.documento.recursos().is_empty());
    // Salvar de novo não inventa o recurso, e o aviso continua na próxima abertura.
    let mut doc = a.documento;
    doc.salvar(&a.projeto).unwrap();
    doc.fechar().unwrap();
    let de_novo = abrir(&caminho, &relogio);
    assert_eq!(
        de_novo.avisos,
        vec![Aviso::RecursosAusentes { nomes: vec![nome] }]
    );
    de_novo.documento.fechar().unwrap();

    // Também só para leitura.
    let leitura = Documento::abrir_somente_leitura(&caminho, cfg_zip(&relogio)).unwrap();
    assert_eq!(leitura.avisos.len(), 1);
}

#[test]
fn recurso_que_nenhuma_linha_cita_e_ignorado_e_nao_e_regravado() {
    let pasta = PastaTemp::nova("orfao");
    let relogio = RelogioFalso::novo();
    let (caminho, p, r) = projeto_gravado(&pasta, &relogio);
    let orfao = format!("recursos/{}.png", hash_sha256(b"orfao"));
    reescrever(&caminho, |mut es| {
        es.push(Entrada {
            nome: orfao.clone(),
            bytes: b"orfao".to_vec(),
        });
        // Hash que não bate, mas ninguém cita: ignorado, não é erro.
        es.push(Entrada {
            nome: format!("recursos/{}.png", "0".repeat(64)),
            bytes: b"x".to_vec(),
        });
        es.push(Entrada {
            nome: "recursos/lixo.txt".into(),
            bytes: b"x".to_vec(),
        });
        es
    });
    assert_eq!(
        nomes_no_zip(&caminho)
            .iter()
            .filter(|n| n.starts_with("recursos/"))
            .count(),
        4
    );

    let a = abrir(&caminho, &relogio);
    assert!(a.avisos.is_empty());
    assert_eq!(a.projeto, p);
    assert_eq!(
        a.documento.recursos().keys().collect::<Vec<_>>(),
        vec![&nome_do_recurso(&r)]
    );
    let mut doc = a.documento;
    doc.salvar(&a.projeto).unwrap();
    doc.fechar().unwrap();
    assert_eq!(
        nomes_no_zip(&caminho)
            .iter()
            .filter(|n| n.starts_with("recursos/"))
            .collect::<Vec<_>>(),
        vec![&format!("recursos/{}", nome_do_recurso(&r))]
    );
}

#[test]
fn linha_da_tabela_com_hash_mal_formado_e_erro() {
    let mut p = Projeto::novo("Ruim");
    for hash in ["abc", &"A".repeat(64), &"g".repeat(64)] {
        inserir_recurso(
            &mut p,
            Recurso {
                hash: hash.to_string(),
                extensao: "png".into(),
                nome_original: "x.png".into(),
            },
        );
        let pacote = Pacote {
            manifesto: manifesto_fixo(),
            projeto: p.clone(),
            miniatura: None,
            recursos: Default::default(),
        };
        let entradas = pacote.para_entradas().unwrap();
        assert!(
            matches!(
                Pacote::de_entradas(entradas, &Limites::default()),
                Err(ErroPacote::RecursoInvalido { .. })
            ),
            "{hash}"
        );
        p = Projeto::novo("Ruim");
    }
}
