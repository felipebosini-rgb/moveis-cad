//! Falha injetada em cada passo da gravação: o definitivo anterior continua abrindo, o
//! temporário é apagado e o erro diz o passo.

use std::io;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use modelo::Projeto;

use super::*;
use crate::{Destino, Entrada, ErroPacote, Origem};

/// Contêiner trivial de teste: linhas "nome\ttamanho\n" seguidas dos bytes.
#[derive(Debug)]
struct Simples;

impl Conteiner for Simples {
    fn escrever(&self, entradas: &[Entrada], destino: &mut dyn Destino) -> io::Result<()> {
        for e in entradas {
            writeln!(destino, "{}\t{}", e.nome, e.bytes.len())?;
            destino.write_all(&e.bytes)?;
        }
        Ok(())
    }

    fn ler(&self, origem: &mut dyn Origem, limites: &Limites) -> Result<Vec<Entrada>, ErroPacote> {
        let mut tudo = Vec::new();
        origem.read_to_end(&mut tudo).map_err(ErroPacote::Leitura)?;
        let invalido = || ErroPacote::ConteinerInvalido {
            detalhe: "simples".into(),
        };
        let mut resto = &tudo[..];
        let mut entradas = Vec::new();
        let mut total = 0;
        while !resto.is_empty() {
            let fim = resto
                .iter()
                .position(|&b| b == b'\n')
                .ok_or_else(invalido)?;
            let cabeca = std::str::from_utf8(&resto[..fim]).map_err(|_| invalido())?;
            let (nome, tamanho) = cabeca.split_once('\t').ok_or_else(invalido)?;
            let tamanho: usize = tamanho.parse().map_err(|_| invalido())?;
            resto = &resto[fim + 1..];
            if resto.len() < tamanho {
                return Err(invalido());
            }
            let bytes = limites.ler_entrada(nome, &mut &resto[..tamanho], &mut total)?;
            resto = &resto[tamanho..];
            entradas.push(Entrada {
                nome: nome.to_owned(),
                bytes,
            });
        }
        Ok(entradas)
    }
}

#[derive(Debug)]
struct Falso(Mutex<SystemTime>);

impl Relogio for Falso {
    fn agora(&self) -> SystemTime {
        *self.0.lock().unwrap()
    }
}

fn cfg() -> Configuracao {
    let mut c = Configuracao::nova(Arc::new(Simples));
    c.relogio = Arc::new(Falso(Mutex::new(
        UNIX_EPOCH + Duration::from_secs(1_796_391_910),
    )));
    c.identidade = Identidade {
        usuario: "ana".into(),
        maquina: "oficina".into(),
        pid: 1,
    };
    c
}

struct Pasta(PathBuf);

impl Drop for Pasta {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn pasta() -> Pasta {
    let p = std::env::temp_dir().join(format!("arquivo-injecao-{}", Uuid::new_v4().simple()));
    fs::create_dir_all(&p).unwrap();
    Pasta(p)
}

fn renomear(p: &mut Projeto, nome: &str) -> Registro {
    p.transacao("renomear", |tx| {
        tx.alterar_meta(|m| m.nome = nome.into());
        Ok(())
    })
    .unwrap()
    .1
}

/// Nomes dos arquivos da pasta; o arquivo de vida de uma sessão
/// (`<arquivo>.trava.viva.<uuid>`) aparece como `<arquivo>.trava.viva.<id>`.
fn nomes(pasta: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(pasta)
        .unwrap()
        .map(|e| {
            let nome = e.unwrap().file_name().to_string_lossy().into_owned();
            match nome.rsplit_once(".trava.viva.") {
                Some((base, id)) if Uuid::parse_str(id).is_ok() => {
                    format!("{base}.trava.viva.<id>")
                }
                _ => nome,
            }
        })
        .collect();
    v.sort();
    v
}

/// Cria `obra.axarq` em `dir` e devolve o documento aberto nele, com a recuperação ao lado.
fn criar(dir: &Pasta, p: &Projeto) -> Documento {
    let rec = pasta();
    let mut c = cfg();
    c.pasta_recuperacao = Some(rec.0.clone());
    let mut doc = Documento::novo(p, c).unwrap();
    let caminho = dir.0.join("obra.axarq");
    doc.salvar_como(&caminho, p).unwrap();
    doc.fechar().unwrap();
    match Documento::abrir(&caminho, cfg()).unwrap() {
        Abertura::Aberto(a) => a.documento,
        outra => panic!("{outra:?}"),
    }
}

#[test]
fn falha_em_cada_passo_antes_da_troca_deixa_o_definitivo_intacto() {
    for passo in [
        PassoGravacao::ConferirTrava,
        PassoGravacao::GravarTemporario,
        PassoGravacao::ConferirTemporario,
        PassoGravacao::CopiarBak,
        PassoGravacao::Trocar,
    ] {
        let dir = pasta();
        let caminho = dir.0.join("obra.axarq");
        let mut p = Projeto::novo("Original");
        let mut doc = criar(&dir, &p);
        let gravacao = doc.id_gravacao();
        let bytes_antes = fs::read(&caminho).unwrap();

        doc.registrar(&renomear(&mut p, "Nova")).unwrap();
        doc.falhar_em = Some(passo);
        let erro = doc.salvar(&p).unwrap_err();
        assert_eq!(erro.passo_gravacao(), Some(passo), "{erro:?}");

        // O definitivo é o anterior, abre, e não sobrou temporário.
        assert_eq!(fs::read(&caminho).unwrap(), bytes_antes, "{passo:?}");
        let lido = Documento::abrir_somente_leitura(&caminho, cfg()).unwrap();
        assert_eq!(lido.projeto.meta().nome, "Original");
        assert!(
            !nomes(&dir.0).iter().any(|n| n.ends_with(".tmp")),
            "{passo:?}: {:?}",
            nomes(&dir.0)
        );
        // O documento não mudou de estado e a recuperação continua valendo.
        assert_eq!(doc.id_gravacao(), gravacao);
        assert!(doc.alterado());
        assert!(!doc.recuperacao_interrompida());
        doc.registrar(&renomear(&mut p, "Nova 2")).unwrap();

        // Sem a falha, grava.
        doc.falhar_em = None;
        doc.salvar(&p).unwrap();
        let lido = Documento::abrir_somente_leitura(&caminho, cfg()).unwrap();
        assert_eq!(lido.projeto.meta().nome, "Nova 2");
        doc.fechar().unwrap();
    }
}

#[test]
fn falha_ao_iniciar_a_recuperacao_depois_de_gravar_e_aviso() {
    let dir = pasta();
    let caminho = dir.0.join("obra.axarq");
    let mut p = Projeto::novo("Original");
    let mut doc = criar(&dir, &p);
    doc.registrar(&renomear(&mut p, "Nova")).unwrap();
    doc.falhar_diario = true;
    // A gravação vale e o resultado é Ok, com o aviso.
    let avisos = doc.salvar(&p).unwrap();
    assert!(
        matches!(&avisos[..], [Aviso::RecuperacaoSemProtecao { .. }]),
        "{avisos:?}"
    );
    let lido = Documento::abrir_somente_leitura(&caminho, cfg()).unwrap();
    assert_eq!(lido.projeto.meta().nome, "Nova");
    assert_eq!(doc.id_gravacao(), lido.documento.id_gravacao());
    assert!(!doc.alterado());
    assert!(doc.recuperacao_interrompida());
    // O registro seguinte tenta de novo; falhando, devolve o erro de disco (e fica na memória).
    assert!(matches!(
        doc.registrar(&renomear(&mut p, "x")),
        Err(Erro::Io { .. })
    ));
    // Sem a falha, o próximo registro recria o arquivo com tudo que ainda não foi gravado.
    doc.falhar_diario = false;
    doc.registrar(&renomear(&mut p, "y")).unwrap();
    assert_eq!(doc.protecao(), &Protecao::Ativa);
    assert_eq!(doc.registros.len(), 2);
}

#[test]
fn salvar_como_com_falha_nao_muda_de_caminho_e_solta_a_trava_nova() {
    let dir = pasta();
    let caminho = dir.0.join("obra.axarq");
    let mut p = Projeto::novo("Original");
    let mut doc = criar(&dir, &p);
    doc.registrar(&renomear(&mut p, "Nova")).unwrap();
    doc.falhar_em = Some(PassoGravacao::Trocar);
    let erro = doc.salvar_como(&dir.0.join("copia.axarq"), &p).unwrap_err();
    assert_eq!(erro.passo_gravacao(), Some(PassoGravacao::Trocar));
    assert_eq!(doc.caminho(), Some(caminho.as_path()));
    assert_eq!(
        nomes(&dir.0),
        [
            "obra.axarq",
            "obra.axarq.recuperacao",
            "obra.axarq.trava",
            "obra.axarq.trava.viva.<id>"
        ]
    );

    // Falha no último passo do "salvar como": já gravou, então muda de caminho; a
    // recuperação nova não pôde ser criada e a antiga (nossa) é largada mesmo assim: o
    // trabalho está no definitivo.
    doc.falhar_em = None;
    doc.falhar_diario = true;
    let avisos = doc.salvar_como(&dir.0.join("copia.axarq"), &p).unwrap();
    assert!(
        avisos
            .iter()
            .any(|a| matches!(a, Aviso::RecuperacaoSemProtecao { .. })),
        "{avisos:?}"
    );
    assert_eq!(doc.caminho(), Some(dir.0.join("copia.axarq").as_path()));
    assert_eq!(
        nomes(&dir.0),
        [
            "copia.axarq",
            "copia.axarq.trava",
            "copia.axarq.trava.viva.<id>",
            "obra.axarq"
        ]
    );
}

#[test]
fn trava_assumida_entre_o_bak_e_a_troca_impede_a_troca() {
    let dir = pasta();
    let caminho = dir.0.join("obra.axarq");
    let mut p = Projeto::novo("Original");
    let mut doc = criar(&dir, &p);
    doc.registrar(&renomear(&mut p, "Da Ana")).unwrap();
    let antes = fs::read(&caminho).unwrap();
    // Entre a cópia do `.bak` (passo 4) e a troca (passo 5), outra sessão assume.
    let caminho_bia = caminho.clone();
    let slot = std::rc::Rc::new(std::cell::RefCell::new(None));
    let guardar = slot.clone();
    doc.gancho = Some((
        PassoGravacao::Trocar,
        Gancho(std::cell::RefCell::new(Some(Box::new(move || {
            let mut bia = cfg();
            bia.identidade.usuario = "bia".into();
            let Abertura::Travado(t) = Documento::abrir(&caminho_bia, bia.clone()).unwrap() else {
                panic!("deveria estar travado")
            };
            *guardar.borrow_mut() = Some(Documento::assumir_trava(&caminho_bia, &t, bia).unwrap());
        })))),
    ));
    let erro = doc.salvar(&p).unwrap_err();
    assert_eq!(
        erro.passo_gravacao(),
        Some(PassoGravacao::Trocar),
        "{erro:?}"
    );
    assert!(
        matches!(&erro, Erro::Gravacao { causa, .. } if matches!(**causa, Erro::TravaPerdida { .. })),
        "{erro:?}"
    );
    assert_eq!(fs::read(&caminho).unwrap(), antes, "o definitivo não mudou");
    assert!(slot.borrow().is_some());
    assert!(!nomes(&dir.0).iter().any(|n| n.ends_with(".tmp")));
    assert_eq!(doc.protecao(), &Protecao::TravaPerdida);
}

#[test]
fn falha_ao_guardar_a_recuperacao_antiga_vira_aviso_e_nao_impede_abrir() {
    let dir = pasta();
    let caminho = dir.0.join("obra.axarq");
    let mut p = Projeto::novo("Original");
    let mut doc = criar(&dir, &p);
    // Uma recuperação de outra gravação (guardada de lado ao abrir).
    doc.registrar(&renomear(&mut p, "x")).unwrap();
    let rec = caminho_da_recuperacao(&caminho, None);
    let velha = fs::read(&rec).unwrap();
    doc.salvar(&p).unwrap();
    doc.fechar().unwrap();
    fs::write(&rec, velha).unwrap();
    // Todos os nomes de "guardar de lado" ocupados por pastas: não dá para mover.
    for n in 1..1000 {
        let sufixo = if n == 1 {
            String::new()
        } else {
            format!("-{n}")
        };
        let data = DataHora::de_segundos(1_796_391_910).para_nome_de_arquivo();
        let nome = format!("obra.axarq.recuperacao.antiga-{data}{sufixo}");
        fs::create_dir(dir.0.join(nome)).unwrap();
    }
    match Documento::abrir(&caminho, cfg()).unwrap() {
        Abertura::Aberto(a) => {
            assert!(
                a.avisos
                    .iter()
                    .any(|a| matches!(a, Aviso::RecuperacaoAntigaNaoGuardada { .. })),
                "{:?}",
                a.avisos
            );
            assert_eq!(a.recuperacao, SituacaoRecuperacao::Nenhuma);
            assert!(rec.exists(), "o arquivo não sumiu");
        }
        outra => panic!("{outra:?}"),
    }
}

/// RA: "salvar como" demorado. Enquanto a Ana grava em outro caminho, a Bia assume a trava
/// do caminho de origem, aplica a recuperação herdada e continua editando. No fim do
/// "salvar como", a Ana não pode apagar a recuperação nem a pasta `.recursos/`, que agora são
/// da Bia. (O gancho só existe dentro do pacote: por isso o teste fica aqui.)
#[test]
fn ra_salvar_como_lento_nao_apaga_a_recuperacao_de_quem_assumiu_a_origem() {
    let dir = pasta();
    let caminho = dir.0.join("obra.axarq");
    let mut p = Projeto::novo("Original");
    let mut doc = criar(&dir, &p);
    doc.registrar(&renomear(&mut p, "Da Ana")).unwrap();
    let rec = caminho_da_recuperacao(&caminho, None);
    let pasta_recursos_bia = pasta_dos_recursos(&rec);

    let bia_slot: std::rc::Rc<std::cell::RefCell<Option<Aberto>>> = Default::default();
    let guardar = bia_slot.clone();
    let caminho_bia = caminho.clone();
    doc.gancho = Some((
        PassoGravacao::Trocar,
        Gancho(std::cell::RefCell::new(Some(Box::new(move || {
            let mut bia = cfg();
            bia.identidade.usuario = "bia".into();
            bia.identidade.maquina = "balcao".into();
            let Abertura::Travado(t) = Documento::abrir(&caminho_bia, bia.clone()).unwrap() else {
                panic!("deveria estar travado")
            };
            let Abertura::Recuperacao(pend) =
                Documento::assumir_trava(&caminho_bia, &t, bia).unwrap()
            else {
                panic!("a Bia deveria herdar a recuperação da Ana")
            };
            let mut aberto = pend.aplicar().unwrap();
            let mut pb = aberto.projeto.clone();
            aberto
                .documento
                .registrar(&renomear(&mut pb, "Da Bia, nao salvo"))
                .unwrap();
            // Um recurso novo da Bia, ainda não gravado: vai para `.recursos/`.
            aberto
                .documento
                .adicionar_recurso(b"textura da bia".to_vec(), "png", "bia.png")
                .unwrap();
            *guardar.borrow_mut() = Some(aberto);
        })))),
    ));

    doc.salvar_como(&dir.0.join("copia.axarq"), &p).unwrap();
    let bia = bia_slot.borrow_mut().take().expect("a Bia assumiu");
    assert_eq!(bia.documento.protecao(), &Protecao::Ativa);
    assert!(
        rec.exists() && pasta_recursos_bia.exists(),
        "a recuperação da Bia (sessão viva, com trava) foi apagada pela Ana: {:?}",
        nomes(&dir.0)
    );
}

/// Ler o projeto leva tempo: se a trava passou para outra sessão antes de o documento mexer
/// no arquivo de recuperação encontrado, o arquivo é de quem assumiu e não é tocado.
#[test]
fn recuperacao_encontrada_ao_abrir_nao_e_mexida_se_a_trava_ja_passou_para_outra_sessao() {
    let dir = pasta();
    let caminho = dir.0.join("obra.axarq");
    let p = Projeto::novo("Original");
    criar(&dir, &p).fechar().unwrap();
    let c = cfg();
    // A Ana obtém a trava, mas ainda não leu nada (é o que `abrir` faz em seguida).
    let Obtencao::Obtida(trava_ana, _) =
        Trava::obter(&caminho_da_trava(&caminho), Uuid::new_v4(), &c).unwrap()
    else {
        panic!("a Ana deveria obter a trava")
    };
    // A Bia assume antes de a Ana terminar de abrir e deixa um arquivo de recuperação seu.
    let mut bia = cfg();
    bia.identidade.usuario = "bia".into();
    bia.identidade.maquina = "balcao".into();
    let Abertura::Travado(t) = Documento::abrir(&caminho, bia.clone()).unwrap() else {
        panic!("deveria estar travado")
    };
    let _bia = Documento::assumir_trava(&caminho, &t, bia).unwrap();
    let rec = caminho_da_recuperacao(&caminho, None);
    fs::write(&rec, "da bia\n").unwrap();

    match Documento::abrir_com_trava(&caminho, c, trava_ana, Vec::new()).unwrap() {
        Abertura::Aberto(a) => {
            assert_eq!(a.documento.protecao(), &Protecao::TravaPerdida);
            assert!(
                a.avisos
                    .iter()
                    .any(|v| matches!(v, Aviso::RecuperacaoAntigaNaoGuardada { .. })),
                "{:?}",
                a.avisos
            );
        }
        outra => panic!("{outra:?}"),
    }
    assert_eq!(fs::read_to_string(&rec).unwrap(), "da bia\n");
    assert_eq!(
        nomes(&dir.0)
            .iter()
            .filter(|n| n.contains("antiga-"))
            .count(),
        0
    );
}

/// Achado 5, passo 5: o definitivo é trocado por fora (outra máquina, sincronização) depois do
/// `.bak` e antes da troca. A gravação é recusada com erro tipado e nada do que chegou por
/// fora é substituído.
#[test]
fn definitivo_trocado_por_fora_entre_o_bak_e_a_troca_e_recusado() {
    let dir = pasta();
    let caminho = dir.0.join("obra.axarq");
    let mut p = Projeto::novo("Original");
    let mut doc = criar(&dir, &p);
    doc.registrar(&renomear(&mut p, "Da Ana")).unwrap();
    // O que a outra máquina grava: um projeto de outra gravação.
    let outra_pasta = pasta();
    let de_fora = {
        criar(&outra_pasta, &Projeto::novo("Do PC2"))
            .fechar()
            .unwrap();
        fs::read(outra_pasta.0.join("obra.axarq")).unwrap()
    };
    let escrever_por_fora = de_fora.clone();
    let alvo = caminho.clone();
    doc.gancho = Some((
        PassoGravacao::Trocar,
        Gancho(std::cell::RefCell::new(Some(Box::new(move || {
            fs::write(&alvo, &escrever_por_fora).unwrap();
        })))),
    ));
    let erro = doc.salvar(&p).unwrap_err();
    assert_eq!(
        erro.passo_gravacao(),
        Some(PassoGravacao::Trocar),
        "{erro:?}"
    );
    assert!(
        matches!(&erro, Erro::Gravacao { causa, .. } if matches!(**causa, Erro::ArquivoMudouPorFora { .. })),
        "{erro:?}"
    );
    assert_eq!(
        fs::read(&caminho).unwrap(),
        de_fora,
        "o de fora não foi substituído"
    );
    assert!(
        !nomes(&dir.0).iter().any(|n| n.ends_with(".tmp")),
        "{:?}",
        nomes(&dir.0)
    );
}

/// O `rename` deu certo no servidor mas devolveu erro (resposta perdida em pasta de rede): a
/// gravação vale, porque o definitivo já é a gravação nova.
#[test]
fn rename_que_deu_certo_mas_devolveu_erro_vale_como_gravado() {
    let dir = pasta();
    let caminho = dir.0.join("obra.axarq");
    let mut p = Projeto::novo("Original");
    let mut doc = criar(&dir, &p);
    doc.registrar(&renomear(&mut p, "Da Ana")).unwrap();
    doc.erro_apos_trocar = true;
    let avisos = doc.salvar(&p).unwrap();
    assert!(avisos.is_empty(), "{avisos:?}");
    doc.erro_apos_trocar = false;
    // O documento seguiu coerente: outra gravação seguida passa na conferência do definitivo.
    doc.registrar(&renomear(&mut p, "Da Ana de novo")).unwrap();
    doc.salvar(&p).unwrap();
    doc.fechar().unwrap();
    match Documento::abrir(&caminho, cfg()).unwrap() {
        Abertura::Aberto(a) => assert_eq!(a.projeto.meta().nome, "Da Ana de novo"),
        outra => panic!("{outra:?}"),
    }
}

/// Achado 11: a conferência da trava de `posse_do_diario` isolada: o arquivo de recuperação
/// em disco é nosso, e mesmo assim, com a trava já na mão de outra sessão, não há direito.
#[test]
fn posse_do_diario_confere_a_trava_mesmo_quando_o_diario_e_nosso() {
    let dir = pasta();
    let caminho = dir.0.join("obra.axarq");
    let mut p = Projeto::novo("Original");
    let mut doc = criar(&dir, &p);
    doc.registrar(&renomear(&mut p, "Da Ana")).unwrap();
    let rec = doc.caminho_recuperacao().expect("há recuperação ao lado");
    assert!(rec.exists());
    assert_eq!(doc.posse_do_diario(&rec).unwrap(), Posse::Nossa);

    let do_diario_nosso = fs::read(&rec).unwrap();
    let nosso = doc.id_sessao;
    let mut bia = cfg();
    bia.identidade.usuario = "bia".into();
    bia.identidade.maquina = "balcao".into();
    let Abertura::Travado(t) = Documento::abrir(&caminho, bia.clone()).unwrap() else {
        panic!("deveria estar travado")
    };
    let _bia = Documento::assumir_trava(&caminho, &t, bia).unwrap();
    // A Bia mexe no arquivo ao assumir; devolve-se o conteúdo nosso para isolar a conferência
    // da trava (a do conteúdo diria "Nossa").
    fs::write(&rec, do_diario_nosso).unwrap();
    assert!(
        matches!(
            recuperacao::ler_dono(&rec, doc.cfg.limites.max_entrada_json).unwrap(),
            DonoDoDiario::Cabecalho(c) if c.id_sessao == nosso
        ),
        "o conteúdo do arquivo ainda diz que é nosso"
    );
    assert_eq!(doc.posse_do_diario(&rec).unwrap(), Posse::SemDireito);
}

/// Achado 17: se a recuperação de um projeto novo não pôde ser criada, o arquivo de vida já
/// bloqueado não fica órfão na pasta.
#[test]
fn projeto_novo_que_falha_ao_criar_a_recuperacao_nao_deixa_arquivo_de_vida() {
    let rec = pasta();
    let mut c = cfg();
    c.pasta_recuperacao = Some(rec.0.clone());
    FALHAR_DIARIO_AO_CRIAR.with(|f| f.set(true));
    let r = Documento::novo(&Projeto::novo("Novo"), c.clone());
    FALHAR_DIARIO_AO_CRIAR.with(|f| f.set(false));
    assert!(matches!(r, Err(Erro::Io { .. })), "{:?}", r.err());
    let pasta_sem_arquivo = c.pasta_de_recuperacao_sem_arquivo();
    let restos: Vec<String> = fs::read_dir(&pasta_sem_arquivo)
        .map(|d| {
            d.map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    assert!(restos.is_empty(), "{restos:?}");
    // E logo em seguida um projeto novo funciona normalmente.
    let ok = Documento::novo(&Projeto::novo("Novo"), c).unwrap();
    drop(ok);
}

/// Observação 20: o caminho do arquivo de recuperação (que depende do caminho canônico, na
/// pasta própria de recuperação) é calculado uma vez ao abrir. Se o link por onde o projeto
/// foi aberto some no meio da sessão, o nome não muda.
#[cfg(unix)]
#[test]
fn caminho_da_recuperacao_nao_muda_no_meio_da_sessao() {
    let real = pasta();
    let rec = pasta();
    let projeto = Projeto::novo("Original");
    {
        let mut doc = Documento::novo(&projeto, cfg()).unwrap();
        doc.salvar_como(&real.0.join("obra.axarq"), &projeto)
            .unwrap();
        doc.fechar().unwrap();
    }
    let ponte = pasta();
    let link = ponte.0.join("atalho");
    std::os::unix::fs::symlink(&real.0, &link).unwrap();
    let mut c = cfg();
    c.pasta_recuperacao = Some(rec.0.clone());
    let Abertura::Aberto(a) = Documento::abrir(&link.join("obra.axarq"), c.clone()).unwrap() else {
        panic!("deveria abrir")
    };
    let doc = a.documento;
    let antes = doc.caminho_recuperacao().unwrap();
    assert_eq!(
        antes,
        recuperacao::caminho_da_recuperacao(&real.0.join("obra.axarq"), Some(&rec.0)),
        "calculado a partir do caminho canônico"
    );
    // O atalho some: calculado de novo, o resultado seria outro (a pasta não canonicaliza).
    fs::remove_file(&link).unwrap();
    assert_ne!(
        recuperacao::caminho_da_recuperacao(&link.join("obra.axarq"), Some(&rec.0)),
        antes
    );
    assert_eq!(doc.caminho_recuperacao().unwrap(), antes);
    doc.fechar().ok();
}

#[test]
fn a_chave_crua_do_id_da_gravacao_e_a_do_manifesto() {
    // `id_do_definitivo` lê `CHAVE_ID_GRAVACAO` do JSON cru do manifesto, sem a cadeia de
    // conversão: o manifesto atual tem de gravar exatamente essa chave...
    let id = Uuid::from_u128(0xAB);
    let manifesto = Manifesto {
        formato: NOME_FORMATO.to_owned(),
        versao_formato: modelo::VERSAO_FORMATO,
        versao_programa: "teste".to_owned(),
        criado_em: crate::DataHora::de_segundos(1_796_000_000),
        gravado_em: crate::DataHora::de_segundos(1_796_000_000),
        id_projeto: Uuid::from_u128(1),
        id_gravacao: id,
    };
    let json = serde_json::to_value(&manifesto).unwrap();
    assert_eq!(
        json.get(CHAVE_ID_GRAVACAO).and_then(|v| v.as_str()),
        Some(id.to_string().as_str()),
        "o manifesto não grava mais a chave lida por `id_do_definitivo`: {json}"
    );
    // ...e nenhuma conversão de versão pode renomeá-la ou apagá-la.
    for conversao in crate::conversao::CONVERSOES {
        let mut dados = crate::conversao::DadosJson {
            manifesto: json.clone(),
            // Só o que cada conversão exige de um projeto da versão dela.
            projeto: serde_json::json!({"meta": {"versao_formato": conversao.de}, "ambientes": {}, "paredes": {}, "aberturas": {}, "moveis": {}}),
            desenhos: serde_json::Map::new(),
        };
        (conversao.converter)(&mut dados).unwrap_or_else(|e| {
            panic!(
                "a conversão {} falhou com o JSON de exemplo ({e}): ajuste este teste",
                conversao.de
            )
        });
        assert_eq!(
            dados.manifesto.get(CHAVE_ID_GRAVACAO),
            json.get(CHAVE_ID_GRAVACAO),
            "a conversão {} mexeu em `{CHAVE_ID_GRAVACAO}`: ajuste `id_do_definitivo`",
            conversao.de
        );
    }
}
