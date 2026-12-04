//! Trava de edição: duas sessões, abandono, assumir, mesma máquina com processo morto, só
//! leitura, disputa entre sessões.

mod comum;

use std::fs;
use std::sync::{Arc, Barrier};
use std::time::Duration;

use arquivo::*;
use comum::*;
use modelo::{Projeto, Uuid};

/// `obra.axarq` gravado e fechado, com o projeto "Original".
fn preparar(nome: &str) -> (PastaTemp, RelogioFalso) {
    let pasta = PastaTemp::nova(nome);
    let relogio = RelogioFalso::novo();
    criar_arquivo(
        &pasta.caminho("obra.axarq"),
        &Projeto::novo("Original"),
        configuracao(&relogio),
    );
    (pasta, relogio)
}

fn cfg_de(relogio: &RelogioFalso, usuario: &str, maquina: &str) -> Configuracao {
    let mut c = configuracao(relogio);
    c.identidade = identidade(usuario, maquina);
    c
}

#[test]
fn trava_tem_os_dados_da_sessao_em_json_legivel() {
    let (pasta, relogio) = preparar("dados");
    let a = aberto(Documento::abrir(&pasta.caminho("obra.axarq"), configuracao(&relogio)).unwrap());
    let texto = fs::read_to_string(pasta.caminho("obra.axarq.trava")).unwrap();
    let d: DadosTrava = serde_json::from_str(&texto).unwrap();
    assert!(texto.contains("\n  \"usuario\": \"ana\""), "{texto}");
    assert_eq!(d.usuario, "ana");
    assert_eq!(d.maquina, "oficina");
    assert_eq!(d.pid, 4242);
    assert_eq!(d.aberto_em, relogio.agora_data());
    assert!(
        !texto.contains("sinal_de_vida"),
        "a idade do sinal é a data de modificação do arquivo, não um campo do JSON: {texto}"
    );
    assert_eq!(a.documento.trava(), Some(&d));
    // Cada sessão tem o seu arquivo de vida, cujo nome sai do `id_sessao` da trava.
    assert!(
        caminho_da_vida(&pasta.caminho("obra.axarq"), d.id_sessao).exists(),
        "{:?}",
        pasta.listar()
    );
    assert_eq!(
        caminho_da_trava(&pasta.caminho("obra.axarq")),
        pasta.caminho("obra.axarq.trava")
    );
}

#[test]
fn duas_sessoes_no_mesmo_arquivo() {
    let (pasta, relogio) = preparar("duas");
    let caminho = pasta.caminho("obra.axarq");
    let a = aberto(Documento::abrir(&caminho, configuracao(&relogio)).unwrap());
    let dados_a = a.documento.trava().unwrap().clone();

    // Outra máquina.
    let t = travado(Documento::abrir(&caminho, cfg_de(&relogio, "bia", "balcao")).unwrap());
    assert_eq!(t.dados.as_ref(), Some(&dados_a));
    assert!(!t.provavelmente_abandonada);
    assert_eq!(t.caminho, pasta.caminho("obra.axarq.trava"));

    // Mesma máquina, com a sessão viva (o bloqueio do sistema está seguro): não assume.
    let t = travado(Documento::abrir(&caminho, configuracao(&relogio)).unwrap());
    assert_eq!(t.dados.as_ref(), Some(&dados_a));

    // A trava continua a mesma.
    let texto = fs::read_to_string(pasta.caminho("obra.axarq.trava")).unwrap();
    assert_eq!(serde_json::from_str::<DadosTrava>(&texto).unwrap(), dados_a);
    a.documento.fechar().unwrap();
    assert_eq!(pasta.listar(), ["obra.axarq"]);
}

#[test]
fn abandonada_pela_idade_do_sinal_de_vida_medida_no_arquivo_e_renovar() {
    let (pasta, relogio) = preparar("abandonada");
    let caminho = pasta.caminho("obra.axarq");
    let trava = pasta.caminho("obra.axarq.trava");
    let mut a = aberto(Documento::abrir(&caminho, configuracao(&relogio)).unwrap());

    let t = travado(Documento::abrir(&caminho, cfg_de(&relogio, "bia", "balcao")).unwrap());
    assert!(!t.provavelmente_abandonada);
    let idade = t.idade_do_sinal.expect("medida");
    assert!(!idade.aproximada, "a sonda funciona: relógio do servidor");
    assert!(idade.duracao < Duration::from_secs(60));

    envelhecer(&trava, 4 * 60);
    let t = travado(Documento::abrir(&caminho, cfg_de(&relogio, "bia", "balcao")).unwrap());
    assert!(!t.provavelmente_abandonada, "4 min: dentro do limite");
    // (a data de um arquivo novo vem do relógio grosso do núcleo: alguns ms de folga)
    assert!(t.idade_do_sinal.unwrap().duracao >= Duration::from_secs(4 * 60 - 1));

    envelhecer(&trava, 6 * 60);
    let t = travado(Documento::abrir(&caminho, cfg_de(&relogio, "bia", "balcao")).unwrap());
    assert!(t.provavelmente_abandonada);
    // O relógio local (falso) não entra na conta: andar com ele não muda nada.
    relogio.avancar(Duration::from_secs(3600));
    let t2 = travado(Documento::abrir(&caminho, cfg_de(&relogio, "bia", "balcao")).unwrap());
    let (i1, i2) = (
        t.idade_do_sinal.unwrap().duracao.as_secs(),
        t2.idade_do_sinal.unwrap().duracao.as_secs(),
    );
    assert!(i1.abs_diff(i2) <= 5, "{i1} s e {i2} s");

    let antes = fs::read(&trava).unwrap();
    a.documento.renovar_trava().unwrap();
    let t = travado(Documento::abrir(&caminho, cfg_de(&relogio, "bia", "balcao")).unwrap());
    assert!(
        !t.provavelmente_abandonada,
        "renovar atualiza o sinal de vida"
    );
    assert!(t.idade_do_sinal.unwrap().duracao < Duration::from_secs(60));
    assert_eq!(
        fs::read(&trava).unwrap(),
        antes,
        "a renovação só atualiza a data de modificação: o conteúdo não muda"
    );
    assert_eq!(
        pasta.listar(),
        [
            "obra.axarq",
            "obra.axarq.trava",
            "obra.axarq.trava.viva.<id>"
        ],
        "a renovação não deixa temporário"
    );

    // Limite configurável.
    let mut cfg = cfg_de(&relogio, "bia", "balcao");
    cfg.limite_abandono = Duration::from_secs(10);
    envelhecer(&trava, 20);
    assert!(travado(Documento::abrir(&caminho, cfg).unwrap()).provavelmente_abandonada);
}

#[test]
fn trava_e_o_arquivo_de_vida_dizem_se_o_dono_vive() {
    let (pasta, relogio) = preparar("vida");
    let caminho = pasta.caminho("obra.axarq");
    let mut a = aberto(Documento::abrir(&caminho, configuracao(&relogio)).unwrap());
    assert_eq!(
        pasta.listar(),
        [
            "obra.axarq",
            "obra.axarq.trava",
            "obra.axarq.trava.viva.<id>"
        ]
    );
    let t = travado(Documento::abrir(&caminho, cfg_de(&relogio, "bia", "balcao")).unwrap());
    assert_eq!(t.vida, Vida::Viva);
    // A renovação não solta o bloqueio de vida (nem por um instante que outro aproveite).
    a.documento.renovar_trava().unwrap();
    let t = travado(Documento::abrir(&caminho, configuracao(&relogio)).unwrap());
    assert_eq!(t.vida, Vida::Viva);
    a.documento.fechar().unwrap();
    assert_eq!(pasta.listar(), ["obra.axarq"], "fechar apaga os dois");
}

#[test]
fn processo_morto_com_vida_livre_de_outra_maquina_e_morta_mas_nao_se_assume_sozinho() {
    let (pasta, relogio) = preparar("morta-outra");
    deixar_trava_largada(&pasta, &trava_largada("balcao"));
    let t =
        travado(Documento::abrir(&pasta.caminho("obra.axarq"), configuracao(&relogio)).unwrap());
    assert_eq!(t.vida, Vida::Morta);
}

#[test]
fn sem_arquivo_de_vida_nao_ha_prova_e_nunca_se_assume_sozinho() {
    let (pasta, relogio) = preparar("desconhecida");
    // Mesma máquina, dados legíveis, mas ninguém prova que o dono morreu (não há
    // `.trava.viva.<id>`: pode ser um dono que não conseguiu bloquear).
    let largada = trava_largada("OFICINA");
    fs::write(
        pasta.caminho("obra.axarq.trava"),
        serde_json::to_vec_pretty(&largada).unwrap(),
    )
    .unwrap();
    let t =
        travado(Documento::abrir(&pasta.caminho("obra.axarq"), configuracao(&relogio)).unwrap());
    assert_eq!(t.vida, Vida::Desconhecida);
    assert_eq!(t.dados, Some(largada));
    // Nada foi criado nem apagado na consulta.
    assert_eq!(pasta.listar(), ["obra.axarq", "obra.axarq.trava"]);
}

#[test]
fn trava_apagada_por_fora_vira_trava_perdida_e_nao_erro_de_disco() {
    let (pasta, relogio) = preparar("sumiu");
    let mut a =
        aberto(Documento::abrir(&pasta.caminho("obra.axarq"), configuracao(&relogio)).unwrap());
    // Um servidor de arquivos (ou um administrador) apaga a trava: como o arquivo nunca
    // fica aberto, a remoção funciona em qualquer sistema e a sessão recebe `TravaPerdida`.
    fs::remove_file(pasta.caminho("obra.axarq.trava")).unwrap();
    assert!(matches!(
        a.documento.renovar_trava(),
        Err(Erro::TravaPerdida { dono: None })
    ));
}

#[test]
fn disputa_por_trava_morta_da_mesma_maquina_tem_exatamente_um_vencedor() {
    for rodada in 0..15 {
        let (pasta, relogio) = preparar("disputa");
        let caminho = pasta.caminho("obra.axarq");
        deixar_trava_largada(&pasta, &trava_largada("oficina"));
        let barreira = Arc::new(Barrier::new(2));
        let mut fios = Vec::new();
        for _ in 0..2 {
            let barreira = barreira.clone();
            let caminho = caminho.clone();
            let cfg = configuracao(&relogio);
            fios.push(std::thread::spawn(move || {
                barreira.wait();
                Documento::abrir(&caminho, cfg)
            }));
        }
        let resultados: Vec<Abertura> = fios
            .into_iter()
            .map(|f| f.join().unwrap().unwrap())
            .collect();
        let abertos = resultados
            .iter()
            .filter(|r| matches!(r, Abertura::Aberto(_)))
            .count();
        assert_eq!(abertos, 1, "rodada {rodada}: {resultados:?}");
        // A trava no disco é do vencedor.
        let vencedor = resultados
            .iter()
            .find_map(|r| match r {
                Abertura::Aberto(a) => a.documento.trava().cloned(),
                _ => None,
            })
            .unwrap();
        let texto = fs::read_to_string(pasta.caminho("obra.axarq.trava")).unwrap();
        assert_eq!(
            serde_json::from_str::<DadosTrava>(&texto)
                .unwrap()
                .id_sessao,
            vencedor.id_sessao
        );
        assert!(
            !pasta.listar().iter().any(|n| n.ends_with(".antiga")),
            "{:?}",
            pasta.listar()
        );
    }
}

#[test]
fn disputa_por_assumir_explicitamente_tem_exatamente_um_vencedor() {
    for rodada in 0..15 {
        let (pasta, relogio) = preparar("disputa-explicita");
        let caminho = pasta.caminho("obra.axarq");
        let mut ana = aberto(Documento::abrir(&caminho, configuracao(&relogio)).unwrap());
        let mostrada =
            travado(Documento::abrir(&caminho, cfg_de(&relogio, "bia", "balcao")).unwrap());
        let barreira = Arc::new(Barrier::new(2));
        let mut fios = Vec::new();
        for usuario in ["bia", "caio"] {
            let barreira = barreira.clone();
            let caminho = caminho.clone();
            let mostrada = mostrada.clone();
            let cfg = cfg_de(&relogio, usuario, "balcao");
            fios.push(std::thread::spawn(move || {
                barreira.wait();
                Documento::assumir_trava(&caminho, &mostrada, cfg)
            }));
        }
        let resultados: Vec<Result<Abertura, Erro>> =
            fios.into_iter().map(|f| f.join().unwrap()).collect();
        let abertos = resultados
            .iter()
            .filter(|r| matches!(r, Ok(Abertura::Aberto(_))))
            .count();
        assert_eq!(abertos, 1, "rodada {rodada}: {resultados:?}");
        for r in &resultados {
            assert!(
                matches!(
                    r,
                    Ok(Abertura::Aberto(_)) | Ok(Abertura::Travado(_)) | Err(Erro::TravaMudou)
                ),
                "{r:?}"
            );
        }
        assert!(matches!(
            ana.documento.renovar_trava(),
            Err(Erro::TravaPerdida { .. })
        ));
        assert!(
            !pasta.listar().iter().any(|n| n.ends_with(".antiga")),
            "{:?}",
            pasta.listar()
        );
    }
}

#[test]
fn assumida_por_outro_antes_de_salvar() {
    let (pasta, relogio) = preparar("assumida");
    let caminho = pasta.caminho("obra.axarq");
    let mut a = aberto(Documento::abrir(&caminho, configuracao(&relogio)).unwrap());
    let mut p = a.projeto.clone();
    a.documento.registrar(&renomear(&mut p, "Da Ana")).unwrap();

    let cfg_bia = cfg_de(&relogio, "bia", "balcao");
    let t = travado(Documento::abrir(&caminho, cfg_bia.clone()).unwrap());
    let b = pendente(Documento::assumir_trava(&caminho, &t, cfg_bia).unwrap());
    let dados_b = b.documento().trava().unwrap().clone();
    assert_eq!(dados_b.usuario, "bia");

    // A Ana tenta salvar: recusado no passo 1, com os dados de quem assumiu.
    let erro = a.documento.salvar(&p).unwrap_err();
    match &erro {
        Erro::Gravacao {
            passo: PassoGravacao::ConferirTrava,
            causa,
        } => assert!(
            matches!(&**causa, Erro::TravaPerdida { dono: Some(d) } if *d == dados_b),
            "{causa:?}"
        ),
        outro => panic!("{outro:?}"),
    }
    assert!(matches!(
        a.documento.renovar_trava(),
        Err(Erro::TravaPerdida { .. })
    ));
    assert!(matches!(
        a.documento.registrar(&renomear(&mut p, "Mais da Ana")),
        Err(Erro::RecuperacaoInterrompida)
    ));
    // O arquivo não mudou; fechar a sessão da Ana não apaga a trava da Bia.
    a.documento.fechar().unwrap();
    let texto = fs::read_to_string(pasta.caminho("obra.axarq.trava")).unwrap();
    assert_eq!(serde_json::from_str::<DadosTrava>(&texto).unwrap(), dados_b);
    let lido = Documento::abrir_somente_leitura(&caminho, configuracao(&relogio)).unwrap();
    assert_eq!(lido.projeto.meta().nome, "Original");

    // A Bia recebe o trabalho não salvo da Ana como recuperação, aplica e salva.
    assert_eq!(
        b.situacao(),
        SituacaoRecuperacao::Disponivel {
            passos: 1,
            problema: None
        }
    );
    let mut bia = b.aplicar().unwrap();
    assert_eq!(bia.projeto.meta().nome, "Da Ana");
    bia.documento.salvar(&bia.projeto).unwrap();
    bia.documento.fechar().unwrap();
}

#[test]
fn assumir_recusa_trava_que_mudou() {
    let (pasta, relogio) = preparar("mudou");
    let caminho = pasta.caminho("obra.axarq");
    let a = aberto(Documento::abrir(&caminho, configuracao(&relogio)).unwrap());
    let t = travado(Documento::abrir(&caminho, cfg_de(&relogio, "bia", "balcao")).unwrap());
    // A Ana fecha e reabre: a trava é outra sessão.
    a.documento.fechar().unwrap();
    let a2 = aberto(Documento::abrir(&caminho, configuracao(&relogio)).unwrap());
    let erro =
        Documento::assumir_trava(&caminho, &t, cfg_de(&relogio, "bia", "balcao")).unwrap_err();
    // (`Abertura` não é `Debug` de erro; `unwrap_err` já confirmou que é `Err`.)
    assert!(matches!(erro, Erro::TravaMudou), "{erro:?}");
    assert_eq!(a2.documento.trava().unwrap().usuario, "ana");
}

/// Põe a data de modificação do arquivo `segundos` no passado (o relógio do servidor de
/// arquivos é o que mede a idade do sinal de vida).
fn envelhecer(caminho: &std::path::Path, segundos: u64) {
    let antes = std::time::SystemTime::now() - Duration::from_secs(segundos);
    fs::File::options()
        .write(true)
        .open(caminho)
        .unwrap()
        .set_modified(antes)
        .unwrap();
}

/// Deixa no disco o que um processo que caiu deixa: a trava e o arquivo de vida, este sem
/// ninguém segurando o bloqueio.
fn deixar_trava_largada(pasta: &PastaTemp, dados: &DadosTrava) {
    fs::write(
        pasta.caminho("obra.axarq.trava"),
        serde_json::to_vec_pretty(dados).unwrap(),
    )
    .unwrap();
    fs::write(
        caminho_da_vida(&pasta.caminho("obra.axarq"), dados.id_sessao),
        b"",
    )
    .unwrap();
}

fn trava_largada(maquina: &str) -> DadosTrava {
    DadosTrava {
        usuario: "ana".into(),
        maquina: maquina.into(),
        pid: 999_999,
        id_sessao: Uuid::from_u128(7),
        aberto_em: DataHora::de_segundos(1_796_000_000),
    }
}

#[test]
fn mesma_maquina_com_processo_morto_assume_com_aviso() {
    let (pasta, relogio) = preparar("morto");
    let caminho = pasta.caminho("obra.axarq");
    // Trava deixada por um processo que caiu: ninguém segura o bloqueio de vida.
    let largada = trava_largada("OFICINA");
    deixar_trava_largada(&pasta, &largada);
    let a = aberto(Documento::abrir(&caminho, configuracao(&relogio)).unwrap());
    assert_eq!(
        a.avisos,
        [Aviso::TravaAbandonadaAssumida { anterior: largada }]
    );
    assert_ne!(a.documento.trava().unwrap().id_sessao, Uuid::from_u128(7));
}

#[test]
fn outra_maquina_com_bloqueio_livre_nao_assume_sozinho() {
    let (pasta, relogio) = preparar("outra-maquina");
    let caminho = pasta.caminho("obra.axarq");
    let largada = trava_largada("balcao");
    deixar_trava_largada(&pasta, &largada);
    let t = travado(Documento::abrir(&caminho, configuracao(&relogio)).unwrap());
    assert_eq!(t.dados, Some(largada));
    assert!(!t.provavelmente_abandonada);
    // Assumir explícito funciona.
    let a = aberto(Documento::assumir_trava(&caminho, &t, configuracao(&relogio)).unwrap());
    assert!(a.avisos.is_empty());
    assert!(
        !pasta.listar().iter().any(|n| n.ends_with(".antiga")),
        "{:?}",
        pasta.listar()
    );
}

#[test]
fn trava_vazia_ou_ilegivel() {
    let (pasta, relogio) = preparar("vazia");
    let caminho = pasta.caminho("obra.axarq");
    fs::write(pasta.caminho("obra.axarq.trava"), b"").unwrap();
    // Sem dados não dá para saber a máquina: nunca assume sozinho.
    let t = travado(Documento::abrir(&caminho, configuracao(&relogio)).unwrap());
    assert_eq!(t.dados, None);
    let a = aberto(Documento::assumir_trava(&caminho, &t, configuracao(&relogio)).unwrap());
    assert_eq!(a.documento.trava().unwrap().usuario, "ana");
}

#[test]
fn somente_leitura_nao_trava_nao_recupera_e_nao_salva_no_mesmo_caminho() {
    let (pasta, relogio) = preparar("leitura");
    let caminho = pasta.caminho("obra.axarq");
    let a = aberto(Documento::abrir(&caminho, configuracao(&relogio)).unwrap());
    let antes = fs::read(pasta.caminho("obra.axarq.trava")).unwrap();

    let mut l =
        Documento::abrir_somente_leitura(&caminho, cfg_de(&relogio, "bia", "balcao")).unwrap();
    assert!(l.documento.somente_leitura());
    assert_eq!(l.documento.trava(), None);
    assert_eq!(l.documento.caminho_recuperacao(), None);
    let mut p = l.projeto.clone();
    l.documento.registrar(&renomear(&mut p, "Mexido")).unwrap();
    assert!(l.documento.alterado());
    assert!(matches!(l.documento.salvar(&p), Err(Erro::SomenteLeitura)));
    assert!(matches!(
        l.documento.salvar_como(&caminho, &p),
        Err(Erro::SomenteLeitura)
    ));
    assert_eq!(fs::read(pasta.caminho("obra.axarq.trava")).unwrap(), antes);
    // Nenhum arquivo de recuperação (a sessão de edição ainda não mudou nada).
    assert_eq!(
        pasta.listar(),
        [
            "obra.axarq",
            "obra.axarq.trava",
            "obra.axarq.trava.viva.<id>"
        ]
    );

    // "Salvar como" em outro caminho passa a editar lá, com trava própria.
    l.documento
        .salvar_como(&pasta.caminho("copia.axarq"), &p)
        .unwrap();
    assert!(!l.documento.somente_leitura());
    assert_eq!(l.documento.trava().unwrap().usuario, "bia");
    assert!(pasta.caminho("copia.axarq.trava").exists());
    drop(a);
}

#[test]
fn salvar_como_sobre_arquivo_aberto_por_outro() {
    let (pasta, relogio) = preparar("destino");
    let caminho = pasta.caminho("obra.axarq");
    let a = aberto(Documento::abrir(&caminho, configuracao(&relogio)).unwrap());
    let p = Projeto::novo("Outro");
    let rec = PastaTemp::nova("rec-destino");
    let mut cfg = cfg_de(&relogio, "bia", "balcao");
    cfg.pasta_recuperacao = Some(rec.0.clone());
    let mut b = Documento::novo(&p, cfg).unwrap();
    match b.salvar_como(&caminho, &p) {
        Err(Erro::DestinoTravado(t)) => {
            assert_eq!(t.dados.as_ref(), a.documento.trava())
        }
        outro => panic!("{outro:?}"),
    }
    let lido = Documento::abrir_somente_leitura(&caminho, configuracao(&relogio)).unwrap();
    assert_eq!(lido.projeto.meta().nome, "Original");
}

#[test]
fn drop_solta_a_trava() {
    let (pasta, relogio) = preparar("drop");
    let caminho = pasta.caminho("obra.axarq");
    let a = aberto(Documento::abrir(&caminho, configuracao(&relogio)).unwrap());
    assert!(pasta.caminho("obra.axarq.trava").exists());
    drop(a);
    assert!(!pasta.caminho("obra.axarq.trava").exists());
    aberto(Documento::abrir(&caminho, cfg_de(&relogio, "bia", "balcao")).unwrap());
}

// ----------------------------------------------------------------------------------
// Revisão final: arquivo de vida por sessão (achados 2, 3, 4, 6 e 10).
// ----------------------------------------------------------------------------------

/// RB: a Bia (máquina "balcao") assume a trava da Ana, que ainda vive. Quem assume já nasce
/// com o bloqueio do arquivo de vida dela: uma segunda janela na máquina da Bia vê a trava
/// viva e **não** assume sozinha, antes e depois de a Ana perceber a perda.
#[test]
fn rb_segunda_janela_nao_assume_sozinha_a_trava_de_quem_acabou_de_assumir() {
    let (pasta, relogio) = preparar("rb");
    let caminho = pasta.caminho("obra.axarq");
    let mut ana = aberto(Documento::abrir(&caminho, cfg_de(&relogio, "ana", "oficina")).unwrap());
    let cfg_bia = cfg_de(&relogio, "bia", "balcao");
    let t = travado(Documento::abrir(&caminho, cfg_bia.clone()).unwrap());
    let mut bia = aberto(Documento::assumir_trava(&caminho, &t, cfg_bia.clone()).unwrap());

    // Logo depois de assumir, antes de qualquer renovação: a Bia já está viva.
    let segunda = travado(Documento::abrir(&caminho, cfg_bia.clone()).unwrap());
    assert_eq!(segunda.vida, Vida::Viva);
    assert_eq!(segunda.dados.as_ref(), bia.documento.trava());

    // A Ana percebe a perda e larga o que era dela.
    assert!(matches!(
        ana.documento.renovar_trava(),
        Err(Erro::TravaPerdida { .. })
    ));
    let segunda = travado(Documento::abrir(&caminho, cfg_bia).unwrap());
    assert_eq!(segunda.vida, Vida::Viva, "{segunda:?}");
    bia.documento.renovar_trava().unwrap();
    assert_eq!(
        pasta.listar(),
        [
            "obra.axarq",
            "obra.axarq.trava",
            "obra.axarq.trava.viva.<id>"
        ],
        "só o arquivo de vida da Bia sobra: a Ana apagou o dela ao perder a trava"
    );
}

/// A trava sumiu (queda de um servidor, administrador, ou uma limpeza) e ficaram arquivos de
/// vida soltos de sessões que a perderam: nenhum bloqueia ninguém, nem o que ainda está
/// bloqueado por um processo vivo qualquer. Sem `.trava`, qualquer sessão cria o seu.
#[test]
fn sem_trava_qualquer_sessao_cria_e_arquivos_de_vida_soltos_nao_bloqueiam() {
    let (pasta, relogio) = preparar("sem-trava");
    let caminho = pasta.caminho("obra.axarq");
    let solto_livre = caminho_da_vida(&caminho, Uuid::from_u128(1));
    let solto_bloqueado = caminho_da_vida(&caminho, Uuid::from_u128(2));
    fs::write(&solto_livre, b"").unwrap();
    let segura = fs::File::create(&solto_bloqueado).unwrap();
    segura.try_lock().unwrap();
    assert!(!pasta.caminho("obra.axarq.trava").exists());

    let a = aberto(Documento::abrir(&caminho, configuracao(&relogio)).unwrap());
    assert!(a.avisos.is_empty(), "{:?}", a.avisos);
    // Os alheios continuam onde estavam: só a sessão dona apaga o seu.
    assert!(solto_livre.exists() && solto_bloqueado.exists());
    a.documento.fechar().unwrap();
    assert_eq!(pasta.listar().len(), 3, "{:?}", pasta.listar());
    drop(segura);
}

/// RD (Unix): quem tem aberto o arquivo de vida de uma sessão que fecha e depois obtém o
/// bloqueio sobre ele (o arquivo já foi apagado) não ganha nada com isso: ninguém trava
/// arquivo de vida alheio para ser dono, e a próxima sessão que abre tem o seu arquivo de
/// vida, visível, que prova que ela vive.
#[cfg(unix)]
#[test]
fn rd_bloqueio_sobre_arquivo_de_vida_ja_apagado_nao_engana_ninguem() {
    let (pasta, relogio) = preparar("rd");
    let caminho = pasta.caminho("obra.axarq");
    let ana = aberto(Documento::abrir(&caminho, configuracao(&relogio)).unwrap());
    let id_ana = ana.documento.trava().unwrap().id_sessao;
    let vida_ana = caminho_da_vida(&caminho, id_ana);
    // O observador abre o arquivo de vida da Ana (como quem examina a trava).
    let observador = fs::File::open(&vida_ana).unwrap();
    // A Ana fecha no meio: apaga `.trava` e o arquivo de vida dela.
    ana.documento.fechar().unwrap();
    assert!(!vida_ana.exists());
    assert!(
        observador.try_lock().is_ok(),
        "o observador obtém o bloqueio de um arquivo sem nome"
    );

    // A Bia abre em seguida: tem a trava e um arquivo de vida que se vê e se testa.
    let bia = aberto(Documento::abrir(&caminho, cfg_de(&relogio, "bia", "balcao")).unwrap());
    let id_bia = bia.documento.trava().unwrap().id_sessao;
    assert!(caminho_da_vida(&caminho, id_bia).exists());
    let t = travado(Documento::abrir(&caminho, configuracao(&relogio)).unwrap());
    assert_eq!(t.vida, Vida::Viva, "quem consulta vê que a Bia vive");
}

/// Renovar não troca o arquivo: o mesmo arquivo (mesmo `inode`), com o mesmo conteúdo, só com
/// a data de modificação nova. Assim a sessão antiga nunca recoloca a própria trava por cima
/// de quem assumiu (achado 3).
#[cfg(unix)]
#[test]
fn renovar_atualiza_a_data_no_proprio_arquivo_sem_trocar_de_arquivo() {
    use std::os::unix::fs::MetadataExt;
    let (pasta, relogio) = preparar("renovar-no-lugar");
    let caminho = pasta.caminho("obra.axarq");
    let trava = pasta.caminho("obra.axarq.trava");
    let mut a = aberto(Documento::abrir(&caminho, configuracao(&relogio)).unwrap());
    let (ino, conteudo) = (
        fs::metadata(&trava).unwrap().ino(),
        fs::read(&trava).unwrap(),
    );
    envelhecer(&trava, 10 * 60);
    let velha = fs::metadata(&trava).unwrap().modified().unwrap();
    a.documento.renovar_trava().unwrap();
    let m = fs::metadata(&trava).unwrap();
    assert_eq!(
        m.ino(),
        ino,
        "o mesmo arquivo, e não um temporário trocado por cima"
    );
    assert_eq!(fs::read(&trava).unwrap(), conteudo);
    assert!(m.modified().unwrap() > velha + Duration::from_secs(9 * 60));
}

/// Quem perdeu a trava não a recoloca nem mexe no sinal de vida de quem assumiu.
#[test]
fn sessao_antiga_ao_renovar_nao_toca_na_trava_de_quem_assumiu() {
    let (pasta, relogio) = preparar("antiga-renova");
    let caminho = pasta.caminho("obra.axarq");
    let trava = pasta.caminho("obra.axarq.trava");
    let mut ana = aberto(Documento::abrir(&caminho, configuracao(&relogio)).unwrap());
    let cfg_bia = cfg_de(&relogio, "bia", "balcao");
    let t = travado(Documento::abrir(&caminho, cfg_bia.clone()).unwrap());
    let bia = aberto(Documento::assumir_trava(&caminho, &t, cfg_bia).unwrap());
    envelhecer(&trava, 4 * 60);
    let conteudo = fs::read(&trava).unwrap();

    let erro = ana.documento.renovar_trava().unwrap_err();
    assert!(
        matches!(&erro, Erro::TravaPerdida { dono: Some(d) } if Some(d) == bia.documento.trava()),
        "{erro:?}"
    );
    assert_eq!(fs::read(&trava).unwrap(), conteudo);
    let idade = fs::metadata(&trava)
        .unwrap()
        .modified()
        .unwrap()
        .elapsed()
        .unwrap();
    assert!(
        idade >= Duration::from_secs(4 * 60 - 1),
        "a data de quem assumiu não foi tocada"
    );
    // Trava sumida: também é trava perdida, e a renovação não cria nada.
    fs::remove_file(&trava).unwrap();
    let mut bia = bia;
    assert!(matches!(
        bia.documento.renovar_trava(),
        Err(Erro::TravaPerdida { dono: None })
    ));
    assert!(!trava.exists());
}

#[test]
fn sincronizar_se_vencido_descobre_em_segundos_que_a_trava_passou_para_outra_sessao() {
    let (pasta, relogio) = preparar("sincronizar-descobre");
    let caminho = pasta.caminho("obra.axarq");
    let mut ana = aberto(Documento::abrir(&caminho, configuracao(&relogio)).unwrap());
    let mut p = ana.projeto.clone();
    ana.documento
        .registrar(&renomear(&mut p, "Da Ana"))
        .unwrap();
    // Com a trava dela, a chamada rotineira (a cada ~2 s) não acusa nada.
    ana.documento.sincronizar_se_vencido().unwrap();
    assert_eq!(ana.documento.protecao(), &Protecao::Ativa);

    let cfg_bia = cfg_de(&relogio, "bia", "balcao");
    let t = travado(Documento::abrir(&caminho, cfg_bia.clone()).unwrap());
    let _bia = pendente(Documento::assumir_trava(&caminho, &t, cfg_bia).unwrap());

    // Sem esperar a renovação do minuto: a própria sincronização confere a trava.
    let erro = ana.documento.sincronizar_se_vencido().unwrap_err();
    assert!(
        matches!(erro, Erro::TravaPerdida { dono: Some(_) }),
        "{erro:?}"
    );
    assert_eq!(ana.documento.protecao(), &Protecao::TravaPerdida);
    // O diário parou, como em `TravaPerdida`: novos registros não são mais gravados lá.
    assert!(matches!(
        ana.documento.registrar(&renomear(&mut p, "Outro nome")),
        Err(Erro::RecuperacaoInterrompida)
    ));
    ana.documento.sincronizar_se_vencido().unwrap();
}
