//! A ficha técnica da furação (`ficha::medidas_da_regra`), a conferência da ferragem no catálogo
//! (`definir_conferencia`, `ultimo_conferente`, `nova_conferencia`) e a herança da planilha
//! refeita contra um catálogo novo (`PlanilhaLida::refazer_heranca`).

use catalogo::ficha::{MedidaDaFicha, fura, medidas_da_regra, nova_conferencia};
use catalogo::{CatalogoDaEmpresa, exportar, planilha};
use modelo::{
    Conferencia, FaixaQuantidade, FixacaoDeCanto, FixacaoTrilho, ItemFerragem, LadoDeReferencia,
    Material, Medida, ProfundidadeTambor, ReferenciaDeProfundidade, RegraCavilha,
    RegraCorredicaTelescopica, RegraDobradicaCaneco, RegraDobradicaDeLigacao, RegraFerragemDeCanto,
    RegraFuracao, RegraMinifix, RegraParafusoMontagem, RegraPistao, RegraPuxador,
    RegraSuporteCabideiro, RegraSuportePrateleira, RegraTrilho, RegraTuboCabideiro, Sobreposicao,
    TabelaQuantidade, TipoFerragemDeCanto, TipoMaterial,
};

fn mm(v: f64) -> Medida {
    Medida::de_mm(v).expect("medida válida")
}

fn linha<'a>(linhas: &'a [MedidaDaFicha], nome: &str) -> &'a str {
    linhas
        .iter()
        .find(|l| l.nome == nome)
        .unwrap_or_else(|| panic!("falta a linha {nome:?} em {linhas:?}"))
        .valor
        .as_str()
}

fn faixa(ate: Option<f64>, quantidade: u8) -> FaixaQuantidade {
    FaixaQuantidade {
        ate: ate.map(mm),
        quantidade,
    }
}

fn marca(data: &str, por: &str) -> Conferencia {
    Conferencia {
        data: data.into(),
        por: por.into(),
    }
}

fn chapa(codigo: &str) -> Material {
    Material {
        nome: format!("Chapa {codigo}"),
        codigo: codigo.into(),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Chapa {
            espessura: Medida::de_decimos(180),
            comprimento: Medida::de_decimos(27500),
            largura: Medida::de_decimos(18500),
            tem_veio: false,
            refilo: Medida::ZERO,
        },
        cor: Some([200, 200, 200]),
        textura: None,
        aparencia: None,
    }
}

fn item(codigo: &str, regra: RegraFuracao) -> ItemFerragem {
    ItemFerragem {
        forma: Default::default(),
        nome: format!("Ferragem {codigo}"),
        codigo: codigo.into(),
        revisao: 1,
        tipo: "ferragem".into(),
        unidade: "un".into(),
        pecas_por_unidade: 1,
        codigos_externos: Default::default(),
        regra,
        conferido_em: None,
    }
}

fn catalogo(itens: Vec<ItemFerragem>) -> CatalogoDaEmpresa {
    CatalogoDaEmpresa {
        materiais: vec![chapa("MDF-B18")],
        itens,
        ..CatalogoDaEmpresa::default()
    }
}

// ------------------------------------------------------------------ a ficha

#[test]
fn minifix_tem_as_linhas_da_regra_com_faixas_e_tambor() {
    let r = RegraMinifix {
        diametro_tambor: mm(15.0),
        distancia_centro_borda: mm(9.5),
        profundidade_tambor: vec![
            ProfundidadeTambor {
                espessura_minima: mm(15.0),
                profundidade: mm(12.5),
            },
            ProfundidadeTambor {
                espessura_minima: mm(18.0),
                profundidade: mm(14.0),
            },
        ],
        diametro_haste: mm(5.0),
        profundidade_haste: mm(34.0),
        diametro_pino: mm(5.0),
        profundidade_pino: mm(12.0),
        quantidade: TabelaQuantidade(vec![faixa(Some(400.0), 2), faixa(None, 3)]),
        distancia_extremas: mm(100.0),
    };
    let v = medidas_da_regra(&RegraFuracao::Minifix(r));
    assert_eq!(v.len(), 11, "{v:?}");
    assert_eq!(linha(&v, "Diâmetro do tambor"), "15 mm");
    assert_eq!(linha(&v, "Centro do tambor até a borda"), "9,5 mm");
    assert_eq!(
        linha(&v, "Profundidade do tambor, chapa a partir de 15 mm"),
        "12,5 mm"
    );
    assert_eq!(
        linha(&v, "Profundidade do tambor, chapa a partir de 18 mm"),
        "14 mm"
    );
    assert_eq!(
        linha(&v, "Quantidade, profundidade da junção até 400 mm"),
        "2"
    );
    assert_eq!(
        linha(&v, "Quantidade, profundidade da junção acima de 400 mm"),
        "3"
    );
    assert_eq!(
        linha(&v, "Primeiro e último minifix até a ponta da junção"),
        "100 mm"
    );
}

#[test]
fn faixa_aberta_unica_vira_qualquer_profundidade_da_juncao() {
    let r = RegraMinifix {
        quantidade: TabelaQuantidade(vec![faixa(None, 3)]),
        ..RegraMinifix::default()
    };
    let v = medidas_da_regra(&RegraFuracao::Minifix(r));
    assert_eq!(
        linha(&v, "Quantidade, qualquer profundidade da junção"),
        "3"
    );
    assert!(v.iter().all(|l| !l.nome.contains("acima de")));
}

#[test]
fn medida_com_centesimo_sai_inteira_com_virgula() {
    let r = RegraFuracao::Puxador(RegraPuxador {
        diametro: mm(12.75),
        entre_furos: mm(128.0),
    });
    let v = medidas_da_regra(&r);
    assert_eq!(v.len(), 2, "{v:?}");
    assert_eq!(linha(&v, "Diâmetro do furo"), "12,75 mm");
    assert_eq!(linha(&v, "Distância entre os furos"), "128 mm");
}

#[test]
fn dobradica_caneco_tem_sobreposicao_e_faixas_de_porta() {
    let r = RegraDobradicaCaneco {
        sobreposicao: Sobreposicao::Meia,
        quantidade: TabelaQuantidade(vec![faixa(Some(900.0), 2), faixa(None, 3)]),
        ..RegraDobradicaCaneco::default()
    };
    let v = medidas_da_regra(&RegraFuracao::DobradicaCaneco(r));
    assert_eq!(v.len(), 11, "{v:?}");
    assert_eq!(linha(&v, "Sobreposição"), "meia");
    assert_eq!(linha(&v, "Quantidade, altura da porta até 900 mm"), "2");
    assert_eq!(
        linha(&v, "Quantidade, altura da porta acima de 900 mm"),
        "3"
    );
}

#[test]
fn parafuso_escareado_sai_como_sim_e_nao() {
    let escareado = RegraParafusoMontagem {
        escareado: true,
        ..RegraParafusoMontagem::default()
    };
    let v = medidas_da_regra(&RegraFuracao::ParafusoMontagem(escareado));
    assert_eq!(v.len(), 4, "{v:?}");
    assert_eq!(linha(&v, "Escareado"), "sim");
    let embutido = RegraParafusoMontagem {
        escareado: false,
        ..RegraParafusoMontagem::default()
    };
    let v = medidas_da_regra(&RegraFuracao::ParafusoMontagem(embutido));
    assert_eq!(linha(&v, "Escareado"), "não");
}

#[test]
fn trilho_com_canal_tem_fixacao_e_medidas_do_canal() {
    let r = RegraTrilho {
        fixacao: FixacaoTrilho::Canal {
            largura: mm(6.0),
            profundidade: mm(8.0),
        },
        ..RegraTrilho::default()
    };
    let v = medidas_da_regra(&RegraFuracao::Trilho(r));
    assert_eq!(linha(&v, "Fixação"), "canal");
    assert_eq!(linha(&v, "Largura do canal"), "6 mm");
    assert_eq!(linha(&v, "Profundidade do canal"), "8 mm");
    assert!(v.iter().all(|l| !l.nome.contains("parafuso")));
}

#[test]
fn trilho_com_parafusos_tem_fixacao_e_medidas_dos_furos() {
    let r = RegraTrilho::default();
    let v = medidas_da_regra(&RegraFuracao::Trilho(r));
    assert_eq!(linha(&v, "Fixação"), "parafusos");
    assert!(v.iter().any(|l| l.nome == "Diâmetro do furo da fixação"));
}

#[test]
fn ferragem_de_canto_traz_as_palavras_legiveis() {
    let r = RegraFerragemDeCanto {
        tipo: TipoFerragemDeCanto::CantoMagico,
        lado: LadoDeReferencia::Abertura,
        ..RegraFerragemDeCanto::default()
    };
    let v = medidas_da_regra(&RegraFuracao::FerragemDeCanto(r));
    assert_eq!(linha(&v, "Tipo"), "canto mágico");
    assert_eq!(linha(&v, "Lado de referência"), "abertura");
}

#[test]
fn sem_usinagem_nao_tem_linha() {
    assert!(medidas_da_regra(&RegraFuracao::SemUsinagem).is_empty());
}

#[test]
fn toda_regra_com_furacao_tem_pelo_menos_uma_linha_com_valor() {
    let padroes = [
        RegraFuracao::minifix(),
        RegraFuracao::cavilha(),
        RegraFuracao::parafuso_montagem(),
        RegraFuracao::dobradica_caneco(),
        RegraFuracao::corredica_telescopica(),
        RegraFuracao::suporte_prateleira(),
        RegraFuracao::puxador(),
        RegraFuracao::pistao(),
        RegraFuracao::trilho(),
        RegraFuracao::tubo_cabideiro(),
        RegraFuracao::suporte_cabideiro(),
    ];
    for r in padroes {
        let v = medidas_da_regra(&r);
        assert!(!v.is_empty(), "{r:?} sem linhas");
        assert!(v.iter().all(|l| !l.valor.is_empty() && !l.nome.is_empty()));
    }
}

#[test]
fn cada_variante_de_tamanho_fixo_tem_o_numero_de_linhas_da_regra() {
    // Uma linha por campo de medida (a conta sai da própria struct; as de tabela ou de lista
    // ficam nos testes com valores explícitos).
    let contagens = [
        (RegraFuracao::cavilha(), 5),
        (RegraFuracao::corredica_telescopica(), 11),
        (RegraFuracao::suporte_prateleira(), 8),
        (RegraFuracao::pistao(), 8),
        (RegraFuracao::tubo_cabideiro(), 7),
        (RegraFuracao::suporte_cabideiro(), 4),
        (RegraFuracao::puxador(), 2),
        (RegraFuracao::parafuso_montagem(), 4),
        // Trilho com parafusos: 5 medidas, a fixação, 4 medidas do furo e o desconto do comprimento.
        (RegraFuracao::trilho(), 11),
        // Ferragem de canto: 14 campos, cada um numa linha.
        (
            RegraFuracao::FerragemDeCanto(RegraFerragemDeCanto::default()),
            14,
        ),
    ];
    for (regra, n) in contagens {
        let v = medidas_da_regra(&regra);
        assert_eq!(v.len(), n, "{regra:?}: {v:?}");
    }
}

// ------------------------------------------------------------------ conferência

#[test]
fn nova_conferencia_corta_os_espacos_e_junta_os_internos() {
    let c = nova_conferencia("  Ana   Paula\t\u{7} Lima  ", "2026-12-24").unwrap();
    assert_eq!(c.por, "Ana Paula Lima");
    assert_eq!(c.data, "2026-12-24");
}

#[test]
fn nova_conferencia_recusa_vazio_e_nome_longo() {
    assert_eq!(
        nova_conferencia("   ", "2026-12-24").unwrap_err(),
        "diga quem conferiu"
    );
    let oitenta = "a".repeat(80);
    assert!(nova_conferencia(&oitenta, "2026-12-24").is_ok());
    let oitenta_e_um = "a".repeat(81);
    assert!(nova_conferencia(&oitenta_e_um, "2026-12-24").is_err());
}

#[test]
fn nova_conferencia_so_aceita_data_aaaa_mm_dd() {
    assert!(nova_conferencia("Ana", "24/12/2026").is_err());
    assert!(nova_conferencia("Ana", "2026-13-01").is_err());
    assert!(nova_conferencia("Ana", "2026-12-24").is_ok());
}

#[test]
fn definir_conferencia_nao_muda_a_revisao() {
    let mut cat = catalogo(vec![item("MINIFIX", RegraFuracao::minifix())]);
    cat.itens[0].revisao = 7;
    cat.definir_conferencia("MINIFIX", Some(marca("2026-12-24", "Ana")))
        .unwrap();
    let i = cat.item("MINIFIX").unwrap();
    assert_eq!(i.revisao, 7);
    assert_eq!(i.conferido_em, Some(marca("2026-12-24", "Ana")));
    cat.definir_conferencia("MINIFIX", None).unwrap();
    assert_eq!(cat.item("MINIFIX").unwrap().conferido_em, None);
    assert_eq!(cat.item("MINIFIX").unwrap().revisao, 7);
}

#[test]
fn definir_conferencia_recusa_codigo_ausente_e_sem_usinagem() {
    let mut cat = catalogo(vec![
        item("MINIFIX", RegraFuracao::minifix()),
        item("ROLDANA", RegraFuracao::SemUsinagem),
    ]);
    let erro = cat.definir_conferencia("NAO-EXISTE", None).unwrap_err();
    assert!(erro.contains("NAO-EXISTE"), "{erro}");
    let erro = cat
        .definir_conferencia("ROLDANA", Some(marca("2026-12-24", "Ana")))
        .unwrap_err();
    assert!(erro.contains("não fura"), "{erro}");
    assert_eq!(cat.item("ROLDANA").unwrap().conferido_em, None);
}

#[test]
fn ultimo_conferente_e_o_de_data_mais_recente() {
    let mut cat = catalogo(vec![
        item("A", RegraFuracao::minifix()),
        item("B", RegraFuracao::cavilha()),
        item("C", RegraFuracao::puxador()),
    ]);
    assert_eq!(cat.ultimo_conferente(), None);
    cat.itens[0].conferido_em = Some(marca("2026-12-01", "Ana"));
    cat.itens[1].conferido_em = Some(marca("2026-12-20", "Bruno"));
    assert_eq!(cat.ultimo_conferente(), Some("Bruno"));
}

#[test]
fn ultimo_conferente_em_empate_e_o_ultimo_do_catalogo() {
    let mut cat = catalogo(vec![
        item("A", RegraFuracao::minifix()),
        item("B", RegraFuracao::cavilha()),
    ]);
    cat.itens[0].conferido_em = Some(marca("2026-12-20", "Ana"));
    cat.itens[1].conferido_em = Some(marca("2026-12-20", "Bruno"));
    assert_eq!(cat.ultimo_conferente(), Some("Bruno"));
}

// ------------------------------------------------------------------ herança refeita

#[test]
fn refazer_heranca_da_o_mesmo_que_ler_de_novo_contra_o_catalogo_novo() {
    // O catálogo de antes: MINIFIX sem marca, DOB-35 e SAI-1. SAI-1 está marcada e com revisão 4:
    // a planilha nova traz SAI-1, mas o catálogo novo (sem ele) não tem mais o item.
    let mut antes = catalogo(vec![
        item("MINIFIX", RegraFuracao::minifix()),
        item("DOB-35", RegraFuracao::dobradica_caneco()),
        item("SAI-1", RegraFuracao::puxador()),
    ]);
    antes.itens[2].conferido_em = Some(marca("2026-12-20", "Bruno"));
    antes.itens[2].revisao = 4;
    // A planilha nova: MINIFIX igual, DOB-35 com a regra mudada, NOVO-1 (cavilha) novo e SAI-1.
    let dob = RegraDobradicaCaneco {
        diametro_caneco: mm(36.0),
        ..RegraDobradicaCaneco::default()
    };
    let nova = catalogo(vec![
        item("MINIFIX", RegraFuracao::minifix()),
        item("DOB-35", RegraFuracao::DobradicaCaneco(dob)),
        item("NOVO-1", RegraFuracao::cavilha()),
        item("SAI-1", RegraFuracao::puxador()),
    ]);
    let (bytes, _) = exportar(&nova, None);

    // Leitura contra o catálogo de antes; depois a marca entra no catálogo (como a tela faz).
    let mut lida = planilha::ler(&bytes, &antes, None).expect("planilha boa");
    let mut atual = antes.clone();
    atual
        .definir_conferencia("MINIFIX", Some(marca("2026-12-24", "Ana")))
        .unwrap();
    atual
        .definir_conferencia("DOB-35", Some(marca("2026-12-24", "Ana")))
        .unwrap();
    atual.itens.retain(|i| i.codigo != "SAI-1");

    lida.refazer_heranca(&atual);
    let direto = planilha::ler(&bytes, &atual, None).expect("planilha boa");
    assert_eq!(lida.catalogo, direto.catalogo);
    // SAI-1 estava no catálogo da leitura e sumiu do novo: como item novo, sem marca e com a
    // revisão de uma leitura nova (1), não a de quando estava no catálogo.
    let sai = lida.catalogo.item("SAI-1").unwrap();
    assert_eq!(sai.conferido_em, None);
    assert_eq!(sai.revisao, 1);
    // O que se espera de cada caso.
    let minifix = lida.catalogo.item("MINIFIX").unwrap();
    assert_eq!(minifix.conferido_em, Some(marca("2026-12-24", "Ana")));
    assert_eq!(minifix.revisao, 1);
    let dob = lida.catalogo.item("DOB-35").unwrap();
    assert_eq!(dob.conferido_em, None, "regra mudou: a marca sai");
    assert_eq!(dob.revisao, 2);
    let novo = lida.catalogo.item("NOVO-1").unwrap();
    assert_eq!(novo.conferido_em, None);
}

#[test]
fn refazer_heranca_duas_vezes_nao_muda_nada() {
    let antes = catalogo(vec![item("MINIFIX", RegraFuracao::minifix())]);
    let (bytes, _) = exportar(&antes, None);
    let mut lida = planilha::ler(&bytes, &antes, None).unwrap();
    let mut atual = antes.clone();
    atual
        .definir_conferencia("MINIFIX", Some(marca("2026-12-24", "Ana")))
        .unwrap();
    lida.refazer_heranca(&atual);
    let primeira = lida.clone();
    lida.refazer_heranca(&atual);
    assert_eq!(lida, primeira);
}

// ------------------------------------------------------------------ lista completa por variante

/// A lista inteira (nome, valor) da regra, como a tela a mostra.
fn lista(regra: &RegraFuracao) -> Vec<(String, String)> {
    medidas_da_regra(regra)
        .into_iter()
        .map(|l| (l.nome, l.valor))
        .collect()
}

/// A lista esperada, escrita à mão: uma troca de campo ou de nome tem de falhar aqui.
fn esperada(linhas: &[(&str, &str)]) -> Vec<(String, String)> {
    linhas
        .iter()
        .map(|(n, v)| (n.to_string(), v.to_string()))
        .collect()
}

#[test]
fn minifix_lista_completa_com_valores_todos_diferentes() {
    let r = RegraFuracao::Minifix(RegraMinifix {
        diametro_tambor: mm(15.0),
        distancia_centro_borda: mm(9.5),
        profundidade_tambor: vec![
            ProfundidadeTambor {
                espessura_minima: mm(15.0),
                profundidade: mm(12.5),
            },
            ProfundidadeTambor {
                espessura_minima: mm(18.0),
                profundidade: mm(14.0),
            },
        ],
        diametro_haste: mm(5.5),
        profundidade_haste: mm(34.25),
        diametro_pino: mm(5.75),
        profundidade_pino: mm(12.0),
        quantidade: TabelaQuantidade(vec![faixa(Some(400.0), 2), faixa(None, 3)]),
        distancia_extremas: mm(100.0),
    });
    assert_eq!(
        lista(&r),
        esperada(&[
            ("Diâmetro do tambor", "15 mm"),
            ("Centro do tambor até a borda", "9,5 mm"),
            ("Profundidade do tambor, chapa a partir de 15 mm", "12,5 mm"),
            ("Profundidade do tambor, chapa a partir de 18 mm", "14 mm"),
            ("Diâmetro do furo da haste", "5,5 mm"),
            ("Profundidade do furo da haste", "34,25 mm"),
            ("Diâmetro do furo do pino", "5,75 mm"),
            ("Profundidade do furo do pino", "12 mm"),
            ("Quantidade, profundidade da junção até 400 mm", "2"),
            ("Quantidade, profundidade da junção acima de 400 mm", "3"),
            ("Primeiro e último minifix até a ponta da junção", "100 mm"),
        ])
    );
}

#[test]
fn cavilha_lista_completa_com_valores_todos_diferentes() {
    let r = RegraFuracao::Cavilha(RegraCavilha {
        diametro: mm(8.0),
        comprimento: mm(30.0),
        profundidade_borda: mm(11.5),
        profundidade_face: mm(12.25),
        distancia_do_minifix: mm(24.0),
    });
    assert_eq!(
        lista(&r),
        esperada(&[
            ("Diâmetro do furo da cavilha", "8 mm"),
            ("Comprimento da cavilha", "30 mm (não muda a furação)"),
            ("Profundidade do furo na borda", "11,5 mm"),
            ("Profundidade do furo na face", "12,25 mm"),
            ("Distância até o minifix", "24 mm"),
        ])
    );
}

#[test]
fn parafuso_de_montagem_lista_completa_com_valores_todos_diferentes() {
    let r = RegraFuracao::ParafusoMontagem(RegraParafusoMontagem {
        diametro_passante: mm(3.5),
        escareado: true,
        diametro_guia: mm(2.5),
        profundidade_guia: mm(16.0),
    });
    assert_eq!(
        lista(&r),
        esperada(&[
            ("Diâmetro do furo passante", "3,5 mm"),
            ("Escareado", "sim"),
            ("Diâmetro do furo guia", "2,5 mm"),
            ("Profundidade do furo guia", "16 mm"),
        ])
    );
}

#[test]
fn dobradica_de_caneco_lista_completa_com_valores_todos_diferentes() {
    let r = RegraFuracao::DobradicaCaneco(RegraDobradicaCaneco {
        diametro_caneco: mm(35.0),
        profundidade_caneco: mm(11.75),
        distancia_caneco_borda: mm(22.5),
        diametro_furo_calco: mm(8.5),
        profundidade_furo_calco: mm(12.5),
        distancia_calco_borda: mm(3.0),
        distancia_entre_furos_calco: mm(45.0),
        sobreposicao: Sobreposicao::Meia,
        quantidade: TabelaQuantidade(vec![faixa(Some(900.0), 2), faixa(None, 3)]),
        distancia_extremas: mm(70.0),
    });
    assert_eq!(
        lista(&r),
        esperada(&[
            ("Diâmetro do caneco", "35 mm"),
            ("Profundidade do caneco", "11,75 mm"),
            ("Centro do caneco até a borda da porta", "22,5 mm"),
            ("Diâmetro do furo do calço", "8,5 mm"),
            ("Profundidade do furo do calço", "12,5 mm"),
            (
                "Linha dos furos do calço até a face interna da porta",
                "3 mm"
            ),
            ("Distância entre os 2 furos do calço", "45 mm"),
            ("Sobreposição", "meia"),
            ("Quantidade, altura da porta até 900 mm", "2"),
            ("Quantidade, altura da porta acima de 900 mm", "3"),
            ("Distância das dobradiças extremas até a ponta", "70 mm"),
        ])
    );
}

#[test]
fn corredica_lista_completa_com_valores_todos_diferentes() {
    let r = RegraFuracao::CorredicaTelescopica(RegraCorredicaTelescopica {
        folga_lateral: mm(12.5),
        diametro_furo: mm(5.0),
        profundidade_furo: mm(10.0),
        distancia_linha_furos: mm(37.0),
        altura_linha_furos: mm(22.5),
        passo: mm(32.0),
        distancia_entre_furos: mm(128.0),
        comprimento_minimo: mm(250.0),
        comprimento_maximo: mm(600.0),
        incremento: mm(50.0),
        folga_traseira: mm(2.5),
    });
    assert_eq!(
        lista(&r),
        esperada(&[
            ("Folga lateral", "12,5 mm"),
            ("Diâmetro do furo", "5 mm"),
            ("Profundidade do furo", "10 mm"),
            (
                "Centro do primeiro furo até a frente da lateral da gaveta",
                "37 mm"
            ),
            (
                "Altura da linha de furos acima da borda de baixo da lateral da gaveta",
                "22,5 mm"
            ),
            (
                "Passo da furação da lateral",
                "32 mm (não usado pelo programa)"
            ),
            (
                "Distância entre os furos usados ao longo da corrediça",
                "128 mm"
            ),
            ("Comprimento mínimo", "250 mm"),
            ("Comprimento máximo", "600 mm"),
            ("Incremento do comprimento", "50 mm"),
            ("Folga traseira", "2,5 mm"),
        ])
    );
}

#[test]
fn suporte_de_prateleira_lista_completa_com_valores_todos_diferentes() {
    let r = RegraFuracao::SuportePrateleira(RegraSuportePrateleira {
        diametro: mm(5.0),
        profundidade: mm(12.0),
        distancia_frente: mm(37.5),
        distancia_fundo: mm(9.0),
        passo: mm(32.0),
        furos_acima: 2,
        furos_abaixo: 3,
        queda: mm(4.5),
    });
    assert_eq!(
        lista(&r),
        esperada(&[
            ("Diâmetro do furo", "5 mm"),
            ("Profundidade do furo", "12 mm"),
            ("Coluna da frente até a frente da lateral", "37,5 mm"),
            ("Coluna do fundo até a borda de trás da prateleira", "9 mm"),
            ("Passo dos furos", "32 mm"),
            ("Furos acima da posição da prateleira", "2"),
            ("Furos abaixo da posição da prateleira", "3"),
            (
                "Queda do furo abaixo da face de baixo da prateleira",
                "4,5 mm"
            ),
        ])
    );
}

#[test]
fn puxador_lista_completa_e_um_furo_so() {
    let r = RegraFuracao::Puxador(RegraPuxador {
        diametro: mm(4.5),
        entre_furos: mm(128.0),
    });
    assert_eq!(
        lista(&r),
        esperada(&[
            ("Diâmetro do furo", "4,5 mm"),
            ("Distância entre os furos", "128 mm"),
        ])
    );
    // Zero = puxador de um furo só: a linha diz isso, não "0 mm".
    let um_furo = RegraFuracao::Puxador(RegraPuxador {
        diametro: mm(4.5),
        entre_furos: Medida::ZERO,
    });
    assert_eq!(
        lista(&um_furo),
        esperada(&[
            ("Diâmetro do furo", "4,5 mm"),
            ("Distância entre os furos", "um furo só"),
        ])
    );
}

#[test]
fn pistao_lista_completa_com_valores_todos_diferentes() {
    let r = RegraFuracao::Pistao(RegraPistao {
        diametro_furo: mm(8.0),
        profundidade_furo_lateral: mm(11.0),
        profundidade_furo_frente: mm(13.5),
        distancia_entre_furos: mm(22.25),
        distancia_lateral_frente: mm(33.0),
        distancia_frente_borda: mm(44.5),
        distancia_topo_lateral: mm(55.75),
        distancia_topo_frente: mm(66.0),
    });
    assert_eq!(
        lista(&r),
        esperada(&[
            ("Diâmetro do furo", "8 mm"),
            ("Profundidade do furo na lateral", "11 mm"),
            ("Profundidade do furo na frente", "13,5 mm"),
            ("Distância entre os 2 furos", "22,25 mm"),
            (
                "Lateral: centro da fixação até a face interna da frente",
                "33 mm"
            ),
            ("Frente: centro da fixação até a borda lateral", "44,5 mm"),
            (
                "Lateral: centro da fixação até a borda de cima da frente",
                "55,75 mm"
            ),
            ("Frente: centro da fixação até a borda de cima", "66 mm"),
        ])
    );
}

#[test]
fn trilho_com_parafusos_lista_completa_com_valores_todos_diferentes() {
    let r = RegraFuracao::Trilho(RegraTrilho {
        planos: 2,
        distancia_entre_planos: mm(16.0),
        largura: mm(12.5),
        recuo_frontal: mm(30.0),
        desconto_altura: mm(7.0),
        fixacao: FixacaoTrilho::Parafusos {
            diametro: mm(5.5),
            profundidade: mm(10.5),
            distancia_pontas: mm(50.0),
            espacamento_maximo: mm(400.0),
        },
        comprimento_desconto: mm(3.25),
    });
    assert_eq!(
        lista(&r),
        esperada(&[
            ("Planos de correr", "2"),
            ("Distância entre os planos", "16 mm"),
            ("Largura do trilho", "12,5 mm"),
            ("Recuo da frente até o começo do trilho", "30 mm"),
            ("Desconto da altura da folha", "7 mm"),
            ("Fixação", "parafusos"),
            ("Diâmetro do furo da fixação", "5,5 mm"),
            ("Profundidade do furo da fixação", "10,5 mm"),
            ("Centro do furo até a ponta do trilho", "50 mm"),
            ("Espaçamento máximo entre os furos", "400 mm"),
            ("Desconto do comprimento do trilho", "3,25 mm"),
        ])
    );
}

#[test]
fn trilho_com_canal_lista_completa_com_valores_todos_diferentes() {
    let r = RegraFuracao::Trilho(RegraTrilho {
        planos: 2,
        distancia_entre_planos: mm(16.0),
        largura: mm(12.5),
        recuo_frontal: mm(30.0),
        desconto_altura: mm(7.0),
        fixacao: FixacaoTrilho::Canal {
            largura: mm(6.25),
            profundidade: mm(8.0),
        },
        comprimento_desconto: mm(3.25),
    });
    assert_eq!(
        lista(&r),
        esperada(&[
            ("Planos de correr", "2"),
            ("Distância entre os planos", "16 mm"),
            ("Largura do trilho", "12,5 mm"),
            ("Recuo da frente até o começo do trilho", "30 mm"),
            ("Desconto da altura da folha", "7 mm"),
            ("Fixação", "canal"),
            ("Largura do canal", "6,25 mm"),
            ("Profundidade do canal", "8 mm"),
            ("Desconto do comprimento do trilho", "3,25 mm"),
        ])
    );
}

/// Uma ferragem de canto com todos os campos diferentes entre si (o tipo e a fixação ficam como
/// pedidos: cada teste escolhe os seus).
fn canto_de_teste(tipo: TipoFerragemDeCanto, fixacao: FixacaoDeCanto) -> RegraFerragemDeCanto {
    RegraFerragemDeCanto {
        tipo,
        largura_minima: mm(80.0),
        profundidade_minima: mm(50.5),
        altura_minima: mm(60.0),
        fixacao,
        furos: 3,
        diametro_furo: mm(4.0),
        profundidade_furo: mm(10.0),
        distancia_lado: mm(45.0),
        lado: LadoDeReferencia::Canto,
        distancia_profundidade: mm(45.5),
        profundidade: ReferenciaDeProfundidade::Frente,
        distancia_entre_furos: mm(32.0),
        altura_primeiro_furo: mm(96.0),
    }
}

#[test]
fn carrossel_com_base_e_tampo_avisa_a_altura_nao_usada() {
    let r = RegraFuracao::FerragemDeCanto(canto_de_teste(
        TipoFerragemDeCanto::Carrossel,
        FixacaoDeCanto::BaseETampo,
    ));
    assert_eq!(
        lista(&r),
        esperada(&[
            ("Tipo", "carrossel"),
            ("Largura mínima do vão", "80 mm"),
            ("Profundidade mínima do vão", "50,5 mm"),
            ("Altura mínima do vão", "60 mm"),
            ("Fixação", "base e tampo"),
            ("Furos em cada linha", "3"),
            ("Diâmetro do furo", "4 mm"),
            ("Profundidade do furo", "10 mm"),
            (
                "Distância do lado de referência até o meio da linha de furos",
                "45 mm"
            ),
            ("Lado de referência", "canto"),
            (
                "Distância da profundidade de referência até a linha de furos",
                "45,5 mm"
            ),
            ("Profundidade medida a partir da", "frente"),
            ("Distância entre os furos", "32 mm"),
            (
                "Altura do primeiro furo a partir da face de baixo do vão",
                "96 mm (não usada nesta fixação)"
            ),
        ])
    );
}

#[test]
fn meia_lua_com_lateral_da_abertura_usa_a_altura_do_primeiro_furo() {
    let r = RegraFuracao::FerragemDeCanto(canto_de_teste(
        TipoFerragemDeCanto::MeiaLua,
        FixacaoDeCanto::LateralDaAbertura,
    ));
    assert_eq!(
        lista(&r),
        esperada(&[
            ("Tipo", "meia-lua"),
            ("Largura mínima do vão", "80 mm"),
            ("Profundidade mínima do vão", "50,5 mm"),
            ("Altura mínima do vão", "60 mm"),
            ("Fixação", "lateral da abertura"),
            ("Furos em cada linha", "3"),
            ("Diâmetro do furo", "4 mm"),
            ("Profundidade do furo", "10 mm"),
            (
                "Distância do lado de referência até o meio da linha de furos",
                "45 mm (não usada nesta fixação)"
            ),
            ("Lado de referência", "canto (não usado nesta fixação)"),
            (
                "Distância da profundidade de referência até a linha de furos",
                "45,5 mm"
            ),
            ("Profundidade medida a partir da", "frente"),
            ("Distância entre os furos", "32 mm"),
            (
                "Altura do primeiro furo a partir da face de baixo do vão",
                "96 mm"
            ),
        ])
    );
}

#[test]
fn canto_magico_com_abertura_e_fundo_lista_completa() {
    let mut canto = canto_de_teste(TipoFerragemDeCanto::CantoMagico, FixacaoDeCanto::BaseETampo);
    canto.lado = LadoDeReferencia::Abertura;
    canto.profundidade = ReferenciaDeProfundidade::Fundo;
    let r = RegraFuracao::FerragemDeCanto(canto);
    assert_eq!(
        lista(&r),
        esperada(&[
            ("Tipo", "canto mágico"),
            ("Largura mínima do vão", "80 mm"),
            ("Profundidade mínima do vão", "50,5 mm"),
            ("Altura mínima do vão", "60 mm"),
            ("Fixação", "base e tampo"),
            ("Furos em cada linha", "3"),
            ("Diâmetro do furo", "4 mm"),
            ("Profundidade do furo", "10 mm"),
            (
                "Distância do lado de referência até o meio da linha de furos",
                "45 mm"
            ),
            ("Lado de referência", "abertura"),
            (
                "Distância da profundidade de referência até a linha de furos",
                "45,5 mm"
            ),
            ("Profundidade medida a partir da", "fundo"),
            ("Distância entre os furos", "32 mm"),
            (
                "Altura do primeiro furo a partir da face de baixo do vão",
                "96 mm (não usada nesta fixação)"
            ),
        ])
    );
}

#[test]
fn dobradica_de_ligacao_lista_completa_com_valores_todos_diferentes() {
    let r = RegraFuracao::DobradicaDeLigacao(RegraDobradicaDeLigacao {
        diametro_caneco: mm(35.0),
        profundidade_caneco: mm(12.0),
        distancia_caneco_borda: mm(22.5),
        diametro_furo_base: mm(5.0),
        profundidade_furo_base: mm(11.5),
        distancia_base_borda: mm(9.25),
        distancia_entre_furos_base: mm(32.0),
        quantidade: TabelaQuantidade(vec![faixa(Some(900.0), 2), faixa(None, 3)]),
        distancia_extremas: mm(80.0),
    });
    assert_eq!(
        lista(&r),
        esperada(&[
            ("Diâmetro do caneco", "35 mm"),
            ("Profundidade do caneco", "12 mm"),
            (
                "Centro do caneco até a borda que encontra a outra folha",
                "22,5 mm"
            ),
            ("Diâmetro do furo da base", "5 mm"),
            ("Profundidade do furo da base", "11,5 mm"),
            (
                "Centro dos furos da base até a borda do lado do canto (folha que recebe a base)",
                "9,25 mm"
            ),
            ("Distância entre os 2 furos da base", "32 mm"),
            ("Quantidade, altura da folha até 900 mm", "2"),
            ("Quantidade, altura da folha acima de 900 mm", "3"),
            ("Distância das dobradiças extremas até a ponta", "80 mm"),
        ])
    );
}

#[test]
fn tubo_do_cabideiro_lista_completa_com_valores_todos_diferentes() {
    let r = RegraFuracao::TuboCabideiro(RegraTuboCabideiro {
        comprimento_desconto: mm(3.5),
        distancia_topo: mm(12.0),
        largura_secao: mm(20.5),
        altura_secao: mm(10.25),
        largura_maxima_sem_apoio: mm(800.0),
        profundidade_minima: mm(350.0),
        altura_minima_livre: mm(150.0),
    });
    assert_eq!(
        lista(&r),
        esperada(&[
            ("Desconto do comprimento do tubo", "3,5 mm"),
            ("Eixo do tubo até a face de baixo da peça de cima", "12 mm"),
            ("Largura da seção do tubo", "20,5 mm"),
            ("Altura da seção do tubo", "10,25 mm"),
            (
                "Largura livre a partir da qual o tubo pode flechar",
                "800 mm"
            ),
            ("Profundidade livre mínima do vão", "350 mm"),
            ("Altura livre mínima do vão", "150 mm"),
        ])
    );
}

#[test]
fn suporte_do_cabideiro_lista_completa_com_valores_todos_diferentes() {
    let r = RegraFuracao::SuporteCabideiro(RegraSuporteCabideiro {
        furos: 2,
        diametro_furo: mm(5.0),
        profundidade_furo: mm(12.5),
        distancia_entre_furos: mm(96.0),
    });
    assert_eq!(
        lista(&r),
        esperada(&[
            ("Furos do suporte", "2"),
            ("Diâmetro do furo", "5 mm"),
            ("Profundidade do furo", "12,5 mm"),
            ("Distância entre os furos", "96 mm"),
        ])
    );
}

#[test]
fn sem_usinagem_e_tubo_do_cabideiro_nao_furam() {
    assert!(!fura(&RegraFuracao::SemUsinagem));
    assert!(!fura(&RegraFuracao::tubo_cabideiro()));
    assert!(fura(&RegraFuracao::minifix()));
    assert!(fura(&RegraFuracao::suporte_cabideiro()));
}

#[test]
fn definir_conferencia_recusa_o_tubo_do_cabideiro() {
    let mut cat = catalogo(vec![item("TUBO", RegraFuracao::tubo_cabideiro())]);
    let erro = cat
        .definir_conferencia("TUBO", Some(marca("2026-12-24", "Ana")))
        .unwrap_err();
    assert!(erro.contains("não fura"), "{erro}");
    assert_eq!(cat.item("TUBO").unwrap().conferido_em, None);
}

// Os três tipos de sobreposição da dobradiça de caneco: a linha dos furos do calço é medida da face
// interna da porta em todos (o nome diz isso), e o que muda na ficha é a palavra da sobreposição.
#[test]
fn dobradica_de_caneco_nas_tres_sobreposicoes_mede_o_calco_da_face_interna_da_porta() {
    for (sobreposicao, palavra) in [
        (Sobreposicao::Total, "total"),
        (Sobreposicao::Meia, "meia"),
        (Sobreposicao::Embutida, "embutida"),
    ] {
        let r = RegraDobradicaCaneco {
            sobreposicao,
            distancia_calco_borda: mm(37.0),
            ..RegraDobradicaCaneco::default()
        };
        let v = medidas_da_regra(&RegraFuracao::DobradicaCaneco(r));
        assert_eq!(linha(&v, "Sobreposição"), palavra, "{v:?}");
        assert_eq!(
            linha(&v, "Linha dos furos do calço até a face interna da porta"),
            "37 mm",
            "{v:?}"
        );
        assert!(
            v.iter()
                .all(|l| !l.nome.contains("borda da frente da lateral")),
            "o nome antigo do calço não pode sobrar: {v:?}"
        );
    }
}
