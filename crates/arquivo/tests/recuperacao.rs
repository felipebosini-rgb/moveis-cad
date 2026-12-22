//! Recuperação (salvamento automático): queda e reabertura, linha cortada, linha estragada,
//! recuperação de outra gravação, desfazer/refazer, registro que não aplica, projeto sem
//! arquivo.

mod comum;

use std::fs;
use std::path::PathBuf;

use arquivo::*;
use comum::*;
use modelo::{
    Desenho2D, Documento2D, DonoDesenho, Entidade2D, Forma2D, Linha, Projeto, Registro, Vetor3D,
};

/// Projeto gravado em `obra.axarq`, aberto para edição.
fn preparar(nome: &str, projeto: Projeto) -> (PastaTemp, RelogioFalso, Aberto) {
    let pasta = PastaTemp::nova(nome);
    let relogio = RelogioFalso::novo();
    let a = criar_e_abrir(
        &pasta.caminho("obra.axarq"),
        &projeto,
        configuracao(&relogio),
    );
    (pasta, relogio, a)
}

fn reabrir(pasta: &PastaTemp, relogio: &RelogioFalso) -> Abertura {
    Documento::abrir(&pasta.caminho("obra.axarq"), configuracao(relogio)).unwrap()
}

fn rec(pasta: &PastaTemp) -> PathBuf {
    pasta.caminho("obra.axarq.recuperacao")
}

/// Troca o texto do cabeçalho (primeira linha) e refaz a soma de verificação.
fn mexer_no_cabecalho(caminho: &std::path::Path, de: &str, para: &str) {
    let texto = fs::read_to_string(caminho).unwrap();
    let (cabecalho, resto) = texto.split_once('\n').unwrap();
    let sem = cabecalho.rsplit_once(",\"crc\":").unwrap().0;
    assert!(sem.contains(de), "{sem}");
    let novo = sem.replace(de, para);
    let soma = crc32(format!("{novo}}}").as_bytes());
    fs::write(caminho, format!("{novo},\"crc\":\"{soma:08x}\"}}\n{resto}")).unwrap();
}

/// Faz `n` transações (nomes "1", "2", ...) e registra cada uma.
fn mexer(a: &mut Aberto, n: usize) -> Projeto {
    let mut p = a.projeto.clone();
    for i in 1..=n {
        let r = renomear(&mut p, &i.to_string());
        a.documento.registrar(&r).unwrap();
    }
    p
}

#[test]
fn queda_e_reabertura_recupera_tudo() {
    let (pasta, relogio, mut a) = preparar("queda", projeto_completo());
    let mut p = a.projeto.clone();
    // Registro grande, de todas as tabelas, e um desenho novo.
    let feito = p.aplicar(&registro_completo()).unwrap();
    a.documento.registrar(&feito).unwrap();
    a.documento
        .registrar(&novo_desenho(&mut p, "Corte AA"))
        .unwrap();
    a.documento.registrar(&Registro::vazio("nada")).unwrap();
    // "Queda": o documento some sem salvar (o `Drop` solta só a trava).
    queda(a);
    assert!(rec(&pasta).exists());

    let b = pendente(reabrir(&pasta, &relogio));
    assert_eq!(
        b.situacao(),
        SituacaoRecuperacao::Disponivel {
            passos: 2,
            problema: None
        }
    );
    assert_eq!(b.projeto(), &projeto_completo(), "aberto sem aplicar");
    let b = b.aplicar().unwrap();
    assert_eq!(b.projeto, p);
    assert!(b.documento.alterado());
    assert_eq!(b.recuperacao, SituacaoRecuperacao::Nenhuma);

    // A recuperação continua protegendo o que foi aplicado (outra queda).
    queda(b);
    let c = pendente(reabrir(&pasta, &relogio));
    assert!(matches!(
        c.situacao(),
        SituacaoRecuperacao::Disponivel { passos: 2, .. }
    ));
    let mut c = c.aplicar().unwrap();
    assert_eq!(c.projeto, p);
    // Salvar zera.
    c.documento.salvar(&c.projeto).unwrap();
    c.documento.fechar().unwrap();
    let d = aberto(reabrir(&pasta, &relogio));
    assert_eq!(d.recuperacao, SituacaoRecuperacao::Nenhuma);
    assert_eq!(d.projeto, p);
}

/// M4: os laudos que já estavam no `.axarq` continuam depois de uma queda. O diário só leva
/// os passos (o formato não muda), então os laudos vêm da base, como na abertura comum.
#[test]
fn laudo_que_ja_estava_no_arquivo_sobrevive_a_queda() {
    let projeto = projeto_completo_v17();
    let (pasta, relogio, mut a) = preparar("queda-com-laudo", projeto.clone());
    let chave = projeto
        .obter(modelo::Id::<modelo::ObjetoMalha>::de_uuid(
            modelo::Uuid::from_u128(0x3c),
        ))
        .unwrap()
        .laudo
        .clone()
        .unwrap();
    let laudo = br#"{"decisao":"quarentena"}"#.to_vec();
    a.documento.adicionar_laudo(&chave, laudo.clone());
    a.documento.salvar(&a.projeto).unwrap();
    // Depois do salvar, a sessão muda o projeto e a queda vem antes do próximo salvar.
    let p = mexer(&mut a, 2);
    queda(a);

    let mut b = pendente(reabrir(&pasta, &relogio)).aplicar().unwrap();
    assert_eq!(b.projeto, p);
    assert_eq!(
        b.documento.laudos().get(&chave.nome_arquivo()),
        Some(&laudo),
        "o laudo do arquivo tem de voltar com a recuperação"
    );
    b.documento.salvar(&b.projeto).unwrap();
    b.documento.fechar().unwrap();
    let c = aberto(reabrir(&pasta, &relogio));
    assert_eq!(
        c.documento.laudos().get(&chave.nome_arquivo()),
        Some(&laudo)
    );
}

#[test]
fn desfazer_e_refazer_sao_gravados_como_aplicados() {
    let (pasta, relogio, mut a) = preparar("desfazer", Projeto::novo("Original"));
    let mut p = a.projeto.clone();
    let r1 = renomear(&mut p, "Um");
    a.documento.registrar(&r1).unwrap();
    let r2 = novo_desenho(&mut p, "Planta");
    a.documento.registrar(&r2).unwrap();
    // Desfazer o desenho e o nome, refazer o nome: o chamador entrega o registro
    // efetivamente aplicado em cada passo.
    for r in [r2.inverso(), r1.inverso(), r1.clone()] {
        let aplicado = p.aplicar(&r).unwrap();
        a.documento.registrar(&aplicado).unwrap();
    }
    queda(a);
    let b = pendente(reabrir(&pasta, &relogio));
    assert!(matches!(
        b.situacao(),
        SituacaoRecuperacao::Disponivel { passos: 5, .. }
    ));
    let b = b.aplicar().unwrap();
    assert_eq!(b.projeto, p);
    assert_eq!(b.projeto.meta().nome, "Um");
    assert!(b.projeto.desenhos().is_empty());
}

#[test]
fn ultima_linha_cortada_e_ignorada() {
    let (pasta, relogio, mut a) = preparar("cortada", Projeto::novo("Original"));
    let p2 = {
        let mut p = a.projeto.clone();
        for i in 1..=2 {
            a.documento
                .registrar(&renomear(&mut p, &i.to_string()))
                .unwrap();
        }
        p
    };
    let mut p3 = p2.clone();
    a.documento.registrar(&renomear(&mut p3, "3")).unwrap();
    queda(a);
    // A queda cortou a última linha no meio.
    let bytes = fs::read(rec(&pasta)).unwrap();
    fs::write(rec(&pasta), &bytes[..bytes.len() - 7]).unwrap();

    let b = pendente(reabrir(&pasta, &relogio));
    assert_eq!(
        b.situacao(),
        SituacaoRecuperacao::Disponivel {
            passos: 2,
            problema: Some(ProblemaRecuperacao::UltimaLinhaCortada)
        }
    );
    assert_eq!(b.aplicar().unwrap().projeto, p2);
}

#[test]
fn linha_estragada_no_meio_para_ali() {
    let (pasta, relogio, mut a) = preparar("estragada", Projeto::novo("Original"));
    let mut p1 = a.projeto.clone();
    a.documento.registrar(&renomear(&mut p1, "1")).unwrap();
    let mut p = p1.clone();
    for i in 2..=4 {
        a.documento
            .registrar(&renomear(&mut p, &i.to_string()))
            .unwrap();
    }
    queda(a);
    // Troca um caractere dentro da linha do passo 2 (linha 3 do arquivo).
    let mut bytes = fs::read(rec(&pasta)).unwrap();
    let original = bytes.clone();
    let inicio_linha_3 = bytes
        .iter()
        .enumerate()
        .filter(|(_, b)| **b == b'\n')
        .nth(1)
        .unwrap()
        .0
        + 1;
    let alvo = inicio_linha_3
        + bytes[inicio_linha_3..]
            .windows(3)
            .position(|w| w == b"\"2\"")
            .unwrap()
        + 1;
    bytes[alvo] = b'9';
    fs::write(rec(&pasta), &bytes).unwrap();

    let b = pendente(reabrir(&pasta, &relogio));
    assert_eq!(
        b.situacao(),
        SituacaoRecuperacao::Disponivel {
            passos: 1,
            problema: Some(ProblemaRecuperacao::LinhaEstragada { linha: 3 })
        }
    );
    let b = b.aplicar().unwrap();
    assert_eq!(b.projeto, p1);
    // O original (com a linha estragada e as seguintes) ficou guardado de lado.
    let guardado = pasta
        .listar()
        .into_iter()
        .find(|n| n.starts_with("obra.axarq.recuperacao.com-defeito-"))
        .expect("original guardado");
    assert_eq!(fs::read(pasta.caminho(&guardado)).unwrap(), bytes);
    assert_ne!(bytes, original);
}

#[test]
fn linha_estragada_sem_nenhum_passo_aproveitavel_ainda_e_oferecida() {
    let (pasta, relogio, mut a) = preparar("estragada-zero", Projeto::novo("Original"));
    mexer(&mut a, 3);
    queda(a);
    // Estraga a linha do passo 1 (linha 2): nenhum passo vale, mas as linhas seguintes
    // existem e não podem sumir sem o usuário saber.
    let mut bytes = fs::read(rec(&pasta)).unwrap();
    let fim_cab = bytes.iter().position(|b| *b == b'\n').unwrap() + 1;
    let alvo = fim_cab
        + bytes[fim_cab..]
            .windows(3)
            .position(|w| w == b"\"1\"")
            .unwrap()
        + 1;
    bytes[alvo] = b'8';
    fs::write(rec(&pasta), &bytes).unwrap();

    let b = pendente(reabrir(&pasta, &relogio));
    assert_eq!(
        b.situacao(),
        SituacaoRecuperacao::Disponivel {
            passos: 0,
            problema: Some(ProblemaRecuperacao::LinhaEstragada { linha: 2 })
        }
    );
    // Descartar guarda de lado; nada é apagado.
    let a = b.descartar().unwrap();
    assert!(
        pasta
            .listar()
            .iter()
            .any(|n| n.starts_with("obra.axarq.recuperacao.descartada-"))
    );
    queda(a);
}

#[test]
fn recuperacao_de_outra_gravacao_nunca_e_aplicada() {
    let (pasta, relogio, mut a) = preparar("outra", Projeto::novo("Original"));
    mexer(&mut a, 2);
    // Guarda a recuperação desta gravação e salva de novo (gravação nova).
    let velha = fs::read(rec(&pasta)).unwrap();
    a.documento.salvar(&a.projeto).unwrap();
    a.documento.fechar().unwrap();
    fs::write(rec(&pasta), &velha).unwrap();

    let b = aberto(reabrir(&pasta, &relogio));
    match &b.recuperacao {
        SituacaoRecuperacao::DeOutraGravacao {
            id_projeto,
            id_gravacao,
            movido_para,
        } => {
            assert_eq!(*id_projeto, Some(b.documento.id_projeto()));
            assert!(id_gravacao.is_some());
            assert_ne!(*id_gravacao, b.documento.id_gravacao());
            assert_eq!(fs::read(movido_para).unwrap(), velha);
            assert!(
                movido_para
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("obra.axarq.recuperacao.antiga-")
            );
        }
        outro => panic!("{outro:?}"),
    }
    assert!(!rec(&pasta).exists());
    assert_eq!(b.projeto.meta().nome, "Original");
}

#[test]
fn recuperacao_de_outro_projeto_ou_ilegivel_nunca_e_aplicada() {
    let (pasta, relogio, a) = preparar("outro-projeto", Projeto::novo("Original"));
    queda(a);
    // Recuperação de outro projeto com o mesmo nome de arquivo.
    let (outra_pasta, _, mut outro) = preparar("outro-projeto-2", Projeto::novo("Outro"));
    mexer(&mut outro, 1);
    queda(outro);
    fs::copy(rec(&outra_pasta), rec(&pasta)).unwrap();
    let b = aberto(reabrir(&pasta, &relogio));
    assert!(matches!(
        b.recuperacao,
        SituacaoRecuperacao::DeOutraGravacao { .. }
    ));
    queda(b);

    // Cabeçalho estragado.
    fs::write(rec(&pasta), b"{\"lixo\":1}\n{\"seq\":1}\n").unwrap();
    let b = aberto(reabrir(&pasta, &relogio));
    assert!(matches!(
        b.recuperacao,
        SituacaoRecuperacao::DeOutraGravacao {
            id_projeto: None,
            id_gravacao: None,
            ..
        }
    ));
}

#[test]
fn recuperacao_de_outra_versao_do_formato_nunca_e_aplicada() {
    let (pasta, relogio, mut a) = preparar("outra-versao", Projeto::novo("Original"));
    mexer(&mut a, 2);
    queda(a);
    let versao = format!("\"versao_formato\":{}", modelo::VERSAO_FORMATO);
    mexer_no_cabecalho(&rec(&pasta), &versao, "\"versao_formato\":999");
    let velha = fs::read(rec(&pasta)).unwrap();

    let b = aberto(reabrir(&pasta, &relogio));
    match &b.recuperacao {
        SituacaoRecuperacao::DeOutraVersaoDoFormato {
            versao_formato,
            movido_para,
        } => {
            assert_eq!(*versao_formato, 999);
            assert_eq!(fs::read(movido_para).unwrap(), velha, "guardada intacta");
            assert!(
                movido_para
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("obra.axarq.recuperacao.outra-versao-")
            );
        }
        outro => panic!("{outro:?}"),
    }
    assert!(!rec(&pasta).exists());
    assert_eq!(b.projeto.meta().nome, "Original");
}

/// O diário de uma gravação da versão 1 (antes dos objetos de construção) não é convertido:
/// continua sendo guardado ao lado, intacto, e nunca aplicado.
#[test]
fn recuperacao_da_versao_1_e_guardada_e_nao_convertida() {
    let (pasta, relogio, mut a) = preparar("versao-1", Projeto::novo("Original"));
    mexer(&mut a, 2);
    queda(a);
    let versao = format!("\"versao_formato\":{}", modelo::VERSAO_FORMATO);
    mexer_no_cabecalho(&rec(&pasta), &versao, "\"versao_formato\":1");
    let velha = fs::read(rec(&pasta)).unwrap();

    let b = aberto(reabrir(&pasta, &relogio));
    match &b.recuperacao {
        SituacaoRecuperacao::DeOutraVersaoDoFormato {
            versao_formato,
            movido_para,
        } => {
            assert_eq!(*versao_formato, 1);
            assert_eq!(fs::read(movido_para).unwrap(), velha, "guardada intacta");
        }
        outro => panic!("{outro:?}"),
    }
    assert!(!rec(&pasta).exists());
    assert_eq!(b.projeto.meta().nome, "Original");
}

/// O diário de uma gravação da versão 2 (antes do documento do desenho 2D) não é convertido:
/// continua sendo guardado ao lado, intacto, e nunca aplicado.
#[test]
fn recuperacao_da_versao_2_e_guardada_e_nao_convertida() {
    let (pasta, relogio, mut a) = preparar("versao-2", Projeto::novo("Original"));
    mexer(&mut a, 2);
    queda(a);
    let versao = format!("\"versao_formato\":{}", modelo::VERSAO_FORMATO);
    mexer_no_cabecalho(&rec(&pasta), &versao, "\"versao_formato\":2");
    let velha = fs::read(rec(&pasta)).unwrap();

    let b = aberto(reabrir(&pasta, &relogio));
    match &b.recuperacao {
        SituacaoRecuperacao::DeOutraVersaoDoFormato {
            versao_formato,
            movido_para,
        } => {
            assert_eq!(*versao_formato, 2);
            assert_eq!(fs::read(movido_para).unwrap(), velha, "guardada intacta");
        }
        outro => panic!("{outro:?}"),
    }
    assert!(!rec(&pasta).exists());
    assert_eq!(b.projeto.meta().nome, "Original");
}

#[test]
fn registro_que_nao_aplica_para_e_relata() {
    let (pasta, relogio, mut a) = preparar("nao-aplica", Projeto::novo("Original"));
    let mut p = a.projeto.clone();
    let r1 = renomear(&mut p, "Um");
    a.documento.registrar(&r1).unwrap();
    // O mesmo registro de novo: o "antes" ("Original") não confere mais.
    a.documento.registrar(&r1).unwrap();
    a.documento.registrar(&renomear(&mut p, "Dois")).unwrap();
    queda(a);

    let b = pendente(reabrir(&pasta, &relogio));
    assert!(matches!(
        b.situacao(),
        SituacaoRecuperacao::Disponivel { passos: 3, .. }
    ));
    let original = fs::read(rec(&pasta)).unwrap();
    let Err(falha) = b.aplicar() else {
        panic!("o segundo passo não aplica")
    };
    let aberto = match falha {
        FalhaAoRecuperar::PassoNaoAplicou {
            aberto,
            passo,
            aplicados,
            erro,
        } => {
            assert_eq!((passo, aplicados), (2, 1));
            assert!(matches!(*erro, modelo::Erro::RegistroNaoConfere { .. }));
            aberto
        }
        outra => panic!("{outra:?}"),
    };
    assert_eq!(aberto.projeto.meta().nome, "Um");
    // O original ficou guardado de lado, inteiro; a recuperação nova tem só o passo aplicado.
    let guardado = pasta
        .listar()
        .into_iter()
        .find(|n| n.starts_with("obra.axarq.recuperacao.nao-aplicada-"))
        .expect("original guardado");
    assert_eq!(fs::read(pasta.caminho(&guardado)).unwrap(), original);
    queda(*aberto);
    let c = pendente(reabrir(&pasta, &relogio));
    assert!(matches!(
        c.situacao(),
        SituacaoRecuperacao::Disponivel { passos: 1, .. }
    ));
}

#[test]
fn descartar_guarda_de_lado_e_libera_o_registro() {
    let (pasta, relogio, mut a) = preparar("descartar", Projeto::novo("Original"));
    mexer(&mut a, 2);
    queda(a);
    let b = pendente(reabrir(&pasta, &relogio));
    // Pendente: ainda não há documento editável, só consulta.
    assert_eq!(
        b.documento().caminho(),
        Some(pasta.caminho("obra.axarq").as_path())
    );
    let mut b = b.descartar().unwrap();
    assert!(
        pasta
            .listar()
            .iter()
            .any(|n| n.starts_with("obra.axarq.recuperacao.descartada-"))
    );
    let mut p = b.projeto.clone();
    b.documento.registrar(&renomear(&mut p, "Novo")).unwrap();
    queda(b);
    let c = pendente(reabrir(&pasta, &relogio));
    assert!(matches!(
        c.situacao(),
        SituacaoRecuperacao::Disponivel { passos: 1, .. }
    ));
    assert_eq!(c.aplicar().unwrap().projeto.meta().nome, "Novo");
}

#[test]
fn fechar_sem_alteracao_apaga_e_fechar_descartando_guarda_de_lado() {
    let (pasta, relogio, a) = preparar("fechar", Projeto::novo("Original"));
    a.documento.fechar().unwrap();
    assert_eq!(pasta.listar(), ["obra.axarq"]);

    let mut b = aberto(reabrir(&pasta, &relogio));
    mexer(&mut b, 1);
    b.documento.fechar().unwrap();
    assert!(
        rec(&pasta).exists(),
        "alteração sem salvar continua protegida"
    );

    // Pendente de novo: descartar e fechar.
    let c = pendente(reabrir(&pasta, &relogio)).descartar().unwrap();
    c.documento.fechar().unwrap();
    assert!(!rec(&pasta).exists());
    let mut d = aberto(reabrir(&pasta, &relogio));
    assert_eq!(d.recuperacao, SituacaoRecuperacao::Nenhuma);

    // Fechar descartando um trabalho em andamento.
    mexer(&mut d, 1);
    d.documento.fechar_descartando().unwrap();
    assert!(!rec(&pasta).exists());
    assert!(
        pasta
            .listar()
            .iter()
            .any(|n| n.starts_with("obra.axarq.recuperacao.descartada-"))
    );
    let e = aberto(reabrir(&pasta, &relogio));
    assert_eq!(e.recuperacao, SituacaoRecuperacao::Nenhuma);
}

#[test]
fn pasta_de_recuperacao_configuravel_e_nome_com_o_caminho() {
    let pasta = PastaTemp::nova("pasta-rec");
    let outra = PastaTemp::nova("pasta-rec-destino");
    let relogio = RelogioFalso::novo();
    let mut cfg = configuracao(&relogio);
    cfg.pasta_recuperacao = Some(outra.0.clone());
    let mut p = Projeto::novo("Original");
    let mut doc = Documento::novo(&p, cfg.clone()).unwrap();
    // Sem arquivo ainda: a recuperação (e o bloqueio) já estão na pasta configurada.
    assert_eq!(outra.listar().len(), 2, "{:?}", outra.listar());
    let caminho = pasta.caminho("obra.axarq");
    doc.salvar_como(&caminho, &p).unwrap();
    doc.registrar(&renomear(&mut p, "Mudado")).unwrap();
    let esperado = caminho_da_recuperacao(&caminho, Some(&outra.0));
    assert_eq!(doc.caminho_recuperacao(), Some(esperado.clone()));
    // O nome leva o do arquivo e 16 hexadecimais do caminho absoluto.
    let nome = esperado.file_name().unwrap().to_string_lossy().into_owned();
    let meio = nome
        .strip_prefix("obra.axarq.")
        .and_then(|n| n.strip_suffix(".recuperacao"))
        .unwrap();
    assert_eq!(meio.len(), 16, "{nome}");
    assert!(meio.bytes().all(|b| b.is_ascii_hexdigit()), "{nome}");
    assert_eq!(
        pasta.listar(),
        [
            "obra.axarq",
            "obra.axarq.trava",
            "obra.axarq.trava.viva.<id>"
        ]
    );
    assert_eq!(outra.listar(), std::slice::from_ref(&nome));
    queda_documento(doc);
    let r = pendente(Documento::abrir(&caminho, cfg).unwrap());
    assert!(matches!(
        r.situacao(),
        SituacaoRecuperacao::Disponivel { passos: 1, .. }
    ));
}

#[test]
fn projetos_de_mesmo_nome_em_pastas_diferentes_nao_dividem_a_recuperacao() {
    let rec_comum = PastaTemp::nova("rec-comum");
    let a = PastaTemp::nova("proj-a");
    let b = PastaTemp::nova("proj-b");
    let relogio = RelogioFalso::novo();
    let mut cfg = configuracao(&relogio);
    cfg.pasta_recuperacao = Some(rec_comum.0.clone());
    let mut docs = Vec::new();
    for (pasta, nome) in [(&a, "Do A"), (&b, "Do B")] {
        let mut p = Projeto::novo("Original");
        criar_arquivo(&pasta.caminho("obra.axarq"), &p, cfg.clone());
        let mut doc = aberto(Documento::abrir(&pasta.caminho("obra.axarq"), cfg.clone()).unwrap());
        doc.documento.registrar(&renomear(&mut p, nome)).unwrap();
        docs.push((doc, p));
    }
    assert_eq!(rec_comum.listar().len(), 2, "{:?}", rec_comum.listar());
    assert_ne!(
        docs[0].0.documento.caminho_recuperacao(),
        docs[1].0.documento.caminho_recuperacao()
    );
    for (doc, _) in docs {
        queda(doc);
    }
    for (pasta, nome) in [(&a, "Do A"), (&b, "Do B")] {
        let r = pendente(Documento::abrir(&pasta.caminho("obra.axarq"), cfg.clone()).unwrap());
        assert_eq!(r.aplicar().unwrap().projeto.meta().nome, nome);
    }
}

#[test]
fn projeto_sem_arquivo_recupera_pela_pasta_informada() {
    let pasta = PastaTemp::nova("sem-arquivo");
    let relogio = RelogioFalso::novo();
    let cfg = configuracao_com_pasta(&relogio, &pasta);
    assert_eq!(cfg.pasta_de_recuperacao_sem_arquivo(), pasta.0);
    let mut p = Projeto::novo("Sem nome");
    let base = p.clone();
    let mut doc = Documento::novo(&p, cfg.clone()).unwrap();
    let id = doc.id_projeto();
    doc.registrar(&renomear(&mut p, "Cozinha")).unwrap();
    doc.registrar(&novo_desenho(&mut p, "Planta")).unwrap();
    let caminho_rec = caminho_da_recuperacao_sem_arquivo(&pasta.0, id);

    // Com o documento aberto, a recuperação está em uso: não é listada como disponível,
    // não abre e não se descarta.
    let lista = listar_recuperacoes_sem_arquivo(&pasta.0).unwrap();
    assert!(lista.disponiveis.is_empty(), "{lista:?}");
    assert_eq!(lista.em_uso, std::slice::from_ref(&caminho_rec));
    assert!(matches!(
        Documento::abrir_recuperacao_sem_arquivo(&caminho_rec, cfg.clone()),
        Err(Erro::RecuperacaoEmUso { .. })
    ));

    // "Queda": o bloqueio some com o processo, o arquivo fica.
    queda_documento(doc);
    let lista = listar_recuperacoes_sem_arquivo(&pasta.0).unwrap();
    assert_eq!(lista.disponiveis, std::slice::from_ref(&caminho_rec));
    assert!(lista.em_uso.is_empty());

    let r = Documento::abrir_recuperacao_sem_arquivo(&lista.disponiveis[0], cfg.clone()).unwrap();
    assert_eq!(r.projeto(), &base);
    assert_eq!(r.documento().id_projeto(), id);
    assert!(matches!(
        r.situacao(),
        SituacaoRecuperacao::Disponivel { passos: 2, .. }
    ));
    // Aberta por esta janela, está em uso para as outras.
    assert_eq!(
        listar_recuperacoes_sem_arquivo(&pasta.0).unwrap().em_uso,
        std::slice::from_ref(&caminho_rec)
    );
    let mut a = r.aplicar().unwrap();
    assert_eq!(a.projeto, p);

    // Salvar como: a recuperação sem arquivo some e vai para o lado do projeto.
    let destino = pasta.0.join("salvo");
    fs::create_dir(&destino).unwrap();
    a.documento
        .salvar_como(&destino.join("cozinha.axarq"), &a.projeto)
        .unwrap();
    let lista = listar_recuperacoes_sem_arquivo(&pasta.0).unwrap();
    assert!(lista.disponiveis.is_empty() && lista.em_uso.is_empty());
    assert!(!caminho_rec.exists());
    assert_eq!(a.documento.id_projeto(), id);
    a.documento.fechar().unwrap();
    let b =
        aberto(Documento::abrir(&destino.join("cozinha.axarq"), configuracao(&relogio)).unwrap());
    assert_eq!(b.projeto, p);
    assert_eq!(b.documento.id_projeto(), id);

    // Pasta inexistente: lista vazia.
    assert_eq!(
        listar_recuperacoes_sem_arquivo(&pasta.0.join("nada")).unwrap(),
        ListagemSemArquivo::default()
    );
}

#[test]
fn recuperacao_sem_arquivo_de_pasta_com_nome_que_nao_confere_e_recusada() {
    let pasta = PastaTemp::nova("sem-arquivo-nome");
    let relogio = RelogioFalso::novo();
    let cfg = configuracao_com_pasta(&relogio, &pasta);
    let p = Projeto::novo("x");
    let doc = Documento::novo(&p, cfg.clone()).unwrap();
    let id = doc.id_projeto();
    queda_documento(doc);
    let certo = caminho_da_recuperacao_sem_arquivo(&pasta.0, id);
    let errado = pasta
        .0
        .join(format!("{}.recuperacao", modelo::Uuid::new_v4()));
    fs::copy(&certo, &errado).unwrap();
    assert!(matches!(
        Documento::abrir_recuperacao_sem_arquivo(&errado, cfg),
        Err(Erro::RecuperacaoInvalida { .. })
    ));
    // A tentativa que falhou não deixa o arquivo de vida para trás.
    assert!(
        !pasta
            .caminho(&format!(
                "{}.viva",
                errado.file_name().unwrap().to_string_lossy()
            ))
            .exists()
    );
}

#[test]
fn arquivo_de_recuperacao_e_json_lines_com_soma() {
    let (pasta, _relogio, mut a) = preparar("formato", Projeto::novo("Original"));
    mexer(&mut a, 2);
    let texto = fs::read_to_string(rec(&pasta)).unwrap();
    let linhas: Vec<&str> = texto.lines().collect();
    assert_eq!(linhas.len(), 3);
    let cab: serde_json::Value = serde_json::from_str(linhas[0]).unwrap();
    assert_eq!(cab["formato"], FORMATO_RECUPERACAO);
    assert_eq!(cab["versao"], VERSAO_RECUPERACAO);
    assert_eq!(cab["versao_formato"], modelo::VERSAO_FORMATO);
    assert_eq!(cab["id_projeto"], a.documento.id_projeto().to_string());
    assert_eq!(
        cab["id_sessao"],
        a.documento.trava().unwrap().id_sessao.to_string()
    );
    assert_eq!(
        cab["id_gravacao"],
        a.documento.id_gravacao().unwrap().to_string()
    );
    for (i, l) in linhas[1..].iter().enumerate() {
        let v: serde_json::Value = serde_json::from_str(l).unwrap();
        assert_eq!(v["seq"], i + 1);
        assert_eq!(v["registro"]["nome"], "renomear");
        // A soma cobre a linha sem o campo `crc`.
        let sem = l.rsplit_once(",\"crc\":").unwrap().0;
        let soma = crc32(format!("{sem}}}").as_bytes());
        assert_eq!(v["crc"], format!("{soma:08x}"));
    }
}

/// Ponta a ponta: transações, um arrasto em grupo, desfazer e refazer pelo `Historico` real,
/// cada registro efetivamente aplicado entregue a `registrar`, queda, e a recuperação (pelo
/// ZIP real) reproduz exatamente o estado final.
#[test]
fn ponta_a_ponta_historico_real_queda_e_recuperacao() {
    use modelo::Historico;
    use std::sync::Arc;

    let pasta = PastaTemp::nova("ponta-a-ponta");
    let relogio = RelogioFalso::novo();
    let mut cfg = configuracao(&relogio);
    cfg.conteiner = Arc::new(ConteinerZip);
    let inicial = projeto_completo();
    let caminho = pasta.caminho("obra.axarq");
    let mut a = criar_e_abrir(&caminho, &inicial, cfg.clone());

    let mut p = a.projeto.clone();
    let mut h = Historico::default();
    let mut entregues = 0usize;
    macro_rules! entregar {
        ($registro:expr) => {{
            let r: Registro = $registro;
            assert!(!r.e_vazio());
            a.documento.registrar(&r).unwrap();
            entregues += 1;
        }};
    }

    // Duas transações comuns.
    for r in [renomear(&mut p, "um"), novo_desenho(&mut p, "Corte BB")] {
        h.registrar(r.clone());
        entregar!(r);
    }
    // Um arrasto: três transações, um passo só no histórico.
    h.iniciar_grupo("arrastar");
    for nome in ["g1", "g2", "g3"] {
        let r = renomear(&mut p, nome);
        h.registrar_no_grupo(r.clone()).unwrap();
        entregar!(r);
    }
    h.encerrar_grupo();
    assert_eq!(h.passos_desfazer(), 3);
    // Desfaz o arrasto e o desenho; refaz o desenho; faz algo novo (limpa o refazer);
    // desfaz e refaz de novo. Cada vez entrega o que o histórico aplicou.
    let desfeito = h.desfazer(&mut p).unwrap().expect("desfaz o arrasto");
    assert_eq!(desfeito.nome, "arrastar");
    entregar!(desfeito);
    assert_eq!(p.meta().nome, "um");
    entregar!(h.desfazer(&mut p).unwrap().expect("desfaz o desenho"));
    entregar!(h.refazer(&mut p).unwrap().expect("refaz o desenho"));
    let novo = renomear(&mut p, "final");
    h.registrar(novo.clone());
    entregar!(novo);
    assert!(!h.pode_refazer());
    entregar!(h.desfazer(&mut p).unwrap().expect("desfaz o final"));
    entregar!(h.refazer(&mut p).unwrap().expect("refaz o final"));
    assert_eq!(p.meta().nome, "final");

    // Queda: nenhum fechar, nenhum salvar.
    queda(a);
    let b = pendente(Documento::abrir(&caminho, cfg).unwrap());
    assert_eq!(
        b.situacao(),
        SituacaoRecuperacao::Disponivel {
            passos: entregues,
            problema: None
        }
    );
    assert_eq!(b.projeto(), &inicial, "o arquivo não mudou");
    let b = b.aplicar().unwrap();
    assert_eq!(
        b.projeto, p,
        "a recuperação reproduz exatamente o estado final"
    );
}

/// Editar um desenho grande grava no diário só a diferença (poucos KB por passo, não o desenho
/// inteiro antes e depois), e a recuperação refaz o mesmo projeto.
#[test]
fn edicao_de_desenho_grande_grava_so_a_diferenca_no_diario() {
    let mut base = Projeto::novo("Grande");
    let (desenho, _) = base
        .transacao("desenho grande", |tx| {
            let mut doc = Documento2D::novo();
            for k in 0..3000 {
                doc.modelo.push(Entidade2D::nova(Forma2D::Linha(Linha {
                    inicio: Vetor3D::novo(k as f64, 0.0, 0.0),
                    fim: Vetor3D::novo(k as f64, 10.0, 0.0),
                })));
            }
            Ok(tx.inserir(Desenho2D {
                dono: DonoDesenho::Projeto,
                nome: "Planta".into(),
                documento: doc,
                origem: modelo::OrigemDesenho::Livre,
            }))
        })
        .unwrap();
    let (pasta, relogio, mut a) = preparar("diario-diferenca", base);
    let mut p = a.projeto.clone();
    for k in 0..5 {
        let (_, r) = p
            .transacao("Mover linha", |tx| {
                tx.alterar(desenho, |d: &mut Desenho2D| {
                    if let Forma2D::Linha(l) = &mut d.documento.modelo[1000 + k].forma {
                        l.inicio.x += 5.0;
                        l.fim.x += 5.0;
                    }
                })
            })
            .unwrap();
        a.documento.registrar(&r).unwrap();
    }
    queda(a);
    let diario = fs::read_to_string(rec(&pasta)).unwrap();
    assert!(
        diario.contains("\"tabela\":\"diferenca_desenho\""),
        "{diario}"
    );
    assert!(
        diario.len() < 12_000,
        "o diário de 5 passos tem {} bytes",
        diario.len()
    );

    let b = pendente(reabrir(&pasta, &relogio));
    assert!(matches!(
        b.situacao(),
        SituacaoRecuperacao::Disponivel { passos: 5, .. }
    ));
    let b = b.aplicar().unwrap();
    assert_eq!(b.projeto, p);
}

/// O diário que só o cabeçalho diz ser da versão 3 não é convertido: os registros de alteração
/// dos dados gerais levam a versão do formato dentro e não conferem com a versão 3 que o
/// cabeçalho diz (dizem a versão atual). Continua sendo guardado ao lado, intacto, e nunca
/// aplicado. (O diário v3 inteiro, que confere, é convertido: `recuperacao_versao_anterior.rs`.)
#[test]
fn recuperacao_da_versao_3_e_guardada_e_nao_convertida() {
    let (pasta, relogio, mut a) = preparar("versao-3", Projeto::novo("Original"));
    mexer(&mut a, 2);
    queda(a);
    let versao = format!("\"versao_formato\":{}", modelo::VERSAO_FORMATO);
    mexer_no_cabecalho(&rec(&pasta), &versao, "\"versao_formato\":3");
    let velha = fs::read(rec(&pasta)).unwrap();

    let b = aberto(reabrir(&pasta, &relogio));
    match &b.recuperacao {
        SituacaoRecuperacao::DeOutraVersaoDoFormato {
            versao_formato,
            movido_para,
        } => {
            assert_eq!(*versao_formato, 3);
            assert_eq!(fs::read(movido_para).unwrap(), velha, "guardada intacta");
        }
        outro => panic!("{outro:?}"),
    }
    assert!(!rec(&pasta).exists());
    assert_eq!(b.projeto.meta().nome, "Original");
}
