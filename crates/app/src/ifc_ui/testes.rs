//! A importação sem a janela: as fases, o cancelamento, a prévia e os textos.

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use modelo::{
    Ambiente, ApoioDoPonto, Fase as FaseDaObra, LadoReferencia, Parede, Ponto, PontoPlanta,
    TipoDePonto, Uuid,
};

use super::*;

const NO_MAXIMO: Duration = Duration::from_secs(60);

/// A conversão de IFC tem uma vaga só no processo, e os testes rodam em paralelo: quem converte pega a vez.
pub fn vez() -> MutexGuard<'static, ()> {
    static VEZ: Mutex<()> = Mutex::new(());
    // O teste que falhou com ela na mão não derruba os outros.
    VEZ.lock().unwrap_or_else(PoisonError::into_inner)
}

fn id<T>(n: u128) -> Id<T> {
    Id::de_uuid(Uuid::from_u128(0x7000 + n))
}

const TERREO: u128 = 0;
const EM_CIMA: u128 = 1;
const DA_TOMADA: u128 = 10;

/// Dois pavimentos com uma parede de `comprimento` mm em cada um. Os ids são sempre os mesmos: exportar outra vez
/// é o "arquivo novo" do mesmo projeto.
fn casa(comprimento: f64) -> Projeto {
    let mut projeto = Projeto::novo("Casa");
    projeto
        .transacao("montar", |tx| {
            for (n, nome) in [(TERREO, "Térreo"), (EM_CIMA, "Em cima")] {
                let nivel = id::<Nivel>(n);
                let ambiente = id::<Ambiente>(n + 4);
                tx.inserir_com_id(
                    nivel,
                    Nivel {
                        nome: nome.into(),
                        elevacao: 2800.0 * n as f64,
                        pe_direito: 2800.0,
                        ordem: n as u32,
                        etiquetas: vec![],
                    },
                )?;
                tx.inserir_com_id(
                    ambiente,
                    Ambiente {
                        nome: nome.into(),
                        pe_direito: 2800.0,
                        ordem: 0,
                        nivel: Some(nivel),
                        etiquetas: vec![],
                        codigo: n as u32 + 1,
                    },
                )?;
                tx.inserir_com_id(
                    id::<Parede>(DA_TOMADA + n),
                    Parede {
                        ambiente,
                        nivel: None,
                        inicio: PontoPlanta { x: 0.0, y: 0.0 },
                        fim: PontoPlanta {
                            x: comprimento,
                            y: 0.0,
                        },
                        espessura: 150.0,
                        altura: 2700.0,
                        lado_referencia: LadoReferencia::Centro,
                        material_face_esquerda: None,
                        material_face_direita: None,
                        fase: FaseDaObra::Existente,
                        etiquetas: vec![],
                    },
                )?;
            }
            Ok(())
        })
        .unwrap();
    projeto
}

fn ifc_da_casa(comprimento: f64) -> Vec<u8> {
    let perfil = editor::sessao::perfis_de_ifc().remove(0);
    ifc::exportar(&casa(comprimento), &perfil, 1_800_000_000)
        .unwrap()
        .arquivos
        .remove(ifc::NOME_DO_IFC)
        .unwrap()
}

fn vazia() -> Sessao {
    Sessao::com_projeto(Projeto::novo("Obra"))
}

/// Um projeto que já tem a casa, com uma tomada a 3,5 m do começo da parede do térreo.
fn com_a_casa_e_a_tomada() -> Sessao {
    let mut sessao = vazia();
    let conversao = editor::ler_ifc(ifc_da_casa(4000.0)).unwrap();
    sessao.aplicar_ifc(&conversao, true, "casa.ifc").unwrap();
    sessao
        .aplicar_no_projeto(|p| {
            p.transacao("tomada", |tx| {
                tx.inserir(Ponto {
                    tipo: TipoDePonto::TomadaMedia,
                    apoio: ApoioDoPonto::Parede {
                        parede: id(DA_TOMADA),
                        posicao: 3500.0,
                        lado_referencia: true,
                    },
                    altura: Some(1100.0),
                    cano: Vec::new(),
                    potencia_w: None,
                    comandos: Vec::new(),
                    circuito: None,
                    observacao: String::new(),
                    fase: FaseDaObra::Existente,
                    etiquetas: vec![],
                });
                Ok(())
            })
        })
        .unwrap();
    sessao
}

/// Uma pasta com um arquivo, apagada no fim.
struct Arquivo(PathBuf);

impl Arquivo {
    fn novo(nome: &str, bytes: &[u8]) -> Self {
        let pasta = std::env::temp_dir().join(format!("axiordos-ifc-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&pasta).unwrap();
        let caminho = pasta.join(nome);
        std::fs::write(&caminho, bytes).unwrap();
        Self(caminho)
    }
}

impl Drop for Arquivo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(self.0.parent().unwrap());
    }
}

/// Faz o papel do tique até `pronto`.
fn ate(estado: &mut EstadoIfc, sessao: &Sessao, pronto: impl Fn(&EstadoIfc) -> bool) -> Passo {
    let inicio = Instant::now();
    loop {
        let passo = estado.passo(sessao);
        if pronto(estado) {
            return passo;
        }
        assert!(inicio.elapsed() < NO_MAXIMO, "não aconteceu a tempo");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn tela(estado: &EstadoIfc) -> &TelaIfc {
    match &estado.fase {
        Fase::Tela(tela) => tela,
        _ => panic!("a tela da prévia não está aberta"),
    }
}

/// A prévia dos níveis marcados está na tela.
fn com_previa(estado: &EstadoIfc) -> bool {
    matches!(&estado.fase, Fase::Tela(tela) if tela.conta.is_none())
}

fn textos_na_tela(estado: &EstadoIfc) -> &Textos {
    &tela(estado).previa.as_ref().unwrap().textos
}

fn aberta_com(sessao: &Sessao, comprimento: f64) -> EstadoIfc {
    let arquivo = Arquivo::novo("casa.ifc", &ifc_da_casa(comprimento));
    let mut estado = EstadoIfc::default();
    estado.ler_ifc(arquivo.0.clone()).unwrap();
    assert!(estado.ocupado());
    ate(&mut estado, sessao, com_previa);
    estado
}

#[test]
fn lista_por_tipo_diz_nenhum_quando_vazia() {
    let mut vazia = BTreeMap::new();
    assert_eq!(lista_por_tipo(&vazia), "nenhum");
    vazia.insert(TipoObjeto::Parede, 3);
    vazia.insert(TipoObjeto::Comodo, 0);
    assert_eq!(lista_por_tipo(&vazia), "3 paredes");
    vazia.insert(TipoObjeto::Nivel, 1);
    vazia.insert(TipoObjeto::Abertura, 1);
    assert_eq!(
        lista_por_tipo(&vazia),
        "1 nível, 3 paredes, 1 porta, janela ou vão"
    );
}

#[test]
fn o_ifc_abre_a_previa_segue_os_niveis_e_so_entra_ao_confirmar() {
    let _vez = vez();
    let mut sessao = vazia();
    let mut estado = aberta_com(&sessao, 4000.0);
    let t = textos_na_tela(&estado).clone();
    assert_eq!(t.titulo, "Importar IFC: casa.ifc");
    assert!(t.pode_importar && t.mensagem.is_empty(), "{t:?}");
    assert!(t.resumo.contains("Níveis: 2 ") && t.resumo.contains("Paredes: 2 "));
    // Nada do Revit no IFC comum.
    for so_do_revit in [&t.confianca, &t.incompleto, &t.paredes, &t.vieram_de_ifc] {
        assert_eq!(so_do_revit, "");
    }
    assert_eq!(sessao.projeto().paredes().iter().count(), 0);

    // Dois cliques seguidos: a conta do primeiro não serve, e até a do segundo chegar não se importa.
    estado.alternar_nivel(&sessao, 0);
    assert!(!tela(&estado).pode_importar());
    assert_eq!(estado.confirmar(&mut sessao), None);
    estado.alternar_nivel(&sessao, 1);
    ate(&mut estado, &sessao, com_previa);
    let t = textos_na_tela(&estado);
    assert_eq!(t.mensagem, "Escolha pelo menos um nível.");
    assert!(!t.pode_importar);
    assert_eq!(estado.confirmar(&mut sessao), None);

    estado.alternar_nivel(&sessao, 1);
    ate(&mut estado, &sessao, com_previa);
    assert!(textos_na_tela(&estado).resumo.contains("Paredes: 1 "));
    assert_eq!(
        estado.confirmar(&mut sessao).as_deref(),
        Some("Importado: casa.ifc")
    );
    assert!(!estado.ocupado());
    assert_eq!(sessao.projeto().paredes().iter().count(), 1);

    // De novo, inteiro: só falta o outro nível.
    let mut estado = aberta_com(&sessao, 4000.0);
    assert!(textos_na_tela(&estado).titulo.starts_with("Reimportar IFC"));
    estado.confirmar(&mut sessao).unwrap();
    let estado = aberta_com(&sessao, 4000.0);
    assert_eq!(
        textos_na_tela(&estado).mensagem,
        "Nada a importar: o projeto já tem o que o arquivo traz."
    );
}

/// Vale para o IFC comum: a parede encurtou e a tomada ficaria no ar.
#[test]
fn a_recusa_desliga_o_importar_e_se_explica_sem_termo_interno() {
    let _vez = vez();
    let mut sessao = com_a_casa_e_a_tomada();
    let mut estado = aberta_com(&sessao, 1000.0);
    let t = textos_na_tela(&estado).clone();
    assert!(!t.pode_importar);
    assert!(t.recusa.starts_with("O projeto não aceita esta importação, e nada foi mudado. O problema está em: Tomada média (ambiente Térreo, pavimento Térreo). Costuma acontecer quando o arquivo novo encurta"), "{}", t.recusa);
    assert!(!t.recusa.contains("campo") && !t.recusa.contains("posicao"));
    assert!(
        !t.recusa
            .contains(&Uuid::from_u128(0x7000).to_string()[..23])
    );
    assert_eq!(t.diferencas, "", "a conta parou no meio");
    assert!(t.mensagem.contains("veja o motivo"));

    // Mesmo com o clique, nada muda.
    let antes = sessao.projeto().clone();
    assert_eq!(estado.confirmar(&mut sessao), None);
    assert_eq!(*sessao.projeto(), antes);
    assert!(estado.ocupado(), "a tela continua aberta");

    // Sem o nível da parede que encurtou, entra.
    estado.alternar_nivel(&sessao, 0);
    ate(&mut estado, &sessao, com_previa);
    let t = textos_na_tela(&estado);
    assert_eq!(t.recusa, "");
    assert!(t.pode_importar, "{t:?}");
}

/// O projeto mudou por baixo da tela: vale a prévia nova, e não a que a pessoa leu.
#[test]
fn projeto_que_mudou_com_a_tela_aberta_refaz_a_previa() {
    let _vez = vez();
    let mut sessao = com_a_casa_e_a_tomada();
    let mut estado = aberta_com(&sessao, 4000.0);
    sessao
        .aplicar_no_projeto(|p| {
            p.transacao("encurtar", |tx| {
                tx.alterar(id::<Parede>(DA_TOMADA + 1), |p| p.fim.x = 2000.0)
                    .map(|_| ())
            })
        })
        .unwrap();
    // Com o projeto igual ao arquivo não havia o que importar; agora há.
    assert!(!textos_na_tela(&estado).pode_importar);
    estado.alternar_nivel(&sessao, 0);
    ate(&mut estado, &sessao, com_previa);
    assert!(textos_na_tela(&estado).pode_importar);
    sessao
        .aplicar_no_projeto(|p| {
            p.transacao("encurtar mais", |tx| {
                tx.alterar(id::<Parede>(DA_TOMADA + 1), |p| p.fim.x = 1500.0)
                    .map(|_| ())
            })
        })
        .unwrap();
    assert_eq!(estado.confirmar(&mut sessao), None);
    // A tela diz por que não entrou, também depois de a prévia nova chegar.
    let mensagem = tela(&estado).na_tela().mensagem;
    assert_eq!(mensagem, format!("{PREVIA_REFEITA} Atualizando a prévia…"));
    ate(&mut estado, &sessao, com_previa);
    let t = tela(&estado).na_tela();
    assert_eq!(t.mensagem, PREVIA_REFEITA);
    assert!(t.pode_importar);
    // O clique seguinte tira o aviso.
    estado.pedir_importacao();
    assert_eq!(tela(&estado).na_tela().mensagem, IMPORTANDO);
    assert!(estado.confirmar(&mut sessao).is_some());
}

/// A prévia que falha não fica em "Comparando…": diz o que houve, e mexer num nível tenta de novo.
#[test]
fn a_previa_que_falha_se_diz_e_se_tenta_de_novo() {
    let _vez = vez();
    let mut sessao = vazia();
    let mut estado = aberta_com(&sessao, 4000.0);
    let Fase::Tela(aberta) = &mut estado.fase else {
        unreachable!()
    };
    // A thread da conta caiu antes de responder, na primeira prévia.
    aberta.previa = None;
    aberta.conta = Some(mpsc::channel().1);
    assert!(aberta.comparando());
    assert_eq!(
        aberta.na_tela().titulo,
        "Comparando casa.ifc com o projeto…"
    );
    assert_eq!(estado.passo(&sessao), Passo::Mudou);
    assert!(!tela(&estado).comparando());
    let t = tela(&estado).na_tela();
    assert_eq!(t.titulo, "Não foi possível comparar casa.ifc com o projeto");
    assert!(t.mensagem.contains("a conta foi interrompida"), "{t:?}");
    assert!(!t.pode_importar);
    assert_eq!(estado.confirmar(&mut sessao), None);

    estado.alternar_nivel(&sessao, 0);
    ate(&mut estado, &sessao, com_previa);
    let t = tela(&estado).na_tela();
    assert!(t.pode_importar && t.mensagem.is_empty(), "{t:?}");
}

/// Na primeira importação não há arquivo novo nem nada preso na parede. Sem objeto citado, a tela diz que não sabe.
#[test]
fn a_recusa_da_primeira_importacao_nao_fala_em_arquivo_novo() {
    let _vez = vez();
    let conversao = editor::ler_ifc(ifc_da_casa(4000.0)).unwrap();
    let vazio = Projeto::novo("Obra");
    let parede = conversao.paredes[0].0;
    let texto = explicar_recusa(
        &vazio,
        &conversao,
        &format!("parede {parede}: o campo x não serve"),
    );
    assert!(texto.starts_with("O projeto não aceita esta importação, e nada foi mudado. O problema está em: Parede que vem no arquivo."), "{texto}");
    assert!(texto.contains("medida ou posição que o programa não aceita"));
    assert!(!texto.contains("arquivo novo"), "{texto}");
    let texto = explicar_recusa(&vazio, &conversao, "outra coisa");
    assert!(
        texto.contains("não conseguiu identificar em qual objeto"),
        "{texto}"
    );
    // O projeto que já tem a casa: é o arquivo de novo.
    let texto = explicar_recusa(&casa(4000.0), &conversao, "outra coisa");
    assert!(
        texto.contains("não conseguiu identificar") && texto.contains("arquivo novo encurta"),
        "{texto}"
    );
}

#[test]
fn o_clique_em_importar_so_aplica_depois_de_a_tela_avisar() {
    let _vez = vez();
    let mut sessao = vazia();
    let mut estado = aberta_com(&sessao, 4000.0);
    // Bem depois de qualquer clique deste teste.
    let muito_depois = Instant::now() + NO_MAXIMO * 60;
    assert!(!estado.hora_de_importar(muito_depois));

    // O clique não aplica: marca, e o tique aplica depois do tempo de desenhar o aviso.
    estado.pedir_importacao();
    let desde = tela(&estado).importar.unwrap();
    assert!(!estado.hora_de_importar(desde));
    assert!(!estado.hora_de_importar(desde + ANTES_DE_IMPORTAR - Duration::from_millis(1)));
    assert!(estado.hora_de_importar(desde + ANTES_DE_IMPORTAR));
    assert_eq!(sessao.projeto().paredes().len(), 0);
    assert_eq!(
        tela(&estado).na_tela().mensagem,
        "Importando… A janela pode ficar parada por até um minuto. Não feche o programa."
    );
    // Um segundo clique não recomeça a espera.
    estado.pedir_importacao();
    assert_eq!(tela(&estado).importar, Some(desde));

    // Mexer num nível antes de aplicar desiste: a prévia que a pessoa leu mudou.
    estado.alternar_nivel(&sessao, 0);
    assert!(!estado.hora_de_importar(muito_depois));
    // Com a prévia ainda na conta, o clique não vale.
    estado.pedir_importacao();
    assert!(tela(&estado).importar.is_none());
    estado.alternar_nivel(&sessao, 0);
    ate(&mut estado, &sessao, com_previa);

    // Cancelar no meio da espera também desiste.
    estado.pedir_importacao();
    estado.cancelar();
    assert!(!estado.hora_de_importar(muito_depois));
    assert_eq!(sessao.projeto().paredes().len(), 0);

    let mut estado = aberta_com(&sessao, 4000.0);
    estado.pedir_importacao();
    assert!(estado.hora_de_importar(muito_depois));
    assert!(estado.confirmar(&mut sessao).is_some());
    assert!(!estado.hora_de_importar(muito_depois));
    assert!(!sessao.projeto().paredes().is_empty());
}

#[test]
fn ifc_que_nao_abre_vai_para_a_faixa_e_libera_a_tela() {
    let _vez = vez();
    let sessao = vazia();
    let arquivo = Arquivo::novo("nota.ifc", b"nada de IFC");
    for caminho in [
        arquivo.0.clone(),
        arquivo.0.with_file_name("nao-existe.ifc"),
    ] {
        let nome = nome_do_arquivo(&caminho);
        let mut estado = EstadoIfc::default();
        estado.ler_ifc(caminho).unwrap();
        let passo = ate(&mut estado, &sessao, |e| !e.ocupado());
        assert!(
            matches!(&passo, Passo::Faixa(texto) if texto.contains(&nome)),
            "{passo:?}"
        );
    }
}

/// Um IFC acima do limite é recusado pelo tamanho do arquivo, antes de entrar na memória: o arquivo esparso de 8 TiB
/// não ocupa disco, e lê-lo inteiro é impossível. A faixa diz que ficou grande demais, não que não conseguiu ler.
#[cfg(target_os = "linux")]
#[test]
fn ifc_acima_do_limite_e_recusado_sem_ir_para_a_memoria() {
    let _vez = vez();
    let sessao = vazia();
    let arquivo = Arquivo::novo("enorme.ifc", b"");
    std::fs::OpenOptions::new()
        .write(true)
        .open(&arquivo.0)
        .unwrap()
        .set_len(8 << 40)
        .unwrap();
    let mut estado = EstadoIfc::default();
    estado.ler_ifc(arquivo.0.clone()).unwrap();
    let passo = ate(&mut estado, &sessao, |e| !e.ocupado());
    assert!(
        matches!(&passo, Passo::Faixa(texto) if texto.contains("enorme.ifc") && texto.contains("grande demais")),
        "{passo:?}"
    );
}

/// Cancelar volta mesmo com a conversão presa, e ela só se solta depois; a próxima espera a vaga em vez de falhar.
#[test]
fn cancelar_a_conversao_e_imediato_e_a_proxima_espera_a_vez() {
    let _vez = vez();
    let sessao = vazia();
    let mut estado = EstadoIfc::default();
    let (soltar, preso) = mpsc::channel::<()>();
    let (avisar, prendeu) = mpsc::channel();
    let presa = estado
        .converter("presa.ifc".into(), move || {
            avisar.send(()).unwrap();
            let _ = preso.recv_timeout(NO_MAXIMO);
            Err("presa".into())
        })
        .unwrap();
    estado.fase = Fase::Convertendo(presa);
    prendeu.recv_timeout(NO_MAXIMO).unwrap();
    assert_eq!(estado.passo(&sessao), Passo::Igual);
    estado.cancelar();
    assert!(!estado.ocupado());
    assert_eq!(estado.conversoes_soltas.len(), 1, "guardada até acabar");
    // Ela continua presa: se o cancelar a esperasse, só voltaria com ela acabada.
    assert!(!estado.conversoes_soltas[0].is_finished());

    // A segunda espera, e também se cancela na hora: nem começa.
    let comecou = Arc::new(AtomicBool::new(false));
    let da_segunda = Arc::clone(&comecou);
    let segunda = estado
        .converter("segunda.ifc".into(), move || {
            da_segunda.store(true, Ordering::Relaxed);
            Err("segunda".into())
        })
        .unwrap();
    estado.fase = Fase::Convertendo(segunda);
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(estado.passo(&sessao), Passo::Igual);
    estado.cancelar();

    let arquivo = Arquivo::novo("casa.ifc", &ifc_da_casa(4000.0));
    estado.ler_ifc(arquivo.0.clone()).unwrap();
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(
        estado.passo(&sessao),
        Passo::Igual,
        "a vez ainda não chegou"
    );
    drop(soltar);
    ate(&mut estado, &sessao, com_previa);
    assert!(!comecou.load(Ordering::Relaxed), "a cancelada começou");
    assert!(textos_na_tela(&estado).pode_importar);
    // O que acabou não fica guardado.
    assert!(estado.conversoes_soltas.is_empty());
}

#[test]
fn os_avisos_do_projeto_vem_primeiro_e_os_iguais_se_juntam() {
    let _vez = vez();
    let mut conversao = editor::ler_ifc(ifc_da_casa(4000.0)).unwrap();
    let aviso = |codigo: &'static str, nome: Option<&str>| editor::AvisoIfc {
        codigo,
        global_id: None,
        nome: nome.map(str::to_owned),
        texto: "algo".into(),
    };
    let comparacao = Comparacao {
        avisos: vec![aviso("IR028", Some("Parede 1"))],
        ..Comparacao::default()
    };
    conversao.avisos = vec![aviso("IR003", None), aviso("IR003", None)];
    assert_eq!(
        lista_de_avisos(&conversao, &comparacao),
        "Avisos (3):\nIR028 Parede 1: algo\nIR003: algo\nIR003: algo"
    );
    conversao.avisos = vec![aviso("IR029", None); 40];
    conversao.avisos.push(aviso("IR036", Some("Térreo")));
    assert_eq!(
        lista_de_avisos(&conversao, &comparacao),
        "Avisos (42):\nIR028 Parede 1: algo\nIR029: algo (e mais 39 como este)\nIR036 Térreo: algo"
    );
    // As linhas que sobram vão para os outros nomes, uma para cada código por vez, sem repetir nome.
    conversao.avisos = ["a", "b", "b", "c", "d", "e", "f"]
        .map(|nome| aviso("IR007", Some(nome)))
        .to_vec();
    conversao.avisos.push(aviso("IR036", Some("Térreo")));
    conversao.avisos.push(aviso("IR036", Some("Em cima")));
    assert_eq!(
        lista_de_avisos(&conversao, &comparacao),
        "Avisos (10):\nIR028 Parede 1: algo\nIR007 a: algo\nIR007 b: algo\nIR007 c: algo (e mais 4 como este)\nIR036 Térreo: algo\nIR036 Em cima: algo"
    );
    conversao.avisos = ["A", "B", "C", "D", "E", "F", "F"]
        .map(|codigo| aviso(codigo, None))
        .to_vec();
    let texto = lista_de_avisos(&conversao, &comparacao);
    assert!(
        texto.ends_with("E: algo\n… e mais 2 de outros tipos"),
        "{texto}"
    );
    conversao.avisos.clear();
    assert_eq!(lista_de_avisos(&conversao, &Comparacao::default()), "");
}

/// Os dois fins do `main` param a leitura em curso: o do erro sai por `process::exit`, que não desmonta nada. Prova de
/// fonte: o `main` só roda no programa de verdade.
#[test]
fn os_dois_fins_do_main_encerram_a_importacao() {
    let codigo = include_str!("../main.rs");
    let fim = &codigo[codigo
        .find("if let Err(erro) = app.run() {")
        .expect("o fim do main")..];
    let fim = &fim[..fim.find("\n}\n").expect("o fim da função")];
    let (com_erro, sem_erro) = fim
        .split_once("avisar_e_sair(")
        .expect("o caminho do erro sai daqui");
    for caminho in [com_erro, sem_erro] {
        // A foto final (C5e) também precisa sair nos dois fins: pede o cancelamento e espera a thread.
        for chamada in ["e.ifc.encerrar();", "foto_final_ui::encerrar(&mut e.foto);"] {
            assert!(
                caminho.lines().any(|l| l.trim() == chamada),
                "{chamada} falta em:\n{caminho}"
            );
        }
    }
}

#[cfg(feature = "rvt")]
mod do_revit {
    //! As duas fases do `.rvt`, com o filho de mentira de `leitura_rvt::testes`.

    use super::*;
    use crate::leitura_rvt::Falha;
    use crate::leitura_rvt::testes::{Cena, PastaDeTeste, esperar_ate, esta_vivo};
    use crate::projeto_aberto::ProjetoAberto;

    /// Começa a ler `arquivo` com o filho no `papel`.
    fn lendo(cena: &Cena, papel: &'static str, arquivo: &Arquivo) -> EstadoIfc {
        let mut estado = EstadoIfc::default();
        let nome = nome_do_arquivo(&arquivo.0);
        estado
            .ler_revit(
                EmCurso::iniciar_com(arquivo.0.clone(), cena.ajustes(papel)),
                &nome,
                None,
            )
            .unwrap();
        assert!(estado.ocupado());
        estado
    }

    fn falhou(estado: &EstadoIfc) -> Option<&TelaDeFalha> {
        match &estado.fase {
            Fase::Falhou(falha) => Some(falha),
            _ => None,
        }
    }

    #[test]
    fn o_projeto_passa_pelas_duas_fases_e_entra_marcado() {
        let _vez = vez();
        let mut sessao = vazia();
        let cena = Cena::nova();
        let arquivo = Arquivo::novo("2024.rvt", &ifc_da_casa(4000.0));
        let mut estado = lendo(&cena, "entrega_o_arquivo", &arquivo);
        assert_eq!(estado.passo(&sessao), Passo::Mudou, "o texto da leitura");
        ate(
            &mut estado,
            &sessao,
            |e| matches!(&e.fase, Fase::Convertendo(c) if c.revit.is_some()),
        );
        ate(&mut estado, &sessao, com_previa);
        cena.conferir_que_nada_sobrou();
        let t = textos_na_tela(&estado);
        assert_eq!(t.titulo, "Importar projeto do Revit: 2024.rvt");
        assert!(
            t.confianca.contains(
                "Leitura do Revit em teste: confira as medidas antes de orçar ou cortar."
            )
        );
        assert!(!t.confianca_baixa);
        assert!(
            t.paredes
                .starts_with("Paredes: 2 editáveis; 0 como malha de referência.")
        );
        let faixa = estado.confirmar(&mut sessao).unwrap();
        assert!(faixa.starts_with("Importado: 2024.rvt."), "{faixa}");
        assert!(
            sessao
                .projeto()
                .etiquetas()
                .iter()
                .any(|(_, e)| e.nome == modelo::ETIQUETA_VEIO_DO_REVIT)
        );
    }

    /// O que veio do IFC e o Revit atualizaria é avisado antes; a recusa vale igual.
    #[test]
    fn o_que_veio_de_ifc_e_avisado_antes_de_aplicar() {
        let _vez = vez();
        let sessao = com_a_casa_e_a_tomada();
        for (comprimento, recusa) in [(4500.0, false), (1000.0, true)] {
            let cena = Cena::nova();
            let arquivo = Arquivo::novo("2022.rvt", &ifc_da_casa(comprimento));
            let mut estado = lendo(&cena, "entrega_o_arquivo", &arquivo);
            ate(&mut estado, &sessao, com_previa);
            let t = textos_na_tela(&estado);
            assert_eq!(!t.recusa.is_empty(), recusa, "{t:?}");
            assert_eq!(t.pode_importar, !recusa);
            assert!(t.confianca_baixa && t.confianca.starts_with("Versão não conferida"));
            if !recusa {
                assert!(
                    t.vieram_de_ifc
                        .contains("objetos deste projeto vieram de um IFC"),
                    "{t:?}"
                );
            }
        }
    }

    #[test]
    fn cancelar_a_leitura_e_imediato_e_guarda_a_thread_ate_acabar() {
        let _vez = vez();
        let sessao = vazia();
        let cena = Cena::nova();
        let arquivo = Arquivo::novo("2024.rvt", b"x");
        let mut estado = lendo(&cena, "mudo", &arquivo);
        esperar_ate("o filho começou", || esta_vivo(&cena.vivo()));
        estado.cancelar();
        // Voltou sem esperar: quem espera a thread a tira daqui.
        assert!(!estado.ocupado());
        assert_eq!(estado.leituras_soltas.len(), 1);
        ate(&mut estado, &sessao, |e| e.leituras_soltas.is_empty());
        // Confere também que o filho não saiu sozinho: foi o cancelamento que o matou.
        cena.conferir_que_nada_sobrou();
        assert_eq!(estado.passo(&sessao), Passo::Igual);
    }

    /// O filho já respondeu, e a pessoa cancela antes do tique que receberia a resposta: ela não vale mais. E o
    /// mesmo na segunda fase, com a conversão pronta.
    #[test]
    fn cancelar_depois_de_pronto_tambem_vale() {
        let _vez = vez();
        let sessao = vazia();
        for na_segunda_fase in [false, true] {
            let cena = Cena::nova();
            let arquivo = Arquivo::novo("2024.rvt", &ifc_da_casa(4000.0));
            let mut estado = lendo(&cena, "entrega_o_arquivo", &arquivo);
            if na_segunda_fase {
                ate(&mut estado, &sessao, |e| {
                    matches!(e.fase, Fase::Convertendo(_))
                });
            }
            esperar_ate("a fase acabou", || match &estado.fase {
                Fase::LendoRevit(leitura, ..) => leitura.terminou(),
                Fase::Convertendo(c) => c.fio.is_finished(),
                _ => panic!("fase errada"),
            });
            estado.cancelar();
            for _ in 0..5 {
                assert_eq!(estado.passo(&sessao), Passo::Igual);
                assert!(!estado.ocupado());
            }
        }
    }

    /// Fechar o programa: mata o filho e apaga a pasta, na leitura em curso e na que acabou de ser cancelada.
    #[test]
    fn encerrar_nao_deixa_filho_nem_pasta() {
        let _vez = vez();
        for ja_cancelada in [false, true] {
            let cena = Cena::nova();
            let arquivo = Arquivo::novo("2024.rvt", b"x");
            let mut estado = lendo(&cena, "mudo", &arquivo);
            esperar_ate("o filho começou", || esta_vivo(&cena.vivo()));
            if ja_cancelada {
                estado.cancelar();
            }
            estado.encerrar();
            // Sem esperar mais nada.
            cena.conferir_que_nada_sobrou();
            assert!(!estado.ocupado());
        }
    }

    #[test]
    fn as_falhas_abrem_a_tela_com_o_motivo_e_nao_deixam_nada() {
        let _vez = vez();
        let sessao = vazia();
        let antes = sessao.projeto().clone();
        for (papel, nome, texto, com_passos) in [
            ("cai", "2024.rvt", "parou no meio", true),
            ("sem_memoria", "2024.rvt", "Faltou memória", true),
            ("cortado", "2024.rvt", "não chegou inteira", true),
            ("certo", "2024.rvt", "", false),
            // O filho aceitou uma versão que o programa não aceita: a tela confere de novo.
            ("entrega_o_arquivo", "2012.rvt", "Revit de 2012", true),
            // A leitura deu certo, e o que saiu dela não é um IFC.
            ("entrega_o_arquivo", "2023.rvt", "não deu para montar", true),
        ] {
            let cena = Cena::nova();
            let arquivo = Arquivo::novo(nome, b"nada");
            let mut estado = lendo(&cena, papel, &arquivo);
            ate(&mut estado, &sessao, |e| falhou(e).is_some());
            cena.conferir_que_nada_sobrou();
            let falha = falhou(&estado).unwrap();
            assert_eq!(falha.titulo, format!("Não foi possível ler {nome}"));
            assert!(falha.texto.contains(texto), "{papel}: {falha:?}");
            assert!(falha.texto.ends_with("O projeto aberto continua igual."));
            assert_eq!(!falha.passos.is_empty(), com_passos, "{papel}: {falha:?}");
            // A tela da falha espera a pessoa fechar.
            assert!(estado.ocupado());
            assert_eq!(estado.passo(&sessao), Passo::Igual);
            estado.cancelar();
            assert!(!estado.ocupado());
        }
        assert_eq!(*sessao.projeto(), antes);
    }

    /// Um projeto aberto com alterações que ninguém salvou.
    fn aberto_e_alterado(pasta: &PastaDeTeste) -> ProjetoAberto {
        let cfg = arquivo::Configuracao {
            pasta_recuperacao: Some(pasta.0.join("rec")),
            ..arquivo::Configuracao::padrao()
        };
        let (mut aberto, _) = ProjetoAberto::novo(Projeto::novo("Obra do cliente"), &cfg);
        aberto
            .sessao
            .aplicar_ifc(
                &editor::ler_ifc(ifc_da_casa(4000.0)).unwrap(),
                true,
                "casa.ifc",
            )
            .unwrap();
        assert!(aberto.alterado());
        aberto
    }

    /// Começa a leitura pelo Abrir (para um projeto novo) ou pelo Trazer (para o aberto).
    fn comecando(
        cena: &Cena,
        papel: &'static str,
        arquivo: &Arquivo,
        pelo_abrir: bool,
        aberto: &ProjetoAberto,
    ) -> EstadoIfc {
        let mut estado = EstadoIfc::default();
        let novo = pelo_abrir.then(|| ProjetoNovo::novo("2024".into(), true, &aberto.sessao));
        let leitura = EmCurso::iniciar_com(arquivo.0.clone(), cena.ajustes(papel));
        estado.ler_revit(leitura, "2024.rvt", novo).unwrap();
        assert_eq!(estado.vai_trocar_o_projeto(), pelo_abrir);
        estado
    }

    /// Como `ate`, mas falha se a importação pedir a troca do projeto.
    fn ate_sem_trocar(
        estado: &mut EstadoIfc,
        aberto: &ProjetoAberto,
        pronto: impl Fn(&EstadoIfc) -> bool,
    ) {
        esperar_ate_com("não aconteceu a tempo", || {
            let passo = estado.passo(&aberto.sessao);
            assert!(!matches!(passo, Passo::Trocar(_)), "trocou o projeto");
            pronto(estado)
        });
    }

    fn esperar_ate_com(o_que: &str, mut pronto: impl FnMut() -> bool) {
        let inicio = Instant::now();
        while !pronto() {
            assert!(inicio.elapsed() < NO_MAXIMO, "{o_que}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Pelo Abrir e pelo Trazer: recusa, falha e cancelamento em cada fase deixam o projeto aberto, com o que não foi
    /// salvo, como estava.
    #[test]
    fn sem_dar_certo_o_projeto_aberto_continua_igual() {
        let _vez = vez();
        let pasta = PastaDeTeste::nova();
        let aberto = aberto_e_alterado(&pasta);
        let (antes, versao) = (aberto.sessao.projeto().clone(), chave(&aberto.sessao));
        let como_estava = |caso: &str| {
            assert_eq!(chave(&aberto.sessao), versao, "{caso}");
            assert!(
                *aberto.sessao.projeto() == antes && aberto.alterado(),
                "{caso}"
            );
        };
        for pelo_abrir in [false, true] {
            for (papel, nome) in [
                // A recusa do leitor e a da versão, a queda, e o IFC que não converte.
                ("certo", "2024.rvt"),
                ("entrega_o_arquivo", "2012.rvt"),
                ("cai", "2024.rvt"),
                ("entrega_o_arquivo", "2023.rvt"),
            ] {
                let cena = Cena::nova();
                let arquivo = Arquivo::novo(nome, b"nada");
                let mut estado = comecando(&cena, papel, &arquivo, pelo_abrir, &aberto);
                ate_sem_trocar(&mut estado, &aberto, |e| falhou(e).is_some());
                let falha = falhou(&estado).unwrap();
                assert!(falha.texto.ends_with("O projeto aberto continua igual."));
                assert!(!estado.vai_trocar_o_projeto());
                estado.cancelar();
                como_estava(papel);
            }
            // O cancelamento lendo, montando, e com a conversão pronta antes do tique que a receberia.
            for fase in 0..3 {
                let cena = Cena::nova();
                let arquivo = Arquivo::novo("2024.rvt", &ifc_da_casa(3000.0));
                let papel = if fase == 0 {
                    "mudo"
                } else {
                    "entrega_o_arquivo"
                };
                let mut estado = comecando(&cena, papel, &arquivo, pelo_abrir, &aberto);
                if fase > 0 {
                    ate_sem_trocar(&mut estado, &aberto, |e| {
                        matches!(e.fase, Fase::Convertendo(_))
                    });
                    assert_eq!(estado.vai_trocar_o_projeto(), pelo_abrir);
                }
                if let (2, Fase::Convertendo(c)) = (fase, &estado.fase) {
                    esperar_ate("a conversão acabou", || c.fio.is_finished());
                }
                estado.cancelar();
                assert!(!estado.ocupado() && !estado.vai_trocar_o_projeto());
                for _ in 0..5 {
                    assert_eq!(estado.passo(&aberto.sessao), Passo::Igual);
                }
                como_estava("cancelar");
                estado.encerrar();
            }
        }
    }

    /// Pelo Abrir, a troca só se pede com a conversão pronta, e a prévia já é contra o projeto novo.
    #[test]
    fn pelo_abrir_a_troca_vem_depois_da_conversao() {
        let _vez = vez();
        let pasta = PastaDeTeste::nova();
        let aberto = aberto_e_alterado(&pasta);
        let cena = Cena::nova();
        let arquivo = Arquivo::novo("2024.rvt", &ifc_da_casa(4000.0));
        let mut estado = comecando(&cena, "entrega_o_arquivo", &arquivo, true, &aberto);
        let mut pedido = None;
        esperar_ate_com("a troca", || {
            if let Passo::Trocar(novo) = estado.passo(&aberto.sessao) {
                pedido = Some(novo);
            }
            pedido.is_some()
        });
        let novo = pedido.unwrap();
        assert_eq!(novo.nome, "2024");
        assert!(novo.descartar(&aberto.sessao), "a resposta da pessoa vale");
        // A janela do meio: o projeto está sendo trocado, e ninguém fecha nem abre outro.
        assert!(estado.ocupado() && estado.vai_trocar_o_projeto());

        let mut do_arquivo = Sessao::com_projeto(Projeto::novo(novo.nome));
        assert_eq!(estado.passo(&do_arquivo), Passo::Mudou);
        assert!(!estado.vai_trocar_o_projeto() && estado.no_projeto_novo());
        ate(&mut estado, &do_arquivo, com_previa);
        let t = textos_na_tela(&estado);
        // O projeto aberto tem a mesma casa: contra ele, seria "Reimportar".
        assert_eq!(t.titulo, "Importar projeto do Revit: 2024.rvt");
        assert!(t.pode_importar, "{t:?}");
        estado.confirmar(&mut do_arquivo).unwrap();
        assert_eq!(do_arquivo.projeto().paredes().len(), 2);
    }

    /// "Não salvar" vale para o que a pessoa tinha quando respondeu. O que entrou depois não se joga fora calado.
    #[test]
    fn a_resposta_de_nao_salvar_nao_vale_para_o_que_mudou_depois() {
        let _vez = vez();
        let pasta = PastaDeTeste::nova();
        let mut aberto = aberto_e_alterado(&pasta);
        let nao_salvar = ProjetoNovo::novo("x".into(), true, &aberto.sessao);
        let salvo = ProjetoNovo::novo("x".into(), false, &aberto.sessao);
        assert!(nao_salvar.descartar(&aberto.sessao) && !salvo.descartar(&aberto.sessao));
        aberto
            .sessao
            .aplicar_no_projeto(|p| {
                p.transacao("mudar", |tx| {
                    tx.alterar(id::<Parede>(DA_TOMADA), |p| p.altura = 2600.0)
                        .map(|_| ())
                })
            })
            .unwrap();
        assert!(nao_salvar.mudou_depois(&aberto.sessao));
        assert!(!nao_salvar.descartar(&aberto.sessao) && !salvo.descartar(&aberto.sessao));
    }

    /// Uma tela com a casa vinda do Revit e a parede de cada nível a conferir.
    fn com_paredes_a_conferir(sessao: &Sessao) -> EstadoIfc {
        let suspeita = |n: u128, motivo| editor::SuspeitaDoRevit {
            global_id: ifc::guid_ifc(*id::<Parede>(DA_TOMADA + n).uuid().as_bytes()),
            motivo,
            diferenca_mm: None,
        };
        use modelo::MotivoAConferir as M;
        let suspeitas = vec![
            suspeita(TERREO, M::Comprimento),
            suspeita(TERREO, M::SemDesenhoSalvo),
            suspeita(EM_CIMA, M::Comprimento),
        ];
        let conversao = editor::ler_ifc_do_revit(ifc_da_casa(4000.0), suspeitas).unwrap();
        let mut estado = EstadoIfc::default();
        let convertendo = estado
            .converter("casa.rvt".into(), move || Ok(conversao))
            .unwrap();
        estado.fase = Fase::Convertendo(Convertendo {
            revit: DadosDoRevit::do_relatorio(&leitor_rvt::Relatorio {
                ano: 2024,
                ..Default::default()
            }),
            ..convertendo
        });
        ate(&mut estado, sessao, com_previa);
        estado
    }

    /// A prévia e a faixa dizem o mesmo número, e é só o que esta importação pôs na lista.
    #[test]
    fn a_previa_e_a_faixa_contam_so_o_que_entra_agora() {
        let _vez = vez();
        let mut sessao = vazia();
        // Primeiro só o pavimento de cima.
        let mut estado = com_paredes_a_conferir(&sessao);
        let t = textos_na_tela(&estado);
        assert!(t.paredes.contains("\nParedes a conferir: 2\n"), "{t:?}");
        assert!(
            t.paredes.ends_with(
                "\nNa lista \"A conferir\" entram 3 itens, um para cada objeto e motivo."
            ),
            "{t:?}"
        );
        let terreo = tela(&estado)
            .niveis
            .iter()
            .position(|(_, nome, _)| nome == "Térreo")
            .unwrap();
        estado.alternar_nivel(&sessao, terreo);
        ate(&mut estado, &sessao, com_previa);
        let t = textos_na_tela(&estado);
        assert!(t.paredes.contains(" entra 1 item,"), "{t:?}");
        let faixa = estado.confirmar(&mut sessao).unwrap();
        assert!(faixa.contains("Entrou 1 item na lista"), "{faixa}");
        assert_eq!(sessao.total_a_conferir(), 1);

        // Depois os dois: o item que já estava na lista não conta de novo.
        let mut estado = com_paredes_a_conferir(&sessao);
        let t = textos_na_tela(&estado);
        assert!(t.paredes.contains("\nParedes a conferir: 1\n"), "{t:?}");
        assert!(t.paredes.contains(" entram 2 itens,"), "{t:?}");
        let faixa = estado.confirmar(&mut sessao).unwrap();
        assert!(faixa.contains("Entraram 2 itens na lista"), "{faixa}");
        assert_eq!(sessao.total_a_conferir(), 3);
    }

    #[test]
    fn passado_o_prazo_a_tela_diz_e_solta_a_leitura() {
        let _vez = vez();
        let sessao = vazia();
        let cena = Cena::nova();
        let arquivo = Arquivo::novo("2024.rvt", b"x");
        let mut ajustes = cena.ajustes("mudo");
        ajustes.prazo = Duration::from_millis(300);
        let mut estado = EstadoIfc::default();
        estado
            .ler_revit(
                EmCurso::iniciar_com(arquivo.0.clone(), ajustes),
                "2024.rvt",
                None,
            )
            .unwrap();
        ate(&mut estado, &sessao, |e| falhou(e).is_some());
        assert_eq!(
            *falhou(&estado).unwrap(),
            TelaDeFalha::da_leitura(
                "2024.rvt",
                &Falha::TempoEsgotado(Duration::from_millis(300))
            )
        );
        cena.conferir_que_nada_sobrou();
    }

    /// O caminho inteiro com projetos de verdade, um por vez: ler no processo filho, converter, mostrar a prévia,
    /// aplicar, salvar em `.axarq` e reabrir igual, com as mesmas marcas.
    /// `LEITOR_RVT_REAIS=/pasta cargo test -p app --features rvt --bin axiordos-arq -- --ignored --nocapture arquivos_de_verdade`
    #[test]
    #[ignore = "lê arquivos reais; depende de LEITOR_RVT_REAIS"]
    fn arquivos_de_verdade_entram_salvam_e_reabrem_iguais() {
        use crate::projeto_aberto::Aberta;

        let _vez = vez();
        let Ok(pasta) = std::env::var("LEITOR_RVT_REAIS") else {
            println!("LEITOR_RVT_REAIS não definida: teste com arquivos reais NÃO rodou.");
            return;
        };
        let mut arquivos: Vec<PathBuf> = std::fs::read_dir(pasta)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|c| c.extension().is_some_and(|e| e.eq_ignore_ascii_case("rvt")))
            .collect();
        arquivos.sort_by_key(|c| std::fs::metadata(c).unwrap().len());
        assert!(!arquivos.is_empty(), "nenhum .rvt na pasta");
        for (i, caminho) in arquivos.iter().enumerate() {
            let guardado = PastaDeTeste::nova();
            let cfg = arquivo::Configuracao {
                pasta_recuperacao: Some(guardado.0.join("rec")),
                ..arquivo::Configuracao::padrao()
            };
            let (mut aberto, _) = ProjetoAberto::novo(Projeto::novo("Obra"), &cfg);
            let cena = Cena::nova();
            // Os prazos do programa, e não os da cena: um arquivo grande demora mais que o prazo dos testes.
            let do_programa = crate::leitura_rvt::pai::Ajustes::default();
            let ajustes = crate::leitura_rvt::pai::Ajustes {
                prazo: do_programa.prazo,
                prazo_do_filho: do_programa.prazo_do_filho,
                ..cena.ajustes("certo")
            };
            let inicio = Instant::now();
            let ano = leitor_rvt::ano_do_arquivo(caminho, &leitor_rvt::Opcoes::default());
            let do_ano = inicio.elapsed();

            let mut estado = EstadoIfc::default();
            let inicio = Instant::now();
            estado
                .ler_revit(
                    EmCurso::iniciar_com(caminho.clone(), ajustes),
                    "obra.rvt",
                    None,
                )
                .unwrap();
            let espera =
                |estado: &mut EstadoIfc, sessao: &Sessao, pronto: &dyn Fn(&EstadoIfc) -> bool| {
                    let inicio = Instant::now();
                    let mut maior = Duration::ZERO;
                    while !pronto(estado) {
                        if let Some(falha) = falhou(estado) {
                            panic!("arquivo {}: {falha:?}", i + 1);
                        }
                        assert!(inicio.elapsed() < Duration::from_secs(400));
                        std::thread::sleep(Duration::from_millis(5));
                        let tique = Instant::now();
                        estado.passo(sessao);
                        maior = maior.max(tique.elapsed());
                    }
                    (inicio.elapsed(), maior)
                };
            let sessao = &aberto.sessao;
            let (leitura, _) = espera(&mut estado, sessao, &|e| {
                matches!(e.fase, Fase::Convertendo(_))
            });
            cena.conferir_que_nada_sobrou();
            let (conversao, tique) =
                espera(&mut estado, sessao, &|e| matches!(e.fase, Fase::Tela(_)));
            let (previa, _) = espera(&mut estado, sessao, &com_previa);
            let ate_a_tela = inicio.elapsed();
            let t = textos_na_tela(&estado).clone();
            let filtrada = Arc::clone(&tela(&estado).previa.as_ref().unwrap().filtrada);
            println!(
                "\n=== arquivo {}: {:.1} MB, Revit {ano:?} (o ano sai em {do_ano:?})\nleitura {leitura:.1?}, conversão {conversao:.1?}, prévia {previa:.1?}, até a tela {ate_a_tela:.1?}; maior tique na conversão {tique:.1?}\n{}\n{}\n{}\n{}\n{}\n{}",
                i + 1,
                std::fs::metadata(caminho).unwrap().len() as f64 / (1024.0 * 1024.0),
                t.confianca,
                t.incompleto,
                t.resumo,
                t.paredes,
                t.diferencas,
                t.avisos,
            );
            assert!(
                t.pode_importar,
                "arquivo {}: {} {}",
                i + 1,
                t.recusa,
                t.mensagem
            );
            assert_eq!(t.confianca_baixa, ano != Some(2024));

            let inicio = Instant::now();
            let faixa = estado.confirmar(&mut aberto.sessao).expect("entra");
            println!("aplicar {:.1?}: {faixa}", inicio.elapsed());
            let contar = |p: &Projeto| {
                (
                    [
                        p.niveis().len(),
                        p.ambientes().len(),
                        p.comodos().len(),
                        p.paredes().len(),
                        p.aberturas().len(),
                        p.pisos().len(),
                        p.forros().len(),
                        p.pilares().len(),
                        p.vigas().len(),
                        p.lajes().len(),
                        p.malhas().len(),
                    ],
                    p.etiquetas()
                        .iter()
                        .map(|(id, e)| {
                            let marcados = p
                                .paredes()
                                .iter()
                                .filter(|(_, o)| o.etiquetas.contains(&id))
                                .count()
                                + p.aberturas()
                                    .iter()
                                    .filter(|(_, o)| o.etiquetas.contains(&id))
                                    .count()
                                + p.malhas()
                                    .iter()
                                    .filter(|(_, o)| o.etiquetas.contains(&id))
                                    .count()
                                + p.niveis()
                                    .iter()
                                    .filter(|(_, o)| o.etiquetas.contains(&id))
                                    .count();
                            (e.nome.clone(), marcados)
                        })
                        .collect::<BTreeMap<_, _>>(),
                )
            };
            let antes = contar(aberto.sessao.projeto());
            assert_eq!(antes.0[3], filtrada.paredes.len());
            assert_eq!(antes.0[10], filtrada.referencias.len());
            assert!(antes.1.contains_key(modelo::ETIQUETA_VEIO_DO_REVIT));
            let a_conferir = aberto.sessao.total_a_conferir();
            // O projeto era vazio: a prévia, a faixa e a lista dizem o mesmo número.
            if a_conferir > 0 {
                assert!(faixa.contains(&format!(" {a_conferir} ite")), "{faixa}");
                assert!(
                    t.paredes.contains(&format!(" {a_conferir} ite")),
                    "{}",
                    t.paredes
                );
            }
            println!("no projeto: {antes:?}; a conferir: {a_conferir}");

            let inicio = Instant::now();
            for evento in aberto.drenar() {
                assert!(
                    !matches!(evento, crate::projeto_aberto::Evento::Erro(_)),
                    "{evento:?}"
                );
            }
            let destino = guardado.0.join(format!("obra.{}", arquivo::EXTENSAO));
            aberto.salvar_como(&destino).unwrap();
            let salvo = aberto.sessao.projeto().clone();
            aberto.encerrar(false).unwrap();
            let salvar = inicio.elapsed();
            let inicio = Instant::now();
            let Aberta::Pronta(reaberto, _) = ProjetoAberto::abrir(&destino, &cfg).unwrap() else {
                panic!("arquivo {}: o projeto salvo não reabriu", i + 1);
            };
            println!(
                "salvar {salvar:.1?} ({:.1} MB), reabrir {:.1?}",
                std::fs::metadata(&destino).unwrap().len() as f64 / (1024.0 * 1024.0),
                inicio.elapsed()
            );
            assert_eq!(
                contar(reaberto.sessao.projeto()),
                antes,
                "arquivo {}",
                i + 1
            );
            assert_eq!(reaberto.sessao.total_a_conferir(), a_conferir);
            assert!(*reaberto.sessao.projeto() == salvo, "arquivo {}", i + 1);
        }
        println!("\n{} arquivos", arquivos.len());
    }
}
