//! A sessão de exportação com um projeto de verdade (o exemplo dos testes de ouro).

mod comum;

use std::fs;
use std::path::PathBuf;

use fabricacao::sessao_de_exportacao::{ErroDaSessao, Motivo, SessaoDeExportacao};
use fabricacao::{Nivel, Perfil, Saidas, perfis_de_fabrica};

const DATA: &str = "2026-12-05";

fn perfil(i: usize) -> Perfil {
    perfis_de_fabrica().remove(i)
}

fn pasta_de_teste(nome: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("axiordos-sessao-it-{}-{nome}", std::process::id()));
    let _ = fs::remove_dir_all(&p);
    p
}

#[test]
fn perfil_limpo_exporta_sem_ciencia() {
    let e = comum::exemplo();
    let mut s = SessaoDeExportacao::nova(perfil(0));
    assert_eq!(s.pode_exportar(&e.projeto), Err(Motivo::NaoVerificado));
    s.verificar(&e.projeto);
    let lib = s.pode_exportar(&e.projeto).expect("libera");
    assert!(!lib.parcial && lib.mensagem.is_none());
    assert!(lib.saidas.lista && lib.saidas.orcamento && !lib.saidas.dxf);
    let raiz = pasta_de_teste("limpo");
    let a = s.exportar(&e.projeto, &raiz, DATA).expect("a");
    let b = s.exportar(&e.projeto, &raiz, DATA).expect("b");
    assert_ne!(a.pasta, b.pasta, "nunca sobrescreve");
    assert!(a.pasta.join("lista.csv").exists() && a.pasta.join("resumo.txt").exists());
    assert!(!a.parcial && a.falhas.is_empty());
    assert!(a.arquivos >= 3);
    let nome = a.pasta.file_name().and_then(|n| n.to_str()).expect("nome");
    assert!(nome.ends_with("-2026-12-05"), "{nome}");
    let _ = fs::remove_dir_all(&raiz);
}

#[test]
fn aviso_pede_ciencia_e_a_ciencia_vai_para_o_resumo() {
    let e = comum::exemplo();
    let mut p = perfil(0);
    p.identificacao.sistema_codigo_externo = Some("fornecedor x".to_owned());
    let mut s = SessaoDeExportacao::nova(p);
    s.verificar(&e.projeto);
    let linhas = s.linhas_para_tela();
    let aviso = linhas
        .iter()
        .find(|l| l.codigo == "FB007")
        .expect("FB007 na tela");
    assert!(aviso.pede_ciencia && !aviso.aceito && aviso.nivel == Nivel::Aviso);
    let Err(Motivo::AvisosPendentes(n)) = s.pode_exportar(&e.projeto) else {
        panic!("devia esperar ciência: {:?}", s.pode_exportar(&e.projeto));
    };
    assert_eq!(n, s.avisos_pendentes());
    let raiz = pasta_de_teste("aviso");
    assert!(matches!(
        s.exportar(&e.projeto, &raiz, DATA),
        Err(ErroDaSessao::NaoPode(Motivo::AvisosPendentes(_)))
    ));
    assert!(!raiz.exists(), "nada gravado sem ciência");

    assert!(s.aceitar_chave(&aviso.chave));
    s.aceitar_todos();
    assert_eq!(s.avisos_pendentes(), 0);
    assert!(
        s.linhas_para_tela()
            .iter()
            .filter(|l| l.pede_ciencia)
            .all(|l| l.aceito)
    );
    let r = s.exportar(&e.projeto, &raiz, DATA).expect("exporta");
    let resumo = fs::read_to_string(r.pasta.join("resumo.txt")).expect("resumo");
    assert!(
        resumo.contains("Avisos aceitos: ") && resumo.contains("FB007"),
        "{resumo}"
    );
    s.desfazer_aceite(&aviso.chave);
    assert!(s.avisos_pendentes() >= 1);
    let _ = fs::remove_dir_all(&raiz);
}

#[test]
fn erro_de_usinagem_deixa_sair_so_o_resto_e_diz_isso() {
    let e = comum::exemplo();
    // Tudo ligado, mas nenhuma broca serve para os furos (FB004): bloqueia só o DXF e a furação
    // marcada na etiqueta.
    let mut p = perfil(2);
    p.usinagem.brocas = vec![modelo::Medida::de_mm(3.0).expect("mm")];
    let mut s = SessaoDeExportacao::nova(p);
    s.verificar(&e.projeto);
    s.aceitar_todos();
    assert!(
        s.verificacoes()
            .iter()
            .any(|v| v.nivel == Nivel::Erro && v.bloqueia != Saidas::TODAS),
        "{:?}",
        s.verificacoes()
    );
    let lib = s.pode_exportar(&e.projeto).expect("sai parcial");
    assert!(lib.parcial);
    assert!(lib.saidas.lista && lib.saidas.plano && !lib.saidas.dxf);
    let m = lib.mensagem.expect("mensagem");
    assert!(
        m.starts_with("Exportação parcial") && m.contains("DXF"),
        "{m}"
    );

    let raiz = pasta_de_teste("parcial");
    let r = s.exportar(&e.projeto, &raiz, DATA).expect("exporta");
    assert!(r.parcial && !r.geradas.dxf && r.geradas.lista);
    assert!(r.pasta.join("lista.csv").exists() && r.pasta.join("plano.pdf").exists());
    assert!(!r.pasta.join("dxf").exists());
    let _ = fs::remove_dir_all(&raiz);
}

/// Perfil com sistema de código externo: o exemplo gera avisos FB007 (material sem código).
fn perfil_com_avisos() -> Perfil {
    let mut p = perfil(0);
    p.identificacao.sistema_codigo_externo = Some("fornecedor x".to_owned());
    p
}

#[test]
fn verificar_de_novo_esquece_ciencia_de_aviso_que_sumiu() {
    let mut e = comum::exemplo();
    let mut s = SessaoDeExportacao::nova(perfil_com_avisos());
    s.verificar(&e.projeto);
    s.aceitar_todos();
    let antes = s.avisos_aceitos().len();
    assert!(antes > 0);
    // Mesmo perfil; o projeto ganha o código do MDF: o aviso desse material some.
    let mdf = e.mdf18;
    e.projeto
        .transacao("codigo", |tx| {
            tx.alterar(mdf, |m: &mut modelo::Material| {
                m.codigos_externos
                    .insert("fornecedor x".into(), "X1".into());
            })?;
            Ok(())
        })
        .expect("transação");
    s.verificar(&e.projeto);
    let depois = s.avisos_aceitos().len();
    assert!(depois < antes, "{depois} < {antes}");
    // Só ficaram as ciências de avisos que ainda existem.
    let chaves: Vec<String> = s.linhas_para_tela().into_iter().map(|l| l.chave).collect();
    assert!(s.avisos_aceitos().iter().all(|k| chaves.contains(k)));
}

#[test]
fn conferir_um_projeto_e_exportar_outro_e_recusado() {
    let a = comum::exemplo();
    let b = comum::exemplo();
    assert_ne!(a.projeto, b.projeto);
    let mut s = SessaoDeExportacao::nova(perfil_com_avisos());
    s.verificar(&a.projeto);
    s.aceitar_todos();
    assert!(s.pode_exportar(&a.projeto).is_ok());
    assert_eq!(s.pode_exportar(&b.projeto), Err(Motivo::ProjetoMudou));
    let raiz = pasta_de_teste("outro-projeto");
    let r = s.exportar(&b.projeto, &raiz, DATA);
    assert!(
        matches!(r, Err(ErroDaSessao::NaoPode(Motivo::ProjetoMudou))),
        "{r:?}"
    );
    assert!(!raiz.exists());
}

#[test]
fn projeto_alterado_depois_de_conferir_e_recusado() {
    let mut e = comum::exemplo();
    let mut s = SessaoDeExportacao::nova(perfil(0));
    s.verificar(&e.projeto);
    assert!(s.pode_exportar(&e.projeto).is_ok());
    let mdf = e.mdf18;
    e.projeto
        .transacao("renomear", |tx| {
            tx.alterar(mdf, |m: &mut modelo::Material| m.nome.push_str(" 2"))?;
            Ok(())
        })
        .expect("transação");
    assert_eq!(s.pode_exportar(&e.projeto), Err(Motivo::ProjetoMudou));
    let raiz = pasta_de_teste("alterado");
    assert!(s.exportar(&e.projeto, &raiz, DATA).is_err());
    assert!(!raiz.exists());
    // Conferindo de novo, volta a valer.
    s.verificar(&e.projeto);
    assert!(s.pode_exportar(&e.projeto).is_ok());
}
