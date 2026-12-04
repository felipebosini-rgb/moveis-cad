//! Documento: criar, salvar, abrir, salvar como, cópia de segurança e falhas reais de disco.
//! (As falhas injetadas em cada passo estão nos testes internos, `src/documento/testes.rs`.)

mod comum;

use std::fs;
use std::io;
use std::sync::Arc;
use std::time::Duration;

use arquivo::*;
use comum::*;
use modelo::Projeto;

/// Cria `obra.axarq` com o projeto dado e devolve o documento aberto nele (a recuperação
/// fica ao lado do arquivo).
fn criar(pasta: &PastaTemp, relogio: &RelogioFalso, projeto: &Projeto) -> Documento {
    criar_e_abrir(&pasta.caminho("obra.axarq"), projeto, configuracao(relogio)).documento
}

#[test]
fn extensao_provisoria() {
    assert_eq!(EXTENSAO, "axarq");
}

#[test]
fn projeto_vazio_ida_e_volta() {
    let pasta = PastaTemp::nova("vazio");
    let relogio = RelogioFalso::novo();
    let p = Projeto::novo("Vazio");
    let doc = criar(&pasta, &relogio, &p);
    let id = doc.id_projeto();
    doc.fechar().unwrap();
    assert_eq!(pasta.listar(), ["obra.axarq"]);

    let a = aberto(Documento::abrir(&pasta.caminho("obra.axarq"), configuracao(&relogio)).unwrap());
    assert_eq!(a.projeto, p);
    assert_eq!(a.documento.id_projeto(), id);
    assert_eq!(a.recuperacao, SituacaoRecuperacao::Nenhuma);
    assert!(a.avisos.is_empty());
}

#[test]
fn projeto_completo_com_miniatura_ida_e_volta() {
    let pasta = PastaTemp::nova("completo");
    let relogio = RelogioFalso::novo();
    let p = projeto_completo();
    let rec = PastaTemp::nova("rec-completo");
    let mut doc = Documento::novo(&p, configuracao_com_pasta(&relogio, &rec)).unwrap();
    doc.definir_miniatura(Some(vec![0x89, b'P', b'N', b'G']));
    let caminho = pasta.caminho("obra.axarq");
    doc.salvar_como(&caminho, &p).unwrap();
    // Aberto: trava e a recuperação (só cabeçalho) na pasta configurada; a de projeto sem
    // arquivo foi embora.
    assert_eq!(
        pasta.listar(),
        [
            "obra.axarq",
            "obra.axarq.trava",
            "obra.axarq.trava.viva.<id>"
        ]
    );
    assert_eq!(rec.listar().len(), 1, "{:?}", rec.listar());
    doc.fechar().unwrap();
    assert!(rec.listar().is_empty(), "{:?}", rec.listar());

    let a = aberto(Documento::abrir(&caminho, configuracao(&relogio)).unwrap());
    assert_eq!(a.projeto, p);
    assert_eq!(a.documento.miniatura(), Some(&[0x89, b'P', b'N', b'G'][..]));
    assert_eq!(a.documento.caminho(), Some(caminho.as_path()));
    assert!(!a.documento.somente_leitura());
}

#[test]
fn salvar_de_novo_guarda_bak_e_novo_id_de_gravacao() {
    let pasta = PastaTemp::nova("bak");
    let relogio = RelogioFalso::novo();
    let mut p = Projeto::novo("Primeira");
    let mut doc = criar(&pasta, &relogio, &p);
    let caminho = pasta.caminho("obra.axarq");
    let primeira = doc.id_gravacao().unwrap();
    let criado = doc.criado_em();
    assert!(!pasta.listar().contains(&"obra.axarq.bak".to_string()));

    let r = renomear(&mut p, "Segunda");
    doc.registrar(&r).unwrap();
    assert!(doc.alterado());
    relogio.avancar(Duration::from_secs(60));
    doc.salvar(&p).unwrap();
    assert!(!doc.alterado());
    let segunda = doc.id_gravacao().unwrap();
    assert_ne!(primeira, segunda);
    assert_eq!(doc.criado_em(), criado);

    // O .bak é a gravação anterior e abre (só leitura: é outro nome).
    let bak = pasta.caminho("obra.axarq.bak");
    let b = Documento::abrir_somente_leitura(&bak, configuracao(&relogio)).unwrap();
    assert_eq!(b.projeto.meta().nome, "Primeira");
    assert_eq!(b.documento.id_gravacao(), Some(primeira));

    // O manifesto do definitivo.
    let m = ler_manifesto(&caminho);
    assert_eq!(m.id_gravacao, segunda);
    assert_eq!(m.id_projeto, doc.id_projeto());
    assert_eq!(m.criado_em, criado);
    assert_eq!(m.gravado_em, relogio.agora_data());
    assert_eq!(m.versao_programa, "0.1.0-teste");
    assert_eq!(m.formato, NOME_FORMATO);
    doc.fechar().unwrap();
}

#[test]
fn bak_e_gravado_por_temporario_e_substitui_o_anterior_inteiro() {
    let pasta = PastaTemp::nova("bak-atomico");
    let relogio = RelogioFalso::novo();
    let mut p = Projeto::novo("Primeira");
    let mut doc = criar(&pasta, &relogio, &p);
    let caminho = pasta.caminho("obra.axarq");
    // Um .bak velho, de outra época.
    fs::write(pasta.caminho("obra.axarq.bak"), b"bak velho e longo demais").unwrap();
    doc.registrar(&renomear(&mut p, "Segunda")).unwrap();
    let antes = fs::read(&caminho).unwrap();
    doc.salvar(&p).unwrap();
    assert_eq!(
        fs::read(pasta.caminho("obra.axarq.bak")).unwrap(),
        antes,
        "o .bak é exatamente o definitivo anterior"
    );
    assert!(
        !pasta.listar().iter().any(|n| n.ends_with(".tmp")),
        "{:?}",
        pasta.listar()
    );
    doc.fechar().unwrap();
}

fn ler_manifesto(caminho: &std::path::Path) -> Manifesto {
    let bytes = fs::read(caminho).unwrap();
    let entradas = ConteinerDeTeste
        .ler(&mut std::io::Cursor::new(&bytes[..]), &Limites::default())
        .unwrap();
    Pacote::de_entradas(entradas, &Limites::default())
        .unwrap()
        .manifesto
}

#[test]
fn saida_deterministica_fora_datas_e_id_de_gravacao() {
    let pasta = PastaTemp::nova("determinismo");
    let relogio = RelogioFalso::novo();
    let p = projeto_completo();
    let mut doc = criar(&pasta, &relogio, &p);
    let ler = |nome: &str| {
        let bytes = fs::read(pasta.caminho(nome)).unwrap();
        ConteinerDeTeste
            .ler(&mut std::io::Cursor::new(&bytes[..]), &Limites::default())
            .unwrap()
    };
    let a = ler("obra.axarq");
    relogio.avancar(Duration::from_secs(3600));
    doc.salvar(&p).unwrap();
    let b = ler("obra.axarq");
    assert_eq!(a.len(), b.len());
    // Só o manifesto muda.
    assert_ne!(a[0], b[0]);
    assert_eq!(a[1..], b[1..]);
    doc.fechar().unwrap();
}

#[test]
fn sem_caminho_pede_salvar_como() {
    let relogio = RelogioFalso::novo();
    let p = Projeto::novo("x");
    let rec = PastaTemp::nova("rec-sem-caminho");
    let mut doc = Documento::novo(&p, configuracao_com_pasta(&relogio, &rec)).unwrap();
    assert!(matches!(doc.salvar(&p), Err(Erro::SemCaminho)));
    assert_eq!(doc.caminho(), None);
    assert_eq!(doc.id_gravacao(), None);
}

#[test]
fn salvar_como_muda_trava_e_recuperacao_de_lugar() {
    let pasta = PastaTemp::nova("salvar-como");
    let relogio = RelogioFalso::novo();
    let mut p = Projeto::novo("x");
    let mut doc = criar(&pasta, &relogio, &p);
    doc.registrar(&renomear(&mut p, "y")).unwrap();
    doc.salvar_como(&pasta.caminho("copia.axarq"), &p).unwrap();
    assert_eq!(
        pasta.listar(),
        [
            "copia.axarq",
            "copia.axarq.recuperacao",
            "copia.axarq.trava",
            "copia.axarq.trava.viva.<id>",
            "obra.axarq"
        ]
    );
    // A antiga ficou livre: outra sessão abre para edição.
    let mut outra = configuracao(&relogio);
    outra.identidade = identidade("bia", "outra");
    let a = aberto(Documento::abrir(&pasta.caminho("obra.axarq"), outra).unwrap());
    assert_eq!(a.projeto.meta().nome, "x");
    assert_eq!(doc.caminho(), Some(pasta.caminho("copia.axarq").as_path()));
    doc.fechar().unwrap();
}

#[test]
fn salvar_como_no_mesmo_caminho_e_salvar() {
    let pasta = PastaTemp::nova("mesmo");
    let relogio = RelogioFalso::novo();
    let p = Projeto::novo("x");
    let mut doc = criar(&pasta, &relogio, &p);
    let antes = doc.id_gravacao();
    let mesmo = pasta.0.join(".").join("obra.axarq");
    doc.salvar_como(&mesmo, &p).unwrap();
    assert_ne!(doc.id_gravacao(), antes);
    assert!(pasta.listar().contains(&"obra.axarq.bak".to_string()));
    doc.fechar().unwrap();
}

#[test]
fn pasta_inexistente_falha_sem_mudar_o_documento() {
    let pasta = PastaTemp::nova("inexistente");
    let relogio = RelogioFalso::novo();
    let p = Projeto::novo("x");
    let mut doc = criar(&pasta, &relogio, &p);
    let destino = pasta.0.join("nao-existe").join("obra.axarq");
    let erro = doc.salvar_como(&destino, &p).unwrap_err();
    assert!(
        matches!(&erro, Erro::Io { erro, .. } if erro.kind() == io::ErrorKind::NotFound),
        "{erro:?}"
    );
    assert_eq!(doc.caminho(), Some(pasta.caminho("obra.axarq").as_path()));
    doc.salvar(&p).unwrap();
    doc.fechar().unwrap();
}

#[test]
fn abrir_arquivo_inexistente_ou_estragado() {
    let pasta = PastaTemp::nova("abrir-erro");
    let relogio = RelogioFalso::novo();
    let erro = Documento::abrir(&pasta.caminho("nada.axarq"), configuracao(&relogio)).unwrap_err();
    assert!(
        matches!(
            erro,
            Erro::Io {
                operacao: Operacao::Ler,
                ..
            }
        ),
        "{erro:?}"
    );
    // A trava criada antes de ler foi solta.
    assert!(pasta.listar().is_empty(), "{:?}", pasta.listar());

    fs::write(pasta.caminho("lixo.axarq"), b"isto nao e um projeto").unwrap();
    let erro = Documento::abrir(&pasta.caminho("lixo.axarq"), configuracao(&relogio)).unwrap_err();
    assert!(
        matches!(erro, Erro::Pacote(ErroPacote::ConteinerInvalido { .. })),
        "{erro:?}"
    );
    assert_eq!(pasta.listar(), ["lixo.axarq"]);
}

#[test]
fn manifesto_ausente_no_arquivo() {
    let pasta = PastaTemp::nova("sem-manifesto");
    let relogio = RelogioFalso::novo();
    let caminho = pasta.caminho("x.axarq");
    fs::write(
        &caminho,
        em_bytes(&[Entrada {
            nome: "projeto.json".into(),
            bytes: b"{}".to_vec(),
        }]),
    )
    .unwrap();
    let erro = Documento::abrir_somente_leitura(&caminho, configuracao(&relogio)).unwrap_err();
    assert!(matches!(
        erro,
        Erro::Pacote(ErroPacote::NaoEProjeto(MotivoNaoProjeto::ManifestoAusente))
    ));
}

#[test]
fn limites_valem_ao_abrir_o_arquivo() {
    let pasta = PastaTemp::nova("limites");
    let relogio = RelogioFalso::novo();
    let doc = criar(&pasta, &relogio, &projeto_completo());
    doc.fechar().unwrap();
    let mut cfg = configuracao(&relogio);
    cfg.limites.max_entrada = 1024;
    let erro = Documento::abrir(&pasta.caminho("obra.axarq"), cfg).unwrap_err();
    assert!(matches!(
        erro,
        Erro::Pacote(ErroPacote::EntradaGrande { limite: 1024, .. })
    ));
}

/// Contêiner que falha ao escrever ou que lê outra coisa: falhas reais nos passos 2 e 3.
#[derive(Debug)]
struct ConteinerDefeituoso {
    falhar_ao_escrever: bool,
}

impl Conteiner for ConteinerDefeituoso {
    fn escrever(&self, entradas: &[Entrada], destino: &mut dyn Destino) -> io::Result<()> {
        if self.falhar_ao_escrever {
            destino.write_all(b"pela metade")?;
            return Err(io::Error::other("disco cheio"));
        }
        ConteinerDeTeste.escrever(entradas, destino)
    }
    fn ler(&self, origem: &mut dyn Origem, limites: &Limites) -> Result<Vec<Entrada>, ErroPacote> {
        let mut entradas = ConteinerDeTeste.ler(origem, limites)?;
        if !self.falhar_ao_escrever {
            // Um bit trocado no disco.
            if let Some(e) = entradas.last_mut() {
                e.bytes[0] ^= 1;
            }
        }
        Ok(entradas)
    }
}

fn confere_intacto(pasta: &PastaTemp, relogio: &RelogioFalso, nome_esperado: &str) {
    let b = Documento::abrir_somente_leitura(&pasta.caminho("obra.axarq"), configuracao(relogio))
        .unwrap();
    assert_eq!(b.projeto.meta().nome, nome_esperado);
    assert!(
        !pasta.listar().iter().any(|n| n.ends_with(".tmp")),
        "{:?}",
        pasta.listar()
    );
}

#[test]
fn falha_real_ao_gravar_e_ao_conferir_o_temporario() {
    for (falhar_ao_escrever, passo) in [
        (true, PassoGravacao::GravarTemporario),
        (false, PassoGravacao::ConferirTemporario),
    ] {
        let pasta = PastaTemp::nova("defeito");
        let relogio = RelogioFalso::novo();
        let mut p = Projeto::novo("Original");
        let doc = criar(&pasta, &relogio, &p);
        doc.fechar().unwrap();

        // Documento novo que grava com o contêiner defeituoso por cima do arquivo bom.
        let rec = PastaTemp::nova("rec-defeito");
        let mut cfg = configuracao_com_pasta(&relogio, &rec);
        cfg.conteiner = Arc::new(ConteinerDefeituoso { falhar_ao_escrever });
        let mut doc = Documento::novo(&p, cfg).unwrap();
        doc.registrar(&renomear(&mut p, "Nova")).unwrap();
        // "salvar como" sobre o arquivo existente (livre).
        let erro = doc
            .salvar_como(&pasta.caminho("obra.axarq"), &p)
            .unwrap_err();
        assert_eq!(erro.passo_gravacao(), Some(passo), "{erro:?}");
        if passo == PassoGravacao::ConferirTemporario {
            assert!(
                matches!(
                    &erro,
                    Erro::Gravacao { causa, .. } if matches!(**causa, Erro::TemporarioDiferente)
                ),
                "{erro:?}"
            );
        }
        confere_intacto(&pasta, &relogio, "Original");
        // O documento continua sem arquivo e a trava do destino foi solta.
        assert_eq!(doc.caminho(), None);
        assert!(!pasta.listar().contains(&"obra.axarq.trava".to_string()));
    }
}

#[test]
fn falha_real_ao_copiar_o_bak() {
    let pasta = PastaTemp::nova("bak-pasta");
    let relogio = RelogioFalso::novo();
    let mut p = Projeto::novo("Original");
    let mut doc = criar(&pasta, &relogio, &p);
    // Uma pasta no lugar do .bak: a cópia falha de verdade.
    fs::create_dir(pasta.caminho("obra.axarq.bak")).unwrap();
    fs::write(pasta.caminho("obra.axarq.bak").join("x"), b"x").unwrap();
    doc.registrar(&renomear(&mut p, "Nova")).unwrap();
    let erro = doc.salvar(&p).unwrap_err();
    assert_eq!(
        erro.passo_gravacao(),
        Some(PassoGravacao::CopiarBak),
        "{erro:?}"
    );
    assert!(doc.alterado());
    confere_intacto(&pasta, &relogio, "Original");
    // E as alterações continuam protegidas pela recuperação.
    queda_documento(doc);
    let r =
        pendente(Documento::abrir(&pasta.caminho("obra.axarq"), configuracao(&relogio)).unwrap());
    assert!(matches!(
        r.situacao(),
        SituacaoRecuperacao::Disponivel { passos: 1, .. }
    ));
}

#[test]
fn falha_ao_iniciar_a_recuperacao_depois_de_gravar_e_aviso_e_nao_erro() {
    let pasta = PastaTemp::nova("rec-pasta");
    let relogio = RelogioFalso::novo();
    let mut p = Projeto::novo("Original");
    let mut doc = criar(&pasta, &relogio, &p);
    // O arquivo de recuperação só nasce com o primeiro registro.
    doc.registrar(&renomear(&mut p, "Antes")).unwrap();
    // Uma pasta não vazia no lugar do arquivo de recuperação: não dá para recriá-lo.
    fs::remove_file(pasta.caminho("obra.axarq.recuperacao")).unwrap();
    fs::create_dir(pasta.caminho("obra.axarq.recuperacao")).unwrap();
    fs::write(pasta.caminho("obra.axarq.recuperacao").join("x"), b"x").unwrap();
    // O arquivo aberto continua escrevendo no antigo (já apagado): não percebe.
    doc.registrar(&renomear(&mut p, "Nova")).unwrap();
    // A gravação vale: o resultado é Ok, com o aviso de que a proteção falhou.
    let avisos = doc.salvar(&p).unwrap();
    assert!(
        matches!(&avisos[..], [Aviso::RecuperacaoSemProtecao { .. }]),
        "{avisos:?}"
    );
    confere_intacto(&pasta, &relogio, "Nova");
    assert!(!doc.alterado());
    assert!(doc.recuperacao_interrompida());
    assert!(matches!(doc.protecao(), Protecao::Falhou { .. }));
    // Cada registro seguinte tenta recriar o arquivo; enquanto o obstáculo está lá, falha.
    assert!(matches!(
        doc.registrar(&renomear(&mut p, "Outra")),
        Err(Erro::Io { .. })
    ));
    // Tirando o obstáculo, o próximo registro recria o arquivo com tudo que não foi gravado.
    fs::remove_dir_all(pasta.caminho("obra.axarq.recuperacao")).unwrap();
    doc.registrar(&renomear(&mut p, "Mais")).unwrap();
    assert_eq!(doc.protecao(), &Protecao::Ativa);
    assert!(!doc.recuperacao_interrompida());
    queda_documento(doc);
    let r =
        pendente(Documento::abrir(&pasta.caminho("obra.axarq"), configuracao(&relogio)).unwrap());
    assert_eq!(r.passos(), 2, "o registro que falhou não se perdeu");
    assert!(
        r.situacao()
            == SituacaoRecuperacao::Disponivel {
                passos: 2,
                problema: None
            }
    );
    let a = r.aplicar().unwrap();
    assert_eq!(a.projeto.meta().nome, "Mais");
}

#[cfg(unix)]
#[test]
fn permissao_negada_na_pasta() {
    use std::os::unix::fs::PermissionsExt;
    let pasta = PastaTemp::nova("permissao");
    let relogio = RelogioFalso::novo();
    let mut p = Projeto::novo("Original");
    let mut doc = criar(&pasta, &relogio, &p);
    doc.registrar(&renomear(&mut p, "Nova")).unwrap();
    fs::set_permissions(&pasta.0, fs::Permissions::from_mode(0o555)).unwrap();
    let teste = pasta.caminho("sonda");
    if fs::write(&teste, b"x").is_ok() {
        // Como administrador (root) a permissão não vale: nada a testar aqui.
        let _ = fs::remove_file(&teste);
        fs::set_permissions(&pasta.0, fs::Permissions::from_mode(0o755)).unwrap();
        eprintln!("permissão ignorada (root): teste sem efeito");
        return;
    }
    let erro = doc.salvar(&p).unwrap_err();
    fs::set_permissions(&pasta.0, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(
        erro.passo_gravacao(),
        Some(PassoGravacao::GravarTemporario),
        "{erro:?}"
    );
    confere_intacto(&pasta, &relogio, "Original");
    doc.salvar(&p).unwrap();
    doc.fechar().unwrap();
}

#[test]
fn erro_expoe_a_causa_por_source() {
    use std::error::Error as _;
    let io = io::Error::other("disco cheio");
    let e = Erro::Io {
        operacao: Operacao::Gravar,
        caminho: "x".into(),
        erro: io,
    };
    assert_eq!(e.source().unwrap().to_string(), "disco cheio");
    let grav = Erro::Gravacao {
        passo: PassoGravacao::Trocar,
        causa: Box::new(e),
    };
    let causa = grav.source().expect("a gravação aponta a causa");
    assert!(causa.to_string().contains("disco cheio"));
    // A cadeia chega até o erro de E/S original.
    assert_eq!(
        causa.source().expect("e o erro de E/S").to_string(),
        "disco cheio"
    );
    let pacote = Erro::Pacote(ErroPacote::Leitura(io::Error::other("lendo")));
    assert_eq!(
        pacote.source().unwrap().source().unwrap().to_string(),
        "lendo"
    );
    assert!(Erro::SemCaminho.source().is_none());
}
