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

fn nomes(pasta: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(pasta)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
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
        let mut doc = Documento::novo(&p, cfg(), &dir.0).unwrap();
        doc.salvar_como(&caminho, &p).unwrap();
        let gravacao = doc.id_gravacao();
        let bytes_antes = fs::read(&caminho).unwrap();

        doc.registrar(&renomear(&mut p, "Nova")).unwrap();
        doc.falhar_em = Some(passo);
        let erro = doc.salvar(&p).unwrap_err();
        assert_eq!(erro.passo_gravacao(), Some(passo), "{erro:?}");
        assert!(!passo.definitivo_ja_gravado());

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
fn falha_ao_iniciar_a_recuperacao_ja_gravou() {
    let dir = pasta();
    let caminho = dir.0.join("obra.axarq");
    let mut p = Projeto::novo("Original");
    let mut doc = Documento::novo(&p, cfg(), &dir.0).unwrap();
    doc.salvar_como(&caminho, &p).unwrap();
    doc.registrar(&renomear(&mut p, "Nova")).unwrap();
    doc.falhar_em = Some(PassoGravacao::IniciarRecuperacao);
    let erro = doc.salvar(&p).unwrap_err();
    assert_eq!(
        erro.passo_gravacao(),
        Some(PassoGravacao::IniciarRecuperacao)
    );
    let lido = Documento::abrir_somente_leitura(&caminho, cfg()).unwrap();
    assert_eq!(lido.projeto.meta().nome, "Nova");
    assert_eq!(doc.id_gravacao(), lido.documento.id_gravacao());
    assert!(!doc.alterado());
    assert!(doc.recuperacao_interrompida());
    assert!(matches!(
        doc.registrar(&renomear(&mut p, "x")),
        Err(Erro::RecuperacaoInterrompida)
    ));
}

#[test]
fn salvar_como_com_falha_nao_muda_de_caminho_e_solta_a_trava_nova() {
    let dir = pasta();
    let caminho = dir.0.join("obra.axarq");
    let p = Projeto::novo("Original");
    let mut doc = Documento::novo(&p, cfg(), &dir.0).unwrap();
    doc.salvar_como(&caminho, &p).unwrap();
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
            "obra.axarq.trava.viva"
        ]
    );

    // Falha no último passo do "salvar como": já gravou, então muda de caminho.
    doc.falhar_em = Some(PassoGravacao::IniciarRecuperacao);
    let erro = doc.salvar_como(&dir.0.join("copia.axarq"), &p).unwrap_err();
    assert_eq!(
        erro.passo_gravacao(),
        Some(PassoGravacao::IniciarRecuperacao)
    );
    assert_eq!(doc.caminho(), Some(dir.0.join("copia.axarq").as_path()));
    assert_eq!(
        nomes(&dir.0),
        [
            "copia.axarq",
            "copia.axarq.trava",
            "copia.axarq.trava.viva",
            "obra.axarq"
        ]
    );
}
