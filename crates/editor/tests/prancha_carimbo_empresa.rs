//! Etapa 6D (parte 2): o carimbo da empresa. Guardado como DXF + JSON (bytes e texto, o disco é do
//! `app`), lido de volta sem nunca falhar, e usado pelas pranchas **novas** (no mesmo passo do
//! desfazer que cria a prancha).

use cad2d::dxf::{gravar_dxf, ler_dxf};
use cad2d::exibicao::FormaPrimitiva;
use cad2d::prancha::{
    CacheDeVistas, DestinoDoCampo, IdentidadeDoProjeto, OpcoesDaImportacao, OpcoesDaPrancha,
    PacoteDoCarimbo, VersaoDoModelo, importar_carimbo_dxf, montar_prancha,
};
use editor::planta::Mundo;
use editor::prancha::EstadoDaPrancha;
use editor::prancha::carimbo_empresa::{CarimboDaEmpresa, ErroDoCarimboDaEmpresa};
use editor::prancha::operacoes::{self, EscopoDoCarimbo};
use modelo::{
    Bloco, DefinicaoAtributo, Documento2D, Entidade2D, Forma2D, FormatoDaPrancha, Historico, Id,
    Insercao, Linha, ModeloDoCarimbo, Prancha, Projeto, Texto, Vetor3D,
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

fn empresa() -> CarimboDaEmpresa {
    let (pacote, destinos) = carimbo_da_empresa();
    CarimboDaEmpresa::novo(&pacote, &destinos).expect("carimbo da empresa")
}

#[test]
fn ida_e_volta_pelo_dxf_e_json_guarda_o_bloco_e_o_casamento() {
    let c = empresa();
    let arquivos = c.para_gravar().expect("gravar");
    // O DXF é um DXF de verdade, com o bloco e o logo; as etiquetas já são as reescritas.
    let doc = ler_dxf(&arquivos.dxf).expect("ler").documento;
    assert!(doc.bloco("CARIMBO-EMPRESA").is_some());
    assert!(doc.bloco("LOGO").is_some());
    let lido = CarimboDaEmpresa::ler(&arquivos.json, &arquivos.dxf).expect("ler de volta");
    assert_eq!(lido.nome(), "CARIMBO-EMPRESA");
    assert_eq!(lido.destinos(), c.destinos());
    assert_eq!(lido.pacote().etiquetas(), c.pacote().etiquetas());
    assert_eq!(
        lido.pacote().etiquetas(),
        ["PROJETO", "CLIENTE", "DESENHISTA", "TITULO"]
    );
    // Gravar de novo o que foi lido dá os mesmos arquivos.
    assert_eq!(lido.para_gravar().expect("regravar"), arquivos);
}

#[test]
fn campo_a_mao_com_etiqueta_de_apelido_continua_a_mao_depois_de_gravar_e_ler() {
    // `OBRA` casaria sozinha com PROJETO; a pessoa a deixou "à mão". Só o DXF não diria isso: o
    // casamento vem do JSON.
    let (pacote, mut destinos) = carimbo_da_empresa();
    destinos[0] = DestinoDoCampo::AMao;
    let c = CarimboDaEmpresa::novo(&pacote, &destinos).unwrap();
    assert_eq!(c.pacote().etiquetas()[0], "OBRA");
    let a = c.para_gravar().unwrap();
    let lido = CarimboDaEmpresa::ler(&a.json, &a.dxf).unwrap();
    assert_eq!(lido.destinos()[0], DestinoDoCampo::AMao);
    assert_eq!(lido.pacote().etiquetas()[0], "OBRA");
}

#[test]
fn par_que_nao_confere_e_recusado_com_o_motivo() {
    let a = empresa().para_gravar().unwrap();
    // JSON estragado, vazio, de outra versão.
    for ruim in ["{ isto não é json", "", "[]", "{}"] {
        assert!(
            matches!(
                CarimboDaEmpresa::ler(ruim, &a.dxf),
                Err(ErroDoCarimboDaEmpresa::Json(_))
            ),
            "{ruim:?}"
        );
    }
    let futuro = a.json.replace("\"formato\": 1", "\"formato\": 99");
    assert_ne!(futuro, a.json);
    assert!(matches!(
        CarimboDaEmpresa::ler(&futuro, &a.dxf),
        Err(ErroDoCarimboDaEmpresa::Json(_))
    ));
    // O DXF de outro dia (um byte a mais, um byte trocado, truncado, vazio).
    let mut mais = a.dxf.clone();
    mais.push(b'\n');
    let mut trocado = a.dxf.clone();
    let meio = trocado.len() / 2;
    trocado[meio] ^= 0x01;
    for dxf in [mais, trocado, a.dxf[..a.dxf.len() / 2].to_vec(), Vec::new()] {
        assert_eq!(
            CarimboDaEmpresa::ler(&a.json, &dxf),
            Err(ErroDoCarimboDaEmpresa::DxfNaoConfere)
        );
    }
    // Destino que não existe; bloco que não está no DXF; campos a mais no JSON.
    let destino_ruim = a.json.replace("\"TITULO\"", "\"NAO-EXISTE\"");
    assert_ne!(destino_ruim, a.json);
    assert!(matches!(
        CarimboDaEmpresa::ler(&destino_ruim, &a.dxf),
        Err(ErroDoCarimboDaEmpresa::Json(_))
    ));
    let outro_bloco = a
        .json
        .replace("\"bloco\": \"CARIMBO-EMPRESA\"", "\"bloco\": \"OUTRO\"");
    assert_ne!(outro_bloco, a.json);
    assert_eq!(
        CarimboDaEmpresa::ler(&outro_bloco, &a.dxf),
        Err(ErroDoCarimboDaEmpresa::BlocoNaoAchado("OUTRO".into()))
    );
    let a_mais = a.json.replace("\"TITULO\"", "\"TITULO\", \"@mao\"");
    assert_ne!(a_mais, a.json);
    assert_eq!(
        CarimboDaEmpresa::ler(&a_mais, &a.dxf),
        Err(ErroDoCarimboDaEmpresa::CamposNaoConferem {
            no_json: 5,
            no_bloco: 4
        })
    );
    // O JSON gigante é recusado antes de ser lido.
    let gigante = format!("{}{}", a.json, " ".repeat(2 * 1024 * 1024));
    assert!(matches!(
        CarimboDaEmpresa::ler(&gigante, &a.dxf),
        Err(ErroDoCarimboDaEmpresa::Json(_))
    ));
}

#[test]
fn novo_recusa_destinos_que_nao_sao_um_por_campo() {
    let (pacote, destinos) = carimbo_da_empresa();
    assert!(matches!(
        CarimboDaEmpresa::novo(&pacote, &destinos[..2]),
        Err(ErroDoCarimboDaEmpresa::Carimbo(_))
    ));
}

#[test]
fn carregar_nunca_falha_o_par_ruim_vira_aviso_e_cai_no_padrao() {
    let a = empresa().para_gravar().unwrap();
    let mut e = EstadoDaPrancha::novo();
    // Nada no disco: sem carimbo, sem aviso.
    assert!(e.carregar_carimbo_da_empresa(None, None).is_empty());
    assert!(e.carimbo_da_empresa().is_none());
    assert!(!e.carimbo_da_empresa_alterado());
    // Par bom.
    assert!(
        e.carregar_carimbo_da_empresa(Some(&a.json), Some(&a.dxf))
            .is_empty()
    );
    assert_eq!(e.carimbo_da_empresa().unwrap().nome(), "CARIMBO-EMPRESA");
    assert!(
        !e.carimbo_da_empresa_alterado(),
        "o que veio do disco não está por gravar"
    );
    // Par ruim: aviso em português, e o carimbo da empresa some (padrão).
    let avisos = e.carregar_carimbo_da_empresa(Some("{ lixo"), Some(&a.dxf));
    assert_eq!(avisos.len(), 1);
    assert!(avisos[0].contains("carimbo padrão"), "{avisos:?}");
    assert!(e.carimbo_da_empresa().is_none());
    // Só um dos dois arquivos.
    for (j, d) in [
        (Some(a.json.as_str()), None),
        (None, Some(a.dxf.as_slice())),
    ] {
        let avisos = e.carregar_carimbo_da_empresa(j, d);
        assert_eq!(avisos.len(), 1, "{avisos:?}");
        assert!(e.carimbo_da_empresa().is_none());
    }
    // Lixo binário no lugar do DXF (com o hash do JSON certo para o lixo, para passar da conferência
    // do par e cair no leitor de DXF).
    let lixo = vec![0xFFu8, 0x00, 0x13, 0x37, 0x80];
    let json_do_lixo = {
        let mut j: serde_json::Value = serde_json::from_str(&a.json).unwrap();
        j["bytes_do_dxf"] = lixo.len().into();
        j["sha256_do_dxf"] = editor::recurso_arquivo::hash_sha256(&lixo).into();
        j.to_string()
    };
    let avisos = e.carregar_carimbo_da_empresa(Some(&json_do_lixo), Some(&lixo));
    assert_eq!(avisos.len(), 1, "{avisos:?}");
    assert!(e.carimbo_da_empresa().is_none());
}

#[test]
fn prancha_nova_nasce_com_o_carimbo_da_empresa_em_um_passo_do_desfazer() {
    let mut projeto = Projeto::novo("Casa da Praia");
    projeto
        .transacao("meta", |tx| {
            tx.alterar_meta(|m| m.cliente = Some("Maria Silva".into()));
            Ok(())
        })
        .unwrap();
    let mut historico = Historico::default();
    let mut estado = EstadoDaPrancha::novo();
    estado.definir_carimbo_da_empresa(Some(empresa()));
    let id = {
        let mut m = Mundo::novo(&mut projeto, &mut historico);
        estado
            .criar_prancha(&mut m, "Cozinha", FormatoDaPrancha::A3_PAISAGEM)
            .expect("criar")
    };
    assert_eq!(
        projeto.obter(id).unwrap().carimbo.modelo,
        ModeloDoCarimbo::Bloco {
            nome: "CARIMBO-EMPRESA".into()
        }
    );
    let (_, d) = projeto.vista().desenho_da_prancha(id).unwrap();
    let nomes: Vec<&str> = d.documento.blocos.iter().map(|b| b.nome.as_str()).collect();
    assert_eq!(nomes, ["LOGO", "CARIMBO-EMPRESA"]);
    let textos = textos_da_montagem(&projeto, id);
    for esperado in ["Casa da Praia", "Maria Silva", "Cozinha"] {
        assert!(textos.iter().any(|t| t == esperado), "falta {esperado:?}");
    }
    // Um passo só: desfazer tira a prancha inteira (e o bloco junto); refazer traz tudo.
    {
        let mut m = Mundo::novo(&mut projeto, &mut historico);
        assert!(m.desfazer().expect("desfazer").is_some());
    }
    assert!(projeto.obter(id).is_none());
    assert!(projeto.vista().desenho_da_prancha(id).is_none());
    {
        let mut m = Mundo::novo(&mut projeto, &mut historico);
        assert!(m.refazer().expect("refazer").is_some());
    }
    assert!(matches!(
        projeto.obter(id).unwrap().carimbo.modelo,
        ModeloDoCarimbo::Bloco { .. }
    ));
}

#[test]
fn sem_carimbo_da_empresa_a_prancha_nova_continua_com_o_padrao() {
    let mut projeto = Projeto::novo("P");
    let mut historico = Historico::default();
    let mut estado = EstadoDaPrancha::novo();
    let id = {
        let mut m = Mundo::novo(&mut projeto, &mut historico);
        estado
            .criar_prancha(&mut m, "A", FormatoDaPrancha::A3_PAISAGEM)
            .unwrap()
    };
    assert_eq!(
        projeto.obter(id).unwrap().carimbo.modelo,
        ModeloDoCarimbo::AxiordosPadrao
    );
    let (_, d) = projeto.vista().desenho_da_prancha(id).unwrap();
    assert!(d.documento.blocos.is_empty());
}

#[test]
fn o_carimbo_da_empresa_nao_muda_as_pranchas_que_ja_existem() {
    let (mut projeto, mut historico, ids) = projeto_com_pranchas(1);
    let mut estado = EstadoDaPrancha::novo();
    let (pacote, destinos) = carimbo_da_empresa();
    {
        let mut m = Mundo::novo(&mut projeto, &mut historico);
        estado
            .aplicar_carimbo(
                &mut m,
                EscopoDoCarimbo::Prancha(ids[0]),
                &pacote,
                &destinos,
                true,
            )
            .unwrap();
    }
    estado.definir_carimbo_da_empresa(None);
    assert!(matches!(
        projeto.obter(ids[0]).unwrap().carimbo.modelo,
        ModeloDoCarimbo::Bloco { .. }
    ));
}

#[test]
fn aplicar_com_guardar_define_a_empresa_e_marca_para_gravar_so_se_a_aplicacao_deu_certo() {
    let (mut projeto, mut historico, ids) = projeto_com_pranchas(2);
    let mut estado = EstadoDaPrancha::novo();
    let (pacote, destinos) = carimbo_da_empresa();
    assert!(estado.tomar_carimbo_da_empresa_para_gravar().is_none());
    // Recusada (destinos que não conferem): nada guardado, nada por gravar.
    {
        let mut m = Mundo::novo(&mut projeto, &mut historico);
        assert!(
            estado
                .aplicar_carimbo(
                    &mut m,
                    EscopoDoCarimbo::Prancha(ids[0]),
                    &pacote,
                    &destinos[..1],
                    true,
                )
                .is_err()
        );
    }
    assert!(estado.carimbo_da_empresa().is_none());
    assert!(!estado.carimbo_da_empresa_alterado());
    // Sem guardar: aplica, mas não guarda.
    {
        let mut m = Mundo::novo(&mut projeto, &mut historico);
        estado
            .aplicar_carimbo(
                &mut m,
                EscopoDoCarimbo::Prancha(ids[0]),
                &pacote,
                &destinos,
                false,
            )
            .unwrap();
    }
    assert!(estado.carimbo_da_empresa().is_none());
    // Guardando: a empresa passa a ter o carimbo e os arquivos estão por gravar.
    {
        let mut m = Mundo::novo(&mut projeto, &mut historico);
        estado
            .aplicar_carimbo(&mut m, EscopoDoCarimbo::Todas, &pacote, &destinos, true)
            .unwrap();
    }
    assert_eq!(
        estado.carimbo_da_empresa().unwrap().nome(),
        "CARIMBO-EMPRESA"
    );
    let a = estado
        .tomar_carimbo_da_empresa_para_gravar()
        .expect("por gravar")
        .expect("gerou")
        .expect("arquivos");
    // A marca fica até a gravação ser confirmada (uma que falha é tentada de novo).
    assert!(estado.carimbo_da_empresa_alterado());
    estado.confirmar_gravacao_do_carimbo_da_empresa();
    assert!(estado.tomar_carimbo_da_empresa_para_gravar().is_none());
    // O que foi gravado volta igual.
    let lido = CarimboDaEmpresa::ler(&a.json, &a.dxf).unwrap();
    assert_eq!(lido.destinos(), &destinos[..]);
    // Tirar a empresa: apagar os arquivos.
    estado.definir_carimbo_da_empresa(None);
    assert_eq!(
        estado.tomar_carimbo_da_empresa_para_gravar(),
        Some(Ok(None))
    );
    estado.confirmar_gravacao_do_carimbo_da_empresa();
    // Definir o mesmo valor de novo não marca nada.
    estado.definir_carimbo_da_empresa(None);
    assert!(estado.tomar_carimbo_da_empresa_para_gravar().is_none());
}

#[test]
fn o_carimbo_da_empresa_importado_de_um_dxf_do_escritorio_serve_para_a_prancha_nova() {
    // O caminho do usuário: DXF do escritório -> importar -> guardar -> arquivos -> (outra sessão)
    // carregar -> prancha nova.
    let bytes = {
        let (pacote, _) = carimbo_da_empresa();
        gravar_dxf(&pacote.em_documento()).unwrap().bytes
    };
    let importado = importar_carimbo_dxf(&bytes, &OpcoesDaImportacao::default()).unwrap();
    let c = &importado.candidatos[0];
    let guardado = CarimboDaEmpresa::novo(&c.pacote, &c.destinos_sugeridos()).unwrap();
    let a = guardado.para_gravar().unwrap();
    let mut outra = EstadoDaPrancha::novo();
    assert!(
        outra
            .carregar_carimbo_da_empresa(Some(&a.json), Some(&a.dxf))
            .is_empty()
    );
    let mut projeto = Projeto::novo("Obra");
    let mut historico = Historico::default();
    let id = {
        let mut m = Mundo::novo(&mut projeto, &mut historico);
        outra
            .criar_prancha(&mut m, "Planta", FormatoDaPrancha::A3_PAISAGEM)
            .unwrap()
    };
    assert!(textos_da_montagem(&projeto, id).iter().any(|t| t == "Obra"));
}
