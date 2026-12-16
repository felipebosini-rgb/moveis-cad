//! Etapa 6D (parte 1): aplicar o carimbo importado de um DXF na prancha, em um passo do desfazer, e
//! exportar o DXF da prancha com ele. O carimbo sai do próprio gravador de DXF do programa (um
//! bloco da empresa com ATTDEFs de etiquetas "do jeito do escritório": `OBRA`, `Proprietário`...) e
//! volta pelo importador, como o usuário faria com o arquivo dele.

use cad2d::dxf::{gravar_dxf, ler_dxf};
use cad2d::exibicao::FormaPrimitiva;
use cad2d::prancha::{
    CacheDeVistas, DestinoDoCampo, IdentidadeDoProjeto, OpcoesDaImportacao, OpcoesDaPrancha,
    PacoteDoCarimbo, VersaoDoModelo, importar_carimbo_dxf, montar_prancha,
};
use editor::planta::Mundo;
use editor::prancha::operacoes::{
    self, EscopoDoCarimbo, aplicar_carimbo_importado, voltar_ao_carimbo_padrao,
};
use editor::prancha::saida::{ComoSai, OrigemDoAviso, PedidoDeExportacao, Quais, gerar_dxfs};
use modelo::{
    Bloco, CampoAutomatico, DefinicaoAtributo, Documento2D, Entidade2D, Forma2D, FormatoDaPrancha,
    Historico, Id, Insercao, Linha, ModeloDoCarimbo, Prancha, Projeto, Texto, Vetor3D,
};

fn linha(x0: f64, y0: f64, x1: f64, y1: f64) -> Entidade2D {
    let mut e = Entidade2D::nova(Forma2D::Linha(Linha {
        inicio: Vetor3D::novo(x0, y0, 0.0),
        fim: Vetor3D::novo(x1, y1, 0.0),
    }));
    e.comuns.camada = "CARIMBO".into();
    e
}

fn attdef(etiqueta: &str, y: f64) -> Entidade2D {
    let mut e = Entidade2D::nova(Forma2D::DefinicaoAtributo(DefinicaoAtributo {
        texto: Texto {
            posicao: Vetor3D::novo(5.0, y, 0.0),
            ponto_alinhamento: Vetor3D::novo(5.0, y, 0.0),
            altura: 3.5,
            valor: "?".into(),
            ..Texto::default()
        },
        etiqueta: etiqueta.to_owned(),
        opcoes: 0,
        pergunta: etiqueta.to_owned(),
    }));
    e.comuns.camada = "CARIMBO".into();
    e
}

/// O carimbo da empresa (175 x 80 mm, com um logo aninhado) como DXF, e o pacote importado dele.
fn carimbo_da_empresa() -> (PacoteDoCarimbo, Vec<DestinoDoCampo>) {
    let mut doc = Documento2D::novo();
    let mut c = modelo::Camada::nova("CARIMBO");
    c.cor = 3;
    doc.camadas.push(c);
    let mut logo = Bloco::novo("LOGO");
    logo.entidades.push(linha(0.0, 0.0, 20.0, 10.0));
    doc.blocos.push(logo);
    let mut b = Bloco::novo("CARIMBO-EMPRESA");
    b.entidades.extend([
        linha(0.0, 0.0, 175.0, 0.0),
        linha(175.0, 0.0, 175.0, 80.0),
        linha(175.0, 80.0, 0.0, 80.0),
        linha(0.0, 80.0, 0.0, 0.0),
        Entidade2D::nova(Forma2D::Insercao(Insercao {
            nome_bloco: "LOGO".into(),
            posicao: Vetor3D::novo(150.0, 60.0, 0.0),
            ..Insercao::default()
        })),
        attdef("OBRA", 70.0),
        attdef("Proprietário", 60.0),
        attdef("DESENHISTA", 50.0),
        attdef("TITULO", 40.0),
    ]);
    doc.blocos.push(b);
    let bytes = gravar_dxf(&doc).expect("gravar").bytes;
    let r = importar_carimbo_dxf(&bytes, &OpcoesDaImportacao::default()).expect("importar");
    let c = r
        .candidatos
        .into_iter()
        .find(|c| c.nome == "CARIMBO-EMPRESA")
        .expect("o carimbo");
    let destinos = c.destinos_sugeridos();
    (c.pacote, destinos)
}

fn projeto_com_pranchas(n: u32) -> (Projeto, Historico, Vec<Id<Prancha>>) {
    let mut projeto = Projeto::novo("Casa da Praia");
    projeto
        .transacao("meta", |tx| {
            tx.alterar_meta(|m| {
                m.cliente = Some("Maria Silva".into());
            });
            Ok(())
        })
        .unwrap();
    let mut historico = Historico::default();
    let mut ids = Vec::new();
    {
        let mut m = Mundo::novo(&mut projeto, &mut historico);
        for k in 1..=n {
            ids.push(
                operacoes::criar_prancha(
                    &mut m,
                    &format!("Prancha {k}"),
                    FormatoDaPrancha::A3_PAISAGEM,
                )
                .unwrap(),
            );
        }
    }
    (projeto, historico, ids)
}

fn modelo_do_carimbo(p: &Projeto, id: Id<Prancha>) -> ModeloDoCarimbo {
    p.obter(id).unwrap().carimbo.modelo.clone()
}

fn blocos_do_desenho(p: &Projeto, id: Id<Prancha>) -> Vec<String> {
    p.vista()
        .desenho_da_prancha(id)
        .map(|(_, d)| d.documento.blocos.iter().map(|b| b.nome.clone()).collect())
        .unwrap_or_default()
}

fn etiquetas_do_bloco(p: &Projeto, id: Id<Prancha>, nome: &str) -> Vec<String> {
    let (_, d) = p.vista().desenho_da_prancha(id).unwrap();
    d.documento
        .bloco(nome)
        .unwrap()
        .entidades
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::DefinicaoAtributo(a) => Some(a.etiqueta.clone()),
            _ => None,
        })
        .collect()
}

fn textos_da_montagem(p: &Projeto, id: Id<Prancha>) -> Vec<String> {
    let mut cache = CacheDeVistas::novo();
    let x = montar_prancha(
        p,
        id,
        VersaoDoModelo::nova(IdentidadeDoProjeto::de_numero(77), 1),
        &mut cache,
        &OpcoesDaPrancha {
            hoje: "2026-12-07".into(),
            ..OpcoesDaPrancha::default()
        },
    )
    .expect("montar");
    x.exibicao
        .primitivas
        .iter()
        .filter_map(|p| match &p.forma {
            FormaPrimitiva::Texto(t) => Some(t.texto.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn aplicar_poe_o_bloco_reescreve_as_etiquetas_e_o_carimbo_sai_preenchido() {
    let (pacote, destinos) = carimbo_da_empresa();
    assert_eq!(
        destinos,
        [
            DestinoDoCampo::Automatico(CampoAutomatico::Projeto),
            DestinoDoCampo::Automatico(CampoAutomatico::Cliente),
            DestinoDoCampo::AMao,
            DestinoDoCampo::Automatico(CampoAutomatico::Titulo),
        ]
    );
    let (mut projeto, mut historico, ids) = projeto_com_pranchas(1);
    let prancha = ids[0];
    {
        let mut m = Mundo::novo(&mut projeto, &mut historico);
        let r = aplicar_carimbo_importado(
            &mut m,
            EscopoDoCarimbo::Prancha(prancha),
            &pacote,
            &destinos,
        )
        .expect("aplicar");
        assert_eq!(r.pranchas, 1);
        assert!(r.avisos.is_empty(), "{:?}", r.avisos);
        operacoes::definir_campo_do_carimbo(&mut m, prancha, "DESENHISTA", "Fulano").unwrap();
    }
    assert_eq!(
        modelo_do_carimbo(&projeto, prancha),
        ModeloDoCarimbo::Bloco {
            nome: "CARIMBO-EMPRESA".into()
        }
    );
    assert_eq!(
        blocos_do_desenho(&projeto, prancha),
        ["LOGO", "CARIMBO-EMPRESA"]
    );
    assert_eq!(
        etiquetas_do_bloco(&projeto, prancha, "CARIMBO-EMPRESA"),
        ["PROJETO", "CLIENTE", "DESENHISTA", "TITULO"]
    );
    // O carimbo da prancha mostra o que o projeto sabe e o que o usuário preencheu.
    let textos = textos_da_montagem(&projeto, prancha);
    for esperado in ["Casa da Praia", "Maria Silva", "Fulano", "Prancha 1"] {
        assert!(
            textos.iter().any(|t| t == esperado),
            "falta {esperado:?} em {textos:?}"
        );
    }
    // Aplicar de novo o mesmo carimbo não duplica blocos.
    {
        let mut m = Mundo::novo(&mut projeto, &mut historico);
        aplicar_carimbo_importado(
            &mut m,
            EscopoDoCarimbo::Prancha(prancha),
            &pacote,
            &destinos,
        )
        .unwrap();
    }
    assert_eq!(
        blocos_do_desenho(&projeto, prancha),
        ["LOGO", "CARIMBO-EMPRESA"]
    );
}

#[test]
fn aplicar_e_um_passo_do_desfazer_e_o_refazer_traz_tudo_de_volta() {
    let (pacote, destinos) = carimbo_da_empresa();
    let (mut projeto, mut historico, ids) = projeto_com_pranchas(1);
    let prancha = ids[0];
    let antes = projeto.clone();
    let mut m = Mundo::novo(&mut projeto, &mut historico);
    aplicar_carimbo_importado(
        &mut m,
        EscopoDoCarimbo::Prancha(prancha),
        &pacote,
        &destinos,
    )
    .unwrap();
    let depois = m.projeto.clone();
    assert_ne!(depois, antes);
    // Um desfazer volta ao estado anterior inteiro: modelo do carimbo e blocos.
    assert_eq!(m.desfazer().unwrap().as_deref(), Some("Aplicar carimbo"));
    assert_eq!(*m.projeto, antes);
    assert_eq!(
        m.projeto.obter(prancha).unwrap().carimbo.modelo,
        ModeloDoCarimbo::AxiordosPadrao
    );
    // Refazer traz de volta.
    assert_eq!(m.refazer().unwrap().as_deref(), Some("Aplicar carimbo"));
    assert_eq!(*m.projeto, depois);
}

#[test]
fn aplicar_em_todas_as_pranchas_e_um_passo_so_e_cada_prancha_ganha_ids_proprios() {
    let (pacote, destinos) = carimbo_da_empresa();
    let (mut projeto, mut historico, ids) = projeto_com_pranchas(3);
    let antes = projeto.clone();
    let mut m = Mundo::novo(&mut projeto, &mut historico);
    let r = aplicar_carimbo_importado(&mut m, EscopoDoCarimbo::Todas, &pacote, &destinos).unwrap();
    assert_eq!(r.pranchas, 3);
    for &id in &ids {
        assert_eq!(
            m.projeto.obter(id).unwrap().carimbo.modelo,
            ModeloDoCarimbo::Bloco {
                nome: "CARIMBO-EMPRESA".into()
            }
        );
    }
    // Os Id das entidades do bloco são diferentes de uma prancha para a outra.
    let ids_de = |id: Id<Prancha>| -> Vec<Id<Entidade2D>> {
        let (_, d) = m.projeto.vista().desenho_da_prancha(id).unwrap();
        d.documento
            .bloco("CARIMBO-EMPRESA")
            .unwrap()
            .entidades
            .iter()
            .map(|e| e.id)
            .collect()
    };
    let (a, b) = (ids_de(ids[0]), ids_de(ids[1]));
    assert!(a.iter().all(|x| !b.contains(x)));
    // Um único desfazer desfaz as três.
    assert_eq!(m.desfazer().unwrap().as_deref(), Some("Aplicar carimbo"));
    assert_eq!(*m.projeto, antes);
}

#[test]
fn voltar_ao_padrao_e_um_passo_o_bloco_fica_na_tabela_e_sem_nada_a_fazer_nao_cria_passo() {
    let (pacote, destinos) = carimbo_da_empresa();
    let (mut projeto, mut historico, ids) = projeto_com_pranchas(2);
    let mut m = Mundo::novo(&mut projeto, &mut historico);
    // Nada a fazer: recusa, sem passo.
    assert!(voltar_ao_carimbo_padrao(&mut m, EscopoDoCarimbo::Todas).is_err());
    aplicar_carimbo_importado(&mut m, EscopoDoCarimbo::Todas, &pacote, &destinos).unwrap();
    let com_bloco = m.projeto.clone();
    // Só a primeira volta ao padrão.
    assert_eq!(
        voltar_ao_carimbo_padrao(&mut m, EscopoDoCarimbo::Prancha(ids[0])).unwrap(),
        1
    );
    assert_eq!(
        m.projeto.obter(ids[0]).unwrap().carimbo.modelo,
        ModeloDoCarimbo::AxiordosPadrao
    );
    assert!(matches!(
        m.projeto.obter(ids[1]).unwrap().carimbo.modelo,
        ModeloDoCarimbo::Bloco { .. }
    ));
    assert_eq!(
        blocos_do_desenho(m.projeto, ids[0]),
        ["LOGO", "CARIMBO-EMPRESA"],
        "o bloco fica"
    );
    // Todas: só a segunda muda (a primeira já era padrão).
    assert_eq!(
        voltar_ao_carimbo_padrao(&mut m, EscopoDoCarimbo::Todas).unwrap(),
        1
    );
    // Desfazer duas vezes: volta ao estado com o carimbo da empresa nas duas.
    assert_eq!(
        m.desfazer().unwrap().as_deref(),
        Some("Voltar ao carimbo padrão")
    );
    assert_eq!(
        m.desfazer().unwrap().as_deref(),
        Some("Voltar ao carimbo padrão")
    );
    assert_eq!(*m.projeto, com_bloco);
    // E o próximo desfazer é o aplicar: a recusa lá atrás não deixou passo no meio.
    assert_eq!(m.desfazer().unwrap().as_deref(), Some("Aplicar carimbo"));
}

#[test]
fn destinos_que_nao_conferem_ou_prancha_inexistente_nao_deixam_rastro() {
    let (pacote, destinos) = carimbo_da_empresa();
    let (mut projeto, mut historico, ids) = projeto_com_pranchas(1);
    let antes = projeto.clone();
    let mut m = Mundo::novo(&mut projeto, &mut historico);
    let e = aplicar_carimbo_importado(
        &mut m,
        EscopoDoCarimbo::Prancha(ids[0]),
        &pacote,
        &destinos[..2],
    )
    .unwrap_err();
    assert!(e.contains("campos"), "{e}");
    let fantasma = Id::<Prancha>::novo();
    let e = aplicar_carimbo_importado(
        &mut m,
        EscopoDoCarimbo::Prancha(fantasma),
        &pacote,
        &destinos,
    )
    .unwrap_err();
    assert!(e.contains("não existe"), "{e}");
    assert_eq!(*m.projeto, antes);
    // O último passo do histórico continua sendo a criação da prancha.
    assert_eq!(m.desfazer().unwrap().as_deref(), Some("Nova prancha"));
}

#[test]
fn a_escolha_do_usuario_vale_a_etiqueta_vira_a_do_campo_escolhido() {
    let (pacote, mut destinos) = carimbo_da_empresa();
    // O usuário diz que DESENHISTA é o RESPONSÁVEL e que o TÍTULO é à mão.
    destinos[2] = DestinoDoCampo::Automatico(CampoAutomatico::Responsavel);
    destinos[3] = DestinoDoCampo::AMao;
    let (mut projeto, mut historico, ids) = projeto_com_pranchas(1);
    {
        let mut m = Mundo::novo(&mut projeto, &mut historico);
        aplicar_carimbo_importado(&mut m, EscopoDoCarimbo::Prancha(ids[0]), &pacote, &destinos)
            .unwrap();
    }
    // TITULO à mão: não pode ficar com a etiqueta de um automático, ou receberia o título da prancha.
    assert_eq!(
        etiquetas_do_bloco(&projeto, ids[0], "CARIMBO-EMPRESA"),
        ["PROJETO", "CLIENTE", "RESPONSAVEL", "TITULO_A_MAO"]
    );
}

#[test]
fn o_dxf_da_prancha_leva_o_carimbo_da_empresa_como_insert_com_attrib_e_os_blocos() {
    let (pacote, destinos) = carimbo_da_empresa();
    let (mut projeto, mut historico, ids) = projeto_com_pranchas(1);
    {
        let mut m = Mundo::novo(&mut projeto, &mut historico);
        aplicar_carimbo_importado(&mut m, EscopoDoCarimbo::Prancha(ids[0]), &pacote, &destinos)
            .unwrap();
        operacoes::definir_campo_do_carimbo(&mut m, ids[0], "DESENHISTA", "Fulano").unwrap();
    }
    let pedido = PedidoDeExportacao {
        quais: Quais::Todas,
        como: ComoSai::UmPdf,
        hoje: "2026-12-07".into(),
    };
    let saida = gerar_dxfs(&projeto, &pedido).expect("gerar");
    assert_eq!(saida.arquivos.len(), 1);
    assert!(saida.arquivos[0].nome_sugerido.ends_with(".dxf"));
    assert!(
        saida.avisos.iter().all(|a| a.origem == OrigemDoAviso::Dxf),
        "{:?}",
        saida.avisos
    );
    let lido = ler_dxf(&saida.arquivos[0].bytes).expect("ler de volta");
    let d = lido.documento;
    // O bloco da empresa e o logo estão no arquivo.
    assert!(d.bloco("CARIMBO-EMPRESA").is_some_and(Bloco::tem_atributos));
    assert!(d.bloco("LOGO").is_some());
    // Na folha: um INSERT do bloco com os valores nos ATTRIB.
    let insercao = d.folhas[0]
        .entidades
        .iter()
        .find_map(|e| match &e.forma {
            Forma2D::Insercao(i) if i.nome_bloco == "CARIMBO-EMPRESA" => Some(i.clone()),
            _ => None,
        })
        .expect("INSERT do carimbo da empresa");
    let valor = |etiqueta: &str| {
        insercao
            .atributos
            .iter()
            .find(|a| a.etiqueta == etiqueta)
            .map(|a| a.texto.valor.clone())
    };
    assert_eq!(valor("PROJETO").as_deref(), Some("Casa da Praia"));
    assert_eq!(valor("CLIENTE").as_deref(), Some("Maria Silva"));
    assert_eq!(valor("DESENHISTA").as_deref(), Some("Fulano"));
    assert_eq!(valor("TITULO").as_deref(), Some("Prancha 1"));
}

#[test]
fn exportar_dxf_um_por_prancha_nomeia_e_numera_os_arquivos() {
    let (projeto, _h, ids) = projeto_com_pranchas(2);
    let pedido = PedidoDeExportacao {
        quais: Quais::Marcadas(vec![ids[1], ids[0]]),
        como: ComoSai::UmPorPrancha,
        hoje: "2026-12-07".into(),
    };
    let s = gerar_dxfs(&projeto, &pedido).unwrap();
    let nomes: Vec<&str> = s
        .arquivos
        .iter()
        .map(|a| a.nome_sugerido.as_str())
        .collect();
    assert_eq!(nomes, ["01 - Prancha 1.dxf", "02 - Prancha 2.dxf"]);
    assert_eq!(s.arquivos[0].pranchas, [ids[0]]);
    // Sem prancha marcada: recusa. Data inválida: recusa.
    let vazio = PedidoDeExportacao {
        quais: Quais::Marcadas(vec![]),
        ..pedido.clone()
    };
    assert!(gerar_dxfs(&projeto, &vazio).is_err());
    let ruim = PedidoDeExportacao {
        hoje: "ontem".into(),
        ..pedido
    };
    assert!(gerar_dxfs(&projeto, &ruim).is_err());
}

/// R4 (revisão do PR 144): os campos internos do caderno (origem, modo, assinatura, não coube e o registro)
/// não se editam à mão, nem para preencher nem para apagar; um campo livre continua editável.
#[test]
fn r4_campos_internos_do_caderno_nao_se_editam_a_mao() {
    let (mut projeto, mut historico, ids) = projeto_com_pranchas(1);
    let prancha = ids[0];
    let mut m = Mundo::novo(&mut projeto, &mut historico);
    for chave in [
        "ORIGEM_CADERNO",
        "MODO_CADERNO",
        "NAO_CABE",
        "ASSINATURA_CADERNO",
        "CAMPOS_DO_CADERNO",
    ] {
        assert!(
            operacoes::definir_campo_do_carimbo(&mut m, prancha, chave, "").is_err(),
            "apagar {chave} deveria ser recusado"
        );
        assert!(
            operacoes::definir_campo_do_carimbo(&mut m, prancha, chave, "outro").is_err(),
            "editar {chave} deveria ser recusado"
        );
    }
    operacoes::definir_campo_do_carimbo(&mut m, prancha, "DESENHISTA", "Ana")
        .expect("campo livre editável");
}
