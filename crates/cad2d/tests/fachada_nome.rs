//! Nome da fachada (contratos A7 e A7b): a folha "Fachada Norte" mostra o lado norte, o que quem olha para o
//! sul vê. Casa de um cômodo, com uma porta só na parede norte (y = 4000). Os avisos de nome antigo saem no
//! máximo um por folha.

use cad2d::caderno::{OpcoesDoCaderno, ResultadoAplicacao, aplicar, gerar};
use cad2d::vistas::{ParametrosVista, Vista, gerar_fachada, nome_da_fachada};
use modelo::{
    Abertura, Ambiente, Comodo, DefinicaoDeVista, Desenho2D, DirecaoCardeal, Documento2D,
    DonoDesenho, Fase, Forma2D, Id, LadoReferencia, Nivel, OrigemDesenho, Parede, PontoPlanta,
    Prancha, Projeto, TipoAbertura, TipoDaVista,
};
use modelo::{Entidade2D, EscalaDaVista};

/// A frase da folha editada à mão com o nome antigo (olhar norte, mostra o lado sul).
const AVISO_FOLHA: &str = "A folha «Fachada Norte», editada à mão, usa o nome antigo: ela mostra o lado sul. Confira o nome dela.";
/// A frase da vista de nome antigo numa folha que foi renomeada à mão.
const AVISO_VISTA: &str = "A vista «Fachada Norte» da folha «Fachada Sul», editada à mão, usa o nome antigo: ela mostra o lado sul. Confira o nome da vista.";
/// A frase da folha nova que levou o carimbo editado da antiga.
const AVISO_CARIMBO: &str = "A folha «Fachada Norte» agora mostra o lado norte, e o que você escreveu no carimbo dela foi mantido. Confira.";

fn oposto(dir: DirecaoCardeal) -> DirecaoCardeal {
    match dir {
        DirecaoCardeal::Norte => DirecaoCardeal::Sul,
        DirecaoCardeal::Sul => DirecaoCardeal::Norte,
        DirecaoCardeal::Leste => DirecaoCardeal::Oeste,
        DirecaoCardeal::Oeste => DirecaoCardeal::Leste,
    }
}

/// Casa de 8000 x 4000 mm, 3000 mm de altura, uma porta de 900 mm na parede norte (y = 4000).
fn casa_com_porta_no_norte() -> Projeto {
    let mut projeto = Projeto::novo("Casa com porta no norte");
    projeto
        .transacao("casa com porta no norte", |tx| {
            let nivel = tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 3000.0,
                ordem: 0,
                etiquetas: vec![],
            });
            let amb = tx.inserir(Ambiente {
                nome: "Térreo".into(),
                pe_direito: 3000.0,
                ordem: 0,
                nivel: Some(nivel),
                etiquetas: vec![],
                codigo: 1,
            });
            let parede = |a: (f64, f64), b: (f64, f64)| Parede {
                ambiente: amb,
                nivel: None,
                inicio: PontoPlanta::novo(a.0, a.1),
                fim: PontoPlanta::novo(b.0, b.1),
                espessura: 150.0,
                altura: 3000.0,
                lado_referencia: LadoReferencia::Centro,
                material_face_esquerda: None,
                material_face_direita: None,
                fase: Fase::Existente,
                etiquetas: vec![],
            };
            tx.inserir(parede((0.0, 0.0), (8000.0, 0.0)));
            tx.inserir(parede((8000.0, 0.0), (8000.0, 4000.0)));
            let norte = tx.inserir(parede((8000.0, 4000.0), (0.0, 4000.0)));
            tx.inserir(parede((0.0, 4000.0), (0.0, 0.0)));
            tx.inserir(Abertura {
                parede: norte,
                tipo: TipoAbertura::Porta,
                posicao: 1000.0,
                largura: 900.0,
                altura: 2100.0,
                peitoril: 0.0,
                sentido: None,
                detalhe: None,
                fase: Fase::Existente,
                etiquetas: vec![],
            });
            tx.inserir(Comodo {
                nome: "Sala".into(),
                nivel,
                ambiente: Some(amb),
                contorno: vec![
                    PontoPlanta::novo(0.0, 0.0),
                    PontoPlanta::novo(8000.0, 0.0),
                    PontoPlanta::novo(8000.0, 4000.0),
                    PontoPlanta::novo(0.0, 4000.0),
                ],
                pe_direito: None,
                etiquetas: vec![],
                medidas_travadas: Vec::new(),
            });
            Ok(())
        })
        .expect("casa com porta no norte válida");
    projeto
}

/// A casa com o caderno gerado e aplicado.
fn caderno_gerado() -> Projeto {
    let mut projeto = casa_com_porta_no_norte();
    regerar(&mut projeto);
    projeto
}

/// Gera e aplica o caderno de novo.
fn regerar(projeto: &mut Projeto) -> ResultadoAplicacao {
    let plano = gerar(projeto, &OpcoesDoCaderno::default());
    aplicar(projeto, &plano).expect("regenerar o caderno")
}

/// As fachadas do projeto: (nome da vista, olhar, vista gerada).
fn fachadas(projeto: &Projeto) -> Vec<(String, DirecaoCardeal, Vista)> {
    projeto
        .vistas()
        .iter()
        .filter_map(|(_, def)| match &def.tipo {
            TipoDaVista::Fachada { olhando_para } => Some((
                def.nome.clone(),
                *olhando_para,
                gerar_fachada(projeto, *olhando_para, &ParametrosVista::default()),
            )),
            _ => None,
        })
        .collect()
}

/// O título da fachada (o texto que começa com "FACHADA"), se ela tem um.
fn titulo(vista: &Vista) -> Option<String> {
    vista.documento.modelo.iter().find_map(|e| match &e.forma {
        Forma2D::Texto(t) if t.valor.starts_with("FACHADA") => Some(t.valor.clone()),
        _ => None,
    })
}

/// As folhas de fachada do projeto: (id, nome).
fn folhas_de_fachada(projeto: &Projeto) -> Vec<(Id<Prancha>, String)> {
    projeto
        .pranchas()
        .iter()
        .filter(|(_, p)| p.nome.starts_with("Fachada "))
        .map(|(id, p)| (id, p.nome.clone()))
        .collect()
}

/// A folha "Fachada Norte" do projeto.
fn folha_norte(projeto: &Projeto) -> Id<Prancha> {
    projeto
        .pranchas()
        .iter()
        .find(|(_, p)| p.nome == "Fachada Norte")
        .map(|(id, _)| id)
        .expect("folha Fachada Norte")
}

/// A vista de fachada que a folha mostra (a que a janela da folha aponta).
fn vista_da_folha(projeto: &Projeto, prancha: Id<Prancha>) -> Id<DefinicaoDeVista> {
    projeto
        .desenhos()
        .iter()
        .find(|(_, d)| d.dono == DonoDesenho::Prancha { prancha })
        .and_then(|(_, d)| {
            d.documento
                .folhas
                .iter()
                .flat_map(|f| f.entidades.iter())
                .find_map(|e| match &e.forma {
                    Forma2D::Janela(j) => j.vista,
                    _ => None,
                })
        })
        .expect("vista da folha")
}

/// O olhar da vista de fachada.
fn olhar_da_vista(projeto: &Projeto, vista: Id<DefinicaoDeVista>) -> DirecaoCardeal {
    match &projeto.vistas().obter(vista).expect("vista").tipo {
        TipoDaVista::Fachada { olhando_para } => *olhando_para,
        _ => panic!("a vista não é de fachada"),
    }
}

/// Os avisos de nome antigo (as três frases), na ordem em que saem.
fn avisos_de_nome(avisos: &[String]) -> Vec<String> {
    avisos
        .iter()
        .filter(|a| a.contains("usa o nome antigo") || a.contains("agora mostra o lado"))
        .cloned()
        .collect()
}

/// Põe as fachadas com o olhar antigo: troca o olhar de cada uma e deixa o nome como está.
fn virar_antigas(projeto: &mut Projeto) {
    let antigas: Vec<(Id<DefinicaoDeVista>, DirecaoCardeal)> = projeto
        .vistas()
        .iter()
        .filter_map(|(id, def)| match &def.tipo {
            TipoDaVista::Fachada { olhando_para } => Some((id, *olhando_para)),
            _ => None,
        })
        .collect();
    projeto
        .transacao("olhar antigo das fachadas", |tx| {
            for (id, olhar) in &antigas {
                tx.alterar(*id, |d: &mut DefinicaoDeVista| {
                    d.tipo = TipoDaVista::Fachada {
                        olhando_para: oposto(*olhar),
                    };
                })?;
            }
            Ok(())
        })
        .expect("trocar o olhar à mão");
}

/// Muda a vista à mão (nome e/ou olhar) e a marca como editada (com um desenho livre por cima).
fn editar_vista(
    projeto: &mut Projeto,
    vista: Id<DefinicaoDeVista>,
    nome: Option<&str>,
    olhar: Option<DirecaoCardeal>,
) {
    projeto
        .transacao("editar a vista à mão", |tx| {
            tx.alterar(vista, |d: &mut DefinicaoDeVista| {
                if let Some(n) = nome {
                    d.nome = n.to_owned();
                }
                if let Some(o) = olhar {
                    d.tipo = TipoDaVista::Fachada { olhando_para: o };
                }
            })?;
            tx.inserir(Desenho2D {
                dono: DonoDesenho::Vista { vista },
                nome: "Anotação".into(),
                documento: Documento2D::default(),
                origem: OrigemDesenho::default(),
            });
            Ok(())
        })
        .expect("editar a vista à mão");
}

/// Renomeia a folha à mão.
fn renomear_folha(projeto: &mut Projeto, prancha: Id<Prancha>, nome: &str) {
    projeto
        .transacao("renomear a folha à mão", |tx| {
            tx.alterar(prancha, |p: &mut Prancha| p.nome = nome.to_owned())?;
            Ok(())
        })
        .expect("renomear a folha");
}

/// Escreve um campo do carimbo da folha à mão.
fn escrever_no_carimbo(projeto: &mut Projeto, prancha: Id<Prancha>, campo: &str, valor: &str) {
    projeto
        .transacao("escrever no carimbo à mão", |tx| {
            tx.alterar(prancha, |p: &mut Prancha| {
                p.carimbo.campos.insert(campo.to_owned(), valor.to_owned());
            })?;
            Ok(())
        })
        .expect("escrever no carimbo");
}

/// Muda a revisão do carimbo da folha à mão.
fn mudar_revisao(projeto: &mut Projeto, prancha: Id<Prancha>) {
    projeto
        .transacao("revisão à mão", |tx| {
            tx.alterar(prancha, |p: &mut Prancha| {
                p.carimbo.revisao = "R01".to_owned()
            })?;
            Ok(())
        })
        .expect("mudar a revisão");
}

/// Tira a folha do caderno (sem a origem do caderno no carimbo): ela passa a ser feita à mão.
fn tirar_do_caderno(projeto: &mut Projeto, prancha: Id<Prancha>) {
    projeto
        .transacao("folha feita à mão", |tx| {
            tx.alterar(prancha, |p: &mut Prancha| p.carimbo.campos.clear())?;
            Ok(())
        })
        .expect("tirar a folha do caderno");
}

#[test]
fn nome_da_fachada_e_a_direcao_oposta_ao_olhar() {
    assert_eq!(nome_da_fachada(DirecaoCardeal::Sul), "Norte");
    assert_eq!(nome_da_fachada(DirecaoCardeal::Norte), "Sul");
    assert_eq!(nome_da_fachada(DirecaoCardeal::Oeste), "Leste");
    assert_eq!(nome_da_fachada(DirecaoCardeal::Leste), "Oeste");
}

#[test]
fn folha_norte_mostra_a_porta_e_a_sul_nao_e_o_titulo_segue_o_nome() {
    let projeto = caderno_gerado();
    let fs = fachadas(&projeto);
    assert_eq!(fs.len(), 4, "quatro fachadas");
    for (nome, olhar, vista) in &fs {
        let lado = nome.strip_prefix("Fachada ").expect("nome de fachada");
        assert_eq!(lado, nome_da_fachada(*olhar), "{nome} olha para {olhar:?}");
        // Só a folha "Fachada Norte" (olhar para o sul) vê a porta da parede norte.
        let portas = if nome == "Fachada Norte" { 1 } else { 0 };
        assert_eq!(vista.aberturas, portas, "portas na folha {nome}");
        assert_eq!(
            titulo(vista),
            Some(format!("FACHADA {}", lado.to_uppercase())),
            "título da folha {nome}"
        );
    }
    // Em cada folha, a vista da janela tem o mesmo nome da folha.
    for (id, nome) in folhas_de_fachada(&projeto) {
        let vista = vista_da_folha(&projeto, id);
        assert_eq!(
            projeto.vistas().obter(vista).expect("vista").nome,
            nome,
            "vista da folha {nome}"
        );
    }
}

#[test]
fn regerar_a_partir_de_nomes_antigos_deixa_quatro_fachadas_com_os_nomes_certos() {
    let mut projeto = caderno_gerado();
    virar_antigas(&mut projeto);
    // Caderno antigo, sem edição: a regeneração não avisa nome nenhum.
    let res = regerar(&mut projeto);
    assert_eq!(avisos_de_nome(&res.avisos), Vec::<String>::new());

    let fs = fachadas(&projeto);
    assert_eq!(fs.len(), 4, "quatro vistas de fachada, sem órfã");
    for (nome, olhar, _) in &fs {
        assert_eq!(
            nome,
            &format!("Fachada {}", nome_da_fachada(*olhar)),
            "nome certo para o olhar {olhar:?}"
        );
    }
    let folhas = folhas_de_fachada(&projeto);
    assert_eq!(folhas.len(), 4, "quatro folhas de fachada, sem repetida");
    for (id, nome) in folhas {
        let vista = vista_da_folha(&projeto, id);
        assert_eq!(
            projeto.vistas().obter(vista).expect("vista").nome,
            nome,
            "vista da folha {nome}"
        );
    }
}

#[test]
fn folha_editada_com_nome_antigo_mantem_a_folha_e_avisa_uma_vez() {
    let mut projeto = caderno_gerado();
    let antiga = folha_norte(&projeto);
    let vista = vista_da_folha(&projeto, antiga);
    // A vista olha para o norte (nome antigo) e a folha é editada à mão.
    editar_vista(&mut projeto, vista, None, Some(DirecaoCardeal::Norte));
    let res = regerar(&mut projeto);
    assert_eq!(avisos_de_nome(&res.avisos), vec![AVISO_FOLHA.to_owned()]);

    // A folha editada fica, com o mesmo nome e a vista olhando para o norte.
    assert!(
        projeto.pranchas().obter(antiga).is_some(),
        "folha editada continua"
    );
    assert_eq!(
        olhar_da_vista(&projeto, vista_da_folha(&projeto, antiga)),
        DirecaoCardeal::Norte
    );
    // A folha nova, de outro Id, com o mesmo nome, olha para o sul.
    let novas: Vec<Id<Prancha>> = folhas_de_fachada(&projeto)
        .into_iter()
        .filter(|(id, nome)| *id != antiga && nome == "Fachada Norte")
        .map(|(id, _)| id)
        .collect();
    assert_eq!(novas.len(), 1, "uma folha nova Fachada Norte");
    assert_eq!(
        olhar_da_vista(&projeto, vista_da_folha(&projeto, novas[0])),
        DirecaoCardeal::Sul
    );
}

#[test]
fn renomear_so_a_folha_avisa_a_frase_da_vista_uma_vez() {
    let mut projeto = caderno_gerado();
    let antiga = folha_norte(&projeto);
    let vista = vista_da_folha(&projeto, antiga);
    editar_vista(&mut projeto, vista, None, Some(DirecaoCardeal::Norte));
    renomear_folha(&mut projeto, antiga, "Fachada Sul");
    let res = regerar(&mut projeto);
    assert_eq!(avisos_de_nome(&res.avisos), vec![AVISO_VISTA.to_owned()]);
}

#[test]
fn renomear_folha_e_vista_nao_avisa() {
    let mut projeto = caderno_gerado();
    let antiga = folha_norte(&projeto);
    let vista = vista_da_folha(&projeto, antiga);
    editar_vista(
        &mut projeto,
        vista,
        Some("Fachada Sul"),
        Some(DirecaoCardeal::Norte),
    );
    renomear_folha(&mut projeto, antiga, "Fachada Sul");
    let res = regerar(&mut projeto);
    assert_eq!(avisos_de_nome(&res.avisos), Vec::<String>::new());
}

/// Cria uma vista de fachada nova no projeto e devolve o Id dela.
fn criar_vista(projeto: &mut Projeto, nome: &str, olhar: DirecaoCardeal) -> Id<DefinicaoDeVista> {
    let mut criada = None;
    projeto
        .transacao("vista de fachada nova", |tx| {
            criada = Some(tx.inserir(DefinicaoDeVista::nova(
                nome,
                EscalaDaVista::PADRAO,
                TipoDaVista::Fachada {
                    olhando_para: olhar,
                },
            )));
            Ok(())
        })
        .expect("criar a vista");
    criada.expect("vista criada")
}

/// Acrescenta à folha uma segunda janela, cópia da janela da folha, apontando para `vista`.
fn acrescentar_janela(projeto: &mut Projeto, prancha: Id<Prancha>, vista: Id<DefinicaoDeVista>) {
    let desenho = projeto
        .desenhos()
        .iter()
        .find(|(_, d)| d.dono == DonoDesenho::Prancha { prancha })
        .map(|(id, _)| id)
        .expect("desenho da folha");
    projeto
        .transacao("segunda janela na folha", |tx| {
            tx.alterar(desenho, |d: &mut Desenho2D| {
                let mut janela = d
                    .documento
                    .folhas
                    .iter()
                    .flat_map(|f| f.entidades.iter())
                    .find_map(|e| match &e.forma {
                        Forma2D::Janela(j) => Some(j.clone()),
                        _ => None,
                    })
                    .expect("janela da folha");
                janela.vista = Some(vista);
                if let Some(f) = d.documento.folhas.first_mut() {
                    f.entidades.push(Entidade2D::nova(Forma2D::Janela(janela)));
                }
            })?;
            Ok(())
        })
        .expect("acrescentar a janela");
}

#[test]
fn folha_norte_certa_com_segunda_janela_para_vista_sul_nao_avisa() {
    let mut projeto = caderno_gerado();
    let antiga = folha_norte(&projeto);
    // A folha segue "Fachada Norte" e certa (a primeira janela olha para o sul). A pessoa acrescenta, ao lado,
    // uma segunda janela para a vista "Fachada Sul" (olhar norte): a folha fica editada e não avisa.
    let segunda = criar_vista(&mut projeto, "Fachada Sul", DirecaoCardeal::Norte);
    acrescentar_janela(&mut projeto, antiga, segunda);
    let res = regerar(&mut projeto);
    assert_eq!(avisos_de_nome(&res.avisos), Vec::<String>::new());
    assert!(
        projeto.pranchas().obter(antiga).is_some(),
        "a folha editada fica"
    );
    assert_eq!(
        olhar_da_vista(&projeto, vista_da_folha(&projeto, antiga)),
        DirecaoCardeal::Sul,
        "a janela certa continua a primeira"
    );
}

#[test]
fn folha_norte_com_vista_trocada_para_sul_avisa_a_folha_uma_vez() {
    let mut projeto = caderno_gerado();
    let antiga = folha_norte(&projeto);
    let vista = vista_da_folha(&projeto, antiga);
    // A pessoa troca a vista da folha: agora a folha "Fachada Norte" só mostra o sul, e o aviso é devido.
    editar_vista(
        &mut projeto,
        vista,
        Some("Fachada Sul"),
        Some(DirecaoCardeal::Norte),
    );
    let res = regerar(&mut projeto);
    assert_eq!(avisos_de_nome(&res.avisos), vec![AVISO_FOLHA.to_owned()]);
}

#[test]
fn carimbo_editado_na_antiga_vai_para_a_folha_nova_e_avisa_uma_vez() {
    let mut projeto = caderno_gerado();
    let antiga = folha_norte(&projeto);
    let vista = vista_da_folha(&projeto, antiga);
    // Só o olhar antigo e os campos do carimbo: a folha não fica editada, sai e nasce outra.
    projeto
        .transacao("olhar antigo da vista", |tx| {
            tx.alterar(vista, |d: &mut DefinicaoDeVista| {
                d.tipo = TipoDaVista::Fachada {
                    olhando_para: DirecaoCardeal::Norte,
                };
            })?;
            Ok(())
        })
        .expect("trocar o olhar");
    escrever_no_carimbo(&mut projeto, antiga, "OBSERVACOES", "Conferir medidas");
    mudar_revisao(&mut projeto, antiga);
    let res = regerar(&mut projeto);
    assert_eq!(avisos_de_nome(&res.avisos), vec![AVISO_CARIMBO.to_owned()]);

    // A folha sem edição de desenho sai e nasce outra de mesmo nome (o caderno reaproveita o Id pelo nome).
    let nomes_norte = folhas_de_fachada(&projeto)
        .into_iter()
        .filter(|(_, nome)| nome == "Fachada Norte")
        .count();
    assert_eq!(nomes_norte, 1, "uma só folha Fachada Norte");
    let nova = folha_norte(&projeto);
    let carimbo = &projeto.pranchas().obter(nova).expect("folha nova").carimbo;
    assert_eq!(
        carimbo.campos.get("OBSERVACOES").map(String::as_str),
        Some("Conferir medidas")
    );
    assert_eq!(carimbo.revisao, "R01");
}

#[test]
fn folha_feita_a_mao_fora_do_caderno_com_vista_antiga_nao_avisa() {
    let mut projeto = caderno_gerado();
    let antiga = folha_norte(&projeto);
    let vista = vista_da_folha(&projeto, antiga);
    editar_vista(&mut projeto, vista, None, Some(DirecaoCardeal::Norte));
    tirar_do_caderno(&mut projeto, antiga);
    let res = regerar(&mut projeto);
    assert_eq!(avisos_de_nome(&res.avisos), Vec::<String>::new());
}
