//! Nome da fachada (contrato A7): a folha "Fachada Norte" mostra o lado norte, o que quem olha para o sul vê.
//! Casa de um cômodo, com uma porta só na parede norte (y = 4000).

use cad2d::caderno::{OpcoesDoCaderno, aplicar, gerar};
use cad2d::vistas::{ParametrosVista, Vista, gerar_fachada, nome_da_fachada};
use modelo::{
    Abertura, Ambiente, Comodo, DefinicaoDeVista, Desenho2D, DirecaoCardeal, Documento2D,
    DonoDesenho, Fase, Forma2D, Id, LadoReferencia, Nivel, OrigemDesenho, Parede, PontoPlanta,
    Projeto, TipoAbertura, TipoDaVista,
};

/// O aviso exato da folha editada à mão com o nome antigo (o lado do olhar antigo é o sul).
const AVISO_NOME_ANTIGO: &str = "A folha «Fachada Norte», editada à mão, usa o nome antigo: ela mostra o lado sul. Confira o nome dela.";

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

#[test]
fn nome_da_fachada_e_a_direcao_oposta_ao_olhar() {
    assert_eq!(nome_da_fachada(DirecaoCardeal::Sul), "Norte");
    assert_eq!(nome_da_fachada(DirecaoCardeal::Norte), "Sul");
    assert_eq!(nome_da_fachada(DirecaoCardeal::Oeste), "Leste");
    assert_eq!(nome_da_fachada(DirecaoCardeal::Leste), "Oeste");
}

#[test]
fn folha_norte_mostra_a_porta_e_a_sul_nao_e_o_titulo_segue_o_nome() {
    let mut projeto = casa_com_porta_no_norte();
    let plano = gerar(&projeto, &OpcoesDoCaderno::default());
    aplicar(&mut projeto, &plano).expect("aplicar o caderno");
    let fs = fachadas(&projeto);
    assert_eq!(
        fs.len(),
        4,
        "quatro fachadas: {:?}",
        fs.iter().map(|f| &f.0).collect::<Vec<_>>()
    );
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
}

#[test]
fn regerar_a_partir_de_nomes_antigos_deixa_quatro_fachadas_com_os_nomes_certos() {
    let mut projeto = casa_com_porta_no_norte();
    let plano = gerar(&projeto, &OpcoesDoCaderno::default());
    aplicar(&mut projeto, &plano).expect("aplicar o caderno");
    // O programa antigo gravava "Fachada Norte" com o olhar para o norte: troca o olhar de cada fachada e
    // deixa o nome como está.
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
    let plano = gerar(&projeto, &OpcoesDoCaderno::default());
    aplicar(&mut projeto, &plano).expect("regenerar o caderno");

    let fs = fachadas(&projeto);
    assert_eq!(fs.len(), 4, "quatro vistas de fachada, sem órfã");
    for (nome, olhar, _) in &fs {
        assert_eq!(
            nome,
            &format!("Fachada {}", nome_da_fachada(*olhar)),
            "nome certo para o olhar {olhar:?}"
        );
    }
    let folhas = projeto
        .pranchas()
        .iter()
        .filter(|(_, p)| p.nome.starts_with("Fachada "))
        .count();
    assert_eq!(folhas, 4, "quatro folhas de fachada, sem repetida");
}

#[test]
fn folha_editada_com_nome_antigo_avisa_uma_vez_e_mantem_o_nome() {
    let mut projeto = casa_com_porta_no_norte();
    let plano = gerar(&projeto, &OpcoesDoCaderno::default());
    aplicar(&mut projeto, &plano).expect("aplicar o caderno");
    // A folha "Fachada Norte" fica com o olhar antigo (norte) e a pessoa desenha por cima da vista (desenho
    // livre): a folha deixa de ser igual ao que o caderno gerou, então é preservada.
    let vista = projeto
        .vistas()
        .iter()
        .find(|(_, d)| d.nome == "Fachada Norte")
        .map(|(id, _)| id)
        .expect("vista Fachada Norte");
    projeto
        .transacao("olhar antigo e folha editada", |tx| {
            tx.alterar(vista, |d: &mut DefinicaoDeVista| {
                d.tipo = TipoDaVista::Fachada {
                    olhando_para: DirecaoCardeal::Norte,
                };
            })?;
            tx.inserir(Desenho2D {
                dono: DonoDesenho::Vista { vista },
                nome: "Anotação".into(),
                documento: Documento2D::default(),
                origem: OrigemDesenho::default(),
            });
            Ok(())
        })
        .expect("editar a folha à mão");
    let plano = gerar(&projeto, &OpcoesDoCaderno::default());
    let res = aplicar(&mut projeto, &plano).expect("regenerar o caderno");
    let vezes = res
        .avisos
        .iter()
        .filter(|a| a.as_str() == AVISO_NOME_ANTIGO)
        .count();
    assert_eq!(vezes, 1, "o aviso exato, uma vez: {:?}", res.avisos);
    assert!(
        projeto
            .pranchas()
            .iter()
            .any(|(_, p)| p.nome == "Fachada Norte"),
        "o nome da folha editada não muda"
    );
}
