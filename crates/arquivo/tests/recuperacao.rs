//! Recuperação (salvamento automático): queda e reabertura, linha cortada, linha estragada,
//! recuperação de outra gravação, desfazer/refazer, registro que não aplica, projeto sem
//! arquivo.

mod comum;

use std::fs;
use std::path::PathBuf;

use arquivo::*;
use comum::*;
use modelo::{Projeto, Registro};

fn aberto(a: Abertura) -> Aberto {
    match a {
        Abertura::Aberto(a) => *a,
        Abertura::Travado(t) => panic!("travado: {t:?}"),
    }
}

/// Projeto gravado em `obra.axarq`, aberto para edição.
fn preparar(nome: &str, projeto: Projeto) -> (PastaTemp, RelogioFalso, Aberto) {
    let pasta = PastaTemp::nova(nome);
    let relogio = RelogioFalso::novo();
    let mut doc = Documento::novo(&projeto, configuracao(&relogio), &pasta.0).unwrap();
    doc.salvar_como(&pasta.caminho("obra.axarq"), &projeto)
        .unwrap();
    doc.fechar().unwrap();
    let a = aberto(Documento::abrir(&pasta.caminho("obra.axarq"), configuracao(&relogio)).unwrap());
    (pasta, relogio, a)
}

fn reabrir(pasta: &PastaTemp, relogio: &RelogioFalso) -> Aberto {
    aberto(Documento::abrir(&pasta.caminho("obra.axarq"), configuracao(relogio)).unwrap())
}

fn rec(pasta: &PastaTemp) -> PathBuf {
    pasta.caminho("obra.axarq.recuperacao")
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
    drop(a);
    assert!(rec(&pasta).exists());

    let mut b = reabrir(&pasta, &relogio);
    assert_eq!(
        b.recuperacao,
        SituacaoRecuperacao::Disponivel {
            passos: 2,
            problema: None
        }
    );
    assert_eq!(b.documento.recuperacao_pendente(), Some(2));
    assert_eq!(b.projeto, projeto_completo(), "aberto sem aplicar");
    assert_eq!(b.documento.aplicar_recuperacao(&mut b.projeto).unwrap(), 2);
    assert_eq!(b.projeto, p);
    assert!(b.documento.alterado());

    // A recuperação continua protegendo o que foi aplicado (outra queda).
    drop(b);
    let mut c = reabrir(&pasta, &relogio);
    assert!(matches!(
        c.recuperacao,
        SituacaoRecuperacao::Disponivel { passos: 2, .. }
    ));
    c.documento.aplicar_recuperacao(&mut c.projeto).unwrap();
    assert_eq!(c.projeto, p);
    // Salvar zera.
    c.documento.salvar(&c.projeto).unwrap();
    c.documento.fechar().unwrap();
    let d = reabrir(&pasta, &relogio);
    assert_eq!(d.recuperacao, SituacaoRecuperacao::Nenhuma);
    assert_eq!(d.projeto, p);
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
    drop(a);
    let mut b = reabrir(&pasta, &relogio);
    assert!(matches!(
        b.recuperacao,
        SituacaoRecuperacao::Disponivel { passos: 5, .. }
    ));
    b.documento.aplicar_recuperacao(&mut b.projeto).unwrap();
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
    drop(a);
    // A queda cortou a última linha no meio.
    let bytes = fs::read(rec(&pasta)).unwrap();
    fs::write(rec(&pasta), &bytes[..bytes.len() - 7]).unwrap();

    let mut b = reabrir(&pasta, &relogio);
    assert_eq!(
        b.recuperacao,
        SituacaoRecuperacao::Disponivel {
            passos: 2,
            problema: Some(ProblemaRecuperacao::UltimaLinhaCortada)
        }
    );
    b.documento.aplicar_recuperacao(&mut b.projeto).unwrap();
    assert_eq!(b.projeto, p2);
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
    drop(a);
    // Troca um caractere dentro da linha do passo 2 (linha 3 do arquivo).
    let mut bytes = fs::read(rec(&pasta)).unwrap();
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

    let mut b = reabrir(&pasta, &relogio);
    assert_eq!(
        b.recuperacao,
        SituacaoRecuperacao::Disponivel {
            passos: 1,
            problema: Some(ProblemaRecuperacao::LinhaEstragada { linha: 3 })
        }
    );
    assert_eq!(b.documento.aplicar_recuperacao(&mut b.projeto).unwrap(), 1);
    assert_eq!(b.projeto, p1);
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

    let b = reabrir(&pasta, &relogio);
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
    assert_eq!(b.documento.recuperacao_pendente(), None);
    assert_eq!(b.projeto.meta().nome, "Original");
}

#[test]
fn recuperacao_de_outro_projeto_ou_ilegivel_nunca_e_aplicada() {
    let (pasta, relogio, a) = preparar("outro-projeto", Projeto::novo("Original"));
    drop(a);
    // Recuperação de outro projeto com o mesmo nome de arquivo.
    let (outra_pasta, _, mut outro) = preparar("outro-projeto-2", Projeto::novo("Outro"));
    mexer(&mut outro, 1);
    drop(outro);
    fs::copy(rec(&outra_pasta), rec(&pasta)).unwrap();
    let b = reabrir(&pasta, &relogio);
    assert!(matches!(
        b.recuperacao,
        SituacaoRecuperacao::DeOutraGravacao { .. }
    ));
    drop(b);

    // Cabeçalho estragado.
    fs::write(rec(&pasta), b"{\"lixo\":1}\n{\"seq\":1}\n").unwrap();
    let b = reabrir(&pasta, &relogio);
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
fn registro_que_nao_aplica_para_e_relata() {
    let (pasta, relogio, mut a) = preparar("nao-aplica", Projeto::novo("Original"));
    let mut p = a.projeto.clone();
    let r1 = renomear(&mut p, "Um");
    a.documento.registrar(&r1).unwrap();
    // O mesmo registro de novo: o "antes" ("Original") não confere mais.
    a.documento.registrar(&r1).unwrap();
    a.documento.registrar(&renomear(&mut p, "Dois")).unwrap();
    drop(a);

    let mut b = reabrir(&pasta, &relogio);
    assert!(matches!(
        b.recuperacao,
        SituacaoRecuperacao::Disponivel { passos: 3, .. }
    ));
    let erro = b.documento.aplicar_recuperacao(&mut b.projeto).unwrap_err();
    match erro {
        Erro::RegistroNaoAplicou {
            passo,
            aplicados,
            erro,
        } => {
            assert_eq!((passo, aplicados), (2, 1));
            assert!(matches!(*erro, modelo::Erro::RegistroNaoConfere { .. }));
        }
        outro => panic!("{outro:?}"),
    }
    assert_eq!(b.projeto.meta().nome, "Um");
    assert_eq!(b.documento.recuperacao_pendente(), None);
    // O original ficou guardado de lado; a recuperação nova tem só o passo aplicado.
    assert!(
        pasta
            .listar()
            .iter()
            .any(|n| n.starts_with("obra.axarq.recuperacao.nao-aplicada-"))
    );
    drop(b);
    let c = reabrir(&pasta, &relogio);
    assert!(matches!(
        c.recuperacao,
        SituacaoRecuperacao::Disponivel { passos: 1, .. }
    ));
}

#[test]
fn descartar_guarda_de_lado_e_libera_o_registro() {
    let (pasta, relogio, mut a) = preparar("descartar", Projeto::novo("Original"));
    mexer(&mut a, 2);
    drop(a);
    let mut b = reabrir(&pasta, &relogio);
    let mut p = b.projeto.clone();
    // Pendente: registrar e salvar recusam.
    assert!(matches!(
        b.documento.registrar(&renomear(&mut p, "x")),
        Err(Erro::RecuperacaoPendente)
    ));
    assert!(matches!(
        b.documento.salvar(&b.projeto),
        Err(Erro::RecuperacaoPendente)
    ));
    b.documento.descartar_recuperacao().unwrap();
    assert!(matches!(
        b.documento.descartar_recuperacao(),
        Err(Erro::SemRecuperacao)
    ));
    assert!(
        pasta
            .listar()
            .iter()
            .any(|n| n.starts_with("obra.axarq.recuperacao.descartada-"))
    );
    let mut p = b.projeto.clone();
    b.documento.registrar(&renomear(&mut p, "Novo")).unwrap();
    drop(b);
    let mut c = reabrir(&pasta, &relogio);
    assert!(matches!(
        c.recuperacao,
        SituacaoRecuperacao::Disponivel { passos: 1, .. }
    ));
    c.documento.aplicar_recuperacao(&mut c.projeto).unwrap();
    assert_eq!(c.projeto.meta().nome, "Novo");
}

#[test]
fn fechar_sem_alteracao_apaga_e_fechar_descartando_guarda_de_lado() {
    let (pasta, relogio, a) = preparar("fechar", Projeto::novo("Original"));
    a.documento.fechar().unwrap();
    assert_eq!(pasta.listar(), ["obra.axarq"]);

    let mut b = reabrir(&pasta, &relogio);
    mexer(&mut b, 1);
    b.documento.fechar().unwrap();
    assert!(
        rec(&pasta).exists(),
        "alteração sem salvar continua protegida"
    );

    let c = reabrir(&pasta, &relogio);
    c.documento.fechar_descartando().unwrap();
    assert!(!rec(&pasta).exists());
    let d = reabrir(&pasta, &relogio);
    assert_eq!(d.recuperacao, SituacaoRecuperacao::Nenhuma);
}

#[test]
fn pasta_de_recuperacao_configuravel() {
    let pasta = PastaTemp::nova("pasta-rec");
    let outra = PastaTemp::nova("pasta-rec-destino");
    let relogio = RelogioFalso::novo();
    let mut cfg = configuracao(&relogio);
    cfg.pasta_recuperacao = Some(outra.0.clone());
    let mut p = Projeto::novo("Original");
    let mut doc = Documento::novo(&p, cfg.clone(), &pasta.0).unwrap();
    doc.salvar_como(&pasta.caminho("obra.axarq"), &p).unwrap();
    doc.registrar(&renomear(&mut p, "Mudado")).unwrap();
    assert_eq!(
        doc.caminho_recuperacao(),
        Some(outra.caminho("obra.axarq.recuperacao"))
    );
    assert_eq!(
        pasta.listar(),
        ["obra.axarq", "obra.axarq.trava", "obra.axarq.trava.viva"]
    );
    assert_eq!(outra.listar(), ["obra.axarq.recuperacao"]);
    drop(doc);
    let a = aberto(Documento::abrir(&pasta.caminho("obra.axarq"), cfg).unwrap());
    assert!(matches!(
        a.recuperacao,
        SituacaoRecuperacao::Disponivel { passos: 1, .. }
    ));
}

#[test]
fn projeto_sem_arquivo_recupera_pela_pasta_informada() {
    let pasta = PastaTemp::nova("sem-arquivo");
    let relogio = RelogioFalso::novo();
    let mut p = Projeto::novo("Sem nome");
    let base = p.clone();
    let mut doc = Documento::novo(&p, configuracao(&relogio), &pasta.0).unwrap();
    let id = doc.id_projeto();
    doc.registrar(&renomear(&mut p, "Cozinha")).unwrap();
    doc.registrar(&novo_desenho(&mut p, "Planta")).unwrap();
    drop(doc);

    let achados = listar_recuperacoes_sem_arquivo(&pasta.0).unwrap();
    assert_eq!(achados, [caminho_da_recuperacao_sem_arquivo(&pasta.0, id)]);
    let mut a =
        Documento::abrir_recuperacao_sem_arquivo(&achados[0], configuracao(&relogio)).unwrap();
    assert_eq!(a.projeto, base);
    assert_eq!(a.documento.id_projeto(), id);
    assert!(matches!(
        a.recuperacao,
        SituacaoRecuperacao::Disponivel { passos: 2, .. }
    ));
    a.documento.aplicar_recuperacao(&mut a.projeto).unwrap();
    assert_eq!(a.projeto, p);

    // Salvar como: a recuperação sem arquivo some e vai para o lado do projeto.
    let destino = pasta.0.join("salvo");
    fs::create_dir(&destino).unwrap();
    a.documento
        .salvar_como(&destino.join("cozinha.axarq"), &a.projeto)
        .unwrap();
    assert!(
        listar_recuperacoes_sem_arquivo(&pasta.0)
            .unwrap()
            .is_empty()
    );
    assert_eq!(a.documento.id_projeto(), id);
    a.documento.fechar().unwrap();
    let b =
        aberto(Documento::abrir(&destino.join("cozinha.axarq"), configuracao(&relogio)).unwrap());
    assert_eq!(b.projeto, p);
    assert_eq!(b.documento.id_projeto(), id);

    // Pasta inexistente: lista vazia. Arquivo de recuperação de projeto com arquivo é
    // recusado aqui.
    assert!(
        listar_recuperacoes_sem_arquivo(&pasta.0.join("nada"))
            .unwrap()
            .is_empty()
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
    assert_eq!(cab["id_projeto"], a.documento.id_projeto().to_string());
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
    let mut doc = Documento::novo(&inicial, cfg.clone(), &pasta.0).unwrap();
    let caminho = pasta.caminho("obra.axarq");
    doc.salvar_como(&caminho, &inicial).unwrap();
    doc.fechar().unwrap();
    let mut a = aberto(Documento::abrir(&caminho, cfg.clone()).unwrap());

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
    drop(a);
    let mut b = aberto(Documento::abrir(&caminho, cfg).unwrap());
    assert_eq!(
        b.recuperacao,
        SituacaoRecuperacao::Disponivel {
            passos: entregues,
            problema: None
        }
    );
    assert_eq!(b.projeto, inicial, "o arquivo não mudou");
    assert_eq!(
        b.documento.aplicar_recuperacao(&mut b.projeto).unwrap(),
        entregues
    );
    assert_eq!(
        b.projeto, p,
        "a recuperação reproduz exatamente o estado final"
    );
}
