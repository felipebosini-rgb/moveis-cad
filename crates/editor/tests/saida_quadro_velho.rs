//! Quadros velhos na saída (contrato A6): a exportação lista o quadro desatualizado da folha exportada
//! e as pendências do caderno que citam a folha, antes dos demais avisos. Casa do briefing D7, a mesma
//! de `cad2d/tests/comum/casa_d7.rs`.

#[path = "../../cad2d/tests/comum/casa_d7.rs"]
mod casa_d7;

use cad2d::caderno::{
    DadosDoCarimboDoCaderno, OpcoesDoCaderno, OpcoesDoCadernoDosMoveis, QuadroDoCaderno,
    SelecaoDeMoveis, TipoDeCaderno, TipoDePendencia, aplicar, aplicar_caderno_dos_moveis, gerar,
    gerar_caderno_dos_moveis, pendencias_do_caderno, quadros_velhos,
};
use cad2d::prancha::{CacheDeVistas, IdentidadeDoProjeto, VersaoDoModelo};
use editor::Sessao;
use editor::prancha::saida::preparar_impressao;
use editor::prancha::saida::{
    ComoSai, OrigemDoAviso, PedidoDeExportacao, Quais, gerar_dxfs, gerar_pdfs,
};
use modelo::{
    Abertura, Ambiente, Chapa, Comodo, Fase, Forro, Id, LadoReferencia, Medida, Nivel, Parede,
    Piso, PontoPlanta, Prancha, Projeto, TipoAbertura,
};

/// A casa com o caderno da arquitetura gerado e aplicado.
fn casa_com_caderno() -> Projeto {
    let mut casa = casa_d7::montar_casa_d7_completa();
    let plano = gerar(&casa.projeto, &OpcoesDoCaderno::default());
    aplicar(&mut casa.projeto, &plano).expect("aplicar o caderno da arquitetura");
    casa.projeto
}

fn pedido(quais: Quais) -> PedidoDeExportacao {
    PedidoDeExportacao {
        quais,
        como: ComoSai::UmPorPrancha,
        hoje: "2026-12-29".into(),
    }
}

/// Muda a porta de 900 mm para 1000 mm, sem gerar o caderno de novo.
fn mudar_porta(projeto: &mut Projeto) {
    let porta: Id<Abertura> = projeto
        .aberturas()
        .iter()
        .find(|(_, a)| a.tipo == TipoAbertura::Porta && a.largura == 900.0)
        .map(|(id, _)| id)
        .expect("a casa-teste tem a porta de 900 mm");
    projeto
        .transacao("mudar a porta", |tx| {
            tx.alterar(porta, |a: &mut Abertura| a.largura = 1000.0)
        })
        .expect("alterar a porta");
}

#[test]
fn caderno_em_dia_nao_avisa_quadro_velho() {
    let projeto = casa_com_caderno();
    let saida = gerar_dxfs(&projeto, &pedido(Quais::Todas)).expect("exportar");
    assert!(
        !saida
            .avisos
            .iter()
            .any(|a| a.mensagem.contains("desatualizado")),
        "caderno em dia não tem quadro velho na saída: {:?}",
        saida.avisos
    );
}

#[test]
fn porta_mudada_lista_a_mensagem_exata_antes_dos_demais_avisos() {
    let mut projeto = casa_com_caderno();
    mudar_porta(&mut projeto);
    let velho = quadros_velhos(&projeto)
        .into_iter()
        .find(|q| q.quadro == QuadroDoCaderno::Esquadrias)
        .expect("o quadro de esquadrias está velho");
    let saida = gerar_dxfs(&projeto, &pedido(Quais::Todas)).expect("exportar");
    let primeiro = saida.avisos.first().expect("há aviso");
    assert_eq!(primeiro.origem, OrigemDoAviso::Caderno);
    assert_eq!(primeiro.mensagem, velho.mensagem());
    assert_eq!(primeiro.prancha, Some(velho.prancha));
}

#[test]
fn exportar_so_as_folhas_sem_quadro_velho_nao_avisa_quadro() {
    let mut projeto = casa_com_caderno();
    mudar_porta(&mut projeto);
    let velho: Id<Prancha> = quadros_velhos(&projeto)[0].prancha;
    let outra: Id<Prancha> = projeto
        .vista()
        .pranchas_em_ordem()
        .into_iter()
        .map(|(id, _)| id)
        .find(|id| *id != velho)
        .expect("a casa tem outra prancha");
    let saida = gerar_dxfs(&projeto, &pedido(Quais::Marcadas(vec![outra]))).expect("exportar");
    assert!(
        !saida
            .avisos
            .iter()
            .any(|a| a.mensagem.contains("desatualizado")),
        "a folha exportada não é a velha: {:?}",
        saida.avisos
    );
}

#[test]
fn folha_sem_pendencia_citada_sai_com_a_frase_de_outras_folhas() {
    let projeto = casa_com_caderno();
    let pendencias = pendencias_do_caderno(&projeto, TipoDeCaderno::Arquitetura);
    assert!(
        !pendencias.is_empty(),
        "a casa tem pendências da arquitetura"
    );
    let nao_citada: Id<Prancha> = projeto
        .vista()
        .pranchas_em_ordem()
        .into_iter()
        .find(|(_, p)| {
            cad2d::caderno::caderno_da_prancha(&p.carimbo) == Some(TipoDeCaderno::Arquitetura)
                && !pendencias
                    .iter()
                    .any(|pd| pd.prancha.split(", ").any(|n| n == p.nome))
        })
        .map(|(id, _)| id)
        .expect("há uma folha da arquitetura que nenhuma pendência cita");
    let saida = gerar_dxfs(&projeto, &pedido(Quais::Marcadas(vec![nao_citada]))).expect("exportar");
    // No DXF não há selo: a frase termina em "em outras folhas.".
    let total = pendencias.len();
    let esperado = if total == 1 {
        "O caderno da arquitetura tem 1 pendência em outras folhas.".to_owned()
    } else {
        format!("O caderno da arquitetura tem {total} pendências em outras folhas.")
    };
    assert!(
        saida
            .avisos
            .iter()
            .any(|a| a.origem == OrigemDoAviso::Caderno && a.mensagem == esperado),
        "{esperado}: {:?}",
        saida.avisos
    );
    assert!(
        !saida
            .avisos
            .iter()
            .any(|a| a.mensagem.contains("por isso estas saem com CONFERIR")),
        "o DXF não tem selo"
    );
}

/// Um retângulo de cômodo com origem em `(x0, y0)`, de `w` por `d` mm.
fn retangulo(x0: f64, y0: f64, w: f64, d: f64) -> Vec<PontoPlanta> {
    vec![
        PontoPlanta::novo(x0, y0),
        PontoPlanta::novo(x0 + w, y0),
        PontoPlanta::novo(x0 + w, y0 + d),
        PontoPlanta::novo(x0, y0 + d),
    ]
}

/// Projeto mínimo montado à mão, sem pendência: um nível, um ambiente, quatro paredes de 4000 x 3000 mm,
/// uma porta de 900 x 2100 mm na parede sul e o cômodo "Sala" com piso e forro preenchidos. Mais
/// `extras` cômodos sem piso nem forro (para testar a lista longa de pendências).
fn projeto_minimo(extras: usize) -> Projeto {
    let mut p = Projeto::novo("Projeto mínimo");
    p.transacao("montar o projeto mínimo", |tx| {
        let nivel = tx.inserir(Nivel {
            nome: "Térreo".into(),
            elevacao: 0.0,
            pe_direito: 3000.0,
            ordem: 0,
            etiquetas: vec![],
        });
        let amb = tx.inserir(Ambiente {
            nome: "Pavimento".into(),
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
        let sul = tx.inserir(parede((0.0, 0.0), (4000.0, 0.0)));
        tx.inserir(parede((4000.0, 0.0), (4000.0, 3000.0)));
        tx.inserir(parede((4000.0, 3000.0), (0.0, 3000.0)));
        tx.inserir(parede((0.0, 3000.0), (0.0, 0.0)));
        tx.inserir(Abertura {
            parede: sul,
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
        let sala = tx.inserir(Comodo {
            nome: "Sala".into(),
            nivel,
            ambiente: Some(amb),
            contorno: retangulo(0.0, 0.0, 4000.0, 3000.0),
            pe_direito: None,
            etiquetas: vec![],
            medidas_travadas: Vec::new(),
        });
        tx.inserir(Piso {
            comodo: sala,
            acabamento: "Porcelanato 90x90".into(),
            material: None,
            espessura: 15.0,
            contorno: None,
            fase: Fase::Existente,
            etiquetas: vec![],
        });
        tx.inserir(Forro {
            comodo: sala,
            acabamento: "Gesso liso".into(),
            material: None,
            altura: 2600.0,
            espessura: 20.0,
            contorno: None,
            fase: Fase::Existente,
            etiquetas: vec![],
        });
        for i in 0..extras {
            tx.inserir(Comodo {
                nome: format!("Cômodo {}", i + 1),
                nivel,
                ambiente: Some(amb),
                contorno: retangulo(5000.0 + 1000.0 * i as f64, 0.0, 800.0, 800.0),
                pe_direito: None,
                etiquetas: vec![],
                medidas_travadas: Vec::new(),
            });
        }
        Ok::<(), modelo::Erro>(())
    })
    .expect("montar o projeto mínimo");
    p
}

fn casa_com_arquitetura_aplicada() -> Projeto {
    let mut casa = casa_d7::montar_casa_d7_completa();
    let plano = gerar(&casa.projeto, &OpcoesDoCaderno::default());
    aplicar(&mut casa.projeto, &plano).expect("aplicar o caderno da arquitetura");
    casa.projeto
}

#[test]
fn mais_de_vinte_pendencias_resumem_o_resto_com_a_frase_exata() {
    let mut p = projeto_minimo(21);
    let plano = gerar(&p, &OpcoesDoCaderno::default());
    aplicar(&mut p, &plano).expect("aplicar");
    let total = pendencias_do_caderno(&p, TipoDeCaderno::Arquitetura).len();
    assert!(total > 20, "mais de 20 pendências: {total}");
    let saida = gerar_dxfs(&p, &pedido(Quais::Todas)).expect("exportar");
    let listadas = saida
        .avisos
        .iter()
        .filter(|a| a.origem == OrigemDoAviso::Caderno && a.mensagem.starts_with("Prancha «"))
        .count();
    assert_eq!(listadas, 20, "vinte pendências listadas");
    let resto = total - 20;
    let esperado = if resto == 1 {
        "E mais 1 pendência do caderno da arquitetura.".to_owned()
    } else {
        format!("E mais {resto} pendências do caderno da arquitetura.")
    };
    assert!(
        saida.avisos.iter().any(|a| a.mensagem == esperado),
        "{esperado}: {:?}",
        saida.avisos.iter().map(|a| &a.mensagem).collect::<Vec<_>>()
    );
}

/// Muda o balcão da casa de 1800 mm para 600 mm de largura, sem gerar o caderno dos móveis de novo.
fn balcao_para_600(projeto: &mut Projeto) {
    let balcao: Id<modelo::Movel> = projeto
        .moveis()
        .iter()
        .find(|(_, m)| m.nome == "Balcão")
        .map(|(id, _)| id)
        .expect("a casa-teste tem o Balcão");
    let chapas: Vec<Id<Chapa>> = projeto
        .chapas_do_movel(balcao)
        .filter(|(_, c)| c.comprimento.mm() == 1800.0)
        .map(|(id, _)| id)
        .collect();
    projeto
        .transacao("balcão para 600", |tx| {
            for id in &chapas {
                tx.alterar(*id, |c: &mut Chapa| {
                    c.comprimento = Medida::de_mm(600.0).expect("medida")
                })?;
            }
            Ok::<(), modelo::Erro>(())
        })
        .expect("mudar o balcão");
}

#[test]
fn movel_mudado_avisa_o_indice_no_pdf() {
    let mut casa = casa_d7::montar_casa_d7_completa();
    let op = OpcoesDoCadernoDosMoveis::default();
    let pl = gerar_caderno_dos_moveis(
        &casa.projeto,
        &op,
        &SelecaoDeMoveis::Todos,
        &DadosDoCarimboDoCaderno::default(),
    );
    aplicar_caderno_dos_moveis(&mut casa.projeto, &pl).expect("aplicar o caderno dos móveis");
    balcao_para_600(&mut casa.projeto);
    let saida = gerar_pdfs(
        &casa.projeto,
        VersaoDoModelo::nova(IdentidadeDoProjeto::de_numero(1), 1),
        &mut CacheDeVistas::novo(),
        &[],
        &pedido(Quais::Todas),
        None,
    )
    .expect("pdf");
    assert!(
        saida
            .avisos
            .iter()
            .any(|a| a.origem == OrigemDoAviso::Caderno
                && a.mensagem
                    .starts_with("Índice dos móveis desatualizado na prancha «")
                && a.mensagem.ends_with("»: gere o caderno de novo.")),
        "{:?}",
        saida.avisos.iter().map(|a| &a.mensagem).collect::<Vec<_>>()
    );
    assert!(
        saida.avisos.iter().any(|a| a.mensagem.contains("Balcão")),
        "a pendência do móvel cita o balcão: {:?}",
        saida.avisos.iter().map(|a| &a.mensagem).collect::<Vec<_>>()
    );
}

#[test]
fn painel_a_definir_mostra_o_quadro_velho_e_so_com_ele() {
    let em_dia = Sessao::com_projeto(casa_com_arquitetura_aplicada());
    assert!(
        !em_dia
            .linhas_a_definir()
            .iter()
            .any(|l| l.pendencia.tipo == TipoDePendencia::QuadroDesatualizado),
        "caderno em dia: nenhuma linha de quadro"
    );
    let mut projeto = casa_com_arquitetura_aplicada();
    mudar_porta(&mut projeto);
    let velho = quadros_velhos(&projeto)
        .into_iter()
        .find(|q| q.quadro == QuadroDoCaderno::Esquadrias)
        .expect("o quadro de esquadrias está velho");
    let sessao = Sessao::com_projeto(projeto);
    let linhas = sessao.linhas_a_definir();
    let linha = linhas
        .iter()
        .find(|l| l.pendencia.tipo == TipoDePendencia::QuadroDesatualizado)
        .expect("linha do quadro velho no painel");
    assert!(linha.pendencia.objeto.is_none());
    assert_eq!(linha.pendencia.campo, "quadro");
    assert_eq!(linha.pendencia.descricao, velho.mensagem());
    assert_eq!(linha.pendencia.prancha, velho.nome_da_prancha);
    assert!(!linha.selecionavel);
}

/// PDF: a frase de "em outras folhas" leva "por isso estas saem com CONFERIR." (o PDF tem selo).
#[test]
fn pdf_de_folha_sem_pendencia_citada_diz_que_sai_com_conferir() {
    let projeto = casa_com_caderno();
    let pendencias = pendencias_do_caderno(&projeto, TipoDeCaderno::Arquitetura);
    let nao_citada = projeto
        .vista()
        .pranchas_em_ordem()
        .into_iter()
        .find(|(_, p)| {
            cad2d::caderno::caderno_da_prancha(&p.carimbo) == Some(TipoDeCaderno::Arquitetura)
                && !pendencias
                    .iter()
                    .any(|pd| pd.prancha.split(", ").any(|n| n == p.nome))
        })
        .map(|(id, _)| id)
        .expect("uma folha da arquitetura que nenhuma pendência cita");
    let total = pendencias.len();
    let esperado = if total == 1 {
        "O caderno da arquitetura tem 1 pendência em outras folhas; por isso estas saem com CONFERIR."
            .to_owned()
    } else {
        format!(
            "O caderno da arquitetura tem {total} pendências em outras folhas; por isso estas saem com CONFERIR."
        )
    };
    let saida = gerar_pdfs(
        &projeto,
        VersaoDoModelo::nova(IdentidadeDoProjeto::de_numero(1), 1),
        &mut CacheDeVistas::novo(),
        &[],
        &pedido(Quais::Marcadas(vec![nao_citada])),
        None,
    )
    .expect("pdf");
    assert!(
        saida
            .avisos
            .iter()
            .any(|a| a.origem == OrigemDoAviso::Caderno && a.mensagem == esperado),
        "{esperado}: {:?}",
        saida.avisos
    );
}

/// PDF: quadro de esquadrias velho sai com a mensagem exata.
#[test]
fn pdf_lista_a_mensagem_exata_do_quadro_de_esquadrias_velho() {
    let mut projeto = casa_com_caderno();
    mudar_porta(&mut projeto);
    let velho = quadros_velhos(&projeto)
        .into_iter()
        .find(|q| q.quadro == QuadroDoCaderno::Esquadrias)
        .expect("o quadro de esquadrias está velho");
    let saida = gerar_pdfs(
        &projeto,
        VersaoDoModelo::nova(IdentidadeDoProjeto::de_numero(1), 1),
        &mut CacheDeVistas::novo(),
        &[],
        &pedido(Quais::Todas),
        None,
    )
    .expect("pdf");
    assert!(
        saida.avisos.iter().any(|a| a.mensagem == velho.mensagem()),
        "{}: {:?}",
        velho.mensagem(),
        saida.avisos.iter().map(|a| &a.mensagem).collect::<Vec<_>>()
    );
}

/// Impressão: `preparar_impressao` devolve a lista de avisos, com o quadro velho da folha impressa.
#[test]
fn impressao_lista_o_quadro_de_esquadrias_velho() {
    let mut projeto = casa_com_caderno();
    mudar_porta(&mut projeto);
    let velho = quadros_velhos(&projeto)
        .into_iter()
        .find(|q| q.quadro == QuadroDoCaderno::Esquadrias)
        .expect("o quadro de esquadrias está velho");
    let imp = preparar_impressao(
        &projeto,
        VersaoDoModelo::nova(IdentidadeDoProjeto::de_numero(1), 1),
        &mut CacheDeVistas::novo(),
        &[],
        velho.prancha,
        "2026-12-29",
        (1, 1),
        None,
    )
    .expect("impressão");
    assert!(
        imp.avisos.iter().any(|a| a.mensagem == velho.mensagem()),
        "{}: {:?}",
        velho.mensagem(),
        imp.avisos.iter().map(|a| &a.mensagem).collect::<Vec<_>>()
    );
}

/// Grava o projeto num `.axarq` numa pasta temporária e o reabre, como o programa faz ao salvar e abrir.
fn gravar_e_reabrir(projeto: &Projeto) -> Projeto {
    let pasta = std::env::temp_dir().join(format!(
        "axiordos-a6b-{}-{}",
        std::process::id(),
        modelo::Uuid::new_v4().simple()
    ));
    std::fs::create_dir_all(&pasta).expect("pasta temporária");
    let caminho = pasta.join("obra.axarq");
    let mut doc =
        arquivo::Documento::novo(projeto, arquivo::Configuracao::padrao()).expect("doc novo");
    doc.salvar_como(&caminho, projeto).expect("salvar");
    doc.fechar().expect("fechar o documento que gravou");
    let aberto = match arquivo::Documento::abrir(&caminho, arquivo::Configuracao::padrao())
        .expect("abrir")
    {
        arquivo::Abertura::Aberto(a) => a,
        _ => panic!("esperava Abertura::Aberto"),
    };
    let reaberto = aberto.projeto;
    aberto
        .documento
        .fechar()
        .expect("fechar o documento aberto");
    let _ = std::fs::remove_dir_all(&pasta);
    reaberto
}

/// A6b, item 6: o caderno gravado e reaberto não acusa quadro velho; mudando a porta depois de reabrir, acusa.
#[test]
fn caderno_gravado_e_reaberto_nao_acusa_quadro_velho() {
    let projeto = casa_com_caderno();
    assert!(quadros_velhos(&projeto).is_empty(), "logo depois de gerar");
    let mut reaberto = gravar_e_reabrir(&projeto);
    assert!(
        quadros_velhos(&reaberto).is_empty(),
        "gravado e reaberto: {:?}",
        quadros_velhos(&reaberto)
    );
    mudar_porta(&mut reaberto);
    let velhos = quadros_velhos(&reaberto);
    assert!(
        velhos
            .iter()
            .any(|q| q.quadro == QuadroDoCaderno::Esquadrias),
        "porta mudada depois de reabrir: {velhos:?}"
    );
}
