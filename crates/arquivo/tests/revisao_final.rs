//! Revisão final do pacote `arquivo`: o arquivo mudou por fora (5), total de recursos (7),
//! recuperação pendente renova a trava (8), recurso corrompido (9) e limites (16, 19).

mod comum;

use std::fs;

use arquivo::*;
use comum::*;
use modelo::Projeto;

fn cfg_de(relogio: &RelogioFalso, usuario: &str, maquina: &str) -> Configuracao {
    let mut c = configuracao(relogio);
    c.identidade = identidade(usuario, maquina);
    c
}

/// `obra.axarq` com o projeto "Original", aberto pela Ana; `fora.axarq` (noutra pasta) é o
/// arquivo que "outro computador" sincronizou por cima.
struct Cenario {
    pasta: PastaTemp,
    relogio: RelogioFalso,
}

impl Cenario {
    fn nova(nome: &str) -> Self {
        Cenario {
            pasta: PastaTemp::nova(nome),
            relogio: RelogioFalso::novo(),
        }
    }
    fn caminho(&self) -> std::path::PathBuf {
        self.pasta.caminho("obra.axarq")
    }
    fn abrir_ana(&self) -> Aberto {
        criar_e_abrir(
            &self.caminho(),
            &Projeto::novo("Original"),
            configuracao(&self.relogio),
        )
    }
    /// Outro computador grava o projeto e a sincronização pasta troca o arquivo.
    fn sincronizar_de_fora(&self, nome: &str) -> Vec<u8> {
        let outra = PastaTemp::nova("fora");
        let origem = outra.caminho("obra.axarq");
        criar_arquivo(&origem, &Projeto::novo(nome), configuracao(&self.relogio));
        let bytes = fs::read(&origem).unwrap();
        fs::write(self.caminho(), &bytes).unwrap();
        bytes
    }
}

// ---------------------------------------------------------------------------------------
// Achado 5: o definitivo mudou por fora desde que foi aberto.
// ---------------------------------------------------------------------------------------

#[test]
fn salvar_recusa_se_o_arquivo_foi_trocado_por_fora_e_nao_substitui_nada() {
    let c = Cenario::nova("mudou-fora");
    let mut a = c.abrir_ana();
    let mut p = a.projeto.clone();
    // Uma primeira gravação, para já haver um `.bak` que a recusa não pode tocar.
    a.documento
        .registrar(&renomear(&mut p, "Primeira"))
        .unwrap();
    a.documento.salvar(&p).unwrap();
    let bak = c.pasta.caminho("obra.axarq.bak");
    let bak_antes = fs::read(&bak).unwrap();
    a.documento.registrar(&renomear(&mut p, "Da Ana")).unwrap();
    let do_outro = c.sincronizar_de_fora("Do outro computador");
    assert_ne!(bak_antes, do_outro);

    let erro = a.documento.salvar(&p).unwrap_err();
    match &erro {
        Erro::Gravacao {
            passo: PassoGravacao::Trocar,
            causa,
        } => assert!(
            matches!(
                &**causa,
                Erro::ArquivoMudouPorFora {
                    encontrada: Some(_),
                    ..
                }
            ),
            "{causa:?}"
        ),
        outro => panic!("{outro:?}"),
    }
    // Nada foi substituído e o temporário foi limpo; o documento segue como estava.
    assert_eq!(fs::read(c.caminho()).unwrap(), do_outro);
    assert_eq!(
        fs::read(&bak).unwrap(),
        bak_antes,
        "a conferência vem antes do `.bak`: o anterior não muda"
    );
    assert!(
        !c.pasta.listar().iter().any(|n| n.ends_with(".tmp")),
        "{:?}",
        c.pasta.listar()
    );
    assert!(a.documento.alterado());
    assert_eq!(a.documento.protecao(), &Protecao::Ativa);
    // A interface oferece "salvar como": funciona e passa a editar lá.
    a.documento
        .salvar_como(&c.pasta.caminho("minha-copia.axarq"), &p)
        .unwrap();
    let lido = Documento::abrir_somente_leitura(
        &c.pasta.caminho("minha-copia.axarq"),
        configuracao(&c.relogio),
    )
    .unwrap();
    assert_eq!(lido.projeto.meta().nome, "Da Ana");
    assert_eq!(
        fs::read(c.caminho()).unwrap(),
        do_outro,
        "o da origem continua como o outro deixou"
    );
}

#[test]
fn arquivo_ilegivel_no_lugar_do_definitivo_tambem_e_recusado() {
    let c = Cenario::nova("ilegivel");
    let mut a = c.abrir_ana();
    fs::write(c.caminho(), b"nao e um projeto").unwrap();
    let erro = a.documento.salvar(&a.projeto.clone()).unwrap_err();
    assert!(
        matches!(&erro, Erro::Gravacao { causa, .. } if matches!(**causa, Erro::ArquivoMudouPorFora { encontrada: None, .. })),
        "{erro:?}"
    );
    assert_eq!(fs::read(c.caminho()).unwrap(), b"nao e um projeto");
}

#[test]
fn gravacoes_seguidas_do_mesmo_documento_continuam_funcionando() {
    let c = Cenario::nova("seguidas");
    let mut a = c.abrir_ana();
    let mut p = a.projeto.clone();
    for nome in ["Um", "Dois", "Tres"] {
        a.documento.registrar(&renomear(&mut p, nome)).unwrap();
        let avisos = a.documento.salvar(&p).unwrap();
        assert!(avisos.is_empty(), "{avisos:?}");
    }
    let lido = Documento::abrir_somente_leitura(&c.caminho(), configuracao(&c.relogio)).unwrap();
    assert_eq!(lido.projeto.meta().nome, "Tres");
    assert_eq!(lido.documento.id_gravacao(), a.documento.id_gravacao());
}

#[test]
fn arquivo_apagado_por_fora_e_recriado_com_aviso() {
    let c = Cenario::nova("apagado");
    let mut a = c.abrir_ana();
    let mut p = a.projeto.clone();
    a.documento.registrar(&renomear(&mut p, "Da Ana")).unwrap();
    fs::remove_file(c.caminho()).unwrap();
    let avisos = a.documento.salvar(&p).unwrap();
    assert!(
        avisos
            .iter()
            .any(|v| matches!(v, Aviso::ArquivoRecriado { caminho } if *caminho == c.caminho())),
        "{avisos:?}"
    );
    let lido = Documento::abrir_somente_leitura(&c.caminho(), configuracao(&c.relogio)).unwrap();
    assert_eq!(lido.projeto.meta().nome, "Da Ana");
    // A próxima gravação já é normal.
    p = lido.projeto;
    a.documento.registrar(&renomear(&mut p, "Outra")).unwrap();
    assert!(a.documento.salvar(&p).unwrap().is_empty());
}

#[test]
fn primeira_gravacao_e_salvar_como_sobre_arquivo_existente_seguem_sem_a_conferencia() {
    let c = Cenario::nova("primeira");
    let rec = PastaTemp::nova("rec-primeira");
    let p = Projeto::novo("Novo");
    let mut doc = Documento::novo(&p, configuracao_com_pasta(&c.relogio, &rec)).unwrap();
    // Primeira gravação: nenhum arquivo, nenhum aviso.
    let avisos = doc.salvar_como(&c.caminho(), &p).unwrap();
    assert!(avisos.is_empty(), "{avisos:?}");
    // "Salvar como" por cima de outro arquivo é escolha do usuário: grava (e guarda o `.bak`).
    let outro = c.pasta.caminho("outro.axarq");
    criar_arquivo(&outro, &Projeto::novo("Outro"), configuracao(&c.relogio));
    let avisos = doc.salvar_como(&outro, &p).unwrap();
    assert!(avisos.is_empty(), "{avisos:?}");
    let lido = Documento::abrir_somente_leitura(&outro, configuracao(&c.relogio)).unwrap();
    assert_eq!(lido.projeto.meta().nome, "Novo");
}

// ---------------------------------------------------------------------------------------
// Achado 7: o total dos recursos é conferido ao adicionar.
// ---------------------------------------------------------------------------------------

/// RF: o projeto passa do limite total ao gravar com recursos que `adicionar_recurso`
/// aceitou um a um. O total (recursos presentes + o novo + a folga do JSON) é conferido ao
/// adicionar, com erro próprio.
#[test]
fn rf_recurso_que_faria_o_projeto_passar_do_total_e_recusado_ao_adicionar() {
    let pasta = PastaTemp::nova("rf");
    let relogio = RelogioFalso::novo();
    let mut cfg = configuracao(&relogio);
    cfg.limites.max_total = 64 * 1024;
    let mut a = criar_e_abrir(&pasta.caminho("obra.axarq"), &Projeto::novo("Obra"), cfg);
    let mut p = a.projeto.clone();
    let mut aceitos = 0;
    let mut recusa = None;
    for i in 0..4u8 {
        match a
            .documento
            .adicionar_recurso(vec![i; 40 * 1024], "png", "t.png")
        {
            Ok(r) => {
                aceitos += 1;
                let reg = p
                    .transacao("recurso", |tx| {
                        tx.inserir(r.clone());
                        Ok(())
                    })
                    .unwrap()
                    .1;
                a.documento.registrar(&reg).unwrap();
            }
            Err(e) => {
                recusa = Some(e);
                break;
            }
        }
    }
    assert_eq!(aceitos, 1, "o segundo de 40 KiB já não cabe em 64 KiB");
    assert!(
        matches!(&recusa, Some(Erro::RecursoPassaDoTotal { limite, novo, .. }) if *limite == 64 * 1024 && *novo == 40 * 1024),
        "{recusa:?}"
    );
    // O que foi aceito grava, e o que foi recusado não ficou na memória.
    assert_eq!(a.documento.recursos().len(), 1);
    a.documento.salvar(&p).unwrap();
}

#[test]
fn recurso_repetido_nao_conta_duas_vezes_no_total() {
    let pasta = PastaTemp::nova("rf-repetido");
    let relogio = RelogioFalso::novo();
    let mut cfg = configuracao(&relogio);
    cfg.limites.max_total = 64 * 1024;
    let mut a = criar_e_abrir(&pasta.caminho("obra.axarq"), &Projeto::novo("Obra"), cfg);
    for _ in 0..3 {
        a.documento
            .adicionar_recurso(vec![7; 40 * 1024], "png", "igual.png")
            .unwrap();
    }
    assert_eq!(a.documento.recursos().len(), 1);
}

// ---------------------------------------------------------------------------------------
// Achado 8: RecuperacaoPendente renova a trava.
// ---------------------------------------------------------------------------------------

#[test]
fn recuperacao_pendente_renova_a_trava_enquanto_o_usuario_decide() {
    let c = Cenario::nova("pendente-renova");
    let mut a = c.abrir_ana();
    let mut p = a.projeto.clone();
    a.documento
        .registrar(&renomear(&mut p, "Antes da queda"))
        .unwrap();
    queda(a);
    let mut r = pendente(Documento::abrir(&c.caminho(), configuracao(&c.relogio)).unwrap());
    // Um minuto, dez minutos... a janela de "recuperar ou descartar" fica aberta: a trava é
    // renovada, e outra sessão a vê como trava viva.
    r.renovar_trava().unwrap();
    let t = travado(Documento::abrir(&c.caminho(), cfg_de(&c.relogio, "bia", "balcao")).unwrap());
    assert_eq!(t.vida, Vida::Viva);
    assert!(!t.provavelmente_abandonada);
    // Outra sessão assume: a renovação diz que a trava se perdeu.
    let cfg_bia = cfg_de(&c.relogio, "bia", "balcao");
    let _bia = Documento::assumir_trava(&c.caminho(), &t, cfg_bia).unwrap();
    assert!(matches!(r.renovar_trava(), Err(Erro::TravaPerdida { .. })));
    // Perdida a trava, aplicar não toca no arquivo de recuperação de quem assumiu.
    let aberto = r.aplicar().unwrap();
    assert_eq!(aberto.documento.protecao(), &Protecao::TravaPerdida);
}
