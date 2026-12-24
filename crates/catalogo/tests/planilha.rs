//! A planilha do catálogo de ponta a ponta: o que entra, o que muda, o que recusa.

use catalogo::planilha::{ABA_CHAPAS, ABA_FERRAGENS, ABA_FITAS};
use catalogo::xlsx::{AbaParaEscrever, Celula, escrever};
use catalogo::{
    CatalogoDaEmpresa, ErroCatalogo, ErroPlanilha, Previa, TipoDeItem, exportar, modelo_em_branco,
    planilha,
};
use modelo::{Conferencia, Medida, RegraFuracao, TipoMaterial};

fn t(s: &str) -> Celula {
    Celula::texto(s)
}
fn n(s: &str) -> Celula {
    Celula::numero(s)
}
fn vazio() -> Celula {
    Celula::default()
}

type Linhas = Vec<Vec<Celula>>;

fn cab_chapas() -> Vec<Celula> {
    [
        "código",
        "nome",
        "espessura (mm)",
        "comprimento (mm)",
        "largura (mm)",
        "tem veio (sim/não)",
        "refilo (mm)",
        "cor ou arquivo de textura",
        "código no Marcenaria App",
    ]
    .iter()
    .map(|s| t(s))
    .collect()
}

fn cab_fitas() -> Vec<Celula> {
    [
        "código",
        "nome",
        "largura (mm)",
        "espessura (mm)",
        "cor ou arquivo de textura",
        "código da chapa com que combina",
        "código no Marcenaria App",
    ]
    .iter()
    .map(|s| t(s))
    .collect()
}

fn cab_ferragens() -> Vec<Celula> {
    [
        "código",
        "nome",
        "tipo",
        "unidade",
        "modelo de regra",
        "medidas da regra",
        "peças por unidade",
        "código no Marcenaria App",
    ]
    .iter()
    .map(|s| t(s))
    .collect()
}

fn planilha_de(chapas: Linhas, fitas: Linhas, ferragens: Linhas) -> Vec<u8> {
    escrever(&[
        AbaParaEscrever {
            nome: ABA_CHAPAS,
            linhas: &chapas,
            larguras: &[],
        },
        AbaParaEscrever {
            nome: ABA_FITAS,
            linhas: &fitas,
            larguras: &[],
        },
        AbaParaEscrever {
            nome: ABA_FERRAGENS,
            linhas: &ferragens,
            larguras: &[],
        },
    ])
}

/// Uma planilha boa, com os três tipos.
fn boa() -> Vec<u8> {
    planilha_de(
        vec![
            cab_chapas(),
            vec![
                t("MDF-B18"),
                t("MDF Branco 18"),
                n("18"),
                n("2750"),
                n("1850"),
                t("não"),
                n("10"),
                t("#ECE8E0"),
                t("MA-1"),
            ],
            vec![
                t("MDF-M18"),
                t("MDF Madeirado 18"),
                n("18"),
                n("2750"),
                n("1850"),
                t("sim"),
                vazio(),
                vazio(),
                vazio(),
            ],
        ],
        vec![
            cab_fitas(),
            vec![
                t("FITA-B22"),
                t("Fita branca 22"),
                n("22"),
                n("0.45"),
                t("#FFFFFF"),
                t("MDF-B18"),
                t("MA-2"),
            ],
        ],
        vec![
            cab_ferragens(),
            vec![
                t("DOB-35"),
                t("Dobradiça 35"),
                t("dobradiça"),
                t("un"),
                t("dobradica_caneco"),
                t("diametro_caneco=35; distancia_caneco_borda=22,5"),
                vazio(),
                t("MA-3"),
            ],
            vec![
                t("COR-45"),
                t("Corrediça 45 (par)"),
                t("corrediça"),
                t("par"),
                t("corredica_telescopica"),
                vazio(),
                n("2"),
                vazio(),
            ],
        ],
    )
}

fn lido(bytes: &[u8], atual: &CatalogoDaEmpresa) -> CatalogoDaEmpresa {
    planilha::ler(bytes, atual, None)
        .expect("planilha boa")
        .catalogo
}

#[test]
fn importa_chapas_fitas_e_ferragens() {
    let r = planilha::ler(&boa(), &CatalogoDaEmpresa::default(), None).unwrap();
    assert!(r.avisos.is_empty(), "{:?}", r.avisos);
    let c = r.catalogo;
    assert_eq!(c.materiais.len(), 3);
    assert_eq!(c.itens.len(), 2);

    let mdf = c.material("MDF-B18").unwrap();
    assert_eq!(mdf.nome, "MDF Branco 18");
    assert_eq!(mdf.revisao, 1);
    assert_eq!(mdf.cor, Some([0xEC, 0xE8, 0xE0]));
    assert_eq!(mdf.codigos_externos["marcenaria_app"], "MA-1");
    let TipoMaterial::Chapa {
        espessura,
        comprimento,
        largura,
        tem_veio,
        refilo,
    } = &mdf.tipo
    else {
        panic!("{mdf:?}")
    };
    assert_eq!(*espessura, Medida::de_decimos(180));
    assert_eq!(*comprimento, Medida::de_decimos(27500));
    assert_eq!(*largura, Medida::de_decimos(18500));
    assert!(!tem_veio);
    assert_eq!(*refilo, Medida::de_decimos(100));

    // Refilo vazio = 0; cor vazia = sem cor.
    let madeirado = c.material("MDF-M18").unwrap();
    assert_eq!(madeirado.cor, None);
    assert!(madeirado.codigos_externos.is_empty());
    let TipoMaterial::Chapa {
        tem_veio, refilo, ..
    } = &madeirado.tipo
    else {
        panic!()
    };
    assert!(tem_veio);
    assert_eq!(*refilo, Medida::ZERO);

    let fita = c.material("FITA-B22").unwrap();
    let TipoMaterial::Fita {
        largura,
        espessura,
        combina_com,
    } = &fita.tipo
    else {
        panic!()
    };
    assert_eq!(*largura, Medida::de_decimos(220));
    assert_eq!(*espessura, Medida::de_um(450));
    assert_eq!(combina_com.as_deref(), Some("MDF-B18"));

    let dobradica = c.item("DOB-35").unwrap();
    let RegraFuracao::DobradicaCaneco(d) = &dobradica.regra else {
        panic!()
    };
    assert_eq!(d.diametro_caneco, Medida::de_decimos(350));
    assert_eq!(d.distancia_caneco_borda, Medida::de_decimos(225));
    assert_eq!(dobradica.pecas_por_unidade, 1);
    assert_eq!(c.item("COR-45").unwrap().pecas_por_unidade, 2);
    assert!(matches!(
        c.item("COR-45").unwrap().regra,
        RegraFuracao::CorredicaTelescopica(_)
    ));
    c.validar().unwrap();
}

#[test]
fn colunas_pelo_nome_em_qualquer_ordem_e_extras_avisam() {
    let bytes = planilha_de(
        vec![
            // Ordem diferente, sem refilo e sem cor, e uma coluna de anotação.
            [
                "Nome",
                "Código",
                "Tem veio",
                "Largura",
                "Comprimento",
                "Espessura",
                "Obs",
            ]
            .iter()
            .map(|s| t(s))
            .collect(),
            vec![
                t("MDF 15"),
                t("MDF-15"),
                t("N"),
                n("1850"),
                n("2750"),
                n("15"),
                t("comprar na Duratex"),
            ],
        ],
        vec![cab_fitas()],
        vec![cab_ferragens()],
    );
    let r = planilha::ler(&bytes, &CatalogoDaEmpresa::default(), None).unwrap();
    let m = r.catalogo.material("MDF-15").unwrap();
    assert_eq!(m.nome, "MDF 15");
    assert_eq!(r.avisos.len(), 1, "{:?}", r.avisos);
    assert!(r.avisos[0].contains("Obs"), "{:?}", r.avisos);
}

#[test]
fn ida_e_volta_pela_exportacao() {
    let c = lido(&boa(), &CatalogoDaEmpresa::default());
    let (bytes, avisos) = exportar(&c, None);
    assert!(avisos.is_empty(), "{avisos:?}");
    let de_novo = lido(&bytes, &c);
    assert_eq!(de_novo, c, "exportar e importar de novo não muda nada");
    assert!(Previa::entre(&c, &de_novo).e_vazia());
}

#[test]
fn exportacao_avisa_o_que_a_planilha_nao_carrega() {
    let mut c = lido(&boa(), &CatalogoDaEmpresa::default());
    let RegraFuracao::DobradicaCaneco(d) = &mut c.itens[0].regra else {
        panic!()
    };
    d.quantidade.0.truncate(1);
    d.quantidade.0[0].ate = None;
    let (_, avisos) = exportar(&c, None);
    assert_eq!(avisos.len(), 1, "{avisos:?}");
    assert!(avisos[0].contains("DOB-35"));
}

#[test]
fn modelo_em_branco_importa_so_as_genericas_e_avisa_dos_exemplos() {
    let r = planilha::ler(&modelo_em_branco(), &CatalogoDaEmpresa::default(), None).unwrap();
    assert!(r.catalogo.materiais.is_empty(), "nenhuma chapa nem fita");
    // As 7 genéricas, todas sem conferência (a planilha não tem essa coluna); a linha EXEMPLO
    // da aba Ferragens não entra.
    let codigos: Vec<&str> = r.catalogo.itens.iter().map(|i| i.codigo.as_str()).collect();
    assert_eq!(
        codigos,
        [
            "GEN-DOB35-RETA",
            "GEN-DOB35-CURVA",
            "GEN-DOB35-SUPERCURVA",
            "GEN-CORR-45",
            "GEN-PUX-128",
            "GEN-PUX-96",
            "GEN-PUX-BOTAO",
        ]
    );
    assert!(r.catalogo.itens.iter().all(|i| i.conferido_em.is_none()));
    let corredica = r
        .catalogo
        .itens
        .iter()
        .find(|i| i.codigo == "GEN-CORR-45")
        .unwrap();
    assert_eq!(corredica.pecas_por_unidade, 2);
    assert_eq!(corredica.forma.altura, Some(Medida::de_mm(45.0).unwrap()));
    assert_eq!(
        corredica.forma.espessura,
        Some(Medida::de_mm(12.7).unwrap())
    );
    // Uma linha de exemplo por aba, a das quatro (a de códigos em outros sistemas entrou depois).
    assert_eq!(
        r.avisos.iter().filter(|a| a.contains("exemplo")).count(),
        4,
        "{:?}",
        r.avisos
    );
}

#[test]
fn o_modelo_em_branco_tem_exemplos_que_valem() {
    // As linhas de exemplo, sem o "EXEMPLO-", precisam ser importáveis: o exemplo que não
    // vale ensina errado.
    let pasta = catalogo::xlsx::ler(&modelo_em_branco(), &Default::default()).unwrap();
    let mut abas: Vec<(String, Linhas)> = Vec::new();
    for a in &pasta.abas {
        let mut linhas = a.linhas.clone();
        for linha in linhas.iter_mut().skip(1) {
            for c in linha.iter_mut() {
                c.valor = c.valor.replace("EXEMPLO-", "X-");
            }
        }
        abas.push((a.nome.clone(), linhas));
    }
    let bytes = escrever(
        &abas
            .iter()
            .map(|(nome, linhas)| AbaParaEscrever {
                nome,
                linhas,
                larguras: &[],
            })
            .collect::<Vec<_>>(),
    );
    let c = lido(&bytes, &CatalogoDaEmpresa::default());
    assert_eq!(c.materiais.len(), 2);
    // A linha de exemplo (agora "X-DOBRADICA") mais as 7 genéricas.
    assert_eq!(c.itens.len(), 8);
}

#[test]
fn reimportar_sobe_a_revisao_so_do_que_mudou_e_a_conferencia_acompanha() {
    let mut atual = lido(&boa(), &CatalogoDaEmpresa::default());
    for i in &mut atual.itens {
        i.conferido_em = Some(Conferencia {
            data: "2026-12-05".into(),
            por: "Felipe".into(),
        });
    }
    // A mesma planilha: nada muda, nada sobe, a conferência fica.
    let igual = lido(&boa(), &atual);
    assert_eq!(igual, atual);

    // Agora a dobradiça muda de medida e o MDF muda de nome; o resto fica.
    let novo = planilha_de(
        vec![
            cab_chapas(),
            vec![
                t("MDF-B18"),
                t("MDF Branco 18 mm TX"),
                n("18"),
                n("2750"),
                n("1850"),
                t("não"),
                n("10"),
                t("#ECE8E0"),
                t("MA-1"),
            ],
            vec![
                t("MDF-M18"),
                t("MDF Madeirado 18"),
                n("18"),
                n("2750"),
                n("1850"),
                t("sim"),
                vazio(),
                vazio(),
                vazio(),
            ],
        ],
        vec![
            cab_fitas(),
            vec![
                t("FITA-B22"),
                t("Fita branca 22"),
                n("22"),
                n("0.45"),
                t("#FFFFFF"),
                t("MDF-B18"),
                t("MA-2"),
            ],
        ],
        vec![
            cab_ferragens(),
            vec![
                t("DOB-35"),
                t("Dobradiça 35"),
                t("dobradiça"),
                t("un"),
                t("dobradica_caneco"),
                t("diametro_caneco=35; distancia_caneco_borda=21"),
                vazio(),
                t("MA-3"),
            ],
            vec![
                t("COR-45"),
                t("Corrediça 45 (par)"),
                t("corrediça"),
                t("par"),
                t("corredica_telescopica"),
                vazio(),
                n("2"),
                vazio(),
            ],
            vec![
                t("PUX-128"),
                t("Puxador 128"),
                t("puxador"),
                t("un"),
                t("puxador"),
                vazio(),
                vazio(),
                vazio(),
            ],
        ],
    );
    let depois = lido(&novo, &atual);
    assert_eq!(depois.material("MDF-B18").unwrap().revisao, 2);
    assert_eq!(depois.material("MDF-M18").unwrap().revisao, 1);
    assert_eq!(depois.material("FITA-B22").unwrap().revisao, 1);
    let dob = depois.item("DOB-35").unwrap();
    assert_eq!(dob.revisao, 2);
    assert_eq!(dob.conferido_em, None, "a regra mudou: confere de novo");
    let cor = depois.item("COR-45").unwrap();
    assert_eq!(cor.revisao, 1);
    assert!(
        cor.conferido_em.is_some(),
        "a regra não mudou: continua conferida"
    );
    assert_eq!(depois.item("PUX-128").unwrap().revisao, 1);

    let previa = Previa::entre(&atual, &depois);
    assert_eq!(previa.novos.len(), 1);
    assert_eq!(previa.novos[0].codigo, "PUX-128");
    assert_eq!(previa.novos[0].tipo, TipoDeItem::Ferragem);
    assert_eq!(previa.alterados.len(), 2);
    let mdf = previa
        .alterados
        .iter()
        .find(|l| l.codigo == "MDF-B18")
        .unwrap();
    assert_eq!(
        mdf.mudancas,
        vec!["nome: MDF Branco 18 → MDF Branco 18 mm TX"]
    );
    assert_eq!(mdf.revisao, 2);
    let dob = previa
        .alterados
        .iter()
        .find(|l| l.codigo == "DOB-35")
        .unwrap();
    assert_eq!(dob.mudancas.len(), 1, "{:?}", dob.mudancas);
    assert!(dob.mudancas[0].starts_with("regra.distancia_caneco_borda: 22,5 → 21"));
    assert!(previa.removidos.is_empty());
    assert_eq!(previa.iguais, 3);
}

#[test]
fn o_que_some_da_planilha_sai_do_catalogo_e_aparece_na_previa() {
    let atual = lido(&boa(), &CatalogoDaEmpresa::default());
    let so_uma = planilha_de(
        vec![
            cab_chapas(),
            vec![
                t("MDF-B18"),
                t("MDF Branco 18"),
                n("18"),
                n("2750"),
                n("1850"),
                t("não"),
                n("10"),
                t("#ECE8E0"),
                t("MA-1"),
            ],
        ],
        vec![cab_fitas()],
        vec![cab_ferragens()],
    );
    let novo = lido(&so_uma, &atual);
    assert_eq!(novo.materiais.len(), 1);
    assert!(novo.itens.is_empty());
    let previa = Previa::entre(&atual, &novo);
    assert_eq!(previa.removidos.len(), 4);
    assert_eq!(previa.iguais, 1);
    assert!(previa.novos.is_empty() && previa.alterados.is_empty());
}

fn erros_de(bytes: &[u8]) -> Vec<planilha::ErroDeLinha> {
    match planilha::ler(bytes, &CatalogoDaEmpresa::default(), None) {
        Err(ErroPlanilha::Linhas { erros, .. }) => erros,
        outro => panic!("esperava erros de linha, veio {outro:?}"),
    }
}

#[test]
fn uma_linha_com_erro_recusa_a_planilha_toda_e_lista_todos_os_erros() {
    let bytes = planilha_de(
        vec![
            cab_chapas(),
            // Linha 2: boa.
            vec![
                t("MDF-B18"),
                t("MDF Branco 18"),
                n("18"),
                n("2750"),
                n("1850"),
                t("não"),
                vazio(),
                vazio(),
                vazio(),
            ],
            // Linha 3: espessura em texto, veio que não é sim nem não, largura vazia.
            vec![
                t("MDF-X"),
                t("Ruim"),
                t("dezoito"),
                n("2750"),
                vazio(),
                t("talvez"),
                vazio(),
                vazio(),
                vazio(),
            ],
            // Linha 4: código repetido da linha 2.
            vec![
                t("MDF-B18"),
                t("Repetida"),
                n("15"),
                n("2750"),
                n("1850"),
                t("não"),
                vazio(),
                vazio(),
                vazio(),
            ],
        ],
        vec![
            cab_fitas(),
            // Linha 2: fita que combina com chapa que não existe.
            vec![
                t("FITA-1"),
                t("Fita"),
                n("22"),
                n("0.45"),
                vazio(),
                t("NAO-EXISTE"),
                vazio(),
            ],
        ],
        vec![
            cab_ferragens(),
            // Linha 2: modelo de regra inexistente.
            vec![
                t("F-1"),
                t("Coisa"),
                t("x"),
                t("un"),
                t("furadeira"),
                vazio(),
                vazio(),
                vazio(),
            ],
            // Linha 3: corrediça com comprimento mínimo maior que o máximo.
            vec![
                t("F-2"),
                t("Corrediça"),
                t("x"),
                t("par"),
                t("corredica_telescopica"),
                t("comprimento_minimo=700; comprimento_maximo=300"),
                vazio(),
                vazio(),
            ],
        ],
    );
    let erros = erros_de(&bytes);
    let tem = |aba: &str, linha: usize, coluna: &str| {
        erros
            .iter()
            .any(|e| e.aba == aba && e.linha == linha && e.coluna.contains(coluna))
    };
    assert!(tem("Chapas", 3, "espessura"), "{erros:#?}");
    assert!(tem("Chapas", 3, "largura"), "{erros:#?}");
    assert!(tem("Chapas", 3, "veio"), "{erros:#?}");
    assert!(tem("Chapas", 4, "código"), "{erros:#?}");
    assert!(tem("Fitas", 2, "chapa"), "{erros:#?}");
    assert!(tem("Ferragens", 2, "modelo"), "{erros:#?}");
    assert!(tem("Ferragens", 3, "medidas"), "{erros:#?}");
    // A linha 2 das chapas está boa e não aparece.
    assert!(!erros.iter().any(|e| e.aba == "Chapas" && e.linha == 2));
    // As mensagens ajudam: dizem o valor ou o que vale.
    let msg = erros
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(msg.contains("\"dezoito\" não é um número"), "{msg}");
    assert!(msg.contains("minifix"), "{msg}");
}

#[test]
fn medidas_fora_do_que_vale() {
    let bytes = planilha_de(
        vec![
            cab_chapas(),
            vec![
                t("A"),
                t("A"),
                n("0"),
                n("2750"),
                n("1850"),
                t("sim"),
                n("-1"),
                vazio(),
                vazio(),
            ],
            vec![
                t("B"),
                t("B"),
                n("18"),
                n("999999"),
                n("1850"),
                t("sim"),
                vazio(),
                t("azul"),
                vazio(),
            ],
            vec![
                t("C"),
                t("C"),
                t("2.750"),
                n("2750"),
                n("1850"),
                t("sim"),
                vazio(),
                vazio(),
                vazio(),
            ],
        ],
        vec![cab_fitas()],
        vec![cab_ferragens()],
    );
    let erros = erros_de(&bytes);
    let motivo = |linha: usize, coluna: &str| {
        erros
            .iter()
            .find(|e| e.linha == linha && e.coluna.contains(coluna))
            .map(|e| e.motivo.clone())
            .unwrap_or_else(|| panic!("sem erro em {linha}/{coluna}: {erros:#?}"))
    };
    assert!(motivo(2, "espessura").contains("fora do que vale"));
    assert!(motivo(2, "refilo").contains("fora do que vale"));
    assert!(motivo(3, "comprimento").contains("fora do que vale"));
    assert!(motivo(3, "cor").contains("#RRGGBB"));
    assert!(motivo(4, "espessura").contains("ambíguo"));
}

#[test]
fn aba_ou_coluna_que_falta() {
    let so_chapas = escrever(&[AbaParaEscrever {
        nome: "Chapas",
        linhas: &[cab_chapas()],
        larguras: &[],
    }]);
    assert_eq!(
        planilha::ler(&so_chapas, &CatalogoDaEmpresa::default(), None),
        Err(ErroPlanilha::AbaAusente("Fitas"))
    );
    let sem_largura = planilha_de(
        vec![vec![t("código"), t("nome"), t("espessura")]],
        vec![cab_fitas()],
        vec![cab_ferragens()],
    );
    let erro = planilha::ler(&sem_largura, &CatalogoDaEmpresa::default(), None).unwrap_err();
    assert!(matches!(
        erro,
        ErroPlanilha::ColunaAusente {
            aba: "Chapas",
            coluna: "comprimento (mm)"
        }
    ));
    assert!(erro.to_string().contains("comprimento"));
}

#[test]
fn arquivo_que_nao_e_planilha() {
    let erro = planilha::ler(b"codigo;nome\nA;B", &CatalogoDaEmpresa::default(), None).unwrap_err();
    assert!(matches!(erro, ErroPlanilha::Arquivo(_)));
    assert!(erro.to_string().contains(".xlsx"), "{erro}");
}

#[test]
fn json_do_catalogo_ida_e_volta_e_recusas() {
    let c = lido(&boa(), &CatalogoDaEmpresa::default());
    let json = c.para_json();
    assert_eq!(CatalogoDaEmpresa::de_json(&json).unwrap(), c);
    assert!(matches!(
        CatalogoDaEmpresa::de_json("{"),
        Err(ErroCatalogo::JsonInvalido(_))
    ));
    let nova = json.replacen("\"versao\": 1", "\"versao\": 99", 1);
    assert!(matches!(
        CatalogoDaEmpresa::de_json(&nova),
        Err(ErroCatalogo::VersaoNova { do_arquivo: 99, .. })
    ));
    // Código repetido num JSON editado à mão.
    let mut repetido = c.clone();
    repetido.materiais.push(repetido.materiais[0].clone());
    assert!(matches!(
        CatalogoDaEmpresa::de_json(&repetido.para_json()),
        Err(ErroCatalogo::Invalido(_))
    ));
}

#[test]
fn o_catalogo_entra_num_projeto() {
    // O que a planilha produz é aceito pela transação do projeto (a mesma conferência que
    // vai valer ao copiar o item para o projeto).
    let c = lido(&boa(), &CatalogoDaEmpresa::default());
    let mut projeto = modelo::Projeto::novo("teste");
    projeto
        .transacao("Copiar catálogo", |tx| {
            for m in &c.materiais {
                tx.inserir(m.clone());
            }
            for i in &c.itens {
                tx.inserir(i.clone());
            }
            Ok(())
        })
        .unwrap();
    assert_eq!(projeto.materiais().len(), 3);
    assert_eq!(projeto.itens_ferragem().len(), 2);
}

// ------------------------------------------------------------------ pistão

fn planilha_de_pistoes() -> Vec<u8> {
    planilha_de(
        vec![cab_chapas()],
        vec![cab_fitas()],
        vec![
            cab_ferragens(),
            vec![
                t("PIS-80"),
                t("Pistão a gás 80 N"),
                t("pistão"),
                t("un"),
                t("pistao"),
                vazio(),
                vazio(),
                vazio(),
            ],
            vec![
                t("PIS-120"),
                t("Pistão a gás 120 N"),
                t("pistão"),
                t("un"),
                t("pistao"),
                t(
                    "distancia_topo_frente=120; distancia_topo_lateral=90; distancia_entre_furos=40; profundidade_furo_frente=7,5",
                ),
                n("2"),
                vazio(),
            ],
        ],
    )
}

#[test]
fn a_planilha_aceita_o_modelo_pistao() {
    let r = planilha::ler(&planilha_de_pistoes(), &CatalogoDaEmpresa::default(), None).unwrap();
    assert!(r.avisos.is_empty(), "{:?}", r.avisos);
    let c = r.catalogo;
    // Sem medidas, o valor inicial do modelo.
    assert_eq!(c.item("PIS-80").unwrap().regra, RegraFuracao::pistao());
    // Com medidas, o valor inicial com elas por cima.
    let RegraFuracao::Pistao(p) = &c.item("PIS-120").unwrap().regra else {
        panic!("{:?}", c.item("PIS-120"))
    };
    assert_eq!(p.distancia_topo_frente, Medida::de_decimos(1200));
    assert_eq!(p.distancia_topo_lateral, Medida::de_decimos(900));
    assert_eq!(p.distancia_entre_furos, Medida::de_decimos(400));
    assert_eq!(p.profundidade_furo_frente, Medida::de_decimos(75));
    // O resto continua o valor inicial.
    let RegraFuracao::Pistao(inicial) = RegraFuracao::pistao() else {
        unreachable!()
    };
    assert_eq!(p.diametro_furo, inicial.diametro_furo);
    assert_eq!(p.distancia_lateral_frente, inicial.distancia_lateral_frente);
    assert_eq!(c.item("PIS-120").unwrap().pecas_por_unidade, 2);
    c.validar().unwrap();
}

#[test]
fn pistao_ida_e_volta_pela_exportacao() {
    let c = lido(&planilha_de_pistoes(), &CatalogoDaEmpresa::default());
    let (bytes, avisos) = exportar(&c, None);
    assert!(avisos.is_empty(), "{avisos:?}");
    assert_eq!(lido(&bytes, &c), c);
}

#[test]
fn pistao_com_campo_que_nao_existe_diz_quais_existem() {
    let bytes = planilha_de(
        vec![cab_chapas()],
        vec![cab_fitas()],
        vec![
            cab_ferragens(),
            vec![
                t("PIS-80"),
                t("Pistão"),
                t("pistão"),
                t("un"),
                t("pistao"),
                t("entre_furos=32"),
                vazio(),
                vazio(),
            ],
        ],
    );
    let e = planilha::ler(&bytes, &CatalogoDaEmpresa::default(), None).unwrap_err();
    let texto = format!("{e:?}");
    assert!(texto.contains("distancia_topo_lateral"), "{texto}");
    assert!(texto.contains("distancia_topo_frente"), "{texto}");
}

// ------------------------------------------------------------------ trilho e roldanas (porta de correr)

fn planilha_de_correr() -> Vec<u8> {
    planilha_de(
        vec![cab_chapas()],
        vec![cab_fitas()],
        vec![
            cab_ferragens(),
            vec![
                t("TRI-2P"),
                t("Trilho de correr 2 planos (a conferir)"),
                t("trilho"),
                t("jogo"),
                t("trilho"),
                t("largura=50; desconto_altura=35; distancia_entre_planos=24; planos=2"),
                n("2"),
                vazio(),
            ],
            vec![
                t("ROL-2"),
                t("Kit de roldanas (a conferir)"),
                t("roldana"),
                t("kit"),
                t("sem usinagem"),
                vazio(),
                vazio(),
                vazio(),
            ],
        ],
    )
}

#[test]
fn a_planilha_aceita_o_trilho_e_o_item_sem_usinagem() {
    let r = planilha::ler(&planilha_de_correr(), &CatalogoDaEmpresa::default(), None).unwrap();
    assert!(r.avisos.is_empty(), "{:?}", r.avisos);
    let c = r.catalogo;
    let RegraFuracao::Trilho(t) = &c.item("TRI-2P").unwrap().regra else {
        panic!("{:?}", c.item("TRI-2P"))
    };
    assert_eq!(t.largura, Medida::de_decimos(500));
    assert_eq!(t.desconto_altura, Medida::de_decimos(350));
    assert_eq!(t.distancia_entre_planos, Medida::de_decimos(240));
    assert_eq!(t.planos, 2);
    // O que a planilha não diz fica no valor inicial (a fixação por parafusos).
    let RegraFuracao::Trilho(inicial) = RegraFuracao::trilho() else {
        unreachable!()
    };
    assert_eq!(t.fixacao, inicial.fixacao);
    assert_eq!(c.item("TRI-2P").unwrap().pecas_por_unidade, 2);
    assert_eq!(c.item("ROL-2").unwrap().regra, RegraFuracao::sem_usinagem());
    c.validar().unwrap();
}

#[test]
fn trilho_e_roldanas_ida_e_volta_pela_exportacao() {
    let c = lido(&planilha_de_correr(), &CatalogoDaEmpresa::default());
    let (bytes, avisos) = exportar(&c, None);
    assert!(avisos.is_empty(), "{avisos:?}");
    assert_eq!(lido(&bytes, &c), c);
}

fn planilha_de_cabideiro() -> Vec<u8> {
    planilha_de(
        vec![cab_chapas()],
        vec![cab_fitas()],
        vec![
            cab_ferragens(),
            vec![
                t("TUB-30"),
                t("Tubo cabideiro oblongo 30x15 (a conferir)"),
                t("tubo de cabideiro"),
                t("un"),
                t("tubo cabideiro"),
                vazio(),
                n("1"),
                vazio(),
            ],
            vec![
                t("TUB-30-6"),
                t("Tubo cabideiro, 6 mm de desconto"),
                t("tubo de cabideiro"),
                t("un"),
                t("tubo_cabideiro"),
                t("comprimento_desconto=6"),
                n("1"),
                vazio(),
            ],
            vec![
                t("SUP-30"),
                t("Suporte lateral para tubo oblongo (a conferir)"),
                t("suporte de cabideiro"),
                t("par"),
                t("suporte cabideiro"),
                vazio(),
                n("2"),
                vazio(),
            ],
        ],
    )
}

#[test]
fn a_planilha_aceita_o_tubo_e_o_suporte_do_cabideiro() {
    let r = planilha::ler(
        &planilha_de_cabideiro(),
        &CatalogoDaEmpresa::default(),
        None,
    )
    .unwrap();
    assert!(r.avisos.is_empty(), "{:?}", r.avisos);
    let c = r.catalogo;
    assert_eq!(
        c.item("TUB-30").unwrap().regra,
        RegraFuracao::tubo_cabideiro()
    );
    assert_eq!(
        c.item("SUP-30").unwrap().regra,
        RegraFuracao::suporte_cabideiro()
    );
    // A medida da planilha sobrescreve só o campo que ela diz.
    let RegraFuracao::TuboCabideiro(t) = &c.item("TUB-30-6").unwrap().regra else {
        panic!("{:?}", c.item("TUB-30-6"))
    };
    assert_eq!(t.comprimento_desconto, Medida::de_decimos(60));
    let RegraFuracao::TuboCabideiro(inicial) = RegraFuracao::tubo_cabideiro() else {
        unreachable!()
    };
    assert_eq!(t.distancia_topo, inicial.distancia_topo);
    assert_eq!(c.item("SUP-30").unwrap().pecas_por_unidade, 2);
    c.validar().unwrap();
}

#[test]
fn tubo_e_suporte_do_cabideiro_ida_e_volta_pela_exportacao() {
    let c = lido(&planilha_de_cabideiro(), &CatalogoDaEmpresa::default());
    let (bytes, avisos) = exportar(&c, None);
    assert!(avisos.is_empty(), "{avisos:?}");
    assert_eq!(lido(&bytes, &c), c);
}

#[test]
fn trilho_com_largura_que_nao_cabe_os_planos_e_recusado() {
    // 3 planos a 22 mm pedem pelo menos 44 mm: com 30 mm de largura o modelo recusa.
    let bytes = planilha_de(
        vec![cab_chapas()],
        vec![cab_fitas()],
        vec![
            cab_ferragens(),
            vec![
                t("TRI-3P"),
                t("Trilho de 3 planos"),
                t("trilho"),
                t("jogo"),
                t("trilho"),
                t("planos=3; largura=30"),
                vazio(),
                vazio(),
            ],
        ],
    );
    let resultado = planilha::ler(&bytes, &CatalogoDaEmpresa::default(), None);
    let recusou = match resultado {
        Err(_) => true,
        Ok(r) => r.catalogo.validar().is_err(),
    };
    assert!(recusou);
}

/// N5 da revisão: o trilho do motor é um conjunto de duas metades; com "Peças por unidade"
/// diferente de 2 a lista de compras sairia com o dobro (ou a metade): a importação avisa.
#[test]
fn trilho_com_pecas_por_unidade_diferente_de_2_avisa() {
    for pecas in [vazio(), n("1"), n("4")] {
        let bytes = planilha_de(
            vec![cab_chapas()],
            vec![cab_fitas()],
            vec![
                cab_ferragens(),
                vec![
                    t("TRI-2P"),
                    t("Trilho de correr 2 planos (a conferir)"),
                    t("trilho"),
                    t("jogo"),
                    t("trilho"),
                    vazio(),
                    pecas,
                    vazio(),
                ],
            ],
        );
        let r = planilha::ler(&bytes, &CatalogoDaEmpresa::default(), None).unwrap();
        assert_eq!(r.avisos.len(), 1, "{:?}", r.avisos);
        assert!(
            r.avisos[0].contains("conjunto de 2 peças") && r.avisos[0].contains("linha"),
            "{:?}",
            r.avisos
        );
        // O item entra mesmo assim (é aviso, não erro).
        assert!(r.catalogo.item("TRI-2P").is_some());
    }
}

// ------------------------------------------------------------------ dobradiça de ligação e ferragens de canto

fn planilha_de_canto() -> Vec<u8> {
    planilha_de(
        vec![cab_chapas()],
        vec![cab_fitas()],
        vec![
            cab_ferragens(),
            vec![
                t("DLI-1"),
                t("Dobradiça de ligação"),
                t("dobradiça de ligação"),
                t("un"),
                t("ligacao"),
                vazio(),
                n("2"),
                vazio(),
            ],
            vec![
                t("CAR-1"),
                t("Carrossel"),
                t("ferragem de canto"),
                t("un"),
                t("carrossel"),
                vazio(),
                n("1"),
                vazio(),
            ],
            vec![
                t("MLU-1"),
                t("Meia-lua"),
                t("ferragem de canto"),
                t("un"),
                t("meia_lua"),
                vazio(),
                n("1"),
                vazio(),
            ],
            vec![
                t("CMG-1"),
                t("Canto mágico"),
                t("ferragem de canto"),
                t("un"),
                t("canto_magico"),
                vazio(),
                n("1"),
                vazio(),
            ],
            vec![
                t("MLU-2"),
                t("Meia-lua com distância"),
                t("ferragem de canto"),
                t("un"),
                t("carrossel"),
                t("tipo=meia_lua; distancia_lado=200"),
                n("1"),
                vazio(),
            ],
        ],
    )
}

#[test]
fn a_planilha_aceita_a_dobradica_de_ligacao_e_as_ferragens_de_canto() {
    let r = planilha::ler(&planilha_de_canto(), &CatalogoDaEmpresa::default(), None).unwrap();
    assert!(r.avisos.is_empty(), "{:?}", r.avisos);
    let c = r.catalogo;
    assert_eq!(
        c.item("DLI-1").unwrap().regra,
        RegraFuracao::dobradica_de_ligacao()
    );
    assert_eq!(c.item("CAR-1").unwrap().regra, RegraFuracao::carrossel());
    assert_eq!(c.item("MLU-1").unwrap().regra, RegraFuracao::meia_lua());
    assert_eq!(c.item("CMG-1").unwrap().regra, RegraFuracao::canto_magico());
    // `tipo=meia_lua` numa linha de carrossel troca o tipo e parte da tabela da meia-lua; a
    // medida da linha ganha por cima.
    let RegraFuracao::FerragemDeCanto(f) = &c.item("MLU-2").unwrap().regra else {
        panic!("{:?}", c.item("MLU-2"))
    };
    assert_eq!(
        *f,
        modelo::RegraFerragemDeCanto {
            distancia_lado: Medida::de_decimos(2000),
            ..modelo::RegraFerragemDeCanto::do_tipo(modelo::TipoFerragemDeCanto::MeiaLua)
        }
    );
    assert_eq!(c.item("DLI-1").unwrap().pecas_por_unidade, 2);
    c.validar().unwrap();
}

#[test]
fn dobradica_de_ligacao_e_ferragens_de_canto_ida_e_volta_pela_exportacao() {
    let c = lido(&planilha_de_canto(), &CatalogoDaEmpresa::default());
    let (bytes, avisos) = exportar(&c, None);
    assert!(avisos.is_empty(), "{avisos:?}");
    assert_eq!(lido(&bytes, &c), c);
}

// ------------------------------------------------------------------ coluna forma (T2)

/// Cabeçalho da aba Ferragens com a coluna `forma` depois de "medidas da regra".
fn cab_ferragens_com_forma() -> Vec<Celula> {
    [
        "código",
        "nome",
        "tipo",
        "unidade",
        "modelo de regra",
        "medidas da regra",
        "forma",
        "peças por unidade",
        "código no Marcenaria App",
    ]
    .iter()
    .map(|s| t(s))
    .collect()
}

/// Planilha só com uma ferragem de puxador, cuja coluna `forma` é `forma`.
fn planilha_com_forma(forma: &str) -> Vec<u8> {
    planilha_de(
        vec![cab_chapas()],
        vec![cab_fitas()],
        vec![
            cab_ferragens_com_forma(),
            vec![
                t("PUX-1"),
                t("Puxador 128"),
                t("puxador"),
                t("un"),
                t("puxador"),
                vazio(),
                t(forma),
                vazio(),
                vazio(),
            ],
        ],
    )
}

#[test]
fn coluna_forma_entra_no_item_e_a_exportacao_escreve_de_volta() {
    let bytes = planilha_com_forma("perfil=barra; Comprimento=160; secao=12,5; afastamento=30");
    let c = lido(&bytes, &CatalogoDaEmpresa::default());
    let forma = &c.item("PUX-1").unwrap().forma;
    assert_eq!(forma.perfil, Some(modelo::PerfilPuxador::Barra));
    assert_eq!(forma.comprimento, Some(Medida::de_mm(160.0).unwrap()));
    assert_eq!(forma.secao, Some(Medida::de_mm(12.5).unwrap()));
    assert_eq!(forma.afastamento, Some(Medida::de_mm(30.0).unwrap()));
    assert!(forma.altura.is_none(), "o que não vem fica ausente");

    // Exportar escreve a forma só com o que está presente, na ordem dos campos, e importar de
    // novo dá o mesmo item (ida e volta).
    let (exportada, avisos) = exportar(&c, None);
    assert!(avisos.is_empty(), "{avisos:?}");
    let pasta = catalogo::xlsx::ler(&exportada, &Default::default()).unwrap();
    let celula = &pasta.aba(ABA_FERRAGENS).unwrap().linhas[1][6].valor;
    assert_eq!(
        celula,
        "perfil=barra; comprimento=160; secao=12,5; afastamento=30"
    );
    assert_eq!(
        lido(&exportada, &c),
        c,
        "exportar e importar de novo não muda nada"
    );
}

#[test]
fn largura_e_diametro_da_forma_voltam_na_planilha() {
    // Os dois campos que o desenho 3D usa (largura do trilho e do pistão, diâmetro do pistão) entram
    // no item e saem na exportação, na ordem dos campos, e importar de novo dá o mesmo item.
    let bytes = planilha_com_forma("largura=40; diametro=16");
    let c = lido(&bytes, &CatalogoDaEmpresa::default());
    let forma = &c.item("PUX-1").unwrap().forma;
    assert_eq!(forma.largura, Some(Medida::de_mm(40.0).unwrap()));
    assert_eq!(forma.diametro, Some(Medida::de_mm(16.0).unwrap()));
    assert!(forma.altura.is_none(), "o que não vem fica ausente");

    let (exportada, avisos) = exportar(&c, None);
    assert!(avisos.is_empty(), "{avisos:?}");
    let pasta = catalogo::xlsx::ler(&exportada, &Default::default()).unwrap();
    let celula = &pasta.aba(ABA_FERRAGENS).unwrap().linhas[1][6].valor;
    assert_eq!(celula, "largura=40; diametro=16");
    assert_eq!(
        lido(&exportada, &c),
        c,
        "exportar e importar de novo não muda nada"
    );
}

/// A planilha de antes da coluna `forma`: o mesmo puxador, sem a coluna.
fn planilha_sem_coluna_forma() -> Vec<u8> {
    planilha_de(
        vec![cab_chapas()],
        vec![cab_fitas()],
        vec![
            cab_ferragens(),
            vec![
                t("PUX-1"),
                t("Puxador 128"),
                t("puxador"),
                t("un"),
                t("puxador"),
                vazio(),
                vazio(),
                vazio(),
            ],
        ],
    )
}

/// Sem a coluna `forma` a planilha é a fonte do catálogo: o item fica sem forma, e uma planilha
/// antiga reimportada sobre um catálogo que tinha forma apaga essa forma e sobe a revisão. Não é
/// herança: a forma não vem do catálogo atual (a planilha manda). A conferência não muda, porque a
/// furação não mudou (ver a regra de conferência em `reimportar_sobe_a_revisao...`).
#[test]
fn sem_a_coluna_forma_a_reimportacao_apaga_a_forma_e_sobe_a_revisao() {
    let com_forma = lido(
        &planilha_com_forma("perfil=barra; comprimento=160; secao=12"),
        &CatalogoDaEmpresa::default(),
    );
    let antes = com_forma.item("PUX-1").unwrap();
    assert!(!antes.forma.e_vazia(), "o catálogo começa com forma");

    let reimportado = lido(&planilha_sem_coluna_forma(), &com_forma);
    let depois = reimportado.item("PUX-1").unwrap();
    assert!(
        depois.forma.e_vazia(),
        "a planilha sem a coluna não traz forma"
    );
    assert_eq!(
        depois.revisao,
        antes.revisao + 1,
        "a forma mudou, então a revisão sobe"
    );
}

#[test]
fn coluna_forma_vazia_e_forma_padrao_e_a_exportacao_deixa_a_celula_em_branco() {
    let c = lido(&planilha_com_forma(""), &CatalogoDaEmpresa::default());
    assert!(c.item("PUX-1").unwrap().forma.e_vazia());
    let (exportada, _) = exportar(&c, None);
    let pasta = catalogo::xlsx::ler(&exportada, &Default::default()).unwrap();
    assert_eq!(pasta.aba(ABA_FERRAGENS).unwrap().linhas[1][6].valor, "");
}

#[test]
fn coluna_forma_recusa_chave_desconhecida_com_a_coluna_certa() {
    let erros = erros_de(&planilha_com_forma("tamanho=3"));
    assert_eq!(erros.len(), 1, "{erros:?}");
    assert_eq!(erros[0].coluna, "forma");
    assert_eq!(erros[0].linha, 2);
    assert!(erros[0].motivo.contains("não existe na forma"), "{erros:?}");
    assert!(
        erros[0].motivo.contains("comprimento"),
        "diz os campos aceitos"
    );
}

#[test]
fn coluna_forma_recusa_valor_zero_ou_negativo_e_perfil_invalido() {
    for forma in ["comprimento=0", "secao=-3", "afastamento=0; altura=0,0"] {
        let erros = erros_de(&planilha_com_forma(forma));
        assert!(
            erros.iter().all(|e| e.coluna == "forma") && !erros.is_empty(),
            "{forma}: {erros:?}"
        );
        assert!(
            erros.iter().any(|e| e.motivo.contains("maior que zero")),
            "{forma}: {erros:?}"
        );
    }
    let erros = erros_de(&planilha_com_forma("perfil=gaveta"));
    assert_eq!(erros.len(), 1, "{erros:?}");
    assert_eq!(erros[0].coluna, "forma");
    assert!(erros[0].motivo.contains("barra, alca, concha nem botao"));
}

#[test]
fn coluna_forma_recusa_texto_no_lugar_de_medida_e_campo_repetido() {
    let erros = erros_de(&planilha_com_forma("comprimento=longo"));
    assert_eq!(erros.len(), 1, "{erros:?}");
    assert_eq!(erros[0].coluna, "forma");
    let erros = erros_de(&planilha_com_forma("secao=12; secao=13"));
    assert_eq!(erros.len(), 1, "{erros:?}");
    assert!(erros[0].motivo.contains("mais de uma vez"));
}

#[test]
fn mudar_so_a_forma_sobe_a_revisao_e_a_conferencia_fica() {
    let mut atual = lido(
        &planilha_com_forma("comprimento=160"),
        &CatalogoDaEmpresa::default(),
    );
    atual.itens[0].conferido_em = Some(Conferencia {
        data: "2026-12-05".into(),
        por: "Felipe".into(),
    });
    let revisao_antes = atual.item("PUX-1").unwrap().revisao;
    let nova = lido(&planilha_com_forma("comprimento=192; secao=12"), &atual);
    let item = nova.item("PUX-1").unwrap();
    assert_eq!(
        item.regra,
        atual.item("PUX-1").unwrap().regra,
        "a regra não mudou"
    );
    assert_eq!(
        item.revisao,
        revisao_antes + 1,
        "a forma mudou: a revisão sobe"
    );
    assert_eq!(
        item.conferido_em.as_ref().map(|c| c.por.as_str()),
        Some("Felipe"),
        "a forma não é a regra: a conferência fica"
    );
}

#[test]
fn planilha_sem_a_coluna_forma_importa_igual_e_sem_forma() {
    // A planilha antiga (sem a coluna) não tem forma nenhuma; a exportação nova escreve a
    // coluna vazia e importa de volta igual.
    let c = lido(&boa(), &CatalogoDaEmpresa::default());
    assert!(c.itens.iter().all(|i| i.forma.e_vazia()));
    let (exportada, _) = exportar(&c, None);
    assert_eq!(lido(&exportada, &c), c);
}
