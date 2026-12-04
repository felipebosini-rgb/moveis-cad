//! Reproduções da revisão da etapa 1, **invertidas**: cada teste afirma o comportamento
//! correto (e falhava antes da correção). R1 a R9 são os nomes da revisão
//! (`revisao-etapa1.md`).

mod comum;

use std::fs;
use std::io;
use std::sync::{Arc, Mutex};

use arquivo::*;
use comum::*;
use modelo::Projeto;

fn cfg_de(relogio: &RelogioFalso, usuario: &str, maquina: &str) -> Configuracao {
    let mut c = configuracao(relogio);
    c.identidade = identidade(usuario, maquina);
    c
}

fn salvo(pasta: &PastaTemp, relogio: &RelogioFalso, nome: &str) {
    criar_arquivo(
        &pasta.caminho(nome),
        &Projeto::novo("Original"),
        configuracao(relogio),
    );
}

/// R1: a Ana perde a trava para a Bia e faz "salvar como" em outro caminho (o que a
/// documentação recomenda). A recuperação da Bia, ao lado do projeto original, sobrevive.
#[test]
fn r1_salvar_como_apos_perder_a_trava_preserva_a_recuperacao_da_outra_sessao() {
    let pasta = PastaTemp::nova("r1");
    let relogio = RelogioFalso::novo();
    salvo(&pasta, &relogio, "obra.axarq");
    let caminho = pasta.caminho("obra.axarq");
    let mut a = aberto(Documento::abrir(&caminho, configuracao(&relogio)).unwrap());
    let mut pa = a.projeto.clone();
    a.documento.registrar(&renomear(&mut pa, "Da Ana")).unwrap();

    let cfg_bia = cfg_de(&relogio, "bia", "balcao");
    let t = travado(Documento::abrir(&caminho, cfg_bia.clone()).unwrap());
    let mut bia = pendente(Documento::assumir_trava(&caminho, &t, cfg_bia.clone()).unwrap())
        .aplicar()
        .unwrap();
    let mut pb = bia.projeto.clone();
    bia.documento
        .registrar(&renomear(&mut pb, "Da Bia, nao salvo"))
        .unwrap();
    let rec = pasta.caminho("obra.axarq.recuperacao");
    assert!(rec.exists());
    let da_bia = fs::read(&rec).unwrap();

    assert!(matches!(
        a.documento.renovar_trava(),
        Err(Erro::TravaPerdida { .. })
    ));
    a.documento
        .salvar_como(&pasta.caminho("copia-da-ana.axarq"), &pa)
        .unwrap();
    assert_eq!(
        fs::read(&rec).expect("a recuperação da Bia continua"),
        da_bia
    );
}

/// R2: a Ana perde a trava e fecha (`fechar` e `fechar_descartando`): a recuperação da Bia
/// não é apagada nem movida.
#[test]
fn r2_fechar_apos_perder_a_trava_preserva_a_recuperacao_da_outra_sessao() {
    for descartando in [false, true] {
        let pasta = PastaTemp::nova("r2");
        let relogio = RelogioFalso::novo();
        salvo(&pasta, &relogio, "obra.axarq");
        let caminho = pasta.caminho("obra.axarq");
        let mut a = aberto(Documento::abrir(&caminho, configuracao(&relogio)).unwrap());
        let mut pa = a.projeto.clone();
        a.documento.registrar(&renomear(&mut pa, "Da Ana")).unwrap();
        a.documento.salvar(&pa).unwrap();
        assert!(!a.documento.alterado());

        let cfg_bia = cfg_de(&relogio, "bia", "balcao");
        let t = travado(Documento::abrir(&caminho, cfg_bia.clone()).unwrap());
        let mut bia = aberto(Documento::assumir_trava(&caminho, &t, cfg_bia).unwrap());
        let mut pb = bia.projeto.clone();
        bia.documento
            .registrar(&renomear(&mut pb, "Da Bia, nao salvo"))
            .unwrap();
        let rec = pasta.caminho("obra.axarq.recuperacao");
        let da_bia = fs::read(&rec).unwrap();

        if descartando {
            a.documento.fechar_descartando().unwrap();
        } else {
            a.documento.fechar().unwrap();
        }
        assert_eq!(
            fs::read(&rec).expect("a recuperação da Bia continua"),
            da_bia,
            "descartando={descartando}"
        );
        assert!(
            !pasta.listar().iter().any(|n| n.contains(".descartada-")),
            "{:?}",
            pasta.listar()
        );
    }
}

/// R3: com pasta de recuperação configurada, dois projetos de mesmo nome em pastas
/// diferentes não dividem o arquivo de recuperação.
#[test]
fn r3_pasta_de_recuperacao_nao_mistura_projetos_com_mesmo_nome() {
    let p1 = PastaTemp::nova("r3-cliente1");
    let p2 = PastaTemp::nova("r3-cliente2");
    let rec_dir = PastaTemp::nova("r3-rec");
    let relogio = RelogioFalso::novo();
    let mut cfg = configuracao(&relogio);
    cfg.pasta_recuperacao = Some(rec_dir.0.clone());
    for p in [&p1, &p2] {
        criar_arquivo(
            &p.caminho("cozinha.axarq"),
            &Projeto::novo("Original"),
            cfg.clone(),
        );
    }
    let mut a = aberto(Documento::abrir(&p1.caminho("cozinha.axarq"), cfg.clone()).unwrap());
    let mut pa = a.projeto.clone();
    a.documento
        .registrar(&renomear(&mut pa, "Trabalho do cliente 1"))
        .unwrap();
    let mut b = aberto(Documento::abrir(&p2.caminho("cozinha.axarq"), cfg.clone()).unwrap());
    assert_eq!(
        b.recuperacao,
        SituacaoRecuperacao::Nenhuma,
        "o projeto 2 não vê a recuperação do 1"
    );
    let mut pb = b.projeto.clone();
    b.documento
        .registrar(&renomear(&mut pb, "cliente 2"))
        .unwrap();
    a.documento
        .registrar(&renomear(&mut pa, "mais do cliente 1"))
        .unwrap();
    assert_eq!(rec_dir.listar().len(), 2, "{:?}", rec_dir.listar());
}

/// R4: a recuperação de um projeto sem arquivo, em uso por outra janela, não aparece como
/// disponível nem pode ser aberta por outra instância.
#[test]
fn r4_recuperacao_sem_arquivo_em_uso_nao_pode_ser_tomada_por_outra_instancia() {
    let pasta = PastaTemp::nova("r4");
    let relogio = RelogioFalso::novo();
    let cfg = configuracao_com_pasta(&relogio, &pasta);
    let mut p = Projeto::novo("Sem nome");
    let mut doc = Documento::novo(&p, cfg.clone()).unwrap();
    doc.registrar(&renomear(&mut p, "Cozinha")).unwrap();
    let lista = listar_recuperacoes_sem_arquivo(&pasta.0).unwrap();
    assert!(
        lista.disponiveis.is_empty(),
        "a recuperação viva não é oferecida: {lista:?}"
    );
    assert_eq!(lista.em_uso.len(), 1);
    assert!(matches!(
        Documento::abrir_recuperacao_sem_arquivo(&lista.em_uso[0], cfg),
        Err(Erro::RecuperacaoEmUso { .. })
    ));
}

/// R5: linha estragada no meio; aplicar guarda o original (com as linhas seguintes) de lado.
#[test]
fn r5_aplicar_com_linha_estragada_guarda_o_original() {
    let pasta = PastaTemp::nova("r5");
    let relogio = RelogioFalso::novo();
    salvo(&pasta, &relogio, "obra.axarq");
    let caminho = pasta.caminho("obra.axarq");
    let mut a = aberto(Documento::abrir(&caminho, configuracao(&relogio)).unwrap());
    let mut p = a.projeto.clone();
    for i in 1..=4 {
        a.documento
            .registrar(&renomear(&mut p, &format!("n{i}")))
            .unwrap();
    }
    queda(a);
    let rec = pasta.caminho("obra.axarq.recuperacao");
    let mut bytes = fs::read(&rec).unwrap();
    let pos = bytes.windows(4).position(|w| w == b"\"n2\"").unwrap();
    bytes[pos + 2] = b'X';
    fs::write(&rec, &bytes).unwrap();
    let b = pendente(Documento::abrir(&caminho, configuracao(&relogio)).unwrap());
    assert_eq!(b.passos(), 1);
    b.aplicar().unwrap();
    let guarda = pasta.listar().iter().any(|n| {
        fs::read(pasta.caminho(n))
            .map(|c| c == bytes)
            .unwrap_or(false)
    });
    assert!(guarda, "o original ficou guardado: {:?}", pasta.listar());
}

/// Contêiner que chama um gancho no meio da escrita (depois do passo 1 da gravação).
#[derive(Default)]
struct ConteinerComGancho {
    gancho: Mutex<Option<Box<dyn FnOnce() + Send>>>,
}
impl std::fmt::Debug for ConteinerComGancho {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("gancho")
    }
}
impl Conteiner for ConteinerComGancho {
    fn escrever(&self, entradas: &[Entrada], destino: &mut dyn Destino) -> io::Result<()> {
        if let Some(g) = self.gancho.lock().unwrap().take() {
            g();
        }
        ConteinerDeTeste.escrever(entradas, destino)
    }
    fn ler(&self, origem: &mut dyn Origem, limites: &Limites) -> Result<Vec<Entrada>, ErroPacote> {
        ConteinerDeTeste.ler(origem, limites)
    }
}

/// R6: a trava é assumida entre a conferência (passo 1) e a troca (passo 5): a gravação da
/// Ana é recusada e o projeto da Bia não é substituído. A trava é conferida de novo antes de
/// copiar o `.bak` (passo 4): a recusa vem aí, sem criar `.bak` por cima do da Bia.
#[test]
fn r6_trava_assumida_durante_a_gravacao_impede_a_troca() {
    let pasta = PastaTemp::nova("r6");
    let relogio = RelogioFalso::novo();
    salvo(&pasta, &relogio, "obra.axarq");
    let caminho = pasta.caminho("obra.axarq");
    let conteiner = Arc::new(ConteinerComGancho::default());
    let mut cfg_ana = configuracao(&relogio);
    cfg_ana.conteiner = conteiner.clone();
    let mut a = aberto(Documento::abrir(&caminho, cfg_ana).unwrap());
    let mut pa = a.projeto.clone();
    a.documento.registrar(&renomear(&mut pa, "Da Ana")).unwrap();

    let cfg_bia = cfg_de(&relogio, "bia", "balcao");
    let bia_slot: Arc<Mutex<Option<Abertura>>> = Arc::default();
    {
        let slot = bia_slot.clone();
        let caminho = caminho.clone();
        *conteiner.gancho.lock().unwrap() = Some(Box::new(move || {
            let t = travado(Documento::abrir(&caminho, cfg_bia.clone()).unwrap());
            let b = Documento::assumir_trava(&caminho, &t, cfg_bia).unwrap();
            *slot.lock().unwrap() = Some(b);
        }));
    }
    let antes = fs::read(&caminho).unwrap();
    let r = a.documento.salvar(&pa);
    assert!(
        matches!(
            &r,
            Err(Erro::Gravacao {
                passo: PassoGravacao::CopiarBak,
                causa
            }) if matches!(**causa, Erro::TravaPerdida { .. })
        ),
        "a gravação da Ana é recusada: {r:?}"
    );
    assert_eq!(fs::read(&caminho).unwrap(), antes, "o definitivo não mudou");
    assert!(!pasta.caminho("obra.axarq.bak").exists());
    assert!(!pasta.listar().iter().any(|n| n.ends_with(".tmp")));
    assert!(bia_slot.lock().unwrap().is_some(), "a Bia assumiu");
    assert_eq!(a.documento.protecao(), &Protecao::TravaPerdida);
}

/// R7: "salvar como" sobre um caminho cuja recuperação ao lado é de outro projeto guarda a
/// recuperação alheia de lado em vez de sobrescrever.
#[test]
fn r7_salvar_como_guarda_a_recuperacao_alheia_do_destino() {
    let pasta = PastaTemp::nova("r7");
    let relogio = RelogioFalso::novo();
    salvo(&pasta, &relogio, "obra.axarq");
    let caminho = pasta.caminho("obra.axarq");
    let mut a = aberto(Documento::abrir(&caminho, configuracao(&relogio)).unwrap());
    let mut pa = a.projeto.clone();
    a.documento
        .registrar(&renomear(&mut pa, "trabalho que caiu"))
        .unwrap();
    queda(a);
    let antes = fs::read(pasta.caminho("obra.axarq.recuperacao")).unwrap();

    let outro = Projeto::novo("Outro");
    let mut d = criar_e_abrir(
        &pasta.caminho("outro.axarq"),
        &outro,
        configuracao(&relogio),
    );
    d.documento.salvar_como(&caminho, &outro).unwrap();
    // A recuperação alheia ficou de lado, com o conteúdo intacto, no nome `.alheia-<data>`.
    let de_lado: Vec<String> = pasta
        .listar()
        .into_iter()
        .filter(|n| n.starts_with("obra.axarq.recuperacao.alheia-"))
        .collect();
    assert_eq!(de_lado.len(), 1, "{:?}", pasta.listar());
    assert_eq!(fs::read(pasta.caminho(&de_lado[0])).unwrap(), antes);
    // E o documento que passou a viver em `obra.axarq` tem a recuperação nova ao lado (não é a
    // alheia: o conteúdo mudou) e a proteção está ativa.
    let nova = pasta.caminho("obra.axarq.recuperacao");
    assert!(nova.exists(), "{:?}", pasta.listar());
    assert_ne!(fs::read(&nova).unwrap(), antes, "a recuperação é nova");
    assert_eq!(d.documento.protecao(), &Protecao::Ativa);
}

/// R8: relógio errado (ano >= 10000) não pode gravar data que ninguém consegue ler.
#[test]
fn r8_data_fora_de_0000_a_9999_e_erro_tipado() {
    let d = DataHora::de_segundos(253_402_300_800); // 10000-01-01
    assert!(serde_json::to_string(&d).is_err());
    assert!(matches!(
        d.para_iso(),
        Err(ErroData::ForaDoIntervalo { .. })
    ));
}

fn envelhecer(caminho: &std::path::Path, dias: u64) {
    let ontem = std::time::SystemTime::now() - std::time::Duration::from_secs(dias * 86_400);
    fs::File::options()
        .write(true)
        .open(caminho)
        .unwrap()
        .set_modified(ontem)
        .unwrap();
}

/// R9: temporário largado por queda é limpo na abertura seguinte (quando velho).
#[test]
fn r9_temporario_de_queda_e_limpo() {
    let pasta = PastaTemp::nova("r9");
    let relogio = RelogioFalso::novo();
    // O relógio do teste é o do sistema para a data de modificação dos arquivos.
    let mut cfg = configuracao(&relogio);
    cfg.relogio = Arc::new(RelogioSistema);
    salvo(&pasta, &relogio, "obra.axarq");
    let hex_a = "0123456789abcdef0123456789abcdef";
    let hex_b = "fedcba9876543210fedcba9876543210";
    // Os três lugares onde a biblioteca cria temporários ao lado do projeto.
    let velhos = [
        pasta.caminho(&format!(".obra.axarq.{hex_a}.tmp")),
        pasta.caminho(&format!("obra.axarq.bak.{hex_a}.tmp")),
        pasta.caminho(&format!("obra.axarq.recuperacao.{hex_a}.tmp")),
    ];
    // O que não é nosso, ou é recente, fica.
    let fica = [
        pasta.caminho(&format!(".obra.axarq.{hex_b}.tmp")), // recente: outra gravação em curso
        pasta.caminho(&format!(".outra.axarq.{hex_a}.tmp")), // de outro projeto
        pasta.caminho(".obra.axarq.nao-e-hex.tmp"),
        pasta.caminho("obra.axarq.tmp"),
    ];
    for v in &velhos {
        fs::write(v, b"x").unwrap();
        envelhecer(v, 2);
    }
    for f in &fica {
        fs::write(f, b"x").unwrap();
    }
    envelhecer(&fica[1], 2);
    envelhecer(&fica[2], 2);
    envelhecer(&fica[3], 2);
    let a = aberto(Documento::abrir(&pasta.caminho("obra.axarq"), cfg).unwrap());
    a.documento.fechar().unwrap();
    for v in &velhos {
        assert!(!v.exists(), "{v:?}: {:?}", pasta.listar());
    }
    for f in &fica {
        assert!(f.exists(), "{f:?}");
    }
}

/// O mesmo na pasta de recuperação configurada (o temporário do arquivo de recuperação mora
/// lá).
#[test]
fn r9_temporario_na_pasta_de_recuperacao_configurada_e_limpo() {
    let pasta = PastaTemp::nova("r9-rec");
    let rec = PastaTemp::nova("r9-rec-pasta");
    let relogio = RelogioFalso::novo();
    let mut cfg = configuracao(&relogio);
    cfg.relogio = Arc::new(RelogioSistema);
    cfg.pasta_recuperacao = Some(rec.0.clone());
    let caminho = pasta.caminho("obra.axarq");
    criar_arquivo(&caminho, &Projeto::novo("Original"), cfg.clone());
    let diario = caminho_da_recuperacao(&caminho, Some(&rec.0));
    let nome = diario.file_name().unwrap().to_string_lossy().into_owned();
    let velho = rec.caminho(&format!("{nome}.0123456789abcdef0123456789abcdef.tmp"));
    fs::write(&velho, b"x").unwrap();
    envelhecer(&velho, 2);
    let a = aberto(Documento::abrir(&caminho, cfg).unwrap());
    a.documento.fechar().unwrap();
    assert!(!velho.exists(), "{:?}", rec.listar());
}
