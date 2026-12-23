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
    // O recurso que nenhuma linha citava foi solto ao salvar: quem o quer de novo o entrega
    // outra vez (o mesmo conteúdo dá o mesmo recurso).
    assert!(doc.recursos().is_empty());
    let de_novo = doc
        .adicionar_recurso(b"test".to_vec(), "png", "um.png")
        .unwrap();
    assert_eq!(de_novo, a);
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

/// Achado 9: recurso cujo conteúdo não confere com o hash não impede abrir o projeto: avisa
/// (com aviso próprio, distinto de "ausente"), não carrega os bytes estragados e não os regrava.
#[test]
fn hash_que_nao_confere_abre_com_aviso_de_recurso_corrompido() {
    let pasta = PastaTemp::nova("hash-errado");
    let relogio = RelogioFalso::novo();
    let (caminho, p, r) = projeto_gravado(&pasta, &relogio);
    let nome = nome_do_recurso(&r);
    reescrever(&caminho, |mut es| {
        let e = es
            .iter_mut()
            .find(|e| e.nome == format!("recursos/{nome}"))
            .unwrap();
        e.bytes = b"tesx".to_vec();
        es
    });
    let a = abrir(&caminho, &relogio);
    assert_eq!(a.projeto, p, "o projeto abre inteiro");
    assert_eq!(
        a.avisos,
        vec![Aviso::RecursosCorrompidos {
            nomes: vec![nome.clone()]
        }],
        "corrompido não é o mesmo aviso de ausente"
    );
    assert!(
        a.documento.recursos().is_empty(),
        "os bytes estragados não são carregados"
    );
    let mut doc = a.documento;
    doc.salvar(&a.projeto).unwrap();
    doc.fechar().unwrap();
    assert!(
        !nomes_no_zip(&caminho)
            .iter()
            .any(|n| n.starts_with("recursos/")),
        "o recurso estragado não é regravado"
    );
    // A trava não ficou presa.
    assert!(!pasta.listar().contains(&"obra.axarq.trava".to_owned()));
}

/// Só o recurso estragado é rebaixado a aviso; o JSON (manifesto, projeto, desenhos) continua
/// sendo erro fatal.
#[test]
fn json_corrompido_continua_impedindo_abrir() {
    for alvo in ["manifesto.json", "projeto.json"] {
        let pasta = PastaTemp::nova("json-ruim");
        let relogio = RelogioFalso::novo();
        let (caminho, _, _) = projeto_gravado(&pasta, &relogio);
        reescrever(&caminho, |mut es| {
            let e = es.iter_mut().find(|e| e.nome == alvo).unwrap();
            e.bytes = b"{ nao e json".to_vec();
            es
        });
        let Err(erro) = Documento::abrir(&caminho, cfg_zip(&relogio)) else {
            panic!("{alvo}: deveria recusar")
        };
        assert!(
            !matches!(erro, Erro::Pacote(ErroPacote::RecursoCorrompido { .. })),
            "{alvo}: {erro:?}"
        );
        assert!(!pasta.listar().contains(&"obra.axarq.trava".to_owned()));
    }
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
            recursos_corrompidos: Vec::new(),
            laudos: std::collections::BTreeMap::new(),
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

fn recurso_com_linha(a: &mut Aberto, p: &mut Projeto, bytes: &[u8], nome: &str) -> Recurso {
    let r = a
        .documento
        .adicionar_recurso(bytes.to_vec(), "png", nome)
        .unwrap();
    a.documento
        .registrar(&inserir_recurso(p, r.clone()))
        .unwrap();
    r
}

#[test]
fn recurso_novo_sobrevive_a_queda_pela_pasta_da_recuperacao() {
    // Sem defeito, e com lixo no fim do arquivo (o original é guardado de lado e a pasta
    // de recursos tem de continuar protegendo o trabalho).
    for com_defeito in [false, true] {
        let pasta = PastaTemp::nova("recurso-queda");
        let relogio = RelogioFalso::novo();
        let caminho = pasta.caminho("obra.axarq");
        let mut a = criar_e_abrir(&caminho, &Projeto::novo("Obra"), cfg_zip(&relogio));
        let mut p = a.projeto.clone();
        let r = recurso_com_linha(&mut a, &mut p, b"test", "carvalho.png");
        let nome = nome_do_recurso(&r);
        let pasta_rec = pasta.caminho("obra.axarq.recuperacao.recursos");
        assert_eq!(
            fs::read(pasta_rec.join(&nome)).unwrap(),
            b"test",
            "o conteúdo vai para a pasta de recursos assim que é adicionado"
        );
        assert!(
            !pasta.listar().iter().any(|n| n.ends_with(".tmp")),
            "{:?}",
            pasta.listar()
        );
        queda(a);
        if com_defeito {
            use std::io::Write;
            let mut f = fs::OpenOptions::new()
                .append(true)
                .open(pasta.caminho("obra.axarq.recuperacao"))
                .unwrap();
            f.write_all(b"lixo\n").unwrap();
        }

        let b = pendente(Documento::abrir(&caminho, cfg_zip(&relogio)).unwrap());
        assert_eq!(b.passos(), 1);
        let b = b.aplicar().unwrap();
        assert!(b.avisos.is_empty(), "{:?}", b.avisos);
        assert_eq!(
            b.documento.recursos().get(&nome).map(Vec::as_slice),
            Some(&b"test"[..])
        );
        assert_eq!(b.projeto, p);
        assert!(
            pasta_rec.join(&nome).exists(),
            "com_defeito={com_defeito}: a proteção continua"
        );

        // Outra queda: de novo recuperável.
        queda(b);
        let c = pendente(Documento::abrir(&caminho, cfg_zip(&relogio)).unwrap());
        let mut c = c.aplicar().unwrap();
        assert_eq!(
            c.documento.recursos().get(&nome).map(Vec::as_slice),
            Some(&b"test"[..])
        );
        // Salvar leva o recurso para o arquivo e limpa a pasta de recursos.
        c.documento.salvar(&c.projeto).unwrap();
        assert!(
            nomes_no_zip(&caminho).contains(&format!("recursos/{nome}")),
            "{:?}",
            nomes_no_zip(&caminho)
        );
        assert!(!pasta_rec.exists());
        c.documento.fechar().unwrap();
    }
}

#[test]
fn recurso_da_recuperacao_com_hash_errado_ou_faltando_vira_aviso() {
    let pasta = PastaTemp::nova("recurso-aviso");
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("obra.axarq");
    let mut a = criar_e_abrir(&caminho, &Projeto::novo("Obra"), cfg_zip(&relogio));
    let mut p = a.projeto.clone();
    let r1 = recurso_com_linha(&mut a, &mut p, b"um", "um.png");
    let r2 = recurso_com_linha(&mut a, &mut p, b"dois", "dois.png");
    queda(a);
    let pasta_rec = pasta.caminho("obra.axarq.recuperacao.recursos");
    fs::write(pasta_rec.join(nome_do_recurso(&r1)), b"trocado").unwrap();
    fs::remove_file(pasta_rec.join(nome_do_recurso(&r2))).unwrap();

    let b = pendente(Documento::abrir(&caminho, cfg_zip(&relogio)).unwrap())
        .aplicar()
        .unwrap();
    assert_eq!(b.projeto, p, "o projeto volta inteiro");
    let mut esperados = vec![nome_do_recurso(&r1), nome_do_recurso(&r2)];
    esperados.sort();
    match &b.avisos[..] {
        [Aviso::RecursosAusentes { nomes }] => {
            let mut nomes = nomes.clone();
            nomes.sort();
            assert_eq!(nomes, esperados);
        }
        outros => panic!("{outros:?}"),
    }
    assert!(b.documento.recursos().is_empty());
}

#[test]
fn recurso_de_projeto_sem_arquivo_sobrevive_a_queda_e_descartar_guarda_a_pasta() {
    let rec = PastaTemp::nova("recurso-sem-arquivo");
    let relogio = RelogioFalso::novo();
    let mut cfg = cfg_zip(&relogio);
    cfg.pasta_recuperacao = Some(rec.0.clone());
    let mut p = Projeto::novo("Sem arquivo");
    let mut doc = Documento::novo(&p, cfg.clone()).unwrap();
    let r = doc
        .adicionar_recurso(b"test".to_vec(), "png", "carvalho.png")
        .unwrap();
    doc.registrar(&inserir_recurso(&mut p, r.clone())).unwrap();
    let diario = caminho_da_recuperacao_sem_arquivo(&rec.0, doc.id_projeto());
    queda_documento(doc);

    let lista = listar_recuperacoes_sem_arquivo(&rec.0).unwrap();
    assert_eq!(lista.disponiveis, std::slice::from_ref(&diario));
    let b = Documento::abrir_recuperacao_sem_arquivo(&diario, cfg).unwrap();
    let b = b.aplicar().unwrap();
    assert_eq!(b.projeto, p);
    assert_eq!(
        b.documento
            .recursos()
            .get(&nome_do_recurso(&r))
            .map(Vec::as_slice),
        Some(&b"test"[..])
    );
    queda(b);
}

#[test]
fn descartar_leva_a_pasta_de_recursos_junto() {
    let pasta = PastaTemp::nova("recurso-descartar");
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("obra.axarq");
    let mut a = criar_e_abrir(&caminho, &Projeto::novo("Obra"), cfg_zip(&relogio));
    let mut p = a.projeto.clone();
    let r = recurso_com_linha(&mut a, &mut p, b"test", "carvalho.png");
    queda(a);
    pendente(Documento::abrir(&caminho, cfg_zip(&relogio)).unwrap())
        .descartar()
        .unwrap();
    assert!(!pasta.caminho("obra.axarq.recuperacao.recursos").exists());
    let de_lado = pasta
        .listar()
        .into_iter()
        .find(|n| n.starts_with("obra.axarq.recuperacao.descartada-") && n.ends_with(".recursos"))
        .expect("a pasta de recursos foi guardada com o arquivo");
    assert!(pasta.caminho(&de_lado).join(nome_do_recurso(&r)).exists());
}

#[test]
fn recurso_que_o_projeto_nao_cita_e_solto_ao_salvar_da_memoria_e_da_pasta() {
    let pasta = PastaTemp::nova("recurso-solto");
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("obra.axarq");
    let mut a = criar_e_abrir(&caminho, &Projeto::novo("Obra"), cfg_zip(&relogio));
    let r = a
        .documento
        .adicionar_recurso(b"test".to_vec(), "png", "solto.png")
        .unwrap();
    let pasta_rec = pasta.caminho("obra.axarq.recuperacao.recursos");
    // Antes de salvar, o recurso está na memória e protegido na pasta da recuperação.
    assert!(pasta_rec.join(nome_do_recurso(&r)).exists());
    assert!(a.documento.recursos().contains_key(&nome_do_recurso(&r)));
    // Nenhuma linha cita o recurso: a gravação não o leva, e agora também o solta.
    a.documento.salvar(&a.projeto).unwrap();
    assert!(
        !nomes_no_zip(&caminho)
            .iter()
            .any(|n| n.starts_with("recursos/"))
    );
    assert!(a.documento.recursos().is_empty());
    assert!(!pasta_rec.join(nome_do_recurso(&r)).exists());
    // Fechar sem alteração não deixa pasta para trás.
    a.documento.fechar().unwrap();
    assert!(!pasta_rec.exists(), "{:?}", pasta.listar());
    assert_eq!(pasta.listar(), ["obra.axarq", "obra.axarq.bak"]);
}

#[test]
fn soltar_ao_salvar_libera_o_total_e_o_recurso_volta_ao_ser_entregue_de_novo() {
    // Importar, desfazer, salvar: o total é liberado; refazer, entregar de novo e salvar: o
    // recurso entra no arquivo e abre.
    let pasta = PastaTemp::nova("recurso-liberar");
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("obra.axarq");
    let mut cfg = cfg_zip(&relogio);
    cfg.limites.max_total = 64 * 1024;
    let mut a = criar_e_abrir(&caminho, &Projeto::novo("Obra"), cfg);
    let mut p = a.projeto.clone();

    // Importa (40 KiB), desfaz (a linha sai da tabela; o documento ainda tem os bytes).
    let bytes = vec![7u8; 40 * 1024];
    let r = a
        .documento
        .adicionar_recurso(bytes.clone(), "png", "grande.png")
        .unwrap();
    let (_, inserir) = p
        .transacao("importar", |tx| {
            tx.inserir(r.clone());
            Ok(())
        })
        .unwrap();
    a.documento.registrar(&inserir).unwrap();
    let desfazer = p.aplicar(&inserir.inverso()).unwrap();
    a.documento.registrar(&desfazer).unwrap();
    // Os bytes do desfeito ainda contam: outro de 40 KiB não cabe em 64 KiB.
    let outro = vec![9u8; 40 * 1024];
    assert!(matches!(
        a.documento
            .adicionar_recurso(outro.clone(), "png", "outro.png"),
        Err(Erro::RecursoPassaDoTotal { .. })
    ));
    assert_eq!(a.documento.recursos().len(), 1);

    // Salvar solta o que o projeto não cita: o total é liberado.
    a.documento.salvar(&p).unwrap();
    assert!(a.documento.recursos().is_empty());
    let pasta_rec = pasta.caminho("obra.axarq.recuperacao.recursos");
    assert!(!pasta_rec.join(nome_do_recurso(&r)).exists());
    let r2 = a
        .documento
        .adicionar_recurso(outro, "png", "outro.png")
        .expect("depois de salvar o total está livre");
    assert_ne!(nome_do_recurso(&r), nome_do_recurso(&r2));
    // O outro foi só uma prova de espaço: não entra em linha nenhuma e sai no próximo salvar.
    a.documento.salvar(&p).unwrap();
    assert!(a.documento.recursos().is_empty());

    // Refazer depois de salvar: a linha volta à tabela, o programa entrega os bytes de novo
    // (o mesmo conteúdo dá o mesmo recurso), registra e salva.
    let refeito = p.aplicar(&inserir).unwrap();
    let r3 = a
        .documento
        .adicionar_recurso(bytes, "png", "grande.png")
        .unwrap();
    assert_eq!(r3.hash, r.hash);
    a.documento.registrar(&refeito).unwrap();
    a.documento.salvar(&p).unwrap();
    assert!(
        nomes_no_zip(&caminho)
            .iter()
            .any(|n| n == &format!("recursos/{}", nome_do_recurso(&r))),
        "{:?}",
        nomes_no_zip(&caminho)
    );
    a.documento.fechar().unwrap();
    let reaberto = abrir(&caminho, &relogio);
    assert!(
        reaberto
            .documento
            .recursos()
            .contains_key(&nome_do_recurso(&r))
    );
    assert_eq!(reaberto.projeto.recursos().len(), 1);
}

#[test]
fn salvar_como_tambem_solta_os_recursos_que_o_projeto_nao_cita() {
    let pasta = PastaTemp::nova("recurso-solto-como");
    let relogio = RelogioFalso::novo();
    let mut a = criar_e_abrir(
        &pasta.caminho("obra.axarq"),
        &Projeto::novo("Obra"),
        cfg_zip(&relogio),
    );
    let r = a
        .documento
        .adicionar_recurso(b"test".to_vec(), "png", "solto.png")
        .unwrap();
    let destino = pasta.caminho("outra.axarq");
    a.documento.salvar_como(&destino, &a.projeto).unwrap();
    assert!(a.documento.recursos().is_empty());
    assert!(
        !pasta
            .caminho("outra.axarq.recuperacao.recursos")
            .join(nome_do_recurso(&r))
            .exists()
    );
    a.documento.fechar().unwrap();
}

/// Contrato de `adicionar_recurso` (R5): um recurso adicionado e ainda não citado é solto por
/// qualquer gravação. Se a linha que o cita só entra depois, o arquivo sai sem o recurso e sem
/// aviso na gravação; ao reabrir, vem `RecursosAusentes`. O comportamento é este, documentado:
/// o chamador registra a transação que cita o recurso ANTES de salvar.
#[test]
fn contrato_salvar_entre_adicionar_e_citar_solta_o_recurso() {
    let pasta = PastaTemp::nova("contrato-solto");
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("obra.axarq");
    let mut a = criar_e_abrir(&caminho, &Projeto::novo("Obra"), cfg_zip(&relogio));
    let mut p = a.projeto.clone();
    let r = a
        .documento
        .adicionar_recurso(b"conteudo".to_vec(), "png", "textura.png")
        .unwrap();
    // Um salvar antes de a linha existir: o recurso ainda não é citado e é solto.
    assert!(a.documento.recursos().contains_key(&nome_do_recurso(&r)));
    a.documento.salvar(&p).unwrap();
    assert!(
        !a.documento.recursos().contains_key(&nome_do_recurso(&r)),
        "o recurso não citado foi solto da memória"
    );
    // A linha entra agora: registrar não reclama (não confere o recurso na memória) ...
    let registro = inserir_recurso(&mut p, r.clone());
    a.documento.registrar(&registro).unwrap();
    assert!(a.documento.tomar_avisos().is_empty());
    // ... e a gravação seguinte grava o projeto citando um recurso que o arquivo não tem.
    let avisos = a.documento.salvar(&p).unwrap();
    assert!(avisos.is_empty(), "{avisos:?}");
    assert!(
        !nomes_no_zip(&caminho)
            .iter()
            .any(|n| n.ends_with(&format!("{}.png", r.hash))),
        "o recurso não foi para o arquivo"
    );
    a.documento.fechar().unwrap();
    let reaberto = abrir(&caminho, &relogio);
    assert!(
        reaberto
            .avisos
            .iter()
            .any(|a| matches!(a, Aviso::RecursosAusentes { .. })),
        "ao reabrir, o recurso ausente é acusado: {:?}",
        reaberto.avisos
    );
}

/// O uso certo do contrato: citar (registrar) primeiro, salvar depois. O recurso vai para o
/// arquivo e a reabertura não tem aviso.
#[test]
fn contrato_citar_e_registrar_antes_de_salvar_leva_o_recurso_ao_arquivo() {
    let pasta = PastaTemp::nova("contrato-certo");
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("obra.axarq");
    let mut a = criar_e_abrir(&caminho, &Projeto::novo("Obra"), cfg_zip(&relogio));
    let mut p = a.projeto.clone();
    let r = a
        .documento
        .adicionar_recurso(b"conteudo".to_vec(), "png", "textura.png")
        .unwrap();
    let registro = inserir_recurso(&mut p, r.clone());
    a.documento.registrar(&registro).unwrap();
    a.documento.salvar(&p).unwrap();
    assert!(
        nomes_no_zip(&caminho)
            .iter()
            .any(|n| n.ends_with(&format!("{}.png", r.hash)))
    );
    a.documento.fechar().unwrap();
    let reaberto = abrir(&caminho, &relogio);
    assert!(reaberto.avisos.is_empty(), "{:?}", reaberto.avisos);
}

#[test]
fn piso_e_forro_com_material_do_acervo_gravam_e_reabrem_no_axarq_autossuficiente() {
    use modelo::{
        AparenciaMaterial, Comodo, Fase, Forro, MapasMaterial, Material, Nivel, OrigemAcervo, Piso,
        PontoPlanta, TipoMaterial,
    };

    let pasta = PastaTemp::nova("ac4-axarq");
    let rec = PastaTemp::nova("ac4-axarq-rec");
    let relogio = RelogioFalso::novo();
    let mut cfg = cfg_zip(&relogio);
    cfg.pasta_recuperacao = Some(rec.0.clone());

    let mut p = Projeto::novo("Piso e forro autossuficientes");
    let mut doc = Documento::novo(&p, cfg).unwrap();

    let r_piso_cor = doc
        .adicionar_recurso(
            b"cor-piso-png".to_vec(),
            "png",
            "ambientcg/Tiles001/cor.png",
        )
        .unwrap();
    let r_piso_relevo = doc
        .adicionar_recurso(
            b"relevo-piso-png".to_vec(),
            "png",
            "ambientcg/Tiles001/relevo.png",
        )
        .unwrap();
    let r_piso_rug = doc
        .adicionar_recurso(
            b"rug-piso-png".to_vec(),
            "png",
            "ambientcg/Tiles001/rugosidade.png",
        )
        .unwrap();
    let r_forro_cor = doc
        .adicionar_recurso(
            b"cor-forro-png".to_vec(),
            "png",
            "ambientcg/Plaster001/cor.png",
        )
        .unwrap();
    let r_forro_relevo = doc
        .adicionar_recurso(
            b"relevo-forro-png".to_vec(),
            "png",
            "ambientcg/Plaster001/relevo.png",
        )
        .unwrap();

    let ((piso_id, forro_id, mat_piso_id, mat_forro_id), reg) = p
        .transacao("Cômodo com piso e forro do acervo", |tx| {
            let id_pc = tx.inserir(r_piso_cor.clone());
            let id_pr = tx.inserir(r_piso_relevo.clone());
            let id_pg = tx.inserir(r_piso_rug.clone());
            let id_fc = tx.inserir(r_forro_cor.clone());
            let id_fr = tx.inserir(r_forro_relevo.clone());

            let mat_piso = tx.inserir(Material {
                nome: "Porcelanato de teste".into(),
                codigo: "acervo:ambientcg/Tiles001".into(),
                revisao: 1,
                codigos_externos: Default::default(),
                tipo: TipoMaterial::Outro,
                cor: None,
                textura: Some(id_pc),
                aparencia: Some(AparenciaMaterial {
                    acervo: Some(OrigemAcervo {
                        id: "ambientcg/Tiles001".into(),
                        revisao: 1,
                        licenca: "CC0-1.0".into(),
                    }),
                    tamanho_mm: Some([600.0, 600.0]),
                    mapas: Some(MapasMaterial {
                        relevo: Some(id_pr),
                        rugosidade: Some(id_pg),
                    }),
                    ..AparenciaMaterial::default()
                }),
            });
            let mat_forro = tx.inserir(Material {
                nome: "Gesso de parede".into(),
                codigo: "acervo:ambientcg/Plaster001".into(),
                revisao: 1,
                codigos_externos: Default::default(),
                tipo: TipoMaterial::Outro,
                cor: None,
                textura: Some(id_fc),
                aparencia: Some(AparenciaMaterial {
                    acervo: Some(OrigemAcervo {
                        id: "ambientcg/Plaster001".into(),
                        revisao: 1,
                        licenca: "CC0-1.0".into(),
                    }),
                    tamanho_mm: Some([1000.0, 1000.0]),
                    mapas: Some(MapasMaterial {
                        relevo: Some(id_fr),
                        rugosidade: None,
                    }),
                    ..AparenciaMaterial::default()
                }),
            });

            let nivel = tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 2700.0,
                ordem: 0,
                etiquetas: vec![],
            });
            let comodo = tx.inserir(Comodo {
                nome: "Sala".into(),
                nivel,
                ambiente: None,
                contorno: vec![
                    PontoPlanta { x: 0.0, y: 0.0 },
                    PontoPlanta { x: 4000.0, y: 0.0 },
                    PontoPlanta {
                        x: 4000.0,
                        y: 3000.0,
                    },
                    PontoPlanta { x: 0.0, y: 3000.0 },
                ],
                pe_direito: None,
                etiquetas: vec![],
                medidas_travadas: Vec::new(),
            });
            let piso = tx.inserir(Piso {
                comodo,
                acabamento: "Porcelanato".into(),
                material: Some(mat_piso),
                espessura: 10.0,
                contorno: None,
                fase: Fase::Existente,
                etiquetas: vec![],
            });
            let forro = tx.inserir(Forro {
                comodo,
                acabamento: "Gesso".into(),
                material: Some(mat_forro),
                altura: 2500.0,
                espessura: 12.0,
                contorno: None,
                fase: Fase::Existente,
                etiquetas: vec![],
            });
            Ok((piso, forro, mat_piso, mat_forro))
        })
        .unwrap();
    doc.registrar(&reg).unwrap();

    let caminho = pasta.caminho("revestimentos.axarq");
    doc.salvar_como(&caminho, &p).unwrap();
    doc.fechar().unwrap();

    // Reabre o `.axarq` sem qualquer pasta do acervo: piso, forro, materiais e recursos intactos.
    let aberto = abrir(&caminho, &relogio);
    assert!(aberto.avisos.is_empty(), "{:?}", aberto.avisos);
    aberto.projeto.validar().expect("projeto reaberto válido");

    assert_eq!(
        aberto.projeto.obter(piso_id).unwrap().material,
        Some(mat_piso_id)
    );
    assert_eq!(
        aberto.projeto.obter(forro_id).unwrap().material,
        Some(mat_forro_id)
    );

    let mp = aberto.projeto.obter(mat_piso_id).unwrap();
    assert_eq!(mp.codigo, "acervo:ambientcg/Tiles001");
    assert!(mp.textura.is_some());
    let mapas_p = mp.aparencia.as_ref().unwrap().mapas.as_ref().unwrap();
    assert!(mapas_p.relevo.is_some() && mapas_p.rugosidade.is_some());

    let mf = aberto.projeto.obter(mat_forro_id).unwrap();
    assert_eq!(mf.codigo, "acervo:ambientcg/Plaster001");
    assert!(mf.textura.is_some());
    let mapas_f = mf.aparencia.as_ref().unwrap().mapas.as_ref().unwrap();
    assert!(mapas_f.relevo.is_some() && mapas_f.rugosidade.is_none());

    for (recurso, esperado) in [
        (&r_piso_cor, b"cor-piso-png".as_slice()),
        (&r_piso_relevo, b"relevo-piso-png".as_slice()),
        (&r_piso_rug, b"rug-piso-png".as_slice()),
        (&r_forro_cor, b"cor-forro-png".as_slice()),
        (&r_forro_relevo, b"relevo-forro-png".as_slice()),
    ] {
        let nome = nome_do_recurso(recurso);
        assert_eq!(
            aberto.documento.recursos().get(&nome).map(Vec::as_slice),
            Some(esperado),
            "recurso {nome} preservado no .axarq"
        );
    }
    aberto.documento.fechar().unwrap();
}
